//! Find an executable on `PATH`, like a shell does.
//!
//! Replaces `which::which` from the `which` 8 crate with the same results:
//!
//! - An absolute name is checked as is; a name with a directory part is
//!   resolved against the current directory; a bare name is looked up in
//!   each `PATH` entry in order (Unix keeps empty entries, which mean the
//!   current directory; Windows skips them). Entries starting with `~` use
//!   the home directory, and relative entries are taken from the current
//!   directory.
//! - A candidate must be a file (on Windows a file or a symlink) that is
//!   executable: `access(X_OK)` on Unix; on Windows any name with an
//!   extension, or an executable image by `GetBinaryTypeW`.
//! - On Windows a name without one of the `PATHEXT` extensions is tried
//!   as is and then with each of them, and a hit gets the file name's
//!   on-disk casing.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Component, Path, PathBuf};

/// Why no executable was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhichError {
    /// Nothing on `PATH` (or at the given path) is an executable file.
    NotFound,
    /// `PATH` is unset or has no entries, and the name has no directory part.
    NoPath,
}

impl std::fmt::Display for WhichError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "cannot find binary path",
            Self::NoPath => "cannot get the current directory and the PATH list is empty",
        })
    }
}

impl std::error::Error for WhichError {}

/// The first executable called `name`, searched as described above.
pub fn which(name: impl AsRef<OsStr>) -> Result<PathBuf, WhichError> {
    let cwd = std::env::current_dir().ok();
    let path = std::env::var_os("PATH");
    let host = Host::current();
    candidates(name.as_ref(), path.as_deref(), cwd.as_deref(), &host)?
        .into_iter()
        .find(|candidate| host.is_executable_file(candidate))
        .map(|found| host.correct_casing(found))
        .ok_or(WhichError::NotFound)
}

/// The OS facts a lookup depends on, separated so the candidate order is
/// testable without touching the environment.
struct Host {
    windows: bool,
    /// The `PATHEXT` extensions with their dots (`.EXE`), Windows only.
    extensions: Vec<String>,
    home: Option<PathBuf>,
}

impl Host {
    fn current() -> Self {
        let windows = cfg!(windows);
        Self {
            windows,
            extensions: if windows {
                path_extensions(std::env::var_os("PATHEXT"))
            } else {
                Vec::new()
            },
            home: std::env::home_dir(),
        }
    }

    fn is_executable_file(&self, path: &Path) -> bool {
        let is_file = if self.windows {
            std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() || m.is_symlink())
        } else {
            std::fs::metadata(path).is_ok_and(|m| m.is_file())
        };
        is_file && ((self.windows && path.extension().is_some()) || executable(path).is_ok())
    }

    /// On Windows, the file name as the directory lists it.
    fn correct_casing(&self, mut path: PathBuf) -> PathBuf {
        if !self.windows {
            return path;
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return path;
        };
        let listed = std::fs::read_dir(parent).ok().and_then(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name())
                .find(|entry| entry.eq_ignore_ascii_case(name))
        });
        if let Some(listed) = listed {
            path.pop();
            path.push(listed);
        }
        path
    }
}

/// `PATHEXT` split on `;`, keeping only entries that start with a dot.
fn path_extensions(pathext: Option<OsString>) -> Vec<String> {
    pathext
        .and_then(|value| value.into_string().ok())
        .map(|value| {
            value
                .split(';')
                .filter(|part| part.starts_with('.'))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Every path to try, in order.
fn candidates(
    name: &OsStr,
    path_var: Option<&OsStr>,
    cwd: Option<&Path>,
    host: &Host,
) -> Result<Vec<PathBuf>, WhichError> {
    let name = PathBuf::from(name);
    let bases: Vec<PathBuf> = if name.is_absolute() {
        vec![name]
    } else if let Some(cwd) = cwd.filter(|_| name.components().count() > 1) {
        vec![absolute(name, cwd)]
    } else {
        let entries: Vec<PathBuf> =
            std::env::split_paths(path_var.ok_or(WhichError::NoPath)?).collect();
        if entries.is_empty() {
            return Err(WhichError::NoPath);
        }
        entries
            .into_iter()
            .filter(|entry| !host.windows || !entry.as_os_str().is_empty())
            .map(|entry| {
                let entry = expand_tilde(entry, host.home.as_deref());
                match cwd {
                    Some(cwd) if is_plain_relative(&entry, host.windows) => absolute(entry, cwd),
                    _ => entry,
                }
            })
            .map(|dir| dir.join(&name))
            .collect()
    };
    if host.extensions.is_empty() {
        return Ok(bases);
    }
    let mut all = Vec::new();
    for base in bases {
        let has_extension = base.extension().and_then(OsStr::to_str).is_some_and(|ext| {
            host.extensions
                .iter()
                .any(|known| known.get(1..).is_some_and(|k| k.eq_ignore_ascii_case(ext)))
        });
        all.push(base.clone());
        if !has_extension {
            for extension in &host.extensions {
                let mut with = base.clone().into_os_string();
                with.push(extension);
                all.push(PathBuf::from(with));
            }
        }
    }
    Ok(all)
}

/// `path` under `cwd`, dropping leading `.` components.
fn absolute(path: PathBuf, cwd: &Path) -> PathBuf {
    if path.is_absolute() {
        return path;
    }
    let mut joined = cwd.to_path_buf();
    joined.extend(
        path.components()
            .skip_while(|c| matches!(c, Component::CurDir)),
    );
    joined
}

/// A leading `~` component becomes the home directory (when known).
fn expand_tilde(path: PathBuf, home: Option<&Path>) -> PathBuf {
    let mut components = path.components();
    match (components.next(), home) {
        (Some(Component::Normal(first)), Some(home)) if first == "~" => {
            let mut expanded = home.to_path_buf();
            expanded.extend(components);
            expanded
        }
        _ => path,
    }
}

/// Relative, and not `~…`, `\…` or drive-relative `C:…` on Windows.
fn is_plain_relative(path: &Path, windows: bool) -> bool {
    if path.has_root() || path.starts_with("~") {
        return false;
    }
    if windows {
        let text = path.as_os_str().to_string_lossy();
        if text.starts_with('\\') || text.as_bytes().get(1) == Some(&b':') {
            return false;
        }
    }
    true
}

#[cfg(unix)]
fn executable(path: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: `path` is a valid NUL-terminated string for the call.
    if unsafe { libc::access(path.as_ptr(), libc::X_OK) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn executable(path: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut kind = 0u32;
    // SAFETY: `wide` is NUL-terminated UTF-16 and `kind` a valid out pointer.
    if unsafe { windows_sys::Win32::Storage::FileSystem::GetBinaryTypeW(wide.as_ptr(), &mut kind) }
        != 0
    {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(unix, windows)))]
fn executable(_path: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unix_host() -> Host {
        Host {
            windows: false,
            extensions: Vec::new(),
            home: Some(PathBuf::from("/home/u")),
        }
    }

    #[test]
    fn bare_names_search_path_entries_in_order() {
        let found = candidates(
            OsStr::new("tool"),
            Some(OsStr::new("/a:rel:~/bin::/b")),
            Some(Path::new("/cwd")),
            &unix_host(),
        )
        .unwrap();
        let expected: Vec<PathBuf> = [
            "/a/tool",
            "/cwd/rel/tool",
            "/home/u/bin/tool",
            "/cwd/tool",
            "/b/tool",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn names_with_a_directory_part_use_the_current_directory() {
        let host = unix_host();
        let found = candidates(OsStr::new("./x/tool"), None, Some(Path::new("/w")), &host);
        assert_eq!(found.unwrap(), vec![PathBuf::from("/w/x/tool")]);
        let found = candidates(OsStr::new("/abs/tool"), None, None, &host);
        assert_eq!(found.unwrap(), vec![PathBuf::from("/abs/tool")]);
        // Without a current directory a relative name searches PATH.
        let found = candidates(OsStr::new("x/tool"), Some(OsStr::new("/p")), None, &host);
        assert_eq!(found.unwrap(), vec![PathBuf::from("/p/x/tool")]);
        assert_eq!(
            candidates(OsStr::new("tool"), None, None, &host),
            Err(WhichError::NoPath)
        );
    }

    #[test]
    fn windows_extensions_follow_the_bare_name() {
        let host = Host {
            windows: true,
            extensions: path_extensions(Some(".COM;.EXE;bad;;.CMD".into())),
            home: None,
        };
        assert_eq!(host.extensions, [".COM", ".EXE", ".CMD"]);
        let found = candidates(OsStr::new("/p/code"), None, None, &host).unwrap();
        let names: Vec<_> = found
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            ["/p/code", "/p/code.COM", "/p/code.EXE", "/p/code.CMD"]
        );
        let found = candidates(OsStr::new("/p/code.exe"), None, None, &host).unwrap();
        assert_eq!(found, vec![PathBuf::from("/p/code.exe")]);
    }

    #[cfg(unix)]
    #[test]
    fn finds_only_executable_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::temp::tempdir().unwrap();
        let plain = dir.path().join("plain");
        std::fs::write(&plain, "").unwrap();
        let tool = dir.path().join("tool");
        std::fs::write(&tool, "").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir(dir.path().join("folder")).unwrap();
        let host = unix_host();
        assert!(host.is_executable_file(&tool));
        assert!(!host.is_executable_file(&plain));
        assert!(!host.is_executable_file(&dir.path().join("folder")));
        assert!(!host.is_executable_file(&dir.path().join("missing")));
        assert_eq!(which(&tool), Ok(tool));
        assert_eq!(which(&plain), Err(WhichError::NotFound));
    }
}
