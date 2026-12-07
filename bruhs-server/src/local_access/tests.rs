use super::*;
use axum::http::StatusCode;

#[test]
fn loopback_origins_require_valid_origin_syntax() {
    let policy = Policy;
    for value in [
        "http://localhost:8088",
        "https://127.0.0.1:3001",
        "http://[::1]:8088",
    ] {
        assert!(policy.allows_origin(&value.parse().unwrap()), "{value}");
    }
    for value in [
        // Any local dev site can use a `*.localhost` name.
        "http://bruhs.localhost",
        "https://bruhs.localhost:1355",
        "null",
        "https://foreign.example",
        "http://localhost.foreign.example",
        "http://foreign@localhost",
        "http://localhost/",
        "http://localhost/path",
        "http://localhost?query",
        "http://localhost#fragment",
        "ftp://localhost",
        "http://127.0.0.2",
        "http://localhost:99999",
        "http://.localhost",
        "http://a..localhost",
        "http://localhost, https://foreign.example",
    ] {
        assert!(!policy.allows_origin(&value.parse().unwrap()), "{value}");
    }
}

/// Requests through a local proxy keep a `*.localhost` Host; only the Origin
/// policy narrowed.
#[tokio::test]
async fn localhost_host_names_still_pass_the_rebinding_check() {
    let policy = Policy;
    let app = axum::Router::new()
        .route(
            "/api/x",
            axum::routing::get(|| async { StatusCode::NO_CONTENT }),
        )
        .layer(axum::middleware::from_fn_with_state(policy, guard));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let status =
        |request: reqwest::RequestBuilder| async move { request.send().await.unwrap().status() };
    assert_eq!(
        status(
            client
                .get(format!("{base}/api/x"))
                .header("host", "api.bruhs.localhost")
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        status(
            client
                .get(format!("{base}/api/x"))
                .header("origin", "https://evil.localhost")
        )
        .await,
        StatusCode::FORBIDDEN
    );
    server.abort();
}

#[tokio::test]
async fn hostile_requests_never_reach_handlers_and_nothing_answers_cors() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let handler = axum::routing::any(move || {
        let seen = seen.clone();
        async move {
            seen.fetch_add(1, Ordering::SeqCst);
            StatusCode::NO_CONTENT
        }
    });
    let policy = Policy;
    let app = axum::Router::new()
        .route("/api/private", handler.clone())
        .route(OAUTH_CALLBACK, handler.clone())
        .route("/", handler)
        .layer(axum::middleware::from_fn_with_state(policy, guard));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap();
    let endpoint = format!("{base}/api/private");
    for request in [
        client
            .post(&endpoint)
            .header("origin", "https://foreign.example"),
        client
            .get(&endpoint)
            .header("host", "rebinding.foreign.example"),
        client.post(&endpoint).header("origin", "null"),
        client
            .post(&endpoint)
            .header("sec-fetch-site", "cross-site"),
        client
            .get(&endpoint)
            .header("x-bruhs-verification-browser", "1"),
        client
            .get(&endpoint)
            .header("user-agent", "Mozilla/5.0 BruhsVerification/1"),
        client
            .get(&endpoint)
            .header("user-agent", "Mozilla/5.0 BruhsVerification/1")
            .header("connection", "upgrade")
            .header("upgrade", "websocket"),
        client
            .get(&endpoint)
            .header("origin", "http://localhost:8088")
            .header("origin", "https://foreign.example"),
        client
            .post(format!("{base}{OAUTH_CALLBACK}"))
            .header("sec-fetch-site", "cross-site"),
        client
            .get(format!("{base}{OAUTH_CALLBACK}"))
            .header("origin", "https://foreign.example"),
    ] {
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(!response
            .headers()
            .contains_key("access-control-allow-origin"));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    // A loopback page passes the guard but gets no CORS answer, so a
    // browser shows it nothing the API says.
    for origin in [None, Some("http://localhost:8088")] {
        let mut request = client.post(&endpoint);
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(response.headers()["x-frame-options"], "DENY");
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        assert!(!response
            .headers()
            .contains_key("access-control-allow-origin"));
    }
    // An external link can open the app. Only the exact OAuth GET callback
    // permits a cross-site API navigation without Origin; state is checked by
    // its production handler, not this synthetic handler.
    for path in ["/", OAUTH_CALLBACK] {
        assert_eq!(
            client
                .get(format!("{base}{path}"))
                .header("sec-fetch-site", "cross-site")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn merged_workbench_services_preserve_the_local_origin_boundary() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let delivery = bruhs_core::delivery::DeliveryService::open(root.path().join("delivery.json"))
        .await
        .unwrap();
    let hosts = bruhs_core::remote_hosts::RemoteHostManager::open(root.path().join("hosts.json"))
        .await
        .unwrap();
    let app = crate::workbench_services(delivery, hosts, Policy);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for path in [
        "/api/delivery",
        "/api/remote-hosts",
        "/api/delivery/ui",
        "/api/remote-hosts/ui",
    ] {
        for (header, value) in [
            ("origin", "https://foreign.example"),
            ("host", "rebinding.example"),
            ("user-agent", "BruhsVerification/1"),
        ] {
            let response = client
                .get(format!("{base}{path}"))
                .header(header, value)
                .send()
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "{path} accepted {header}"
            );
        }
        let response = client
            .get(format!("{base}{path}"))
            .header("origin", "http://localhost:3000")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        if path.ends_with("/ui") {
            assert!(response.headers().contains_key("content-security-policy"));
        } else {
            assert_eq!(response.headers()["x-frame-options"], "DENY");
        }
    }
    let response = client
        .post(format!("{base}/api/delivery/execute-native-stack"))
        .header("origin", "https://foreign.example")
        .json(&serde_json::json!({"id":"unreviewed","acknowledge_server_heads":true}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    // Owner-only endpoints also reject other loopback ports.
    for (method, path) in [
        (reqwest::Method::POST, "/api/agent"),
        (reqwest::Method::POST, "/api/agent/approve"),
        (reqwest::Method::POST, "/api/agent/second-opinion"),
        (
            reqwest::Method::GET,
            crate::routes::agent_extensions::HISTORY_FOLLOW_PATH,
        ),
    ] {
        let response = client
            .request(method.clone(), format!("{base}{path}"))
            .header("origin", "http://localhost:3000")
            .json(&serde_json::json!({}))
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "{method} {path} must reject foreign loopback origin"
        );
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

fn headers(pairs: &[(&'static str, &str)]) -> axum::http::HeaderMap {
    let mut headers = axum::http::HeaderMap::new();
    for (name, value) in pairs {
        headers.append(*name, value.parse().unwrap());
    }
    headers
}

/// Ruling F26 and the V Task 10 minors: only no `Origin` or the request's
/// own `http` Host origin is the owner's app.
#[test]
fn owner_requests_are_the_native_client_or_the_own_page() {
    let policy = Policy;
    let host = ("host", "127.0.0.1:3001");
    for allowed in [
        headers(&[host]),
        headers(&[host, ("origin", "http://127.0.0.1:3001")]),
        headers(&[
            ("host", "LOCALHOST:3001"),
            ("origin", "http://localhost:3001"),
        ]),
    ] {
        assert!(policy.owner_request(&allowed), "{allowed:?}");
    }
    for refused in [
        // A sandboxed or no-referrer page.
        headers(&[host, ("origin", "null")]),
        headers(&[
            host,
            ("origin", "http://127.0.0.1:3001"),
            ("origin", "http://127.0.0.1:3001"),
        ]),
        headers(&[host, ("origin", "https://127.0.0.1:3001")]),
        // Another port of the same host is another page.
        headers(&[host, ("origin", "http://127.0.0.1:5173")]),
        headers(&[
            ("host", "127.0.0.1:5173"),
            ("origin", "http://127.0.0.1:3001"),
        ]),
        headers(&[("host", "127.0.0.1"), ("origin", "http://127.0.0.1:3001")]),
        // Rereview I1: another loopback name of the same port isn't this
        // server's page. The server binds only 127.0.0.1, so another
        // process can hold `[::1]:3001`, which `localhost` resolves to first.
        headers(&[host, ("origin", "http://localhost:3001")]),
        headers(&[host, ("origin", "http://[::1]:3001")]),
        headers(&[
            ("host", "localhost:3001"),
            ("origin", "http://127.0.0.1:3001"),
        ]),
        headers(&[("host", "[::1]:3001"), ("origin", "http://localhost:3001")]),
        // Another port is another page under every loopback name.
        headers(&[host, ("origin", "http://localhost:5173")]),
        headers(&[host, ("origin", "http://[::1]:8080")]),
        headers(&[host, ("origin", "http://localhost")]),
        headers(&[("host", "localhost"), ("origin", "http://localhost:3001")]),
        headers(&[host, ("origin", "https://localhost:3001")]),
        headers(&[
            ("host", "bruhs.localhost:3001"),
            ("origin", "http://localhost:3001"),
        ]),
        headers(&[host, ("origin", "http://bruhs.localhost:3001")]),
        headers(&[host, ("origin", "http://127.0.0.1:3001/")]),
        headers(&[("origin", "http://127.0.0.1:3001")]),
        headers(&[host, host, ("origin", "http://127.0.0.1:3001")]),
        headers(&[host, ("origin", "https://other.localhost")]),
        headers(&[host, ("origin", "https://bruhs.localhost")]),
    ] {
        assert!(!policy.owner_request(&refused), "{refused:?}");
    }
}

/// Ruling V Task 10 C1: a response the API serves can't run as the app's
/// own page. JSON, errors and plain pages are sandboxed with no script.
#[tokio::test]
async fn api_responses_served_as_documents_are_inert() {
    let config =
        crate::config::Config::from_settings(crate::config::Settings { port: Some("0") }).unwrap();
    let app = crate::router(crate::config::ServerState {
        app: std::sync::Arc::new(
            bruhs_core::AppState::builder()
                .secret_store(bruhs_core::secrets::SecretStore::in_memory())
                .connections(bruhs_core::connections::Connections::in_memory())
                .build(),
        ),
        config: std::sync::Arc::new(config),
        updates: bruhs_core::updates::UpdateChecker::new(bruhs_core::updates::BuildInfo::new(
            "", "", "unused",
        )),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let open = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(open.headers()["content-security-policy"], INERT_CSP);
    assert!(INERT_CSP.starts_with("sandbox;") && INERT_CSP.contains("default-src 'none'"));
    assert!(!INERT_CSP.contains("script"));
    assert_eq!(open.headers()["x-content-type-options"], "nosniff");
    // Errors and the OAuth return page get it too.
    for path in [
        "/api/health",
        "/api/no-such-route",
        "/api/calendar/google/oauth/callback?error=x",
    ] {
        let response = client.get(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(
            response.headers()["content-security-policy"],
            INERT_CSP,
            "{path}"
        );
    }
    // App pages keep their own scripts; a route's own policy stays.
    let workbench = client
        .get(format!("{base}/api/workbench/ui"))
        .send()
        .await
        .unwrap();
    let policies: Vec<_> = workbench
        .headers()
        .get_all("content-security-policy")
        .iter()
        .map(|value| value.to_str().unwrap().to_owned())
        .collect();
    assert!(
        policies.iter().all(|policy| !policy.contains("sandbox")),
        "{policies:?}"
    );
    let worktrees = client
        .get(format!("{base}/api/worktrees/ui"))
        .send()
        .await
        .unwrap();
    assert!(!worktrees.headers().contains_key("content-security-policy"));
    server.abort();
}

/// The workbench's `@font-face` fetches (same-origin `font` destination)
/// pass the guard; a foreign Host or another site still doesn't, and only
/// the three named fonts exist.
#[tokio::test]
async fn page_fonts_pass_the_guard_only_from_the_page() {
    let config =
        crate::config::Config::from_settings(crate::config::Settings { port: Some("0") }).unwrap();
    let app = crate::router(crate::config::ServerState {
        app: std::sync::Arc::new(
            bruhs_core::AppState::builder()
                .secret_store(bruhs_core::secrets::SecretStore::in_memory())
                .connections(bruhs_core::connections::Connections::in_memory())
                .build(),
        ),
        config: std::sync::Arc::new(config),
        updates: bruhs_core::updates::UpdateChecker::new(bruhs_core::updates::BuildInfo::new(
            "", "", "unused",
        )),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    for name in ["Argon", "Neon", "Xenon"] {
        let response = client
            .get(format!("{base}/fonts/Monaspace{name}Variable.woff2"))
            .header("sec-fetch-dest", "font")
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-site", "same-origin")
            .header(header::REFERER, format!("{base}/api/workbench/ui"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{name}");
        assert_eq!(response.headers()[header::CONTENT_TYPE], "font/woff2");
        assert!(response.bytes().await.unwrap().starts_with(b"wOF2"));
    }
    let unknown = client
        .get(format!("{base}/fonts/MonaspaceRadonVariable.woff2"))
        .send()
        .await
        .unwrap();
    assert_eq!(unknown.status(), reqwest::StatusCode::NOT_FOUND);
    let rebound = client
        .get(format!("{base}/fonts/MonaspaceNeonVariable.woff2"))
        .header(header::HOST, "attacker.example")
        .send()
        .await
        .unwrap();
    assert_eq!(rebound.status(), reqwest::StatusCode::FORBIDDEN);
    let foreign = client
        .get(format!("{base}/fonts/MonaspaceNeonVariable.woff2"))
        .header(header::ORIGIN, "https://attacker.example")
        .send()
        .await
        .unwrap();
    assert_eq!(foreign.status(), reqwest::StatusCode::FORBIDDEN);
    server.abort();
}
