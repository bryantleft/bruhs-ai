//! The machine's own zone.
//!
//! On Unix this reads what the C library would: the `TZ` variable (empty
//! means UTC; `:path`, a path or a zone name under the system zoneinfo
//! directories; otherwise a POSIX TZ string), and without `TZ`,
//! `/etc/localtime`. Rules come from the system's own files, so the machine
//! zone follows OS tz updates. When none of that works, the zone named by
//! the OS ([`super::local_zone_name`]) is looked up in the system files and then in
//! the embedded database, and failing that the zone is UTC.
//!
//! Windows has no zoneinfo files: the OS zone name is looked up in the
//! embedded database. On wasm32 the machine zone is UTC.
//!
//! The result is cached and rechecked at most once a second, when `TZ` or
//! `/etc/localtime`'s modification time changes.

use super::tzif::Rules;

#[cfg(not(target_arch = "wasm32"))]
mod detect {
    use std::sync::Mutex;
    use std::time::{Duration, SystemTime};

    use super::Rules;

    #[derive(PartialEq, Eq)]
    enum Source {
        Variable(String),
        LocalTime(Option<SystemTime>),
    }

    struct Cache {
        rules: &'static Rules,
        source: Source,
        checked: SystemTime,
    }

    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

    fn source() -> Source {
        match std::env::var("TZ") {
            Ok(value) => Source::Variable(value),
            Err(_) => Source::LocalTime(
                std::fs::symlink_metadata("/etc/localtime")
                    .and_then(|meta| meta.modified())
                    .ok(),
            ),
        }
    }

    #[cfg(unix)]
    fn read_system_zone(name: &str) -> Option<Rules> {
        const DIRECTORIES: [&str; 4] = [
            "/usr/share/zoneinfo",
            "/share/zoneinfo",
            "/etc/zoneinfo",
            "/usr/share/lib/zoneinfo",
        ];
        let path = std::path::Path::new(name);
        if path.is_absolute() {
            return Rules::from_tzif(&std::fs::read(path).ok()?);
        }
        DIRECTORIES
            .iter()
            .find_map(|directory| std::fs::read(std::path::Path::new(directory).join(path)).ok())
            .and_then(|bytes| Rules::from_tzif(&bytes))
    }

    #[cfg(not(unix))]
    fn read_system_zone(_name: &str) -> Option<Rules> {
        None
    }

    #[cfg(unix)]
    fn from_source(source: &Source) -> Option<Rules> {
        match source {
            Source::Variable(value) if value.is_empty() => Some(Rules::fixed(0, "UTC")),
            Source::Variable(value) if value == "localtime" => {
                Rules::from_tzif(&std::fs::read("/etc/localtime").ok()?)
            }
            Source::Variable(value) => match value.strip_prefix(':') {
                Some(path) => read_system_zone(path),
                None => read_system_zone(value).or_else(|| Rules::from_tz_string(value.as_str())),
            },
            Source::LocalTime(_) => Rules::from_tzif(&std::fs::read("/etc/localtime").ok()?),
        }
    }

    #[cfg(not(unix))]
    fn from_source(_source: &Source) -> Option<Rules> {
        None
    }

    fn leaked(rules: Rules) -> &'static Rules {
        // A zone is leaked once per change of the machine zone, which a
        // process sees a handful of times at most; zones are Copy handles.
        Box::leak(Box::new(rules))
    }

    fn named_by_os() -> Option<&'static Rules> {
        let name = super::super::local_zone_name()?;
        read_system_zone(&name)
            .map(leaked)
            .or_else(|| super::super::db::lookup(&name).map(|(_, rules)| rules))
    }

    fn utc() -> &'static Rules {
        static UTC: std::sync::OnceLock<Rules> = std::sync::OnceLock::new();
        UTC.get_or_init(|| Rules::fixed(0, "UTC"))
    }

    fn current(source: &Source) -> &'static Rules {
        from_source(source)
            .map(leaked)
            .or_else(named_by_os)
            .unwrap_or_else(utc)
    }

    pub(crate) fn rules() -> &'static Rules {
        let now = SystemTime::now();
        let mut cache = CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let fresh = cache.as_ref().is_some_and(|cache| {
            now.duration_since(cache.checked)
                .is_ok_and(|age| age < Duration::from_secs(1))
        });
        if !fresh {
            let source = source();
            let rules = match cache.take() {
                Some(old) if old.source == source => old.rules,
                _ => current(&source),
            };
            *cache = Some(Cache {
                rules,
                source,
                checked: now,
            });
        }
        let rules = cache.as_ref().map_or_else(utc, |cache| cache.rules);
        drop(cache);
        rules
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use detect::rules;

#[cfg(target_arch = "wasm32")]
pub(crate) fn rules() -> &'static Rules {
    static UTC: std::sync::OnceLock<Rules> = std::sync::OnceLock::new();
    UTC.get_or_init(|| Rules::fixed(0, "UTC"))
}
