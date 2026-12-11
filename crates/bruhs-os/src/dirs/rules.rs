//! The path rules of each OS as pure functions of their inputs (home, the
//! XDG variables, the Known Folders, the `user-dirs.dirs` bytes), so every
//! OS's rules are testable on any host. [`super`] gathers the inputs.
//!
//! These are the rules `directories` 6 / `dirs-sys` 0.5 apply, which decide
//! where the apps keep their data: any change here moves users' files.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use super::{BaseDirs, ProjectDirs, UserDirs};

/// `Some` for an absolute path. An empty or relative value counts as unset,
/// as the XDG Base Directory spec says.
pub fn absolute(value: Option<&OsStr>) -> Option<PathBuf> {
    let path = PathBuf::from(value?);
    path.is_absolute().then_some(path)
}

/// The raw XDG variables (`None` = unset).
#[derive(Clone, Debug, Default)]
pub struct Xdg {
    pub cache_home: Option<OsString>,
    pub config_home: Option<OsString>,
    pub data_home: Option<OsString>,
    pub state_home: Option<OsString>,
    pub bin_home: Option<OsString>,
    pub runtime_dir: Option<OsString>,
}

impl Xdg {
    fn base(value: &Option<OsString>, home: &Path, fallback: &str) -> PathBuf {
        absolute(value.as_deref()).unwrap_or_else(|| home.join(fallback))
    }
    fn cache(&self, home: &Path) -> PathBuf {
        Self::base(&self.cache_home, home, ".cache")
    }
    fn config(&self, home: &Path) -> PathBuf {
        Self::base(&self.config_home, home, ".config")
    }
    fn data(&self, home: &Path) -> PathBuf {
        Self::base(&self.data_home, home, ".local/share")
    }
    fn state(&self, home: &Path) -> PathBuf {
        Self::base(&self.state_home, home, ".local/state")
    }
    fn bin(&self, home: &Path) -> PathBuf {
        Self::base(&self.bin_home, home, ".local/bin")
    }
    fn runtime(&self) -> Option<PathBuf> {
        absolute(self.runtime_dir.as_deref())
    }
}

/// Linux and the other XDG systems.
pub mod xdg {
    use super::*;

    pub fn base(home: PathBuf, env: &Xdg) -> BaseDirs {
        let config = env.config(&home);
        let data = env.data(&home);
        BaseDirs {
            cache: env.cache(&home),
            config_local: config.clone(),
            preference: config.clone(),
            config,
            data_local: data.clone(),
            data,
            executable: Some(env.bin(&home)),
            runtime: env.runtime(),
            state: Some(env.state(&home)),
            home,
        }
    }

    /// The application name, lowercased, with its whitespace removed.
    pub fn project_path(application: &str) -> PathBuf {
        PathBuf::from(
            application
                .split_whitespace()
                .map(str::to_lowercase)
                .collect::<String>(),
        )
    }

    pub fn project(home: &Path, env: &Xdg, project_path: PathBuf) -> ProjectDirs {
        let config = env.config(home).join(&project_path);
        let data = env.data(home).join(&project_path);
        ProjectDirs {
            cache: env.cache(home).join(&project_path),
            config_local: config.clone(),
            preference: config.clone(),
            config,
            data_local: data.clone(),
            data,
            runtime: env.runtime().map(|dir| dir.join(&project_path)),
            state: Some(env.state(home).join(&project_path)),
            project_path,
        }
    }

    /// Where `user-dirs.dirs` lives.
    pub fn user_dirs_file(home: &Path, env: &Xdg) -> PathBuf {
        env.config(home).join("user-dirs.dirs")
    }

    /// `user_dirs` is the content of [`user_dirs_file`] (empty when unreadable).
    pub fn user(home: PathBuf, env: &Xdg, user_dirs: &[u8]) -> UserDirs {
        let mut named = parse_user_dirs(&home, user_dirs);
        UserDirs {
            audio: named.remove("MUSIC"),
            desktop: named.remove("DESKTOP"),
            document: named.remove("DOCUMENTS"),
            download: named.remove("DOWNLOAD"),
            font: Some(env.data(&home).join("fonts")),
            picture: named.remove("PICTURES"),
            public: named.remove("PUBLICSHARE"),
            template: named.remove("TEMPLATES"),
            video: named.remove("VIDEOS"),
            home,
        }
    }

    /// The `XDG_<NAME>_DIR="…"` lines that `xdg-user-dirs-update` writes,
    /// by `<NAME>`; a later line wins. Only double-quoted values that are
    /// `$HOME/…` or absolute count, and `"$HOME/"` (a disabled directory)
    /// is skipped. Backslash escapes keep the escaped byte.
    ///
    /// Two lines that make `dirs-sys` panic (a slice out of range) are
    /// skipped instead: the key `XDG_DIR` and a value of a single `"`.
    pub fn parse_user_dirs(home: &Path, bytes: &[u8]) -> HashMap<String, PathBuf> {
        let mut found = HashMap::new();
        for line in bytes.split(|b| *b == b'\n') {
            let Some(eq) = line.iter().position(|b| *b == b'=') else {
                continue;
            };
            let key = trim_blank(&line[..eq]);
            let Some(name) = key
                .strip_prefix(b"XDG_")
                .and_then(|rest| rest.strip_suffix(b"_DIR"))
                .and_then(|name| std::str::from_utf8(name).ok())
            else {
                continue;
            };
            let value = trim_blank(&line[eq + 1..]);
            let Some(value) = value
                .strip_prefix(b"\"")
                .and_then(|value| value.strip_suffix(b"\""))
            else {
                continue;
            };
            let path = if value == b"$HOME/" {
                continue;
            } else if let Some(relative) = value.strip_prefix(b"$HOME/") {
                let mut path = home.to_path_buf();
                path.push(bytes_to_os(&unescape(relative)));
                path
            } else if value.first() == Some(&b'/') {
                PathBuf::from(bytes_to_os(&unescape(value)))
            } else {
                continue;
            };
            found.insert(name.to_owned(), path);
        }
        found
    }

    fn trim_blank(bytes: &[u8]) -> &[u8] {
        let blank = |b: &u8| *b == b' ' || *b == b'\t';
        let start = bytes.iter().position(|b| !blank(b)).unwrap_or(bytes.len());
        let end = bytes
            .iter()
            .rposition(|b| !blank(b))
            .map_or(start, |i| i + 1);
        &bytes[start..end.max(start)]
    }

    fn unescape(escaped: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(escaped.len());
        let mut bytes = escaped.iter();
        while let Some(&b) = bytes.next() {
            if b == b'\\' {
                out.extend(bytes.next());
            } else {
                out.push(b);
            }
        }
        out
    }

    #[cfg(unix)]
    fn bytes_to_os(bytes: &[u8]) -> OsString {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(bytes.to_vec())
    }

    /// Hosts without byte paths only run these rules in tests.
    #[cfg(not(unix))]
    fn bytes_to_os(bytes: &[u8]) -> OsString {
        OsString::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// macOS.
pub mod mac {
    use super::*;

    pub fn base(home: PathBuf) -> BaseDirs {
        let support = home.join("Library/Application Support");
        BaseDirs {
            cache: home.join("Library/Caches"),
            config: support.clone(),
            config_local: support.clone(),
            data: support.clone(),
            data_local: support,
            executable: None,
            preference: home.join("Library/Preferences"),
            runtime: None,
            state: None,
            home,
        }
    }

    /// A bundle-identifier-style name: `qualifier.organization.application`
    /// with spaces turned into `-` and empty parts left out.
    pub fn project_path(qualifier: &str, organization: &str, application: &str) -> PathBuf {
        let organization = organization.replace(' ', "-");
        let application = application.replace(' ', "-");
        let parts: Vec<&str> = [qualifier, &organization, &application]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        PathBuf::from(parts.join("."))
    }

    pub fn project(home: &Path, project_path: PathBuf) -> ProjectDirs {
        let support = home.join("Library/Application Support").join(&project_path);
        ProjectDirs {
            cache: home.join("Library/Caches").join(&project_path),
            config: support.clone(),
            config_local: support.clone(),
            data: support.clone(),
            data_local: support,
            preference: home.join("Library/Preferences").join(&project_path),
            runtime: None,
            state: None,
            project_path,
        }
    }

    pub fn user(home: PathBuf) -> UserDirs {
        UserDirs {
            audio: Some(home.join("Music")),
            desktop: Some(home.join("Desktop")),
            document: Some(home.join("Documents")),
            download: Some(home.join("Downloads")),
            font: Some(home.join("Library/Fonts")),
            picture: Some(home.join("Pictures")),
            public: Some(home.join("Public")),
            template: None,
            video: Some(home.join("Movies")),
            home,
        }
    }
}

/// Windows, from the Known Folders.
pub mod windows {
    use super::*;

    /// `FOLDERID_RoamingAppData` and `FOLDERID_LocalAppData`.
    pub fn base(profile: PathBuf, roaming: PathBuf, local: PathBuf) -> BaseDirs {
        BaseDirs {
            home: profile,
            cache: local.clone(),
            config: roaming.clone(),
            config_local: local.clone(),
            data_local: local,
            preference: roaming.clone(),
            data: roaming,
            executable: None,
            runtime: None,
            state: None,
        }
    }

    /// `organization\application`; the qualifier is not used.
    pub fn project_path(organization: &str, application: &str) -> PathBuf {
        [organization, application].iter().collect()
    }

    pub fn project(local: &Path, roaming: &Path, project_path: PathBuf) -> ProjectDirs {
        let local = local.join(&project_path);
        let roaming = roaming.join(&project_path);
        let config = roaming.join("config");
        ProjectDirs {
            cache: local.join("cache"),
            config_local: local.join("config"),
            data: roaming.join("data"),
            data_local: local.join("data"),
            preference: config.clone(),
            config,
            runtime: None,
            state: None,
            project_path,
        }
    }

    /// The user folders, each from its Known Folder.
    #[derive(Clone, Debug, Default)]
    pub struct Folders {
        pub music: Option<PathBuf>,
        pub desktop: Option<PathBuf>,
        pub documents: Option<PathBuf>,
        pub downloads: Option<PathBuf>,
        pub pictures: Option<PathBuf>,
        pub public: Option<PathBuf>,
        pub templates: Option<PathBuf>,
        pub videos: Option<PathBuf>,
    }

    pub fn user(profile: PathBuf, folders: Folders) -> UserDirs {
        UserDirs {
            home: profile,
            audio: folders.music,
            desktop: folders.desktop,
            document: folders.documents,
            download: folders.downloads,
            font: None,
            picture: folders.pictures,
            public: folders.public,
            template: folders.templates,
            video: folders.videos,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(value: &str) -> Option<OsString> {
        Some(OsString::from(value))
    }

    #[test]
    fn xdg_defaults_hang_off_home() {
        let dirs = xdg::base(PathBuf::from("/home/u"), &Xdg::default());
        assert_eq!(dirs.cache_dir(), Path::new("/home/u/.cache"));
        assert_eq!(dirs.config_dir(), Path::new("/home/u/.config"));
        assert_eq!(dirs.config_local_dir(), Path::new("/home/u/.config"));
        assert_eq!(dirs.preference_dir(), Path::new("/home/u/.config"));
        assert_eq!(dirs.data_dir(), Path::new("/home/u/.local/share"));
        assert_eq!(dirs.data_local_dir(), Path::new("/home/u/.local/share"));
        assert_eq!(dirs.state_dir(), Some(Path::new("/home/u/.local/state")));
        assert_eq!(dirs.executable_dir(), Some(Path::new("/home/u/.local/bin")));
        assert_eq!(dirs.runtime_dir(), None);
    }

    #[test]
    fn xdg_variables_count_only_when_absolute() {
        let env = Xdg {
            cache_home: os("/c"),
            config_home: os("relative/config"),
            data_home: os(""),
            state_home: os("/s/"),
            bin_home: os("./bin"),
            runtime_dir: os("/run/user/1"),
        };
        let dirs = xdg::base(PathBuf::from("/h"), &env);
        assert_eq!(dirs.cache_dir(), Path::new("/c"));
        assert_eq!(dirs.config_dir(), Path::new("/h/.config"));
        assert_eq!(dirs.data_dir(), Path::new("/h/.local/share"));
        assert_eq!(dirs.state_dir(), Some(Path::new("/s/")));
        assert_eq!(dirs.executable_dir(), Some(Path::new("/h/.local/bin")));
        assert_eq!(dirs.runtime_dir(), Some(Path::new("/run/user/1")));

        let project = xdg::project(Path::new("/h"), &env, xdg::project_path("Bruhs AI"));
        assert_eq!(project.project_path(), Path::new("bruhsai"));
        assert_eq!(project.cache_dir(), Path::new("/c/bruhsai"));
        assert_eq!(project.config_dir(), Path::new("/h/.config/bruhsai"));
        assert_eq!(
            project.data_local_dir(),
            Path::new("/h/.local/share/bruhsai")
        );
        assert_eq!(
            project.runtime_dir(),
            Some(Path::new("/run/user/1/bruhsai"))
        );
        assert_eq!(project.state_dir(), Some(Path::new("/s/bruhsai")));
    }

    #[test]
    fn xdg_project_path_lowercases_and_drops_whitespace() {
        assert_eq!(xdg::project_path("bruhs-ai"), Path::new("bruhs-ai"));
        assert_eq!(xdg::project_path("  Bar  App "), Path::new("barapp"));
        assert_eq!(xdg::project_path("ÉCOLE\tX"), Path::new("écolex"));
        assert_eq!(xdg::project_path(""), Path::new(""));
    }

    #[test]
    fn user_dirs_file_parsing() {
        let file = br#"
# comment
XDG_DESKTOP_DIR="$HOME/Desktop"
  XDG_DOWNLOAD_DIR =	"$HOME/Down\"loads"
XDG_MUSIC_DIR="/abs/music"
XDG_PICTURES_DIR="$HOME/"
XDG_VIDEOS_DIR=$HOME/Videos
XDG_TEMPLATES_DIR="relative"
XDG_DIR="/x"
XDG_PUBLICSHARE_DIR="
XDG_DOCUMENTS_DIR="/first"
XDG_DOCUMENTS_DIR="/second"
"#;
        let named = xdg::parse_user_dirs(Path::new("/h"), file);
        assert_eq!(named["DESKTOP"], Path::new("/h/Desktop"));
        assert_eq!(named["DOWNLOAD"], Path::new("/h/Down\"loads"));
        assert_eq!(named["MUSIC"], Path::new("/abs/music"));
        assert_eq!(named["DOCUMENTS"], Path::new("/second"));
        for skipped in ["PICTURES", "VIDEOS", "TEMPLATES", "", "PUBLICSHARE"] {
            assert!(!named.contains_key(skipped), "{skipped}");
        }

        let user = xdg::user(PathBuf::from("/h"), &Xdg::default(), file);
        assert_eq!(user.download_dir(), Some(Path::new("/h/Down\"loads")));
        assert_eq!(user.font_dir(), Some(Path::new("/h/.local/share/fonts")));
        assert_eq!(user.picture_dir(), None);
        assert_eq!(
            xdg::user_dirs_file(Path::new("/h"), &Xdg::default()),
            Path::new("/h/.config/user-dirs.dirs")
        );
    }

    #[test]
    fn mac_paths() {
        let base = mac::base(PathBuf::from("/Users/u"));
        assert_eq!(
            base.data_dir(),
            Path::new("/Users/u/Library/Application Support")
        );
        assert_eq!(base.cache_dir(), Path::new("/Users/u/Library/Caches"));
        assert_eq!(
            base.preference_dir(),
            Path::new("/Users/u/Library/Preferences")
        );
        let path = mac::project_path("dev", "bruhs", "bruhs-ai");
        assert_eq!(path, Path::new("dev.bruhs.bruhs-ai"));
        assert_eq!(
            mac::project_path("", "Foo Corp", "Bar App"),
            Path::new("Foo-Corp.Bar-App")
        );
        let project = mac::project(Path::new("/Users/u"), path);
        assert_eq!(
            project.data_local_dir(),
            Path::new("/Users/u/Library/Application Support/dev.bruhs.bruhs-ai")
        );
        assert_eq!(
            mac::user(PathBuf::from("/Users/u")).download_dir(),
            Some(Path::new("/Users/u/Downloads"))
        );
    }

    #[test]
    fn windows_paths() {
        let path = windows::project_path("bruhs", "bruhs-ai");
        assert_eq!(path, Path::new("bruhs").join("bruhs-ai"));
        let project = windows::project(Path::new("L"), Path::new("R"), path.clone());
        assert_eq!(
            project.data_local_dir(),
            Path::new("L").join(&path).join("data")
        );
        assert_eq!(project.data_dir(), Path::new("R").join(&path).join("data"));
        assert_eq!(
            project.config_dir(),
            Path::new("R").join(&path).join("config")
        );
        assert_eq!(
            project.cache_dir(),
            Path::new("L").join(&path).join("cache")
        );
        let base = windows::base("P".into(), "R".into(), "L".into());
        assert_eq!(base.data_dir(), Path::new("R"));
        assert_eq!(base.data_local_dir(), Path::new("L"));
        assert_eq!(base.home_dir(), Path::new("P"));
    }
}
