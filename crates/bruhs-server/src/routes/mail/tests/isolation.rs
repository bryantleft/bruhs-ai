//! INBOX-14: two connected mail accounts stay apart, and a provider that
//! refuses or fails, even one that echoes the request's token back, leaves
//! no credential in a reply or a log line (the server's and the desktop
//! client's, which share this thread's subscriber).
use super::*;
use crate::routes::apps::tests::Logs;

const SECOND_TOKEN: &str = "synthetic-second-mail-token";

/// Answers `route` for the account whose access token is `token` only.
async fn reply_as(fixture: &Fixture, token: &str, route: &str, value: Value) {
    Mock::given(method("GET"))
        .and(path(format!("/gmail/v1/users/me/{route}")))
        .and(header("authorization", format!("Bearer {token}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(value))
        .mount(&fixture.provider)
        .await;
}

/// One account's whole mailbox: its profile and one thread whose body
/// holds `needle`.
async fn mailbox(fixture: &Fixture, token: &str, address: &str, thread: &str, needle: &str) {
    reply_as(
        fixture,
        token,
        "profile",
        json!({"emailAddress": address, "historyId": "100"}),
    )
    .await;
    reply_as(
        fixture,
        token,
        "threads",
        json!({"threads": [{"id": thread}]}),
    )
    .await;
    let body = format!("Private to {address}: {needle}");
    reply_as(
        fixture,
        token,
        &format!("threads/{thread}"),
        json!({"id": thread, "messages": [{"id": format!("{thread}-message"), "threadId": thread,
            "internalDate": "1794652800000", "labelIds": ["INBOX", "UNREAD"],
            "payload": {"mimeType": "text/plain", "headers": [
                {"name": "From", "value": format!("Sender <sender@{thread}.test>")},
                {"name": "To", "value": address},
                {"name": "Subject", "value": format!("Subject {needle}")}],
            "body": {"size": body.len(), "data": URL_SAFE_NO_PAD.encode(&body)}}}]}),
    )
    .await;
}

fn browse(host: &str, query: &str) -> MailBrowseQuery {
    MailBrowseQuery {
        host_id: host.into(),
        query: query.into(),
        filter: bruhs_models::InboxFilter::All,
        page: 0,
        expected_revision: None,
    }
}

/// Two Gmail accounts, each synced once from its own fake mailbox.
async fn two_accounts() -> (
    Fixture,
    bruhs_core::connections::Connections,
    MailSyncResult,
    MailSyncResult,
) {
    let connections =
        bruhs_core::connections::Connections::test_connected(ServiceProvider::Gmail, TOKEN).await;
    connections
        .test_add_account(
            ServiceProvider::Gmail,
            SECOND_TOKEN,
            "second-connection",
            "second-subject",
            "second@example.test",
        )
        .await;
    let fixture = Fixture::with_connections(connections.clone()).await;
    mailbox(
        &fixture,
        TOKEN,
        "you@example.test",
        "thread-a",
        "alpha-needle",
    )
    .await;
    mailbox(
        &fixture,
        SECOND_TOKEN,
        "second@example.test",
        "thread-b",
        "bravo-needle",
    )
    .await;
    let first = fixture.client.sync_gmail(&fixture.request()).await.unwrap();
    let second = fixture
        .client
        .sync_gmail(&second_request(&fixture))
        .await
        .unwrap();
    assert_ne!(first.mailbox_id, second.mailbox_id);
    (fixture, connections, first, second)
}

fn second_request(fixture: &Fixture) -> GmailSyncRequest {
    let mut request = fixture.request();
    request.connection_id = "second-connection".into();
    request
}

#[tokio::test]
async fn two_accounts_mail_stays_in_its_own_mailbox_list_search_and_thread() {
    let (fixture, _connections, first, second) = two_accounts().await;

    let snapshot = fixture.client.mailboxes().await.unwrap();
    let host = snapshot.host_id.clone();
    let mut labels: Vec<_> = snapshot
        .mailboxes
        .iter()
        .map(|mailbox| (mailbox.account_label.as_str(), mailbox.threads))
        .collect();
    labels.sort_unstable();
    assert_eq!(
        labels,
        [("second@example.test", 1), ("you@example.test", 1)]
    );

    for (mine, theirs, own_needle, other_needle, other_thread) in [
        (
            &first.mailbox_id,
            &second.mailbox_id,
            "alpha-needle",
            "bravo-needle",
            "thread-b",
        ),
        (
            &second.mailbox_id,
            &first.mailbox_id,
            "bravo-needle",
            "alpha-needle",
            "thread-a",
        ),
    ] {
        // Everything listed is this account's own.
        let all = fixture
            .client
            .browse_mailbox(mine, &browse(&host, ""))
            .await
            .unwrap();
        assert_eq!(all.total_matches, 1);
        let text = serde_json::to_string(&all).unwrap();
        assert!(text.contains(own_needle) && !text.contains(other_needle));
        // The other account's words find nothing here.
        let search = fixture
            .client
            .browse_mailbox(mine, &browse(&host, other_needle))
            .await
            .unwrap();
        assert_eq!(search.total_matches, 0);
        assert!(search.rows.is_empty());
        // The other account's thread can't be opened through this mailbox.
        assert!(fixture
            .client
            .mail_thread(&host, mine, other_thread)
            .await
            .is_err());
        // Nor can one account sync into the other's mailbox.
        let mut crossed = fixture.request();
        if mine == &second.mailbox_id {
            crossed.connection_id = "second-connection".into();
        }
        crossed.mailbox_id = Some(theirs.clone());
        let response = fixture
            .http
            .post(format!("{}/api/mail/gmail/sync", fixture.base))
            .json(&crossed)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }
    // Neither token ever reaches a reply.
    let listing = fixture
        .http
        .get(format!("{}/api/mail", fixture.base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    for token in [TOKEN, SECOND_TOKEN] {
        assert!(!listing.contains(token));
    }
}

/// Disconnect account removes one account's sign-in and stops its sync;
/// the mail already synced stays on this computer, as the question says,
/// and the other account is untouched.
#[tokio::test]
async fn disconnecting_one_account_stops_its_sync_and_keeps_its_saved_mail() {
    let (fixture, connections, first, second) = two_accounts().await;
    connections
        .disconnect(ServiceProvider::Gmail, "second-connection")
        .await
        .unwrap();
    let before = fixture.provider.received_requests().await.unwrap().len();
    let response = fixture
        .http
        .post(format!("{}/api/mail/gmail/sync", fixture.base))
        .json(&second_request(&fixture))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    // Refused before any provider call: nothing went out as that account.
    assert_eq!(
        fixture.provider.received_requests().await.unwrap().len(),
        before
    );
    // Its row is gone from the connections; the other stays connected.
    let rows = fixture.client.connections().await.unwrap();
    let gmail: Vec<_> = rows
        .iter()
        .filter(|row| row.provider == ServiceProvider::Gmail)
        .collect();
    assert_eq!(gmail.len(), 1);
    assert_eq!(gmail[0].id.as_deref(), Some("synthetic-connection"));
    assert_eq!(
        gmail[0].state,
        bruhs_models::connections::ConnectionState::Connected
    );
    // Its saved mail stays readable here.
    let host = fixture.runtime.host().as_str().to_owned();
    let kept = fixture
        .client
        .browse_mailbox(&second.mailbox_id, &browse(&host, "bravo-needle"))
        .await
        .unwrap();
    assert_eq!(kept.total_matches, 1);
    // The other account still syncs.
    reply_as(&fixture, TOKEN, "history", json!({"historyId": "110"})).await;
    let mut request = fixture.request();
    request.mailbox_id = Some(first.mailbox_id.clone());
    assert!(fixture.client.sync_gmail(&request).await.unwrap().caught_up);

    // Deleting a still-connected mailbox is refused; deleting the disconnected
    // account's cached mail removes its data while leaving the connected one.
    let refused = fixture
        .http
        .delete(format!(
            "{}/api/mail/mailboxes/{}?host_id={host}",
            fixture.base, first.mailbox_id
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    let deleted = fixture
        .http
        .delete(format!(
            "{}/api/mail/mailboxes/{}?host_id={host}",
            fixture.base, second.mailbox_id
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    let mailboxes = fixture.client.mailboxes().await.unwrap();
    assert_eq!(mailboxes.mailboxes.len(), 1);
    assert_eq!(mailboxes.mailboxes[0].mailbox_id, first.mailbox_id);
}

#[tokio::test]
async fn a_provider_that_echoes_the_token_leaves_it_out_of_replies_and_logs() {
    let fixture = Fixture::new().await;
    let logs = Logs::default();
    let _capture = logs.capture();
    let echoed = json!({"error": {"code": 401, "message": format!(
        "Request had invalid authentication credentials: Authorization: Bearer {TOKEN}"
    )}});
    for (status, expected) in [
        (500, StatusCode::SERVICE_UNAVAILABLE),
        (502, StatusCode::SERVICE_UNAVAILABLE),
        (401, StatusCode::FORBIDDEN),
    ] {
        fixture.provider.reset().await;
        Mock::given(method("GET"))
            .and(path("/gmail/v1/users/me/profile"))
            .respond_with(
                ResponseTemplate::new(status)
                    .insert_header("www-authenticate", format!("Bearer realm=\"{TOKEN}\""))
                    .set_body_json(echoed.clone()),
            )
            .mount(&fixture.provider)
            .await;
        // Through the desktop's own client, which logs a failed reply's body.
        let error = fixture
            .client
            .sync_gmail(&fixture.request())
            .await
            .unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains(TOKEN), "{status}: {shown}");
        let response = fixture
            .http
            .post(format!("{}/api/mail/gmail/sync", fixture.base))
            .json(&fixture.request())
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{status}");
        let headers = format!("{:?}", response.headers());
        let body = response.text().await.unwrap();
        for leaked in [TOKEN, "Bearer", "synthetic-refresh"] {
            assert!(!body.contains(leaked), "{status}: {body}");
            assert!(!headers.contains(leaked), "{status}: {headers}");
        }
        // The provider did get the token: it was the provider's to echo.
        assert!(fixture
            .provider
            .received_requests()
            .await
            .unwrap()
            .iter()
            .any(|request| request
                .headers
                .get("authorization")
                .is_some_and(|value| value.to_str().unwrap().ends_with(TOKEN))));
    }
    // The 401 during sync also marks the account NeedsSignIn right away.
    let rows = fixture.client.connections().await.unwrap();
    let gmail: Vec<_> = rows
        .iter()
        .filter(|row| row.provider == ServiceProvider::Gmail)
        .collect();
    assert_eq!(gmail.len(), 1);
    assert_eq!(
        gmail[0].state,
        bruhs_models::connections::ConnectionState::NeedsSignIn
    );
    Logs::refresh();
    let text = logs.text();
    assert!(
        text.contains("request failed"),
        "the capture saw the server's failure lines: {text}"
    );
    for leaked in [TOKEN, "Bearer", "synthetic-refresh", "authorization"] {
        assert!(!text.contains(leaked), "{leaked} logged: {text}");
    }
}
