//! Starting helper programs (git, gh, provider CLIs) from the app.
//!
//! On Windows a bare program name only finds `name.exe`: Rust's `Command`
//! appends `.exe` and never reads `PATHEXT`. npm installs CLIs such as
//! `codex`, `grok` and `opencode` as `name.cmd` shims, so `Command::new("codex")`
//! fails with `NotFound` even with Codex on `PATH`. [`background_command`]
//! resolves the name the way `cmd.exe` would, and runs an npm shim's script
//! with `node` directly, without `cmd.exe` and its argument limits.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::Command;

/// How to start a program: `program`, then `args` before the caller's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl Launch {
    fn plain(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
        }
    }
}

/// How to start `program`. Elsewhere than Windows this is `program` as given,
/// which the OS looks up on `PATH`.
pub fn resolve_program(program: &OsStr) -> Launch {
    #[cfg(windows)]
    {
        windows_lookup::Lookup::from_env().resolve(program)
    }
    #[cfg(not(windows))]
    {
        Launch::plain(program)
    }
}

/// The first `name` on `path`, as found (not canonicalized). On Windows this
/// also tries each `PATHEXT` extension, then npm's global folder and
/// `%USERPROFILE%\.local\bin`, where an installer that finished after Bruhs
/// started puts CLIs the running app's `PATH` does not list yet.
pub fn find_program(name: &str, path: Option<&OsString>) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut lookup = windows_lookup::Lookup::from_env();
        lookup.path = path
            .map(std::env::split_paths)
            .into_iter()
            .flatten()
            .collect();
        lookup.find(std::path::Path::new(name))
    }
    #[cfg(not(windows))]
    {
        std::env::split_paths(path?)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    }
}

/// Configure a background command to run without a Windows console window,
/// with `program` resolved by [`resolve_program`].
pub fn background_command(program: impl AsRef<OsStr>) -> Command {
    let launch = resolve_program(program.as_ref());
    let mut command = Command::new(&launch.program);
    command.args(&launch.args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// [`background_command`] for Tokio.
pub fn background_tokio_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    tokio::process::Command::from(background_command(program))
}

/// Windows program lookup. Built on every platform under test, so the rules
/// are checked on macOS and Linux too.
#[cfg(any(windows, test))]
mod windows_lookup {
    use super::Launch;
    use std::ffi::OsStr;
    use std::io::Read;
    use std::path::{Path, PathBuf};

    /// npm shims are a few hundred bytes; anything larger is not one.
    const MAX_SHIM_BYTES: u64 = 16 * 1024;

    pub(super) struct Lookup {
        pub(super) path: Vec<PathBuf>,
        pub(super) pathext: Vec<String>,
        /// Searched after `path`.
        pub(super) fallback: Vec<PathBuf>,
    }

    impl Lookup {
        #[cfg(windows)]
        pub(super) fn from_env() -> Self {
            /// What `cmd.exe` uses when `PATHEXT` is unset.
            const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";
            let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
            let pathext = var("PATHEXT")
                .and_then(|value| value.into_string().ok())
                .unwrap_or_else(|| DEFAULT_PATHEXT.into());
            let mut fallback = Vec::new();
            if let Some(appdata) = var("APPDATA") {
                fallback.push(PathBuf::from(appdata).join("npm"));
            }
            if let Some(home) = var("USERPROFILE") {
                fallback.push(PathBuf::from(home).join(".local").join("bin"));
            }
            Self {
                path: var("PATH")
                    .map(|path| std::env::split_paths(&path).collect())
                    .unwrap_or_default(),
                pathext: split_pathext(&pathext),
                fallback,
            }
        }

        pub(super) fn resolve(&self, program: &OsStr) -> Launch {
            let given = Path::new(program);
            let found = if given.is_absolute() || given.components().count() > 1 {
                Some(given.to_path_buf())
            } else {
                self.find(given)
            };
            match found {
                Some(path) => self.launch_for(path),
                None => Launch::plain(program),
            }
        }

        /// The first `name` in a `PATH` folder, then in a fallback folder.
        /// A name without an extension only matches with one of `PATHEXT`'s,
        /// so npm's extensionless `sh` shim beside `name.cmd` is skipped.
        pub(super) fn find(&self, name: &Path) -> Option<PathBuf> {
            let has_extension = name.extension().is_some();
            self.path
                .iter()
                .chain(&self.fallback)
                .filter(|dir| !dir.as_os_str().is_empty())
                .find_map(|dir| {
                    let exact = has_extension
                        .then(|| dir.join(name))
                        .filter(|candidate| candidate.is_file());
                    exact.or_else(|| {
                        self.pathext.iter().find_map(|extension| {
                            // Windows matches either case; npm writes lowercase.
                            [extension.to_ascii_lowercase(), extension.clone()]
                                .into_iter()
                                .find_map(|extension| {
                                    let mut file = name.as_os_str().to_owned();
                                    file.push(extension);
                                    let candidate = dir.join(file);
                                    candidate.is_file().then_some(candidate)
                                })
                        })
                    })
                })
        }

        fn launch_for(&self, path: PathBuf) -> Launch {
            if matches!(extension(&path).as_deref(), Some("cmd" | "bat")) {
                if let Some(launch) = self.npm_shim_launch(&path) {
                    return launch;
                }
            }
            Launch::plain(path)
        }

        /// What an npm `.cmd` shim runs: its target, with `node` for a script.
        fn npm_shim_launch(&self, shim: &Path) -> Option<Launch> {
            let mut text = String::new();
            std::fs::File::open(shim)
                .ok()?
                .take(MAX_SHIM_BYTES)
                .read_to_string(&mut text)
                .ok()?;
            let dir = shim.parent()?;
            let target = npm_shim_target(&text)?
                .split(['\\', '/'])
                .filter(|part| !part.is_empty())
                .fold(dir.to_path_buf(), |path, part| path.join(part));
            if !target.is_file() {
                return None;
            }
            match extension(&target).as_deref() {
                Some("exe" | "com") => Some(Launch::plain(target)),
                Some("js" | "cjs" | "mjs") => {
                    let beside = dir.join("node.exe");
                    let node = if beside.is_file() {
                        beside
                    } else {
                        self.find(Path::new("node"))
                            .filter(|node| extension(node).as_deref() == Some("exe"))?
                    };
                    Some(Launch {
                        program: node,
                        args: vec![target.into_os_string()],
                    })
                }
                _ => None,
            }
        }
    }

    pub(super) fn split_pathext(value: &str) -> Vec<String> {
        value
            .split(';')
            .map(str::trim)
            .filter(|extension| extension.starts_with('.') && extension.len() > 1)
            .map(str::to_owned)
            .collect()
    }

    fn extension(path: &Path) -> Option<String> {
        path.extension()
            .and_then(OsStr::to_str)
            .map(str::to_ascii_lowercase)
    }

    /// The file an npm (`cmd-shim`) `.cmd` runs, relative to the shim's
    /// folder: the last `%dp0%\…` or `%~dp0\…` operand on the line that
    /// passes the arguments on (`%*`). Only shims that run `node` count.
    pub(super) fn npm_shim_target(text: &str) -> Option<&str> {
        if !text.to_ascii_lowercase().contains("node.exe") {
            return None;
        }
        let line = text
            .lines()
            .rev()
            .find(|line| line.trim_end().ends_with("%*"))?;
        line.split('"')
            .skip(1)
            .step_by(2)
            .filter_map(|quoted| {
                quoted
                    .strip_prefix("%dp0%\\")
                    .or_else(|| quoted.strip_prefix("%~dp0\\"))
            })
            .filter(|target| !target.eq_ignore_ascii_case("node.exe"))
            .last()
    }
}

#[cfg(test)]
mod tests {
    use super::windows_lookup::{npm_shim_target, split_pathext, Lookup};
    use super::Launch;
    use std::ffi::OsStr;
    use std::path::{Path, PathBuf};

    /// What `npm install -g @openai/codex` writes on Windows (cmd-shim 6).
    const CODEX_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";

    /// The shim older npm versions wrote.
    const OLD_SHIM: &str = "@IF EXIST \"%~dp0\\node.exe\" (\r\n  \"%~dp0\\node.exe\"  \"%~dp0\\node_modules\\opencode-ai\\bin\\opencode\" %*\r\n) ELSE (\r\n  @SETLOCAL\r\n  @SET PATHEXT=%PATHEXT:;.JS;=;%\r\n  node  \"%~dp0\\node_modules\\opencode-ai\\bin\\opencode.js\" %*\r\n)\r\n";

    fn touch(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn lookup(path: Vec<PathBuf>, fallback: Vec<PathBuf>) -> Lookup {
        Lookup {
            path,
            pathext: split_pathext(".COM;.EXE;.BAT;.CMD;.VBS;.JS"),
            fallback,
        }
    }

    /// The reported bug: npm's global folder has `codex.cmd`, `codex.ps1`
    /// and an extensionless `sh` script, but no `codex.exe`.
    fn npm_global(dir: &Path) {
        touch(&dir.join("codex"), "#!/bin/sh\n");
        touch(&dir.join("codex.ps1"), "#!/usr/bin/env pwsh\n");
        touch(&dir.join("codex.cmd"), CODEX_SHIM);
        touch(
            &dir.join("node_modules/@openai/codex/bin/codex.js"),
            "#!/usr/bin/env node\n",
        );
    }

    #[test]
    fn npm_shim_runs_its_script_with_node() {
        let root = bruhs_os::temp::tempdir().unwrap();
        let npm = root.path().join("npm");
        let node_dir = root.path().join("nodejs");
        npm_global(&npm);
        touch(&node_dir.join("node.exe"), "");
        let lookup = lookup(vec![node_dir.clone(), npm.clone()], Vec::new());

        assert_eq!(
            lookup.resolve(OsStr::new("codex")),
            Launch {
                program: node_dir.join("node.exe"),
                args: vec![npm
                    .join("node_modules")
                    .join("@openai")
                    .join("codex")
                    .join("bin")
                    .join("codex.js")
                    .into_os_string()],
            }
        );
    }

    #[test]
    fn node_beside_the_shim_wins() {
        let root = bruhs_os::temp::tempdir().unwrap();
        let npm = root.path().join("npm");
        npm_global(&npm);
        touch(&npm.join("node.exe"), "");
        let launch = lookup(vec![npm.clone()], Vec::new()).resolve(OsStr::new("codex"));
        assert_eq!(launch.program, npm.join("node.exe"));
    }

    #[test]
    fn shim_without_node_runs_through_the_cmd_file() {
        let root = bruhs_os::temp::tempdir().unwrap();
        let npm = root.path().join("npm");
        npm_global(&npm);
        let launch = lookup(vec![npm.clone()], Vec::new()).resolve(OsStr::new("codex"));
        assert_eq!(launch, Launch::plain(npm.join("codex.cmd")));
    }

    #[test]
    fn exe_comes_before_cmd_in_the_same_folder_and_path_order_wins() {
        let root = bruhs_os::temp::tempdir().unwrap();
        let first = root.path().join("first");
        let second = root.path().join("second");
        touch(&first.join("claude.cmd"), "@echo off\r\n");
        touch(&first.join("claude.exe"), "");
        touch(&second.join("claude.exe"), "");
        let lookup = lookup(vec![first.clone(), second], Vec::new());
        assert_eq!(
            lookup.resolve(OsStr::new("claude")),
            Launch::plain(first.join("claude.exe"))
        );
    }

    #[test]
    fn a_stale_path_still_finds_the_npm_folder() {
        let root = bruhs_os::temp::tempdir().unwrap();
        let npm = root.path().join("npm");
        npm_global(&npm);
        touch(&npm.join("node.exe"), "");
        let stale = lookup(vec![root.path().join("system32")], vec![npm.clone()]);
        assert_eq!(
            stale.resolve(OsStr::new("codex")).program,
            npm.join("node.exe")
        );
    }

    #[test]
    fn missing_programs_and_paths_stay_as_given() {
        let root = bruhs_os::temp::tempdir().unwrap();
        let lookup = lookup(vec![root.path().to_path_buf()], Vec::new());
        assert_eq!(lookup.resolve(OsStr::new("codex")), Launch::plain("codex"));
        let fixture = root.path().join("bin").join("codex");
        assert_eq!(
            lookup.resolve(fixture.as_os_str()),
            Launch::plain(fixture.clone())
        );
    }

    #[test]
    fn shim_targets_from_both_npm_formats() {
        assert_eq!(
            npm_shim_target(CODEX_SHIM),
            Some("node_modules\\@openai\\codex\\bin\\codex.js")
        );
        assert_eq!(
            npm_shim_target(OLD_SHIM),
            Some("node_modules\\opencode-ai\\bin\\opencode.js")
        );
        assert_eq!(npm_shim_target("@echo off\r\nfoo.exe %*\r\n"), None);
        assert_eq!(
            split_pathext(" .COM;;.EXE;bogus;. "),
            vec![".COM".to_string(), ".EXE".to_string()]
        );
    }
}
