use super::*;

fn value() -> LocalDraft {
    LocalDraft {
        version: 1,
        origin: crate::api::BASE_URL.into(),
        host_id: "host-a".into(),
        mailbox_id: "mailbox-a".into(),
        provider: ServiceProvider::Gmail,
        client_id: "client-a".into(),
        reply: None,
        content: MailComposeContent {
            body: "Newer retained text 東京".into(),
            ..Default::default()
        },
        server_revision: 9,
        files: vec![],
        pending_remove: vec![],
        pending_send: Some(MailSendRequest {
            host_id: "host-a".into(),
            connection_id: "old-connection".into(),
            operation_id: "original-operation".into(),
            revision: 4,
            digest: "a".repeat(64),
        }),
        latest_send: Some(MailSendStatus {
            host_id: "host-a".into(),
            mailbox_id: "mailbox-a".into(),
            operation_id: "original-operation".into(),
            draft_id: "reviewed-draft".into(),
            draft_revision: 4,
            state: MailDispatchState::Uncertain,
            provider_message_id: None,
            provider_thread_id: None,
            problem: Some(MailSendProblem::new(MailSendProblemKind::Unconfirmed)),
        }),
        dirty: true,
        updated_at_ms: 0,
    }
}

fn job() -> Job {
    Job {
        value: value(),
        local_revision: Some(1),
        sequence: 7,
        saved_sequence: 7,
        running: false,
        phase: Phase::Ready,
        blobs: HashMap::new(),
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
