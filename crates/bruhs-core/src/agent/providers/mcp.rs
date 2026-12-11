//! Configure a turn's MCP servers through the selected provider.
use super::{claude, codex, ProviderQueryOptions};
use serde_json::{json, Value};
use std::{collections::HashMap, io};

pub(crate) struct McpServer<'a> {
    pub name: &'a str,
    pub command: &'a str,
    pub args: &'a [String],
    pub env: HashMap<String, String>,
}

#[derive(Default)]
pub(crate) struct McpPolicy<'a> {
    pub claude_approvals: &'a [&'a str],
    pub codex_approvals: &'a [&'a str],
    pub codex_timeout_sec: Option<u64>,
    pub required: bool,
    /// Only extend an allowlist already supplied by other app tools.
    pub extend_claude_allowlist_only: bool,
    pub replace_claude_servers: bool,
    pub strict_claude_config: bool,
}

impl ProviderQueryOptions {
    pub(crate) fn register_mcp(
        &mut self,
        server: McpServer<'_>,
        policy: McpPolicy<'_>,
    ) -> io::Result<()> {
        match self {
            Self::Claude(options) => configure_claude(options, server, policy),
            Self::Codex(options) => configure_codex(options, server, policy),
            Self::External(options) => {
                options.add_mcp(server.name, server.command, server.args, &server.env)
            }
        }
    }

    pub(crate) fn is_claude(&self) -> bool {
        matches!(self, Self::Claude(_))
    }

    pub(crate) fn tool_free(&self) -> bool {
        matches!(self, Self::Claude(options) if options.tools == claude::Tools::None)
    }

    pub(crate) fn append_claude_instructions(&mut self, text: &str, separator: &str) {
        if let Self::Claude(options) = self {
            let instructions = options.append_system_prompt.get_or_insert_with(String::new);
            instructions.push_str(separator);
            instructions.push_str(text);
        }
    }

    pub(crate) fn prefix_codex_prompt(&mut self, tag: &str, text: &str) {
        if let Self::Codex(options) = self {
            options.prompt = format!("<{tag}>\n{text}\n</{tag}>\n\n{}", options.prompt);
        }
    }

    pub(crate) fn append_headless_instructions(&mut self, text: &str) {
        if let Self::External(options) = self {
            options.append_instructions(text);
        }
    }
}

fn configure_claude(
    options: &mut claude::QueryOptions,
    server: McpServer<'_>,
    policy: McpPolicy<'_>,
) -> io::Result<()> {
    let mut config = if policy.replace_claude_servers {
        json!({})
    } else {
        options
            .mcp_config
            .as_deref()
            .map(serde_json::from_str::<Value>)
            .transpose()
            .map_err(io::Error::other)?
            .unwrap_or_else(|| json!({}))
    };
    let servers = config
        .as_object_mut()
        .map(|config| config.entry("mcpServers").or_insert_with(|| json!({})))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| io::Error::other("MCP configuration must contain a mcpServers object."))?;
    let mut launch = json!({"command": server.command, "args": server.args});
    if !server.env.is_empty() {
        launch["env"] = json!(server.env);
    }
    servers.insert(server.name.into(), launch);
    options.mcp_config = Some(config.to_string());
    options.strict_mcp_config |= policy.strict_claude_config;
    for name in policy.claude_approvals {
        let tool = format!("mcp__{}__{name}", server.name);
        match &mut options.tools {
            claude::Tools::CliDefault if !policy.extend_claude_allowlist_only => {
                options.tools = claude::Tools::Allow(vec![tool]);
            }
            claude::Tools::Allow(tools) if !tools.contains(&tool) => tools.push(tool),
            _ => {}
        }
    }
    Ok(())
}

fn configure_codex(
    options: &mut codex::QueryOptions,
    server: McpServer<'_>,
    policy: McpPolicy<'_>,
) -> io::Result<()> {
    let mut fields = vec![
        format!("command = {}", json!(server.command)),
        format!("args = {}", json!(server.args)),
    ];
    if !server.env.is_empty() {
        let vars = server
            .env
            .iter()
            .map(|(key, value)| format!("{key} = {}", json!(value)))
            .collect::<Vec<_>>()
            .join(", ");
        fields.push(format!("env = {{ {vars} }}"));
    }
    if let Some(timeout) = policy.codex_timeout_sec {
        fields.push(format!("tool_timeout_sec = {timeout}"));
    }
    if policy.required {
        fields.push("required = true".into());
    }
    if !policy.codex_approvals.is_empty() {
        let tools = policy
            .codex_approvals
            .iter()
            .map(|name| format!("{name} = {{ approval_mode = \"approve\" }}"))
            .collect::<Vec<_>>()
            .join(", ");
        fields.push(format!("tools = {{ {tools} }}"));
    }
    let config = format!("{{ {} }}", fields.join(", "));
    options.config.push(
        codex::ConfigOverride::new(format!("mcp_servers.{}", server.name), config)
            .map_err(io::Error::other)?,
    );
    Ok(())
}
