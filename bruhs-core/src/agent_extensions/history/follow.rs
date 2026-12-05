//! Opt-in following of a previewed CLI folder. Checkpoints contain only the
//! parser's usage context and position. The same deduplicating ledger serves
//! manual imports and watched usage.
use super::*;
use crate::agent_extensions::changes::{self, FileStamp};
use notify::{Event, RecursiveMode, Watcher};
use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
        Arc,
    },
    time::Duration,
};

const SETTINGS: &str = "native-usage-follow.json";
const CHECKPOINTS: &str = "native-usage-checkpoints.json";
const RECONCILE_INTERVAL: Duration = Duration::from_secs(2);
const EVENT_SETTLE: Duration = Duration::from_millis(150);

#[derive(Clone, Serialize, Deserialize)]
pub struct FollowedSource {
    pub source: UsageHistorySource,
    pub directory: PathBuf,
    identity: FileStamp,
}

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    file: FileStamp,
    cursor: Cursor,
    pending: bool,
}

fn optional<T: serde::de::DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    match bounded_json(path) {
        Ok(value) => Ok(value),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error),
    }
}

pub fn sources_at(store: &Path) -> io::Result<Vec<FollowedSource>> {
    optional(&store.join(SETTINGS))
}

/// A current preview is required to approve the folder. Passing no preview
/// disables the source and keeps the metadata already saved.
pub fn set_at(
    store: &Path,
    source: UsageHistorySource,
    approval: Option<(&str, &Path)>,
) -> io::Result<Vec<FollowedSource>> {
    let _lock = process_lock(store)?;
    let mut sources = sources_at(store)?;
    sources.retain(|existing| existing.source != source);
    if let Some((id, home)) = approval {
        let frozen: Frozen = optional_preview(&store.join(PREVIEW))?;
        if frozen.preview.id != id || frozen.preview.source != source {
            return Err(invalid("Preview the CLI folder again before following it."));
        }
        let directory = log_root(Path::new(&frozen.preview.root), source)?;
        if !directory.starts_with(home) {
            return Err(invalid(
                "The chosen CLI folder is outside your home directory.",
            ));
        }
        let metadata = LogTree::open(directory.clone())?.metadata()?;
        sources.push(FollowedSource {
            source,
            directory,
            identity: FileStamp::from_metadata(&metadata)?,
        });
    }
    atomic(store, &store.join(SETTINGS), &sources)?;
    Ok(sources)
}

fn optional_preview(path: &Path) -> io::Result<Frozen> {
    bounded_json(path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            invalid("Preview the CLI folder again before following it.")
        } else {
            error
        }
    })
}

pub fn start(store: PathBuf) -> io::Result<()> {
    std::thread::Builder::new()
        .name("bruhs-usage-history".into())
        .spawn(move || run(&store))?;
    Ok(())
}

fn run(store: &Path) {
    let (send, receive) = mpsc::sync_channel::<notify::Result<Event>>(256);
    let overflow = Arc::new(AtomicBool::new(false));
    let mut sources = Vec::new();
    let mut settings = None;
    let mut watcher = None;
    let mut full = true;
    let mut paths = BTreeSet::new();
    loop {
        if full || !paths.is_empty() {
            match sync(store, &sources, (!full).then_some(&paths)) {
                Ok(remaining) => full = remaining,
                Err(error) => {
                    tracing::warn!("Could not follow CLI usage: {error}");
                    full = true;
                }
            }
            paths.clear();
        }

        match receive.recv_timeout(RECONCILE_INTERVAL) {
            Ok(event) => {
                collect(event, &mut paths, &mut full);
                std::thread::sleep(EVENT_SETTLE);
                for event in receive.try_iter().take(256) {
                    collect(event, &mut paths, &mut full);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        full |= overflow.swap(false, Ordering::AcqRel);
        let Ok(stamp) = FileStamp::read(&store.join(SETTINGS)) else {
            continue;
        };
        if stamp != settings || (!sources.is_empty() && watcher.is_none()) {
            match sources_at(store) {
                Ok(updated) => {
                    settings = stamp;
                    sources = updated;
                    watcher = if sources.is_empty() {
                        None
                    } else {
                        watch(&sources, send.clone(), overflow.clone())
                    };
                    full = true;
                }
                Err(error) => tracing::warn!("Could not read CLI usage follow settings: {error}"),
            }
        }
    }
}

fn collect(event: notify::Result<Event>, paths: &mut BTreeSet<PathBuf>, full: &mut bool) {
    match event {
        Ok(event) if event.need_rescan() => *full = true,
        Ok(event) if !event.kind.is_access() => paths.extend(event.paths),
        Ok(_) => {}
        Err(error) => {
            tracing::warn!("CLI usage file notifications were interrupted: {error}");
            *full = true;
        }
    }
}

fn watch(
    sources: &[FollowedSource],
    send: mpsc::SyncSender<notify::Result<Event>>,
    overflow: Arc<AtomicBool>,
) -> Option<notify::RecommendedWatcher> {
    let create = || -> notify::Result<_> {
        let mut watcher = notify::recommended_watcher(move |event| {
            if send.try_send(event).is_err() {
                overflow.store(true, Ordering::Release);
            }
        })?;
        for source in sources {
            watcher.watch(&source.directory, RecursiveMode::Recursive)?;
        }
        Ok(watcher)
    };
    match create() {
        Ok(watcher) => Some(watcher),
        Err(error) => {
            tracing::warn!("CLI usage file notifications are unavailable: {error}");
            None
        }
    }
}

fn sync(
    store: &Path,
    sources: &[FollowedSource],
    changed: Option<&BTreeSet<PathBuf>>,
) -> io::Result<bool> {
    if sources.is_empty() {
        return Ok(false);
    }
    let _lock = process_lock(store)?;
    // Recheck settings under the import lock before reading opted-in logs.
    let approved = sources_at(store)?;
    let checkpoint_path = store.join(CHECKPOINTS);
    let mut checkpoints: BTreeMap<String, Checkpoint> = optional(&checkpoint_path)?;
    let mut recorded = BTreeMap::new();
    let mut budget = SCAN_BYTES;
    let mut checkpoint_changed = false;
    let mut pending = false;
    for source in sources {
        if !approved.iter().any(|current| {
            current.source == source.source
                && current.directory == source.directory
                && current.identity.same_file(source.identity)
        }) {
            continue;
        }
        let tree = match LogTree::open(source.directory.clone()) {
            Ok(tree) => tree,
            Err(error) => {
                tracing::debug!("CLI usage directory is unavailable: {error}");
                continue;
            }
        };
        if !source
            .identity
            .same_file(FileStamp::from_metadata(&tree.metadata()?)?)
        {
            continue;
        }
        for path in log_paths(&source.directory, changed)? {
            let file = match tree.file(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                // Exclude special files and symlinks even if a watcher reported them.
                Err(error) => {
                    tracing::debug!("Skipped a CLI usage file: {error}");
                    continue;
                }
            };
            let stamp = FileStamp::from_metadata(&file.metadata()?)?;
            let key = checkpoint_key(source.source, &path);
            let previous = checkpoints.get(&key);
            if previous.is_some_and(|prior| prior.file == stamp && !prior.pending) {
                continue;
            }
            if budget == 0 {
                pending = true;
                break;
            }
            let mut cursor = previous
                .filter(|prior| {
                    prior.file.same_file(stamp)
                        && (prior.file == stamp || stamp.len() > prior.file.len())
                        && prior.cursor.offset <= stamp.len()
                })
                .map_or_else(|| Cursor::new(&path), |prior| prior.cursor.clone());
            let before = cursor.clone();
            let batch_remaining = budget;
            let mut warnings = Vec::new();
            let (rows, more) = match parse_from(
                file,
                source.source,
                &mut budget,
                &mut warnings,
                &mut cursor,
                true,
            ) {
                Ok((rows, true)) if cursor.offset == before.offset && budget == 0 => {
                    // Restore a fresh batch for this frame before deciding it exceeds the budget.
                    if batch_remaining < SCAN_BYTES {
                        pending = true;
                        break;
                    }
                    tracing::warn!("A CLI usage frame exceeded the follow scan budget.");
                    (rows, false)
                }
                Ok(parsed) => parsed,
                Err(error) => {
                    tracing::warn!("Skipped a CLI usage suffix: {error}");
                    cursor = before;
                    (BTreeMap::new(), false)
                }
            };
            for row in rows.into_values() {
                merge(&mut recorded, row)?;
            }
            checkpoints.insert(
                key,
                Checkpoint {
                    file: stamp,
                    cursor,
                    pending: more,
                },
            );
            checkpoint_changed = true;
            pending |= more;
        }
    }
    if !recorded.is_empty() {
        let mut ledger = read_ledger(store)?;
        let mut changed = false;
        for row in recorded.into_values() {
            changed |= ledger.records.get(&row.id).is_none_or(|old| {
                row.input > old.input
                    || row.output > old.output
                    || row.cache_read > old.cache_read
                    || row.cache_write > old.cache_write
            });
            merge(&mut ledger.records, row)?;
        }
        if changed {
            ledger.imported_at = Some(bruhs_time::Timestamp::now().as_secs());
            atomic(store, &store.join(LEDGER), &ledger)?;
            changes::wake(store);
        }
    }
    // Saving metadata before the cursor makes crashes replayable. Stable
    // native identities make that replay idempotent.
    if checkpoint_changed {
        atomic(store, &checkpoint_path, &checkpoints)?;
    }
    Ok(pending)
}

fn log_paths(root: &Path, changed: Option<&BTreeSet<PathBuf>>) -> io::Result<BTreeSet<PathBuf>> {
    let mut files = BTreeSet::new();
    let dirs = if let Some(changed) = changed {
        let mut directories = BTreeSet::new();
        for path in changed.iter().filter(|path| path.starts_with(root)) {
            let Ok(metadata) = std::fs::symlink_metadata(path) else {
                continue;
            };
            if metadata.is_dir()
                && std::fs::canonicalize(path).is_ok_and(|canonical| canonical == *path)
            {
                directories.insert(path.as_path());
            } else if metadata.is_file() && path.extension().is_some_and(|ext| ext == "jsonl") {
                files.insert(path.clone());
            }
        }
        directories
    } else {
        BTreeSet::from([root])
    };
    for directory in dirs {
        let (paths, limited) = discover(directory, SCAN_BYTES)?;
        if limited {
            return Err(invalid(
                "The selected CLI folder exceeds the usage history scan budget.",
            ));
        }
        files.extend(paths);
    }
    Ok(files)
}

fn checkpoint_key(source: UsageHistorySource, path: &Path) -> String {
    inventory(path, &[], source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reviewed_follow_resumes_counters_under_restart_and_ignores_partial_frames() {
        let temp = bruhs_os::temp::tempdir().unwrap();
        let home = std::fs::canonicalize(temp.path()).unwrap();
        let store = home.join("workbench");
        let logs = home.join("cli/sessions");
        std::fs::create_dir_all(&logs).unwrap();
        let path = logs.join("rollout-fixture.jsonl");
        let count = |input, cached, output| {
            json!({
                "timestamp": "2026-11-30T00:00:00Z",
                "type": "event_msg",
                "payload": { "type": "token_count", "info": { "total_token_usage": {
                    "input_tokens": input, "cached_input_tokens": cached, "output_tokens": output
                }}}
            })
        };
        let meta = json!({"type":"session_meta","payload":{"id":"session","cwd":"/fixture"}});
        let model = json!({"type":"turn_context","payload":{"model":"gpt-test"}});
        let prompt = json!({"type":"response_item","payload":{"content":"TRANSCRIPT_FIXTURE"}});
        std::fs::write(
            &path,
            format!("{meta}\n{model}\n{prompt}\n{}\n", count(100, 40, 10)),
        )
        .unwrap();
        let source = UsageHistorySource::Codex;
        assert!(set_at(&store, source, Some(("missing", &home))).is_err());
        let preview = preview_at(
            &store,
            UsageHistoryRequest {
                source,
                root: Some(home.join("cli").to_string_lossy().into_owned()),
                max_files: 50,
                max_bytes: SCAN_BYTES,
                offset: 0,
                inventory: None,
            },
        )
        .unwrap();
        let sources = set_at(&store, source, Some((&preview.id, &home))).unwrap();
        assert_eq!(commit_at(&store, &preview.id).unwrap().records, 1);
        assert!(!sync(&store, &sources, None).unwrap());

        let next = format!("{}\n", count(150, 50, 25));
        let (prefix, suffix) = next.split_at(next.len() / 2);
        OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(prefix.as_bytes())
            .unwrap();
        let change = BTreeSet::from([path.clone()]);
        assert!(!sync(&store, &sources, Some(&change)).unwrap());
        assert_eq!(read_ledger(&store).unwrap().records.len(), 1);

        OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(suffix.as_bytes())
            .unwrap();
        let restored = sources_at(&store).unwrap();
        for _ in 0..2 {
            assert!(!sync(&store, &restored, Some(&change)).unwrap());
        }
        let totals = snapshot_at(&store, &ExtensionConfig::default()).unwrap();
        assert_eq!(totals.records, 2);
        let gpt = &totals.by_model["gpt-test"];
        assert_eq!((gpt.input, gpt.cache_read, gpt.output), (100, 50, 25));
        for file in [LEDGER, CHECKPOINTS] {
            assert!(!std::fs::read_to_string(store.join(file))
                .unwrap()
                .contains("TRANSCRIPT_FIXTURE"));
        }

        assert!(set_at(&store, source, None).unwrap().is_empty());
        writeln!(
            OpenOptions::new().append(true).open(&path).unwrap(),
            "{}",
            count(200, 50, 25)
        )
        .unwrap();
        assert!(!sync(&store, &restored, Some(&change)).unwrap());
        assert_eq!(read_ledger(&store).unwrap().records.len(), 2);
    }
}
