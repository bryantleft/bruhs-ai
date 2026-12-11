//! Meeting summarization. `summarize_segments(segments, model)` runs the
//! configured LLM with a structured-output prompt and returns a
//! `MeetingSummary` ready to persist on the Meeting record.

pub mod parser;
pub mod prompt;

use crate::agent::providers;
use bruhs_models::{MeetingSummary, Speaker, TranscriptSegment};

/// Longest summary reply accepted from the CLI, in bytes.
pub const MAX_RESULT_BYTES: usize = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SummarizeError {
    #[error("transcript is empty — nothing to summarize")]
    EmptyTranscript,
    /// The private working directory for the CLI could not be prepared.
    #[error("could not prepare a working directory for the summary: {0}")]
    Workspace(#[source] std::io::Error),
    #[error("claude sdk: {0}")]
    Sdk(#[from] providers::ClaudeStartError),
    /// The claude CLI exited unsuccessfully or could not be talked to.
    #[error("claude cli: {0}")]
    CliFailed(providers::ProcessFailure),
    /// The provider reported an error (an `error` event or an error
    /// result); carries its text.
    #[error("claude: {0}")]
    Provider(String),
    /// The reply exceeded [`MAX_RESULT_BYTES`].
    #[error("summary reply is larger than {MAX_RESULT_BYTES} bytes")]
    ResultTooLarge,
    #[error("claude returned no text")]
    NoResponse,
    #[error("summary generation timed out")]
    TimedOut,
    #[error("parse: {0}")]
    Parse(#[from] parser::ParseError),
}

/// Default model id used for summarization. Phase 5 hardcodes this; a
/// per-user selector is Phase 5c work.
pub const DEFAULT_SUMMARIZE_MODEL: &str = "claude-sonnet-4-5";

/// Summarize the transcript with the local Claude Code CLI. Returns a fully populated
/// `MeetingSummary` with `generated_at` = current wall clock, alongside
/// raw per-person observations parsed from the response (may be empty when
/// the model omits the field or the transcript has no clear per-person signals).
///
/// When `extract_observations` is false the per_person_observations section is
/// omitted from the prompt entirely — no Claude tokens are spent on it.
pub async fn summarize_segments(
    segments: &[TranscriptSegment],
    speakers: &[Speaker],
    model: &str,
    extract_observations: bool,
) -> Result<(MeetingSummary, Vec<parser::PersonObservationRaw>), SummarizeError> {
    if segments.is_empty() {
        return Err(SummarizeError::EmptyTranscript);
    }
    let transcript = prompt::format_labeled_transcript(segments, speakers);
    let user_prompt = prompt::build_prompt(&transcript, extract_observations);

    // The CLI runs in a fresh, empty directory: with no tools and no project
    // files around, nothing the transcript says can make it read or touch
    // the user's files.
    let workspace = tokio::task::spawn_blocking(bruhs_os::temp::tempdir)
        .await
        .map_err(|e| SummarizeError::Workspace(std::io::Error::other(e)))?
        .map_err(SummarizeError::Workspace)?;

    let reply = providers::summarize(&user_prompt, model, workspace.path()).await;
    remove_workspace(workspace);
    let reply = reply?;

    let generated_at = bruhs_time::Timestamp::now().as_millis();
    let (summary, raw_obs) = parser::parse_summary(&reply, model.to_string(), generated_at)?;
    Ok((summary, raw_obs))
}

/// Delete the CLI's scratch directory off the async workers.
fn remove_workspace(workspace: bruhs_os::temp::TempDir) {
    tokio::task::spawn_blocking(move || {
        if let Err(e) = workspace.close() {
            tracing::warn!("could not remove the summary working directory: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn summarize_segments_rejects_empty() {
        let err = summarize_segments(&[], &[], DEFAULT_SUMMARIZE_MODEL, true)
            .await
            .unwrap_err();
        assert!(matches!(err, SummarizeError::EmptyTranscript));
    }
}
