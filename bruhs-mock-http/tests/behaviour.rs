//! The server end to end through a real HTTP client.

use bruhs_mock_http::matchers::{
    any, body_json, body_partial_json, body_string, header, headers, method, path, query_param,
    query_param_is_missing,
};
use bruhs_mock_http::{Mock, MockServer, Request, ResponseTemplate};
use serde_json::json;
use std::time::{Duration, Instant};

async fn get(server: &MockServer, target: &str) -> (u16, String) {
    let response = reqwest::get(format!("{}{target}", server.uri()))
        .await
        .expect("the mock server answers");
    (
        response.status().as_u16(),
        response.text().await.expect("a text body"),
    )
}

#[tokio::test]
async fn answers_by_priority_then_mount_order_and_404s_the_rest() {
    let server = MockServer::start().await;
    Mock::given(path("/a"))
        .respond_with(ResponseTemplate::new(200).set_body_string("first"))
        .mount(&server)
        .await;
    Mock::given(path("/a"))
        .respond_with(ResponseTemplate::new(200).set_body_string("second"))
        .mount(&server)
        .await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(201).set_body_string("urgent"))
        .with_priority(1)
        .up_to_n_times(1)
        .mount(&server)
        .await;
    assert_eq!(get(&server, "/a").await, (201, "urgent".into()));
    assert_eq!(get(&server, "/a").await, (200, "first".into()));
    assert_eq!(get(&server, "/b").await, (404, String::new()));
    let seen = server.received_requests().await.unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[2].url.as_str(), "http://localhost/b");
    server.reset().await;
    assert_eq!(get(&server, "/a").await, (404, String::new()));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn matches_methods_headers_queries_and_bodies() {
    let server = MockServer::start().await;
    Mock::given(method("post"))
        .and(path("items"))
        .and(header("x-one", "1"))
        .and(headers("x-list", vec!["a", "b"]))
        .and(query_param("q", "a b"))
        .and(query_param_is_missing("page"))
        .and(body_partial_json(json!({"user": {"id": 7}, "tags": ["x"]})))
        .respond_with(|request: &Request| {
            let body: serde_json::Value = request.body_json().unwrap();
            ResponseTemplate::new(200).set_body_json(json!({"echo": body["user"]}))
        })
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(body_json(json!({"exact": true})))
        .respond_with(ResponseTemplate::new(202))
        .mount(&server)
        .await;
    Mock::given(body_string("plain"))
        .respond_with(
            ResponseTemplate::new(203)
                .insert_header("content-type", "ignored/type")
                .set_body_raw("x", "text/custom")
                .insert_header("x-extra", "yes"),
        )
        .mount(&server)
        .await;
    let client = reqwest::Client::new();
    let response = client
        .post(format!("{}/items?q=a%20b", server.uri()))
        .header("x-one", "1")
        .header("x-list", "a, b")
        .json(&json!({"user": {"id": 7, "name": "n"}, "tags": ["x", "y"], "more": 1}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "application/json");
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap(),
        json!({"echo": {"id": 7, "name": "n"}})
    );
    let exact = client
        .post(server.uri())
        .json(&json!({"exact": true}))
        .send()
        .await
        .unwrap();
    assert_eq!(exact.status(), 202);
    let plain = client
        .post(server.uri())
        .body("plain")
        .send()
        .await
        .unwrap();
    assert_eq!(plain.status(), 203);
    assert_eq!(plain.headers()["content-type"], "text/custom");
    assert_eq!(plain.headers()["x-extra"], "yes");
    // A page parameter or a different tag misses the first mock.
    let missed = client
        .post(format!("{}/items?q=a%20b&page=2", server.uri()))
        .header("x-one", "1")
        .header("x-list", "a, b")
        .json(&json!({"user": {"id": 7}, "tags": ["x"]}))
        .send()
        .await
        .unwrap();
    assert_eq!(missed.status(), 404);
    server.verify().await;
}

#[tokio::test]
async fn delays_on_the_servers_own_clock() {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_millis(200)))
        .mount(&server)
        .await;
    let start = Instant::now();
    assert_eq!(get(&server, "/").await.0, 200);
    assert!(start.elapsed() >= Duration::from_millis(200));
}

#[tokio::test]
async fn a_scoped_mock_unmounts_when_its_guard_drops() {
    let server = MockServer::start().await;
    {
        let guard = Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        assert_eq!(get(&server, "/").await.0, 200);
        assert_eq!(guard.received_requests().await.len(), 1);
    }
    assert_eq!(get(&server, "/").await.0, 404);
}

fn panic_text(result: Result<(), Box<dyn std::any::Any + Send>>) -> String {
    let payload = result.expect_err("should panic");
    payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn unmet_expectations_panic_on_drop_with_the_requests() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let server = runtime.block_on(async {
        let server = MockServer::start().await;
        Mock::given(path("/hit"))
            .respond_with(ResponseTemplate::new(200))
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(path("/never"))
            .respond_with(ResponseTemplate::new(200))
            .named("never called")
            .expect(1..)
            .mount(&server)
            .await;
        get(&server, "/hit").await;
        server
    });
    let text = panic_text(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || drop(server),
    )));
    assert!(text.starts_with("Verifications failed:\n- Mock #0.\n\tExpected range of matching incoming requests: == 2\n\tNumber of matched incoming requests: 1\n- never called.\n\tExpected range of matching incoming requests: 1 <= x\n\tNumber of matched incoming requests: 0\n\nReceived requests:\n- Request #1\n\tGET http://localhost/hit\n"), "{text}");
}

#[test]
fn an_unmet_scoped_mock_panics_when_its_guard_drops() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (server, guard) = runtime.block_on(async {
        let server = MockServer::start().await;
        let guard = Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        (server, guard)
    });
    let text = panic_text(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || drop(guard),
    )));
    assert_eq!(text, "Verification failed for a scoped mock:\n- Mock #0.\n\tExpected range of matching incoming requests: == 1\n\tNumber of matched incoming requests: 0\n\nThe server did not receive any request.");
    // The mock stays mounted (and unmet), as in wiremock.
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(server))).is_err());
}
