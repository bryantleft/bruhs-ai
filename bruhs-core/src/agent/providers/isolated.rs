//! Provider options and completion handling for isolated text generation.
use super::{claude as claude_sdk_rs, codex as codex_sdk_rs, model_options, options};
use crate::prompt_suggestion::{quota, Instructions, ReplyUse, SuggestionError};
use bruhs_models::agent::AgentProvider;
#[cfg(test)]
use bruhs_models::delivery::generation::GenerationOptions;
use futures_util::StreamExt;
use std::path::Path;

pub(crate) async fn isolated_reply(
    provider: AgentProvider,
    prompt: &str,
    model: &str,
    instructions: &Instructions<'_>,
    cwd: &Path,
    purpose: ReplyUse<'_>,
) -> Result<String, SuggestionError> {
    let model = provider.model_id(model);
    let reply_limit = match (purpose, provider) {
        (ReplyUse::RequestedGuide, _) => 65_536,
        (_, AgentProvider::Codex) => 4096,
        _ => usize::MAX,
    };
    match provider {
        AgentProvider::Claude => {
            let reply = claude(prompt, model, instructions, cwd, purpose).await?;
            if reply.len() > reply_limit {
                return Err(SuggestionError::InvalidReply);
            }
            Ok(reply)
        }
        AgentProvider::Codex => codex(prompt, model, instructions, cwd, reply_limit, purpose).await,
        AgentProvider::Cursor
        | AgentProvider::Antigravity
        | AgentProvider::Grok
        | AgentProvider::OpenCode
        | AgentProvider::Acp => Err(SuggestionError::UnsupportedProvider),
    }
}

fn claude_options(
    prompt: &str,
    model: &str,
    instructions: &Instructions<'_>,
    cwd: &Path,
) -> claude_sdk_rs::QueryOptions {
    let mut options = options::claude_query_options_from_env(prompt);
    options.model = Some(model.to_owned());
    if let Some(selected) = instructions.generation {
        model_options::apply_claude(&mut options, selected);
    } else {
        options = options.effort("low");
        if !instructions.think {
            options = options.env("MAX_THINKING_TOKENS", "0");
        }
    }
    options
        .cwd(cwd)
        .tools(claude_sdk_rs::Tools::None)
        .system_prompt(instructions.text)
        .setting_sources(Vec::<String>::new())
        .persist_session(false)
        .env("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION", "false")
        .include_partial_messages(false)
}

async fn claude(
    prompt: &str,
    model: &str,
    instructions: &Instructions<'_>,
    cwd: &Path,
    purpose: ReplyUse<'_>,
) -> Result<String, SuggestionError> {
    let mut options = claude_options(prompt, model, instructions, cwd);
    if let ReplyUse::Naming(images) = purpose {
        use base64::Engine;
        options.images = images
            .iter()
            .map(|image| claude_sdk_rs::ImageInput {
                media_type: image.mime.into(),
                data: base64::engine::general_purpose::STANDARD.encode(&image.bytes),
            })
            .collect();
    }
    let mut stream = claude_sdk_rs::query(options)
        .map_err(|error| SuggestionError::Provider(error.to_string()))?;
    while let Some(event) = stream.next().await {
        match event {
            claude_sdk_rs::QueryEvent::Raw(event) => {
                quota::observe_claude(&event);
                if !matches!(purpose, ReplyUse::RequestedGuide)
                    && !quota::permits(AgentProvider::Claude).await
                {
                    return Err(SuggestionError::UsageReserved);
                }
            }
            claude_sdk_rs::QueryEvent::Result {
                result,
                is_error,
                errors,
                ..
            } => {
                return if is_error {
                    Err(SuggestionError::Provider(errors.join("; ")))
                } else {
                    Ok(result)
                };
            }
            claude_sdk_rs::QueryEvent::Error(error) => {
                return Err(SuggestionError::Provider(error));
            }
            claude_sdk_rs::QueryEvent::ProcessFailed(error) => {
                return Err(SuggestionError::Provider(error.to_string()));
            }
            _ => {}
        }
    }
    Err(SuggestionError::InvalidReply)
}

fn codex_options(
    prompt: &str,
    model: &str,
    instructions: &Instructions<'_>,
    cwd: &Path,
) -> Result<codex_sdk_rs::QueryOptions, SuggestionError> {
    use codex_sdk_rs::{ApprovalPolicy, CodexAccess, ConfigOverride, SandboxMode, Session};
    let mut options = options::codex_query_options(prompt)
        .cwd(cwd)
        .model(model)
        .session(Session::Ephemeral)
        .skip_git_repo_check(true)
        .ignore_user_config(true)
        .ignore_rules(true)
        .access(CodexAccess::Sandboxed {
            sandbox: SandboxMode::ReadOnly,
            approval: ApprovalPolicy::Never,
        })
        .developer_instructions(instructions.text);
    // No user MCP servers/plugins/hooks or project instructions in this empty
    // workspace. Retain CLI authentication.
    for (key, value) in [
        ("features.shell_tool", "false"),
        ("features.unified_exec", "false"),
        ("features.plugins", "false"),
        ("features.apps", "false"),
        ("features.multi_agent", "false"),
        ("features.browser_use", "false"),
        ("features.computer_use", "false"),
        ("web_search", "\"disabled\""),
    ] {
        options = options.config(
            ConfigOverride::new(key, value)
                .map_err(|error| SuggestionError::Provider(error.to_string()))?,
        );
    }
    if let Some(selected) = instructions.generation {
        model_options::apply_codex(&mut options, selected);
    } else {
        options.config.push(ConfigOverride::reasoning_effort("low"));
    }
    Ok(options)
}

async fn codex(
    prompt: &str,
    model: &str,
    instructions: &Instructions<'_>,
    cwd: &Path,
    reply_limit: usize,
    purpose: ReplyUse<'_>,
) -> Result<String, SuggestionError> {
    let mut options = codex_options(prompt, model, instructions, cwd)?;
    // codex exec takes image files. Keep an immutable snapshot outside the
    // empty working directory until the provider has finished reading them.
    let _snapshots = match purpose {
        ReplyUse::Naming(images) if !images.is_empty() => {
            let dir = bruhs_os::temp::tempdir()?;
            for (index, image) in images.iter().enumerate() {
                let extension = image
                    .mime
                    .strip_prefix("image/")
                    .expect("validated image MIME");
                let path = dir.path().join(format!("{index}.{extension}"));
                tokio::fs::write(&path, &image.bytes).await?;
                options.images.push(path);
            }
            Some(dir)
        }
        _ => None,
    };
    let mut stream = codex_sdk_rs::query(options)
        .map_err(|error| SuggestionError::Provider(error.to_string()))?;
    let mut text = String::new();
    while let Some(event) = stream.next().await {
        match event {
            codex_sdk_rs::QueryEvent::Text(reply) => {
                if reply.len() > reply_limit {
                    return Err(SuggestionError::InvalidReply);
                }
                text = reply;
            }
            codex_sdk_rs::QueryEvent::Error(error) => return Err(SuggestionError::Provider(error)),
            codex_sdk_rs::QueryEvent::ProcessFailed(error) => {
                return Err(SuggestionError::Provider(error.to_string()));
            }
            _ => {}
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_options_reach_each_isolated_provider() {
        let options: GenerationOptions =
            serde_json::from_value(serde_json::json!({"effort":"ultra","service_tier":"priority","cyber_access_program":"standard"}))
                .unwrap();
        let mut request = Instructions {
            text: "Write a title",
            think: false,
            generation: Some(&options),
        };
        let cwd = Path::new("/tmp/empty");
        let codex = codex_options("context", "gpt-6.1-sol", &request, cwd).unwrap();
        let config = |key| {
            codex
                .config
                .iter()
                .filter(|c| c.key() == key)
                .map(|c| c.value())
                .collect::<Vec<_>>()
        };
        assert!(codex.standard_cyber_access);
        assert_eq!(config("model_reasoning_effort"), [r#""ultra""#]);
        assert_eq!(config("service_tier"), [r#""priority""#]);
        let opus = serde_json::from_value(
            serde_json::json!({"effort":"xhigh","fast_mode":"on","ultracode":"on"}),
        )
        .unwrap();
        request.generation = Some(&opus);
        let result = claude_options("context", "claude-opus-4-8", &request, cwd);
        assert_eq!(result.effort.as_deref(), Some("xhigh"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(result.settings.as_deref().unwrap()).unwrap(),
            serde_json::json!({"fastMode":true,"ultracode":true})
        );
        let haiku = serde_json::from_value(serde_json::json!({"thinking":"off"})).unwrap();
        request.generation = Some(&haiku);
        let result = claude_options("context", "claude-haiku-4-5", &request, cwd);
        assert!(result.effort.is_none());
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(result.settings.as_deref().unwrap()).unwrap(),
            serde_json::json!({"alwaysThinkingEnabled":false})
        );
    }

    #[test]
    fn only_jobs_that_think_may_think() {
        let quiet = claude_options(
            "context",
            "claude-haiku-4-5",
            &Instructions {
                text: "x",
                think: false,
                generation: None,
            },
            Path::new("/tmp/empty"),
        );
        assert!(quiet
            .env
            .iter()
            .any(|(key, value)| key == "MAX_THINKING_TOKENS" && value == "0"));
        let thinking = claude_options(
            "context",
            "claude-haiku-4-5",
            &Instructions {
                text: "x",
                think: true,
                generation: None,
            },
            Path::new("/tmp/empty"),
        );
        assert!(!thinking
            .env
            .iter()
            .any(|(key, _)| key == "MAX_THINKING_TOKENS"));
    }

    #[test]
    fn predictions_never_resume_a_session_or_load_project_configuration() {
        let claude = claude_options(
            "context",
            "claude-sonnet-4-6",
            &Instructions {
                text: "Predict the next message",
                think: true,
                generation: None,
            },
            Path::new("/tmp/empty"),
        );
        assert_eq!(claude.tools, claude_sdk_rs::Tools::None);
        assert_eq!(claude.setting_sources, Some(Vec::new()));
        assert!(claude.resume.is_none() && !claude.permission_prompts);
        assert!(
            !claude.persist_session,
            "predictions never accumulate saved sessions"
        );
        let codex = codex_options(
            "context",
            "gpt-6.1-sol",
            &Instructions {
                text: "Predict the next message",
                think: true,
                generation: None,
            },
            Path::new("/tmp/empty"),
        )
        .unwrap();
        assert_eq!(codex.session, codex_sdk_rs::Session::Ephemeral);
        assert!(codex.ignore_user_config && codex.ignore_rules);
        assert_eq!(
            codex.access,
            codex_sdk_rs::CodexAccess::Sandboxed {
                sandbox: codex_sdk_rs::SandboxMode::ReadOnly,
                approval: codex_sdk_rs::ApprovalPolicy::Never
            }
        );
    }
}
