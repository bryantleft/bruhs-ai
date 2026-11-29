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
            _ => return None,
        };
        Some(Self {
            provider,
            login_command,
            install_guide,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliSetupStep {
    Install,
    SignIn,
    SigningIn,
    SignInIncomplete,
    CheckFailed,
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

    pub fn title(self, setup: CliSetup) -> String {
        let name = setup.provider.label();
        match self {
            Self::Install => format!("{name} CLI not found"),
            Self::SignIn => format!("Sign in to {name}"),
            Self::SigningIn => format!("Waiting for {name} sign-in"),
            Self::SignInIncomplete => format!("{name} sign-in didn’t finish"),
            Self::CheckFailed => format!("Couldn’t check {name} setup"),
        }
    }

    pub fn detail(self, terminal_location: &str) -> String {
        match self {
            Self::Install => format!("Terminal runs {terminal_location}. Press Enter to install, then check again. If it’s already installed, check PATH."),
            Self::SignIn => "Connect your account to start chatting.".into(),
            Self::SigningIn => "Complete sign-in in the browser opened by the CLI.".into(),
            Self::SignInIncomplete => format!("Run this in a terminal {terminal_location}, then check again."),
            Self::CheckFailed => "Check again to refresh the setup status.".into(),
        }
    }

    pub fn command(self, setup: CliSetup) -> Option<String> {
        match self {
            Self::Install => crate::updates::npm_package(setup.provider)
                .map(|package| format!("npm install -g {package}")),
            Self::SignInIncomplete => Some(setup.login_command.into()),
            _ => None,
        }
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
        for provider in AgentProvider::ALL
            .into_iter()
            .filter(|provider| provider.is_external())
        {
            assert!(CliSetup::for_provider(provider).is_none());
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
