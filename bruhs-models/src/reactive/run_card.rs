//! Shared run-card copy, source labels, and interval formatting used by both
//! `bruhs-web` and `bruhs-desktop`.
use super::{ReactiveRun, RunOutcome, RunStatus, RunTrigger, SourceKind};
use crate::apps::{SOURCE_KIND_APP, SOURCE_KIND_OTHER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunNoteTone {
    Muted,
    Warning,
}

pub fn run_label(status: RunStatus) -> &'static str {
    match status {
        RunStatus::AwaitingReview => "Awaiting review",
        RunStatus::Queued => "Queued",
        RunStatus::Running => "Running",
        RunStatus::Completed => "Draft ready",
        RunStatus::Failed => "Failed",
        RunStatus::Interrupted => "Interrupted",
        RunStatus::Cancelled => "Cancelled",
        RunStatus::Merged => "Handled with another run",
    }
}

pub fn source_label(kind: &SourceKind) -> &'static str {
    match kind {
        SourceKind::Folder { .. } => "Folder",
        SourceKind::Http { .. } => "Website",
        SourceKind::Command { .. } => "Command",
        SourceKind::Once { .. } => "Once",
        SourceKind::Schedule { .. } => "Schedule",
        SourceKind::Calendar { .. } => "Calendar",
        SourceKind::Webhook => "Webhook",
        SourceKind::AppEvent { .. } => "App event",
        SourceKind::Custom => "Custom event",
        SourceKind::AppPoll { .. } => SOURCE_KIND_APP,
        SourceKind::Other => SOURCE_KIND_OTHER,
    }
}

/// Format milliseconds as decimal seconds (`5000` -> `"5"`, `1500` -> `"1.500"`).
pub fn format_interval_seconds(millis: u64) -> String {
    if millis.is_multiple_of(1_000) {
        (millis / 1_000).to_string()
    } else {
        format!("{}.{:03}", millis / 1_000, millis % 1_000)
    }
}

/// Parse decimal seconds (up to 3 fractional digits) into milliseconds.
pub fn parse_interval_millis(text: &str, allow_zero: bool) -> Result<u64, String> {
    let mut parts = text.trim().split('.');
    let whole = parts
        .next()
        .unwrap_or("")
        .parse::<u64>()
        .map_err(|_| "Enter a number of seconds.".to_string())?;
    let fraction = parts.next().unwrap_or("");
    if parts.next().is_some() || fraction.len() > 3 || !fraction.chars().all(|c| c.is_ascii_digit())
    {
        return Err("Use seconds with at most three decimal places.".into());
    }
    let fraction = format!("{fraction:0<3}")
        .parse::<u64>()
        .map_err(|_| "Enter a number of seconds.".to_string())?;
    let millis = whole
        .checked_mul(1_000)
        .and_then(|value| value.checked_add(fraction))
        .ok_or_else(|| "That interval is too long.".to_string())?;
    if millis == 0 && !allow_zero {
        Err("The interval must be greater than zero.".into())
    } else {
        Ok(millis)
    }
}

/// The first eight Unicode scalar values of a run id.
pub fn short_run_id(id: &str) -> &str {
    id.char_indices().nth(8).map_or(id, |(end, _)| &id[..end])
}

pub fn trigger_label(run: &ReactiveRun) -> &'static str {
    run.trigger.as_ref().map_or("Event", RunTrigger::label)
}

/// `"Notified"` or `"Asked"`; a silent run shows no badge.
pub fn outcome_badge(run: &ReactiveRun) -> Option<&'static str> {
    match run.report.as_ref()?.outcome {
        RunOutcome::Notify => Some("Notified"),
        RunOutcome::Ask => Some("Asked"),
        RunOutcome::Silent => None,
    }
}

/// Plain notes about batching and session continuity, in display order.
pub fn run_notes(run: &ReactiveRun) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(into) = run.merged_into.as_deref() {
        notes.push(format!("Handled with run {}", short_run_id(into)));
    }
    match run.merged_runs.len() {
        0 => {}
        1 => notes.push("Handled 1 more item in this run".to_owned()),
        count => notes.push(format!("Handled {count} more items in this run")),
    }
    if run.fresh_session {
        notes.push("Started a new conversation; memory carried over.".into());
    }
    // A run handled with another one keeps an explanation, not a failure.
    if run.status == RunStatus::Merged {
        notes.extend(run.error.clone());
    }
    notes
}

/// Batching, session, and report notes with tone, in display order.
pub fn run_notes_with_tone(run: &ReactiveRun) -> Vec<(String, RunNoteTone)> {
    let mut notes: Vec<(String, RunNoteTone)> = run_notes(run)
        .into_iter()
        .map(|text| (text, RunNoteTone::Muted))
        .collect();
    if let Some(warning) = report_warning(run) {
        notes.push((warning, RunNoteTone::Warning));
    }
    notes
}

/// The run's error, if it is one. Text on a merged run is informational
/// and appears among its notes instead.
pub fn run_error(run: &ReactiveRun) -> Option<&str> {
    run.error
        .as_deref()
        .filter(|_| run.status != RunStatus::Merged)
}

pub fn report_warning(run: &ReactiveRun) -> Option<String> {
    run.report_warning
        .as_deref()
        .map(|warning| format!("Report note: {warning}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ThreadId;
    use crate::reactive::RunReport;
    use crate::EpochMs;

    fn run() -> ReactiveRun {
        ReactiveRun {
            id: "run-1".into(),
            agent_id: "agent".into(),
            source_id: None,
            subscription_id: None,
            event_id: None,
            status: RunStatus::Completed,
            prompt: String::new(),
            thread_id: ThreadId::new_v4(),
            session_id: None,
            created_at: EpochMs::UNIX_EPOCH,
            updated_at: EpochMs::UNIX_EPOCH,
            not_before: EpochMs::UNIX_EPOCH,
            result: None,
            error: None,
            trigger: None,
            task_checkout: Default::default(),
            merged_runs: Vec::new(),
            merged_into: None,
            report: None,
            report_warning: None,
            fresh_session: false,
            context_tokens: None,
            owner_message: None,
        }
    }

    #[test]
    fn run_cards_explain_triggers_batches_sessions_and_report_outcomes() {
        let mut quiet = run();
        assert_eq!(trigger_label(&quiet), "Event");
        assert_eq!(outcome_badge(&quiet), None);
        assert!(run_notes(&quiet).is_empty());
        assert!(run_notes_with_tone(&quiet).is_empty());
        quiet.report = Some(RunReport::default());
        assert_eq!(outcome_badge(&quiet), None);

        let mut merged = run();
        merged.status = RunStatus::Merged;
        merged.merged_into = Some("abcdef0123456789".into());
        merged.trigger = Some(RunTrigger::FollowUp {
            follow_up_id: "f".into(),
        });
        assert_eq!(run_label(merged.status), "Handled with another run");
        assert_eq!(trigger_label(&merged), "Follow-up");
        assert_eq!(
            run_notes(&merged),
            vec!["Handled with run abcdef01".to_string()]
        );

        merged.error = Some("Handled together with an earlier queued item.".into());
        assert_eq!(run_error(&merged), None);
        assert_eq!(
            run_notes_with_tone(&merged).last(),
            Some(&(
                "Handled together with an earlier queued item.".to_string(),
                RunNoteTone::Muted
            ))
        );

        let mut failed = run();
        failed.status = RunStatus::Failed;
        failed.error = Some("The provider exited.".into());
        assert_eq!(run_error(&failed), Some("The provider exited."));
        assert!(run_notes(&failed).is_empty());

        let mut batch = run();
        batch.merged_runs = vec!["a".into()];
        assert_eq!(
            run_notes(&batch),
            vec!["Handled 1 more item in this run".to_string()]
        );
        batch.merged_runs = vec!["a".into(), "b".into()];
        batch.fresh_session = true;
        batch.report_warning = Some("A follow-up key was invalid.".into());
        batch.report = Some(RunReport {
            outcome: RunOutcome::Ask,
            ..RunReport::default()
        });
        assert_eq!(outcome_badge(&batch), Some("Asked"));
        assert_eq!(
            report_warning(&batch).as_deref(),
            Some("Report note: A follow-up key was invalid.")
        );
        assert_eq!(
            run_notes_with_tone(&batch),
            vec![
                (
                    "Handled 2 more items in this run".to_string(),
                    RunNoteTone::Muted
                ),
                (
                    "Started a new conversation; memory carried over.".to_string(),
                    RunNoteTone::Muted
                ),
                (
                    "Report note: A follow-up key was invalid.".to_string(),
                    RunNoteTone::Warning
                ),
            ]
        );
        assert_eq!(short_run_id("short"), "short");
    }

    #[test]
    fn interval_formatting_and_parsing_cover_boundaries() {
        assert_eq!(format_interval_seconds(5_000), "5");
        assert_eq!(format_interval_seconds(1_250), "1.250");
        assert_eq!(parse_interval_millis("5", false).unwrap(), 5_000);
        assert_eq!(parse_interval_millis("1.25", false).unwrap(), 1_250);
        assert_eq!(parse_interval_millis("0", true).unwrap(), 0);
        assert!(parse_interval_millis("0", false).is_err());
        assert!(parse_interval_millis("1.2345", true).is_err());
        assert!(parse_interval_millis("abc", true).is_err());
        assert!(parse_interval_millis("999999999999999999", true).is_err());
    }

    #[test]
    fn run_and_source_labels_cover_all_variants() {
        for status in [
            RunStatus::AwaitingReview,
            RunStatus::Queued,
            RunStatus::Running,
            RunStatus::Completed,
            RunStatus::Failed,
            RunStatus::Interrupted,
            RunStatus::Cancelled,
            RunStatus::Merged,
        ] {
            assert!(!run_label(status).is_empty());
        }
        assert_eq!(source_label(&SourceKind::Webhook), "Webhook");
        assert_eq!(source_label(&SourceKind::Custom), "Custom event");
        assert_eq!(source_label(&SourceKind::Other), SOURCE_KIND_OTHER);
    }
}
