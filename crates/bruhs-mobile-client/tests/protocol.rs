use bruhs_mobile_client::{
    client::*, delivery::*, host::*, recording::RecordingGate, transport::*, Delivery, FailureKind,
};
use bruhs_mock_http::{matchers::path, Mock, MockServer, ResponseTemplate};
use bruhs_models::{mobile::*, Uuid};
use reqwest::Method;
use serde_json::json;
use std::time::Duration;

fn host(origin: String, authority: Authority) -> Host {
    Host {
        id: Uuid::new_v4(),
        name: "Computer".into(),
        origin,
        authority,
        token: "private-token".into(),
        expires_at_ms: None,
    }
}
fn command() -> MobileCommand {
    MobileCommand {
        id: Uuid::new_v4(),
        sequence: 7,
        action: MobileAction::Prompt {
            thread_id: "t".into(),
            text: "Hello".into(),
        },
    }
}
fn session() -> MobileSessionInfo {
    MobileSessionInfo {
        next_sequence: 7,
        last_command: None,
        device: MobileDevice {
            id: Uuid::new_v4(),
            name: "Phone".into(),
            scopes: [MobileScope::Prompt].into(),
            expires_at_ms: 100,
            last_seen_ms: None,
            revoked: false,
        },
    }
}
#[test]
fn roots_links_and_scoped_routes() {
    for input in ["  HTTPS://PC.Test:443/ ", "https://pc.test"] {
        assert_eq!(origin_of(input, false).unwrap(), "https://pc.test")
    }
    assert_eq!(
        origin_of("https://[::1]:8443/", false).unwrap(),
        "https://[::1]:8443"
    );
    for input in ["http://localhost", "http://[::1]:8000", "http://127.0.0.1"] {
        assert!(origin_of(input, true).is_ok());
        assert!(origin_of(input, false).is_err())
    }
    for input in [
        "https://a:b@site",
        "https://site/path",
        "https://site?x",
        "https://site/#pair=x",
        "http://localhost.example",
    ] {
        assert!(origin_of(input, true).is_err())
    }
    let host = host("https://pc.test".into(), Authority::Desktop);
    let secret = "s".repeat(43);
    let link = format!("{}/#pair={secret}", host.origin);
    let deep = url::Url::parse_with_params("bruhs://pair", [("url", &link)]).unwrap();
    for valid in [&link, deep.as_str()] {
        let p = parse_pairing(valid, false).unwrap();
        assert_eq!(p.secret, secret);
        assert_eq!(p.origin, host.origin);
        assert!(!format!("{p:?}").contains(&secret));
    }
    for invalid in [
        format!("{link}&pair={secret}"),
        format!("{deep}&other=x"),
        format!("https://pc.test/?pair={secret}"),
        "https://pc.test/#pair=short".into(),
    ] {
        assert!(parse_pairing(&invalid, false).is_err())
    }
    assert!(!format!("{host:?}").contains(&host.token));
    for path in [
        "//example.com",
        "/api/tasks",
        "/api/mobile/../../api/commands",
        "/api/mobile/session#x",
    ] {
        assert!(host.request_url(path).is_err())
    }
    assert!(host.request_url("/api/mobile/session").is_ok());
    for token in ["", "line\nbreak", "space here"] {
        assert!(Host {
            token: token.into(),
            ..host.clone()
        }
        .validate(false)
        .is_err())
    }
}
#[test]
fn receipt_binding_gates_and_edited_drafts() {
    let mut s = session();
    let c = command();
    let h = host("https://pc.test".into(), Authority::Desktop);
    assert_eq!(recover_delivery(None, &s), Recovery::Clear);
    assert_eq!(recover_delivery(Some(&c), &s), Recovery::Retry(&c));
    assert!(can_mutate(
        &h,
        true,
        None,
        Some(&s),
        MobileScope::Prompt,
        99
    ));
    for (online, pending, scope, now) in [
        (false, None, MobileScope::Prompt, 0),
        (true, Some(&c), MobileScope::Prompt, 0),
        (true, None, MobileScope::Approve, 0),
        (true, None, MobileScope::Prompt, 100),
    ] {
        assert!(!can_mutate(&h, online, pending, Some(&s), scope, now))
    }
    s.device.revoked = true;
    assert!(!can_mutate(
        &h,
        true,
        None,
        Some(&s),
        MobileScope::Prompt,
        0
    ));
    s.next_sequence += 1;
    assert_eq!(recover_delivery(Some(&c), &s), Recovery::Review);
    let receipt = MobileCommandReceipt {
        id: c.id,
        sequence: c.sequence,
        outcome: MobileCommandOutcome::Accepted { queued: false },
    };
    s.last_command = Some(receipt.clone());
    assert_eq!(recover_delivery(Some(&c), &s), Recovery::Receipt(&receipt));
    assert_eq!(acknowledge_draft(" Hello ", "Hello", &receipt), "");
    assert_eq!(acknowledge_draft("edited", "Hello", &receipt), "edited");
}
#[test]
fn stale_microphone_callbacks_cannot_start_or_finish_a_new_attempt() {
    let mut gate = RecordingGate::default();
    assert_eq!(gate.begin(), None);
    gate.mount(true);
    let a = gate.begin().unwrap();
    assert_eq!(gate.begin(), None);
    gate.set_foreground(false);
    gate.set_foreground(true);
    assert!(!gate.current(a));
    let b = gate.begin().unwrap();
    gate.cancel();
    let c = gate.begin().unwrap();
    assert!(!gate.finish(b));
    assert_eq!(gate.begin(), None);
    assert!(gate.finish(c));
    gate.unmount();
    gate.mount(true);
    assert!(!gate.current(c));
}
#[tokio::test]
async fn host_reads_pairing_and_exact_retries_over_http() {
    let server = MockServer::start().await;
    let transport = HttpsTransport::new().unwrap();
    let host = host(server.uri(), Authority::Desktop);
    let c = HostClient::new(host.clone(), transport.clone(), true).unwrap();
    let mut s = session();
    s.device.id = host.id;
    let cmd = command();
    let r = MobileCommandReceipt {
        id: cmd.id,
        sequence: cmd.sequence,
        outcome: MobileCommandOutcome::Accepted { queued: false },
    };
    for (route, value) in [
        (
            "pair",
            json!({"token":"paired","device":s.device,"next_sequence":7}),
        ),
        ("command", json!(r)),
        ("session", json!(s)),
        (
            "thread",
            json!({"kind":"threads","value":{"threads":[],"next_offset":null}}),
        ),
    ] {
        Mock::given(path(format!("/api/mobile/{route}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(value)
                    .insert_header("set-cookie", "x=secret"),
            )
            .mount(&server)
            .await;
    }
    assert!(c.tasks().await.is_err());
    assert!(server.received_requests().await.unwrap().is_empty());
    let pairing = Pairing {
        origin: server.uri(),
        secret: "s".repeat(43),
    };
    assert_eq!(
        pair_desktop(&transport, &pairing, "Phone", true)
            .await
            .unwrap()
            .token,
        "paired"
    );
    assert_eq!(c.command(&cmd).await.unwrap(), r);
    assert_eq!(c.command(&cmd).await.unwrap(), r);
    assert_eq!(c.session().await.unwrap(), s);
    assert_eq!(
        c.thread("t", None).await.unwrap_err().message,
        "The host returned an incompatible response. Update Bruhs on both devices."
    );
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 5);
    assert!(!reqs[0].headers.contains_key("authorization"));
    assert!(reqs[0].url.query().is_none());
    assert_eq!(
        reqs[0].body_json::<serde_json::Value>().unwrap()["secret"],
        pairing.secret
    );
    assert_eq!(reqs[1].body, reqs[2].body);
    for req in &reqs[1..] {
        assert_eq!(req.headers["authorization"], "Bearer private-token");
        assert_eq!(req.headers["cache-control"], "no-store");
        assert!(!req.headers.contains_key("cookie"));
        assert!(!req.url.as_str().contains(&host.token));
    }
}
#[tokio::test]
async fn task_delivery_errors_preserve_uncertainty() {
    let server = MockServer::start().await;
    let c = HostClient::new(
        host(server.uri(), Authority::Tasks),
        HttpsTransport::new().unwrap(),
        true,
    )
    .unwrap();
    for (status, body, kind, delivery) in [
        (
            401,
            "proxy HTML",
            FailureKind::Unauthorized,
            Delivery::Rejected,
        ),
        (403, "{}", FailureKind::Forbidden, Delivery::Rejected),
        (408, "{}", FailureKind::Invalid, Delivery::Uncertain),
        (503, "offline", FailureKind::Invalid, Delivery::Uncertain),
        (200, "{}", FailureKind::Invalid, Delivery::Uncertain),
    ] {
        let _guard = Mock::given(path("/api/proposals"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount_as_scoped(&server)
            .await;
        let e = c.proposal("review").await.unwrap_err();
        assert_eq!(e.kind, kind);
        assert_eq!(e.delivery, Some(delivery));
    }
}
#[tokio::test]
async fn transport_enforces_deadline_redirect_and_inclusive_byte_cap() {
    let server = MockServer::start().await;
    let transport = HttpsTransport::new().unwrap();
    let run = |route: &str, cap, deadline| {
        transport.send(WireRequest {
            url: format!("{}{route}", server.uri()).parse().unwrap(),
            method: Method::GET,
            token: None,
            body: None,
            content_type: None,
            max_bytes: cap,
            deadline,
        })
    };
    for (route, reply) in [
        (
            "/cap",
            ResponseTemplate::new(200).set_body_string("é".repeat(16384)),
        ),
        (
            "/redirect",
            ResponseTemplate::new(302).insert_header("Location", "/cap"),
        ),
        (
            "/stall",
            ResponseTemplate::new(200).set_delay(Duration::from_secs(1)),
        ),
    ] {
        Mock::given(path(route))
            .respond_with(reply)
            .mount(&server)
            .await;
    }
    assert_eq!(
        run("/cap", 32768, REQUEST_TIMEOUT).await.unwrap().body,
        "é".repeat(16384).as_bytes()
    );
    assert!(run("/cap", 32767, REQUEST_TIMEOUT).await.is_err());
    assert!(run("/redirect", 32768, REQUEST_TIMEOUT).await.is_err());
    assert!(run("/stall", 32768, Duration::from_millis(20))
        .await
        .is_err());
    assert_eq!(server.received_requests().await.unwrap().len(), 4);
}

#[tokio::test]
async fn desktop_responses_bind_pairing_link_thread_revision_and_receipt() {
    let server = MockServer::start().await;
    let h = host(server.uri(), Authority::Desktop);
    let client = HostClient::new(h, HttpsTransport::new().unwrap(), true).unwrap();
    for (route, value) in [
        ("session", json!(session())),
        (
            "linked-draft",
            json!({"kind":"linked_draft","value":{"link_id":Uuid::new_v4(),"status":"preparing"}}),
        ),
        (
            "diff",
            json!({"kind":"text","value":{"revision":"changed","text":"body","offset":0,"next_offset":null,"source_truncated":false}}),
        ),
        (
            "thread",
            json!({"kind":"thread","value":{"thread":{"id":"other","title":"other","project":"","updated_at_ms":0,"state":"idle"},"messages":[],"next_before":null,"permission":null,"queued_prompts":0,"laptop_action_required":false}}),
        ),
        (
            "command",
            json!({"id":Uuid::new_v4(),"sequence":7,"outcome":{"status":"accepted","queued":false}}),
        ),
    ] {
        Mock::given(path(format!("/api/mobile/{route}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(value))
            .mount(&server)
            .await;
    }
    assert!(client.session().await.is_err());
    assert_eq!(
        client.linked_draft(Uuid::new_v4()).await.unwrap_err().kind,
        FailureKind::Conflict
    );
    assert_eq!(
        client.thread("expected", None).await.unwrap_err().kind,
        FailureKind::Conflict
    );
    assert!(client
        .text("expected", 0, Some("first"), TextSource::Diff)
        .await
        .is_err());
    assert_eq!(
        client.command(&command()).await.unwrap_err().delivery,
        Some(Delivery::Uncertain)
    );
}

#[tokio::test]
async fn attachment_round_trip_preserves_question_and_upload_identity() {
    let server = MockServer::start().await;
    let client = HostClient::new(
        host(server.uri(), Authority::Desktop),
        HttpsTransport::new().unwrap(),
        true,
    )
    .unwrap();
    let review:MobileQuestion=serde_json::from_value(json!({"request_id":"question / 7","review_hash":"hash","turn_generation":9,"questions":[],"responding":false,"can_attach":true})).unwrap();
    Mock::given(path("/api/mobile/question-file"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok":true})))
        .mount(&server)
        .await;
    let id = Uuid::new_v4();
    client
        .question_file(
            "thread",
            &review,
            1,
            id,
            Some(("résumé.pdf".into(), vec![0, 255])),
        )
        .await
        .unwrap();
    client
        .question_file("thread", &review, 1, id, None)
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, Method::POST);
    assert_eq!(requests[0].body, [0, 255]);
    assert_eq!(requests[1].method, Method::DELETE);
    for request in &requests {
        let query: std::collections::HashMap<_, _> = request.url.query_pairs().collect();
        assert_eq!(query["thread_id"], "thread");
        assert_eq!(query["question"], "1");
        assert_eq!(query["request_id"], review.request_id);
        assert_eq!(query["review_hash"], review.review_hash);
        assert_eq!(query["turn_generation"], "9");
        assert_eq!(query["upload_id"], id.to_string());
    }
}

#[tokio::test]
async fn cancelling_a_read_drops_the_transport_future() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    struct Waiting {
        started: Arc<tokio::sync::Notify>,
        dropped: Arc<AtomicBool>,
    }
    struct InFlight(Arc<AtomicBool>);
    impl Drop for InFlight {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    impl Transport for Waiting {
        async fn send(&self, _: WireRequest) -> bruhs_mobile_client::ClientResult<WireResponse> {
            let _guard = InFlight(self.dropped.clone());
            self.started.notify_one();
            std::future::pending().await
        }
    }
    let started = Arc::new(tokio::sync::Notify::new());
    let dropped = Arc::new(AtomicBool::new(false));
    let transport = Waiting {
        started: started.clone(),
        dropped: dropped.clone(),
    };
    let client = HostClient::new(
        host("https://pc.test".into(), Authority::Desktop),
        transport,
        false,
    )
    .unwrap();
    let job = tokio::spawn(async move { client.threads(0).await });
    started.notified().await;
    job.abort();
    assert!(job.await.unwrap_err().is_cancelled());
    assert!(dropped.load(Ordering::SeqCst));
}

#[tokio::test]
async fn catalog_follows_pages_deduplicates_and_checks_progress() {
    use bruhs_mock_http::matchers::query_param;
    for valid in [true, false] {
        let server = MockServer::start().await;
        let client = HostClient::new(
            host(server.uri(), Authority::Desktop),
            HttpsTransport::new().unwrap(),
            true,
        )
        .unwrap();
        for (offset, ids, next) in [
            (0, vec!["a"], Some(1)),
            (1, vec!["a", "b"], if valid { None } else { Some(1) }),
        ] {
            let threads = ids
                .into_iter()
                .map(|id| MobileThread {
                    id: id.into(),
                    title: id.into(),
                    project: String::new(),
                    updated_at_ms: 0,
                    state: MobileThreadState::Idle,
                    needs_answer: false,
                })
                .collect();
            Mock::given(path("/api/mobile/threads"))
                .and(query_param("offset", offset.to_string()))
                .respond_with(
                    ResponseTemplate::new(200).set_body_json(MobileReadReply::Threads(
                        MobileThreadPage {
                            threads,
                            next_offset: next,
                        },
                    )),
                )
                .mount(&server)
                .await;
        }
        let result = client.thread_catalog().await;
        if valid {
            assert_eq!(
                result
                    .unwrap()
                    .iter()
                    .map(|t| t.id.as_str())
                    .collect::<Vec<_>>(),
                ["a", "b"]
            );
        } else {
            assert!(result.is_err());
        }
    }
}
