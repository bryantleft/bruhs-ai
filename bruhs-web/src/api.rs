//! Typed client for the bruhs-server HTTP API. Every call returns
//! `Result<_, ApiError>`; the caller decides whether a failure is shown,
//! retried or degraded to an empty state. Request and response bodies come
//! from `bruhs_models::api` wherever the shared contract defines them.

use gloo_net::http::Method;
use serde::Deserialize;

pub use bruhs_models::api::{
    CaptureStartBody, CaptureStatus, CreateMeetingBody, StartOAuthResponse, StopMeetingBody,
};

mod agent_stream;
mod apps;
pub use apps::*;
pub mod backup;
mod database;
pub use database::*;
mod api_client;
pub use api_client::*;
mod http;
pub mod imports;
mod mail;
pub(crate) mod mail_compose;
pub use mail::{
    mail_attachment, mail_browse, mail_connection, mail_snapshot, mail_sync, mail_thread,
};
mod people_sync;
mod reactive;
mod vault;
pub use reactive::agent_runs;
pub use reactive::room_messages;
pub use reactive::{background_service, set_background_service};
pub use reactive::{computer_request, computer_state, screencast_url};
pub use reactive::{reactive_command, reactive_hook_token, reactive_snapshot, ReactiveHookToken};
pub use reactive::{weekly_report, weekly_report_command, weekly_reports};
pub use vault::*;

pub use agent_stream::{send_agent_message_streaming, StreamError};
pub use http::ApiError;
use http::{decode, found, send_json, send_request, url};
pub(crate) use http::{get_json, segment, send};
pub use people_sync::{get_people, person_versions};

/// An optional next-message prediction. Aborting drops the browser request.
pub async fn prompt_suggestion(
    request: &bruhs_models::logic::prompt_suggestion::SuggestionRequest,
    signal: &web_sys::AbortSignal,
) -> Result<bruhs_models::logic::prompt_suggestion::SuggestionReply, ApiError> {
    let request = gloo_net::http::Request::post(&url("/api/agent/prompt-suggestion"))
        .abort_signal(Some(signal))
        .json(request)?;
    decode(send_request(request).await?).await
}

/// One live meeting suggestion round. Aborting drops the browser request.
pub async fn meeting_suggestion_round(
    request: &bruhs_models::meeting_suggestions::MeetingSuggestionRequest,
    signal: &web_sys::AbortSignal,
) -> Result<bruhs_models::meeting_suggestions::MeetingSuggestionReply, ApiError> {
    let request = gloo_net::http::Request::post(&url("/api/agent/meeting-suggestions"))
        .abort_signal(Some(signal))
        .json(request)?;
    decode(send_request(request).await?).await
}

// The API origin is baked at build time. Override via env when building (e.g.
// `BRUHS_API_URL=https://api.bruhs.localhost trunk build`) to point the WASM
// bundle at portless named hosts; otherwise defaults to the local dev port.
// WASM has no runtime env, so this must be `option_env!`. The capture daemon
// is reached only through the server (`/api/capture/*`), which holds its token.
pub const BASE_URL: &str = match option_env!("BRUHS_API_URL") {
    Some(u) => u,
    None => "http://127.0.0.1:3001",
};

/// Private endpoint; this body must never go through the chat/steer APIs.
pub async fn submit_secret(
    body: &bruhs_models::secrets::SecretSubmission,
) -> Result<bool, ApiError> {
    #[derive(Deserialize)]
    struct Resolution {
        resolved: bool,
    }
    let result: Resolution = send_json(Method::POST, "/api/agent/secret", Some(body)).await?;
    Ok(result.resolved)
}

/// The app's answer to a `thread_request` stream event.
pub async fn submit_thread_reply(
    body: &bruhs_models::thread_link::ThreadReplySubmission,
) -> Result<(), ApiError> {
    let _: serde_json::Value =
        send_json(Method::POST, "/api/agent/thread-reply", Some(body)).await?;
    Ok(())
}
/// Bind an MCP workspace session to this tab's live stream
/// (`bruhs_models::workspace_bridge::relay`). The reply never holds the token.
pub async fn enable_workspace_session(
    body: &bruhs_models::workspace_bridge::relay::EnableSession,
) -> Result<bruhs_models::workspace_bridge::relay::SessionEnabled, ApiError> {
    send_json(
        Method::POST,
        bruhs_models::workspace_bridge::relay::SESSION_PATH,
        Some(body),
    )
    .await
}

/// End this tab's MCP workspace session. Ending one that already ended succeeds.
pub async fn disable_workspace_session(
    body: &bruhs_models::workspace_bridge::relay::DisableSession,
) -> Result<(), ApiError> {
    let _: serde_json::Value = send_json(
        Method::DELETE,
        bruhs_models::workspace_bridge::relay::SESSION_PATH,
        Some(body),
    )
    .await?;
    Ok(())
}

/// This tab's answer to one relayed MCP workspace request.
pub async fn reply_workspace_request(
    body: &bruhs_models::workspace_bridge::relay::RelayReply,
) -> Result<(), ApiError> {
    let _: serde_json::Value = send_json(
        Method::POST,
        bruhs_models::workspace_bridge::relay::REPLY_PATH,
        Some(body),
    )
    .await?;
    Ok(())
}

pub async fn whiteboard_source_fingerprint(project: &str, path: &str) -> Result<String, ApiError> {
    #[derive(Deserialize)]
    struct Fingerprint {
        sha256: String,
    }
    let value: Fingerprint = send_json(
        Method::POST,
        "/api/whiteboards/source-fingerprint",
        Some(&serde_json::json!({"project_path":project,"path":path})),
    )
    .await?;
    Ok(value.sha256)
}

pub async fn service_connection(
    provider: bruhs_models::connections::ServiceProvider,
) -> Result<bruhs_models::connections::ServiceConnection, ApiError> {
    get_json(&format!("/api/connections/{}", provider.id())).await
}

/// Token spend, model/project totals, daily history, and cached rate limits.
pub async fn usage_snapshot() -> Result<bruhs_models::agent_extensions::UsageSnapshot, ApiError> {
    get_json("/api/agent-extensions/usage").await
}

/// Load one source of the filtered Cost and Tokens dashboard.
pub async fn usage_dashboard_history(
    request: &bruhs_models::agent_extensions::UsageDashboardRequest,
    linked: bool,
) -> Result<bruhs_models::agent_extensions::UsageDashboardReport, ApiError> {
    let path = if linked {
        "/api/agent-extensions/usage/history/linked"
    } else {
        "/api/agent-extensions/usage/history"
    };
    send_json(Method::POST, path, Some(request)).await
}

/// Force a fresh provider usage/quota read and return the updated snapshot.
pub async fn refresh_usage() -> Result<bruhs_models::agent_extensions::UsageSnapshot, ApiError> {
    send_json(
        Method::POST,
        "/api/agent-extensions/usage/refresh",
        None::<&()>,
    )
    .await
}

/// Live quota pools across this computer, configured usage hubs, and linked environments.
pub async fn usage_pools(
    environment: Option<&str>,
    provider: Option<&str>,
) -> Result<bruhs_models::agent_extensions::UsageLimitSnapshot, ApiError> {
    let mut query = Vec::new();
    if let Some(env) = environment.filter(|value| !value.is_empty()) {
        query.push(format!("environment={}", segment(env)));
    }
    if let Some(prov) = provider.filter(|value| !value.is_empty()) {
        query.push(format!("provider={}", segment(prov)));
    }
    let path = if query.is_empty() {
        "/api/agent-extensions/usage/pools".to_string()
    } else {
        format!("/api/agent-extensions/usage/pools?{}", query.join("&"))
    };
    get_json(&path).await
}

/// Redeem a confirmed reset credit on a usage hub pool account.
pub async fn redeem_usage_credit(handle: bruhs_models::Uuid) -> Result<String, ApiError> {
    send_json(
        Method::POST,
        &format!("/api/agent-extensions/usage/pools/reset/{handle}"),
        Some(&()),
    )
    .await
}

/// Custom & built-in per-model pricing rates and aliases.
pub async fn usage_model_prices() -> Result<
    std::collections::BTreeMap<String, bruhs_models::agent_extensions::UsageModelPricing>,
    ApiError,
> {
    get_json("/api/agent-extensions/usage/model-prices").await
}

/// Save a single model's pricing override or alias.
pub async fn save_usage_model_pricing(
    change: &bruhs_models::agent_extensions::UsageModelPricingChange,
) -> Result<bruhs_models::agent_extensions::UsageModelPricing, ApiError> {
    send_json(
        Method::POST,
        "/api/agent-extensions/usage/model-pricing",
        Some(change),
    )
    .await
}

/// Public access grant returned by `/api/coordination/access`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WebAccessGrant {
    pub id: String,
    pub scope: serde_json::Value,
    #[serde(default)]
    pub provider_updates: bool,
    #[serde(default)]
    pub start_project_threads: bool,
    #[serde(default)]
    pub approve_project_threads: bool,
    #[serde(default)]
    pub share_project_threads: bool,
    pub expires_at: bruhs_models::EpochMs,
}

impl WebAccessGrant {
    /// Human-readable scope badge label for an access grant.
    pub fn scope_label(&self) -> &'static str {
        let kind = self
            .scope
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .or_else(|| self.scope.as_str())
            .unwrap_or("projects");
        match kind {
            "owner" => "Owner",
            "keybindings" => "Keybindings",
            "project_names" => "Project names",
            "project_usage" => "Usage limits",
            "project_usage_history" => "Usage & history",
            "project_schedules" => "Schedules",
            _ => "Guest read-only",
        }
    }
}

/// One-time token + grant metadata returned when issuing an access link.
#[derive(Clone, Debug, Deserialize)]
pub struct WebIssuedAccess {
    pub grant: WebAccessGrant,
    pub token: String,
}

pub async fn access_grants() -> Result<Vec<WebAccessGrant>, ApiError> {
    get_json("/api/coordination/access").await
}

pub async fn issue_guest_access(lifetime_seconds: u32) -> Result<WebIssuedAccess, ApiError> {
    send_json(
        Method::POST,
        "/api/coordination/access",
        Some(&serde_json::json!({
            "scope": { "kind": "projects" },
            "lifetime_seconds": lifetime_seconds,
        })),
    )
    .await
}

pub async fn revoke_access_grant(id: &str) -> Result<(), ApiError> {
    let _ = send(
        Method::DELETE,
        &format!("/api/coordination/access/{}", segment(id)),
        None::<&()>,
    )
    .await?;
    Ok(())
}

/// Durable device policy, Simlock remote hosts, and active device leases.
pub async fn simlock_snapshot(
) -> Result<bruhs_models::environment_parity::SimlockPoolSnapshot, ApiError> {
    get_json("/api/local-tools/devices/simlock").await
}

pub async fn simlock_set_policy(
    policy: bruhs_models::environment_parity::DeviceAccessPolicy,
) -> Result<bruhs_models::environment_parity::SimlockPoolSnapshot, ApiError> {
    send_json(
        Method::PUT,
        "/api/local-tools/devices/policy",
        Some(&bruhs_models::environment_parity::DevicePolicyUpdate { policy }),
    )
    .await
}

pub async fn simlock_upsert_host(
    spec: &bruhs_models::environment_parity::SimlockHostSpec,
) -> Result<bruhs_models::environment_parity::SimlockPoolSnapshot, ApiError> {
    send_json(
        Method::POST,
        "/api/local-tools/devices/simlock/hosts",
        Some(spec),
    )
    .await
}

pub async fn simlock_remove_host(
    id: bruhs_models::Uuid,
) -> Result<bruhs_models::environment_parity::SimlockPoolSnapshot, ApiError> {
    send_json(
        Method::DELETE,
        &format!("/api/local-tools/devices/simlock/hosts/{id}"),
        None::<&()>,
    )
    .await
}

pub async fn simlock_probe_host(
    id: bruhs_models::Uuid,
) -> Result<bruhs_models::environment_parity::SimlockProbeResult, ApiError> {
    send_json(
        Method::POST,
        &format!("/api/local-tools/devices/simlock/hosts/{id}/probe"),
        None::<&()>,
    )
    .await
}

pub async fn simlock_release_lease(id: bruhs_models::Uuid) -> Result<(), ApiError> {
    let _: serde_json::Value = send_json(
        Method::DELETE,
        &format!("/api/local-tools/devices/simlock/leases/{id}"),
        None::<&()>,
    )
    .await?;
    Ok(())
}

/// Managed cloud relay preferences and held offline webhook mailbox.
pub async fn relay_snapshot() -> Result<bruhs_models::environment_parity::RelaySnapshot, ApiError> {
    get_json("/api/local-tools/relay").await
}

pub async fn relay_update(
    config: &bruhs_models::environment_parity::RelayConfig,
) -> Result<bruhs_models::environment_parity::RelaySnapshot, ApiError> {
    send_json(Method::PUT, "/api/local-tools/relay", Some(config)).await
}

pub async fn relay_flush_webhooks(
) -> Result<bruhs_models::environment_parity::FlushWebhooksResponse, ApiError> {
    send_json(
        Method::POST,
        "/api/local-tools/relay/webhooks/flush",
        None::<&()>,
    )
    .await
}

/// Windows Subsystem for Linux (WSL) backend status and lifecycle controls.
pub async fn wsl_status() -> Result<bruhs_models::environment_parity::WslBackendStatus, ApiError> {
    get_json("/api/local-tools/wsl").await
}

pub async fn wsl_update_config(
    config: &bruhs_models::environment_parity::WslBackendConfig,
) -> Result<bruhs_models::environment_parity::WslBackendStatus, ApiError> {
    send_json(Method::PUT, "/api/local-tools/wsl", Some(config)).await
}

pub async fn wsl_control(
    action: bruhs_models::environment_parity::WslAction,
    distro: Option<String>,
) -> Result<bruhs_models::environment_parity::WslBackendStatus, ApiError> {
    send_json(
        Method::POST,
        "/api/local-tools/wsl/control",
        Some(&serde_json::json!({ "action": action, "distro": distro })),
    )
    .await
}
pub async fn connect_service(
    provider: bruhs_models::connections::ServiceProvider,
    login: &bruhs_models::connections::ConnectionLogin,
) -> Result<bruhs_models::connections::ConnectionStart, ApiError> {
    send_json(
        Method::POST,
        &format!("/api/connections/{}/start", provider.id()),
        Some(login),
    )
    .await
}
pub async fn connection_attempt(
    id: &str,
) -> Result<bruhs_models::connections::ConnectionAttempt, ApiError> {
    get_json(&format!("/api/connections/attempts/{}", segment(id))).await
}
pub async fn cancel_connection(id: &str) -> Result<(), ApiError> {
    send(
        Method::DELETE,
        &format!("/api/connections/attempts/{}", segment(id)),
        NO_BODY,
    )
    .await
    .map(drop)
}
pub async fn disconnect_service(
    provider: bruhs_models::connections::ServiceProvider,
) -> Result<(), ApiError> {
    send(
        Method::DELETE,
        &format!("/api/connections/{}", provider.id()),
        NO_BODY,
    )
    .await
    .map(drop)
}

/// A body-less request (`None` with a concrete body type).
const NO_BODY: Option<&()> = None;

// ── Files, directories and editors ──────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    #[serde(default, alias = "isDirectory")]
    pub is_dir: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct FilesResponse {
    #[serde(default)]
    files: Vec<FileEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DirEntry {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListDirResponse {
    pub current: String,
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub dirs: Vec<DirEntry>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct LocalServer {
    pub port: u16,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub pid: u32,
}

#[derive(Debug, Clone, Deserialize)]
struct LocalServersResponse {
    #[serde(default)]
    servers: Vec<LocalServer>,
}

/// Open `path` (optionally at `line`) in the editor `editor`; the editor's
/// display label on success.
pub async fn open_in_editor(
    path: &str,
    editor: &str,
    line: Option<u32>,
) -> Result<String, ApiError> {
    #[derive(Deserialize)]
    struct Opened {
        editor: String,
    }
    let body = serde_json::json!({ "path": path, "editor": editor, "line": line });
    let opened: Opened = send_json(Method::POST, "/api/open-in-editor", Some(&body)).await?;
    Ok(opened.editor)
}

/// Open the system terminal at `path`, or at home without one, on the
/// machine bruhs-server runs on.
pub async fn open_in_terminal(path: Option<&str>) -> Result<(), ApiError> {
    let body = serde_json::json!({ "path": path });
    send(Method::POST, "/api/open-in-terminal", Some(&body))
        .await
        .map(drop)
}

/// Local TCP listeners the Preview surface can offer.
pub async fn list_local_servers() -> Result<Vec<LocalServer>, ApiError> {
    let reply: LocalServersResponse = get_json("/api/preview/servers").await?;
    Ok(reply.servers)
}

/// Browse directories under `path` (or $HOME if `None`).
pub async fn list_dir(path: Option<&str>) -> Result<ListDirResponse, ApiError> {
    let body = serde_json::json!({ "path": path });
    send_json(Method::POST, "/api/agent/list-dir", Some(&body)).await
}

pub async fn create_project_folder(path: &str) -> Result<DirEntry, ApiError> {
    let body = serde_json::json!({ "path": path });
    send_json(Method::POST, "/api/agent/project-folder", Some(&body)).await
}

/// Files and folders in `project_path` matching `query`.
pub async fn list_files(
    query: &str,
    project_path: Option<&str>,
) -> Result<Vec<FileEntry>, ApiError> {
    let body = files_request(query, project_path);
    let reply: FilesResponse = send_json(Method::POST, "/api/agent/files", Some(&body)).await?;
    Ok(reply.files)
}

/// `POST /api/agent/files` body. A chat without a project omits `path`, so
/// the server searches the home directory rather than its own working
/// directory.
fn files_request(query: &str, project_path: Option<&str>) -> serde_json::Value {
    match project_path {
        Some(path) => serde_json::json!({ "path": path, "query": query }),
        None => serde_json::json!({ "query": query }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PullHit {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: String,
}

#[derive(Debug, Clone, Deserialize)]
struct PullsResponse {
    #[serde(default)]
    pulls: Vec<PullHit>,
    #[serde(default)]
    error: Option<String>,
}

pub async fn project_icon(path: String) -> Result<Option<String>, ApiError> {
    let body = bruhs_models::ProjectIconRequest { path };
    let response: bruhs_models::ProjectIconResponse =
        send_json(Method::POST, bruhs_models::PROJECT_ICON_PATH, Some(&body)).await?;
    Ok(response.icon)
}

/// One directory of the Files surface. `dir` is relative to `path` and empty
/// at the project root.
pub async fn list_children(path: &str, dir: &str) -> Result<Vec<FileEntry>, ApiError> {
    let body = serde_json::json!({ "path": path, "dir": dir });
    let reply: FilesResponse =
        send_json(Method::POST, "/api/agent/files/children", Some(&body)).await?;
    Ok(reply.files)
}

#[derive(Debug, Clone, Deserialize)]
pub struct BranchPullLookup {
    pub signed_in: bool,
    #[serde(default)]
    pub pull: Option<PullHit>,
    #[serde(default)]
    pub error: Option<String>,
}

/// The GitHub pull request for `branch` in the project at `path`.
/// `signed_in` is false when `gh` is missing or signed out.
pub async fn branch_pull(path: &str, branch: &str) -> Result<BranchPullLookup, ApiError> {
    let body = serde_json::json!({ "path": path, "branch": branch });
    send_json(Method::POST, "/api/agent/branch-pull", Some(&body)).await
}

/// Pull requests in the project at `project_path`. `error` is set when `gh`
/// is missing or the chat has no project. The list is empty in that case.
pub async fn list_pulls(
    query: &str,
    project_path: Option<&str>,
) -> Result<(Vec<PullHit>, Option<String>), ApiError> {
    let body = files_request(query, project_path);
    let reply: PullsResponse = send_json(Method::POST, "/api/agent/pulls", Some(&body)).await?;
    Ok((reply.pulls, reply.error))
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SkillHit {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Deserialize)]
struct SkillsResponse {
    #[serde(default)]
    skills: Vec<SkillHit>,
    #[serde(default)]
    error: Option<String>,
}

/// Skills for `provider` (`"claude"` or `"codex"`). A chat without a project
/// still lists skills from the home directory.
pub async fn list_skills(
    query: &str,
    project_path: Option<&str>,
    provider: &str,
) -> Result<(Vec<SkillHit>, Option<String>), ApiError> {
    let mut body = files_request(query, project_path);
    if let Some(map) = body.as_object_mut() {
        map.insert("provider".to_string(), serde_json::json!(provider));
    }
    let reply: SkillsResponse = send_json(Method::POST, "/api/agent/skills", Some(&body)).await?;
    Ok((reply.skills, reply.error))
}

/// One file the viewer fetched. Media keeps `bytes`. Text and HTML keep `text`.
#[derive(Clone, Debug)]
pub struct OpenedPreview {
    pub name: String,
    pub path: String,
    pub kind: bruhs_models::logic::attachments::FileKind,
    pub mime: String,
    pub truncated: bool,
    pub text: Option<String>,
    pub bytes: Option<Vec<u8>>,
}

/// `POST /api/agent/uploads`. The body is the file bytes.
pub async fn upload_attachment(
    name: &str,
    bytes: &[u8],
) -> Result<bruhs_models::logic::attachments::UploadedFile, ApiError> {
    let route = format!("/api/agent/uploads?name={}", segment(name));
    upload_bytes(&route, bytes).await
}

fn question_file_route(upload: &bruhs_models::api::QuestionUpload) -> String {
    format!(
        "/api/agent/question-files?thread_id={}&request_id={}&question={}&upload_id={}&name={}",
        segment(upload.thread_id.as_str()),
        segment(&upload.request_id),
        upload.question,
        upload.upload_id,
        segment(&upload.name)
    )
}

pub async fn upload_question_file(
    upload: &bruhs_models::api::QuestionUpload,
    bytes: &[u8],
) -> Result<bruhs_models::logic::attachments::UploadedFile, ApiError> {
    upload_bytes(&question_file_route(upload), bytes).await
}

pub async fn remove_question_file(
    upload: &bruhs_models::api::QuestionUpload,
) -> Result<(), ApiError> {
    let request = gloo_net::http::RequestBuilder::new(&url(&question_file_route(upload)))
        .method(Method::DELETE)
        .build()?;
    send_request(request).await.map(|_| ())
}

pub(crate) async fn retire_question_files(
    request: &bruhs_models::logic::attachments::RetireQuestionFiles,
) -> Result<(), ApiError> {
    send(
        Method::POST,
        bruhs_models::logic::attachments::RETIRE_QUESTION_FILES_PATH,
        Some(request),
    )
    .await
    .map(|_| ())
}

async fn upload_bytes(
    route: &str,
    bytes: &[u8],
) -> Result<bruhs_models::logic::attachments::UploadedFile, ApiError> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let props = web_sys::BlobPropertyBag::new();
    props.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &props)
        .map_err(|_| ApiError::Network("the browser could not package that file".into()))?;
    let request = gloo_net::http::RequestBuilder::new(&url(route))
        .method(Method::POST)
        .header("Content-Type", "application/octet-stream")
        .body(blob)?;
    decode(send_request(request).await?).await
}

/// `GET /api/agent/uploads/open`. A relative `path` needs `project`.
pub async fn open_attachment(path: &str, project: Option<&str>) -> Result<OpenedPreview, ApiError> {
    use bruhs_models::logic::attachments::{kind_for_name, upload_label, FileKind, OpenedText};

    let mut route = format!("/api/agent/uploads/open?path={}", segment(path));
    if let Some(project) = project.filter(|project| !project.is_empty()) {
        route.push_str("&project=");
        route.push_str(&segment(project));
    }
    let request = gloo_net::http::RequestBuilder::new(&url(&route))
        .method(Method::GET)
        .build()?;
    let response = send_request(request).await?;
    let content_type = response.headers().get("content-type").unwrap_or_default();
    if content_type.contains("application/json") {
        let opened: OpenedText = decode(response).await?;
        let text = if matches!(opened.kind, FileKind::Text | FileKind::Html) {
            Some(opened.text)
        } else {
            None
        };
        return Ok(OpenedPreview {
            name: opened.name,
            path: opened.path,
            kind: opened.kind,
            mime: opened.mime,
            truncated: opened.truncated,
            text,
            bytes: None,
        });
    }
    let mime = content_type
        .split(';')
        .next()
        .unwrap_or("application/octet-stream")
        .trim()
        .to_string();
    let bytes = response.binary().await?;
    Ok(OpenedPreview {
        name: upload_label(path),
        path: path.to_string(),
        kind: kind_for_name(path),
        mime,
        truncated: false,
        text: None,
        bytes: Some(bytes),
    })
}

// ── Terminal sessions ───────────────────────────────────────────────────────

/// Server-side terminal session metadata (`bruhs_core::terminal::TerminalInfo`).
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct TerminalSessionInfo {
    pub id: String,
    #[serde(default)]
    pub cwd: Option<String>,
    pub title: String,
    #[serde(default)]
    pub project_name: Option<String>,
}

#[derive(serde::Deserialize)]
struct TerminalSessionsResponse {
    sessions: Vec<TerminalSessionInfo>,
}

/// Live terminal sessions.
pub async fn list_terminal_sessions() -> Result<Vec<TerminalSessionInfo>, ApiError> {
    let reply: TerminalSessionsResponse = get_json("/api/terminal/sessions").await?;
    Ok(reply.sessions)
}

/// Spawn a login shell on the server. `cwd` of `None` means the home directory.
pub async fn create_terminal_session(
    cwd: Option<&str>,
    project_name: Option<&str>,
    cols: u32,
    rows: u32,
    setup_provider: Option<bruhs_models::agent::AgentProvider>,
    setup_sign_in: bool,
) -> Result<TerminalSessionInfo, ApiError> {
    let body = serde_json::json!({
        "cwd": cwd,
        "project_name": project_name,
        "cols": cols,
        "rows": rows,
        "setup_provider": setup_provider,
        "setup_sign_in": setup_sign_in,
    });
    send_json(Method::POST, "/api/terminal/sessions", Some(&body)).await
}

/// Kill a server-side terminal session. A 404 means it was already gone.
pub async fn delete_terminal_session(id: &str) -> Result<(), ApiError> {
    let route = format!("/api/terminal/sessions/{}", segment(id));
    send(Method::DELETE, &route, NO_BODY).await.map(drop)
}

// ── Git ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize, Default)]
pub struct BranchesResponse {
    #[serde(default)]
    pub branches: Vec<String>,
    #[serde(default)]
    pub current: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GitDiffResponse {
    #[serde(default)]
    pub diff: String,
    #[serde(default)]
    pub truncated: bool,
}

pub async fn list_git_branches(path: &str) -> Result<BranchesResponse, ApiError> {
    let body = serde_json::json!({ "path": path });
    send_json(Method::POST, "/api/agent/git-branches", Some(&body)).await
}

/// Branch / ahead-behind / dirty files for the project working tree.
pub async fn git_status(path: &str) -> Result<crate::state::GitStatus, ApiError> {
    let body = serde_json::json!({ "path": path });
    send_json(Method::POST, "/api/agent/git-status", Some(&body)).await
}

pub async fn prompt_repository_matches(path: &str, repository: &str) -> Result<bool, ApiError> {
    let body = serde_json::json!({"path": path, "repository": repository});
    send_json(Method::POST, "/api/agent/prompt-repository", Some(&body)).await
}

pub async fn prompt_share_repository(path: &str) -> Result<Option<String>, ApiError> {
    let body = serde_json::json!({"path": path});
    send_json(
        Method::POST,
        "/api/agent/prompt-share-repository",
        Some(&body),
    )
    .await
}

pub async fn clone_prompt_repository(
    path: &str,
    repository: &str,
    clone_id: bruhs_models::Uuid,
) -> Result<crate::state::ActiveProject, ApiError> {
    let body = serde_json::json!({"path": path, "repository": repository, "clone_id": clone_id});
    send_json(Method::POST, "/api/agent/prompt-clone", Some(&body)).await
}

pub async fn checkout_prompt_pull(
    path: &str,
    pull: &str,
    checkout_id: bruhs_models::Uuid,
) -> Result<WorktreeCreated, ApiError> {
    let body = serde_json::json!({"path": path, "pull": pull, "checkout_id": checkout_id});
    send_json(Method::POST, "/api/agent/prompt-pull-checkout", Some(&body)).await
}

pub async fn prompt_writer_models(
    path: Option<&str>,
) -> Result<bruhs_models::delivery::writer_catalog::WriterCatalog, ApiError> {
    let route = "/api/delivery/writer-models";
    let route = path.map_or_else(
        || route.to_owned(),
        |path| format!("{route}?path={}", http::segment(path)),
    );
    http::get_json(&route).await
}

/// Unified diff of the working tree against HEAD (plus untracked files).
pub async fn git_diff(path: &str) -> Result<GitDiffResponse, ApiError> {
    let body = serde_json::json!({ "path": path });
    send_json(Method::POST, "/api/agent/git-diff", Some(&body)).await
}

/// Passively inspect a project folder for untrusted repository configs.
pub async fn workspace_trust_status(
    path: &str,
) -> Result<bruhs_models::workspace_trust::WorkspaceTrustStatus, ApiError> {
    let body = bruhs_models::workspace_trust::WorkspaceTrustQuery {
        path: path.to_string(),
    };
    send_json(
        Method::POST,
        bruhs_models::workspace_trust::PATH,
        Some(&body),
    )
    .await
}

/// Mark a project folder trusted or untrusted on this host.
pub async fn set_workspace_trust(
    path: &str,
    trusted: bool,
) -> Result<bruhs_models::workspace_trust::WorkspaceTrustStatus, ApiError> {
    let body = bruhs_models::workspace_trust::WorkspaceTrustUpdate {
        path: path.to_string(),
        trusted,
    };
    send_json(
        Method::PUT,
        bruhs_models::workspace_trust::PATH,
        Some(&body),
    )
    .await
}

/// List the workspace trust entries saved on this host.
pub async fn list_trusted_folders() -> Result<Vec<String>, ApiError> {
    get_json(bruhs_models::workspace_trust::PATH).await
}

/// Revoke a saved workspace trust entry and return the remaining list.
pub async fn revoke_trusted_folder(path: String) -> Result<Vec<String>, ApiError> {
    let body = bruhs_models::workspace_trust::WorkspaceTrustQuery { path };
    send_json(
        Method::DELETE,
        bruhs_models::workspace_trust::PATH,
        Some(&body),
    )
    .await
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorktreeCreated {
    pub path: String,
    pub branch: String,
}

/// Create a `bruhs/` worktree of `path` from `base`. The checkout stays put.
pub async fn create_worktree(
    path: &str,
    base: &str,
    branch: &str,
) -> Result<WorktreeCreated, ApiError> {
    let body = serde_json::json!({ "path": path, "base": base, "branch": branch });
    send_json(Method::POST, "/api/agent/worktree", Some(&body)).await
}

#[derive(Debug, Deserialize)]
struct SnapshotReply {
    tree: String,
}

/// Tree of a bruhs worktree, including the user's edits at send time.
pub async fn snapshot_worktree(path: &str) -> Result<String, ApiError> {
    let body = serde_json::json!({ "path": path });
    let reply: SnapshotReply =
        send_json(Method::POST, "/api/agent/worktree-snapshot", Some(&body)).await?;
    let tree = reply.tree.trim();
    if tree.len() == 40 && tree.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(tree.to_string())
    } else {
        Err(ApiError::Decode("snapshot was not a tree".into()))
    }
}

/// Put a bruhs worktree back to a tree from [`snapshot_worktree`].
pub async fn restore_worktree(path: &str, tree: &str) -> Result<(), ApiError> {
    let body = serde_json::json!({ "path": path, "tree": tree });
    send(Method::POST, "/api/agent/worktree-restore", Some(&body))
        .await
        .map(drop)
}

pub async fn checkout_git_branch(path: &str, branch: &str) -> Result<(), ApiError> {
    let body = serde_json::json!({ "path": path, "branch": branch });
    send(Method::POST, "/api/agent/git-checkout", Some(&body))
        .await
        .map(drop)
}

// ── Agent ───────────────────────────────────────────────────────────────────

/// Remove a finished background task from the server's registry.
pub async fn dismiss_task(task_id: &str) -> Result<(), ApiError> {
    let route = format!("/api/tasks/{}", segment(task_id));
    send(Method::DELETE, &route, NO_BODY).await.map(drop)
}

/// Mark a running background task, subagent, or teamwork worker as stopped.
pub async fn stop_task(task_id: &str) -> Result<(), ApiError> {
    let route = format!("/api/tasks/{}/stop", segment(task_id));
    send(Method::POST, &route, NO_BODY).await.map(drop)
}

/// The user's answer to a `permission_request`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny { reason: String },
}

/// Answer the permission request `request_id`.
pub async fn approve_permission(request_id: &str, decision: Decision) -> Result<(), ApiError> {
    let (approved, reason) = match decision {
        Decision::Allow => (true, None),
        Decision::Deny { reason } => (false, Some(reason)),
    };
    let body = bruhs_models::api::ApproveRequest {
        request_id: request_id.to_owned(),
        approved,
        reason,
    };
    let reply: bruhs_models::api::ApproveResponse =
        send_json(Method::POST, "/api/agent/approve", Some(&body)).await?;
    if reply.success {
        Ok(())
    } else {
        Err(ApiError::Decode("approve reply had success: false".into()))
    }
}

pub async fn answer_question(
    request: &bruhs_models::api::AnswerQuestionRequest,
) -> Result<(), ApiError> {
    let reply: bruhs_models::api::ApproveResponse =
        send_json(Method::POST, "/api/agent/answer-question", Some(request)).await?;
    if reply.success {
        Ok(())
    } else {
        Err(ApiError::Decode("question reply had success: false".into()))
    }
}

/// Ask the provider the thread does not use to review its last answer.
pub async fn second_opinion(
    request: &bruhs_models::api::SecondOpinionRequest,
) -> Result<bruhs_models::api::SecondOpinionResponse, ApiError> {
    send_json(Method::POST, "/api/agent/second-opinion", Some(request)).await
}

/// Write `prompt` into the Claude turn that is streaming for `thread_id`.
pub async fn steer_turn(thread_id: &str, prompt: &str) -> Result<(), ApiError> {
    let thread_id = bruhs_models::ids::ThreadId::try_from(thread_id)
        .map_err(|error| ApiError::Decode(error.to_string()))?;
    let body = bruhs_models::api::SteerRequest {
        thread_id,
        prompt: prompt.to_string(),
    };
    send(Method::POST, "/api/agent/steer", Some(&body))
        .await
        .map(drop)
}

// ── Updates ──────────────────────────────────────────────────────────────────

/// The provider CLI and app update report with the server's update runs.
/// `refresh` checks now instead of using the cache; `online` off reads
/// installed versions only.
pub async fn fetch_updates(
    refresh: bool,
    online: bool,
) -> Result<bruhs_models::updates::UpdatesReport, ApiError> {
    let route = format!(
        "/api/updates?refresh={}&online={}",
        u8::from(refresh),
        u8::from(online)
    );
    get_json(&route).await
}

/// Start `provider`'s installer on the server; the run comes back at once.
pub async fn update_provider(
    provider: bruhs_models::agent::AgentProvider,
) -> Result<bruhs_models::updates::ProviderRun, ApiError> {
    let route = format!("/api/updates/providers/{}", segment(provider.as_str()));
    send_json::<(), _>(Method::POST, &route, None).await
}

// ── Meetings ─────────────────────────────────────────────────────────────────

use crate::state::{Meeting, PersonProfile};

/// A JavaScript clock reading (`Date.now()`, a meeting's `started_at_ms`) as
/// the shared wire timestamp.
pub fn epoch_ms(ms: f64) -> bruhs_models::time::EpochMs {
    // Browser clocks are finite and in range; a value that is not reads as
    // the epoch instead of failing the request that carries it.
    bruhs_models::time::EpochMs::from_f64_floor(ms)
        .unwrap_or(bruhs_models::time::EpochMs::UNIX_EPOCH)
}

pub async fn fetch_meetings() -> Result<Vec<Meeting>, ApiError> {
    get_json("/api/meetings").await
}

/// `GET /api/meetings/{id}`; `Ok(None)` when the server has no such meeting.
pub async fn get_meeting(id: &str) -> Result<Option<Meeting>, ApiError> {
    let meeting: Option<Meeting> =
        found(get_json(&format!("/api/meetings/{}", segment(id))).await)?;
    match meeting {
        Some(meeting) if meeting.id != id => Err(ApiError::Decode(format!(
            "asked for meeting {id}, got {}",
            meeting.id
        ))),
        meeting => Ok(meeting),
    }
}

/// Fetch one authoritative profile without loading the entire contact directory.
pub async fn get_person(id: &str) -> Result<Option<PersonProfile>, ApiError> {
    let person: Option<PersonProfile> =
        found(get_json(&format!("/api/people/{}", segment(id))).await)?;
    match person {
        Some(person) if person.id != id => Err(ApiError::Decode(format!(
            "asked for contact {id}, got {}",
            person.id
        ))),
        person => Ok(person),
    }
}

/// Resolve only missing cached contacts; this endpoint never mutates the server.
pub async fn resolve_person_merges(
    ids: &[String],
) -> Result<Vec<bruhs_models::PersonMergeResolution>, ApiError> {
    let body = serde_json::json!({ "ids": ids });
    let resolved: Vec<bruhs_models::PersonMergeResolution> =
        send_json(Method::POST, "/api/people/resolve-merges", Some(&body)).await?;
    let mut seen = std::collections::HashSet::new();
    if resolved.len() > ids.len()
        || resolved.iter().any(|item| {
            !ids.contains(&item.source_id)
                || !seen.insert(&item.source_id)
                || item.source_id == item.target.id
                || item.target.id.is_empty()
        })
    {
        return Err(ApiError::Decode(
            "contact merge resolution returned invalid identities".into(),
        ));
    }
    Ok(resolved)
}

/// `POST /api/people` — persist a manually captured contact.
pub async fn create_person(person: &PersonProfile) -> Result<PersonProfile, ApiError> {
    let body = serde_json::json!({
        "id": person.id,
        "display_name": person.display_name,
        "created_at": person.created_at,
        "updated_at": person.updated_at,
    });
    send_json(Method::POST, "/api/people", Some(&body)).await
}

pub async fn create_meeting(body: &CreateMeetingBody) -> Result<Meeting, ApiError> {
    send_json(Method::POST, "/api/meetings", Some(body)).await
}

pub async fn stop_meeting(id: &str, body: &StopMeetingBody) -> Result<Meeting, ApiError> {
    let route = format!("/api/meetings/{}/stop", segment(id));
    send_json(Method::POST, &route, Some(body)).await
}

/// `PATCH /api/meetings/{id}/speakers/{speaker_id}` — rename a speaker.
pub async fn update_speaker_label(
    meeting_id: &str,
    speaker_id: &str,
    label: String,
) -> Result<Meeting, ApiError> {
    let route = format!(
        "/api/meetings/{}/speakers/{}",
        segment(meeting_id),
        segment(speaker_id)
    );
    let body = serde_json::json!({ "label": label });
    send_json(Method::PATCH, &route, Some(&body)).await
}

pub async fn generate_meeting_summary(
    id: &str,
    request_id: &str,
    extract_observations: bool,
    replace_observations: bool,
) -> Result<crate::state::MeetingSummary, ApiError> {
    let route = format!("/api/meetings/{}/summarize", segment(id));
    // The user's model for summaries, if they chose one in Settings.
    let model = crate::state::stored_task_models()
        .summary
        .and_then(|model| bruhs_models::agent::ModelId::try_from(model).ok());
    let body = bruhs_models::api::SummarizeRequest {
        request_id: Some(request_id.to_owned()),
        extract_observations,
        replace_observations,
        model,
    };
    send_json(Method::POST, &route, Some(&body)).await
}

/// The receipt of generation `request_id`; `Ok(None)` when the server never
/// saw it.
pub async fn summary_generation(
    id: &str,
    request_id: &str,
) -> Result<Option<bruhs_models::SummaryGenerationReceipt>, ApiError> {
    let route = format!(
        "/api/meetings/{}/generations/{}",
        segment(id),
        segment(request_id)
    );
    found(get_json(&route).await)
}

/// Discover an unresolved server request whose client kept no identity.
/// `Err` includes an unknown meeting; callers must not treat that as "none pending".
pub async fn pending_summary_generation(
    id: &str,
) -> Result<Option<bruhs_models::SummaryGenerationReceipt>, ApiError> {
    get_json(&format!("/api/meetings/{}/generations", segment(id))).await
}

/// Fence a saved request on the server, including one that never arrived.
/// `None` means the meeting is unknown there; the saved request must be retained.
pub async fn cancel_summary_generation(
    request: &bruhs_models::SummaryGenerationRequest,
) -> Result<Option<bruhs_models::SummaryGenerationReceipt>, ApiError> {
    let route = format!(
        "/api/meetings/{}/generations/{}",
        segment(&request.meeting_id),
        segment(&request.request_id)
    );
    let body = bruhs_models::api::CancelSummaryGenerationBody {
        extract_observations: request.extract_observations,
        replace_observations: request.replace_observations,
    };
    found(send_json(Method::DELETE, &route, Some(&body)).await)
}

/// The message the summary recovery region shows for a failed summary call:
/// the server's own message when it sent a short one, never its raw body.
pub fn summary_error_message(error: &ApiError) -> String {
    match error {
        ApiError::Http {
            detail: Some(detail),
            ..
        } => detail.clone(),
        ApiError::Http {
            status,
            detail: None,
        } => {
            format!("The summary service could not complete the request (HTTP {status}).")
        }
        other => other.to_string(),
    }
}

/// `PATCH /api/people/{id}/rename` — update a profile's display_name.
pub async fn rename_person(person_id: &str, new_name: &str) -> Result<PersonProfile, ApiError> {
    let route = format!("/api/people/{}/rename", segment(person_id));
    let body = serde_json::json!({ "display_name": new_name });
    send_json(Method::PATCH, &route, Some(&body)).await
}

/// `POST /api/people/{source_id}/merge_into/{target_id}` — absorb source
/// into target; the updated target on success.
pub async fn merge_people(source_id: &str, target_id: &str) -> Result<PersonProfile, ApiError> {
    let route = format!(
        "/api/people/{}/merge_into/{}",
        segment(source_id),
        segment(target_id)
    );
    send_json(Method::POST, &route, NO_BODY).await
}

/// `PATCH /api/people/{id}/tracked` — toggle whether a profile accumulates
/// new observations.
pub async fn set_person_tracked(person_id: &str, tracked: bool) -> Result<PersonProfile, ApiError> {
    let route = format!("/api/people/{}/tracked", segment(person_id));
    let body = serde_json::json!({ "tracked": tracked });
    send_json(Method::PATCH, &route, Some(&body)).await
}

/// `DELETE /api/people/{id}`: delete a contact. The reply records what the
/// server removed and unlinked so the delete can be undone.
pub async fn delete_person(person_id: &str) -> Result<bruhs_models::PersonDeletion, ApiError> {
    let route = format!("/api/people/{}", segment(person_id));
    send_json(Method::DELETE, &route, NO_BODY).await
}

/// `POST /api/people/{id}/restore`: undo a delete from the server's record.
pub async fn restore_person(person_id: &str) -> Result<PersonProfile, ApiError> {
    let route = format!("/api/people/{}/restore", segment(person_id));
    send_json(Method::POST, &route, NO_BODY).await
}

/// `POST /api/people/{source_id}/unmerge`: undo a merge; both contacts return.
pub async fn unmerge_person(source_id: &str) -> Result<bruhs_models::PersonUnmerge, ApiError> {
    let route = format!("/api/people/{}/unmerge", segment(source_id));
    send_json(Method::POST, &route, NO_BODY).await
}

/// `PUT /api/people/{id}/aliases`: save the complete alias list. A conflict
/// carries the alias problem as its message.
pub async fn set_person_aliases(
    person_id: &str,
    aliases: Vec<String>,
) -> Result<PersonProfile, ApiError> {
    let route = format!("/api/people/{}/aliases", segment(person_id));
    let body = bruhs_models::PersonAliasesBody { aliases };
    send_json(Method::PUT, &route, Some(&body)).await
}

/// `PATCH /api/meetings/{id}/skip_observations` — toggle per-meeting opt-out.
pub async fn set_meeting_skip_observations(
    meeting_id: &str,
    skip: bool,
) -> Result<Meeting, ApiError> {
    let route = format!("/api/meetings/{}/skip_observations", segment(meeting_id));
    let body = serde_json::json!({ "skip": skip });
    send_json(Method::PATCH, &route, Some(&body)).await
}

/// The persisted transcript segments of a meeting.
pub struct TranscriptReply {
    pub segments: Vec<crate::state::TranscriptSegment>,
    /// The server answered from the saved transcript, not the live one.
    pub saved_fallback: bool,
}

pub async fn delete_transcript_segment(meeting_id: &str, segment_id: &str) -> Result<(), ApiError> {
    let route = format!(
        "/api/meetings/{}/segments/{}",
        segment(meeting_id),
        segment(segment_id)
    );
    send(Method::DELETE, &route, NO_BODY).await.map(|_| ())
}

pub async fn removed_transcript_segments(meeting_id: &str) -> Result<Vec<String>, ApiError> {
    let route = format!("/api/meetings/{}/segment-removals", segment(meeting_id));
    get_json(&route).await
}

pub async fn fetch_transcript(meeting_id: &str) -> Result<TranscriptReply, ApiError> {
    let route = format!("/api/meetings/{}/segments", segment(meeting_id));
    let response = send(Method::GET, &route, NO_BODY).await?;
    let saved_fallback = response
        .headers()
        .get("x-bruhs-transcript-source")
        .as_deref()
        == Some("saved");
    Ok(TranscriptReply {
        segments: decode(response).await?,
        saved_fallback,
    })
}

/// `POST /api/meetings/{id}/chat` — the thread bound to this meeting, created
/// with the transcript and summary in its system prompt when there is none.
pub async fn create_or_get_meeting_chat(
    meeting_id: &str,
) -> Result<bruhs_models::api::Thread, ApiError> {
    let route = format!("/api/meetings/{}/chat", segment(meeting_id));
    send_json(Method::POST, &route, NO_BODY).await
}

/// `POST /api/meetings/{meeting_id}/speakers/{speaker_id}/link/{person_id}` —
/// link a speaker to an existing person; the updated meeting on success.
pub async fn link_speaker_to_person(
    meeting_id: &str,
    speaker_id: &str,
    person_id: &str,
) -> Result<Meeting, ApiError> {
    let route = format!(
        "/api/meetings/{}/speakers/{}/link/{}",
        segment(meeting_id),
        segment(speaker_id),
        segment(person_id)
    );
    send_json(Method::POST, &route, NO_BODY).await
}

// ── Google Calendar ──────────────────────────────────────────────────────────

use crate::state::{Calendar, GoogleCalendarSyncState};

pub async fn fetch_google_sync_state() -> Result<GoogleCalendarSyncState, ApiError> {
    get_json("/api/calendar/google/state").await
}

pub async fn start_google_oauth() -> Result<StartOAuthResponse, ApiError> {
    send_json(Method::POST, "/api/calendar/google/oauth/start", NO_BODY).await
}

pub async fn disconnect_google() -> Result<(), ApiError> {
    send(Method::POST, "/api/calendar/google/disconnect", NO_BODY)
        .await
        .map(drop)
}

pub async fn force_google_sync() -> Result<(), ApiError> {
    send(Method::POST, "/api/calendar/google/sync", NO_BODY)
        .await
        .map(drop)
}

pub async fn fetch_google_calendars() -> Result<Vec<Calendar>, ApiError> {
    get_json("/api/calendar/google/calendars").await
}

#[derive(serde::Serialize)]
pub struct PatchCalendarBody {
    pub sync_enabled: bool,
}

pub async fn patch_google_calendar(
    id: &str,
    body: &PatchCalendarBody,
) -> Result<Calendar, ApiError> {
    let route = format!("/api/calendar/google/calendars/{}", segment(id));
    send_json(Method::PATCH, &route, Some(body)).await
}

// ── Capture daemon (through the server's proxy) ─────────────────────────────

pub async fn fetch_capture_status() -> Result<CaptureStatus, ApiError> {
    get_json("/api/capture/status").await
}

/// How long the activity-monitor permission call may take before it is
/// abandoned.
const ACTIVITY_MONITOR_TIMEOUT_MS: u32 = 5_000;

/// Read (`None`) or change the microphone activity-monitor permission.
/// [`ApiError::Timeout`] when the daemon does not answer in time.
pub async fn activity_monitor(
    command: Option<&bruhs_models::ActivityMonitorCommand>,
) -> Result<bruhs_models::ActivityMonitorStatus, ApiError> {
    let abort = web_sys::AbortController::new()
        .map_err(|_| ApiError::Network("the browser cannot cancel requests".into()))?;
    let request = async {
        let builder = gloo_net::http::RequestBuilder::new(&url("/api/capture/activity-monitor"))
            .abort_signal(Some(&abort.signal()));
        let request = match command {
            Some(command) => builder.method(Method::POST).json(command)?,
            None => builder.method(Method::GET).build()?,
        };
        decode(send_request(request).await?).await
    };
    futures_util::pin_mut!(request);
    let timeout = gloo_timers::future::TimeoutFuture::new(ACTIVITY_MONITOR_TIMEOUT_MS);
    futures_util::pin_mut!(timeout);
    match futures_util::future::select(request, timeout).await {
        futures_util::future::Either::Left((result, _)) => result,
        futures_util::future::Either::Right(_) => {
            abort.abort();
            Err(ApiError::Timeout {
                after_ms: ACTIVITY_MONITOR_TIMEOUT_MS,
            })
        }
    }
}

/// `POST /api/people/{id}/enroll` — upload a WAV clip; the server extracts
/// the embedding via the capture daemon and upserts the person.
pub async fn enroll_voice(person_id: &str, wav_bytes: &[u8]) -> Result<PersonProfile, ApiError> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(wav_bytes));
    let props = web_sys::BlobPropertyBag::new();
    props.set_type("audio/wav");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &props)
        .map_err(|_| ApiError::Network("the browser could not package the recording".into()))?;
    let request = gloo_net::http::RequestBuilder::new(&url(&format!(
        "/api/people/{}/enroll",
        segment(person_id)
    )))
    .method(Method::POST)
    .header("Content-Type", "audio/wav")
    .body(blob)?;
    decode(send_request(request).await?).await
}

pub async fn capture_start(body: &CaptureStartBody) -> Result<(), ApiError> {
    send(Method::POST, "/api/capture/start", Some(body))
        .await
        .map(drop)
}

pub async fn capture_stop() -> Result<(), ApiError> {
    send(Method::POST, "/api/capture/stop", NO_BODY)
        .await
        .map(drop)
}

// ── Threads from other tools ────────────────────────────────────────────────

/// `GET /api/import/sessions`: `source`'s threads matching `query`, newest
/// first.
pub async fn import_sessions(
    source: bruhs_models::logic::portable::ImportSource,
    query: &str,
) -> Result<Vec<bruhs_models::logic::portable::ImportCandidate>, ApiError> {
    get_json(&format!(
        "/api/import/sessions?source={}&limit=100&q={}",
        source.as_str(),
        segment(query.trim())
    ))
    .await
}

/// `GET /api/import/thread`: one thread from another tool, with its messages.
pub async fn import_thread(
    source: bruhs_models::logic::portable::ImportSource,
    id: &str,
) -> Result<bruhs_models::logic::portable::ImportedThread, ApiError> {
    get_json(&format!(
        "/api/import/thread?source={}&id={}",
        source.as_str(),
        segment(id)
    ))
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_errors_show_the_server_message_or_a_fixed_line() {
        assert_eq!(
            summary_error_message(&ApiError::http(
                503,
                r#"{"error":"The model is unavailable."}"#
            )),
            "The model is unavailable."
        );
        for body in [
            "<html>Proxy failure</html>".into(),
            r#"{"error":7}"#.into(),
            serde_json::json!({"error":"x".repeat(513)}).to_string(),
        ] {
            assert_eq!(
                summary_error_message(&ApiError::http(503, &body)),
                "The summary service could not complete the request (HTTP 503)."
            );
        }
    }

    /// A chat without a project sends no path (the server searches the home
    /// directory); it used to send `"."`, the server's own working directory.
    #[test]
    fn a_file_search_without_a_project_omits_the_path() {
        assert_eq!(
            files_request("main", None),
            serde_json::json!({"query":"main"})
        );
        assert_eq!(
            files_request("main", Some("/Users/me/p")),
            serde_json::json!({"path":"/Users/me/p","query":"main"})
        );
    }

    /// The web sends the shared approve body; the server reads `request_id`
    /// (and the older `requestId`).
    #[test]
    fn approve_body_uses_the_shared_wire_shape() {
        let body = bruhs_models::api::ApproveRequest {
            request_id: "r1".into(),
            approved: false,
            reason: Some("Denied by user".into()),
        };
        assert_eq!(
            serde_json::to_value(&body).unwrap(),
            serde_json::json!({"request_id":"r1","approved":false,"reason":"Denied by user"})
        );
    }
}
