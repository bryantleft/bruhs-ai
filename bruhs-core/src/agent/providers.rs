//! The internal provider interface for Bruhs agent runs.
//! The orchestrator owns thread state and grants. This module configures
//! provider tools and transports and translates their output to Bruhs events.
use super::{McpServerInfo, Permissions, QueryEvent, Steers, TurnContext, UsageInfo};
use bruhs_models::agent::{AgentProvider, PermissionMode};
use std::path::PathBuf;

mod chat;
pub(crate) mod claude;
pub(crate) mod codex;
mod headless;
mod isolated;
mod mcp;
mod model_options;
mod options;
mod process;
mod review;
mod summary;

#[cfg(test)]
pub(super) use chat::{map_claude_event, map_codex_event};
pub(super) use headless::acp::{pending as pending_permissions, resolve as resolve_permission};
pub use headless::health;
pub(crate) use headless::metadata::claude_usage_metadata;
pub(super) use headless::models::list as list_models;
pub use headless::writer_catalog::{writer_catalog, writer_catalog_for_project};
#[cfg(test)]
pub(crate) use headless::writer_catalog::test_listings as writer_catalog_test_listings;
pub use options::claude_uses_api_key;
pub(super) use options::{
    apply_claude_autocompact, apply_effort, apply_lean_context, apply_workspace_trust,
    restrict_bruh_turn,
};
#[cfg(test)]
pub(super) use options::{
    apply_workspace_trust_flag, claude_permission_mode, claude_query_options, codex_access,
    restrict_unattended, reviewer_settings, FORGE_HOSTS, PARENT_SESSION_ENV, UNATTENDED_READ_TOOLS,
};
pub(crate) use options::{
    disable_codex_analytics, unattended_environment, unattended_shell_confined,
};
#[cfg(unix)]
pub(crate) use process::ProcessGroup;

pub(crate) use claude::Error as ClaudeStartError;
pub(crate) use isolated::isolated_reply;
pub(crate) use mcp::{McpPolicy, McpServer};
pub(super) use model_options::{apply as apply_model_options, requested_speed};
use options::CLI_TELEMETRY_OPT_OUT;
#[cfg(test)]
pub(crate) use options::{hidden_folder_rules, lean_claude_settings, lean_codex};
pub(crate) use process::ProcessFailure;
pub(crate) use review::review;
pub(crate) use summary::summarize;

pub(crate) fn opencode_executable() -> std::io::Result<PathBuf> {
    headless::executable(AgentProvider::OpenCode)
}

/// Prepared options for one provider turn. Use the shared methods to configure and run it.
pub(crate) enum ProviderQueryOptions {
    Claude(claude::QueryOptions),
    Codex(codex::QueryOptions),
    External(headless::Options),
}

impl ProviderQueryOptions {
    pub(super) fn supports_mcp(&self) -> bool {
        match self {
            Self::External(options) => options.supports_mcp(),
            Self::Claude(_) | Self::Codex(_) => true,
        }
    }

    pub(super) fn select_kiro(&mut self, selection: crate::agent_extensions::kiro::Selection) {
        if let Self::External(options) = self {
            options.kiro_selection = selection;
        }
    }

    pub(super) fn apply_secret_env(&mut self, vars: Vec<(String, String)>) {
        match self {
            Self::Claude(options) => options.env.extend(vars),
            Self::Codex(options) => options.env.extend(vars),
            Self::External(options) => options.secret_env = vars,
        }
    }

    /// Run any provider through the same Bruhs turn context and event stream.
    pub(super) async fn run_turn(
        self,
        turn: TurnContext,
        permissions: Permissions,
        steers: Steers,
        interactive_questions: bool,
        record_lean: Option<PathBuf>,
    ) {
        match self {
            Self::Claude(options) => {
                chat::stream_claude(options, turn, permissions, steers, interactive_questions)
                    .await;
            }
            Self::Codex(options) => {
                chat::stream_codex(options, turn, record_lean).await;
            }
            Self::External(options) => headless::stream(options, turn).await,
        }
    }
}
