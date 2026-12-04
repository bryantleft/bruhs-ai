//! Parity: `bruhs_os` (dirs, which, locale) against `directories` 6.0.0,
//! `which` 8.0.6 and `sys-locale` 0.3.2 on this machine, under environment
//! permutations, plus the pure Linux/macOS/Windows path rules against a
//! table written from `directories`' sources (they cannot run on another
//! OS than their own).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::common::{Rng, Tally};
use bruhs_os::dirs::rules::{self, Xdg};

/// Sets (or with `None` removes) an environment variable for the rest of the
/// run; the harness is single-threaded.
fn set(name: &str, value: Option<&OsStr>) {
    match value {
        Some(value) => std::env::set_var(name, value),
        None => std::env::remove_var(name),
    }
}

/// Runs `body` with `vars` set, then restores them.
fn with_env(vars: &[(&str, Option<&OsStr>)], body: impl FnOnce()) {
    let saved: Vec<(String, Option<OsString>)> = vars
        .iter()
        .map(|(name, _)| (name.to_string(), std::env::var_os(name)))
        .collect();
    for (name, value) in vars {
        set(name, *value);
    }
    body();
    for (name, value) in saved {
        set(&name, value.as_deref());
    }
}

fn dirs_live(t: &mut Tally, label: &str) {
    let theirs = directories::BaseDirs::new().map(|d| {
        vec![
            Some(d.home_dir().to_path_buf()),
            Some(d.cache_dir().to_path_buf()),
            Some(d.config_dir().to_path_buf()),
            Some(d.config_local_dir().to_path_buf()),
            Some(d.data_dir().to_path_buf()),
            Some(d.data_local_dir().to_path_buf()),
            d.executable_dir().map(Path::to_path_buf),
            Some(d.preference_dir().to_path_buf()),
            d.runtime_dir().map(Path::to_path_buf),
            d.state_dir().map(Path::to_path_buf),
        ]
    });
    let ours = bruhs_os::BaseDirs::new().map(|d| {
        vec![
            Some(d.home_dir().to_path_buf()),
            Some(d.cache_dir().to_path_buf()),
            Some(d.config_dir().to_path_buf()),
            Some(d.config_local_dir().to_path_buf()),
            Some(d.data_dir().to_path_buf()),
            Some(d.data_local_dir().to_path_buf()),
            d.executable_dir().map(Path::to_path_buf),
            Some(d.preference_dir().to_path_buf()),
            d.runtime_dir().map(Path::to_path_buf),
            d.state_dir().map(Path::to_path_buf),
        ]
    });
    t.eq(format!("BaseDirs {label}"), theirs, ours);

    let theirs = directories::UserDirs::new().map(|d| {
        vec![
            Some(d.home_dir().to_path_buf()),
            d.audio_dir().map(Path::to_path_buf),
            d.desktop_dir().map(Path::to_path_buf),
            d.document_dir().map(Path::to_path_buf),
            d.download_dir().map(Path::to_path_buf),
            d.font_dir().map(Path::to_path_buf),
            d.picture_dir().map(Path::to_path_buf),
            d.public_dir().map(Path::to_path_buf),
            d.template_dir().map(Path::to_path_buf),
            d.video_dir().map(Path::to_path_buf),
        ]
    });
    let ours = bruhs_os::UserDirs::new().map(|d| {
        vec![
            Some(d.home_dir().to_path_buf()),
            d.audio_dir().map(Path::to_path_buf),
            d.desktop_dir().map(Path::to_path_buf),
            d.document_dir().map(Path::to_path_buf),
            d.download_dir().map(Path::to_path_buf),
            d.font_dir().map(Path::to_path_buf),
            d.picture_dir().map(Path::to_path_buf),
            d.public_dir().map(Path::to_path_buf),
            d.template_dir().map(Path::to_path_buf),
            d.video_dir().map(Path::to_path_buf),
        ]
    });
    t.eq(format!("UserDirs {label}"), theirs, ours);

    for (q, o, a) in [
        ("dev", "bruhs", "bruhs-ai"),
        ("", "", "app"),
        ("com.example", "Foo Corp", "Bar App"),
        ("org", "", "  Spaced  Name "),
        ("io", "ÜnÏcode Org", "ÄPP\tTab"),
        ("", "Org", ""),
    ] {
        let theirs = directories::ProjectDirs::from(q, o, a).map(|d| {
            vec![
                Some(d.project_path().to_path_buf()),
                Some(d.cache_dir().to_path_buf()),
                Some(d.config_dir().to_path_buf()),
                Some(d.config_local_dir().to_path_buf()),
                Some(d.data_dir().to_path_buf()),
                Some(d.data_local_dir().to_path_buf()),
                Some(d.preference_dir().to_path_buf()),
                d.runtime_dir().map(Path::to_path_buf),
                d.state_dir().map(Path::to_path_buf),
            ]
        });
        let ours = bruhs_os::ProjectDirs::from(q, o, a).map(|d| {
            vec![
                Some(d.project_path().to_path_buf()),
                Some(d.cache_dir().to_path_buf()),
                Some(d.config_dir().to_path_buf()),
                Some(d.config_local_dir().to_path_buf()),
                Some(d.data_dir().to_path_buf()),
                Some(d.data_local_dir().to_path_buf()),
                Some(d.preference_dir().to_path_buf()),
                d.runtime_dir().map(Path::to_path_buf),
                d.state_dir().map(Path::to_path_buf),
            ]
        });
        t.eq(
            format!("ProjectDirs({q:?},{o:?},{a:?}) {label}"),
            theirs,
            ours,
        );
    }
}

/// `directories` on this machine under HOME and XDG permutations (HOME
/// unset or empty falls back to the passwd entry on both).
fn dirs(rng: &mut Rng) -> Tally {
    let mut t = Tally::new("directories: live");
    let homes: Vec<Option<OsString>> = vec![
        std::env::var_os("HOME"),
        None,
        Some("".into()),
        Some("/tmp/parity home".into()),
        Some("relative/home".into()),
        Some("/trailing/".into()),
        Some("/ünï/cødé".into()),
        Some("/".into()),
    ];
    let xdg_values: Vec<Option<OsString>> = vec![
        None,
        Some("".into()),
        Some("/abs/xdg".into()),
        Some("rel/xdg".into()),
        Some("~/tilde".into()),
    ];
    let xdg_names = [
        "XDG_CACHE_HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_BIN_HOME",
        "XDG_RUNTIME_DIR",
    ];
    for home in &homes {
        for _ in 0..12 {
            let xdg: Vec<(&str, Option<&OsStr>)> = xdg_names
                .iter()
                .map(|name| (*name, rng.pick(&xdg_values).as_deref()))
                .collect();
            let mut vars = xdg.clone();
            vars.push(("HOME", home.as_deref()));
            with_env(&vars, || {
                dirs_live(&mut t, &format!("HOME={home:?} {xdg:?}"))
            });
        }
    }
    t
}

/// The pure rules against expectations written from `directories`' lin.rs,
/// mac.rs and win.rs and `dirs-sys`' user-dirs parser.
fn rules_table() -> Tally {
    let mut t = Tally::new("directories: rules table");
    let os = |s: &str| Some(OsString::from(s));
    let home = PathBuf::from("/home/u");

    // Linux defaults and overrides.
    let cases: Vec<(Xdg, [&str; 6])> = vec![
        (
            Xdg::default(),
            [
                "/home/u/.cache",
                "/home/u/.config",
                "/home/u/.local/share",
                "/home/u/.local/state",
                "/home/u/.local/bin",
                "",
            ],
        ),
        (
            Xdg {
                cache_home: os("/c"),
                config_home: os("/k"),
                data_home: os("/d"),
                state_home: os("/s"),
                bin_home: os("/b"),
                runtime_dir: os("/r"),
            },
            ["/c", "/k", "/d", "/s", "/b", "/r"],
        ),
        (
            Xdg {
                cache_home: os(""),
                config_home: os("rel"),
                data_home: os("./d"),
                state_home: os("~/s"),
                bin_home: os(" /b"),
                runtime_dir: os(""),
            },
            [
                "/home/u/.cache",
                "/home/u/.config",
                "/home/u/.local/share",
                "/home/u/.local/state",
                "/home/u/.local/bin",
                "",
            ],
        ),
    ];
    for (env, [cache, config, data, state, bin, runtime]) in cases {
        let base = rules::xdg::base(home.clone(), &env);
        let runtime = (!runtime.is_empty()).then(|| PathBuf::from(runtime));
        t.eq(
            format!("xdg base {env:?}"),
            (
                PathBuf::from(cache),
                PathBuf::from(config),
                PathBuf::from(config),
                PathBuf::from(config),
                PathBuf::from(data),
                PathBuf::from(data),
                Some(PathBuf::from(bin)),
                Some(PathBuf::from(state)),
                runtime.clone(),
            ),
            (
                base.cache_dir().to_path_buf(),
                base.config_dir().to_path_buf(),
                base.config_local_dir().to_path_buf(),
                base.preference_dir().to_path_buf(),
                base.data_dir().to_path_buf(),
                base.data_local_dir().to_path_buf(),
                base.executable_dir().map(Path::to_path_buf),
                base.state_dir().map(Path::to_path_buf),
                base.runtime_dir().map(Path::to_path_buf),
            ),
        );
        let project = rules::xdg::project(&home, &env, rules::xdg::project_path("Bruhs AI"));
        t.eq(
            format!("xdg project {env:?}"),
            (
                PathBuf::from(cache).join("bruhsai"),
                PathBuf::from(config).join("bruhsai"),
                PathBuf::from(data).join("bruhsai"),
                Some(PathBuf::from(state).join("bruhsai")),
                runtime.map(|r| r.join("bruhsai")),
            ),
            (
                project.cache_dir().to_path_buf(),
                project.config_dir().to_path_buf(),
                project.data_local_dir().to_path_buf(),
                project.state_dir().map(Path::to_path_buf),
                project.runtime_dir().map(Path::to_path_buf),
            ),
        );
    }
    // lin.rs trim_and_lowercase_then_replace_spaces(application, "").
    for (app, expected) in [
        ("bruhs-ai", "bruhs-ai"),
        ("Bar App", "barapp"),
        (" Bar App ", "barapp"),
        ("  Bar  App  ", "barapp"),
        ("BarApp-Foo", "barapp-foo"),
        ("ÄPP\tTab", "äpptab"),
        ("", ""),
    ] {
        t.eq(app, PathBuf::from(expected), rules::xdg::project_path(app));
    }
    // mac.rs bundle id.
    for ((q, o, a), expected) in [
        (("dev", "bruhs", "bruhs-ai"), "dev.bruhs.bruhs-ai"),
        (("", "Foo Corp", "Bar App"), "Foo-Corp.Bar-App"),
        (("com.example", "", "App"), "com.example.App"),
        (("", "", ""), ""),
        (("q", "a\tb", "c  d"), "q.a\tb.c--d"),
    ] {
        t.eq(
            (q, o, a),
            PathBuf::from(expected),
            rules::mac::project_path(q, o, a),
        );
    }
    // win.rs: PathBuf::from_iter(&[organization, application]).
    for (o, a) in [("bruhs", "bruhs-ai"), ("", "app"), ("Foo Corp", "Bar App")] {
        t.eq(
            (o, a),
            [o, a].iter().collect::<PathBuf>(),
            rules::windows::project_path(o, a),
        );
    }
    let project = rules::windows::project(Path::new("L"), Path::new("R"), "o/a".into());
    t.eq(
        "windows project",
        (
            PathBuf::from("L/o/a/cache"),
            PathBuf::from("R/o/a/config"),
            PathBuf::from("L/o/a/config"),
            PathBuf::from("R/o/a/data"),
            PathBuf::from("L/o/a/data"),
            PathBuf::from("R/o/a/config"),
        ),
        (
            project.cache_dir().to_path_buf(),
            project.config_dir().to_path_buf(),
            project.config_local_dir().to_path_buf(),
            project.data_dir().to_path_buf(),
            project.data_local_dir().to_path_buf(),
            project.preference_dir().to_path_buf(),
        ),
    );
    // dirs-sys xdg_user_dirs.rs parse_user_dirs (lines that panic there are
    // listed as notes, not cases).
    let file = b"XDG_DESKTOP_DIR=\"$HOME/Desktop\"\n \tXDG_DOWNLOAD_DIR = \"$HOME/Down\\\"loads\" \nXDG_MUSIC_DIR=\"/abs\"\nXDG_PICTURES_DIR=\"$HOME/\"\nXDG_VIDEOS_DIR=$HOME/V\nXDG_TEMPLATES_DIR=\"rel\"\nXDG_DOCUMENTS_DIR=\"/a\"\nXDG_DOCUMENTS_DIR=\"/b\"\nXDG_PUBLICSHARE_DIR=\"$HOME/p\\\\q\"\r\nXDG__DIR=\"/empty-name\"\nxdg_music_dir=\"/lower\"\nXDG_X_DIR=\"$HOME//etc\"\n";
    let named = rules::xdg::parse_user_dirs(&home, file);
    let mut got: Vec<(String, PathBuf)> = named.into_iter().collect();
    got.sort();
    let expected: Vec<(String, PathBuf)> = vec![
        ("".into(), "/empty-name".into()),
        ("DESKTOP".into(), "/home/u/Desktop".into()),
        ("DOCUMENTS".into(), "/b".into()),
        ("DOWNLOAD".into(), "/home/u/Down\"loads".into()),
        ("MUSIC".into(), "/abs".into()),
        ("X".into(), "/etc".into()),
    ];
    t.eq("user-dirs.dirs", expected, got);
    t.notes.push(
        "user-dirs.dirs lines `XDG_DIR=…` and `XDG_X_DIR=\"` panic in dirs-sys 0.5 (slice out of \
         range); bruhs-os skips them. No call site can rely on a panic."
            .into(),
    );
    t
}

fn which_case(t: &mut Tally, name: &OsStr, label: &str) {
    let theirs = which::which(name).ok();
    let ours = bruhs_os::which(name).ok();
    t.eq(format!("{name:?} {label}"), theirs, ours);
}

/// `which` on this machine for real and missing names, relative and
/// absolute paths, and PATH permutations built from a scratch directory.
fn which(rng: &mut Rng) -> Tally {
    let mut t = Tally::new("which: live");
    let scratch =
        std::env::temp_dir().join(format!("bruhs-dep-parity-which-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let dirs = ["a", "b", "c d", "x/y"];
    for dir in dirs {
        std::fs::create_dir_all(scratch.join(dir)).expect("scratch dir");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let write = |path: PathBuf, mode: u32| {
            std::fs::write(&path, "#!/bin/sh\n").expect("scratch file");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).expect("chmod");
        };
        write(scratch.join("a/tool"), 0o755);
        write(scratch.join("b/tool"), 0o755);
        write(scratch.join("a/plain"), 0o644);
        write(scratch.join("b/plain"), 0o700);
        write(scratch.join("c d/spaced"), 0o755);
        write(scratch.join("x/y/deep"), 0o755);
        write(scratch.join("a/noexec-dir-sibling"), 0o000);
        std::fs::create_dir_all(scratch.join("c d/tool")).expect("dir named like a tool");
        let _ = std::os::unix::fs::symlink(scratch.join("a/tool"), scratch.join("c d/link"));
        let _ = std::os::unix::fs::symlink(scratch.join("missing"), scratch.join("c d/dangling"));
    }
    let names: Vec<OsString> = [
        "sh",
        "ls",
        "cargo",
        "git",
        "rustc",
        "definitely-not-a-binary",
        "tool",
        "plain",
        "spaced",
        "link",
        "dangling",
        "deep",
        "x/y/deep",
        "./x/y/deep",
        "y/deep",
        "",
        ".",
        "..",
        "a",
        "/bin/sh",
        "/bin",
        "/nonexistent/tool",
        "tool/",
        "noexec-dir-sibling",
    ]
    .iter()
    .map(OsString::from)
    .chain([
        scratch.join("a/tool").into_os_string(),
        scratch.join("a/plain").into_os_string(),
    ])
    .collect();
    let original_path = std::env::var_os("PATH");
    let entries: Vec<OsString> = vec![
        scratch.join("a").into(),
        scratch.join("b").into(),
        scratch.join("c d").into(),
        scratch.join("x").into(),
        "".into(),
        "a".into(),
        "./b".into(),
        "~".into(),
        "~/nowhere".into(),
        "/nonexistent".into(),
        "/bin".into(),
        "/usr/bin".into(),
    ];
    let cwd = std::env::current_dir().expect("cwd");
    for round in 0..120 {
        let path: Option<OsString> = match round % 10 {
            0 => original_path.clone(),
            1 => None,
            2 => Some("".into()),
            _ => {
                let picked: Vec<OsString> = (0..1 + rng.below(5))
                    .map(|_| rng.pick(&entries).clone())
                    .collect();
                std::env::join_paths(picked).ok()
            }
        };
        let dir = if rng.chance(30) {
            scratch.clone()
        } else {
            cwd.clone()
        };
        std::env::set_current_dir(&dir).expect("chdir");
        with_env(&[("PATH", path.as_deref())], || {
            for name in &names {
                which_case(&mut t, name, &format!("PATH={path:?} cwd={dir:?}"));
            }
        });
    }
    std::env::set_current_dir(&cwd).expect("chdir back");
    let _ = std::fs::remove_dir_all(&scratch);
    t
}

fn locale() -> Tally {
    let mut t = Tally::new("sys-locale: live");
    let theirs: Vec<String> = sys_locale::get_locales().collect();
    t.eq("this machine", theirs, bruhs_os::preferred_languages());
    // On Linux and other Unix the result follows the POSIX variables.
    #[cfg(all(unix, not(target_vendor = "apple")))]
    {
        let values: Vec<Option<OsString>> = [
            None,
            Some(""),
            Some("en_US.UTF-8"),
            Some("fr_CA:de::en_US.UTF-8@euro"),
            Some("C"),
            Some("POSIX"),
            Some("pt_BR"),
            Some("sr_RS@latin"),
            Some("zh_Hant_TW.Big5"),
            Some(":"),
        ]
        .into_iter()
        .map(|v| v.map(OsString::from))
        .collect();
        let mut rng = Rng(7);
        for _ in 0..400 {
            let vars: Vec<(&str, Option<&OsStr>)> = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
                .iter()
                .map(|name| (*name, rng.pick(&values).as_deref()))
                .collect();
            with_env(&vars, || {
                let theirs: Vec<String> = sys_locale::get_locales().collect();
                t.eq(format!("{vars:?}"), theirs, bruhs_os::preferred_languages());
            });
        }
    }
    t
}

fn time_zone() -> Tally {
    let mut t = Tally::new("iana-time-zone: live");
    t.eq(
        "this machine",
        iana_time_zone::get_timezone().ok(),
        bruhs_time::local_zone_name(),
    );
    // macOS CoreFoundation honours TZ for the system zone, and both reset its
    // cache first, so TZ permutations exercise the same path.
    for tz in [
        None,
        Some("America/New_York"),
        Some("Europe/Berlin"),
        Some("UTC"),
        Some("Etc/GMT+5"),
        Some("Asia/Kolkata"),
        Some(""),
        Some("Invalid/Zone"),
        Some(":Asia/Tokyo"),
        Some("EST5EDT"),
        Some("America/Argentina/ComodRivadavia"),
    ] {
        with_env(&[("TZ", tz.map(OsStr::new))], || {
            t.eq(
                format!("TZ={tz:?}"),
                iana_time_zone::get_timezone().ok(),
                bruhs_time::local_zone_name(),
            );
        });
    }
    t
}

pub fn run() -> Vec<Tally> {
    let mut rng = Rng(0x05);
    vec![
        dirs(&mut rng),
        rules_table(),
        which(&mut rng),
        locale(),
        time_zone(),
    ]
}
