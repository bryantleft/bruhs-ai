//! Inbox accounts: each Google or Microsoft address with its mail and
//! calendar sides, grouped for one settings row per account.
//!
//! Mail comes from the connection broker (Gmail, Outlook) and calendar from
//! Google Calendar's own sync, so one address can have either side or both.
//! Grouping is by provider family and address, ignoring case.
use crate::connections::{ConnectionState, ServiceConnection, ServiceProvider};
use crate::models::google_calendar::GoogleCalendarSyncState;
use serde::{Deserialize, Serialize};

/// The account families an Inbox row can belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxProvider {
    Google,
    Microsoft,
}

impl InboxProvider {
    pub const ALL: [Self; 2] = [Self::Google, Self::Microsoft];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Microsoft => "Microsoft",
        }
    }

    /// The broker provider that reads this family's mail.
    pub const fn mail(self) -> ServiceProvider {
        match self {
            Self::Google => ServiceProvider::Gmail,
            Self::Microsoft => ServiceProvider::Outlook,
        }
    }

    /// The family a mail provider belongs to; `None` for other providers.
    pub const fn from_mail(provider: ServiceProvider) -> Option<Self> {
        match provider {
            ServiceProvider::Gmail => Some(Self::Google),
            ServiceProvider::Outlook => Some(Self::Microsoft),
            _ => None,
        }
    }

    /// Whether Bruhs can sync this family's calendars (Google only).
    pub const fn has_calendar(self) -> bool {
        matches!(self, Self::Google)
    }
}

// Settings, Inbox copy.
pub const INBOX_TITLE: &str = "Inbox";
pub const INBOX_DESCRIPTION: &str = "Your Gmail, Outlook and Google Calendar accounts.";
pub const INBOX_ADD_ACCOUNT: &str = "Add account";
pub const INBOX_ACCOUNTS: &str = "Accounts";
/// The empty account list's heading, and the line under it.
pub const NO_INBOX_ACCOUNTS: &str = "No accounts yet";
pub const NO_INBOX_ACCOUNTS_HINT: &str = "Add an account to bring its mail and events into Bruhs.";
pub const INBOX_LOADING: &str = "Loading accounts.";
pub const INBOX_MAIL: &str = "Mail";
pub const INBOX_CALENDAR: &str = "Calendar";
pub const CALENDAR_NOT_SYNCED: &str = "Not synced yet";
/// A paused Google calendar account's line: it keeps its sign-in.
pub const CALENDAR_PAUSED: &str = "Paused. Its events are hidden.";
pub const PRIMARY_CALENDAR: &str = "Primary";
pub const DISCONNECT_ACCOUNT: &str = "Disconnect account";
pub const SYNC_CALENDAR: &str = "Sync calendars now";
pub const RECONNECT_MAIL: &str = "Reconnect mail";
pub const MAIL_NEEDS_SIGN_IN: &str = "Needs sign-in";
pub const MAIL_KEYCHAIN: &str = "Keychain needs attention";
pub const MAIL_SIGNING_IN: &str = "Waiting for browser sign-in.";

/// An empty Inbox's button that adds a `provider` account: "Add Google account".
pub fn add_provider_account(provider: InboxProvider) -> String {
    format!("Add {} account", provider.name())
}

/// What Disconnect account asks before it removes `address`, naming the
/// sides it ends and, for mail, what it keeps: the broker deletes the
/// mail sign-in, but synced mail and drafts stay in the local mail cache
/// (a reconnect picks them up again).
pub fn disconnect_account_confirm(address: &str, mail: bool, calendar: bool) -> String {
    let ends = match (mail, calendar) {
        (true, true) => "Bruhs signs out of it, stops reading its mail and removes its calendar events. Mail and drafts already on this computer stay.",
        (true, false) => "Bruhs signs out of it and stops reading its mail. Mail and drafts already on this computer stay.",
        (false, _) => "Bruhs removes its calendar events.",
    };
    format!("Disconnect {address}? {ends}")
}

/// The Calendar line's detail once it synced: "Synced 2m ago".
pub fn calendar_synced(ago: &str) -> String {
    format!("Synced {ago}")
}

/// Whether the mail side needs its account signed in again.
pub fn mail_needs_attention(mail: &ServiceConnection) -> bool {
    matches!(
        mail.state,
        ConnectionState::NeedsSignIn | ConnectionState::Unavailable
    )
}

/// One address of one provider family, with whichever sides are connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxAccount {
    pub provider: InboxProvider,
    /// The address as the provider reported it (first side seen).
    pub address: String,
    /// The mail connection, when this account's mail is connected or needs
    /// sign-in. Its `id` is what disconnect and reconnect take.
    pub mail: Option<ServiceConnection>,
    /// The Google Calendar account's state, when its calendar is connected.
    pub calendar: Option<GoogleCalendarSyncState>,
}

impl InboxAccount {
    /// The grouping key: provider family and lowercase address.
    pub fn key(&self) -> (InboxProvider, String) {
        (self.provider, self.address.to_lowercase())
    }
}

/// Groups connected mail accounts and Google Calendar accounts into one row
/// per (provider family, address), ignoring the address's case. Mail rows
/// that are disconnected, and providers other than Gmail and Outlook, are
/// left out; so are disconnected calendar states. Rows come sorted by
/// family, then address. Two connections that report the same address
/// (different stable identities) stay separate rows.
pub fn inbox_accounts(
    mail: &[ServiceConnection],
    calendar: &[GoogleCalendarSyncState],
) -> Vec<InboxAccount> {
    let mut accounts: Vec<InboxAccount> = Vec::new();
    for connection in mail {
        let Some(provider) = InboxProvider::from_mail(connection.provider) else {
            continue;
        };
        if connection.id.is_none() || connection.state == ConnectionState::Disconnected {
            continue;
        }
        let address = connection.account.clone().unwrap_or_default();
        let key = (provider, address.to_lowercase());
        match accounts
            .iter_mut()
            .find(|account| account.mail.is_none() && account.key() == key)
        {
            Some(account) => account.mail = Some(connection.clone()),
            None => accounts.push(InboxAccount {
                provider,
                address,
                mail: Some(connection.clone()),
                calendar: None,
            }),
        }
    }
    for state in calendar.iter().filter(|state| state.is_connected()) {
        let address = state.email().unwrap_or_default().to_owned();
        let key = (InboxProvider::Google, address.to_lowercase());
        match accounts
            .iter_mut()
            .find(|account| account.calendar.is_none() && account.key() == key)
        {
            Some(account) => account.calendar = Some(state.clone()),
            None => accounts.push(InboxAccount {
                provider: InboxProvider::Google,
                address,
                mail: None,
                calendar: Some(state.clone()),
            }),
        }
    }
    accounts.sort_by_cached_key(InboxAccount::key);
    accounts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inbox_copy_reads_as_written() {
        assert_eq!(calendar_synced("2m ago"), "Synced 2m ago");
        assert_eq!(
            add_provider_account(InboxProvider::Microsoft),
            "Add Microsoft account"
        );
        assert_eq!(
            disconnect_account_confirm("me@gmail.com", true, true),
            "Disconnect me@gmail.com? Bruhs signs out of it, stops reading its mail and removes its calendar events. Mail and drafts already on this computer stay."
        );
        // INBOX-14: the question says what disconnecting keeps.
        assert_eq!(
            disconnect_account_confirm("me@outlook.com", true, false),
            "Disconnect me@outlook.com? Bruhs signs out of it and stops reading its mail. Mail and drafts already on this computer stay."
        );
        assert_eq!(
            disconnect_account_confirm("me@gmail.com", false, true),
            "Disconnect me@gmail.com? Bruhs removes its calendar events."
        );
        for copy in [
            INBOX_DESCRIPTION,
            NO_INBOX_ACCOUNTS,
            NO_INBOX_ACCOUNTS_HINT,
            MAIL_SIGNING_IN,
            DISCONNECT_ACCOUNT,
        ] {
            assert!(
                !copy.contains(" - ") && !copy.contains('\u{2014}') && !copy.contains('\u{b7}'),
                "{copy}"
            );
        }
    }

    fn mail(provider: ServiceProvider, id: &str, account: &str) -> ServiceConnection {
        ServiceConnection {
            id: Some(id.into()),
            provider,
            configured: true,
            account: Some(account.into()),
            scopes: vec![],
            state: ConnectionState::Connected,
            mailbox_id: Some(format!("mailbox-{id}")),
        }
    }

    #[test]
    fn gmail_and_calendar_of_one_address_merge_ignoring_case() {
        let rows = inbox_accounts(
            &[mail(ServiceProvider::Gmail, "a", "You@Example.test")],
            &[GoogleCalendarSyncState::connected(Some(
                "you@example.TEST".into(),
            ))],
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].provider, InboxProvider::Google);
        assert_eq!(rows[0].address, "You@Example.test");
        assert_eq!(rows[0].mail.as_ref().unwrap().id.as_deref(), Some("a"));
        assert!(rows[0].calendar.is_some());
    }

    #[test]
    fn several_accounts_stay_separate_and_sorted() {
        let rows = inbox_accounts(
            &[
                mail(ServiceProvider::Outlook, "o", "work@example.test"),
                mail(ServiceProvider::Gmail, "b", "b@example.test"),
                mail(ServiceProvider::Gmail, "a", "a@example.test"),
            ],
            &[GoogleCalendarSyncState::connected(Some(
                "c@example.test".into(),
            ))],
        );
        let keys: Vec<_> = rows
            .iter()
            .map(|row| (row.provider, row.address.as_str()))
            .collect();
        assert_eq!(
            keys,
            [
                (InboxProvider::Google, "a@example.test"),
                (InboxProvider::Google, "b@example.test"),
                (InboxProvider::Google, "c@example.test"),
                (InboxProvider::Microsoft, "work@example.test"),
            ]
        );
        assert!(rows[2].mail.is_none() && rows[2].calendar.is_some());
    }

    #[test]
    fn microsoft_never_takes_a_calendar_and_same_address_stays_per_family() {
        let rows = inbox_accounts(
            &[mail(ServiceProvider::Outlook, "o", "same@example.test")],
            &[GoogleCalendarSyncState::connected(Some(
                "same@example.test".into(),
            ))],
        );
        assert_eq!(rows.len(), 2);
        let microsoft = rows
            .iter()
            .find(|row| row.provider == InboxProvider::Microsoft)
            .unwrap();
        assert!(microsoft.calendar.is_none());
        assert!(!InboxProvider::Microsoft.has_calendar());
        assert!(InboxProvider::Google.has_calendar());
    }

    #[test]
    fn disconnected_and_non_mail_rows_are_left_out() {
        let mut gone = mail(ServiceProvider::Gmail, "gone", "gone@example.test");
        gone.state = ConnectionState::Disconnected;
        let mut empty = mail(ServiceProvider::Gmail, "x", "x@example.test");
        empty.id = None;
        let rows = inbox_accounts(
            &[
                gone,
                empty,
                mail(ServiceProvider::Github, "gh", "octocat"),
                mail(ServiceProvider::Google, "g", "you@example.test"),
            ],
            &[GoogleCalendarSyncState::default()],
        );
        assert!(rows.is_empty());
    }

    #[test]
    fn needs_sign_in_mail_still_has_a_row() {
        let mut stale = mail(ServiceProvider::Gmail, "s", "s@example.test");
        stale.state = ConnectionState::NeedsSignIn;
        let rows = inbox_accounts(&[stale], &[]);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].mail.as_ref().unwrap().state,
            ConnectionState::NeedsSignIn
        );
    }

    #[test]
    fn old_connection_json_without_a_mailbox_decodes() {
        let old = r#"{"id":"c","provider":"gmail","configured":true,"account":"a@example.test","scopes":[],"state":"connected"}"#;
        let connection: ServiceConnection = serde_json::from_str(old).unwrap();
        assert_eq!(connection.mailbox_id, None);
        assert_eq!(connection.provider, ServiceProvider::Gmail);
    }
}
