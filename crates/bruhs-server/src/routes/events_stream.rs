//! GET /api/events/stream (`bruhs_models::api::live_events`): saved usage
//! revisions for the server's own usage page (`agent_extensions.html`).

use crate::sse::{Event, KeepAlive, Sse};
use axum::{
    extract::{RawQuery, State},
    http::HeaderMap,
};
use bruhs_models::api::live_events::USAGE;
use futures_core::Stream;
use futures_util::StreamExt as _;
use std::{convert::Infallible, sync::Arc};

/// GET /api/events/stream: one `usage` frame on open, then one whenever
/// saved usage changes. Only the owner's own pages receive frames; the
/// page's `EventSource` sends the owner token as `?owner=` (BNLE-91).
pub async fn get_events_stream(
    State(config): State<Arc<crate::config::Config>>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let owner = config.access.owner_stream(&headers, query.as_deref());
    Sse::new(usage_changes(owner).map(|frame| frame.map(|event| event.event(USAGE))))
        .keep_alive(KeepAlive::default())
}

fn usage_changes(owner: bool) -> impl Stream<Item = Result<Event, Infallible>> {
    bruhs_stream::generate(|out| async move {
        use bruhs_core::agent_extensions::{directory, watch_usage_at};
        if !owner {
            return;
        }
        let Ok(root) = directory() else {
            return;
        };
        let mut changes = watch_usage_at(root);
        while let Some(version) = changes.next().await {
            if let Ok(event) = Event::default().json_data(version) {
                out.emit(Ok(event)).await;
            }
        }
    })
}

/// Agent update counts: one frame on open, then one per change (coalesced).
/// Without `owner`, owner card details are left out of each frame.
pub(crate) fn reactive_signals(
    runtime: Option<bruhs_core::reactive::ReactiveRuntime>,
    owner: bool,
) -> impl Stream<Item = Result<Event, Infallible>> {
    bruhs_stream::generate(|out| async move {
        let Some(runtime) = runtime else {
            return;
        };
        let mut changes = runtime.watch_changes();
        let mut previous = None;
        loop {
            let signal = runtime.outbox_signal().await.map(|signal| {
                if owner {
                    signal
                } else {
                    signal.without_owner_details()
                }
            });
            match signal {
                Ok(signal) if previous.as_ref() != Some(&signal) => {
                    if let Ok(event) = Event::default().json_data(&signal) {
                        out.emit(Ok(event)).await;
                    }
                    previous = Some(signal);
                }
                Ok(_) => {}
                Err(error) => tracing::warn!("Agent update counts are unavailable: {error}"),
            }
            if changes.changed().await.is_err() {
                return;
            }
            // Many changes land together when a run finishes.
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            changes.borrow_and_update();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;

    /// A connection opens with the saved usage revision under its name.
    #[tokio::test]
    async fn a_connection_opens_with_the_usage_revision() {
        let config =
            crate::config::Config::from_settings(crate::config::Settings { port: Some("0") })
                .unwrap();
        let query = format!("owner={}", config.access.owner_header().1);
        let mut body = get_events_stream(
            State(Arc::new(config)),
            HeaderMap::new(),
            RawQuery(Some(query)),
        )
        .await
        .into_response()
        .into_body()
        .into_data_stream();
        let mut text = String::new();
        while !text.contains("\n\n") {
            let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), body.next())
                .await
                .expect("frame before timeout")
                .expect("stream still open")
                .expect("frame");
            text.push_str(&String::from_utf8_lossy(&chunk));
        }
        let frame = text.split("\n\n").next().unwrap();
        assert!(frame.lines().any(|line| line == "event: usage"), "{text}");
        let data = frame
            .lines()
            .find_map(|line| line.strip_prefix("data: "))
            .expect("usage handshake");
        let revision: String = serde_json::from_str(data).unwrap();
        assert!(revision.len() == 16 && revision.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    /// BNLE-91: a stream opened without this launch's token (another
    /// process with no `Origin`, a stale token) gets no frame.
    #[tokio::test]
    async fn a_connection_without_the_owner_token_gets_nothing() {
        for query in [None, Some(format!("owner={}", "0".repeat(64)))] {
            let config =
                crate::config::Config::from_settings(crate::config::Settings { port: Some("0") })
                    .unwrap();
            let mut body =
                get_events_stream(State(Arc::new(config)), HeaderMap::new(), RawQuery(query))
                    .await
                    .into_response()
                    .into_body()
                    .into_data_stream();
            let first =
                tokio::time::timeout(std::time::Duration::from_millis(300), body.next()).await;
            assert!(
                !matches!(&first, Ok(Some(Ok(chunk))) if String::from_utf8_lossy(chunk).contains("event: usage")),
                "{first:?}"
            );
        }
    }
}
