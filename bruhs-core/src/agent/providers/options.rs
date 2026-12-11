//! Translate Bruhs turn configuration to provider options.
use super::{claude as claude_sdk_rs, codex as codex_sdk_rs, headless, ProviderQueryOptions};
use bruhs_models::{
    agent::{AgentProvider, PermissionMode},
    crew::{claude_deny_rules, effective_level, gate, AccessLevel, BruhAccess, Gate, GatedAction},
};
use codex_sdk_rs::{ApprovalPolicy, CodexAccess, SandboxMode};

pub(in crate::agent) fn apply_effort(options: &mut ProviderQueryOptions, effort: Option<&str>) {
    let Some(level) = effort.and_then(bruhs_models::logic::run_place::claude_effort) else {
        return;
    };
    match options {
        ProviderQueryOptions::Claude(options) => options.effort = Some(level.to_string()),
        ProviderQueryOptions::Codex(options) => options
            .config
            .push(codex_sdk_rs::ConfigOverride::reasoning_effort(level)),
        ProviderQueryOptions::External(_) => {}
    }
}

/// Set by the user to give every thread their full Claude settings.
/// Load no Claude settings files on a lean turn, but keep the user's
/// permission rules and hooks (see [`lean_claude_settings`]); run Codex
/// without its plugins (see [`lean_codex`]).
pub(in crate::agent) fn apply_lean_context(options: &mut ProviderQueryOptions, lean: bool) {
    if !lean {
        return;
    }
    match options {
        ProviderQueryOptions::Claude(options) => {
            lean_claude_settings(options, &user_claude_settings());
        }
        ProviderQueryOptions::Codex(options) => lean_codex(options),
        ProviderQueryOptions::External(_) => {}
    }
}

/// Isolate untrusted project repositories so headless agent CLIs cannot run
/// repository-local hooks, `apiKeyHelper`, `statusLine`, `.mcp.json`, or
/// project-local OpenCode/external configs before the user trusts the folder.
pub(crate) fn apply_workspace_trust(
    options: &mut ProviderQueryOptions,
    project_path: &str,
    unattended: bool,
) {
    if unattended {
        return;
    }
    let trusted = crate::workspace_trust::is_trusted(std::path::Path::new(project_path));
    apply_workspace_trust_flag(options, trusted);
}

pub(in crate::agent) fn apply_workspace_trust_flag(
    options: &mut ProviderQueryOptions,
    trusted: bool,
) {
    match options {
        ProviderQueryOptions::Claude(options) => {
            if !trusted {
                // Keep the user's own `~/.claude` settings when not already lean
                // (`Some([])`), while excluding project `.claude/settings*.json`.
                if options.setting_sources.is_none() {
                    options.setting_sources = Some(vec!["user".to_string()]);
                }
                // Never auto-load `.mcp.json` from an untrusted repository.
                options.strict_mcp_config = true;
            }
        }
        ProviderQueryOptions::Codex(_) => {}
        ProviderQueryOptions::External(options) => {
            options.workspace_trusted = trusted;
        }
    }
}

/// Make a Codex run lean: no plugins (`features.plugins=false`), which put
/// their tools and skill text in every request. Everything else in the
/// user's config stays: model, provider, reasoning effort, MCP servers
/// (deferred behind tool search, so they cost nothing up front) and ChatGPT
/// apps. Measured on a trivial turn (codex-cli 0.166): 24.0k → 17.9k
/// context tokens (−25.6%); `--ignore-user-config` reached only 22.8k,
/// because the built-in plugins load without it.
pub(crate) fn lean_codex(options: &mut codex_sdk_rs::QueryOptions) {
    let already = options
        .config
        .iter()
        .any(|entry| entry.key() == CODEX_PLUGINS_FEATURE);
    if !already {
        if let Ok(entry) = codex_sdk_rs::ConfigOverride::new(CODEX_PLUGINS_FEATURE, "false") {
            options.config.push(entry);
        }
    }
}

/// The Codex feature flag that loads plugins.
const CODEX_PLUGINS_FEATURE: &str = "features.plugins";

/// Tools an unattended run that may write gets without asking, so reads
/// never wait on the owner. Read only runs get `Tools::ReadOnly` instead.
pub(in crate::agent) const UNATTENDED_READ_TOOLS: [&str; 4] = ["Read", "Grep", "Glob", "LS"];

/// Code hosts a Full bruh's sandboxed shell may reach only when it can
/// deliver (push, merge, open pull requests); without Can deliver they are
/// refused outright rather than asked about.
pub(in crate::agent) const FORGE_HOSTS: [&str; 4] =
    ["github.com", "*.github.com", "gitlab.com", "*.gitlab.com"];

/// Whether an unattended turn at `access` on `provider` runs its shell in
/// Claude's bash sandbox, confined to the working folder (see
/// [`restrict_unattended`]). Only then may the permission gate let a Full
/// bruh's shell commands run without asking.
pub(crate) fn unattended_shell_confined(access: &BruhAccess, provider: AgentProvider) -> bool {
    provider == AgentProvider::Claude
        && effective_level(access.level, provider) == AccessLevel::Full
}

/// `--settings` for an unattended Claude turn at `access`: the deny rules
/// only (app tools, the user's own deny rules from `files`, and delivery
/// unless the gate allows it), plus the bash sandbox when the shell runs
/// without asking. Hooks and allow rules stay out: they could turn an
/// outside event into host-side actions before the gate runs.
fn unattended_claude_settings(
    access: &BruhAccess,
    files: &[serde_json::Value],
    servers: bool,
    hidden: &[std::path::PathBuf],
    secrets: bool,
) -> serde_json::Value {
    // With `servers`, the bruh's MCP servers are its workbench helper,
    // with its browser and app and mail tools (see
    // `workbench_tools::configure_bruh`), and, with `secrets`, its vault
    // keys' broker (`SecretBroker::configure_bruh`); each call reaches the
    // gate, which refuses every other app tool. Service connections are
    // never a bruh's (F27).
    let mut deny = if servers || secrets {
        Vec::new()
    } else {
        vec![serde_json::json!("mcp__*")]
    };
    if secrets {
        deny.push(serde_json::json!(crate::secrets::mcp::BRUH_CONNECTION_TOOL));
    }
    for file in files {
        deny.extend(
            file["permissions"]["deny"]
                .as_array()
                .into_iter()
                .flatten()
                .cloned(),
        );
    }
    deny.extend(
        claude_deny_rules(access, access.level)
            .into_iter()
            .map(serde_json::Value::from),
    );
    deny.extend(hidden_folder_rules(hidden).map(serde_json::Value::from));
    let mut settings = serde_json::json!({"permissions": {"deny": deny}});
    if unattended_shell_confined(access, AgentProvider::Claude) {
        // Writes outside the working folder fail and network hosts become
        // permission requests. Fail closed where the sandbox can't start,
        // never fall back to an unsandboxed command, and send every command
        // through the gate, which also catches the delivery forms the
        // prefix deny rules miss (`git -C dir push`).
        let hosts = if gate(access, access.level, GatedAction::Delivery) == Gate::Allow {
            "allowedDomains"
        } else {
            "deniedDomains"
        };
        settings["sandbox"] = serde_json::json!({
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "autoAllowBashIfSandboxed": false,
            "network": {hosts: FORGE_HOSTS},
        });
    }
    settings
}

/// Deny rules that keep a turn out of each of `folders`. `Read` rules also
/// cover Grep and Glob, and Claude's sandbox adds `Read` and `Edit` deny
/// paths to its own read and write blocks. A leading `//` makes a rule's
/// path absolute.
pub(crate) fn hidden_folder_rules(
    folders: &[std::path::PathBuf],
) -> impl Iterator<Item = String> + '_ {
    folders.iter().flat_map(|folder| {
        let folder = folder.to_string_lossy();
        let folder = folder.trim_end_matches('/');
        ["Read", "Edit"].map(|tool| format!("{tool}(/{folder}/**)"))
    })
}

/// What an unattended turn's environment keeps, read with `get`: logins,
/// locale, temp folders, certificates and the owner's proxies (both cases,
/// as tools differ on which they read). Nothing else, so event content
/// can't reach the daemon's integration tokens through a shell.
pub(crate) fn unattended_environment(
    get: impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    [
        "PATH",
        "HOME",
        // Claude's macOS keychain lookup uses USER to locate the signed-in account.
        "USER",
        "USERNAME",
        "USERPROFILE",
        "LANG",
        "LC_ALL",
        "CODEX_HOME",
        "CLAUDE_CONFIG_DIR",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "TMPDIR",
        "TEMP",
        "TMP",
        "SHELL",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
        "NODE_EXTRA_CA_CERTS",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "NO_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "no_proxy",
        "all_proxy",
        "SystemRoot",
        "WINDIR",
    ]
    .into_iter()
    .filter_map(|key| get(key).map(|value| (key.to_string(), value)))
    .collect()
}

/// Limit an unattended turn to `access` ([`restrict_unattended`]) and, with
/// `tools` (from [`bruh_tool_set`]), add the bruh's workbench helper as its
/// one server: `Some` with how that went, `None` when no helper is wanted.
/// The `mcp__*` deny is lifted only when a server is added.
pub(in crate::agent) fn restrict_bruh_turn(
    options: &mut ProviderQueryOptions,
    access: &BruhAccess,
    tools: Option<&crate::workbench_tools::BruhTools>,
    hidden: &[std::path::PathBuf],
    secrets: bool,
) -> Option<std::io::Result<()>> {
    restrict_unattended(options, access, tools.is_some(), hidden, secrets);
    tools.map(|tools| crate::workbench_tools::configure_bruh(options, tools))
}

/// Limit an unattended turn to `access` (already the effective level for
/// its provider): a filtered environment, no settings files, hooks or MCP
/// servers, and the tools, permission mode and sandbox for the level.
/// `servers` lets app tools through the deny rules, for the bruh's
/// workbench helper `workbench_tools::configure_bruh` adds next; `secrets`
/// does too, for the vault key broker, but never its connection tool.
pub(in crate::agent) fn restrict_unattended(
    options: &mut ProviderQueryOptions,
    access: &BruhAccess,
    servers: bool,
    hidden: &[std::path::PathBuf],
    secrets: bool,
) {
    // Event content must not gain access to the daemon's integration tokens
    // through a shell's environment. Provider logins remain on disk.
    let environment = unattended_environment(|key| std::env::var(key).ok());
    match options {
        ProviderQueryOptions::Claude(options) => {
            options.inherit_env = false;
            options.env = environment;
            options
                .env
                .extend(CLI_TELEMETRY_OPT_OUT.map(|(key, value)| (key.into(), value.into())));
            let read_tools = || {
                claude_sdk_rs::Tools::Allow(
                    UNATTENDED_READ_TOOLS
                        .iter()
                        .map(|t| t.to_string())
                        .collect(),
                )
            };
            let (tools, mode) = match access.level {
                AccessLevel::ReadOnly => (
                    claude_sdk_rs::Tools::ReadOnly,
                    claude_sdk_rs::PermissionMode::Plan,
                ),
                AccessLevel::Ask => (read_tools(), claude_sdk_rs::PermissionMode::Default),
                // Not Accept Edits: the CLI would accept in-folder edits
                // itself, and the gate's symlink check would never run.
                AccessLevel::Full => (read_tools(), claude_sdk_rs::PermissionMode::Default),
            };
            // Every ask reaches the run's permission handler, never a
            // silent denial (a turn built for bypass would have them off).
            options.permission_prompts = true;
            options.tools = tools;
            options.permission_mode = Some(mode);
            options.setting_sources = Some(Vec::new());
            options.settings = Some(
                unattended_claude_settings(
                    access,
                    &user_claude_settings(),
                    servers,
                    hidden,
                    secrets,
                )
                .to_string(),
            );
            // Start no MCP servers: not the user's, claude.ai connectors, or a
            // `.mcp.json` a Full bruh wrote into its folder, whose command
            // would run outside the shell sandbox. The bruh's workbench
            // helper and its vault key broker are the only ones added after
            // this.
            options.mcp_config = None;
            options.strict_mcp_config = true;
        }
        ProviderQueryOptions::Codex(options) => {
            options.inherit_env = false;
            options.env = environment;
            options.ignore_user_config = true;
            // Codex can't ask, so only Full writes, and only in its
            // workspace; workspace-write keeps the network off, so it can't
            // push either.
            let sandbox = match access.level {
                AccessLevel::Full => codex_sdk_rs::SandboxMode::WorkspaceWrite,
                AccessLevel::ReadOnly | AccessLevel::Ask => codex_sdk_rs::SandboxMode::ReadOnly,
            };
            options.access = codex_sdk_rs::CodexAccess::Sandboxed {
                sandbox,
                approval: codex_sdk_rs::ApprovalPolicy::Never,
            };
            // The folders Claude's deny rules name, through a Codex
            // permission profile: its sandbox reads everywhere otherwise
            // (BNLE-83).
            options.deny_read = hidden.to_vec();
            options.enable_web_search = false;
            options.config.clear();
            options
                .config
                .push(codex_sdk_rs::ConfigOverride::disable_analytics());
            for (key, value) in [
                ("features.plugins", "false"),
                ("features.apps", "false"),
                ("mcp_servers", "{}"),
                ("web_search", "\"disabled\""),
            ] {
                // These are fixed valid TOML paths, checked by the unit test.
                if let Ok(entry) = codex_sdk_rs::ConfigOverride::new(key, value) {
                    options.config.push(entry);
                }
            }
        }
        ProviderQueryOptions::External(options) => options.unattended(),
    }
}

/// Make `options` lean: no settings files, so none of the plugins, skills
/// or MCP servers they enable, with the safety parts of `files` (the user's
/// settings) passed back through `--settings`. Skipping the files would
/// otherwise also drop `permissions.deny`, which Claude enforces even in
/// bypass mode, and guard hooks. `defaultMode` stays out: bruhs's permission
/// mode decides.
pub(crate) fn lean_claude_settings(
    options: &mut claude_sdk_rs::QueryOptions,
    files: &[serde_json::Value],
) {
    options.setting_sources = Some(Vec::new());
    options.settings = safety_settings(files);
}

/// The user's Claude settings files, as the CLI would read them for a turn
/// in the home directory: `settings.json` and `settings.local.json` under
/// `$CLAUDE_CONFIG_DIR` (default `~/.claude`). Unreadable files are skipped.
pub(crate) fn user_claude_settings() -> Vec<serde_json::Value> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| bruhs_os::BaseDirs::new().map(|dirs| dirs.home_dir().join(".claude")));
    dir.map_or_else(Vec::new, |dir| claude_settings_in(&dir))
}

/// `settings.json` and `settings.local.json` in `dir` (a `.claude`
/// directory). Unreadable files are skipped.
pub(crate) fn claude_settings_in(dir: &std::path::Path) -> Vec<serde_json::Value> {
    ["settings.json", "settings.local.json"]
        .iter()
        .filter_map(|name| std::fs::read_to_string(dir.join(name)).ok())
        .filter_map(|text| serde_json::from_str(&text).ok())
        .collect()
}

/// Tools a read-only reviewer may never run, whatever the user allows.
const REVIEWER_DENIED_TOOLS: [&str; 3] = ["Edit", "Write", "NotebookEdit"];

/// `--settings` JSON for a read-only reviewer: only the deny rules from
/// `files` plus the write tools, and only `PreToolUse` guard hooks. The
/// user's `allow` rules stay out, since with no prompts they would let the
/// reviewer edit or commit unasked; so do side-effect hooks.
pub(crate) fn reviewer_settings(files: &[serde_json::Value]) -> String {
    let mut deny: Vec<serde_json::Value> = REVIEWER_DENIED_TOOLS
        .iter()
        .map(|tool| serde_json::Value::from(*tool))
        .collect();
    let mut guards = Vec::new();
    for file in files {
        for rule in file["permissions"]["deny"].as_array().into_iter().flatten() {
            if !deny.contains(rule) {
                deny.push(rule.clone());
            }
        }
        guards.extend(
            file["hooks"]["PreToolUse"]
                .as_array()
                .into_iter()
                .flatten()
                .cloned(),
        );
    }
    let mut settings = serde_json::json!({ "permissions": { "deny": deny } });
    if !guards.is_empty() {
        settings["hooks"] = serde_json::json!({ "PreToolUse": guards });
    }
    settings.to_string()
}

/// Permission rule lists and hooks merged from `files`, as `--settings`
/// JSON; `None` when there are none.
fn safety_settings(files: &[serde_json::Value]) -> Option<String> {
    let mut permissions = serde_json::Map::new();
    let mut hooks = serde_json::Map::new();
    for file in files {
        for key in ["allow", "ask", "deny", "additionalDirectories"] {
            let Some(rules) = file["permissions"][key].as_array() else {
                continue;
            };
            let merged = permissions
                .entry(key)
                .or_insert_with(|| serde_json::Value::Array(Vec::new()));
            if let Some(merged) = merged.as_array_mut() {
                for rule in rules {
                    if !merged.contains(rule) {
                        merged.push(rule.clone());
                    }
                }
            }
        }
        if let Some(events) = file["hooks"].as_object() {
            for (event, matchers) in events {
                let Some(matchers) = matchers.as_array() else {
                    continue;
                };
                let merged = hooks
                    .entry(event.clone())
                    .or_insert_with(|| serde_json::Value::Array(Vec::new()));
                if let Some(merged) = merged.as_array_mut() {
                    merged.extend(matchers.iter().cloned());
                }
            }
        }
    }
    let mut settings = serde_json::Map::new();
    if !permissions.is_empty() {
        settings.insert("permissions".into(), permissions.into());
    }
    if !hooks.is_empty() {
        settings.insert("hooks".into(), hooks.into());
    }
    (!settings.is_empty()).then(|| serde_json::Value::Object(settings).to_string())
}

pub(in crate::agent) fn apply_claude_autocompact(
    options: &mut ProviderQueryOptions,
    value: Option<&str>,
) {
    let Some(flag) = bruhs_models::logic::compact::autocompact_flag(value) else {
        return;
    };
    if let ProviderQueryOptions::Claude(options) = options {
        options.autocompact = Some(flag);
    }
}

impl ProviderQueryOptions {
    /// Prepare a chat turn for the selected runtime.
    pub(in crate::agent) fn for_turn(
        provider: AgentProvider,
        prompt: &str,
        project_path: &str,
        model: &str,
        permission_mode: PermissionMode,
        system_prompt: Option<&str>,
        session_id: Option<&str>,
    ) -> Self {
        let runtime_model = provider.model_id(model);
        match provider {
            AgentProvider::Claude => {
                // No `--allowedTools` pre-approval: that silently granted Bash,
                // Edit and Write in every mode. The permission mode now decides,
                // and anything it would ask about reaches the user through
                // `PermissionRequest` events (except in bypass, which never asks).
                let mode = claude_permission_mode(permission_mode);
                let bypass = mode == claude_sdk_rs::PermissionMode::BypassPermissions;
                let mut options = claude_query_options_from_env(prompt)
                    .cwd(project_path)
                    .model(runtime_model)
                    .permission_prompts(!bypass)
                    .accept_input(true);
                options.permission_mode = Some(mode);
                if let Some(session_id) = session_id {
                    options = options.resume(session_id);
                }
                // Appended, not `--system-prompt`: replacing Claude Code's prompt
                // saves ~3.8k tokens but drops its tool-use guidance. The snapshot
                // keeps the appended text cached across resumed turns.
                let response_format = response_instructions();
                options = options.append_system_prompt(match system_prompt {
                    Some(context) => format!("{context}\n\n{response_format}"),
                    None => response_format,
                });
                Self::Claude(options)
            }
            AgentProvider::Codex => {
                // The thread's context opens the first prompt of a new Codex
                // session; a resumed session already holds it. Not
                // `developer_instructions`, which would replace the user's own in
                // `~/.codex/config.toml`, and not argv, which caps one argument
                // at 128 KiB on Linux (the prompt goes over stdin).
                let prompt = match system_prompt.filter(|_| session_id.is_none()) {
                    Some(context) => {
                        format!("<thread_context>\n{context}\n</thread_context>\n\n{prompt}")
                    }
                    None => prompt.to_string(),
                };
                // Resumed sessions may predate rich replies. Supply the small
                // format contract without replacing the user's CLI instructions.
                let prompt = format!(
                    "<response_format>\n{}\n</response_format>\n\n{prompt}",
                    response_instructions()
                );
                let mut options = codex_query_options(prompt)
                    .cwd(project_path)
                    .model(runtime_model)
                    .access(codex_access(permission_mode))
                    .skip_git_repo_check(true);
                if runtime_model == "default" {
                    options.model = None;
                }
                // New threads are saved (not ephemeral) so the next turn can resume them.
                if let Some(thread_id) = session_id {
                    options = options.resume(thread_id);
                }
                Self::Codex(options)
            }
            AgentProvider::Cursor
            | AgentProvider::Antigravity
            | AgentProvider::Grok
            | AgentProvider::OpenCode
            | AgentProvider::Acp => {
                let mut options = headless::Options::new(
                    provider,
                    prompt,
                    project_path,
                    model,
                    permission_mode,
                    system_prompt,
                    session_id,
                );
                options.append_instructions(&response_instructions());
                Self::External(options)
            }
        }
    }
}

fn response_instructions() -> String {
    let output = match crate::uploads::media_output_directory() {
        Ok(path) => format!(
            "For project-less chats, create {} if needed and save response media there; use its absolute path in the reply.",
            path.display()
        ),
        Err(error) => format!(
            "The media output directory is unavailable: {error}. Use a project directory or explain the failure."
        ),
    };
    format!(
        "{}\n{output}\nInteractive widgets can await window.bruhs.ready, use bruhs.getState()/setState(value) for custom state, and bruhs.submit({{label,message}}) to propose a chat draft for user review. Form values save automatically except password/file fields; use stable id/name attributes. Media JSON also accepts poster, tracks:[{{src,label,language,kind:\"subtitles\"}}], and transcript text. Publish an HTML file with the publish_artifact tool for durable bundled assets and inspect_artifact for actual client preview diagnostics.",
        bruhs_models::logic::rich_response::RESPONSE_INSTRUCTIONS
    )
}

/// Opt-in that lets Claude runs keep an inherited `ANTHROPIC_API_KEY`.
const CLAUDE_API_KEY_OPT_IN: &str = "BRUHS_CLAUDE_USE_API_KEY";

/// Whether `BRUHS_CLAUDE_USE_API_KEY=1` asks Claude runs to keep an inherited
/// `ANTHROPIC_API_KEY`. The idle-compact window is five minutes when this is
/// set, and one hour on the subscription login.
pub fn claude_uses_api_key() -> bool {
    keep_anthropic_api_key()
}

/// Whether `BRUHS_CLAUDE_USE_API_KEY=1` asks Claude runs to keep an inherited
/// `ANTHROPIC_API_KEY`.
fn keep_anthropic_api_key() -> bool {
    std::env::var_os(CLAUDE_API_KEY_OPT_IN).is_some_and(|value| value == "1")
}

/// Remove inherited session and messaging variables before launching a provider.
pub(in crate::agent) const PARENT_SESSION_ENV: [&str; 12] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_PID",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_EFFORT",
    "AI_AGENT",
];

pub(super) const CLI_TELEMETRY_OPT_OUT: [(&str, &str); 2] =
    [("DISABLE_TELEMETRY", "1"), ("DISABLE_ERROR_REPORTING", "1")];

pub(crate) fn codex_query_options(prompt: impl Into<String>) -> codex_sdk_rs::QueryOptions {
    let mut options = codex_sdk_rs::QueryOptions::new(prompt)
        .config(codex_sdk_rs::ConfigOverride::disable_analytics());
    for key in crate::connections::PRIVATE_ENV {
        options = options.env_remove(key);
    }
    options
}

pub(crate) fn disable_codex_analytics(command: &mut tokio::process::Command) {
    let entry = codex_sdk_rs::ConfigOverride::disable_analytics();
    command.arg(format!("--config={}={}", entry.key(), entry.value()));
}

/// Base options for every Claude run bruhs starts. Claude Code is meant to
/// use the user's OAuth login; an `ANTHROPIC_API_KEY` inherited from whatever
/// launched bruhs would silently switch it to API billing, so it is removed
/// unless `keep_api_key` (see [`CLAUDE_API_KEY_OPT_IN`]). The variables of a
/// parent agent session ([`PARENT_SESSION_ENV`]) are always removed.
pub(crate) fn claude_query_options(
    prompt: &str,
    keep_api_key: bool,
) -> claude_sdk_rs::QueryOptions {
    let mut options = claude_sdk_rs::QueryOptions::new(prompt);
    for (key, value) in CLI_TELEMETRY_OPT_OUT {
        options = options.env(key, value);
    }
    for key in PARENT_SESSION_ENV
        .into_iter()
        .chain(crate::connections::PRIVATE_ENV)
    {
        options = options.env_remove(key);
    }
    if keep_api_key {
        options
    } else {
        options.env_remove("ANTHROPIC_API_KEY")
    }
}

/// Claude options for a run, with the API-key policy read from the
/// environment.
pub(crate) fn claude_query_options_from_env(prompt: &str) -> claude_sdk_rs::QueryOptions {
    claude_query_options(prompt, keep_anthropic_api_key())
}

/// The Claude CLI's `--permission-mode` for `mode`; the two enums match
/// one to one.
pub(in crate::agent) fn claude_permission_mode(
    mode: PermissionMode,
) -> claude_sdk_rs::PermissionMode {
    match mode {
        PermissionMode::Default => claude_sdk_rs::PermissionMode::Default,
        PermissionMode::AcceptEdits => claude_sdk_rs::PermissionMode::AcceptEdits,
        PermissionMode::Plan => claude_sdk_rs::PermissionMode::Plan,
        PermissionMode::BypassPermissions => claude_sdk_rs::PermissionMode::BypassPermissions,
    }
}

/// Codex's sandbox and approval policy for `mode`.
///
/// Codex runs as `codex exec --json`, which cannot ask the user anything:
/// it emits no approval requests and reads nothing back after the prompt
/// (its JSON transport has no approval events or responder). So no mode can use
/// an approval-prompting policy. `Default`, which means "ask before acting"
/// on Claude, is therefore read-only on Codex rather than silently writing
/// without asking; choose `AcceptEdits` to let Codex write in the workspace.
pub(in crate::agent) fn codex_access(mode: PermissionMode) -> CodexAccess {
    match mode {
        PermissionMode::Default | PermissionMode::Plan => CodexAccess::Sandboxed {
            sandbox: SandboxMode::ReadOnly,
            approval: ApprovalPolicy::Never,
        },
        PermissionMode::AcceptEdits => CodexAccess::Sandboxed {
            sandbox: SandboxMode::WorkspaceWrite,
            approval: ApprovalPolicy::Never,
        },
        PermissionMode::BypassPermissions => CodexAccess::DangerouslyUnsandboxed,
    }
}
