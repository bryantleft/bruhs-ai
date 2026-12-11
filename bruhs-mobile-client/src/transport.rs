use crate::{ClientResult, Failure, FailureKind};
use reqwest::{Method, StatusCode, Url};
use rustls_platform_verifier::BuilderVerifierExt;
use std::{fmt, future::Future, sync::Arc, time::Duration};

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(16);
pub const UPLOAD_TIMEOUT: Duration = Duration::from_secs(200);
pub const TASK_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

pub struct WireRequest {
    pub url: Url,
    pub method: Method,
    pub token: Option<String>,
    pub body: Option<Vec<u8>>,
    pub content_type: Option<&'static str>,
    pub max_bytes: usize,
    pub deadline: Duration,
}
impl fmt::Debug for WireRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WireRequest")
            .field("method", &self.method)
            .field("token", &"[redacted]")
            .finish_non_exhaustive()
    }
}
pub struct WireResponse {
    pub status: StatusCode,
    pub body: Vec<u8>,
}
pub trait Transport: Send + Sync {
    fn send(&self, request: WireRequest)
        -> impl Future<Output = ClientResult<WireResponse>> + Send;
}
#[derive(Clone)]
pub struct HttpsTransport(reqwest::Client);
impl HttpsTransport {
    pub fn new() -> ClientResult<Self> {
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .and_then(|b| b.with_platform_verifier())
        .map_err(|_| {
            Failure::new(
                FailureKind::Network,
                "Could not load device trust settings.",
            )
        })?
        .with_no_client_auth();
        reqwest::Client::builder()
            .use_preconfigured_tls(config)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map(Self)
            .map_err(network_error)
    }
}
fn network_error(e: reqwest::Error) -> Failure {
    Failure::new(
        FailureKind::Network,
        if e.is_timeout() {
            "The host did not answer before its delivery deadline. Reconnect and check the current state."
        } else {
            "Could not reach the paired host. Check the connection and trusted host address."
        },
    )
}
impl Transport for HttpsTransport {
    async fn send(&self, r: WireRequest) -> ClientResult<WireResponse> {
        let mut req = self
            .0
            .request(r.method, r.url)
            .header("Cache-Control", "no-store")
            .timeout(r.deadline);
        if let Some(token) = r.token {
            req = req.bearer_auth(token);
        }
        if let Some(body) = r.body {
            req = req.body(body);
        }
        if let Some(content) = r.content_type {
            req = req.header("Content-Type", content);
        }
        let mut res = req.send().await.map_err(network_error)?;
        let status = res.status();
        if status.is_redirection() {
            return Err(Failure::invalid(
                "The host redirected this request. Use its final trusted HTTPS address.",
            ));
        }
        let oversized = || {
            Failure::invalid("The host response exceeded the mobile page budget. Review large results on your computer.")
        };
        if res
            .content_length()
            .is_some_and(|n| n > u64::try_from(r.max_bytes).unwrap_or(u64::MAX))
        {
            return Err(oversized());
        }
        let mut body = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(network_error)? {
            if chunk.len() > r.max_bytes - body.len() {
                return Err(oversized());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(WireResponse { status, body })
    }
}
