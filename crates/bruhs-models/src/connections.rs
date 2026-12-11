//! Public connection metadata. OAuth credentials stay in the native broker.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceProvider {
    Google,
    Microsoft,
    Github,
    Gmail,
    Outlook,
}

impl ServiceProvider {
    pub const ALL: [Self; 5] = [
        Self::Google,
        Self::Microsoft,
        Self::Github,
        Self::Gmail,
        Self::Outlook,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
            Self::Github => "github",
            Self::Gmail => "gmail",
            Self::Outlook => "outlook",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Google => "Google Workspace",
            Self::Microsoft => "Microsoft 365",
            Self::Github => "GitHub",
            Self::Gmail => "Gmail",
            Self::Outlook => "Outlook Mail",
        }
    }

    pub const fn access_summary(self) -> &'static str {
        match self {
            Self::Google => "Read calendar events and identify your account",
            Self::Microsoft => "Read basic calendar details and identify your account",
            Self::Github => "Read your profile and organization memberships",
            Self::Gmail => {
                "Authorize reading, organizing, composing, and sending email. Read and sync Gmail in Email; sending is still being built."
            }
            Self::Outlook => {
                "Authorize reading, organizing, composing, and sending email. Read and sync Outlook in Email; sending is still being built."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Disconnected,
    Connected,
    NeedsSignIn,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceConnection {
    pub id: Option<String>,
    pub provider: ServiceProvider,
    pub configured: bool,
    pub account: Option<String>,
    pub scopes: Vec<String>,
    pub state: ConnectionState,
    /// The cached mailbox this Gmail or Outlook account reads, when the
    /// broker knows the account's stable identity. Several accounts of one
    /// provider can be connected; this ties each one to its mailbox.
    #[serde(default)]
    pub mailbox_id: Option<String>,
}

impl ServiceProvider {
    /// Whether this provider keeps several accounts side by side. Only the
    /// mail providers do; the others keep one account each.
    pub const fn multi_account(self) -> bool {
        matches!(self, Self::Gmail | Self::Outlook)
    }
}

/// Private UI response; do not forward this authorization URL to model events.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionStart {
    pub id: String,
    pub auth_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptState {
    Pending,
    Connected,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionAttempt {
    pub id: String,
    pub state: AttemptState,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceOperation {
    pub provider: ServiceProvider,
    pub reason: String,
    pub env_var: String,
    pub command: Vec<String>,
}

impl ServiceOperation {
    pub fn secret_operation(&self) -> crate::secrets::SecretOperation {
        crate::secrets::SecretOperation {
            name: self.provider.name().into(),
            reason: self.reason.clone(),
            env_var: self.env_var.clone(),
            command: self.command.clone(),
        }
    }
}
