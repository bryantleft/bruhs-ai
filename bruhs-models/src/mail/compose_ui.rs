//! Shared mail-compose phase, status copy, dispatch copy, and address
//! formatting used by both `bruhs-web` and `bruhs-desktop`.

use super::{MailAddress, MailDispatchState, MailSendStatus};

/// Lifecycle phase of an active mail-compose job on both clients.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposePhase {
    Ready,
    Local,
    Server,
    Upload,
    Review,
    Send,
    Status,
    Reconcile,
    SentUnconfirmed,
    SentError,
    Error,
}

impl ComposePhase {
    /// Phases that lock editing and keep the compose surface busy.
    #[must_use]
    pub const fn is_blocking(self) -> bool {
        matches!(
            self,
            Self::Review | Self::Send | Self::Status | Self::Reconcile
        )
    }
}

/// Pure inputs needed to render the mail-compose status banner.
#[derive(Clone, Copy)]
pub struct ComposeStatusContext<'a> {
    pub phase: ComposePhase,
    pub selecting_files: bool,
    pub local_saved: bool,
    pub consumed: bool,
    pub dirty: bool,
    pub server_revision: i64,
    pub has_pending_send: bool,
    pub latest_send: Option<&'a MailSendStatus>,
    /// Whether `server_revision == 0` displays the local-only message.
    pub distinguish_local_only: bool,
}

/// User-facing status line for the active mail composer.
#[must_use]
pub fn compose_status_text(ctx: ComposeStatusContext<'_>) -> &'static str {
    if ctx.selecting_files {
        return "Reading the selected files…";
    }
    match ctx.phase {
        ComposePhase::Local => "Saving on this device…",
        ComposePhase::Server => "Saving on the mail server…",
        ComposePhase::Upload => "Uploading the selected file…",
        ComposePhase::Review => "Preparing the saved email for review…",
        ComposePhase::Send => "Sending the reviewed email. You can leave Email.",
        ComposePhase::Status => "Checking saved send status…",
        ComposePhase::Reconcile => {
            "Checking Sent for the reviewed email. Nothing will be resent."
        }
        ComposePhase::SentUnconfirmed => {
            "No matching Sent copy was verified. Sending remains unconfirmed; nothing was resent."
        }
        ComposePhase::SentError => {
            "Sent could not be checked. Check saved send status or try Check Sent again."
        }
        ComposePhase::Error => {
            "Your draft remains here. Resolve the error before continuing."
        }
        ComposePhase::Ready if !ctx.local_saved => "Waiting to save on this device…",
        ComposePhase::Ready if ctx.consumed => {
            "The provider accepted this email. Recipient delivery is not confirmed."
        }
        ComposePhase::Ready
            if !ctx.has_pending_send
                && ctx.latest_send.is_some_and(|status| {
                    status.state == MailDispatchState::Accepted
                        && (status.draft_revision != ctx.server_revision || ctx.dirty)
                }) =>
        {
            "The reviewed version was accepted. Newer edits remain a draft; recipient delivery is not confirmed."
        }
        ComposePhase::Ready if ctx.has_pending_send => {
            "The send needs checking. It will not be sent again automatically."
        }
        ComposePhase::Ready if ctx.dirty => {
            "Saved on this device. Waiting for the mail server."
        }
        ComposePhase::Ready if ctx.distinguish_local_only && ctx.server_revision == 0 => {
            "Saved on this device."
        }
        ComposePhase::Ready => "Saved on this device and the mail server.",
    }
}

/// User-facing description of a saved mail send dispatch status.
#[must_use]
pub const fn mail_dispatch_message(state: MailDispatchState, newer: bool) -> &'static str {
    match state {
        MailDispatchState::Queued => "Email is queued.",
        MailDispatchState::Dispatching => "Sending the reviewed email.",
        MailDispatchState::Accepted if newer => {
            "The reviewed version was accepted. Newer edits remain a draft; recipient delivery is not confirmed."
        }
        MailDispatchState::Accepted => {
            "The provider accepted this email. Recipient delivery is not confirmed."
        }
        MailDispatchState::Uncertain => {
            "Sending could not be confirmed. Check Sent mail before starting another send."
        }
        MailDispatchState::NeedsReview => {
            "The draft changed. Review its current version before sending."
        }
        MailDispatchState::Cancelled => "This send was cancelled. Your draft remains saved.",
        MailDispatchState::Rejected => {
            "The provider did not accept this email. Resolve the issue and review again."
        }
    }
}

/// Format a list of mail addresses as comma-separated display strings.
#[must_use]
pub fn format_mail_addresses(values: &[MailAddress]) -> String {
    values
        .iter()
        .map(|value| {
            if value.name.is_empty() {
                value.address.clone()
            } else {
                format!("{} <{}>", value.name, value.address)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::MailSendStatus;

    #[test]
    fn phase_blocking_and_status_text_cover_all_branches() {
        for phase in [
            ComposePhase::Review,
            ComposePhase::Send,
            ComposePhase::Status,
            ComposePhase::Reconcile,
        ] {
            assert!(phase.is_blocking());
        }
        for phase in [
            ComposePhase::Ready,
            ComposePhase::Local,
            ComposePhase::Server,
            ComposePhase::Upload,
            ComposePhase::SentUnconfirmed,
            ComposePhase::SentError,
            ComposePhase::Error,
        ] {
            assert!(!phase.is_blocking());
        }

        let base = ComposeStatusContext {
            phase: ComposePhase::Ready,
            selecting_files: false,
            local_saved: true,
            consumed: false,
            dirty: false,
            server_revision: 1,
            has_pending_send: false,
            latest_send: None,
            distinguish_local_only: true,
        };
        assert_eq!(
            compose_status_text(ComposeStatusContext {
                selecting_files: true,
                ..base
            }),
            "Reading the selected files…"
        );
        for phase in [
            ComposePhase::Local,
            ComposePhase::Server,
            ComposePhase::Upload,
            ComposePhase::Review,
            ComposePhase::Send,
            ComposePhase::Status,
            ComposePhase::Reconcile,
            ComposePhase::SentUnconfirmed,
            ComposePhase::SentError,
            ComposePhase::Error,
        ] {
            assert!(!compose_status_text(ComposeStatusContext { phase, ..base }).is_empty());
        }
        assert!(compose_status_text(ComposeStatusContext {
            local_saved: false,
            ..base
        })
        .contains("Waiting to save"));
        assert!(compose_status_text(ComposeStatusContext {
            consumed: true,
            ..base
        })
        .contains("accepted"));
        let accepted = MailSendStatus {
            host_id: "h1".into(),
            mailbox_id: "m1".into(),
            operation_id: "op1".into(),
            draft_id: "d1".into(),
            draft_revision: 1,
            state: MailDispatchState::Accepted,
            provider_message_id: None,
            provider_thread_id: None,
            problem: None,
        };
        assert!(compose_status_text(ComposeStatusContext {
            dirty: true,
            latest_send: Some(&accepted),
            ..base
        })
        .contains("Newer edits"));
        assert!(compose_status_text(ComposeStatusContext {
            has_pending_send: true,
            ..base
        })
        .contains("needs checking"));
        assert!(compose_status_text(ComposeStatusContext {
            dirty: true,
            ..base
        })
        .contains("Waiting for the mail server"));
        assert_eq!(
            compose_status_text(ComposeStatusContext {
                server_revision: 0,
                ..base
            }),
            "Saved on this device."
        );
        assert_eq!(
            compose_status_text(base),
            "Saved on this device and the mail server."
        );
    }

    #[test]
    fn dispatch_messages_and_address_formatting() {
        for state in [
            MailDispatchState::Queued,
            MailDispatchState::Dispatching,
            MailDispatchState::Accepted,
            MailDispatchState::Uncertain,
            MailDispatchState::NeedsReview,
            MailDispatchState::Cancelled,
            MailDispatchState::Rejected,
        ] {
            assert!(!mail_dispatch_message(state, false).is_empty());
            assert!(!mail_dispatch_message(state, true).is_empty());
        }
        assert_ne!(
            mail_dispatch_message(MailDispatchState::Accepted, false),
            mail_dispatch_message(MailDispatchState::Accepted, true)
        );
        let formatted = format_mail_addresses(&[
            MailAddress {
                name: "Alice".into(),
                address: "a@example.com".into(),
            },
            MailAddress {
                name: String::new(),
                address: "b@example.com".into(),
            },
        ]);
        assert_eq!(formatted, "Alice <a@example.com>, b@example.com");
    }
}
