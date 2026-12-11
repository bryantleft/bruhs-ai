//! CLI sign-in status and setup guidance shared by the server and both apps.

use crate::agent::AgentProvider;
use serde::{Deserialize, Serialize};

/// The model picker's line for the Codex CLI login, on both apps.
pub const CODEX_SIGNED_IN_LINE: &str = "Codex CLI signed in";
pub const CODEX_SIGNED_OUT_LINE: &str = "Codex CLI not signed in. Run `codex login`";

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct AuthStatus {
    #[serde(default)]
    pub authenticated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(
        default,
        alias = "subscriptionType",
        skip_serializing_if = "Option::is_none"
    )]
    pub subscription_type: Option<String>,
    #[serde(default, alias = "authMethod", skip_serializing_if = "Option::is_none")]
    pub auth_method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The CLI could not be found on the process's PATH.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cli_missing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_setup: Option<String>,
    /// Installer command for the host that runs the provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_command: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup_complete: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub installer_guide_only: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub configuration_required: bool,
}

impl AuthStatus {
    pub fn unknown(error: impl Into<String>) -> Self {
        Self {
            error: Some(error.into()),
            ..Self::default()
        }
    }

    pub fn cli_missing_for(&self, provider: AgentProvider) -> bool {
        // Older servers sent only the diagnostic. Match their exact text.
        self.cli_missing
            || self
                .error
                .as_deref()
                .and_then(|error| error.strip_prefix(provider.label()))
                == Some(" CLI not found. Install it first.")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliSetup {
    pub provider: AgentProvider,
    pub login_command: &'static str,
    pub install_guide: &'static str,
}

impl CliSetup {
    pub fn for_provider(provider: AgentProvider) -> Option<Self> {
        let (login_command, install_guide) = match provider {
            AgentProvider::Claude => (
                "claude auth login",
                "https://code.claude.com/docs/en/setup#install-claude-code",
            ),
            AgentProvider::Codex => ("codex login", "https://learn.chatgpt.com/docs/codex/cli"),
            AgentProvider::Cursor => ("cursor-agent login", "https://cursor.com/docs/cli/overview"),
            AgentProvider::Antigravity => {
                ("agy", "https://antigravity.google/docs/cli-getting-started")
            }
            AgentProvider::Grok => ("grok login", "https://docs.x.ai/build/overview"),
            AgentProvider::OpenCode => (
                "opencode auth login",
                "https://opencode.ai/v1/docs/#install",
            ),
            AgentProvider::Acp => ("", "https://agentclientprotocol.com/get-started/registry"),
        };
        Some(Self {
            provider,
            login_command,
            install_guide,
        })
    }
}

/// A manual Check again stays visibly busy at least this long, so a check
/// that answers at once is still seen to run.
pub const CHECK_MIN_VISIBLE_MS: u64 = 600;
/// After Install opens Terminal, the banner checks again this often…
pub const INSTALL_WATCH_INTERVAL_MS: u64 = 3_000;
/// …for up to this many checks (five minutes).
pub const INSTALL_WATCH_CHECKS: u32 = 100;

/// Feedback the setup banner gives about its own checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupNote {
    /// Install opened Terminal; the banner checks again until the CLI appears.
    Watching,
    /// The user's Check again finished and the step did not change.
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliSetupStep {
    Install,
    SignIn,
    SigningIn,
    SignInIncomplete,
    CheckFailed,
    TerminalSetup,
    ConfigureAcp,
    InstallGuide,
}

impl CliSetupStep {
    pub fn after_check(cli_missing: bool, error: Option<&str>, sign_in_incomplete: bool) -> Self {
        match (cli_missing, error, sign_in_incomplete) {
            (true, _, _) => Self::Install,
            (_, Some(_), _) => Self::CheckFailed,
            (_, _, true) => Self::SignInIncomplete,
            _ => Self::SignIn,
        }
    }

    pub fn for_status(setup: CliSetup, status: &AuthStatus, incomplete: bool) -> Option<Self> {
        if status.authenticated || status.setup_complete {
            None
        } else if status.cli_missing && status.installer_guide_only {
            Some(Self::InstallGuide)
        } else if status.configuration_required {
            Some(Self::ConfigureAcp)
        } else if status.terminal_setup.is_some() {
            Some(Self::TerminalSetup)
        } else {
            Some(Self::after_check(
                status.cli_missing_for(setup.provider),
                status.error.as_deref(),
                incomplete,
            ))
        }
    }

    pub fn title(self, setup: CliSetup) -> String {
        let name = setup.provider.label();
        match self {
            Self::Install | Self::InstallGuide => format!("{name} CLI not found"),
            Self::SignIn => format!("Sign in to {name}"),
            Self::SigningIn => format!("Waiting for {name} sign-in"),
            Self::SignInIncomplete => format!("{name} sign-in didn’t finish"),
            Self::TerminalSetup => format!("Set up {name}"),
            Self::ConfigureAcp => "Configure the ACP agent".into(),
            Self::CheckFailed => format!("Couldn’t check {name} setup"),
        }
    }

    /// The line under the title. The install step has none: its command,
    /// Install and Check again say what to do.
    pub fn detail(self, setup: CliSetup, terminal_location: &str) -> Option<String> {
        Some(match self {
            Self::Install => return None,
            Self::SignIn => "Connect your account to start chatting.".into(),
            Self::SigningIn => "Complete sign-in in the browser opened by the CLI.".into(),
            Self::SignInIncomplete => format!("Run this in a terminal {terminal_location}, then check again."),
            Self::InstallGuide => format!("Use the install guide to install the CLI {terminal_location}, then check again."),
            Self::TerminalSetup if setup.provider == AgentProvider::OpenCode => "Connect a provider in Terminal, or configure a local model in OpenCode. Then check again.".into(),
            Self::TerminalSetup => format!("Sign in from Terminal {terminal_location}, then check again."),
            Self::ConfigureAcp => "Add or enable the agent in provider settings, complete its own sign-in, then check again.".into(),
            Self::CheckFailed => "Check again to refresh the setup status.".into(),
        })
    }

    /// What the banner says about its own checks, under the title.
    pub fn note(self, note: SetupNote) -> &'static str {
        match (note, self) {
            (SetupNote::Watching, _) => "Watching for the install to finish…",
            (SetupNote::Unchanged, Self::Install | Self::InstallGuide) => {
                "Checked again: still not installed."
            }
            (SetupNote::Unchanged, Self::SignIn | Self::SigningIn | Self::SignInIncomplete) => {
                "Checked again: still signed out."
            }
            (SetupNote::Unchanged, Self::TerminalSetup | Self::ConfigureAcp) => {
                "Checked again: setup isn’t finished yet."
            }
            (SetupNote::Unchanged, Self::CheckFailed) => "Checked again: still couldn’t check.",
        }
    }

    pub fn command(self, setup: CliSetup) -> Option<String> {
        match self {
            Self::Install => install_command(setup.provider, cfg!(windows)),
            Self::TerminalSetup if setup.provider != AgentProvider::Acp => {
                Some(setup.login_command.into())
            }
            Self::SignInIncomplete => Some(setup.login_command.into()),
            _ => None,
        }
    }

    pub fn command_for_status(self, setup: CliSetup, status: &AuthStatus) -> Option<String> {
        match self {
            Self::Install => status
                .install_command
                .clone()
                .or_else(|| self.command(setup)),
            Self::TerminalSetup => status.terminal_setup.clone(),
            _ => self.command(setup),
        }
    }
}

fn install_command(provider: AgentProvider, windows: bool) -> Option<String> {
    let url = match (provider, windows) {
        (AgentProvider::Cursor, true) => "https://cursor.com/install?win32=true",
        (AgentProvider::Cursor, false) => "https://cursor.com/install",
        (AgentProvider::Antigravity, true) => "https://antigravity.google/cli/install.ps1",
        (AgentProvider::Antigravity, false) => "https://antigravity.google/cli/install.sh",
        (AgentProvider::Grok, _) => return Some("npm install -g @xai-official/grok".into()),
        (AgentProvider::OpenCode, _) => return Some("npm install -g opencode-ai".into()),
        (provider, _) => {
            return crate::updates::npm_package(provider)
                .map(|package| format!("npm install -g {package}"));
        }
    };
    Some(if windows {
        format!(r#"powershell.exe -NoProfile -Command "irm '{url}' | iex""#)
    } else {
        format!("curl -fsSL {url} | bash")
    })
}

/// Another enabled, ready runtime the user can switch to directly from the setup banner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchAlternative {
    pub model_id: String,
    pub provider_label: String,
}

impl SwitchAlternative {
    pub fn new(model_id: impl Into<String>, provider_label: impl Into<String>) -> Self {
        Self {
            model_id: model_id.into(),
            provider_label: provider_label.into(),
        }
    }

    pub fn button_label(&self) -> String {
        format!("Use {}", self.provider_label)
    }
}

/// How a CLI answered its login status check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliLogin {
    /// Signed in; how, when the CLI said (Codex: "ChatGPT").
    SignedIn { method: Option<String> },
    /// The CLI said it is not signed in.
    SignedOut,
    /// The status could not be read, and why.
    Unknown(String),
}

/// Whether lowercased CLI output says it is logged out.
pub fn says_logged_out(lower: &str) -> bool {
    lower.contains("not logged in")
        || lower.contains("not authenticated")
        || lower.contains("unauthenticated")
        || lower.contains("login required")
}

/// Why a status is unknown, from whatever the CLI named `name` printed.
pub fn unrecognized_status(name: &str, exit_ok: bool, stdout: &str, stderr: &str) -> String {
    let detail = [stderr.trim(), stdout.trim()]
        .into_iter()
        .find(|text| !text.is_empty());
    match (detail, exit_ok) {
        (Some(detail), _) => format!("{name} reported: {detail}"),
        (None, true) => format!("{name} printed no login status"),
        (None, false) => format!("{name} failed without output"),
    }
}

/// Parse `codex login status`. Codex prints plain text such as `Logged in
/// using ChatGPT` (exit 0) when signed in, or a "not logged in" message.
/// Anything else, including a failed run, is unknown.
pub fn codex_login_status(exit_ok: bool, stdout: &str, stderr: &str) -> CliLogin {
    let lower = format!("{stdout}\n{stderr}").to_lowercase();
    if says_logged_out(&lower) {
        return CliLogin::SignedOut;
    }
    if !(exit_ok && lower.contains("logged in")) {
        return CliLogin::Unknown(unrecognized_status("Codex", exit_ok, stdout, stderr));
    }
    // "Logged in using ChatGPT" → "ChatGPT".
    let method = stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("Logged in using "))
        .map(|method| method.trim().to_string())
        .filter(|method| !method.is_empty());
    CliLogin::SignedIn { method }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_setup_distinguishes_install_sign_in_and_failed_checks() {
        let codex = CliSetup::for_provider(AgentProvider::Codex).unwrap();
        let legacy = AuthStatus::unknown("Codex CLI not found. Install it first.");
        let step = CliSetupStep::after_check(
            legacy.cli_missing_for(codex.provider),
            legacy.error.as_deref(),
            true,
        );
        assert_eq!(step, CliSetupStep::Install);
        assert_eq!(
            step.command(codex).as_deref(),
            Some("npm install -g @openai/codex")
        );
        assert_eq!(
            CliSetupStep::after_check(false, None, false),
            CliSetupStep::SignIn
        );
        assert_eq!(
            CliSetupStep::after_check(false, Some("timed out"), true),
            CliSetupStep::CheckFailed
        );
        assert_eq!(
            CliSetupStep::SignInIncomplete.command(codex).as_deref(),
            Some("codex login")
        );
        assert!(CliSetup::for_provider(AgentProvider::Claude).is_some());
        for provider in AgentProvider::ALL {
            let setup = CliSetup::for_provider(provider).unwrap();
            assert_eq!(
                CliSetupStep::Install.command(setup).is_some(),
                provider != AgentProvider::Acp
            );
        }
    }

    #[test]
    fn install_step_has_no_path_advice_and_checks_report_back() {
        let codex = CliSetup::for_provider(AgentProvider::Codex).unwrap();
        assert_eq!(
            CliSetupStep::Install.detail(codex, "on this computer"),
            None
        );
        assert!(CliSetupStep::SignIn
            .detail(codex, "on this computer")
            .is_some());
        assert_eq!(
            CliSetupStep::Install.note(SetupNote::Unchanged),
            "Checked again: still not installed."
        );
        assert_eq!(
            CliSetupStep::SignIn.note(SetupNote::Unchanged),
            "Checked again: still signed out."
        );
        assert_eq!(
            CliSetupStep::Install.note(SetupNote::Watching),
            "Watching for the install to finish…"
        );
    }

    #[test]
    fn external_setup_distinguishes_readiness_sign_in_and_registration() {
        for provider in [
            AgentProvider::Cursor,
            AgentProvider::Antigravity,
            AgentProvider::Grok,
            AgentProvider::OpenCode,
        ] {
            let setup = CliSetup::for_provider(provider).unwrap();
            let signed_out = AuthStatus {
                terminal_setup: CliSetupStep::TerminalSetup.command(setup),
                ..AuthStatus::default()
            };
            assert_eq!(
                CliSetupStep::for_status(setup, &signed_out, false),
                Some(CliSetupStep::TerminalSetup)
            );
            let ready = AuthStatus {
                setup_complete: true,
                ..AuthStatus::default()
            };
            assert_eq!(CliSetupStep::for_status(setup, &ready, false), None);
        }
        let acp = CliSetup::for_provider(AgentProvider::Acp).unwrap();
        let unconfigured = AuthStatus {
            configuration_required: true,
            ..AuthStatus::default()
        };
        assert_eq!(
            CliSetupStep::for_status(acp, &unconfigured, false),
            Some(CliSetupStep::ConfigureAcp)
        );
        assert_eq!(CliSetupStep::TerminalSetup.command(acp), None);
        let alt = SwitchAlternative::new(
            AgentProvider::Claude.default_model().unwrap(),
            AgentProvider::Claude.label(),
        );
        assert_eq!(alt.button_label(), "Use Claude Code");
    }

    #[test]
    fn setup_displays_the_installer_from_the_provider_host() {
        let setup = CliSetup::for_provider(AgentProvider::Antigravity).unwrap();
        let status: AuthStatus = serde_json::from_value(serde_json::json!({
            "cli_missing": true,
            "install_command": "host installer"
        }))
        .unwrap();
        let step = CliSetupStep::for_status(setup, &status, false).unwrap();
        assert_eq!(step, CliSetupStep::Install);
        assert_eq!(
            step.command_for_status(setup, &status).as_deref(),
            Some("host installer")
        );
    }

    #[test]
    fn cursor_and_antigravity_have_prefillable_installers() {
        for (provider, unix_url, windows_url) in [
            (
                AgentProvider::Cursor,
                "https://cursor.com/install",
                "https://cursor.com/install?win32=true",
            ),
            (
                AgentProvider::Antigravity,
                "https://antigravity.google/cli/install.sh",
                "https://antigravity.google/cli/install.ps1",
            ),
        ] {
            assert_eq!(
                install_command(provider, false).unwrap(),
                format!("curl -fsSL {unix_url} | bash")
            );
            assert_eq!(
                install_command(provider, true).unwrap(),
                format!(r#"powershell.exe -NoProfile -Command "irm '{windows_url}' | iex""#)
            );
        }
    }

    #[test]
    fn codex_login_status_reads_the_cli() {
        assert_eq!(
            codex_login_status(true, "Logged in using ChatGPT\n", ""),
            CliLogin::SignedIn {
                method: Some("ChatGPT".into())
            }
        );
        assert_eq!(
            codex_login_status(true, "Logged in using an API key\n", ""),
            CliLogin::SignedIn {
                method: Some("an API key".into())
            }
        );
        assert_eq!(
            codex_login_status(false, "Not logged in\n", ""),
            CliLogin::SignedOut
        );
        assert_eq!(
            codex_login_status(true, "Not logged in. Run `codex login`.\n", ""),
            CliLogin::SignedOut
        );
        assert_eq!(
            codex_login_status(false, "", "panic: boom"),
            CliLogin::Unknown("Codex reported: panic: boom".into())
        );
        assert_eq!(
            codex_login_status(true, "", ""),
            CliLogin::Unknown("Codex printed no login status".into())
        );
    }
}
