//! Tool-free provider execution for transcript summaries.
use super::{claude, options};
use crate::summarize::{SummarizeError, MAX_RESULT_BYTES};
use claude::{QueryEvent, Tools};
use futures_core::Stream;
use futures_util::StreamExt;
use std::path::Path;

/// How long one summary may take.
const SUMMARY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

pub(crate) async fn summarize(
    prompt: &str,
    model: &str,
    cwd: &Path,
) -> Result<String, SummarizeError> {
    let stream = claude::query(summary_options(prompt, model, cwd))?;
    // The CLI is dropped before the caller removes its scratch directory.
    read_reply(stream, tokio::time::Instant::now() + SUMMARY_TIMEOUT).await
}

/// Claude options for one summary run in `cwd`. Tool-free: no tools and no
/// inherited MCP servers, so the reply is a single turn without a
/// `--max-turns` cap. No partial deltas either: only the final result is
/// read.
fn summary_options(prompt: &str, model: &str, cwd: &std::path::Path) -> claude::QueryOptions {
    options::claude_query_options_from_env(prompt)
        .cwd(cwd)
        .tools(Tools::None)
        .model(model)
        .include_partial_messages(false)
}

/// The final reply text from the CLI's events. Only the `result` is read,
/// never `Text`: with partial messages off no deltas arrive today, and
/// reading both would double the reply if that ever changed.
async fn read_reply<S>(
    mut stream: S,
    deadline: tokio::time::Instant,
) -> Result<String, SummarizeError>
where
    S: Stream<Item = QueryEvent> + Unpin,
{
    while let Some(event) = tokio::time::timeout_at(deadline, stream.next())
        .await
        .map_err(|_| SummarizeError::TimedOut)?
    {
        match event {
            QueryEvent::Error(message) => return Err(SummarizeError::Provider(message)),
            QueryEvent::ProcessFailed(failure) => return Err(SummarizeError::CliFailed(failure)),
            QueryEvent::Result {
                result,
                is_error: true,
                errors,
                ..
            } => {
                // Error results carry their reason in `errors`.
                let message = if result.is_empty() {
                    errors.join("\n")
                } else {
                    result
                };
                return Err(SummarizeError::Provider(message));
            }
            QueryEvent::Result { result, .. } if result.len() > MAX_RESULT_BYTES => {
                return Err(SummarizeError::ResultTooLarge);
            }
            QueryEvent::Result { result, .. } if result.trim().is_empty() => {
                return Err(SummarizeError::NoResponse);
            }
            QueryEvent::Result { result, .. } => return Ok(result),
            _ => {}
        }
    }
    Err(SummarizeError::NoResponse)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summarize::DEFAULT_SUMMARIZE_MODEL;

    fn result(text: &str, is_error: bool, errors: &[&str]) -> QueryEvent {
        QueryEvent::Result {
            result: text.to_string(),
            session_id: "s".into(),
            duration_ms: 1,
            usage: Default::default(),
            total_cost_usd: None,
            is_error,
            errors: errors.iter().map(|e| e.to_string()).collect(),
        }
    }

    async fn reply(events: Vec<QueryEvent>) -> Result<String, SummarizeError> {
        read_reply(
            futures_util::stream::iter(events),
            tokio::time::Instant::now() + SUMMARY_TIMEOUT,
        )
        .await
    }

    #[tokio::test]
    async fn the_result_text_is_the_reply() {
        let text = reply(vec![
            QueryEvent::Text("ignored delta".into()),
            result("{\"tldr\":\"x\"}", false, &[]),
        ])
        .await
        .unwrap();
        assert_eq!(text, "{\"tldr\":\"x\"}");
    }

    /// Provider failures used to be reported as "no response", hiding why.
    #[tokio::test]
    async fn provider_errors_keep_their_text() {
        let err = reply(vec![QueryEvent::Error("rate limited".into())])
            .await
            .unwrap_err();
        assert!(matches!(&err, SummarizeError::Provider(m) if m == "rate limited"));
        let err = reply(vec![result("", true, &["max turns", "again"])])
            .await
            .unwrap_err();
        assert!(matches!(&err, SummarizeError::Provider(m) if m == "max turns\nagain"));
        let err = reply(vec![result("bad things", true, &[])])
            .await
            .unwrap_err();
        assert!(matches!(&err, SummarizeError::Provider(m) if m == "bad things"));
    }

    #[tokio::test]
    async fn oversized_replies_are_their_own_error() {
        let big = "x".repeat(MAX_RESULT_BYTES + 1);
        let err = reply(vec![result(&big, false, &[])]).await.unwrap_err();
        assert!(matches!(err, SummarizeError::ResultTooLarge));
        let at_limit = "x".repeat(MAX_RESULT_BYTES);
        assert_eq!(
            reply(vec![result(&at_limit, false, &[])])
                .await
                .unwrap()
                .len(),
            MAX_RESULT_BYTES
        );
    }

    #[tokio::test]
    async fn empty_or_missing_results_are_no_response() {
        assert!(matches!(
            reply(vec![result("  ", false, &[])]).await,
            Err(SummarizeError::NoResponse)
        ));
        assert!(matches!(
            reply(vec![]).await,
            Err(SummarizeError::NoResponse)
        ));
    }

    #[test]
    fn the_cli_runs_tool_free_in_the_given_directory() {
        let dir = bruhs_os::temp::tempdir().unwrap();
        let options = summary_options("p", DEFAULT_SUMMARIZE_MODEL, dir.path());
        assert_eq!(options.cwd, dir.path());
        assert_eq!(options.tools, Tools::None);
        assert!(!options.include_partial_messages);
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_cli_times_out() {
        let err = read_reply(
            futures_util::stream::pending::<QueryEvent>(),
            tokio::time::Instant::now() + SUMMARY_TIMEOUT,
        )
        .await
        .unwrap_err();
        assert!(matches!(err, SummarizeError::TimedOut));
    }
}
