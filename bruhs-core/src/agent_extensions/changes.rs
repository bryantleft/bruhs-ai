//! Share one lightweight file-version check across usage listeners per process.
//! Native and server processes both write the journal, so a local wake is
//! paired with periodic metadata checks for commits from another process.
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    fs::Metadata,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, Weak},
    time::{Duration, SystemTime},
};
use tokio::sync::{oneshot, watch, Notify};

use super::{history, journal, CONFIG_FILE};

const CHECK_INTERVAL: Duration = Duration::from_millis(350);
static SOURCES: LazyLock<Mutex<HashMap<PathBuf, Weak<Source>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) struct FileStamp {
    len: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64),
    #[cfg(unix)]
    changed: (i64, i64),
    #[cfg(windows)]
    created: u64,
}

impl FileStamp {
    pub(super) fn read(path: &Path) -> io::Result<Option<Self>> {
        match std::fs::metadata(path) {
            Ok(metadata) => Self::from_metadata(&metadata).map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn from_metadata(metadata: &Metadata) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt as _;
        #[cfg(windows)]
        use std::os::windows::fs::MetadataExt as _;

        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified()?,
            #[cfg(unix)]
            identity: (metadata.dev(), metadata.ino()),
            #[cfg(unix)]
            changed: (
                metadata.ctime().try_into().unwrap_or_default(),
                metadata.ctime_nsec().try_into().unwrap_or_default(),
            ),
            #[cfg(windows)]
            created: metadata.creation_time(),
        })
    }

    pub(super) fn len(self) -> u64 {
        self.len
    }

    pub(super) fn same_file(self, other: Self) -> bool {
        #[cfg(unix)]
        return self.identity == other.identity;
        #[cfg(windows)]
        return self.created == other.created;
        #[cfg(not(any(unix, windows)))]
        true
    }
}

/// Opaque version of the inputs to a local usage snapshot. Reads metadata only.
pub fn usage_revision_at(root: &Path) -> io::Result<String> {
    let mut hasher = DefaultHasher::new();
    for name in [journal::FILE, CONFIG_FILE, history::LEDGER] {
        FileStamp::read(&root.join(name))?.hash(&mut hasher);
    }
    Ok(format!("{:016x}", hasher.finish()))
}

struct Source {
    version: watch::Receiver<Option<String>>,
    wake: Arc<Notify>,
    _stop: oneshot::Sender<()>,
}

pub struct UsageChanges {
    _source: Arc<Source>,
    version: watch::Receiver<Option<String>>,
}

impl UsageChanges {
    /// The current version on subscription, then the latest version after each change.
    pub async fn next(&mut self) -> Option<String> {
        loop {
            if self.version.changed().await.is_err() {
                return None;
            }
            if let Some(version) = self.version.borrow_and_update().as_ref() {
                return Some(version.clone());
            }
        }
    }
}

/// Subscribe from a Tokio runtime. Dropping the last listener stops the check.
pub fn watch_usage_at(root: PathBuf) -> UsageChanges {
    let mut sources = SOURCES.lock().unwrap_or_else(|error| error.into_inner());
    sources.retain(|_, source| source.strong_count() != 0);
    let source = sources.entry(root.clone()).or_default();
    let source = source.upgrade().unwrap_or_else(|| {
        let (sender, version) = watch::channel(None);
        let (stop, stopped) = oneshot::channel();
        let wake = Arc::new(Notify::new());
        tokio::spawn(check(root, sender, wake.clone(), stopped));
        let shared = Arc::new(Source {
            version,
            wake,
            _stop: stop,
        });
        *source = Arc::downgrade(&shared);
        shared
    });
    let mut version = source.version.clone();
    version.mark_changed();
    UsageChanges {
        _source: source,
        version,
    }
}

pub(super) fn wake(root: &Path) {
    let sources = SOURCES.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(source) = sources.get(root).and_then(Weak::upgrade) {
        source.wake.notify_one();
    }
}

async fn check(
    root: PathBuf,
    sender: watch::Sender<Option<String>>,
    wake: Arc<Notify>,
    mut stopped: oneshot::Receiver<()>,
) {
    let mut tick = tokio::time::interval(CHECK_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = &mut stopped => break,
            _ = tick.tick() => {},
            _ = wake.notified() => {},
        }
        let path = root.clone();
        if let Ok(Ok(version)) = tokio::task::spawn_blocking(move || usage_revision_at(&path)).await
        {
            sender.send_if_modified(|previous| {
                if previous.as_ref() == Some(&version) {
                    return false;
                }
                *previous = Some(version);
                true
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn listeners_get_a_baseline_and_changes_written_by_another_process() {
        let root = tempfile::tempdir().unwrap();
        let mut first = watch_usage_at(root.path().to_path_buf());
        let initial = first.next().await.unwrap();
        let mut second = watch_usage_at(root.path().to_path_buf());
        assert!(Arc::ptr_eq(&first._source, &second._source));
        assert_eq!(second.next().await.as_deref(), Some(initial.as_str()));
        // A write that does not call wake, as when the desktop and server are
        // separate processes.
        std::fs::write(root.path().join(journal::FILE), b"").unwrap();
        let revised = tokio::time::timeout(Duration::from_secs(2), first.next())
            .await
            .unwrap()
            .unwrap();
        assert_ne!(revised, initial);
        assert_eq!(second.next().await, Some(revised));
    }
}
