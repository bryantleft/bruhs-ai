//! In-memory projections of the append-only usage journal. The journal remains
//! the source of truth and is read from disk once, followed by appended bytes.
use super::{changes::FileStamp, history, load_config_at, Entry, UsageHistoryRange};
use bruhs_models::{
    agent::AgentProvider,
    agent_extensions::{
        usage_provider_bit, ExtensionConfig, ImportedUsageSnapshot, QuotaWindow, UsageEstimate,
        UsageRecord, UsageSnapshot,
    },
};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(super) const FILE: &str = "usage.jsonl";
const CACHED_ROOTS: usize = 2;
const CACHED_QUERIES: usize = 6;
static CACHE: Mutex<VecDeque<(PathBuf, Cache)>> = Mutex::new(VecDeque::new());

pub(super) fn read_snapshot(
    root: &Path,
    range: Option<UsageHistoryRange>,
    providers: u8,
    private: bool,
) -> io::Result<UsageSnapshot> {
    let mut roots = CACHE
        .lock()
        .map_err(|_| io::Error::other("Usage cache lock failed."))?;
    let mut cached = roots
        .iter()
        .position(|(path, _)| path == root)
        .and_then(|index| roots.remove(index))
        .unwrap_or_else(|| (root.to_path_buf(), Cache::default()));
    let today = bruhs_time::Timestamp::now().date();
    let result = cached.1.snapshot(
        root,
        Query {
            range,
            providers,
            private,
            today,
        },
    );
    roots.push_front(cached);
    roots.truncate(CACHED_ROOTS);
    result
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Query {
    range: Option<UsageHistoryRange>,
    providers: u8,
    private: bool,
    today: bruhs_time::Date,
}

#[derive(Default)]
struct Cache {
    config: ExtensionConfig,
    config_stamp: Option<FileStamp>,
    imported: ImportedUsageSnapshot,
    imported_stamp: Option<FileStamp>,
    journal: Journal,
    projections: VecDeque<Projection>,
}

impl Cache {
    fn snapshot(&mut self, root: &Path, query: Query) -> io::Result<UsageSnapshot> {
        let config_stamp = FileStamp::read(&root.join(super::CONFIG_FILE))?;
        if config_stamp != self.config_stamp {
            self.config = load_config_at(root)?;
            self.config_stamp = config_stamp;
            self.projections.clear();
            self.imported_stamp = None;
            self.imported = Default::default();
        }
        if query.private {
            let imported_stamp = FileStamp::read(&root.join(history::LEDGER))?;
            if imported_stamp != self.imported_stamp {
                self.imported = history::snapshot_at(root, &self.config)?;
                self.imported_stamp = imported_stamp;
            }
        }
        if self.journal.update(root)? {
            self.projections.clear();
        }
        let mut projection = self
            .projections
            .iter()
            .position(|old| old.matches(query, &self.journal))
            .and_then(|index| self.projections.remove(index))
            .unwrap_or_else(|| Projection::new(query));
        projection.query = query;
        if projection.consumed == 0 {
            self.journal.project(&mut projection, &self.config);
        } else {
            for turn in &self.journal.turns[projection.consumed..] {
                projection.add(&turn.record, turn.day, &self.config);
            }
        }
        projection.consumed = self.journal.turns.len();
        let mut snapshot = projection.snapshot.clone();
        self.projections.push_front(projection);
        self.projections.truncate(CACHED_QUERIES);
        if query.private {
            snapshot.limits = self.journal.limits.values().cloned().collect();
            snapshot.imported = self.imported.clone();
        }
        Ok(snapshot)
    }
}

struct Turn {
    record: UsageRecord,
    day: bruhs_time::Date,
}

#[derive(Default)]
struct Journal {
    stamp: Option<FileStamp>,
    lines: usize,
    checkpoint: Vec<u8>,
    seen: HashSet<String>,
    turns: Vec<Turn>,
    by_time: BTreeMap<i64, Vec<usize>>,
    limits: BTreeMap<(String, String, String), QuotaWindow>,
}

impl Journal {
    /// Returns true if the old contents were replaced and projections must be rebuilt.
    fn update(&mut self, root: &Path) -> io::Result<bool> {
        let path = root.join(FILE);
        let stamp = FileStamp::read(&path)?;
        if stamp == self.stamp {
            return Ok(false);
        }
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                *self = Self::default();
                return Ok(true);
            }
            Err(error) => return Err(error),
        };
        file.lock_shared()?;
        let stamp = FileStamp::from_metadata(&file.metadata()?)?;
        let mut reader = BufReader::new(file);
        let extends = self.extends(stamp, &mut reader)?;
        if !extends {
            reader.rewind()?;
        }
        let line_offset = if extends { self.lines } else { 0 };
        let mut line = Vec::new();
        let mut seen = HashSet::new();
        let mut turns = Vec::new();
        let mut limits = Vec::new();
        let mut line_number = line_offset;
        while reader.read_until(b'\n', &mut line)? != 0 {
            line_number += 1;
            let entry = serde_json::from_slice::<Entry>(&line).map_err(|error| {
                io::Error::other(format!(
                    "Usage journal line {line_number} is invalid: {error}. Restore the private usage journal from backup."
                ))
            })?;
            match entry {
                Entry::Turn(record)
                    if (!extends || !self.seen.contains(&record.id))
                        && seen.insert(record.id.clone()) =>
                {
                    let day = bruhs_time::Timestamp::from_secs(record.at)
                        .ok_or_else(|| io::Error::other("Usage timestamp is invalid."))?
                        .date();
                    turns.push(Turn { record, day });
                }
                Entry::Turn(_) => {}
                Entry::Limit(window) => limits.push(window),
            }
            line.clear();
        }
        // Verify the end of the prior file before treating a changed file as an append.
        let tail = stamp.len().min(256);
        reader.seek(io::SeekFrom::Start(stamp.len() - tail))?;
        let mut checkpoint = vec![0; tail as usize];
        reader.read_exact(&mut checkpoint)?;
        if !extends {
            *self = Self::default();
        }
        self.seen.extend(seen);
        for turn in turns {
            self.by_time
                .entry(turn.record.at)
                .or_default()
                .push(self.turns.len());
            self.turns.push(turn);
        }
        for window in limits {
            let key = (
                window.provider.clone(),
                window.account.clone(),
                window.name.clone(),
            );
            if self
                .limits
                .get(&key)
                .is_none_or(|old| old.observed_at <= window.observed_at)
            {
                self.limits.insert(key, window);
            }
        }
        self.stamp = Some(stamp);
        self.checkpoint = checkpoint;
        self.lines = line_number;
        Ok(!extends)
    }

    /// Leave the reader at the first appended byte on success.
    fn extends(&self, stamp: FileStamp, reader: &mut BufReader<File>) -> io::Result<bool> {
        let Some(previous) = self.stamp else {
            return Ok(false);
        };
        if !previous.same_file(stamp)
            || stamp.len() <= previous.len()
            || self.checkpoint.last().is_some_and(|byte| *byte != b'\n')
        {
            return Ok(false);
        }
        let mut tail = [0; 256];
        let tail = &mut tail[..self.checkpoint.len()];
        reader.seek(io::SeekFrom::Start(previous.len() - tail.len() as u64))?;
        reader.read_exact(tail)?;
        Ok(tail == self.checkpoint)
    }

    fn project(&self, projection: &mut Projection, config: &ExtensionConfig) {
        if let Some(UsageHistoryRange::Last24h { end }) = projection.query.range {
            // Preserve journal order, including when receipts arrive out of timestamp order.
            let mut indices: Vec<_> = self
                .by_time
                .range(end.saturating_sub(86_400)..end)
                .flat_map(|(_, indices)| indices.iter().copied())
                .collect();
            indices.sort_unstable();
            for index in indices {
                let turn = &self.turns[index];
                projection.add(&turn.record, turn.day, config);
            }
        } else {
            for turn in &self.turns {
                projection.add(&turn.record, turn.day, config);
            }
        }
    }

    fn has_turn_before(&self, start: i64, end: i64, consumed: usize) -> bool {
        self.by_time
            .range(start..end)
            .any(|(_, indices)| indices[0] < consumed)
    }
}

struct Projection {
    query: Query,
    consumed: usize,
    snapshot: UsageSnapshot,
    sessions: BTreeMap<&'static str, HashSet<String>>,
}

impl Projection {
    fn new(query: Query) -> Self {
        Self {
            query,
            consumed: 0,
            snapshot: Default::default(),
            sessions: Default::default(),
        }
    }

    fn matches(&self, query: Query, journal: &Journal) -> bool {
        if self.query == query {
            return true;
        }
        let (
            Some(UsageHistoryRange::Last24h { end: old }),
            Some(UsageHistoryRange::Last24h { end }),
        ) = (self.query.range, query.range)
        else {
            return false;
        };
        // A moving boundary can reuse the projection while it contains the same old receipts.
        self.query.providers == query.providers
            && self.query.private == query.private
            && old <= end
            && end.saturating_sub(old) < 86_400
            && !journal.has_turn_before(
                old.saturating_sub(86_400),
                end.saturating_sub(86_400),
                self.consumed,
            )
            && !journal.has_turn_before(old, end, self.consumed)
    }

    fn add(&mut self, record: &UsageRecord, day: bruhs_time::Date, config: &ExtensionConfig) {
        let Query {
            range,
            providers,
            private: include_private,
            today,
        } = self.query;
        let snapshot = &mut self.snapshot;
        let runtime = AgentProvider::for_model(&record.model);
        if range.is_some_and(|range| match range {
            UsageHistoryRange::Daily(since) => day < since || day > today,
            UsageHistoryRange::Last24h { end } => {
                record.at < end.saturating_sub(86_400) || record.at >= end
            }
        }) || providers & usage_provider_bit(runtime) == 0
            || config
                .usage_model_filter
                .as_ref()
                .is_some_and(|filter| !filter.allows(runtime, &record.model))
        {
            return;
        }
        let model = config.usage_model(&record.model);
        let price = config.prices.get(model);
        snapshot
            .by_model
            .entry(model.to_owned())
            .or_default()
            .add(record, price);
        if include_private {
            snapshot
                .by_project
                .entry(record.project.clone())
                .or_default()
                .add(record, price);
        }
        let breakdown = &mut snapshot.breakdown;
        let providers = if let Some(UsageHistoryRange::Last24h { .. }) = range {
            let hour = record.at.div_euclid(3600) * 3600;
            snapshot.by_hour.entry(hour).or_default().add(record, price);
            Some(breakdown.by_hour_provider.entry(hour).or_default())
        } else {
            let day = day.to_string();
            snapshot
                .by_day
                .entry(day.clone())
                .or_default()
                .add(record, price);
            range.map(|_| breakdown.by_day_provider.entry(day).or_default())
        };
        if let Some(providers) = providers {
            if let Some(usd) = record
                .cli_cost_usd
                .filter(|usd| usd.is_finite() && *usd >= 0.)
            {
                breakdown
                    .cli_costs
                    .entry(runtime.as_str().into())
                    .or_default()
                    .add(usd);
            }
            providers
                .entry(runtime.as_str().into())
                .or_default()
                .add(record, price);
            let detail = breakdown
                .model_details
                .entry(runtime.as_str().into())
                .or_default()
                .entry(model.to_owned())
                .or_default();
            detail.total.add(record, price);
            if matches!(range, Some(UsageHistoryRange::Last24h { .. })) {
                detail
                    .by_hour
                    .entry(record.at.div_euclid(3600) * 3600)
                    .or_default()
                    .add(record, price);
            } else {
                detail
                    .by_day
                    .entry(day.to_string())
                    .or_default()
                    .add(record, price);
            }
            let estimate = price.map(|price| UsageEstimate::for_record(record, price));
            if record.requested_speed == bruhs_models::agent_extensions::UsageSpeed::Fast {
                breakdown
                    .fast_pricing
                    .add_fast_turn(record, price, estimate.as_ref());
                detail
                    .fast_pricing
                    .add_fast_turn(record, price, estimate.as_ref());
            }
            if let (Some(price), Some(estimate)) = (price, estimate) {
                *breakdown
                    .cost_by_speed
                    .entry(record.requested_speed)
                    .or_default() += estimate.total();
                breakdown.cache_savings.add(record, price, &estimate);
                breakdown.cost_by_type.merge(estimate.clone());
                *detail
                    .cost_by_speed
                    .entry(record.requested_speed)
                    .or_default() += estimate.total();
                detail.cost_by_type.merge(estimate);
            }
            if let Some(session) = record.session_id.as_ref().filter(|id| !id.is_empty()) {
                let inserted = self
                    .sessions
                    .entry(runtime.as_str())
                    .or_default()
                    .insert(session.clone());
                if inserted {
                    *breakdown
                        .sessions_by_provider
                        .entry(runtime.as_str().into())
                        .or_default() += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_extensions::{record_at, snapshot_at, snapshot_for_period_at};

    fn receipt(id: &str, at: i64, input: u64) -> UsageRecord {
        UsageRecord {
            id: id.into(),
            thread_id: "fixture".into(),
            session_id: Some("same-session".into()),
            model: "gpt-fixture".into(),
            project: "fixture".into(),
            at,
            input,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            requested_speed: Default::default(),
            cli_cost_usd: None,
        }
    }

    #[test]
    fn warm_projection_tracks_appends_duplicates_and_atomic_replacement() {
        let root = bruhs_os::temp::tempdir().unwrap();
        let path = root.path();
        let now = bruhs_time::Timestamp::now().as_secs();
        record_at(path, receipt("first", now, 100)).unwrap();
        assert_eq!(
            snapshot_at(path).unwrap().by_model["gpt-fixture"].input,
            100
        );

        record_at(path, receipt("second", now, 50)).unwrap();
        record_at(path, receipt("first", now, 500)).unwrap();
        let fresh = snapshot_at(path).unwrap();
        assert_eq!(fresh.by_model["gpt-fixture"].input, 150);
        assert_eq!(fresh.by_model["gpt-fixture"].turns, 2);

        let mut replacement = bruhs_os::temp::NamedTempFile::new_in(path).unwrap();
        serde_json::to_writer(&mut replacement, &Entry::Turn(receipt("new", now, 30))).unwrap();
        replacement.persist(path.join(FILE)).unwrap();
        assert_eq!(snapshot_at(path).unwrap().by_model["gpt-fixture"].input, 30);
    }

    #[test]
    fn warm_rolling_projection_expires_receipts_and_includes_late_writes() {
        let root = bruhs_os::temp::tempdir().unwrap();
        let path = root.path();
        let end = bruhs_time::Timestamp::now().as_secs();
        let read =
            |end| snapshot_for_period_at(path, UsageHistoryRange::Last24h { end }, None).unwrap();
        record_at(path, receipt("oldest", end - 86_400, 10)).unwrap();
        record_at(path, receipt("future", end + 1, 80)).unwrap();
        record_at(path, receipt("recent", end - 10, 20)).unwrap();
        assert_eq!(read(end).by_model["gpt-fixture"].input, 30);
        record_at(path, receipt("late", end - 15, 40)).unwrap();
        let now = read(end + 1);
        assert_eq!(now.by_model["gpt-fixture"].input, 60);
        assert_eq!(now.breakdown.sessions_by_provider["codex"], 1);
        assert_eq!(read(end + 2).by_model["gpt-fixture"].input, 140);
    }
}
