use super::super::{Job, Phase};
use super::{start_target, target_current};
use bruhs_core::mail::device::{DeviceDraft, DeviceDraftScope};
use bruhs_models::{connections::ServiceProvider, mail::*};
use std::collections::HashMap;

fn value() -> DeviceDraft {
    let mut value = DeviceDraft::new(
        DeviceDraftScope {
            origin: "http://127.0.0.1:9".into(),
            host_id: "host-a".into(),
            mailbox_id: "mailbox-a".into(),
        },
        ServiceProvider::Gmail,
        None,
        MailComposeContent {
            body: "Newer retained text 東京".into(),
            ..Default::default()
        },
    );
    value.client_id = "client-a".into();
    value.server_revision = 9;
    value.pending_send = Some(MailSendRequest {
        host_id: "host-a".into(),
        connection_id: "old-connection".into(),
        operation_id: "original-operation".into(),
        revision: 4,
        digest: "a".repeat(64),
    });
    value.latest_send = Some(MailSendStatus {
        host_id: "host-a".into(),
        mailbox_id: "mailbox-a".into(),
        operation_id: "original-operation".into(),
        draft_id: "reviewed-draft".into(),
        draft_revision: 4,
        state: MailDispatchState::Uncertain,
        provider_message_id: None,
        provider_thread_id: None,
        problem: Some(MailSendProblem::new(MailSendProblemKind::Unconfirmed)),
    });
    value.dirty = true;
    value
}

fn job() -> Job {
    Job {
        value: value(),
        revision: Some(1),
        sequence: 7,
        saved: 7,
        running: false,
        selecting_files: false,
        phase: Phase::Ready,
        added: HashMap::new(),
        review: None,
        error: None,
    }
}

#[test]
fn check_sent_waiter_cannot_replace_a_newer_job_sequence_or_existing_acceptance() {
    let mut job = job();
    let target = start_target(&job).unwrap();
    job.phase = Phase::Reconcile;
    assert!(target_current(&target, &job));
    job.sequence += 1;
    job.value.content.body = "Even newer text".into();
    assert!(!target_current(&target, &job));
    job.sequence -= 1;
    job.value.latest_send.as_mut().unwrap().state = MailDispatchState::Accepted;
    assert!(!target_current(&target, &job));
    job.value.latest_send.as_mut().unwrap().state = MailDispatchState::Uncertain;
    job.value.client_id = "another-client".into();
    assert!(!target_current(&target, &job));
}

#[test]
fn check_sent_refuses_busy_phases_and_a_duplicate_click() {
    let mut job = job();
    for phase in [
        Phase::Local,
        Phase::Server,
        Phase::Upload,
        Phase::Review,
        Phase::Send,
        Phase::Status,
        Phase::Reconcile,
    ] {
        job.phase = phase;
        assert!(start_target(&job).is_none());
    }
    for phase in [
        Phase::Ready,
        Phase::Error,
        Phase::SentUnconfirmed,
        Phase::SentError,
    ] {
        job.phase = phase;
        assert!(start_target(&job).is_some());
    }
    job.running = true;
    assert!(start_target(&job).is_none());
}

#[test]
fn check_sent_waits_for_file_selection_to_end() {
    let mut job = job();
    job.selecting_files = true;
    assert!(start_target(&job).is_none());
}

#[test]
fn check_sent_older_acceptance_never_labels_newer_edits_or_delivery_as_sent() {
    let mut job = job();
    job.value.pending_send = None;
    job.value.latest_send.as_mut().unwrap().state = MailDispatchState::Accepted;
    let copy = super::super::render::status_text(&job);
    assert!(copy.contains("Newer edits remain a draft"));
    assert!(copy.contains("delivery is not confirmed"));
}
