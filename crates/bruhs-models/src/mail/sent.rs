//! Explicit Sent-lookup validation.
//! Never invoked automatically during restore/status polling.

use crate::connections::{ConnectionState, ServiceConnection, ServiceProvider};

use super::{
    MailDispatchState, MailSendRequest, MailSendStatus, MailSentReconcileRequest, MailboxesSnapshot,
};

pub const SENT_CONTEXT_CHANGED: &str = "The email context changed. Open the owning draft and check saved send status. Nothing was resent.";
pub const SENT_WRONG_ACCOUNT: &str =
    "Open the mail server and account that own this send before checking Sent. Nothing was resent.";
pub const SENT_RECONNECT: &str =
    "Reconnect the email account that owns this send, then check Sent again. Nothing was resent.";
pub const SENT_RATE_LIMITED: &str =
    "The provider is limiting requests. Wait before checking Sent again. Nothing was resent.";
pub const SENT_LOOKUP_FAILED: &str =
    "Sent could not be checked. Check saved send status or try Check Sent again. Nothing was resent.";
pub const SENT_NEWER_EDITS_LOCAL: &str = "Your newer edits remain on this device.";

/// Maps an HTTP status code (if any) from a Sent-lookup call to user-facing copy.
pub fn sent_lookup_error(status: Option<u16>) -> &'static str {
    match status {
        Some(401 | 403) => SENT_RECONNECT,
        Some(409) => SENT_WRONG_ACCOUNT,
        Some(429) => SENT_RATE_LIMITED,
        _ => SENT_LOOKUP_FAILED,
    }
}

/// Borrowed draft identity fields needed to capture a [`SentLookupTarget`].
pub struct SentDraftRef<'a> {
    pub origin: &'a str,
    pub host_id: &'a str,
    pub mailbox_id: &'a str,
    pub client_id: &'a str,
    pub provider: ServiceProvider,
    pub latest_send: Option<&'a MailSendStatus>,
    pub pending_send: Option<&'a MailSendRequest>,
}

/// Immutable identity bound to one explicit Check Sent lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentLookupTarget {
    pub origin: String,
    pub host: String,
    pub mailbox: String,
    pub client: String,
    pub provider: ServiceProvider,
    pub operation: String,
    pub draft: String,
    pub revision: i64,
    pub sequence: u64,
}

impl SentLookupTarget {
    /// Captures a lookup target only when `draft` has a coherent `Uncertain`
    /// send for Gmail or Outlook and any pending send agrees with it.
    pub fn capture(draft: SentDraftRef<'_>, sequence: u64) -> Option<Self> {
        let status = draft.latest_send?;
        if status.state != MailDispatchState::Uncertain
            || status.host_id != draft.host_id
            || status.mailbox_id != draft.mailbox_id
            || status.operation_id.is_empty()
            || status.draft_id.is_empty()
            || status.draft_revision <= 0
            || !matches!(
                draft.provider,
                ServiceProvider::Gmail | ServiceProvider::Outlook
            )
            || draft.pending_send.is_some_and(|pending| {
                pending.host_id != status.host_id
                    || pending.operation_id != status.operation_id
                    || pending.revision != status.draft_revision
            })
        {
            return None;
        }
        Some(Self {
            origin: draft.origin.to_owned(),
            host: draft.host_id.to_owned(),
            mailbox: draft.mailbox_id.to_owned(),
            client: draft.client_id.to_owned(),
            provider: draft.provider,
            operation: status.operation_id.clone(),
            draft: status.draft_id.clone(),
            revision: status.draft_revision,
            sequence,
        })
    }

    /// Whether `status` matches this target's exact reviewed identity and
    /// represents an allowed lookup outcome (`Accepted` or `Uncertain`).
    pub fn response_matches(&self, status: &MailSendStatus) -> bool {
        status.host_id == self.host
            && status.mailbox_id == self.mailbox
            && status.operation_id == self.operation
            && status.draft_id == self.draft
            && status.draft_revision == self.revision
            && matches!(
                status.state,
                MailDispatchState::Accepted | MailDispatchState::Uncertain
            )
    }

    /// Whether `snapshot` still belongs to the same host, mailbox, and provider.
    pub fn snapshot_matches(&self, snapshot: &MailboxesSnapshot) -> bool {
        snapshot.host_id == self.host
            && snapshot
                .mailboxes
                .iter()
                .any(|row| row.mailbox_id == self.mailbox && row.provider == self.provider)
    }

    /// Builds a reconcile request using the live connected account, rejecting
    /// host/mailbox drift or disconnected credentials.
    pub fn request(
        &self,
        snapshot: &MailboxesSnapshot,
        connection: ServiceConnection,
    ) -> Result<MailSentReconcileRequest, String> {
        if !self.snapshot_matches(snapshot) {
            return Err(SENT_WRONG_ACCOUNT.into());
        }
        if connection.provider != self.provider || connection.state != ConnectionState::Connected {
            return Err(SENT_RECONNECT.into());
        }
        // Another account of the same provider never reconciles this send.
        if connection
            .mailbox_id
            .as_ref()
            .is_some_and(|mailbox| mailbox != &self.mailbox)
        {
            return Err(SENT_WRONG_ACCOUNT.into());
        }
        let connection_id = connection
            .id
            .filter(|id| !id.is_empty())
            .ok_or(SENT_RECONNECT)?;
        Ok(MailSentReconcileRequest {
            host_id: self.host.clone(),
            connection_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::{MailSendProblem, MailSendProblemKind, MailboxSummary};

    fn status() -> MailSendStatus {
        MailSendStatus {
            host_id: "host-a".into(),
            mailbox_id: "mailbox-a".into(),
            operation_id: "original-operation".into(),
            draft_id: "reviewed-draft".into(),
            draft_revision: 4,
            state: MailDispatchState::Uncertain,
            provider_message_id: None,
            provider_thread_id: None,
            problem: Some(MailSendProblem::new(MailSendProblemKind::Unconfirmed)),
        }
    }

    fn pending() -> MailSendRequest {
        MailSendRequest {
            host_id: "host-a".into(),
            connection_id: "old-connection".into(),
            operation_id: "original-operation".into(),
            revision: 4,
            digest: "a".repeat(64),
        }
    }

    fn snapshot() -> MailboxesSnapshot {
        MailboxesSnapshot {
            host_id: "host-a".into(),
            mailboxes: vec![MailboxSummary {
                mailbox_id: "mailbox-a".into(),
                provider: ServiceProvider::Gmail,
                last_connection_id: "stale-cached-connection".into(),
                account_label: "display-only@example.test".into(),
                revision: 1,
                threads: 0,
                drafts: 1,
            }],
        }
    }

    fn connection() -> ServiceConnection {
        ServiceConnection {
            id: Some("renewed-connection".into()),
            provider: ServiceProvider::Gmail,
            configured: true,
            account: Some("display-only@example.test".into()),
            scopes: vec![],
            state: ConnectionState::Connected,
            mailbox_id: None,
        }
    }

    fn capture_with(
        provider: ServiceProvider,
        latest: Option<&MailSendStatus>,
        pending: Option<&MailSendRequest>,
    ) -> Option<SentLookupTarget> {
        SentLookupTarget::capture(
            SentDraftRef {
                origin: "http://127.0.0.1:3001",
                host_id: "host-a",
                mailbox_id: "mailbox-a",
                client_id: "client-a",
                provider,
                latest_send: latest,
                pending_send: pending,
            },
            7,
        )
    }

    #[test]
    fn only_uncertain_operations_are_eligible() {
        let p = pending();
        for state in [
            MailDispatchState::Queued,
            MailDispatchState::Dispatching,
            MailDispatchState::Accepted,
            MailDispatchState::NeedsReview,
            MailDispatchState::Cancelled,
            MailDispatchState::Rejected,
        ] {
            let mut s = status();
            s.state = state;
            assert!(
                capture_with(ServiceProvider::Gmail, Some(&s), Some(&p)).is_none(),
                "{state:?}"
            );
        }
        let s = status();
        assert!(capture_with(ServiceProvider::Gmail, Some(&s), Some(&p)).is_some());
        assert!(capture_with(ServiceProvider::Gmail, None, Some(&p)).is_none());
    }

    #[test]
    fn rejects_foreign_or_incoherent_persisted_identity() {
        for field in [
            "host",
            "mailbox",
            "pending-operation",
            "pending-revision",
            "pending-host",
            "operation-empty",
            "draft-empty",
            "revision-zero",
            "unsupported-provider",
        ] {
            let mut s = status();
            let mut p = pending();
            let mut provider = ServiceProvider::Gmail;
            match field {
                "host" => s.host_id = "other-host".into(),
                "mailbox" => s.mailbox_id = "other-mailbox".into(),
                "pending-operation" => p.operation_id = "newer-operation".into(),
                "pending-revision" => p.revision += 1,
                "pending-host" => p.host_id = "other-host".into(),
                "operation-empty" => s.operation_id.clear(),
                "draft-empty" => s.draft_id.clear(),
                "revision-zero" => s.draft_revision = 0,
                "unsupported-provider" => provider = ServiceProvider::Google,
                _ => unreachable!(),
            }
            assert!(
                capture_with(provider, Some(&s), Some(&p)).is_none(),
                "{field}"
            );
        }
    }

    #[test]
    fn uses_current_connection_and_requires_matching_account() {
        let s = status();
        let p = pending();
        let target = capture_with(ServiceProvider::Gmail, Some(&s), Some(&p)).unwrap();
        let request = target.request(&snapshot(), connection()).unwrap();
        assert_eq!(
            serde_json::to_value(request).unwrap(),
            serde_json::json!({"host_id":"host-a","connection_id":"renewed-connection"})
        );

        let mut other = snapshot();
        other.host_id = "other-host".into();
        assert!(target.request(&other, connection()).is_err());
        other = snapshot();
        other.mailboxes.clear();
        assert!(target.request(&other, connection()).is_err());
        other = snapshot();
        other.mailboxes[0].provider = ServiceProvider::Outlook;
        assert!(target.request(&other, connection()).is_err());

        let mut changed = connection();
        changed.provider = ServiceProvider::Outlook;
        assert!(target.request(&snapshot(), changed).is_err());
        for id in [None, Some(String::new())] {
            let mut changed = connection();
            changed.id = id;
            assert!(target.request(&snapshot(), changed).is_err());
        }
        let mut changed = connection();
        changed.state = ConnectionState::NeedsSignIn;
        assert!(target.request(&snapshot(), changed).is_err());
        let mut changed = connection();
        changed.mailbox_id = Some("another-mailbox".into());
        assert_eq!(
            target.request(&snapshot(), changed).err().as_deref(),
            Some(SENT_WRONG_ACCOUNT)
        );
        let mut same = connection();
        same.mailbox_id = Some(target.mailbox.clone());
        assert!(target.request(&snapshot(), same).is_ok());
    }

    #[test]
    fn reply_is_bound_to_reviewed_identity_and_never_infers_rejection() {
        let s = status();
        let target = capture_with(ServiceProvider::Gmail, Some(&s), None).unwrap();
        for state in [MailDispatchState::Uncertain, MailDispatchState::Accepted] {
            let mut reply = status();
            reply.state = state;
            assert!(target.response_matches(&reply));
        }
        for state in [
            MailDispatchState::Queued,
            MailDispatchState::Dispatching,
            MailDispatchState::NeedsReview,
            MailDispatchState::Rejected,
            MailDispatchState::Cancelled,
        ] {
            let mut reply = status();
            reply.state = state;
            assert!(!target.response_matches(&reply));
        }
        for field in ["host", "mailbox", "operation", "draft", "revision"] {
            let mut reply = status();
            reply.state = MailDispatchState::Accepted;
            match field {
                "host" => reply.host_id = "other-host".into(),
                "mailbox" => reply.mailbox_id = "other-mailbox".into(),
                "operation" => reply.operation_id = "other-op".into(),
                "draft" => reply.draft_id = "other-draft".into(),
                "revision" => reply.draft_revision += 1,
                _ => unreachable!(),
            }
            assert!(!target.response_matches(&reply), "{field}");
        }
    }

    #[test]
    fn supports_outlook_and_status_error_mapping() {
        let s = status();
        let target = capture_with(ServiceProvider::Outlook, Some(&s), None).unwrap();
        let mut current = snapshot();
        current.mailboxes[0].provider = ServiceProvider::Outlook;
        let mut renewed = connection();
        renewed.provider = ServiceProvider::Outlook;
        assert!(target.request(&current, renewed).is_ok());

        assert_eq!(sent_lookup_error(Some(401)), SENT_RECONNECT);
        assert_eq!(sent_lookup_error(Some(403)), SENT_RECONNECT);
        assert_eq!(sent_lookup_error(Some(409)), SENT_WRONG_ACCOUNT);
        assert_eq!(sent_lookup_error(Some(429)), SENT_RATE_LIMITED);
        assert_eq!(sent_lookup_error(Some(500)), SENT_LOOKUP_FAILED);
        assert_eq!(sent_lookup_error(None), SENT_LOOKUP_FAILED);
    }
}
