//! Server endpoints for managed relay settings and its offline webhook
//! mailbox, Simlock device pools and durable device access policies.
use crate::error::AppError;
use axum::{
    extract::{Extension, Path},
    Json,
};
use bruhs_core::{
    relay_mailbox::{RelayMailbox, RelayMailboxError},
    simlock::{SimlockError, SimlockPool},
};
use bruhs_models::environment_parity::{
    DevicePolicyUpdate, FlushWebhooksResponse, RelayConfig, RelaySnapshot, SimlockHostSpec,
    SimlockPoolSnapshot, SimlockProbeResult,
};
use bruhs_models::Uuid;

fn now_ms() -> i64 {
    bruhs_models::EpochMs::now().as_millis()
}

fn relay_err(err: RelayMailboxError) -> AppError {
    match err {
        RelayMailboxError::Invalid(msg) => AppError::BadRequest(msg),
        RelayMailboxError::Refused(msg) => AppError::Forbidden(msg),
        other => AppError::internal(other),
    }
}

fn simlock_err(err: SimlockError) -> AppError {
    match err {
        SimlockError::Invalid(msg) => AppError::BadRequest(msg),
        SimlockError::Refused(msg) => AppError::Forbidden(msg),
        SimlockError::NotFound(msg) => AppError::NotFound(msg),
        SimlockError::Conflict(msg) => AppError::Conflict(msg),
        other => AppError::internal(other),
    }
}

pub async fn relay_update(
    Extension(mailbox): Extension<RelayMailbox>,
    Json(config): Json<RelayConfig>,
) -> Result<Json<RelaySnapshot>, AppError> {
    mailbox
        .update_config(config, now_ms())
        .await
        .map(Json)
        .map_err(relay_err)
}

pub async fn relay_flush_webhooks(
    Extension(mailbox): Extension<RelayMailbox>,
) -> Result<Json<FlushWebhooksResponse>, AppError> {
    let now = now_ms();
    let (ready, expired) = mailbox.drain_ready(now).await.map_err(relay_err)?;
    let flushed = ready.len();
    let remaining = mailbox.snapshot(now).await.held_webhook_count;
    Ok(Json(FlushWebhooksResponse {
        flushed,
        expired,
        failed: 0,
        remaining,
    }))
}

pub async fn simlock_set_policy(
    Extension(pool): Extension<SimlockPool>,
    Json(update): Json<DevicePolicyUpdate>,
) -> Result<Json<SimlockPoolSnapshot>, AppError> {
    pool.set_policy(update.policy, now_ms())
        .await
        .map(Json)
        .map_err(simlock_err)
}

pub async fn simlock_upsert_host(
    Extension(pool): Extension<SimlockPool>,
    Json(spec): Json<SimlockHostSpec>,
) -> Result<Json<SimlockPoolSnapshot>, AppError> {
    pool.upsert_host(spec, now_ms())
        .await
        .map(Json)
        .map_err(simlock_err)
}

pub async fn simlock_remove_host(
    Extension(pool): Extension<SimlockPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<SimlockPoolSnapshot>, AppError> {
    pool.remove_host(id, now_ms())
        .await
        .map(Json)
        .map_err(simlock_err)
}

pub async fn simlock_probe_host(
    Extension(pool): Extension<SimlockPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<SimlockProbeResult>, AppError> {
    pool.probe_host(id).await.map(Json).map_err(simlock_err)
}

pub async fn simlock_release_lease(
    Extension(pool): Extension<SimlockPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    let released = pool.release_lease(id).await.map_err(simlock_err)?;
    Ok(Json(serde_json::json!({ "released": released })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        http::StatusCode,
        routing::{delete, post, put},
        Router,
    };
    use bruhs_models::environment_parity::{
        DeviceAccessPolicy, HoldWebhookRequest, SimlockLeaseRequest,
    };
    use bruhs_models::local_tools::DevicePlatform;

    async fn start_server(
        mailbox: RelayMailbox,
        pool: SimlockPool,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let app = Router::new()
            .route("/api/relay", put(relay_update))
            .route("/api/relay/webhooks/flush", post(relay_flush_webhooks))
            .route("/api/local-tools/devices/policy", put(simlock_set_policy))
            .route(
                "/api/local-tools/devices/simlock/hosts",
                post(simlock_upsert_host),
            )
            .route(
                "/api/local-tools/devices/simlock/hosts/{id}",
                delete(simlock_remove_host),
            )
            .route(
                "/api/local-tools/devices/simlock/hosts/{id}/probe",
                post(simlock_probe_host),
            )
            .route(
                "/api/local-tools/devices/simlock/leases/{id}",
                delete(simlock_release_lease),
            )
            .layer(Extension(mailbox))
            .layer(Extension(pool));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn relay_and_simlock_http_routes_work_end_to_end() {
        let dir = bruhs_os::temp::tempdir().unwrap();
        let mailbox = RelayMailbox::open(dir.path().join("relay.json"))
            .await
            .unwrap();
        let pool = SimlockPool::open(dir.path().join("simlock.json"))
            .await
            .unwrap();
        let (base, server) = start_server(mailbox.clone(), pool.clone()).await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();

        // 1. Relay config, then a held webhook flushes.
        let resp = client
            .put(format!("{base}/api/relay"))
            .json(&serde_json::json!({
                "enabled": true,
                "relay_url": "https://relay.bruhs.example",
                "environment_label": "Studio",
                "publish_agent_activity": true,
                "preview_tunnel": true,
                "require_device_approval": true,
                "hold_webhooks_while_offline": true,
                "max_hold_hours": 12
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let held = mailbox
            .hold_webhook(
                HoldWebhookRequest {
                    task_id: "t-1".into(),
                    delivery_key: "gh-123".into(),
                    uri: "/api/reactive/tasks/t-1/hook".into(),
                    headers: Default::default(),
                    query: Default::default(),
                    body: "{\"event\":\"push\"}".into(),
                },
                now_ms(),
            )
            .await
            .unwrap();
        assert_eq!(held.delivery_key, "gh-123");

        let resp = client
            .post(format!("{base}/api/relay/webhooks/flush"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let flushed: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(flushed["flushed"], 1);
        assert_eq!(flushed["remaining"], 0);

        // 2. Simlock durable policy + host, then a live lease's release.
        let resp = client
            .put(format!("{base}/api/local-tools/devices/policy"))
            .json(&serde_json::json!({ "policy": DeviceAccessPolicy::Persistent }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let host_id = Uuid::new_v4();
        let resp = client
            .post(format!("{base}/api/local-tools/devices/simlock/hosts"))
            .json(&serde_json::json!({
                "id": host_id,
                "label": "Mac Mini Pool",
                "origin": "http://127.0.0.1:4700",
                "max_devices": 2,
                "lease_minutes": 30
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let snap: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(snap["hosts"].as_array().unwrap().len(), 1);

        let lease = pool
            .acquire_lease(
                SimlockLeaseRequest {
                    host_id,
                    device_id: "sim-iphone-16".into(),
                    platform: DevicePlatform::Ios,
                    thread_id: "thread-42".into(),
                },
                now_ms(),
            )
            .await
            .unwrap();

        let resp = client
            .delete(format!(
                "{base}/api/local-tools/devices/simlock/leases/{}",
                lease.lease_id
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let rel: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(rel["released"], true);

        server.abort();
    }
}
