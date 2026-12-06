use serde::{Deserialize, Serialize};

use crate::models::calendar::Calendar;
use crate::models::calendar_event::CalendarEvent;

/// The id of the Google Calendar account that keeps the names a single
/// account has always used (keychain `google-calendar`, state files at the
/// root of `calendar/google`). Every further account is named by 16 hex
/// characters of a hash of its stable subject. A record or frame without an
/// account belongs to this one: that is all an older build wrote.
pub const LEGACY_GOOGLE_ACCOUNT: &str = "default";

/// The account `account` names, [`LEGACY_GOOGLE_ACCOUNT`] when it names none.
pub fn google_account(account: Option<&str>) -> &str {
    account.unwrap_or(LEGACY_GOOGLE_ACCOUNT)
}

/// Whether bruhs holds Google tokens, and for which account. Only a
/// connection has an account, so "disconnected as you@example.com" cannot
/// be represented.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum GoogleConnection {
    #[default]
    Disconnected,
    Connected {
        /// The account's address, when Google reported one.
        email: Option<String>,
    },
}

/// Public, secret-free view of the Google Calendar connection. Safe to
/// serialize over the wire. Tokens live in the OS keychain, never here.
///
/// The sync fields are kept whatever the connection: clients learn sync
/// times from the event stream before they fetch the connection.
///
/// On the wire this is the flat object it has always been:
/// `{connected, email, last_synced_at, last_error, calendars}`, plus
/// `account` when it names one. Reading a disconnected object that still
/// names an email drops the email.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    from = "GoogleCalendarSyncStateWire",
    into = "GoogleCalendarSyncStateWire"
)]
pub struct GoogleCalendarSyncState {
    /// Which Google Calendar account this is; `None` reads as
    /// [`LEGACY_GOOGLE_ACCOUNT`].
    pub account: Option<String>,
    pub connection: GoogleConnection,
    pub last_synced_at: Option<i64>,
    pub last_error: Option<String>,
    pub calendars: Vec<Calendar>,
    /// The account is connected but its sync is paused: its events stay
    /// stored and hidden until it resumes.
    pub paused: bool,
}

impl GoogleCalendarSyncState {
    /// Connected as `email`, with nothing synced yet.
    pub fn connected(email: Option<String>) -> Self {
        Self {
            connection: GoogleConnection::Connected { email },
            ..Self::default()
        }
    }

    /// This state with its account set.
    #[must_use]
    pub fn with_account(mut self, account: impl Into<String>) -> Self {
        self.account = Some(account.into());
        self
    }

    /// The account this state belongs to.
    pub fn account_id(&self) -> &str {
        google_account(self.account.as_deref())
    }

    pub fn is_connected(&self) -> bool {
        matches!(self.connection, GoogleConnection::Connected { .. })
    }

    /// The connected account's address.
    pub fn email(&self) -> Option<&str> {
        match &self.connection {
            GoogleConnection::Connected { email } => email.as_deref(),
            GoogleConnection::Disconnected => None,
        }
    }

    /// Apply a status frame of the sync stream; both apps share this
    /// reducer. Returns whether `event` was a status frame (event and
    /// calendar-list frames are the caller's).
    ///
    /// Only a completed sync advances `last_synced_at`: that time bounds
    /// the remote changes a client has seen, and conflict detection treats
    /// local edits after it as local intent. A failure keeps the previous
    /// sync time and records the error, so the settings never show a failed
    /// attempt as a fresh sync.
    ///
    /// A status frame that names another account is still a status frame
    /// but leaves this state alone; one that names no account (an older
    /// server's) applies to every account.
    pub fn apply_status(&mut self, event: &CalendarSyncEvent) -> bool {
        if !event.is_status() {
            return false;
        }
        if event
            .account()
            .is_some_and(|account| account != self.account_id())
        {
            return true;
        }
        match event {
            CalendarSyncEvent::StreamOpened => {}
            CalendarSyncEvent::SyncStarted { .. } => self.last_error = None,
            CalendarSyncEvent::SyncCompleted { at_ms, .. } => {
                self.last_synced_at = Some(crate::EpochMs::saturating_from_f64(*at_ms).as_millis());
                self.last_error = None;
            }
            CalendarSyncEvent::SyncFailed { message, .. } => {
                self.last_error = Some(message.clone());
            }
            CalendarSyncEvent::Disconnected { .. } => *self = Self::default(),
            CalendarSyncEvent::EventUpserted { .. }
            | CalendarSyncEvent::EventDeleted { .. }
            | CalendarSyncEvent::CalendarsRefreshed { .. } => return false,
        }
        true
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GoogleCalendarSyncStateWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<String>,
    #[serde(default)]
    connected: bool,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    last_synced_at: Option<i64>,
    #[serde(default)]
    last_error: Option<String>,
    #[serde(default)]
    calendars: Vec<Calendar>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    paused: bool,
}

impl From<GoogleCalendarSyncStateWire> for GoogleCalendarSyncState {
    fn from(wire: GoogleCalendarSyncStateWire) -> Self {
        Self {
            account: wire.account,
            connection: if wire.connected {
                GoogleConnection::Connected { email: wire.email }
            } else {
                GoogleConnection::Disconnected
            },
            last_synced_at: wire.last_synced_at,
            last_error: wire.last_error,
            calendars: wire.calendars,
            paused: wire.paused,
        }
    }
}

impl From<GoogleCalendarSyncState> for GoogleCalendarSyncStateWire {
    fn from(state: GoogleCalendarSyncState) -> Self {
        let (connected, email) = match state.connection {
            GoogleConnection::Connected { email } => (true, email),
            GoogleConnection::Disconnected => (false, None),
        };
        Self {
            account: state.account,
            connected,
            email,
            last_synced_at: state.last_synced_at,
            last_error: state.last_error,
            calendars: state.calendars,
            paused: state.paused,
        }
    }
}

/// Sync-channel event broadcast from `bruhs-server` to subscribed
/// clients over `GET /api/calendar/events/stream`. All variants are
/// idempotent — replaying the stream from the beginning produces the
/// same local state.
///
/// Status and calendar-list frames name the Google Calendar account they
/// belong to; a frame without one (an older server's) is about every
/// account. A delete names the calendar its event was in, so the same
/// invitation seen through two accounts is removed only from one.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CalendarSyncEvent {
    StreamOpened,
    SyncStarted {
        at_ms: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    EventUpserted {
        event: Box<CalendarEvent>,
    },
    EventDeleted {
        google_event_id: String,
        /// The local id of the calendar the event was deleted from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        calendar_id: Option<String>,
    },
    CalendarsRefreshed {
        calendars: Vec<Calendar>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    SyncCompleted {
        at_ms: f64,
        upserted: usize,
        deleted: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    SyncFailed {
        at_ms: f64,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    Disconnected {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
}

impl CalendarSyncEvent {
    /// The account a status or calendar-list frame names.
    pub fn account(&self) -> Option<&str> {
        match self {
            Self::SyncStarted { account, .. }
            | Self::CalendarsRefreshed { account, .. }
            | Self::SyncCompleted { account, .. }
            | Self::SyncFailed { account, .. }
            | Self::Disconnected { account } => account.as_deref(),
            Self::StreamOpened | Self::EventUpserted { .. } | Self::EventDeleted { .. } => None,
        }
    }

    /// Whether this frame only reports sync status (no events, no list).
    pub fn is_status(&self) -> bool {
        matches!(
            self,
            Self::StreamOpened
                | Self::SyncStarted { .. }
                | Self::SyncCompleted { .. }
                | Self::SyncFailed { .. }
                | Self::Disconnected { .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::attendee::EventSource;

    #[test]
    fn stream_handshake_is_a_valid_noop_event() {
        let event: CalendarSyncEvent =
            serde_json::from_str(r#"{"kind":"stream_opened"}"#).expect("handshake");
        assert_eq!(event, CalendarSyncEvent::StreamOpened);
    }

    #[test]
    fn default_is_disconnected() {
        let s = GoogleCalendarSyncState::default();
        assert!(!s.is_connected());
        assert!(s.email().is_none());
        assert!(s.calendars.is_empty());
    }

    #[test]
    fn sync_state_keeps_its_flat_wire_shape() {
        let state = GoogleCalendarSyncState {
            last_synced_at: Some(5),
            ..GoogleCalendarSyncState::connected(Some("you@example.com".into()))
        };
        assert_eq!(
            serde_json::to_value(&state).unwrap(),
            serde_json::json!({
                "connected": true,
                "email": "you@example.com",
                "last_synced_at": 5,
                "last_error": null,
                "calendars": [],
            })
        );
        assert_eq!(
            serde_json::to_value(GoogleCalendarSyncState::default()).unwrap(),
            serde_json::json!({
                "connected": false,
                "email": null,
                "last_synced_at": null,
                "last_error": null,
                "calendars": [],
            })
        );
    }

    #[test]
    fn old_sync_state_shapes_still_read() {
        // What the server has always sent (no `calendars`).
        let old: GoogleCalendarSyncState = serde_json::from_str(
            r#"{"connected":true,"email":"a@b.c","last_synced_at":7,"last_error":"boom"}"#,
        )
        .unwrap();
        assert_eq!(old.email(), Some("a@b.c"));
        assert_eq!(old.last_synced_at, Some(7));
        assert_eq!(old.last_error.as_deref(), Some("boom"));
        // A disconnected object naming an account: the account is dropped,
        // the sync fields are kept.
        let stale: GoogleCalendarSyncState = serde_json::from_str(
            r#"{"connected":false,"email":"a@b.c","last_synced_at":7,"last_error":null}"#,
        )
        .unwrap();
        assert_eq!(stale.connection, GoogleConnection::Disconnected);
        assert_eq!(stale.email(), None);
        assert_eq!(stale.last_synced_at, Some(7));
        assert_eq!(
            serde_json::from_str::<GoogleCalendarSyncState>("{}").unwrap(),
            GoogleCalendarSyncState::default()
        );
    }

    #[test]
    fn sync_state_roundtrip() {
        let s = GoogleCalendarSyncState {
            account: Some("0123456789abcdef".into()),
            connection: GoogleConnection::Connected {
                email: Some("you@example.com".into()),
            },
            last_synced_at: Some(1_700_000_000_000),
            last_error: None,
            calendars: vec![Calendar {
                id: "cal-1".into(),
                source: EventSource::Google,
                provider_id: Some("primary".into()),
                name: "Bryant".into(),
                color: None,
                sync_enabled: true,
                primary: true,
                last_synced_at: Some(1_700_000_000_000),
                account: Some("0123456789abcdef".into()),
            }],
            paused: false,
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("paused"), "a running account omits it");
        let back: GoogleCalendarSyncState = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
        let paused = GoogleCalendarSyncState { paused: true, ..s };
        let json = serde_json::to_string(&paused).unwrap();
        assert!(json.contains("\"paused\":true"), "{json}");
        let back: GoogleCalendarSyncState = serde_json::from_str(&json).unwrap();
        assert_eq!(paused, back);
    }

    #[test]
    fn sync_event_variants_serialize_with_kind_tag() {
        let e = CalendarSyncEvent::SyncStarted {
            at_ms: 1.0,
            account: None,
        };
        let json = serde_json::to_string(&e).unwrap();
        assert!(json.contains("\"kind\":\"sync_started\""));

        let e = CalendarSyncEvent::EventDeleted {
            google_event_id: "abc".into(),
            calendar_id: None,
        };
        let json = serde_json::to_string(&e).unwrap();
        assert!(json.contains("\"kind\":\"event_deleted\""));
        assert!(json.contains("\"google_event_id\":\"abc\""));

        let e = CalendarSyncEvent::Disconnected { account: None };
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(json, "{\"kind\":\"disconnected\"}");
    }

    #[test]
    fn a_failed_sync_keeps_the_last_completed_sync_time() {
        let mut state = GoogleCalendarSyncState::connected(None);
        assert!(state.apply_status(&CalendarSyncEvent::SyncStarted {
            at_ms: 90.0,
            account: None,
        }));
        assert!(state.apply_status(&CalendarSyncEvent::SyncCompleted {
            at_ms: 100.0,
            upserted: 1,
            deleted: 0,
            account: None,
        }));
        assert_eq!(state.last_synced_at, Some(100));
        assert!(state.apply_status(&CalendarSyncEvent::SyncFailed {
            at_ms: 400.0,
            message: "events.list (primary): offline".into(),
            account: None,
        }));
        assert_eq!(state.last_synced_at, Some(100), "a failure is not a sync");
        assert_eq!(
            state.last_error.as_deref(),
            Some("events.list (primary): offline")
        );
        assert!(state.is_connected());
        // Reconnecting: the next attempt clears the error, success advances.
        state.apply_status(&CalendarSyncEvent::SyncStarted {
            at_ms: 500.0,
            account: None,
        });
        assert_eq!(state.last_error, None);
        state.apply_status(&CalendarSyncEvent::SyncCompleted {
            at_ms: 500.0,
            upserted: 0,
            deleted: 0,
            account: None,
        });
        assert_eq!(state.last_synced_at, Some(500));
        assert!(!state.apply_status(&CalendarSyncEvent::EventDeleted {
            google_event_id: "g".into(),
            calendar_id: None,
        }));
        state.apply_status(&CalendarSyncEvent::Disconnected { account: None });
        assert_eq!(state, GoogleCalendarSyncState::default());
    }

    /// Frames an older server sent carry no account and no calendar.
    #[test]
    fn old_sync_frames_still_read() {
        let deleted: CalendarSyncEvent =
            serde_json::from_str(r#"{"kind":"event_deleted","google_event_id":"g1"}"#).unwrap();
        assert_eq!(
            deleted,
            CalendarSyncEvent::EventDeleted {
                google_event_id: "g1".into(),
                calendar_id: None,
            }
        );
        let gone: CalendarSyncEvent = serde_json::from_str(r#"{"kind":"disconnected"}"#).unwrap();
        assert_eq!(gone, CalendarSyncEvent::Disconnected { account: None });
        let refreshed: CalendarSyncEvent =
            serde_json::from_str(r#"{"kind":"calendars_refreshed","calendars":[]}"#).unwrap();
        assert_eq!(refreshed.account(), None);
        let completed: CalendarSyncEvent = serde_json::from_str(
            r#"{"kind":"sync_completed","at_ms":1.0,"upserted":0,"deleted":0}"#,
        )
        .unwrap();
        assert_eq!(completed.account(), None);
        // A state without an account is the legacy account's.
        let state: GoogleCalendarSyncState =
            serde_json::from_str(r#"{"connected":true,"email":"a@b.c"}"#).unwrap();
        assert_eq!(state.account_id(), LEGACY_GOOGLE_ACCOUNT);
    }

    #[test]
    fn a_status_frame_applies_only_to_its_own_account() {
        let mut work = GoogleCalendarSyncState::connected(Some("w@x.y".into())).with_account("aa");
        let mut home = GoogleCalendarSyncState::connected(Some("h@x.y".into()));
        let failed = CalendarSyncEvent::SyncFailed {
            at_ms: 5.0,
            message: "offline".into(),
            account: Some("aa".into()),
        };
        assert!(work.apply_status(&failed));
        assert!(home.apply_status(&failed), "still a status frame");
        assert_eq!(work.last_error.as_deref(), Some("offline"));
        assert_eq!(home.last_error, None);

        let legacy_done = CalendarSyncEvent::SyncCompleted {
            at_ms: 9.0,
            upserted: 0,
            deleted: 0,
            account: Some(LEGACY_GOOGLE_ACCOUNT.into()),
        };
        home.apply_status(&legacy_done);
        work.apply_status(&legacy_done);
        assert_eq!(home.last_synced_at, Some(9));
        assert_eq!(work.last_synced_at, None);

        // An account-less frame (an older server's) is about every account.
        let all = CalendarSyncEvent::SyncStarted {
            at_ms: 10.0,
            account: None,
        };
        work.apply_status(&all);
        assert_eq!(work.last_error, None);

        work.apply_status(&CalendarSyncEvent::Disconnected {
            account: Some("bb".into()),
        });
        assert!(work.is_connected(), "another account's disconnect");
        work.apply_status(&CalendarSyncEvent::Disconnected {
            account: Some("aa".into()),
        });
        assert!(!work.is_connected());
        assert!(home.is_connected());
    }

    #[test]
    fn sync_state_with_an_account_names_it_on_the_wire() {
        let state = GoogleCalendarSyncState::connected(None).with_account("0123456789abcdef");
        let value = serde_json::to_value(&state).unwrap();
        assert_eq!(value["account"], "0123456789abcdef");
        let back: GoogleCalendarSyncState = serde_json::from_value(value).unwrap();
        assert_eq!(back, state);
    }

    #[test]
    fn sync_event_roundtrip_for_completed() {
        let e = CalendarSyncEvent::SyncCompleted {
            at_ms: 100.0,
            upserted: 7,
            deleted: 1,
            account: Some("0123456789abcdef".into()),
        };
        let json = serde_json::to_string(&e).unwrap();
        let back: CalendarSyncEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(e, back);
    }
}
