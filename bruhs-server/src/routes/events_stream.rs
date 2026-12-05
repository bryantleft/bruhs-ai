//! GET /api/events/stream (`bruhs_models::api::live_events`) — the web app's one live connection.
//!
//! Browsers allow six HTTP/1.1 connections per host, and the plain
//! `http://localhost` server is HTTP/1.1. One stream per source (tasks,
//! calendar, meetings) took half of them per tab, so a second tab stalled
//! every other request. This stream carries those sources and other app
//! notifications, with each frame named by its source.
//!
//! `?resume=true` (`RESUME_QUERY`) marks a reopen (after an error, or a page
//! restored from the back/forward cache). Google sync tokens advance once any
//! subscriber has the changes, so another tab or the desktop may have taken
//! calendar events this client missed; a reopen asks for a full calendar
//! resync, which replays the sync window (the client applies it idempotently).

use crate::sse::{Event, KeepAlive, Sse};
use axum::{
    extract::{Query, State},
    http::HeaderMap,
};
use bruhs_core::AppState;
#[cfg(unix)]
use bruhs_models::api::live_events::WORKSPACE_BRIDGE;
use bruhs_models::api::live_events::{CALENDAR, MEETINGS, REACTIVE, TASKS, USAGE};
use futures_core::Stream;
use futures_util::stream::select;
use futures_util::StreamExt as _;
use std::{convert::Infallible, sync::Arc};

use super::{calendar_events_stream, meetings_stream, tasks};

#[derive(Debug, Default, serde::Deserialize)]
pub struct StreamQuery {
    /// This client had the stream open before and may have missed events.
    #[serde(default)]
    resume: bool,
}

/// GET /api/events/stream. Its `reactive` frames carry owner card details
/// only for the owner's own pages (final review BC I1).
pub async fn get_events_stream(
    State(state): State<Arc<AppState>>,
    State(config): State<Arc<crate::config::Config>>,
    headers: HeaderMap,
    #[cfg(unix)] relay: Option<axum::Extension<crate::workspace_relay::WorkspaceRelay>>,
    Query(query): Query<StreamQuery>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let owner = config.access.owner_request(&headers);
    let events = events(state, query.resume, owner);
    // Every stream opens with its relay ID (`workspace_relay`); an MCP
    // workspace session bound to it ends when the stream closes.
    #[cfg(unix)]
    let events = select(
        events,
        named(
            relay_frames(relay.map(|axum::Extension(relay)| relay)),
            WORKSPACE_BRIDGE,
        ),
    );
    Sse::new(events).keep_alive(KeepAlive::default())
}

#[cfg(unix)]
fn relay_frames(
    relay: Option<crate::workspace_relay::WorkspaceRelay>,
) -> impl Stream<Item = Result<Event, Infallible>> {
    bruhs_stream::generate(|out| async move {
        let Some(frames) = relay
            .as_ref()
            .and_then(crate::workspace_relay::WorkspaceRelay::attach)
        else {
            return;
        };
        let mut frames = std::pin::pin!(frames);
        while let Some(frame) = frames.next().await {
            match Event::default().json_data(&frame) {
                Ok(event) => out.emit(Ok(event)).await,
                Err(error) => {
                    tracing::warn!("A workspace relay frame could not be encoded: {error}")
                }
            }
        }
    })
}

fn events(
    state: Arc<AppState>,
    resume: bool,
    owner: bool,
) -> impl Stream<Item = Result<Event, Infallible>> {
    let tasks = named(tasks::task_snapshots(state.registry().clone()), TASKS);
    let meetings = named(
        meetings_stream::bridge(state.subscribe_meeting_events()),
        MEETINGS,
    );
    // Subscribed before the resync is requested, so the replay reaches it.
    let calendar = named(
        calendar_events_stream::event_stream(state.clone()),
        CALENDAR,
    );
    let reactive = named(reactive_signals(state.reactive().cloned(), owner), REACTIVE);
    let usage = named(usage_changes(owner), USAGE);
    if resume {
        state.google_calendar().force_full_sync();
    }
    // `select` alternates between its sides and ends when both have, like
    // tokio-stream's `merge`, so this polls the sources in the order the
    // `.merge` chain did (bench/async-parity checks the five-way chain).
    select(
        select(select(select(tasks, calendar), meetings), reactive),
        usage,
    )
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

fn named(
    frames: impl Stream<Item = Result<Event, Infallible>>,
    name: &'static str,
) -> impl Stream<Item = Result<Event, Infallible>> {
    frames.map(move |frame| frame.map(|event| event.event(name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;

    /// A connection opens with a task snapshot and both handshakes, each
    /// under its own name, so one client can route them.
    #[tokio::test]
    async fn one_connection_carries_every_source() {
        let state = Arc::new(AppState::new());
        let config = crate::config::Config::from_settings(crate::config::Settings {
            port: Some("0"),
            ..Default::default()
        })
        .unwrap();
        let mut body = get_events_stream(
            State(state),
            State(Arc::new(config)),
            HeaderMap::new(),
            #[cfg(unix)]
            None,
            Query(StreamQuery::default()),
        )
        .await
        .into_response()
        .into_body()
        .into_data_stream();
        let mut text = String::new();
        while [TASKS, CALENDAR, MEETINGS, USAGE]
            .iter()
            .any(|name| !text.contains(&format!("event: {name}\n")))
        {
            let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), body.next())
                .await
                .expect("frame before timeout")
                .expect("stream still open")
                .expect("frame");
            text.push_str(&String::from_utf8_lossy(&chunk));
        }
        let frames: Vec<&str> = text.split("\n\n").collect();
        let usage = frames
            .iter()
            .find(|frame| frame.lines().any(|line| line == "event: usage"))
            .and_then(|frame| frame.lines().find_map(|line| line.strip_prefix("data: ")));
        let revision: String = serde_json::from_str(usage.expect("usage handshake")).unwrap();
        assert!(revision.len() == 16 && revision.bytes().all(|byte| byte.is_ascii_hexdigit()));
        for (name, data) in [
            ("tasks", "[]"),
            ("calendar", r#"{"kind":"stream_opened"}"#),
            ("meetings", r#"{"kind":"stream_opened"}"#),
        ] {
            assert!(
                frames.iter().any(|frame| {
                    let lines: Vec<&str> = frame.lines().collect();
                    lines.contains(&format!("event: {name}").as_str())
                        && lines.contains(&format!("data: {data}").as_str())
                }),
                "no {name} frame in {text}"
            );
        }
    }

    /// Only a reopen asks for a calendar replay; a first open does not cost
    /// a full Google listing.
    #[tokio::test]
    async fn only_a_reopen_requests_a_full_calendar_resync() {
        let state = Arc::new(AppState::new());
        drop(events(state.clone(), false, true));
        assert!(!state.google_calendar().full_sync_pending());
        drop(events(state.clone(), true, true));
        assert!(state.google_calendar().full_sync_pending());
    }

    /// The query the web app sends on a reopen must parse; a rejected one
    /// fails every reopen with 400 and the tab never reconnects.
    #[test]
    fn the_client_resume_query_parses() {
        use bruhs_models::api::live_events::{PATH, RESUME_QUERY};
        let uri: axum::http::Uri = format!("{PATH}?{RESUME_QUERY}").parse().unwrap();
        let Query(query) = Query::<StreamQuery>::try_from_uri(&uri).unwrap();
        assert!(query.resume);
        let uri: axum::http::Uri = PATH.parse().unwrap();
        let Query(query) = Query::<StreamQuery>::try_from_uri(&uri).unwrap();
        assert!(!query.resume);
    }
}
