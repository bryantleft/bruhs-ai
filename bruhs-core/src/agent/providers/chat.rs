//! Adapt native Claude and Codex events for an active Bruhs chat.
use super::{claude as claude_sdk_rs, codex as codex_sdk_rs};
use crate::agent::{
    is_error_event, release_turn_permissions, McpServerInfo, PendingPermission, Permissions,
    QueryEvent, Steers, TurnContext, UsageInfo,
};
use bruhs_models::ids::ThreadId;
use std::sync::PoisonError;

/// Drops the steer handle for one turn. Held by the Claude producer so a
/// late write cannot hit a closed stdin.
struct SteerGuard {
    steers: Steers,
    thread_id: ThreadId,
}

impl Drop for SteerGuard {
    fn drop(&mut self) {
        self.steers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.thread_id);
    }
}

/// A turn total (`result.usage`): no window size, see [`UsageInfo`].
impl From<claude_sdk_rs::UsageInfo> for UsageInfo {
    fn from(usage: claude_sdk_rs::UsageInfo) -> Self {
        Self {
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cache_read_input_tokens: usage.cache_read_input_tokens,
            cache_creation_input_tokens: usage.cache_creation_input_tokens,
            context_tokens: None,
        }
    }
}

impl UsageInfo {
    /// One Claude model request (`message_delta`): its input, cache reads
    /// and cache writes are the window the request filled.
    fn claude_request(usage: claude_sdk_rs::UsageInfo) -> Self {
        let mut usage = Self::from(usage);
        usage.context_tokens = Some(bruhs_models::logic::compact::context_tokens(
            usage.input_tokens,
            usage.cache_read_input_tokens,
            usage.cache_creation_input_tokens,
        ));
        usage
    }
}

/// Codex reports cache reads but not cache writes, and its `input_tokens`
/// already includes the cached ones. bruhs follows Claude, where input and
/// cache reads are disjoint, so the cached part is taken out of input.
impl From<codex_sdk_rs::UsageInfo> for UsageInfo {
    fn from(usage: codex_sdk_rs::UsageInfo) -> Self {
        Self {
            input_tokens: usage.input_tokens.saturating_sub(usage.cached_input_tokens),
            output_tokens: usage.output_tokens,
            cache_read_input_tokens: usage.cached_input_tokens,
            cache_creation_input_tokens: 0,
            context_tokens: usage.context_input_tokens,
        }
    }
}

pub(super) async fn stream_claude(
    options: claude_sdk_rs::QueryOptions,
    turn: TurnContext,
    permissions: Permissions,
    steers: Steers,
    interactive_questions: bool,
) {
    let mut stream = match claude_sdk_rs::query(options) {
        Ok(stream) => stream,
        Err(e) => {
            turn.send_start_error(e.to_string()).await;
            return;
        }
    };
    turn.register_process(stream.process_id);
    let responder = stream.responder();
    steers
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(turn.owner.thread_id.clone(), responder.clone());
    let _steer = SteerGuard {
        steers,
        thread_id: turn.owner.thread_id.clone(),
    };
    let mut reported_error = false;
    let mut completed = None;
    let mut consumer_alive = loop {
        let event = tokio::select! {
            // The caller dropped the stream: stop now (dropping `stream`
            // kills the CLI) instead of at the next event.
            () = turn.tx.closed() => break false,
            event = tokio_stream::StreamExt::next(&mut stream) => match event {
                Some(event) => event,
                None => break true,
            },
        };
        if matches!(event, claude_sdk_rs::QueryEvent::ProcessFailed(_)) && reported_error {
            // The turn already ended with an error; the exit status
            // that follows it adds nothing for the user.
            continue;
        }
        let cli_cost_usd = match &event {
            claude_sdk_rs::QueryEvent::Result { total_cost_usd, .. } => *total_cost_usd,
            _ => None,
        };
        let event = map_claude_event(event, interactive_questions);
        reported_error |= is_error_event(&event);
        turn.remember_session(&event);
        if let QueryEvent::Result {
            usage, session_id, ..
        } = &event
        {
            turn.record_usage(usage, Some(session_id), cli_cost_usd)
                .await;
        }
        if matches!(
            event,
            QueryEvent::Result {
                is_error: false,
                ..
            }
        ) {
            // A result can precede a failed exit. Consumers stop on success,
            // so keep it private until the SDK settles the whole process.
            completed = Some(event);
            continue;
        }
        match &event {
            QueryEvent::PermissionRequest {
                id,
                input,
                can_answer,
                ..
            } => {
                permissions.write().await.insert(
                    id.clone(),
                    PendingPermission {
                        owner: turn.owner.clone(),
                        input: input.clone(),
                        can_answer: *can_answer,
                        question_files: Vec::new(),
                        events: turn.tx.clone(),
                        responder: responder.clone(),
                    },
                );
            }
            QueryEvent::PermissionCancelled { id } => {
                let mut pending = permissions.write().await;
                if pending
                    .get(id)
                    .is_some_and(|request| request.owner == turn.owner)
                {
                    pending.remove(id);
                }
            }
            _ => {}
        }
        if !turn.forward(event).await {
            break false;
        }
    };
    // Whatever this turn still has pending can no longer be answered: the
    // CLI is gone (stream ended) or the client left (stream dropped).
    release_turn_permissions(&mut *permissions.write().await, &turn.owner);
    if consumer_alive && !reported_error {
        consumer_alive = turn
            .forward(completed.unwrap_or_else(|| {
                QueryEvent::Error(
                    "Claude ended without a turn completion receipt. Review the output and workspace before explicitly retrying.".into(),
                )
            }))
            .await;
    }
    turn.finish(consumer_alive);
}

/// `record_lean`: the lean-session list to add this turn's new session to.
pub(super) async fn stream_codex(
    options: codex_sdk_rs::QueryOptions,
    turn: TurnContext,
    mut record_lean: Option<std::path::PathBuf>,
) {
    let started = std::time::Instant::now();
    let mut session_id = match &options.session {
        codex_sdk_rs::Session::Resume(id) => Some(id.clone()),
        _ => None,
    };
    let mut answer = String::new();
    let mut completed_usage = None;
    let mut stream = match codex_sdk_rs::query(options) {
        Ok(stream) => stream,
        Err(e) => {
            turn.send_start_error(e.to_string()).await;
            return;
        }
    };
    turn.register_process(stream.process_id);
    let mut reported_error = false;
    let mut consumer_alive = loop {
        let event = tokio::select! {
            () = turn.tx.closed() => break false,
            event = tokio_stream::StreamExt::next(&mut stream) => match event {
                Some(event) => event,
                None => break true,
            },
        };
        if matches!(event, codex_sdk_rs::QueryEvent::ProcessFailed(_)) && reported_error {
            // The turn already ended with an error; the exit status
            // that follows it adds nothing for the user.
            continue;
        }
        let event = map_codex_event(event, &turn.model);
        match &event {
            QueryEvent::Init { session_id: id, .. } => session_id = Some(id.clone()),
            QueryEvent::Text(text) => answer.clone_from(text),
            QueryEvent::Usage(usage) => {
                completed_usage = Some(usage.clone());
                turn.record_usage(usage, session_id.as_deref(), None).await;
            }
            _ => {}
        }
        if let QueryEvent::Init { session_id, .. } = &event {
            if let Some(file) = record_lean.take() {
                let id = session_id.clone();
                // A tiny append, off the async runtime, finished before the
                // id becomes resumable; a failure only costs the session its
                // lean resumes.
                let recorded =
                    tokio::task::spawn_blocking(move || crate::codex_lean::record(&file, &id))
                        .await;
                if let Ok(Err(error)) = recorded {
                    tracing::warn!(%error, "could not record a lean Codex session");
                }
            }
        }
        reported_error |= is_error_event(&event);
        turn.remember_session(&event);
        if !turn.forward(event).await {
            break false;
        }
    };
    if consumer_alive && !reported_error {
        // The SDK emits usage after process settlement, possibly followed by a
        // failed exit. Only EOF without that failure can complete the turn.
        let completion = match (completed_usage, session_id.filter(|id| !id.is_empty())) {
            (Some(usage), Some(session_id)) => QueryEvent::Result {
                result: answer,
                session_id,
                duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                usage,
                is_error: false,
            },
            _ => QueryEvent::Error(
                "Codex ended without a complete turn completion receipt and session ID. Review the output and workspace before explicitly retrying.".into(),
            ),
        };
        turn.remember_session(&completion);
        consumer_alive = turn.forward(completion).await;
    }
    turn.finish(consumer_alive);
}

pub(in crate::agent) fn map_claude_event(
    event: claude_sdk_rs::QueryEvent,
    interactive_questions: bool,
) -> QueryEvent {
    match event {
        claude_sdk_rs::QueryEvent::Init {
            session_id,
            model,
            tools,
            mcp_servers,
        } => QueryEvent::Init {
            session_id,
            model,
            tools,
            mcp_servers: mcp_servers
                .into_iter()
                .map(|server| McpServerInfo {
                    name: server.name,
                    status: server.status,
                })
                .collect(),
        },
        claude_sdk_rs::QueryEvent::Text(text) => QueryEvent::Text(text),
        claude_sdk_rs::QueryEvent::Thinking(text) => QueryEvent::Thinking(text),
        claude_sdk_rs::QueryEvent::ToolCall { id, tool, input } => {
            QueryEvent::ToolCall { id, tool, input }
        }
        claude_sdk_rs::QueryEvent::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => QueryEvent::ToolResult {
            tool_use_id,
            content,
            is_error,
        },
        claude_sdk_rs::QueryEvent::Usage(usage) => {
            QueryEvent::Usage(UsageInfo::claude_request(usage))
        }
        claude_sdk_rs::QueryEvent::Result {
            result,
            session_id,
            duration_ms,
            usage,
            is_error,
            errors,
            ..
        } => QueryEvent::Result {
            // Error results (`error_max_turns`, `error_during_execution`)
            // carry their reason in `errors` instead of `result`.
            result: if result.is_empty() && is_error {
                errors.join("\n")
            } else {
                result
            },
            session_id,
            duration_ms,
            usage: usage.into(),
            is_error,
        },
        claude_sdk_rs::QueryEvent::PermissionRequest {
            id,
            tool,
            input,
            tool_use_id,
            ..
        } => QueryEvent::PermissionRequest {
            id,
            can_answer: interactive_questions
                && tool == bruhs_models::logic::user_question::TOOL_NAME
                && bruhs_models::logic::user_question::questions(&input).is_some(),
            tool,
            input,
            tool_use_id,
        },
        claude_sdk_rs::QueryEvent::PermissionCancelled { id } => {
            QueryEvent::PermissionCancelled { id }
        }
        claude_sdk_rs::QueryEvent::Error(message) => QueryEvent::Error(message),
        claude_sdk_rs::QueryEvent::ProcessFailed(failure) => QueryEvent::Error(failure.to_string()),
        claude_sdk_rs::QueryEvent::Raw(value) => {
            crate::prompt_suggestion::observe_claude_quota(&value);
            QueryEvent::Raw(value)
        }
    }
}

pub(in crate::agent) fn map_codex_event(
    event: codex_sdk_rs::QueryEvent,
    model: &str,
) -> QueryEvent {
    match event {
        codex_sdk_rs::QueryEvent::Init { thread_id } => QueryEvent::Init {
            session_id: thread_id,
            model: Some(model.to_string()),
            tools: vec!["Bash".to_string()],
            mcp_servers: Vec::new(),
        },
        codex_sdk_rs::QueryEvent::Text(text) => QueryEvent::Text(text),
        codex_sdk_rs::QueryEvent::ToolCall { id, tool, input } => {
            QueryEvent::ToolCall { id, tool, input }
        }
        codex_sdk_rs::QueryEvent::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => QueryEvent::ToolResult {
            tool_use_id,
            content,
            is_error,
        },
        codex_sdk_rs::QueryEvent::Usage(usage) => QueryEvent::Usage(usage.into()),
        codex_sdk_rs::QueryEvent::Error(message) => QueryEvent::Error(message),
        // Often transient ("Reconnecting..."): pass it on as the raw event it
        // used to be rather than as an error, which consumers treat as the
        // end of the turn.
        codex_sdk_rs::QueryEvent::StreamError(message) => {
            QueryEvent::Raw(serde_json::json!({ "type": "error", "message": message }))
        }
        codex_sdk_rs::QueryEvent::ProcessFailed(failure) => QueryEvent::Error(failure.to_string()),
        codex_sdk_rs::QueryEvent::Raw(value) => QueryEvent::Raw(value),
    }
}
