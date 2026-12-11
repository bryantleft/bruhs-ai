//! Browser-origin checks run before API handlers: a loopback browser
//! boundary. Owner-only routes add this launch's owner token, which a
//! local process can read only from its owner-only file.
use crate::error::AppError;
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue, Method, Uri},
    middleware::Next,
    response::Response,
};
use bruhs_core::owner_token::{OwnerToken, HEADER as OWNER_HEADER, QUERY as OWNER_QUERY};

const OAUTH_CALLBACK: &str = "/api/calendar/google/oauth/callback";
/// The policy of every API response that brings none of its own: opened as
/// a document (an uploaded SVG, an HTML file, an error page) it runs no
/// script and loads nothing, and its sandbox gives it an opaque origin, so
/// it can't call this API as the app's own page. Inline styles keep the
/// app's plain HTML pages (the OAuth return) readable. `<img>`, media and
/// `fetch` from the app ignore a subresource's policy.
const INERT_CSP: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'";
/// App-owned pages that run their own script against this API, besides
/// the framed ones in `inline_response`. The desktop's workbench frames
/// this one too (its Worktrees tab).
const APP_PAGES: [&str; 1] = ["/api/worktrees/ui"];
/// Who may frame a page the desktop's workbench frames: only this
/// server's own pages.
const FRAME_ANCESTORS_SELF: &str = "frame-ancestors 'self'";
/// Every other response may be framed by nothing (BNLE-91).
const FRAME_ANCESTORS_NONE: &str = "frame-ancestors 'none'";

/// The browser-origin rules: only loopback pages pass, and the API sends
/// no CORS headers, so a page on another origin can't read what it
/// answers. The desktop's native client sends no `Origin`; its webviews
/// load the API's own pages. Owner-only routes also take this launch's
/// owner token ([`bruhs_core::owner_token`]).
#[derive(Debug, Clone, Default)]
pub struct Policy {
    /// The port this server listens on. Host must name it; `None` takes
    /// any explicit port (a server bound to port 0 before it knows which).
    port: Option<u16>,
    /// This launch's owner token. `None` (the default) means no request is
    /// the owner's.
    owner: Option<OwnerToken>,
}

impl Policy {
    /// The rules for a server on `port` (`None` until it is known) whose
    /// owner presents `owner`.
    pub fn new(port: Option<u16>, owner: OwnerToken) -> Self {
        Self {
            port,
            owner: Some(owner),
        }
    }

    /// The same rules, Host pinned to the port the server bound.
    #[must_use]
    pub fn with_port(self, port: u16) -> Self {
        Self {
            port: Some(port),
            ..self
        }
    }

    /// This launch's owner token, for the file the native client reads and
    /// the server's own page that calls owner-only routes.
    pub fn owner_token(&self) -> Option<&OwnerToken> {
        self.owner.as_ref()
    }

    /// Browser origins allowed: `http(s)://{localhost,127.0.0.1,[::1]}`
    /// with any port. Other `*.localhost` names are not trusted: any local
    /// dev site can use one, and this API drives the capture daemon.
    pub fn allows_origin(&self, value: &HeaderValue) -> bool {
        value.to_str().ok().is_some_and(|origin| {
            origin_authority(origin).is_some_and(|authority| loopback_literal(&authority))
        })
    }

    /// Whether `value` is a Host this server answers to (DNS rebinding,
    /// BNLE-91): exactly `127.0.0.1`, `localhost` or `[::1]` with this
    /// server's port. Any other name, a name a resolver points here, a
    /// `*.localhost` name, another port or no port is refused.
    pub fn allows_host(&self, value: &HeaderValue) -> bool {
        value
            .to_str()
            .ok()
            .and_then(|host| host.parse::<axum::http::uri::Authority>().ok())
            .is_some_and(|authority| {
                valid_port_form(&authority)
                    && bruhs_core::owner_token::is_loopback_name(authority.host())
                    && authority
                        .port_u16()
                        .is_some_and(|port| self.port.is_none_or(|own| own == port))
            })
    }

    /// Whether a request may use owner-only routes: the vault, a bruh's
    /// grants and the rest (ruling F26), which the shared guard's
    /// every-loopback trust is too wide for. It carries this launch's owner
    /// token in exactly one [`OWNER_HEADER`] (BNLE-91), and comes from the
    /// native client (no `Origin`) or a page this server serves (one `http`
    /// `Origin` naming this request's own `Host`).
    pub fn owner_request(&self, headers: &HeaderMap) -> bool {
        let mut presented = headers.get_all(OWNER_HEADER).iter();
        let token = match (presented.next(), presented.next()) {
            (Some(token), None) => token.as_bytes(),
            _ => return false,
        };
        self.owner_token_matches(token) && owner_origin(headers)
    }

    /// [`Self::owner_request`] for a stream the server's own page opens as
    /// an `EventSource`, which can't send headers: the token may come in
    /// the `owner` query parameter instead.
    pub fn owner_stream(&self, headers: &HeaderMap, query: Option<&str>) -> bool {
        if headers.contains_key(OWNER_HEADER) {
            return self.owner_request(headers);
        }
        let mut tokens = query
            .into_iter()
            .flat_map(|query| query.split('&'))
            .filter_map(|pair| {
                pair.strip_prefix(OWNER_QUERY)
                    .and_then(|v| v.strip_prefix('='))
            });
        match (tokens.next(), tokens.next()) {
            (Some(token), None) => {
                self.owner_token_matches(token.as_bytes()) && owner_origin(headers)
            }
            _ => false,
        }
    }

    fn owner_token_matches(&self, presented: &[u8]) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|owner| owner.matches(presented))
    }

    /// Headers a test client of this policy's server sends to be the
    /// native client: the owner token.
    #[cfg(test)]
    pub fn owner_headers(&self) -> reqwest::header::HeaderMap {
        let (name, token) = self.owner_header();
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(name, token.parse().expect("a hex token is a header value"));
        headers
    }

    /// The owner header for a test client of this policy's server.
    #[cfg(test)]
    pub fn owner_header(&self) -> (&'static str, String) {
        (
            OWNER_HEADER,
            self.owner
                .as_ref()
                .expect("a test policy has a token")
                .as_str()
                .to_owned(),
        )
    }
}

/// No `Origin` (the native client), or exactly one `http` `Origin` naming
/// this request's own single `Host` (a page this server serves).
fn owner_origin(headers: &HeaderMap) -> bool {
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
            .is_some_and(|host| policy.allows_host(host))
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
    } else if app_page {
        // The pages the desktop's workbench frames (its tabs, the inert
        // shell and scoped media) can be framed by this server's own pages
        // only; the exact same origin guard still runs above.
        // No `X-Frame-Options`: `frame-ancestors` decides, as for the
        // rich-response host.
        response.headers_mut().append(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(FRAME_ANCESTORS_SELF),
        );
    } else {
        // Nothing else is framed, by any page (BNLE-91).
        response.headers_mut().append(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(FRAME_ANCESTORS_NONE),
        );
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
