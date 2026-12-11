//! Per-user directories: home, app data, caches, config, downloads.
//!
//! Replaces the `directories` 6 crate (with `dirs-sys` 0.5) and returns the
//! same paths byte for byte, because these decide where users' data lives:
//!
//! - macOS: `$HOME` (or the passwd entry when `HOME` is unset or empty)
//!   under `Library/…`; project folders are bundle-id style
//!   (`dev.bruhs.bruhs-ai`).
//! - Linux and other Unix: the XDG Base Directory variables when absolute,
//!   else the defaults under home; `user-dirs.dirs` for the user folders;
//!   project folders are the lowercased application name.
//! - Windows: the Known Folders (`FOLDERID_Profile`, `RoamingAppData`,
//!   `LocalAppData`, …); project folders are `organization\application`
//!   with `config`, `data` and `cache` below.
//!
//! [`rules`] holds those rules as pure functions; this module only reads
//! their inputs from the OS. Elsewhere (no home directory) everything is
//! `None`.

use std::path::{Path, PathBuf};

pub mod rules;

/// Where per-user application files go, following the OS's conventions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseDirs {
    home: PathBuf,
    cache: PathBuf,
    config: PathBuf,
    config_local: PathBuf,
    data: PathBuf,
    data_local: PathBuf,
    executable: Option<PathBuf>,
    preference: PathBuf,
    runtime: Option<PathBuf>,
    state: Option<PathBuf>,
}

/// The user's own folders (Downloads, Documents, …).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserDirs {
    home: PathBuf,
    audio: Option<PathBuf>,
    desktop: Option<PathBuf>,
    document: Option<PathBuf>,
    download: Option<PathBuf>,
    font: Option<PathBuf>,
    picture: Option<PathBuf>,
    public: Option<PathBuf>,
    template: Option<PathBuf>,
    video: Option<PathBuf>,
}

/// One application's folders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDirs {
    project_path: PathBuf,
    cache: PathBuf,
    config: PathBuf,
    config_local: PathBuf,
    data: PathBuf,
    data_local: PathBuf,
    preference: PathBuf,
    runtime: Option<PathBuf>,
    state: Option<PathBuf>,
}

impl BaseDirs {
    /// `None` when no home directory can be found.
    pub fn new() -> Option<Self> {
        sys::base()
    }
    pub fn home_dir(&self) -> &Path {
        &self.home
    }
    pub fn cache_dir(&self) -> &Path {
        &self.cache
    }
    pub fn config_dir(&self) -> &Path {
        &self.config
    }
    pub fn config_local_dir(&self) -> &Path {
        &self.config_local
    }
    pub fn data_dir(&self) -> &Path {
        &self.data
    }
    pub fn data_local_dir(&self) -> &Path {
        &self.data_local
    }
    /// Linux only (`~/.local/bin`).
    pub fn executable_dir(&self) -> Option<&Path> {
        self.executable.as_deref()
    }
    pub fn preference_dir(&self) -> &Path {
        &self.preference
    }
    /// Linux only, when `XDG_RUNTIME_DIR` is set.
    pub fn runtime_dir(&self) -> Option<&Path> {
        self.runtime.as_deref()
    }
    /// Linux only (`~/.local/state`).
    pub fn state_dir(&self) -> Option<&Path> {
        self.state.as_deref()
    }
}

impl UserDirs {
    /// `None` when no home directory can be found.
    pub fn new() -> Option<Self> {
        sys::user()
    }
    pub fn home_dir(&self) -> &Path {
        &self.home
    }
    pub fn audio_dir(&self) -> Option<&Path> {
        self.audio.as_deref()
    }
    pub fn desktop_dir(&self) -> Option<&Path> {
        self.desktop.as_deref()
    }
    pub fn document_dir(&self) -> Option<&Path> {
        self.document.as_deref()
    }
    pub fn download_dir(&self) -> Option<&Path> {
        self.download.as_deref()
    }
    pub fn font_dir(&self) -> Option<&Path> {
        self.font.as_deref()
    }
    pub fn picture_dir(&self) -> Option<&Path> {
        self.picture.as_deref()
    }
    pub fn public_dir(&self) -> Option<&Path> {
        self.public.as_deref()
    }
    pub fn template_dir(&self) -> Option<&Path> {
        self.template.as_deref()
    }
    pub fn video_dir(&self) -> Option<&Path> {
        self.video.as_deref()
    }
}

impl ProjectDirs {
    /// The folders of `application`, by `organization` in reverse-domain
    /// `qualifier` (each OS uses the parts it needs). `None` when no home
    /// directory can be found.
    pub fn from(qualifier: &str, organization: &str, application: &str) -> Option<Self> {
        sys::project(sys::project_path(qualifier, organization, application))
    }
    /// The folders for a project path used as is.
    pub fn from_path(project_path: PathBuf) -> Option<Self> {
        sys::project(project_path)
    }
    pub fn project_path(&self) -> &Path {
        &self.project_path
    }
    pub fn cache_dir(&self) -> &Path {
        &self.cache
    }
    pub fn config_dir(&self) -> &Path {
        &self.config
    }
    pub fn config_local_dir(&self) -> &Path {
        &self.config_local
    }
    pub fn data_dir(&self) -> &Path {
        &self.data
    }
    pub fn data_local_dir(&self) -> &Path {
        &self.data_local
    }
    pub fn preference_dir(&self) -> &Path {
        &self.preference
    }
    pub fn runtime_dir(&self) -> Option<&Path> {
        self.runtime.as_deref()
    }
    pub fn state_dir(&self) -> Option<&Path> {
        self.state.as_deref()
    }
}

/// The home directory: `$HOME` unless unset or empty, else the passwd entry
/// of the current user (Unix); `FOLDERID_Profile` on Windows.
pub fn home_dir() -> Option<PathBuf> {
    sys::home()
}

#[cfg(target_os = "macos")]
mod sys {
    use super::{rules::mac, BaseDirs, ProjectDirs, UserDirs};
    use std::path::PathBuf;

    pub use super::unix_home::home;

    pub fn base() -> Option<BaseDirs> {
        home().map(mac::base)
    }
    pub fn user() -> Option<UserDirs> {
        home().map(mac::user)
    }
    pub fn project_path(qualifier: &str, organization: &str, application: &str) -> PathBuf {
        mac::project_path(qualifier, organization, application)
    }
    pub fn project(project_path: PathBuf) -> Option<ProjectDirs> {
        home().map(|home| mac::project(&home, project_path))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod sys {
    use super::{
        rules::{xdg, Xdg},
        BaseDirs, ProjectDirs, UserDirs,
    };
    use std::env::var_os;
    use std::path::PathBuf;

    pub use super::unix_home::home;

    fn env() -> Xdg {
        Xdg {
            cache_home: var_os("XDG_CACHE_HOME"),
            config_home: var_os("XDG_CONFIG_HOME"),
            data_home: var_os("XDG_DATA_HOME"),
            state_home: var_os("XDG_STATE_HOME"),
            bin_home: var_os("XDG_BIN_HOME"),
            runtime_dir: var_os("XDG_RUNTIME_DIR"),
        }
    }
    pub fn base() -> Option<BaseDirs> {
        Some(xdg::base(home()?, &env()))
    }
    pub fn user() -> Option<UserDirs> {
        let home = home()?;
        let env = env();
        let file = std::fs::read(xdg::user_dirs_file(&home, &env)).unwrap_or_default();
        Some(xdg::user(home, &env, &file))
    }
    pub fn project_path(_qualifier: &str, _organization: &str, application: &str) -> PathBuf {
        xdg::project_path(application)
    }
    pub fn project(project_path: PathBuf) -> Option<ProjectDirs> {
        Some(xdg::project(&home()?, &env(), project_path))
    }
}

#[cfg(windows)]
mod sys {
    use super::{rules::windows, BaseDirs, ProjectDirs, UserDirs};
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
        FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Public,
        FOLDERID_RoamingAppData, FOLDERID_Templates, FOLDERID_Videos, SHGetKnownFolderPath,
    };

    /// The folder's current path, with no flags (no creation, no expansion).
    fn known_folder(id: &GUID) -> Option<PathBuf> {
        let mut raw: *mut u16 = std::ptr::null_mut();
        // SAFETY: `id` is a valid GUID, the token is null (current user) and
        // `raw` is a valid out pointer. The shell allocates `raw` with
        // CoTaskMemAlloc even on failure, so it is freed in both cases.
        let result = unsafe { SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut raw) };
        let path = (result == 0 && !raw.is_null()).then(|| {
            let mut len = 0;
            // SAFETY: on success `raw` is a NUL-terminated UTF-16 string, so
            // every unit read up to and including the NUL is initialized.
            while unsafe { *raw.add(len) } != 0 {
                len += 1;
            }
            // SAFETY: the first `len` units were just read as initialized.
            let wide = unsafe { std::slice::from_raw_parts(raw, len) };
            PathBuf::from(OsString::from_wide(wide))
        });
        // SAFETY: `raw` came from SHGetKnownFolderPath (or is null, which
        // CoTaskMemFree accepts) and is not used afterwards.
        unsafe { CoTaskMemFree(raw.cast()) };
        path
    }

    pub fn home() -> Option<PathBuf> {
        known_folder(&FOLDERID_Profile)
    }
    pub fn base() -> Option<BaseDirs> {
        let profile = home();
        let roaming = known_folder(&FOLDERID_RoamingAppData);
        let local = known_folder(&FOLDERID_LocalAppData);
        Some(windows::base(profile?, roaming?, local?))
    }
    pub fn user() -> Option<UserDirs> {
        let profile = home()?;
        Some(windows::user(
            profile,
            windows::Folders {
                music: known_folder(&FOLDERID_Music),
                desktop: known_folder(&FOLDERID_Desktop),
                documents: known_folder(&FOLDERID_Documents),
                downloads: known_folder(&FOLDERID_Downloads),
                pictures: known_folder(&FOLDERID_Pictures),
                public: known_folder(&FOLDERID_Public),
                templates: known_folder(&FOLDERID_Templates),
                videos: known_folder(&FOLDERID_Videos),
            },
        ))
    }
    pub fn project_path(_qualifier: &str, organization: &str, application: &str) -> PathBuf {
        windows::project_path(organization, application)
    }
    pub fn project(project_path: PathBuf) -> Option<ProjectDirs> {
        let local = known_folder(&FOLDERID_LocalAppData);
        let roaming = known_folder(&FOLDERID_RoamingAppData);
        Some(windows::project(&local?, &roaming?, project_path))
    }
}

#[cfg(not(any(unix, windows)))]
mod sys {
    use super::{BaseDirs, ProjectDirs, UserDirs};
    use std::path::PathBuf;

    pub fn home() -> Option<PathBuf> {
        None
    }
    pub fn base() -> Option<BaseDirs> {
        None
    }
    pub fn user() -> Option<UserDirs> {
        None
    }
    pub fn project_path(_qualifier: &str, _organization: &str, application: &str) -> PathBuf {
        PathBuf::from(application)
    }
    pub fn project(_project_path: PathBuf) -> Option<ProjectDirs> {
        None
    }
}

#[cfg(unix)]
mod unix_home {
    use std::ffi::{CStr, OsString};
    use std::os::unix::ffi::OsStringExt;
    use std::path::PathBuf;

    /// `$HOME` when set and non-empty, else the passwd entry's directory.
    pub fn home() -> Option<PathBuf> {
        std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .or_else(passwd_home)
            .map(PathBuf::from)
    }

    /// The current user's home from `getpwuid_r`, `None` when empty. The
    /// buffer grows on `ERANGE` (dirs-sys gives up there instead).
    fn passwd_home() -> Option<OsString> {
        // SAFETY: sysconf has no preconditions.
        let suggested = unsafe { libc::sysconf(libc::_SC_GETPW_R_SIZE_MAX) };
        let mut size = usize::try_from(suggested).unwrap_or(512).max(512);
        loop {
            let mut buf = vec![0 as libc::c_char; size];
            // SAFETY: passwd is plain old data; all-zero is a valid value.
            let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
            let mut found: *mut libc::passwd = std::ptr::null_mut();
            // SAFETY: every pointer is valid for the call and `buf` really
            // has `buf.len()` bytes; getpwuid_r fills `entry` with pointers
            // into `buf`, which outlives their use below.
            let status = unsafe {
                libc::getpwuid_r(
                    libc::getuid(),
                    &mut entry,
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut found,
                )
            };
            if status == libc::ERANGE && size < 1 << 20 {
                size *= 2;
                continue;
            }
            if status != 0 || found.is_null() || entry.pw_dir.is_null() {
                return None;
            }
            // SAFETY: on success `pw_dir` points to a NUL-terminated string
            // in `buf`, which is still alive.
            let dir = unsafe { CStr::from_ptr(entry.pw_dir) }.to_bytes();
            return (!dir.is_empty()).then(|| OsString::from_vec(dir.to_vec()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_on_a_desktop_host() {
        let base = BaseDirs::new().expect("home directory");
        assert!(base.home_dir().is_absolute());
        let project = ProjectDirs::from("dev", "bruhs", "bruhs-ai").expect("project dirs");
        assert!(project.data_local_dir().starts_with(base.data_local_dir()));
        assert_eq!(home_dir().as_deref(), Some(base.home_dir()));
        assert_eq!(
            UserDirs::new().expect("user dirs").home_dir(),
            base.home_dir()
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_project_is_bundle_style() {
        let project = ProjectDirs::from("dev", "bruhs", "bruhs-ai").expect("project dirs");
        assert!(project
            .data_local_dir()
            .ends_with("Library/Application Support/dev.bruhs.bruhs-ai"));
    }
}
