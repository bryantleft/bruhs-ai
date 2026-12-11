//! Thread-list sections shared by web and desktop.
//!
//! The thread sidebar's rules: pinned, active, a Working shelf, snooze, and
//! settled. Ranks are local. A missing rank means the
//! thread has not been dragged into a spot.

/// Idle threads older than this fold into Settled.
pub const SETTLED_AFTER_MS: i64 = 24 * 60 * 60 * 1000;

/// How long an Undo notification stays up.
pub const UNDO_MS: i64 = 5_000;

/// Whether a focused thread row received the platform's context-menu key.
pub fn is_thread_menu_key(key: &str, shift: bool) -> bool {
    key.eq_ignore_ascii_case("menu")
        || key.eq_ignore_ascii_case("contextmenu")
        || (shift && key.eq_ignore_ascii_case("f10"))
}

/// Whether a focused thread row received the delete shortcut: ⌘⌫ (or
/// Ctrl+Backspace), or the same with Delete. `command` is ⌘ or Ctrl; Shift
/// and Option/Alt make it another shortcut.
pub fn is_thread_delete_key(key: &str, command: bool, shift: bool, alt: bool) -> bool {
    command
        && !shift
        && !alt
        && (key.eq_ignore_ascii_case("backspace") || key.eq_ignore_ascii_case("delete"))
}

/// The thread menu's destructive row, and the card shortcut's name.
pub const THREAD_DELETE_LABEL: &str = "Delete thread";
/// What deleting a thread removes, under the question.
pub const THREAD_DELETE_DETAIL: &str = "This deletes the thread and its chat history.";

/// The question before a thread is deleted.
pub fn thread_delete_question(title: &str) -> String {
    format!("Delete \u{201c}{title}\u{201d}?")
}

/// Settings section that lists archived threads, and its empty state.
pub const ARCHIVED_THREADS_TITLE: &str = "Archived threads";
pub const ARCHIVED_THREADS_EMPTY: &str = "No archived threads";
/// Under the archive question: where the thread can come back from.
pub const THREAD_ARCHIVE_DETAIL: &str = "Restore this thread from Archived threads in Settings.";
/// What deleting an archived thread removes, under the question.
pub const ARCHIVED_DELETE_DETAIL: &str =
    "This deletes the archived thread, its draft and its chat history.";

/// The question before a thread is archived (when Settings asks first).
pub fn thread_archive_question(title: &str) -> String {
    format!("Archive \u{201c}{title}\u{201d}?")
}

/// An archived row's timing line: when it was archived, or for an older
/// record without that time, when it was last active. `age` is the app's
/// compact relative time ("3m", "2d").
pub fn archived_timing(archived: bool, age: &str) -> String {
    let when = if age == "now" {
        "just now".to_owned()
    } else {
        format!("{age} ago")
    };
    if archived {
        format!("Archived {when}")
    } else {
        format!("Last active {when}")
    }
}

/// The Archive card's heading: "1 archived thread", "3 archived threads".
pub fn archived_count(count: usize) -> String {
    if count == 1 {
        "1 archived thread".to_owned()
    } else {
        format!("{count} archived threads")
    }
}

/// Sidebar shelves, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarSection {
    Pinned,
    Active,
    Working,
    Snoozed,
    Settled,
}

/// What a drop does. `index` is the slot in the destination list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragEffect {
    None,
    PinAt(usize),
    UnpinAt(usize),
    ReorderPinned(usize),
    ReorderActive(usize),
    Settle,
    UnsettleAt(usize),
    WakeAt(usize),
}

/// One thread, borrowed, with the flags the list needs.
#[derive(Clone, Copy, Debug)]
pub struct SidebarFacts<'a> {
    pub id: &'a str,
    pub updated_at_ms: i64,
    pub idle_settle_after_ms: Option<i64>,
    pub pinned: bool,
    pub settled: bool,
    pub pin_rank: Option<i64>,
    pub active_rank: Option<i64>,
    pub snoozed_until_ms: Option<i64>,
    pub working: bool,
    pub needs_you: bool,
    pub active: bool,
    pub unread: bool,
}

/// Ids in shelf order. Each vec is top to bottom.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SidebarGroups {
    pub pinned: Vec<String>,
    pub active: Vec<String>,
    pub working: Vec<String>,
    pub snoozed: Vec<String>,
    pub settled: Vec<String>,
}

impl SidebarGroups {
    /// The order keyboard navigation and ⌘1–9 walk, skipping closed shelves.
    pub fn flattened(&self, folds_open: FoldOpen) -> Vec<String> {
        let mut ids = Vec::new();
        ids.extend(self.pinned.iter().cloned());
        ids.extend(self.active.iter().cloned());
        if folds_open.working {
            ids.extend(self.working.iter().cloned());
        }
        if folds_open.snoozed {
            ids.extend(self.snoozed.iter().cloned());
        }
        if folds_open.settled {
            ids.extend(self.settled.iter().cloned());
        }
        ids
    }
}

/// Which folded shelves are expanded. Closed shelves stay in the groups
/// so their headers can show a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldOpen {
    pub working: bool,
    pub snoozed: bool,
    pub settled: bool,
}

/// True while `now_ms` is still inside the five-second undo window.
pub fn undo_open(started_ms: i64, now_ms: i64) -> bool {
    now_ms.saturating_sub(started_ms) < UNDO_MS && now_ms >= started_ms
}

/// A manually settled thread stays settled. Otherwise an idle, read thread
/// settles after [`SETTLED_AFTER_MS`], pin or not. Selecting a settled thread
/// keeps it in place under Settled instead of jumping it to the top. Working
/// and a thread that needs an answer stay up.
pub fn is_settled(facts: &SidebarFacts<'_>, now_ms: i64) -> bool {
    if facts.working || facts.needs_you {
        return false;
    }
    if facts.settled {
        return true;
    }
    if facts.unread {
        return false;
    }
    facts
        .idle_settle_after_ms
        .is_some_and(|age| now_ms.saturating_sub(facts.updated_at_ms) >= age)
}

fn snoozed(facts: &SidebarFacts<'_>, now_ms: i64) -> bool {
    facts.snoozed_until_ms.is_some_and(|until| until > now_ms) && !facts.needs_you
}

pub fn section(facts: &SidebarFacts<'_>, now_ms: i64, working_section: bool) -> SidebarSection {
    if snoozed(facts, now_ms) {
        return SidebarSection::Snoozed;
    }
    if is_settled(facts, now_ms) {
        return SidebarSection::Settled;
    }
    if facts.pinned {
        return SidebarSection::Pinned;
    }
    // An approval or a question comes back to the active list, ahead of the
    // Working shelf.
    if facts.needs_you {
        return SidebarSection::Active;
    }
    if facts.working && working_section {
        return SidebarSection::Working;
    }
    SidebarSection::Active
}

/// Bucket and sort. `working_section` folds streaming threads under Working
/// and orders Active by recency. With it off, saved ranks apply and
/// unranked threads sit above arranged ones.
pub fn group_threads(
    threads: &[SidebarFacts<'_>],
    now_ms: i64,
    working_section: bool,
) -> SidebarGroups {
    let mut pinned = Vec::new();
    let mut active = Vec::new();
    let mut working = Vec::new();
    let mut snoozed_rows = Vec::new();
    let mut settled = Vec::new();
    for facts in threads {
        match section(facts, now_ms, working_section) {
            SidebarSection::Pinned => pinned.push(*facts),
            SidebarSection::Active => active.push(*facts),
            SidebarSection::Working => working.push(*facts),
            SidebarSection::Snoozed => snoozed_rows.push(*facts),
            SidebarSection::Settled => settled.push(*facts),
        }
    }
    sort_ranked(&mut pinned, |facts| facts.pin_rank);
    if working_section {
        active.sort_by(|a, b| {
            b.needs_you
                .cmp(&a.needs_you)
                .then(b.updated_at_ms.cmp(&a.updated_at_ms))
                .then(a.id.cmp(b.id))
        });
    } else {
        sort_ranked(&mut active, |facts| facts.active_rank);
    }
    working.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms).then(a.id.cmp(b.id)));
    snoozed_rows.sort_by(|a, b| {
        a.snoozed_until_ms
            .cmp(&b.snoozed_until_ms)
            .then(a.id.cmp(b.id))
    });
    settled.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms).then(a.id.cmp(b.id)));
    SidebarGroups {
        pinned: ids(&pinned),
        active: ids(&active),
        working: ids(&working),
        snoozed: ids(&snoozed_rows),
        settled: ids(&settled),
    }
}

/// Unranked rows first, newest activity first. Ranked rows follow in rank
/// order. Equal keys fall back to id so the order is stable.
fn sort_ranked(rows: &mut [SidebarFacts<'_>], rank: impl Fn(&SidebarFacts<'_>) -> Option<i64>) {
    rows.sort_by(|a, b| match (rank(a), rank(b)) {
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, None) => b.updated_at_ms.cmp(&a.updated_at_ms).then(a.id.cmp(b.id)),
        (Some(left), Some(right)) => left.cmp(&right).then(a.id.cmp(b.id)),
    });
}

fn ids(rows: &[SidebarFacts<'_>]) -> Vec<String> {
    rows.iter().map(|facts| facts.id.to_string()).collect()
}

/// Where a drag lands. Drops into Working or Snooze do nothing: those
/// shelves are not places a thread is put by hand. Reordering the active
/// list is off while the Working section is on.
pub fn drag_effect(
    from: SidebarSection,
    onto: SidebarSection,
    index: usize,
    working_section: bool,
) -> DragEffect {
    if matches!(onto, SidebarSection::Working | SidebarSection::Snoozed) {
        return DragEffect::None;
    }
    if onto == SidebarSection::Settled {
        return if from == SidebarSection::Settled {
            DragEffect::None
        } else {
            DragEffect::Settle
        };
    }
    match (from, onto) {
        (SidebarSection::Pinned, SidebarSection::Pinned) => DragEffect::ReorderPinned(index),
        (SidebarSection::Pinned, SidebarSection::Active) => DragEffect::UnpinAt(index),
        (SidebarSection::Active, SidebarSection::Pinned) => DragEffect::PinAt(index),
        (SidebarSection::Active, SidebarSection::Active) => {
            if working_section {
                DragEffect::None
            } else {
                DragEffect::ReorderActive(index)
            }
        }
        (SidebarSection::Working, SidebarSection::Pinned) => DragEffect::PinAt(index),
        (SidebarSection::Working, SidebarSection::Active) => DragEffect::None,
        (SidebarSection::Snoozed, SidebarSection::Pinned) => DragEffect::PinAt(index),
        (SidebarSection::Snoozed, SidebarSection::Active) => DragEffect::WakeAt(index),
        (SidebarSection::Settled, SidebarSection::Pinned) => DragEffect::PinAt(index),
        (SidebarSection::Settled, SidebarSection::Active) => DragEffect::UnsettleAt(index),
        _ => DragEffect::None,
    }
}

/// Move `id` to `index` in `order`. An index past the end appends.
pub fn place_id(order: &[impl AsRef<str>], id: &str, index: usize) -> Vec<String> {
    let mut ids: Vec<String> = order
        .iter()
        .map(|item| item.as_ref().to_string())
        .filter(|item| item != id)
        .collect();
    let index = index.min(ids.len());
    ids.insert(index, id.to_string());
    ids
}

/// Ranks for a top-to-bottom list. `0` is the top.
pub fn ranks_for(ids: &[impl AsRef<str>]) -> Vec<(String, i64)> {
    ids.iter()
        .enumerate()
        .map(|(index, id)| {
            (
                id.as_ref().to_string(),
                i64::try_from(index).unwrap_or(i64::MAX),
            )
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnoozeUnit {
    Minutes,
    Hours,
    Days,
}

impl SnoozeUnit {
    /// The custom snooze dialog's unit choices, in order.
    pub const ALL: [Self; 3] = [Self::Minutes, Self::Hours, Self::Days];

    /// Choice label, also the web `<select>` value.
    pub fn label(self) -> &'static str {
        match self {
            Self::Minutes => "minutes",
            Self::Hours => "hours",
            Self::Days => "days",
        }
    }

    /// The unit for a choice label. Anything else means hours, the default.
    pub fn from_label(label: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|unit| unit.label() == label)
            .unwrap_or(Self::Hours)
    }
}

/// A positive duration from `now_ms`. One day is 24 hours. `None` when the
/// amount is zero or the sum overflows.
pub fn snooze_after(now_ms: i64, amount: u64, unit: SnoozeUnit) -> Option<i64> {
    if amount == 0 {
        return None;
    }
    let unit_ms: u64 = match unit {
        SnoozeUnit::Minutes => 60_000,
        SnoozeUnit::Hours => 3_600_000,
        SnoozeUnit::Days => 86_400_000,
    };
    let delta = amount.checked_mul(unit_ms)?;
    now_ms.checked_add(i64::try_from(delta).ok()?)
}

/// Which preset snooze time a menu row offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnoozeWhen {
    InAnHour,
    LaterToday,
    Tomorrow,
    NextWeek,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnoozePreset {
    pub when: SnoozeWhen,
    pub label: &'static str,
    pub until_ms: i64,
}

/// Soonest first: in an hour, later today (18:00 local, or three hours when
/// that has passed), tomorrow at 09:00, and a week from today at 09:00.
/// `utc_offset_minutes` is minutes east of UTC.
pub fn snooze_presets(now_ms: i64, utc_offset_minutes: i32) -> Vec<SnoozePreset> {
    let offset_ms = i64::from(utc_offset_minutes).saturating_mul(60_000);
    let local = now_ms.saturating_add(offset_ms);
    let day = 86_400_000;
    let day_start = local - local.rem_euclid(day);
    let local_minute = (local - day_start) / 60_000;
    let later = if local_minute < 18 * 60 {
        day_start + 18 * 3_600_000 - offset_ms
    } else {
        now_ms.saturating_add(3 * 3_600_000)
    };
    let at_local =
        |day_index: i64, minute: i64| day_start + day_index * day + minute * 60_000 - offset_ms;
    vec![
        SnoozePreset {
            when: SnoozeWhen::InAnHour,
            label: "In 1 hour",
            until_ms: now_ms.saturating_add(3_600_000),
        },
        SnoozePreset {
            when: SnoozeWhen::LaterToday,
            label: "Later today",
            until_ms: later,
        },
        SnoozePreset {
            when: SnoozeWhen::Tomorrow,
            label: "Tomorrow",
            until_ms: at_local(1, 9 * 60),
        },
        SnoozePreset {
            when: SnoozeWhen::NextWeek,
            label: "Next week",
            until_ms: at_local(7, 9 * 60),
        },
    ]
}

/// The thread menu row that opens the custom snooze dialog.
pub const SNOOZE_CUSTOM_LABEL: &str = "Custom…";
/// Title of the dialog that snoozes a thread until a chosen time.
pub const SNOOZE_CUSTOM_TITLE: &str = "Snooze until";

/// When the custom snooze dialog snoozes a thread to: a positive whole
/// `amount` of `unit` from now wins; otherwise `chosen_ms`, the picked date
/// and time, while it is still ahead. `None` leaves the dialog open.
pub fn custom_snooze_until(
    now_ms: i64,
    amount: &str,
    unit: SnoozeUnit,
    chosen_ms: Option<i64>,
) -> Option<i64> {
    match amount.trim().parse::<u64>() {
        Ok(amount) if amount > 0 => snooze_after(now_ms, amount, unit),
        _ => chosen_ms.filter(|&until| until > now_ms),
    }
}

/// What a thread card's menu needs to know about its thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThreadMenuFacts {
    pub pinned: bool,
    pub settled: bool,
    /// Snoozed until a time that is still ahead.
    pub snoozed: bool,
    /// The client currently cannot start another title request.
    pub title_action_disabled: bool,
    /// The thread is open and its composer holds a draft.
    pub has_draft: bool,
    pub has_project: bool,
    /// Whether this client archives threads (desktop), and whether it can
    /// archive this one now. `None` leaves the row out.
    pub archive: Option<bool>,
}

/// One row of a thread card's menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadMenuEntry {
    /// Pin, or Unpin when pinned.
    Pin {
        pinned: bool,
    },
    /// Settle, or Unsettle when settled.
    Settle {
        settled: bool,
    },
    Wake,
    Snooze(SnoozePreset),
    /// Opens the custom snooze dialog.
    SnoozeCustom,
    ProjectSettings,
    Rename,
    /// Disabled when the client cannot start another title request.
    RegenerateTitle {
        enabled: bool,
    },
    DiscardDraft,
    /// Disabled while the thread runs.
    Archive {
        enabled: bool,
    },
    /// Always the last row, in the destructive color.
    Delete,
    /// Hairline between groups.
    Separator,
}

impl ThreadMenuEntry {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Pin { pinned: true } => "Unpin",
            Self::Pin { pinned: false } => "Pin",
            Self::Settle { settled: true } => "Unsettle",
            Self::Settle { settled: false } => "Settle",
            Self::Wake => "Wake thread",
            Self::Snooze(preset) => preset.label,
            Self::SnoozeCustom => SNOOZE_CUSTOM_LABEL,
            Self::ProjectSettings => "Project settings",
            Self::Rename => "Rename",
            Self::RegenerateTitle { .. } => "Regenerate title",
            Self::DiscardDraft => "Discard draft",
            Self::Archive { .. } => "Archive thread",
            Self::Delete => THREAD_DELETE_LABEL,
            Self::Separator => "",
        }
    }

    /// Whether the row can be chosen. Separators cannot.
    pub fn enabled(&self) -> bool {
        match self {
            Self::RegenerateTitle { enabled } | Self::Archive { enabled } => *enabled,
            Self::Separator => false,
            _ => true,
        }
    }

    /// Whether the row destroys data, so it reads in the danger color.
    pub fn destructive(&self) -> bool {
        matches!(self, Self::Delete)
    }
}

impl ThreadMenuFacts {
    pub fn shelf_actions(self) -> Vec<ThreadMenuEntry> {
        let mut rows = vec![
            ThreadMenuEntry::Pin {
                pinned: self.pinned,
            },
            ThreadMenuEntry::Settle {
                settled: self.settled,
            },
        ];
        if self.snoozed {
            rows.push(ThreadMenuEntry::Wake);
        }
        rows
    }

    pub fn edit_actions(self) -> Vec<ThreadMenuEntry> {
        let mut rows = vec![
            ThreadMenuEntry::Rename,
            ThreadMenuEntry::RegenerateTitle {
                enabled: !self.title_action_disabled,
            },
        ];
        if self.has_draft {
            rows.push(ThreadMenuEntry::DiscardDraft);
        }
        rows
    }

    pub fn removal_actions(self) -> impl Iterator<Item = ThreadMenuEntry> {
        self.archive
            .map(|enabled| ThreadMenuEntry::Archive { enabled })
            .into_iter()
            .chain([ThreadMenuEntry::Delete])
    }
}

/// A single-level thread menu with inline snooze presets.
pub fn thread_menu(
    facts: ThreadMenuFacts,
    now_ms: i64,
    utc_offset_minutes: i32,
) -> Vec<ThreadMenuEntry> {
    let mut rows = facts.shelf_actions();
    if facts.has_project {
        rows.push(ThreadMenuEntry::ProjectSettings);
    }
    rows.push(ThreadMenuEntry::Separator);
    rows.extend(
        snooze_presets(now_ms, utc_offset_minutes)
            .into_iter()
            .map(ThreadMenuEntry::Snooze),
    );
    rows.extend([ThreadMenuEntry::SnoozeCustom, ThreadMenuEntry::Separator]);
    rows.extend(facts.edit_actions());
    rows.push(ThreadMenuEntry::Separator);
    rows.extend(facts.removal_actions());
    rows
}

/// Apply thread title instructions to a candidate title.
///
/// A `prefix:` line is placed first. `max N` caps the length in characters.
/// Other lines stay on the instruction record for the person who wrote them;
/// this build does not send them to a model.
pub fn apply_title_instructions(title: &str, instructions: &str) -> String {
    let mut title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        title = "New thread".to_string();
    }
    let mut prefix: Option<String> = None;
    let mut max_chars: Option<usize> = None;
    for line in instructions.lines() {
        let line = line.trim();
        if let Some(rest) = strip_prefix_ignore_ascii_case(line, "prefix:") {
            let rest = rest.trim();
            if !rest.is_empty() {
                prefix = Some(rest.to_string());
            }
        } else if let Some(rest) = strip_prefix_ignore_ascii_case(line, "max ") {
            if let Some(n) = rest
                .split_whitespace()
                .next()
                .and_then(|token| token.parse().ok())
                .filter(|n: &usize| *n > 0)
            {
                max_chars = Some(n);
            }
        }
    }
    if let Some(prefix) = prefix {
        if !title.starts_with(&prefix) {
            title = format!("{prefix} {title}");
        }
    }
    if let Some(max_chars) = max_chars {
        if title.chars().count() > max_chars {
            title = title.chars().take(max_chars).collect::<String>();
            title = title.trim_end().to_string();
        }
    }
    title
}

fn strip_prefix_ignore_ascii_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let mut value_chars = value.chars();
    for expected in prefix.chars() {
        let next = value_chars.next()?;
        if !next.eq_ignore_ascii_case(&expected) {
            return None;
        }
    }
    Some(&value[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(id: &str) -> SidebarFacts<'_> {
        SidebarFacts {
            id,
            updated_at_ms: 1_000,
            idle_settle_after_ms: Some(SETTLED_AFTER_MS),
            pinned: false,
            settled: false,
            pin_rank: None,
            active_rank: None,
            snoozed_until_ms: None,
            working: false,
            needs_you: false,
            active: false,
            unread: false,
        }
    }

    const NOW: i64 = 10 * SETTLED_AFTER_MS;

    #[test]
    fn age_settles_a_pin_and_a_manual_flag_wins() {
        let mut old = facts("old");
        old.updated_at_ms = NOW - SETTLED_AFTER_MS;
        old.pinned = true;
        assert!(is_settled(&old, NOW));
        let mut fresh = facts("fresh");
        fresh.updated_at_ms = NOW - 10;
        fresh.settled = true;
        assert!(is_settled(&fresh, NOW));
        fresh.working = true;
        assert!(!is_settled(&fresh, NOW));
        fresh.working = false;
        fresh.needs_you = true;
        assert!(!is_settled(&fresh, NOW));
    }

    #[test]
    fn shelves_follow_snooze_then_settled_then_pin_then_working() {
        let mut pinned = facts("pin");
        pinned.pinned = true;
        pinned.updated_at_ms = NOW;
        let mut active = facts("live");
        active.updated_at_ms = NOW;
        let mut working = facts("run");
        working.working = true;
        working.updated_at_ms = NOW - 5;
        let mut snoozed = facts("later");
        snoozed.snoozed_until_ms = Some(NOW + 1_000);
        snoozed.pinned = true;
        let mut settled = facts("done");
        settled.settled = true;
        let groups = group_threads(&[settled, snoozed, working, active, pinned], NOW, true);
        assert_eq!(groups.pinned, vec!["pin"]);
        assert_eq!(groups.active, vec!["live"]);
        assert_eq!(groups.working, vec!["run"]);
        assert_eq!(groups.snoozed, vec!["later"]);
        assert_eq!(groups.settled, vec!["done"]);
    }

    #[test]
    fn approval_leaves_the_working_and_snoozed_shelves() {
        let mut waiting = facts("ask");
        waiting.working = true;
        waiting.needs_you = true;
        waiting.snoozed_until_ms = Some(NOW + 5_000);
        let groups = group_threads(&[waiting], NOW, true);
        assert_eq!(groups.active, vec!["ask"]);
        assert!(groups.working.is_empty());
        assert!(groups.snoozed.is_empty());
    }

    #[test]
    fn unranked_threads_sit_above_arranged_ones() {
        let mut arranged = facts("old");
        arranged.active_rank = Some(0);
        arranged.updated_at_ms = NOW;
        let mut fresh = facts("new");
        fresh.updated_at_ms = NOW - 50;
        let groups = group_threads(&[arranged, fresh], NOW, false);
        assert_eq!(groups.active, vec!["new", "old"]);
    }

    #[test]
    fn working_section_orders_active_by_recency_and_blocks_reorder() {
        let mut older = facts("older");
        older.updated_at_ms = NOW - 100;
        older.active_rank = Some(0);
        let mut newer = facts("newer");
        newer.updated_at_ms = NOW;
        newer.active_rank = Some(5);
        let groups = group_threads(&[older, newer], NOW, true);
        assert_eq!(groups.active, vec!["newer", "older"]);
        assert_eq!(
            drag_effect(SidebarSection::Active, SidebarSection::Active, 0, true),
            DragEffect::None
        );
        assert_eq!(
            drag_effect(SidebarSection::Active, SidebarSection::Active, 1, false),
            DragEffect::ReorderActive(1)
        );
    }

    #[test]
    fn drops_match_the_section_they_land_on() {
        assert_eq!(
            drag_effect(SidebarSection::Active, SidebarSection::Pinned, 0, false),
            DragEffect::PinAt(0)
        );
        assert_eq!(
            drag_effect(SidebarSection::Pinned, SidebarSection::Active, 2, false),
            DragEffect::UnpinAt(2)
        );
        assert_eq!(
            drag_effect(SidebarSection::Active, SidebarSection::Settled, 0, false),
            DragEffect::Settle
        );
        assert_eq!(
            drag_effect(SidebarSection::Settled, SidebarSection::Active, 0, true),
            DragEffect::UnsettleAt(0)
        );
        assert_eq!(
            drag_effect(SidebarSection::Snoozed, SidebarSection::Active, 1, true),
            DragEffect::WakeAt(1)
        );
        assert_eq!(
            drag_effect(SidebarSection::Active, SidebarSection::Snoozed, 0, false),
            DragEffect::None
        );
        assert_eq!(
            drag_effect(SidebarSection::Active, SidebarSection::Working, 0, true),
            DragEffect::None
        );
    }

    #[test]
    fn place_id_moves_without_duplicating() {
        assert_eq!(place_id(&["a", "b", "c"], "a", 2), vec!["b", "c", "a"]);
        assert_eq!(place_id(&["a", "b"], "c", 0), vec!["c", "a", "b"]);
        assert_eq!(
            ranks_for(&["b", "a"]),
            vec![("b".into(), 0), ("a".into(), 1)]
        );
    }

    #[test]
    fn snooze_duration_and_presets() {
        assert_eq!(snooze_after(1_000, 0, SnoozeUnit::Days), None);
        assert_eq!(
            snooze_after(1_000, 1, SnoozeUnit::Days),
            Some(1_000 + 86_400_000)
        );
        // Noon on a UTC day. Later today is 18:00 that day.
        let day = 86_400_000_i64;
        let noon = day * 100 + 15 * 3_600_000;
        let presets = snooze_presets(noon, 0);
        let labels: Vec<_> = presets.iter().map(|preset| preset.label).collect();
        assert_eq!(
            labels,
            ["In 1 hour", "Later today", "Tomorrow", "Next week"]
        );
        assert_eq!(presets[0].when, SnoozeWhen::InAnHour);
        assert_eq!(presets[0].until_ms, noon + 3_600_000);
        assert_eq!(presets[1].until_ms, day * 100 + 18 * 3_600_000);
        assert_eq!(presets[2].until_ms, day * 101 + 9 * 3_600_000);
        assert_eq!(presets[3].until_ms, day * 107 + 9 * 3_600_000);
        let evening = day * 100 + 19 * 3_600_000;
        assert_eq!(
            snooze_presets(evening, 0)[1].until_ms,
            evening + 3 * 3_600_000
        );
    }

    #[test]
    fn custom_snooze_prefers_a_duration_then_a_future_time() {
        let now = 1_000_000;
        let later = now + 60_000;
        assert_eq!(
            custom_snooze_until(now, " 2 ", SnoozeUnit::Hours, Some(later)),
            Some(now + 2 * 3_600_000),
            "a duration wins over the picked time"
        );
        assert_eq!(
            custom_snooze_until(now, "", SnoozeUnit::Hours, Some(later)),
            Some(later)
        );
        assert_eq!(
            custom_snooze_until(now, "0", SnoozeUnit::Days, Some(later)),
            Some(later)
        );
        assert_eq!(
            custom_snooze_until(now, "abc", SnoozeUnit::Days, Some(now)),
            None,
            "a past time keeps the dialog open"
        );
        assert_eq!(custom_snooze_until(now, "", SnoozeUnit::Days, None), None);
        assert_eq!(SnoozeUnit::from_label("minutes"), SnoozeUnit::Minutes);
        assert_eq!(
            SnoozeUnit::from_label("weeks"),
            SnoozeUnit::Hours,
            "hours is the default"
        );
        assert_eq!(
            SnoozeUnit::ALL.map(SnoozeUnit::label),
            ["minutes", "hours", "days"]
        );
    }

    #[test]
    fn thread_menu_rows_are_one_list_for_both_apps() {
        let labels = |facts: ThreadMenuFacts| -> Vec<&'static str> {
            thread_menu(facts, 0, 0)
                .iter()
                .map(|row| {
                    if *row == ThreadMenuEntry::Separator {
                        "---"
                    } else {
                        row.label()
                    }
                })
                .collect()
        };
        assert_eq!(
            labels(ThreadMenuFacts::default()),
            [
                "Pin",
                "Settle",
                "---",
                "In 1 hour",
                "Later today",
                "Tomorrow",
                "Next week",
                "Custom…",
                "---",
                "Rename",
                "Regenerate title",
                "---",
                "Delete thread",
            ]
        );
        let busy = ThreadMenuFacts {
            pinned: true,
            settled: true,
            snoozed: true,
            title_action_disabled: true,
            has_draft: true,
            has_project: true,
            archive: Some(false),
        };
        assert_eq!(
            labels(busy),
            [
                "Unpin",
                "Unsettle",
                "Wake thread",
                "Project settings",
                "---",
                "In 1 hour",
                "Later today",
                "Tomorrow",
                "Next week",
                "Custom…",
                "---",
                "Rename",
                "Regenerate title",
                "Discard draft",
                "---",
                "Archive thread",
                "Delete thread",
            ]
        );
        let rows = thread_menu(busy, 0, 0);
        assert!(
            !rows.contains(&ThreadMenuEntry::RegenerateTitle { enabled: true }),
            "the client can disable title regeneration"
        );
        assert!(
            rows.contains(&ThreadMenuEntry::Archive { enabled: false }),
            "a running thread can't be archived"
        );
        assert_eq!(rows.last(), Some(&ThreadMenuEntry::Delete));
        assert!(rows
            .iter()
            .filter(|row| row.destructive())
            .eq([&ThreadMenuEntry::Delete]));
        assert!(!ThreadMenuEntry::Separator.enabled());
        assert!(ThreadMenuEntry::SnoozeCustom.enabled());
    }

    #[test]
    fn archive_copy_is_shared() {
        assert_eq!(
            thread_archive_question("Plan"),
            "Archive \u{201c}Plan\u{201d}?"
        );
        assert_eq!(archived_timing(true, "3m"), "Archived 3m ago");
        assert_eq!(archived_timing(true, "now"), "Archived just now");
        assert_eq!(archived_timing(false, "2d"), "Last active 2d ago");
        assert_eq!(archived_count(1), "1 archived thread");
        assert_eq!(archived_count(3), "3 archived threads");
    }

    #[test]
    fn the_delete_shortcut_is_command_backspace() {
        for key in ["Backspace", "backspace", "Delete", "delete"] {
            assert!(is_thread_delete_key(key, true, false, false), "{key}");
        }
        assert!(!is_thread_delete_key("Backspace", false, false, false));
        assert!(!is_thread_delete_key("Backspace", true, true, false));
        assert!(!is_thread_delete_key("Backspace", true, false, true));
        assert!(!is_thread_delete_key("d", true, false, false));
        assert_eq!(
            thread_delete_question("Fix parser"),
            "Delete \u{201c}Fix parser\u{201d}?"
        );
    }

    #[test]
    fn title_instructions_apply_prefix_and_cap() {
        assert_eq!(
            apply_title_instructions("Fix the parser", "prefix: bruhs\nmax 12"),
            "bruhs Fix th"
        );
        assert_eq!(apply_title_instructions("   ", ""), "New thread");
        assert_eq!(
            apply_title_instructions("bruhs notes", "prefix: bruhs"),
            "bruhs notes"
        );
    }

    #[test]
    fn undo_lasts_five_seconds() {
        assert!(undo_open(1_000, 1_000 + UNDO_MS - 1));
        assert!(!undo_open(1_000, 1_000 + UNDO_MS));
    }
}
