//! The routes that make a backup, over HTTP through the real router and
//! its guard: temporary roots, an in-memory keychain, fast key derivation
//! and a capture daemon that isn't recording. Every response is read as
//! text and checked for the passwords sent.

use std::ffi::OsString;
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use axum::http::StatusCode;
use axum::Extension;
use bruhs_backup::{Decryptor, Encryptor, Header, Kdf, KdfParams, Key, Kind, Secret};
use bruhs_core::backup::{BackupHost, Roots};
use bruhs_core::secrets::SecretStore;
use bruhs_core::AppState;
use bruhs_models::backup::{
    normalize_password, BackupJob, BackupOverview, JobState, DESTINATION_INSIDE, GONE,
    INVALID_REQUEST, OWNER_ONLY_BACKUP, PASSWORD_SHORT, SOURCE_MISSING, UNSUPPORTED_PLATFORM,
    WRONG_PASSWORD,
};
use reqwest::Method;
use serde_json::{json, Value};
use tracing_subscriber::layer::{Layer as _, SubscriberExt as _};

use crate::routes::apps::tests::Logs;

/// Whether the process-wide capture records now.
static CAPTURING: AtomicBool = AtomicBool::new(false);
/// Held by the one capture that records; the next waits for it (I Task 9
/// I1), so tests in other modules can share the capture.
static ONE_CAPTURE: Mutex<()> = Mutex::new(());

/// What the process logs, from every thread and at every level, while the
/// returned guard lives. A thread-local capture misses the server's events
/// when another test thread registers their callsites first, so this one
/// is global; outside the guard it records nothing.
pub(crate) fn capture_process_logs() -> (&'static Logs, Capturing) {
    static LOGS: OnceLock<Logs> = OnceLock::new();
    let logs = LOGS.get_or_init(|| {
        let logs = Logs::default();
        let writer = logs.clone();
        let layer = tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .with_filter(tracing_subscriber::filter::filter_fn(|_| {
                CAPTURING.load(Ordering::SeqCst)
            }));
        tracing::subscriber::set_global_default(tracing_subscriber::registry().with(layer))
            .expect("no other test sets a global subscriber");
        logs
    });
    // A test that failed while capturing leaves the lock poisoned; the
    // capture itself is still sound.
    let turn = ONE_CAPTURE.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(
        !CAPTURING.swap(true, Ordering::SeqCst),
        "one capture at a time"
    );
    Logs::refresh();
    (logs, Capturing { _turn: turn })
}

/// Stops the process-wide capture when dropped, then lets the next one
/// start.
pub(crate) struct Capturing {
    _turn: MutexGuard<'static, ()>,
}

impl Drop for Capturing {
    fn drop(&mut self) {
        CAPTURING.store(false, Ordering::SeqCst);
    }
}

/// A loopback page the shared guard lets through but that isn't the app.
const OTHER_PAGE: &str = "http://localhost:5173";
pub(super) const PASSWORD: &str = "correct horse battery";

/// Every route of D20, with an id or stamp of the right shape.
const ROUTES: [(&str, &str); 9] = [
    ("GET", "/api/backup"),
    ("POST", "/api/backup"),
    ("GET", "/api/backup/jobs/0123456789abcdef0123456789abcdef"),
    (
        "DELETE",
        "/api/backup/jobs/0123456789abcdef0123456789abcdef",
    ),
    ("POST", "/api/backup/restore"),
    (
        "DELETE",
        "/api/backup/restore/0123456789abcdef0123456789abcdef",
    ),
    ("POST", "/api/backup/restore/apply"),
    ("GET", "/api/backup/restore/status"),
    ("DELETE", "/api/backup/pre-restore/2026-11-20-1200-ab12"),
];

type Env = Arc<dyn Fn(&str) -> Option<OsString> + Send + Sync>;

struct Fixture {
    base: String,
    client: reqwest::Client,
    server: tokio::task::JoinHandle<()>,
    host: BackupHost,
    roots: Roots,
    _directory: bruhs_os::temp::TempDir,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Fixture {
    async fn new() -> Self {
        Self::with_env(Arc::new(|_| None)).await
    }

    /// With the `BRUHS_*` overrides `env` names.
    async fn with_env(env: Env) -> Self {
        let directory = bruhs_os::temp::tempdir().unwrap();
        let home = directory.path().join("home");
        let roots = Roots {
            core: home.join("core"),
            desktop: home.join("desktop"),
            config: home.join("core"),
            home,
        };
        for root in [&roots.core, &roots.desktop] {
            std::fs::create_dir_all(root).unwrap();
        }
        write(&roots.core.join("notes/note.txt"), b"today");
        let host = BackupHost::new(roots.clone(), SecretStore::in_memory())
            .for_tests(false)
            .with_env(move |name| env(name));
        let state = server_state();
        let owner = state.config.access.owner_headers();
        let app = crate::router(state).layer(Extension(host.clone()));
        let (base, server, client) = serve(app, owner).await;
        Self {
            base,
            client,
            server,
            host,
            roots,
            _directory: directory,
        }
    }

    fn request(&self, method: &str, path: &str) -> reqwest::RequestBuilder {
        self.client.request(
            Method::from_bytes(method.as_bytes()).unwrap(),
            format!("{}{path}", self.base),
        )
    }

    /// The status and raw body of `request`.
    async fn send(request: reqwest::RequestBuilder) -> (StatusCode, String) {
        let response = request.send().await.unwrap();
        (response.status(), response.text().await.unwrap())
    }

    async fn create(&self, body: &Value) -> (StatusCode, String) {
        Self::send(self.request("POST", "/api/backup").json(body)).await
    }

    /// A new backup file name in the home folder, outside both roots.
    fn destination(&self) -> String {
        let name = format!("{}.bruhsbak", bruhs_models::Uuid::new_v4().simple());
        self.roots.home.join(name).to_str().unwrap().to_owned()
    }

    /// Polls a job until it stops running.
    async fn finished(&self, id: &str) -> JobState {
        for _ in 0..600 {
            let (status, text) =
                Self::send(self.request("GET", &format!("/api/backup/jobs/{id}"))).await;
            assert_eq!(status, StatusCode::OK, "{text}");
            let job: BackupJob = serde_json::from_str(&text).unwrap();
            if !matches!(job.state, JobState::Running { .. }) {
                return job.state;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the job never finished");
    }
}

/// A server's state over an in-memory keychain.
fn server_state() -> crate::config::ServerState {
    let state = Arc::new(
        AppState::builder()
            .secret_store(SecretStore::in_memory())
            .connections(bruhs_core::connections::Connections::in_memory())
            .build(),
    );
    let config =
        crate::config::Config::from_settings(crate::config::Settings { port: Some("0") }).unwrap();
    crate::config::ServerState {
        app: state,
        config: Arc::new(config),
        updates: bruhs_core::updates::UpdateChecker::new(bruhs_core::updates::BuildInfo::new(
            "", "", "unused",
        )),
    }
}

/// `app` on a loopback port: its base URL, its task and a client for it
/// that sends `owner` (this launch's owner token).
async fn serve(
    app: axum::Router,
    owner: reqwest::header::HeaderMap,
) -> (String, tokio::task::JoinHandle<()>, reqwest::Client) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let client = reqwest::Client::builder()
        .default_headers(owner)
        .no_proxy()
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap();
    (base, server, client)
}

pub(super) fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

pub(super) fn error(text: &str) -> String {
    json!({ "error": text }).to_string()
}

/// A random value no response or log line may hold.
pub(super) fn canary() -> String {
    format!("canary-{}", bruhs_models::Uuid::new_v4().simple())
}

/// `plain` in a container of `kind`, locked with [`PASSWORD`].
pub(super) fn container(kind: Kind, plain: &[u8]) -> Vec<u8> {
    let header = Header::new(kind, Kdf::Argon2id(KdfParams::FLOOR), [7; 23]);
    let key = Key::derive(&normalize_password(PASSWORD), &header).unwrap();
    let mut writer = Encryptor::new(Vec::new(), &header, &key).unwrap();
    std::io::Write::write_all(&mut writer, plain).unwrap();
    writer.finish().unwrap()
}

/// Every file of a full backup by its entry path, decrypted with
/// [`PASSWORD`].
fn entries(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    let password = normalize_password(PASSWORD);
    let mut decryptor =
        Decryptor::open(Cursor::new(file), Secret::Password(&password), Kind::Full).unwrap();
    let mut files = Vec::new();
    {
        let mut archive = tar::Archive::new(&mut decryptor);
        for entry in archive.entries().unwrap() {
            let mut entry = entry.unwrap();
            let path = String::from_utf8(entry.path_bytes().into_owned()).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            files.push((path, bytes));
        }
    }
    let mut rest = Vec::new();
    decryptor.read_to_end(&mut rest).unwrap();
    decryptor.finish().unwrap();
    files
}

#[tokio::test]
async fn pages_can_not_make_or_restore_backups() {
    let fixture = Fixture::new().await;
    for (method, path) in ROUTES {
        let (status, text) =
            Fixture::send(fixture.request(method, path).header("origin", OTHER_PAGE)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {text}");
        assert_eq!(text, error(OWNER_ONLY_BACKUP), "{method} {path}");

        let (status, text) = Fixture::send(fixture.request(method, path)).await;
        assert_ne!(status, StatusCode::FORBIDDEN, "{method} {path}: {text}");
        let (status, text) = Fixture::send(
            fixture
                .request(method, path)
                .header("origin", &fixture.base),
        )
        .await;
        assert_ne!(status, StatusCode::FORBIDDEN, "{method} {path}: {text}");
    }
}

/// Where backup doesn't run (D27), every route still answers, owner
/// only: 503 with the fixed copy.
#[tokio::test]
async fn elsewhere_every_route_answers_unsupported_platform() {
    let state = server_state();
    let owner = state.config.access.owner_headers();
    let app = axum::Router::new()
        .merge(crate::routes::backup_unsupported::router())
        .with_state(state);
    let (base, server, client) = serve(app, owner).await;
    for (method, path) in ROUTES {
        let request = || {
            client.request(
                Method::from_bytes(method.as_bytes()).unwrap(),
                format!("{base}{path}"),
            )
        };
        let (status, text) = Fixture::send(request()).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {path}");
        assert_eq!(text, error(UNSUPPORTED_PLATFORM), "{method} {path}");
        let (status, text) = Fixture::send(request().header("origin", OTHER_PAGE)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {text}");
        assert_eq!(text, error(OWNER_ONLY_BACKUP), "{method} {path}");
    }
    server.abort();
}

#[tokio::test]
async fn a_backup_is_saved_where_the_desktop_asked() {
    let fixture = Fixture::new().await;
    let destination = fixture.destination();
    let (status, text) = fixture
        .create(&json!({
            "password": PASSWORD,
            "app": "desktop",
            "destination": destination,
        }))
        .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let job: BackupJob = serde_json::from_str(&text).unwrap();
    let JobState::Created { file } = fixture.finished(&job.id).await else {
        panic!("the backup wasn't made");
    };
    assert_eq!(
        file.path.map(PathBuf::from),
        Some(std::fs::canonicalize(&destination).unwrap())
    );
    let bytes = std::fs::read(&destination).unwrap();
    assert_eq!(u64::try_from(bytes.len()).unwrap(), file.bytes);
    let files = entries(&bytes);
    let note = files
        .iter()
        .find(|(path, _)| path == "core/notes/note.txt")
        .unwrap();
    assert_eq!(note.1, b"today");

    // A finished job can be dropped; an unknown one is gone.
    let (status, _) =
        Fixture::send(fixture.request("DELETE", &format!("/api/backup/jobs/{}", job.id))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let unknown = format!("/api/backup/jobs/{}", fixture.host.random_id());
    assert_eq!(
        Fixture::send(fixture.request("DELETE", &unknown)).await,
        (StatusCode::NOT_FOUND, error(GONE))
    );
}

#[tokio::test]
async fn bodies_never_echo() {
    let (logs, _capturing) = capture_process_logs();
    let fixture = Fixture::new().await;
    let secret = canary();

    let destination = fixture.destination();
    let (status, text) = fixture
        .create(&json!({
            "password": secret,
            "app": "desktop",
            "destination": destination,
            "surprise": 1,
        }))
        .await;
    assert_eq!(
        (status, text),
        (StatusCode::BAD_REQUEST, error(INVALID_REQUEST))
    );
    let (status, text) = Fixture::send(
        fixture
            .request("POST", "/api/backup")
            .header("content-type", "application/json")
            .body(format!("{{\"password\": \"{secret}\", \"app\": ")),
    )
    .await;
    assert_eq!(
        (status, text),
        (StatusCode::BAD_REQUEST, error(INVALID_REQUEST))
    );
    let (status, text) = fixture
        .create(&json!({ "password": secret, "app": "mobile", "destination": destination }))
        .await;
    assert_eq!(
        (status, text),
        (StatusCode::BAD_REQUEST, error(INVALID_REQUEST))
    );
    let (status, text) = fixture
        .create(&json!({ "password": "short", "app": "desktop", "destination": destination }))
        .await;
    assert_eq!(
        (status, text),
        (StatusCode::BAD_REQUEST, error(PASSWORD_SHORT))
    );
    // A request with no destination.
    let (status, text) = fixture
        .create(&json!({ "password": secret, "app": "desktop" }))
        .await;
    assert_eq!(
        (status, text),
        (StatusCode::BAD_REQUEST, error(INVALID_REQUEST))
    );

    // The restore side: opening with the canary, as a body that isn't a
    // request, and as one whose password opens nothing.
    for body in [
        json!({ "source": { "type": "path", "path": "/x" }, "password": secret, "x": 1 }),
        json!({ "source": { "type": "elsewhere" }, "password": secret }),
    ] {
        let (status, text) =
            Fixture::send(fixture.request("POST", "/api/backup/restore").json(&body)).await;
        assert_eq!(
            (status, text),
            (StatusCode::BAD_REQUEST, error(INVALID_REQUEST))
        );
    }
    let (status, text) = Fixture::send(
        fixture
            .request("POST", "/api/backup/restore")
            .header("content-type", "application/json")
            .body(format!("{{\"password\": \"{secret}\", \"source\": ")),
    )
    .await;
    assert_eq!(
        (status, text),
        (StatusCode::BAD_REQUEST, error(INVALID_REQUEST))
    );
    let (status, text) =
        Fixture::send(fixture.request("POST", "/api/backup/restore").json(&json!({
            "source": { "type": "path", "path": format!("/nowhere/{secret}") },
            "password": secret,
        })))
        .await;
    assert_eq!(
        (status, text),
        (StatusCode::NOT_FOUND, error(SOURCE_MISSING))
    );
    let (status, text) = Fixture::send(fixture.request("POST", "/api/backup/restore/apply").json(
        &json!({
            "source": { "type": "staged", "id": fixture.host.random_id() },
            "replace": true,
            "password": secret,
        }),
    ))
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!text.contains(&secret), "{text}");
    let locked = fixture.roots.home.join("locked.bruhsbak");
    write(&locked, &container(Kind::Full, b"not a tar"));
    let (status, text) = Fixture::send(
        fixture
            .request("POST", "/api/backup/restore")
            .json(&json!({ "source": { "type": "path", "path": locked }, "password": secret })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(!text.contains(&secret), "{text}");
    let opening: BackupJob = serde_json::from_str(&text).unwrap();
    assert_eq!(
        fixture.finished(&opening.id).await,
        JobState::Failed {
            message: WRONG_PASSWORD.into()
        }
    );
    let (_, text) =
        Fixture::send(fixture.request("GET", &format!("/api/backup/jobs/{}", opening.id))).await;
    assert!(!text.contains(&secret), "{text}");

    // The server logs route templates, never a request's own path, so
    // the capture is known to hold requests when the job route's template
    // is in it after one more read of an unknown job.
    let marker = format!("/api/backup/jobs/{}", fixture.host.random_id());
    let (status, _) = Fixture::send(fixture.request("GET", &marker)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let logged = logs.text();
    assert!(
        logged.contains("/api/backup/jobs/{id}") && !logged.contains(&marker),
        "the capture missed the requests"
    );

    // A backup made with the canary as its password: nothing it answers
    // holds it.
    let mut answers = Vec::new();
    let (status, text) = fixture
        .create(&json!({ "password": secret, "app": "desktop", "destination": destination }))
        .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let job: BackupJob = serde_json::from_str(&text).unwrap();
    answers.push(text);
    loop {
        let (status, text) =
            Fixture::send(fixture.request("GET", &format!("/api/backup/jobs/{}", job.id))).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let state: BackupJob = serde_json::from_str(&text).unwrap();
        answers.push(text);
        if !matches!(state.state, JobState::Running { .. }) {
            assert!(matches!(state.state, JobState::Created { .. }), "{state:?}");
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    answers.push(Fixture::send(fixture.request("GET", "/api/backup")).await.1);
    for answer in &answers {
        assert!(
            !answer.contains(&secret),
            "an answer holds the password: {answer}"
        );
    }

    assert!(
        !logs.text().contains(&secret),
        "the log holds the password: {}",
        logs.text()
    );
}

#[tokio::test]
async fn a_desktop_destination_is_checked_before_the_job() {
    let fixture = Fixture::new().await;
    let inside = fixture.roots.core.join("mine.bruhsbak");
    let (status, text) = fixture
        .create(&json!({
            "password": PASSWORD,
            "app": "desktop",
            "destination": inside.to_str().unwrap(),
        }))
        .await;
    assert_eq!(
        (status, text),
        (StatusCode::BAD_REQUEST, error(DESTINATION_INSIDE))
    );
    let (_, text) = Fixture::send(fixture.request("GET", "/api/backup")).await;
    let overview: BackupOverview = serde_json::from_str(&text).unwrap();
    assert!(overview.job.is_none(), "no job started");

    let outside: PathBuf = fixture.roots.home.join("mine");
    let (status, text) = fixture
        .create(&json!({
            "password": PASSWORD,
            "app": "desktop",
            "destination": outside.to_str().unwrap(),
        }))
        .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let job: BackupJob = serde_json::from_str(&text).unwrap();
    let JobState::Created { file } = fixture.finished(&job.id).await else {
        panic!("the backup wasn't made");
    };
    let saved = fixture.roots.home.join("mine.bruhsbak");
    assert!(saved.is_file());
    assert_eq!(
        file.path.map(PathBuf::from),
        Some(std::fs::canonicalize(saved).unwrap())
    );
}

#[tokio::test]
async fn ids_are_checked() {
    let fixture = Fixture::new().await;
    let upper = "0123456789ABCDEF0123456789ABCDEF";
    let short = "0123456789abcdef0123456789abcde";
    for method in ["GET", "DELETE"] {
        for id in ["..%2Fx", upper, short] {
            let path = format!("/api/backup/jobs/{id}");
            let (status, text) = Fixture::send(fixture.request(method, &path)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {text}");
        }
    }
    let (status, _) = Fixture::send(fixture.request("GET", "/api/backup/jobs/../x")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_overview_names_sizes_and_overrides() {
    let outside = bruhs_os::temp::tempdir().unwrap();
    let db: OsString = outside.path().join("reactive.sqlite3").into();
    let fixture = Fixture::with_env(Arc::new(move |name| {
        (name == "BRUHS_REACTIVE_DB").then(|| db.clone())
    }))
    .await;
    write(&fixture.roots.core.join("audio/m1.wav"), &[1; 1234]);
    write(&fixture.roots.core.join("audio/m1.jsonl"), b"{}\n");

    let (status, text) = Fixture::send(fixture.request("GET", "/api/backup")).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let overview: BackupOverview = serde_json::from_str(&text).unwrap();
    assert!(overview.supported);
    assert_eq!(overview.outside_roots, ["BRUHS_REACTIVE_DB"]);
    assert_eq!(overview.sizes.audio_bytes, 1234, "media files only");
    assert!(
        overview.sizes.data_bytes >= 3 + 5,
        "the transcript and the note"
    );
    assert!(overview.job.is_none());
    assert!(overview.last.is_none());
}

#[test]
fn the_manifest_names_the_release_health_reports() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let axum::Json(health) = runtime.block_on(crate::routes::health::get_health());
    assert_eq!(super::app_version(), health.version);
}

#[tokio::test]
async fn start_sweeps_before_it_answers() {
    let directory = bruhs_os::temp::tempdir().unwrap();
    let tmp = directory.path().join("core/backups/tmp");
    write(&tmp.join("left.sqlite3"), b"snapshot");
    let roots = Roots {
        home: directory.path().to_path_buf(),
        core: directory.path().join("core"),
        desktop: directory.path().join("desktop"),
        config: directory.path().join("core"),
    };
    let host = BackupHost::new(roots, SecretStore::in_memory());
    let host = super::sweep_at_start(host, BackupHost::sweep, super::SWEEP_WAIT).await;
    assert!(!tmp.join("left.sqlite3").exists());
    assert!(host.hold_jobs().is_ok(), "jobs start once it is done");

    // A sweep that panics doesn't stop the server's start.
    write(&tmp.join("again.sqlite3"), b"snapshot");
    let host = super::sweep_at_start(
        host,
        |_| panic!("the sweep broke"),
        std::time::Duration::from_secs(10),
    )
    .await;
    assert!(tmp.join("again.sqlite3").exists());
    assert_eq!(host.roots().core, directory.path().join("core"));
    assert!(host.hold_jobs().is_ok(), "nor holds up jobs");
}

/// Final review C-M4: a sweep held up on the keychain doesn't hold up
/// serving; until it ends, no backup or restore starts.
#[tokio::test]
async fn a_slow_sweep_never_holds_up_the_start() {
    let directory = bruhs_os::temp::tempdir().unwrap();
    let roots = Roots {
        home: directory.path().to_path_buf(),
        core: directory.path().join("core"),
        desktop: directory.path().join("desktop"),
        config: directory.path().join("core"),
    };
    let host = BackupHost::new(roots, SecretStore::in_memory());
    let (release, released) = std::sync::mpsc::channel::<()>();
    let sweep = move |_: &BackupHost| {
        let _ = released.recv_timeout(std::time::Duration::from_secs(20));
    };
    let host = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        super::sweep_at_start(host, sweep, std::time::Duration::from_millis(200)),
    )
    .await
    .expect("the start serves while the sweep runs");
    assert!(host.hold_jobs().is_err(), "jobs wait for the sweep");
    release.send(()).unwrap();
    for _ in 0..200 {
        if host.hold_jobs().is_ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("jobs never started again after the sweep");
}
