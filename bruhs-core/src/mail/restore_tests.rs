//! INBOX-20: the Inbox's stores through a backup and a restore onto another
//! computer. Home A keeps one root (as on Linux), home B two (as on macOS);
//! each is a temp folder with a file-test keychain, keys derive at the
//! floor and nothing reaches a provider. The Inbox keeps three stores:
//! imported conversations and their drafts in the desktop's state file,
//! connected mail with its drafts and attachments in `server/mail.sqlite3`,
//! and device email drafts with their files in the desktop's
//! `mail-device/drafts.sqlite3`.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use bruhs_models::backup::{
    BackupApp, BackupOptions, JobState, RestoreSource, DAMAGED, NOT_A_BACKUP, WRONG_PASSWORD,
};
use bruhs_models::connections::ServiceProvider;
use bruhs_models::mail::MailComposeContent;
use bruhs_models::{InboxConversation, InboxMessage, InboxParticipant, InboxSource};
use zeroize::Zeroizing;

use super::cache::MailCache;
use super::device::{
    DeviceDraft, DeviceDraftFile, DeviceDraftScope, DeviceFileBytes, MailDeviceStore,
};
use super::{
    CursorScope, DraftAttachmentUpload, MailAuthorizationRef, MailCacheHostId, MailDraftRef,
    MailboxId, RemoteThreadRef, SyncBatch, ThreadWrite,
};
use crate::backup::{
    apply_pending, pre_restores, schedule, ApplyOutcome, BackupHost, CreateRequest, RootKey, Roots,
};
use crate::secrets::SecretStore;

const PASSWORD: &str = "correct horse 1";
const STATE: &str = "desktop-state.json";
const MAIL: &str = "server/mail.sqlite3";
const DEVICE: &str = "mail-device/drafts.sqlite3";
const ATTACHMENT: &[u8] = b"quarterly\0plan\xff";
const DEVICE_FILE: &[u8] = b"\x00device file\xfe";

struct Home {
    _dir: bruhs_os::temp::TempDir,
    roots: Roots,
    store: SecretStore,
}

fn home(name: &str, one_root: bool) -> Home {
    let dir = bruhs_os::temp::tempdir().unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap().join(name);
    let core = home.join(if one_root { "data" } else { "core" });
    let desktop = if one_root {
        core.clone()
    } else {
        home.join("desktop")
    };
    for folder in [&core, &desktop] {
        std::fs::create_dir_all(folder).unwrap();
    }
    Home {
        store: SecretStore::file_test(core.join("credentials")),
        roots: Roots {
            config: core.clone(),
            home,
            core,
            desktop,
        },
        _dir: dir,
    }
}

fn host(home: &Home) -> BackupHost {
    BackupHost::new(home.roots.clone(), home.store.clone()).for_tests(false)
}

async fn finished(host: &BackupHost, id: &str) -> JobState {
    for _ in 0..3000 {
        let state = host.job(id).unwrap().state;
        if !matches!(state, JobState::Running { .. }) {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the job never finished");
}

fn home_text(roots: &Roots) -> String {
    roots.home.to_str().unwrap().to_owned()
}

/// Two conversations whose text names paths under `home`, as a pasted
/// message or a received email can: one imported from Slack with a reply
/// draft, one from a connected email account with provider ids.
fn conversations(home: &str) -> Vec<InboxConversation> {
    let mut imported = InboxConversation::new(
        InboxSource::Slack,
        format!("{home}/Documents"),
        vec![InboxParticipant {
            id: "participant-ada".into(),
            display_name: "Ada Lovelace".into(),
            address: "ada@example.test".into(),
            person_id: None,
        }],
        1_700_000_000_000,
    );
    imported.receive(InboxMessage::incoming(
        "Ada Lovelace",
        format!("{home}/Documents/plan.txt"),
        1_700_000_100_000,
    ));
    imported.upsert_draft(format!("{home}/Documents/reply.txt"), 1_700_000_200_000);

    let mut email = InboxConversation::new(
        InboxSource::Email,
        "Quarterly plan",
        vec![InboxParticipant {
            id: "participant-grace".into(),
            display_name: "Grace Hopper".into(),
            address: "grace@example.test".into(),
            person_id: Some("person-grace".into()),
        }],
        1_700_000_300_000,
    );
    email.account_label = "owner@example.test".into();
    email.external_id = Some("provider-thread-1".into());
    let mut message = InboxMessage::incoming("Grace Hopper", home.to_owned(), 1_700_000_400_000);
    message.external_id = Some("provider-message-1".into());
    email.receive(message);
    vec![imported, email]
}

/// The desktop's state file: the Inbox beside a project path a restore
/// must move to the new home.
fn state_json(home: &str, inbox: &[InboxConversation]) -> Vec<u8> {
    serde_json::to_vec_pretty(&serde_json::json!({
        "threads": [{ "id": "thread-1", "project_path": format!("{home}/src/app") }],
        "inbox_conversations": inbox,
    }))
    .unwrap()
}

fn read_state(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn inbox_in(state: &serde_json::Value) -> Vec<InboxConversation> {
    serde_json::from_value(state["inbox_conversations"].clone()).unwrap()
}

fn authorization() -> MailAuthorizationRef {
    let mailbox =
        MailboxId::from_broker_identity(ServiceProvider::Gmail, &"a".repeat(64), "owner").unwrap();
    MailAuthorizationRef::from_broker_access(mailbox, "generation-a").unwrap()
}

/// What the connected-mail store holds at home A.
struct Mail {
    thread: RemoteThreadRef,
    thread_payload: String,
    draft: MailDraftRef,
    draft_payload: String,
    attachment_id: String,
}

fn seed_mail(path: &Path, home: &str) -> Mail {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut cache =
        MailCache::open(path, &MailCacheHostId::from_host_record("host-a").unwrap()).unwrap();
    let auth = authorization();
    cache.bind(&auth).unwrap();
    let thread = auth.mailbox().thread("provider-thread-9").unwrap();
    let mut payload = InboxConversation::new(
        InboxSource::Email,
        "Connected thread",
        vec![],
        1_700_000_000_000,
    );
    payload.id = thread.canonical_id.clone();
    payload.external_id = Some(thread.external_id.clone());
    payload.account_label = "owner@example.test".into();
    payload.receive(InboxMessage::incoming(
        "Sender",
        format!("{home}/Library/report.pdf"),
        1_700_000_001_000,
    ));
    let thread_payload = serde_json::to_string(&payload).unwrap();
    cache
        .apply_sync(
            &auth,
            0,
            &SyncBatch {
                upserts: vec![ThreadWrite {
                    reference: thread.clone(),
                    payload: thread_payload.clone(),
                }],
                confirmed_deleted: vec![],
                cursor: Some((CursorScope::GmailHistory, "cursor-1".into())),
            },
        )
        .unwrap();
    let draft = auth.mailbox().draft("draft-1", None).unwrap();
    let draft_payload = serde_json::json!({
        "to": "grace@example.test",
        "subject": "Plan",
        "body": format!("{home}/Documents/plan.txt"),
    })
    .to_string();
    cache.save_mail_draft(&draft, 0, &draft_payload).unwrap();
    let attachment = cache
        .store_draft_attachment(
            &draft,
            DraftAttachmentUpload {
                client_id: "upload-1".into(),
                file_name: "plan.bin".into(),
                bytes: ATTACHMENT.to_vec(),
            },
        )
        .unwrap();
    Mail {
        thread,
        thread_payload,
        draft,
        draft_payload,
        attachment_id: attachment.id,
    }
}

fn check_mail(path: &Path, mail: &Mail) {
    let cache = MailCache::open(path, &MailCacheHostId::from_host_record("host-b").unwrap())
        .unwrap_or_else(|error| panic!("{path:?}: {error:?}"));
    assert_eq!(cache.host().as_str(), "host-a", "the cache keeps its host");
    assert_eq!(
        cache.thread(&mail.thread).unwrap().as_deref(),
        Some(mail.thread_payload.as_str()),
        "a connected thread comes back as it was synced"
    );
    assert_eq!(
        cache
            .cursor(authorization().mailbox(), &CursorScope::GmailHistory)
            .unwrap()
            .as_deref(),
        Some("cursor-1")
    );
    assert_eq!(
        cache.mail_draft(&mail.draft).unwrap(),
        Some((1, mail.draft_payload.clone())),
        "a connected draft comes back as it was saved"
    );
    let attachment = cache
        .draft_attachment(&mail.draft, &mail.attachment_id)
        .unwrap()
        .expect("the draft's attachment comes back");
    assert_eq!(attachment.bytes, ATTACHMENT);
    assert_eq!(attachment.metadata.file_name, "plan.bin");
}

fn device_scope() -> DeviceDraftScope {
    DeviceDraftScope {
        origin: "http://127.0.0.1:3001".into(),
        host_id: "host-a".into(),
        mailbox_id: "mailbox-a".into(),
    }
}

/// A device email draft with one file, its body a path under `home`.
async fn seed_device(path: &Path, home: &str) -> String {
    let store = MailDeviceStore::open(path).await.unwrap();
    let mut draft = DeviceDraft::new(
        device_scope(),
        ServiceProvider::Gmail,
        None,
        MailComposeContent {
            to: "grace@example.test".into(),
            subject: "Device draft".into(),
            body: format!("{home}/Desktop/notes.md"),
            ..Default::default()
        },
    );
    draft.files.push(DeviceDraftFile {
        id: "file-1".into(),
        file_name: "notes.bin".into(),
        size_bytes: u64::try_from(DEVICE_FILE.len()).unwrap(),
        server: None,
    });
    let client = draft.client_id.clone();
    store
        .save(
            draft,
            None,
            vec![DeviceFileBytes {
                id: "file-1".into(),
                bytes: DEVICE_FILE.to_vec(),
            }],
        )
        .await
        .unwrap();
    client
}

async fn check_device(path: &Path, client: &str, home: &str) {
    assert!(path.is_file(), "device email drafts at {path:?}");
    let store = MailDeviceStore::open(path).await.unwrap();
    let record = store
        .load(device_scope(), client.to_owned())
        .await
        .unwrap()
        .expect("the device draft comes back");
    assert_eq!(
        record.value.content.body,
        format!("{home}/Desktop/notes.md")
    );
    assert_eq!(record.value.content.to, "grace@example.test");
    assert_eq!(
        store
            .file(device_scope(), client.to_owned(), "file-1".into())
            .await
            .unwrap(),
        DEVICE_FILE
    );
}

async fn make_backup(home: &Home, destination: PathBuf) -> PathBuf {
    let host = host(home);
    let job = host
        .start_create(CreateRequest {
            password: Zeroizing::new(PASSWORD.into()),
            options: BackupOptions::default(),
            app: BackupApp::Desktop,
            destination: destination.clone(),
            overwrite: false,
        })
        .await
        .unwrap();
    match finished(&host, &job.id).await {
        JobState::Created { .. } => destination,
        other => panic!("{other:?}"),
    }
}

/// Opens `backup` on `home`, then schedules and applies it as a restart
/// would.
async fn restore(home: &Home, backup: &Path) {
    let host = host(home);
    let job = host
        .start_open(backup.to_path_buf(), Zeroizing::new(PASSWORD.into()))
        .unwrap();
    match finished(&host, &job.id).await {
        JobState::Opened { .. } => {}
        other => panic!("{other:?}"),
    }
    schedule(
        &home.roots,
        &RestoreSource::Staged { id: job.id.clone() },
        false,
    )
    .unwrap();
    let outcome = apply_pending(&home.roots, &home.store, None).unwrap();
    assert!(matches!(outcome, ApplyOutcome::Applied(_)), "{outcome:?}");
}

/// A backup made on one computer comes back on another whole: every Inbox
/// record keeps its ids, source, account, people, dates, drafts and
/// attachment bytes, and text that happens to name a path in the old home
/// is the owner's content, not a setting to move. Restoring the same
/// backup again adds nothing, and the newer local edit it replaces is
/// kept aside, not lost.
#[tokio::test]
async fn inbox_records_come_back_whole_on_another_computer() {
    let a = home("home-a", true);
    let b = home("home-b", false);
    let (home_a, home_b) = (home_text(&a.roots), home_text(&b.roots));

    let inbox = conversations(&home_a);
    std::fs::write(a.roots.desktop.join(STATE), state_json(&home_a, &inbox)).unwrap();
    let mail = seed_mail(&a.roots.core.join(MAIL), &home_a);
    let device = seed_device(&a.roots.desktop.join(DEVICE), &home_a).await;
    let backup = make_backup(&a, a.roots.home.join("inbox.bruhsbak")).await;

    // Home B already has the imported conversation, edited there after
    // the backup was made.
    let mut local = inbox.clone();
    local[0].upsert_draft("A newer reply written on this computer", 1_800_000_000_000);
    local.truncate(1);
    let local_state = state_json(&home_b, &local);
    std::fs::write(b.roots.desktop.join(STATE), &local_state).unwrap();

    restore(&b, &backup).await;

    let state = read_state(&b.roots.desktop.join(STATE));
    assert_eq!(
        state["threads"][0]["project_path"],
        format!("{home_b}/src/app"),
        "paths in settings still move to the new home"
    );
    assert_eq!(
        inbox_in(&state),
        inbox,
        "Inbox records come back exactly as they were saved"
    );
    check_mail(&b.roots.core.join(MAIL), &mail);
    check_device(&b.roots.desktop.join(DEVICE), &device, &home_a).await;

    // The newer local edit is kept aside with the rest of today's data.
    let kept = pre_restores(&b.roots);
    assert_eq!(kept.len(), 1, "{kept:?}");
    let kept_state = b
        .roots
        .backups(RootKey::Desktop)
        .join(format!("pre-restore-{}", kept[0].stamp))
        .join(STATE);
    assert_eq!(std::fs::read(kept_state).unwrap(), local_state);

    // The same backup again replaces, never adds.
    restore(&b, &backup).await;
    let again = inbox_in(&read_state(&b.roots.desktop.join(STATE)));
    assert_eq!(again, inbox, "a second restore adds no copies");
    check_mail(&b.roots.core.join(MAIL), &mail);
    check_device(&b.roots.desktop.join(DEVICE), &device, &home_a).await;
}

/// An empty file, a cut-short backup and a file that isn't a backup (here
/// the state file's own JSON) are each refused with a message, nothing is
/// staged, and the Inbox stores here are untouched.
#[tokio::test]
async fn a_bad_backup_leaves_the_inbox_alone() {
    let a = home("home-a", true);
    let b = home("home-b", false);
    let home_a = home_text(&a.roots);
    std::fs::write(
        a.roots.desktop.join(STATE),
        state_json(&home_a, &conversations(&home_a)),
    )
    .unwrap();
    seed_mail(&a.roots.core.join(MAIL), &home_a);
    let good = make_backup(&a, a.roots.home.join("good.bruhsbak")).await;
    let bytes = std::fs::read(&good).unwrap();

    let home_b = home_text(&b.roots);
    let local = state_json(&home_b, &conversations(&home_b)[1..]);
    std::fs::write(b.roots.desktop.join(STATE), &local).unwrap();
    let mail_b = seed_mail(&b.roots.core.join(MAIL), &home_b);
    let mail_bytes = std::fs::read(b.roots.core.join(MAIL)).unwrap();

    let out = a.roots.home.join("bad");
    std::fs::create_dir_all(&out).unwrap();
    let cases: [(&str, &[u8], &[&str]); 4] = [
        ("empty.bruhsbak", b"", &[NOT_A_BACKUP, DAMAGED]),
        // A cut inside a sealed chunk can't be told from a wrong password;
        // that message says "or the file was changed".
        (
            "cut.bruhsbak",
            &bytes[..bytes.len() / 2],
            &[DAMAGED, WRONG_PASSWORD],
        ),
        (
            "tail.bruhsbak",
            &bytes[..bytes.len() - 1],
            &[DAMAGED, WRONG_PASSWORD],
        ),
        (
            "inbox.json",
            &state_json(&home_a, &conversations(&home_a)),
            &[NOT_A_BACKUP],
        ),
    ];
    let host = host(&b);
    for (name, content, expected) in cases {
        let path = out.join(name);
        std::fs::write(&path, content).unwrap();
        let job = host
            .start_open(path, Zeroizing::new(PASSWORD.into()))
            .unwrap();
        match finished(&host, &job.id).await {
            JobState::Failed { message } => {
                assert!(expected.contains(&message.as_str()), "{name}: {message}");
            }
            other => panic!("{name}: {other:?}"),
        }
        assert_eq!(host.staged(), None, "{name}");
        assert_eq!(std::fs::read(b.roots.desktop.join(STATE)).unwrap(), local);
        assert_eq!(std::fs::read(b.roots.core.join(MAIL)).unwrap(), mail_bytes);
    }
    check_mail(&b.roots.core.join(MAIL), &mail_b);
}
