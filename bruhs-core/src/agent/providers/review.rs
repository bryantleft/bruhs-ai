//! Provider options and completion handling for read-only reviews.
use super::{claude as claude_sdk_rs, codex as codex_sdk_rs, options};
use crate::{agent::UsageInfo, second_opinion::ReviewError};
use bruhs_models::{agent::AgentProvider, logic::handoff::SECOND_OPINION_MAX_TURNS};
use codex_sdk_rs::{ApprovalPolicy, CodexAccess, SandboxMode, Session};
use options::{claude_query_options_from_env, codex_query_options};
use tokio_stream::StreamExt;

pub(crate) async fn review(
    reviewer: AgentProvider,
    prompt: String,
    project_path: &str,
    model: Option<String>,
) -> Result<(String, UsageInfo), ReviewError> {
    match reviewer {
        AgentProvider::Claude => review_with_claude(prompt, project_path, model).await,
        AgentProvider::Codex => review_with_codex(prompt, project_path, model).await,
        AgentProvider::Cursor
        | AgentProvider::Antigravity
        | AgentProvider::Grok
        | AgentProvider::OpenCode
        | AgentProvider::Acp => Err(ReviewError::Failed(
            "Second-opinion reviews require Claude Code or Codex.".into(),
        )),
    }
}

/// Claude options for a review: no settings files, no permission prompts
/// and only deny rules (the user's and the project's, plus the write tools),
/// so only reads and searches run.
fn claude_review_options(
    prompt: String,
    project_path: &str,
    model: Option<&str>,
) -> claude_sdk_rs::QueryOptions {
    let mut options = claude_query_options_from_env(&prompt)
        .cwd(project_path)
        .permission_mode(claude_sdk_rs::PermissionMode::Default)
        .permission_prompts(false)
        .include_partial_messages(false)
        .max_turns(SECOND_OPINION_MAX_TURNS);
    // A review must not quote a file the user or the project walled off.
    let mut files = options::user_claude_settings();
    files.extend(options::claude_settings_in(
        &std::path::Path::new(project_path).join(".claude"),
    ));
    options.setting_sources = Some(Vec::new());
    options.settings = Some(options::reviewer_settings(&files));
    options.model = Some(
        model
            .unwrap_or(bruhs_models::agent::DEFAULT_AGENT_MODEL)
            .to_string(),
    );
    options
}

/// Codex options for a review: read-only sandbox, never asks, not saved,
/// and lean (no plugins: a review reads and runs commands, nothing more).
fn codex_review_options(
    prompt: String,
    project_path: &str,
    model: Option<&str>,
) -> codex_sdk_rs::QueryOptions {
    let mut options = codex_query_options(prompt)
        .cwd(project_path)
        .access(CodexAccess::Sandboxed {
            sandbox: SandboxMode::ReadOnly,
            approval: ApprovalPolicy::Never,
        })
        .session(Session::Ephemeral)
        .skip_git_repo_check(true);
    options::lean_codex(&mut options);
    // `None` leaves the model to the user's Codex configuration.
    if let Some(model) = model {
        options = options.model(model);
    }
    options
}

async fn review_with_claude(
    prompt: String,
    project_path: &str,
    model: Option<String>,
) -> Result<(String, UsageInfo), ReviewError> {
    let options = claude_review_options(prompt, project_path, model.as_deref());
    let mut stream =
        claude_sdk_rs::query(options).map_err(|error| ReviewError::Failed(error.to_string()))?;
    let mut failure = None;
    while let Some(event) = stream.next().await {
        match event {
            claude_sdk_rs::QueryEvent::Result {
                result,
                usage,
                is_error,
                errors,
                ..
            } => {
                if is_error && result.trim().is_empty() {
                    let reason = errors.join("; ");
                    return Err(ReviewError::Failed(if reason.is_empty() {
                        "The Claude review failed.".into()
                    } else {
                        reason
                    }));
                }
                return Ok((result, usage.into()));
            }
            claude_sdk_rs::QueryEvent::ProcessFailed(error) => failure = Some(error.to_string()),
            claude_sdk_rs::QueryEvent::Error(message) => failure = Some(message),
            _ => {}
        }
    }
    Err(ReviewError::Failed(failure.unwrap_or_else(|| {
        "The Claude review ended without an answer.".into()
    })))
}

async fn review_with_codex(
    prompt: String,
    project_path: &str,
    model: Option<String>,
) -> Result<(String, UsageInfo), ReviewError> {
    let options = codex_review_options(prompt, project_path, model.as_deref());
    let mut stream =
        codex_sdk_rs::query(options).map_err(|error| ReviewError::Failed(error.to_string()))?;
    let (mut text, mut usage, mut failure) = (String::new(), UsageInfo::default(), None);
    while let Some(event) = stream.next().await {
        match event {
            // Each agent message is complete; the last one is the answer.
            codex_sdk_rs::QueryEvent::Text(message) => text = message,
            codex_sdk_rs::QueryEvent::Usage(reported) => usage = reported.into(),
            codex_sdk_rs::QueryEvent::Error(message) => failure = Some(message),
            codex_sdk_rs::QueryEvent::ProcessFailed(error) => failure = Some(error.to_string()),
            _ => {}
        }
    }
    match failure {
        Some(message) if text.trim().is_empty() => Err(ReviewError::Failed(message)),
        _ => Ok((text, usage)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claude_review_is_lean_bounded_and_cannot_ask_for_writes() {
        let options = claude_review_options("p".into(), "/tmp", None);
        assert!(!options.permission_prompts, "nothing can be approved");
        assert_eq!(
            options.permission_mode,
            Some(claude_sdk_rs::PermissionMode::Default),
            "never bypass"
        );
        assert_eq!(options.max_turns, Some(SECOND_OPINION_MAX_TURNS));
        assert_eq!(options.setting_sources, Some(Vec::new()));
        let settings: serde_json::Value =
            serde_json::from_str(options.settings.as_deref().unwrap()).unwrap();
        let deny = settings["permissions"]["deny"].as_array().unwrap();
        assert!(deny.contains(&"Edit".into()) && deny.contains(&"Write".into()));
        assert!(settings["permissions"].get("allow").is_none());
        assert_eq!(options.resume, None);
    }

    #[test]
    fn a_codex_review_is_read_only_lean_and_not_saved() {
        let options = codex_review_options("p".into(), "/tmp", None);
        assert_eq!(options.session, Session::Ephemeral);
        assert!(options
            .config
            .iter()
            .any(|c| c.key() == "features.plugins" && c.value() == "false"));
        assert_eq!(
            options.access,
            CodexAccess::Sandboxed {
                sandbox: SandboxMode::ReadOnly,
                approval: ApprovalPolicy::Never,
            }
        );
        assert_eq!(options.model, None);
    }

    #[test]
    fn a_review_runs_on_the_model_the_user_chose_for_it() {
        let claude = claude_review_options("p".into(), "/tmp", Some("claude-haiku-4-5"));
        assert_eq!(claude.model.as_deref(), Some("claude-haiku-4-5"));
        let default = claude_review_options("p".into(), "/tmp", None);
        assert_eq!(
            default.model.as_deref(),
            Some(bruhs_models::agent::DEFAULT_AGENT_MODEL)
        );
        let codex = codex_review_options("p".into(), "/tmp", Some("gpt-5.5"));
        assert_eq!(codex.model.as_deref(), Some("gpt-5.5"));
    }
}
