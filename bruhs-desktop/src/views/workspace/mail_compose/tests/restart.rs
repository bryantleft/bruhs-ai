//! INBOX-18 for connected email on desktop: quitting or losing the
//! connection while a send is on its way, and editing while an older save is
//! on its way. A stateful synthetic mail server on 127.0.0.1 keeps drafts by
//! revision and sends by operation, like the real compose router: a stale
//! revision is refused, and a repeated operation returns its saved status
//! instead of sending again.
use super::super::super::tests::launch::{init, launch};
use super::*;
use bruhs_models::connections::{ConnectionState, ServiceConnection};
use serde_json::{json, Value};
use std::collections::HashMap;
use tokio::io::AsyncBufReadExt as _;

#[derive(Default)]
struct State {
    drafts: HashMap<String, MailComposeDraft>,
    sends: HashMap<String, MailSendStatus>,
    /// Every Send request, by operation, as the server received it.
    send_posts: Vec<String>,
    /// Status reads, by operation.
    status_reads: Vec<String>,
    /// Draft saves, with the revision each expected and the body it carried.
    saves: Vec<(i64, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    None,
    /// Hold the next Send, then lose the connection without a reply; the
    /// provider accepted the message meanwhile.
    SendThenDrop,
    /// Hold the next draft save until released.
    Save,
}

struct Fake {
    base: String,
    state: Arc<Mutex<State>>,
    hold: Arc<Mutex<Hold>>,
    entered: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Notify>,
    worker: tokio::task::JoinHandle<()>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.worker.abort();
    }
}

fn status_for(
    draft: &MailComposeDraft,
    operation: &str,
    state: MailDispatchState,
) -> MailSendStatus {
    MailSendStatus {
        host_id: "host-a".into(),
        mailbox_id: "mailbox-a".into(),
        operation_id: operation.into(),
        draft_id: draft.draft_id.clone(),
        draft_revision: draft.revision,
        state,
        provider_message_id: (state == MailDispatchState::Accepted)
            .then(|| format!("provider-{operation}")),
        provider_thread_id: None,
        problem: None,
    }
}

fn save_draft(state: &mut State, client: &str, save: MailDraftSave) -> (&'static str, Value) {
    state
        .saves
        .push((save.expected_revision, save.content.body.clone()));
    let draft = state.drafts.get_mut(client).unwrap();
    if draft.revision != save.expected_revision {
        return ("409 Conflict", json!({"error":"stale revision"}));
    }
    draft.revision += 1;
    draft.content = save.content;
    ("200 OK", serde_json::to_value(&*draft).unwrap())
}

fn review_draft(
    state: &mut State,
    client: &str,
    review: MailReviewRequest,
) -> (&'static str, Value) {
    let draft = state.drafts.get_mut(client).unwrap();
    if draft.revision != review.expected_revision {
        return ("409 Conflict", json!({"error":"stale revision"}));
    }
    draft.revision += 1;
    let recipients = draft.content.validate_send().unwrap();
    let review = MailSendReview {
        host_id: "host-a".into(),
        mailbox_id: "mailbox-a".into(),
        client_id: draft.client_id.clone(),
        draft_id: draft.draft_id.clone(),
        revision: draft.revision,
        connection_id: review.connection_id,
        digest: "d".repeat(64),
        from: MailAddress {
            name: String::new(),
            address: "you@example.test".into(),
        },
        recipients,
        content: draft.content.clone(),
        files: vec![],
        message_id: "<reviewed@example.test>".into(),
        mime_size_bytes: 64,
        mime_sha256: "e".repeat(64),
    };
    ("200 OK", serde_json::to_value(review).unwrap())
}

/// Records a Send. One reviewed revision is sent once: a repeat of the same
/// operation keeps its saved status. True when this Send loses its reply.
fn record_send(state: &mut State, hold: &mut Hold, client: &str, send: &MailSendRequest) -> bool {
    state.send_posts.push(send.operation_id.clone());
    let draft = state.drafts.get(client).unwrap().clone();
    let drop_reply = *hold == Hold::SendThenDrop;
    if drop_reply {
        *hold = Hold::None;
    }
    let status = state
        .sends
        .entry(send.operation_id.clone())
        .or_insert_with(|| status_for(&draft, &send.operation_id, MailDispatchState::Accepted))
        .clone();
    if let Some(saved) = state.drafts.get_mut(client) {
        saved.latest_send = Some(status);
    }
    drop_reply
}

fn read_status(state: &mut State, operation: &str) -> (&'static str, Value) {
    state.status_reads.push(operation.to_owned());
    match state.sends.get(operation) {
        Some(status) => ("200 OK", serde_json::to_value(status).unwrap()),
        None => ("404 Not Found", json!({"error":"unknown operation"})),
    }
}

impl Fake {
    fn new(runtime: &tokio::runtime::Runtime) -> Self {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let hold = Arc::new(Mutex::new(Hold::None));
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let (shared, held, arrived, resume) = (
            Arc::clone(&state),
            Arc::clone(&hold),
            Arc::clone(&entered),
            Arc::clone(&release),
        );
        let worker = runtime.spawn(async move {
            let socket = tokio::net::TcpListener::from_std(socket).unwrap();
            while let Ok((stream, _)) = socket.accept().await {
                let (state, hold, entered, release) = (
                    Arc::clone(&shared),
                    Arc::clone(&held),
                    Arc::clone(&arrived),
                    Arc::clone(&resume),
                );
                tokio::spawn(async move {
                    let mut input = tokio::io::BufReader::new(stream);
                    let mut first = String::new();
                    if input.read_line(&mut first).await.unwrap_or(0) == 0 {
                        return;
                    }
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap().to_owned();
                    let target = parts.next().unwrap().to_owned();
                    let mut length = 0;
                    loop {
                        let mut line = String::new();
                        if input.read_line(&mut line).await.unwrap_or(0) == 0 {
                            return;
                        }
                        if line == "\r\n" {
                            break;
                        }
                        if let Some((name, value)) = line.split_once(':') {
                            if name.eq_ignore_ascii_case("content-length") {
                                length = value.trim().parse::<usize>().unwrap();
                            }
                        }
                    }
                    let mut bytes = vec![0; length];
                    input.read_exact(&mut bytes).await.unwrap();
                    let body: Value = if bytes.is_empty() {
                        Value::Null
                    } else {
                        serde_json::from_slice(&bytes).unwrap()
                    };
                    let path = target.split('?').next().unwrap().to_owned();
                    let compose = path
                        .strip_prefix("/api/mail/mailboxes/mailbox-a/")
                        .map(|rest| rest.split('/').map(str::to_owned).collect::<Vec<_>>())
                        .unwrap_or_default();
                    let segments: Vec<&str> = compose.iter().map(String::as_str).collect();
                    let (code, reply) = match (method.as_str(), segments.as_slice()) {
                        ("GET", _) if path == "/api/mail" => (
                            "200 OK",
                            serde_json::to_value(MailboxesSnapshot {
                                host_id: "host-a".into(),
                                mailboxes: vec![MailboxSummary {
                                    mailbox_id: "mailbox-a".into(),
                                    provider: ServiceProvider::Gmail,
                                    last_connection_id: "current-generation".into(),
                                    account_label: "you@example.test".into(),
                                    revision: 1,
                                    threads: 0,
                                    drafts: 1,
                                }],
                            })
                            .unwrap(),
                        ),
                        ("GET", _) if path == "/api/connections/gmail" => (
                            "200 OK",
                            serde_json::to_value(ServiceConnection {
                                id: Some("current-generation".into()),
                                provider: ServiceProvider::Gmail,
                                configured: true,
                                account: Some("you@example.test".into()),
                                scopes: vec![],
                                state: ConnectionState::Connected,
                                mailbox_id: Some("mailbox-a".into()),
                            })
                            .unwrap(),
                        ),
                        ("GET", ["drafts"]) => (
                            "200 OK",
                            json!({"host_id":"host-a","mailbox_id":"mailbox-a","revision":1,"page":0,"total_matches":0,"rows":[]}),
                        ),
                        ("POST", ["drafts"]) => {
                            let create: MailDraftCreate = serde_json::from_value(body).unwrap();
                            let draft = MailComposeDraft {
                                host_id: "host-a".into(),
                                mailbox_id: "mailbox-a".into(),
                                client_id: create.client_id.clone(),
                                draft_id: format!("draft-{}", create.client_id),
                                revision: 1,
                                reply: create.reply,
                                content: MailComposeContent::default(),
                                uploads: vec![],
                                latest_send: None,
                            };
                            state
                                .lock()
                                .unwrap()
                                .drafts
                                .entry(create.client_id)
                                .or_insert(draft.clone());
                            ("200 OK", serde_json::to_value(draft).unwrap())
                        }
                        ("GET", ["drafts", client]) => {
                            match state.lock().unwrap().drafts.get(*client) {
                                Some(draft) => ("200 OK", serde_json::to_value(draft).unwrap()),
                                None => ("404 Not Found", json!({"error":"no draft"})),
                            }
                        }
                        ("PUT", ["drafts", client]) => {
                            let save: MailDraftSave = serde_json::from_value(body).unwrap();
                            if *hold.lock().unwrap() == Hold::Save {
                                *hold.lock().unwrap() = Hold::None;
                                entered.notify_one();
                                release.notified().await;
                            }
                            save_draft(&mut state.lock().unwrap(), client, save)
                        }
                        ("POST", ["drafts", client, "review"]) => {
                            let review: MailReviewRequest = serde_json::from_value(body).unwrap();
                            review_draft(&mut state.lock().unwrap(), client, review)
                        }
                        ("POST", ["drafts", client, "send"]) => {
                            let send: MailSendRequest = serde_json::from_value(body).unwrap();
                            let drop_reply = record_send(
                                &mut state.lock().unwrap(),
                                &mut hold.lock().unwrap(),
                                client,
                                &send,
                            );
                            if drop_reply {
                                entered.notify_one();
                                release.notified().await;
                                // The connection goes before the reply.
                                return;
                            }
                            let status = state.lock().unwrap().sends[&send.operation_id].clone();
                            ("200 OK", serde_json::to_value(status).unwrap())
                        }
                        ("GET", ["sends", operation]) => {
                            read_status(&mut state.lock().unwrap(), operation)
                        }
                        _ => ("404 Not Found", json!({"error":"unexpected synthetic request"})),
                    };
                    let reply = reply.to_string();
                    let response = format!(
                        "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                        reply.len()
                    );
                    let _ = input.get_mut().write_all(response.as_bytes()).await;
                });
            }
        });
        Self {
            base,
            state,
            hold,
            entered,
            release,
            worker,
        }
    }
}

fn content(body: &str) -> MailComposeContent {
    MailComposeContent {
        to: "recipient@example.test".into(),
        subject: "Friday".into(),
        body: body.into(),
        ..Default::default()
    }
}

/// Starts a new email and waits until the server has its text.
async fn started(
    view: &Entity<MailComposer>,
    cx: &mut VisualTestContext,
    base: &str,
    body: &str,
) -> String {
    let base = base.to_owned();
    let body = body.to_owned();
    view.update_in(cx, |view, window, cx| {
        view.start(
            scope(&base),
            ServiceProvider::Gmail,
            None,
            content(&body),
            window,
            cx,
        );
    });
    cx.condition(view, |view, _| {
        view.active().is_some_and(|job| {
            job.phase == Phase::Ready
                && !job.running
                && !job.value.dirty
                && job.value.server_revision > 0
                && job.saved == job.sequence
        })
    })
    .await;
    view.read_with(cx, |view, _| view.active().unwrap().value.client_id.clone())
}

async fn reviewed(view: &Entity<MailComposer>, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, window, cx| {
        view.action(Action::Review, window, cx)
    });
    cx.condition(view, |view, _| {
        view.active()
            .is_some_and(|job| job.review.is_some() && job.phase == Phase::Ready && !job.running)
    })
    .await;
}

fn fake(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Fake {
    workspace.read_with(cx, |_, cx| Fake::new(&cx.global::<DesktopState>().runtime))
}

fn open_store(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    path: &std::path::Path,
) -> MailDeviceStore {
    workspace.read_with(cx, |_, cx| {
        cx.global::<DesktopState>()
            .runtime
            .block_on(MailDeviceStore::open(path))
            .expect("the device draft store opens")
    })
}

fn device_copy(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    store: &MailDeviceStore,
    base: &str,
    id: &str,
) -> DeviceDraft {
    workspace.read_with(cx, |_, cx| {
        cx.global::<DesktopState>()
            .runtime
            .block_on(store.load(scope(base), id.to_owned()))
            .unwrap()
            .expect("the device copy")
            .value
    })
}

/// The message field now reads `text`, as typing leaves it.
fn type_body(view: &Entity<MailComposer>, cx: &mut VisualTestContext, text: &str) {
    let text = text.to_owned();
    view.update_in(cx, |view, window, cx| {
        view.inputs[4].set_value(text, window, cx);
        view.edited(cx);
    });
}

/// Reopens a saved draft the way the drafts list does.
async fn reopen(view: &Entity<MailComposer>, cx: &mut VisualTestContext, base: &str, id: &str) {
    let (base, id) = (base.to_owned(), id.to_owned());
    view.update_in(cx, |view, window, cx| {
        view.show_drafts(scope(&base), ServiceProvider::Gmail, window, cx);
    });
    cx.condition(view, |view, _| !view.loading).await;
    view.update_in(cx, |view, window, cx| view.open(id, window, cx));
    cx.condition(view, |view, _| {
        !view.loading && view.active().is_some_and(|job| !job.running)
    })
    .await;
}

/// Quitting while a send is on its way: the send was saved on the device
/// before it left, so the next launch reads the send's status and never
/// posts Send again. The provider accepted it meanwhile, so the draft reads
/// as sent.
#[gpui::test]
async fn quitting_during_a_send_reads_its_status_on_relaunch_and_never_sends_again(
    cx: &mut TestAppContext,
) {
    init(cx);
    let files = bruhs_os::temp::tempdir().unwrap();
    let state_path = files.path().join("state.json");
    let drafts_path = files.path().join("drafts.sqlite3");
    let app = cx.clone();
    let mut relaunch = cx.clone();
    let (workspace, cx) = launch(cx, &state_path);
    let fake = fake(&workspace, cx);
    let base = fake.base.clone();
    let store = open_store(&workspace, cx, &drafts_path);
    let view = attach(
        &workspace,
        cx,
        store.clone(),
        ServerClient::new(&base, &base).unwrap(),
    );
    let id = started(&view, cx, &base, "Friday works").await;
    reviewed(&view, cx).await;
    *fake.hold.lock().unwrap() = Hold::SendThenDrop;
    view.update_in(cx, |view, window, cx| view.action(Action::Send, window, cx));
    fake.entered.notified().await;
    let saved = device_copy(&workspace, cx, &store, &base, &id);
    let operation = saved
        .pending_send
        .as_ref()
        .expect("the send is saved on the device before it leaves")
        .operation_id
        .clone();
    assert_eq!(saved.content.body, "Friday works");

    // The app quits with the send on its way; then its connection goes.
    drop((view, workspace, store));
    app.quit();
    fake.release.notify_one();

    let (workspace, cx) = launch(&mut relaunch, &state_path);
    let store = open_store(&workspace, cx, &drafts_path);
    let view = attach(
        &workspace,
        cx,
        store.clone(),
        ServerClient::new(&base, &base).unwrap(),
    );
    reopen(&view, cx, &base, &id).await;
    cx.condition(&view, |view, _| {
        view.active()
            .is_some_and(|job| job.value.consumed() && !job.running)
    })
    .await;
    view.read_with(cx, |view, _| {
        let job = view.active().unwrap();
        assert!(job.value.pending_send.is_none());
        assert_eq!(
            job.value.latest_send.as_ref().map(|status| status.state),
            Some(MailDispatchState::Accepted)
        );
        assert_eq!(job.value.content.body, "Friday works", "the text is kept");
    });
    let state = fake.state.lock().unwrap();
    assert_eq!(state.send_posts, vec![operation.clone()], "sent once");
    assert!(state.status_reads.contains(&operation));
    drop(state);
}

/// Losing the connection during a send, with Send pressed twice: one Send
/// reaches the server, the lost reply is recovered by reading the status,
/// and pressing Send again afterwards sends nothing.
#[gpui::test]
async fn a_lost_send_reply_reads_status_and_a_repeated_send_never_posts_twice(
    cx: &mut TestAppContext,
) {
    init(cx);
    let files = bruhs_os::temp::tempdir().unwrap();
    let (workspace, cx) = launch(cx, &files.path().join("state.json"));
    let fake = fake(&workspace, cx);
    let base = fake.base.clone();
    let store = open_store(&workspace, cx, &files.path().join("drafts.sqlite3"));
    let view = attach(
        &workspace,
        cx,
        store.clone(),
        ServerClient::new(&base, &base).unwrap(),
    );
    let id = started(&view, cx, &base, "Friday works").await;
    reviewed(&view, cx).await;
    *fake.hold.lock().unwrap() = Hold::SendThenDrop;
    view.update_in(cx, |view, window, cx| {
        view.action(Action::Send, window, cx);
        view.action(Action::Send, window, cx);
    });
    fake.entered.notified().await;
    fake.release.notify_one();
    cx.condition(&view, |view, _| {
        view.active()
            .is_some_and(|job| job.value.consumed() && !job.running)
    })
    .await;
    view.update_in(cx, |view, window, cx| view.action(Action::Send, window, cx));
    cx.run_until_parked();
    let device = device_copy(&workspace, cx, &store, &base, &id);
    assert!(device.pending_send.is_none());
    assert_eq!(
        device.latest_send.as_ref().map(|status| status.state),
        Some(MailDispatchState::Accepted)
    );
    let state = fake.state.lock().unwrap();
    assert_eq!(state.send_posts.len(), 1, "one Send reached the server");
    assert_eq!(
        state.status_reads.len(),
        1,
        "the lost reply was read back once"
    );
    drop(state);
}

/// Typing while the previous save is on its way to the server: the older
/// save lands first, the newer text follows it at the next revision (never
/// a stale-revision conflict), and the newer text is what the device and
/// the server keep, also after a restart.
#[gpui::test]
async fn editing_during_an_older_save_keeps_the_newer_text_through_a_restart(
    cx: &mut TestAppContext,
) {
    init(cx);
    let files = bruhs_os::temp::tempdir().unwrap();
    let state_path = files.path().join("state.json");
    let drafts_path = files.path().join("drafts.sqlite3");
    let app = cx.clone();
    let mut relaunch = cx.clone();
    let (workspace, cx) = launch(cx, &state_path);
    let fake = fake(&workspace, cx);
    let base = fake.base.clone();
    let store = open_store(&workspace, cx, &drafts_path);
    let view = attach(
        &workspace,
        cx,
        store.clone(),
        ServerClient::new(&base, &base).unwrap(),
    );
    let id = started(&view, cx, &base, "Friday").await;
    *fake.hold.lock().unwrap() = Hold::Save;
    type_body(&view, cx, "Friday works");
    fake.entered.notified().await;
    // The save of "Friday works" is on its way; keep typing.
    type_body(&view, cx, "Friday works at noon");
    fake.release.notify_one();
    cx.condition(&view, |view, _| {
        view.active().is_some_and(|job| {
            job.phase == Phase::Ready
                && !job.running
                && !job.value.dirty
                && job.saved == job.sequence
        })
    })
    .await;
    {
        let state = fake.state.lock().unwrap();
        let draft = &state.drafts[&id];
        assert_eq!(draft.content.body, "Friday works at noon");
        let bodies: Vec<&str> = state.saves.iter().map(|(_, body)| body.as_str()).collect();
        assert_eq!(bodies.last(), Some(&"Friday works at noon"));
        assert!(
            state
                .saves
                .windows(2)
                .all(|pair| pair[1].0 == pair[0].0 + 1),
            "each save expects the revision the one before it made: {:?}",
            state
                .saves
                .iter()
                .map(|(revision, _)| revision)
                .collect::<Vec<_>>()
        );
        drop(state);
    }
    assert_eq!(
        device_copy(&workspace, cx, &store, &base, &id).content.body,
        "Friday works at noon"
    );

    drop((view, workspace, store));
    app.quit();
    let (workspace, cx) = launch(&mut relaunch, &state_path);
    let store = open_store(&workspace, cx, &drafts_path);
    let view = attach(
        &workspace,
        cx,
        store,
        ServerClient::new(&base, &base).unwrap(),
    );
    reopen(&view, cx, &base, &id).await;
    view.read_with(cx, |view, cx| {
        assert_eq!(view.inputs[4].value(cx).as_str(), "Friday works at noon");
    });
}
