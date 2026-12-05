//! Browser-origin checks run before API handlers. This is a loopback
//! browser boundary, not authentication against local code.
use crate::error::AppError;
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue, Method, Uri},
    middleware::Next,
    response::Response,
};

const OAUTH_CALLBACK: &str = "/api/calendar/google/oauth/callback";
/// The policy of every API response that brings none of its own: opened as
/// a document (an uploaded SVG, an HTML file, an error page) it runs no
/// script and loads nothing, and its sandbox gives it an opaque origin, so
/// it can't call this API as the app's own page. Inline styles keep the
/// app's plain HTML pages (the OAuth return) readable. `<img>`, media and
/// `fetch` from the app ignore a subresource's policy.
const INERT_CSP: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'";
/// App-owned pages that run their own script against this API, besides
/// the framed ones in `inline_response`.
const APP_PAGES: [&str; 1] = ["/api/worktrees/ui"];
/// Who may frame an `inline_response` page: only this server's own pages.
const FRAME_ANCESTORS: &str = "frame-ancestors 'self'";

/// The browser-origin rules: only loopback pages pass, and the API sends
/// no CORS headers, so a page on another origin can't read what it
/// answers. The desktop's native client sends no `Origin`; its webviews
/// load the API's own pages.
#[derive(Debug, Clone, Copy, Default)]
pub struct Policy;

impl Policy {
    /// Browser origins allowed: `http(s)://{localhost,127.0.0.1,[::1]}`
    /// with any port. Other `*.localhost` names are not trusted: any local
    /// dev site can use one, and this API drives the capture daemon.
    pub fn allows_origin(&self, value: &HeaderValue) -> bool {
        value.to_str().ok().is_some_and(|origin| {
            origin_authority(origin).is_some_and(|authority| loopback_literal(&authority))
        })
    }

    /// Whether a request may change owner-only state, the vault and a
    /// bruh's grants (ruling F26), which the shared guard's every-loopback
    /// trust is too wide for: no `Origin` (the desktop's native client), or
    /// an `http` `Origin` naming this request's own `Host` (a page this
    /// server serves).
    pub fn owner_request(&self, headers: &HeaderMap) -> bool {
        let mut origins = headers.get_all(header::ORIGIN).iter();
        let Some(origin) = origins.next() else {
            return true;
        };
        if origins.next().is_some() {
            return false;
        }
        let mut hosts = headers.get_all(header::HOST).iter();
        let (Some(host), None) = (hosts.next(), hosts.next()) else {
            return false;
        };
        let (Ok(origin), Ok(host)) = (origin.to_str(), host.to_str()) else {
            return false;
        };
        origin.starts_with("http://")
            && origin_authority(origin)
                .is_some_and(|authority| authority.as_str().eq_ignore_ascii_case(host))
    }
}

fn origin_authority(value: &str) -> Option<axum::http::uri::Authority> {
    let uri: Uri = value.parse().ok()?;
    let authority = uri.authority()?;
    (matches!(uri.scheme_str(), Some("http" | "https"))
        && !value.contains('@')
        && !value.contains('#')
        && !value.ends_with('/')
        && uri.path() == "/"
        && uri.query().is_none()
        && (authority.as_str() == authority.host() || authority.port_u16().is_some()))
    .then(|| authority.clone())
}

fn local_authority(value: &str) -> bool {
    value
        .parse::<axum::http::uri::Authority>()
        .is_ok_and(|authority| loopback_authority(&authority))
}

/// A loopback Host: the literals plus `*.localhost` names (a local proxy
/// such as portless forwards those). Host checks stop DNS rebinding; which
/// pages may call the API is decided by the Origin policy.
fn loopback_authority(authority: &axum::http::uri::Authority) -> bool {
    let host = authority.host();
    let loopback = matches!(host, "127.0.0.1" | "localhost" | "[::1]")
        || (host.ends_with(".localhost")
            && host.split('.').all(|label| {
                !label.is_empty()
                    && label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            }));
    valid_port_form(authority) && loopback
}

/// A loopback browser origin needs no configuration only for the literal
/// loopback names.
fn loopback_literal(authority: &axum::http::uri::Authority) -> bool {
    valid_port_form(authority) && matches!(authority.host(), "127.0.0.1" | "localhost" | "[::1]")
}

fn valid_port_form(authority: &axum::http::uri::Authority) -> bool {
    !authority.as_str().contains('@')
        && (authority.as_str() == authority.host() || authority.port_u16().is_some())
}

fn requires_owner_origin(path: &str) -> bool {
    matches!(
        path,
        "/api/agent"
            | "/api/agent/approve"
            | "/api/agent/second-opinion"
            | crate::routes::agent_extensions::HISTORY_FOLLOW_PATH
    )
}

pub async fn guard(
    State(policy): State<Policy>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let headers = request.headers();
    let is_api = request.uri().path() == "/api" || request.uri().path().starts_with("/api/");
    let verification_browser = headers.contains_key("x-bruhs-verification-browser")
        || headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("BruhsVerification/1"));
    if is_api && verification_browser {
        return Err(AppError::Forbidden(
            "The verification browser cannot access Bruhs APIs. Use the scoped workbench tools."
                .into(),
        ));
    }
    let inline_response = matches!(
        request.uri().path(),
        "/api/agent/rich-response"
            | "/api/agent/rich-media"
            | "/api/agent/media"
            | "/api/workbench/ui"
            | "/api/coordination/ui"
            | "/api/delivery/ui"
            | "/api/local-tools/ui"
            | "/api/remote-hosts/ui"
            | "/api/agent-extensions/ui"
    );
    // This one read-only route verifies an immutable asset capability before
    // opening any file. Opaque media frames need CORS for subtitle tracks,
    // which its handler answers itself; the grants authorize no other API
    // or state operation.
    let scoped_asset = matches!(*request.method(), Method::GET | Method::HEAD)
        && request
            .uri()
            .path()
            .strip_prefix("/api/agent/rich-response/asset/")
            .is_some_and(|name| !name.is_empty() && !name.contains('/'));
    // The browser returns here from Google without Origin. The handler still
    // validates its one-use, expiring OAuth state before exchanging any code.
    let oauth_return = request.method() == Method::GET && request.uri().path() == OAUTH_CALLBACK;
    let app_page = inline_response || APP_PAGES.contains(&request.uri().path());
    if headers.get_all(header::HOST).iter().count() != 1
        || !headers
            .get(header::HOST)
            .and_then(|h| h.to_str().ok())
            .is_some_and(local_authority)
        || headers.get_all(header::ORIGIN).iter().count() > 1
        || headers
            .get(header::ORIGIN)
            .is_some_and(|origin| !policy.allows_origin(origin) && !scoped_asset)
        || (is_api
            && !oauth_return
            && !scoped_asset
            && !headers.contains_key(header::ORIGIN)
            && headers
                .get("sec-fetch-site")
                .is_some_and(|site| site == "cross-site"))
    {
        return Err(AppError::Forbidden(
            "Request origin is not allowed to use this local API.".into(),
        ));
    }
    if requires_owner_origin(request.uri().path()) && !policy.owner_request(headers) {
        return Err(AppError::Forbidden(
            "This action requires the Bruhs app origin.".into(),
        ));
    }
    let mut response = next.run(request).await;
    if is_api {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        // Same-origin active content would pass as the app's own page
        // (ruling F26's owner check), so nothing else served here runs.
        if !app_page
            && !response
                .headers()
                .contains_key(header::CONTENT_SECURITY_POLICY)
        {
            response.headers_mut().insert(
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(INERT_CSP),
            );
        }
    }
    if scoped_asset {
        // A capability intentionally allows this inert file to be displayed
        // in an opaque-origin media frame; no general API is frameable.
    } else if inline_response {
        // Only the inert shell and scoped media can be framed. Every other
        // API retains DENY; the exact same origin guard still runs above.
        response.headers_mut().append(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(FRAME_ANCESTORS),
        );
    } else {
        response
            .headers_mut()
            .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    }
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

#[cfg(test)]
mod tests;
