//! INBOX-19: Inbox search, navigation and input-to-paint with small and
//! large histories, startup from a saved file, and the Email view against a
//! provider server that is down, stalled or slow on 127.0.0.1.
//!
//! Each interval runs from the simulated input to a settled GPUI test frame
//! (handler, layout and paint of the test window). The test platform uses
//! dummy text metrics and no GPU, so these are frame-construction costs, not
//! physical input-to-photon latency. Every timing prints one `INBOX19 {json}`
//! line; run with:
//!
//! ```sh
//! cargo test -p bruhs-desktop --bin bruhs-desktop [--release] inbox_costs -- --ignored --nocapture --test-threads=1
//! ```
use super::super::{
    connected_inbox::ConnectedInbox, load_desktop_state_with_backup, PersistedWorkspaceState,
    RestoredRecords,
};
use super::*;
use crate::server_client::ServerClient;
use bruhs_models::{InboxFilter, MessageDirection, MessageSendState};
use bruhs_ui::zoom::px;
use gpui::{size, Modifiers};
use std::time::Duration;

/// The performance goal's only numeric bar for an interactive frame: one
/// 60 Hz frame (docs/performance-goal-2026-11-09.md, large-record pass).
const FRAME_BUDGET_MS: f64 = 16.7;

#[derive(Clone, Copy)]
struct History {
    label: &'static str,
    conversations: usize,
    /// Every `long_every`th conversation is a long thread.
    long_every: usize,
    long_messages: usize,
    /// Messages in the newest conversation, the one opened as a long thread.
    newest_messages: usize,
}

const SMALL: History = History {
    label: "small-50",
    conversations: 50,
    long_every: 0,
    long_messages: 0,
    newest_messages: 50,
};

const LARGE: History = History {
    label: "large-10k",
    conversations: 10_000,
    long_every: 50,
    long_messages: 100,
    newest_messages: 2_000,
};

fn conversation_id(index: usize) -> String {
    format!("conversation-{index:05}")
}

fn card(index: usize) -> &'static str {
    Box::leak(
        format!(
            "desktop-inbox-card-{}",
            super::super::element_key(&conversation_id(index))
        )
        .into_boxed_str(),
    )
}

/// A deterministic history: three messages per conversation (about 520
/// bytes each), long threads every `long_every`, and the newest
/// conversation with `newest_messages`. A third are read, one in twenty
/// archived, one in fifty snoozed and one in ten important, so every
/// filter has rows. Each message carries a unique `ticket-<conversation>`
/// token for search.
fn history(shape: History) -> Vec<InboxConversation> {
    let base = 1_780_000_000_000_i64;
    (0..shape.conversations)
        .map(|index| {
            let newest = index + 1 == shape.conversations;
            let messages = if newest {
                shape.newest_messages
            } else if shape.long_every > 0 && index % shape.long_every == 0 {
                shape.long_messages
            } else {
                3
            };
            let at = base + i64::try_from(index).unwrap() * 60_000;
            let mut conversation = InboxConversation::new(
                InboxSource::Email,
                format!("Conversation {index:05} about the launch plan"),
                vec![InboxParticipant {
                    id: format!("participant-{index}"),
                    display_name: format!("Person {index}"),
                    address: format!("person-{index}@example.invalid"),
                    person_id: None,
                }],
                at,
            );
            conversation.id = conversation_id(index);
            for message in 0..messages {
                let mut item = InboxMessage::incoming(
                    format!("Person {index}"),
                    format!(
                        "Message {message} in thread {index}: {}ticket-{index:05}-{message}",
                        "Plans, notes and follow-ups for the week. ".repeat(12)
                    ),
                    at + i64::try_from(message).unwrap(),
                );
                item.id = format!("message-{index}-{message}");
                if message % 2 == 1 {
                    item.direction = MessageDirection::Outgoing;
                    item.send_state = MessageSendState::Sent;
                }
                conversation.receive(item);
            }
            conversation.unread = newest || index % 3 != 0;
            conversation.archived = !newest && index % 20 == 7;
            if !newest && index % 50 == 13 {
                conversation.snoozed_until_ms = Some(base * 2);
            }
            if index % 10 == 4 {
                conversation.labels.push("important".into());
            }
            conversation.updated_at_ms = at + i64::try_from(messages).unwrap();
            conversation
        })
        .collect()
}

/// The build the numbers come from. `cargo test --release` needs debug
/// assertions on (tests call debug-only smoke hooks), so an optimized run
/// is labelled by `INBOX19_BUILD`.
fn build() -> String {
    std::env::var("INBOX19_BUILD").unwrap_or_else(|_| {
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
        .to_string()
    })
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Prints one `INBOX19` record: median, p95 and max of `samples`, and
/// whether the p95 is within `budget_ms`.
fn report(history: &str, action: &str, mut samples: Vec<Duration>, budget_ms: Option<f64>) {
    assert!(!samples.is_empty(), "{action}: no samples");
    samples.sort_unstable();
    let n = samples.len();
    let p50 = millis(samples[n / 2]);
    let p95 = millis(samples[(n * 95 / 100).min(n - 1)]);
    let max = millis(samples[n - 1]);
    let pass = budget_ms.map(|budget| p95 <= budget);
    println!(
        "INBOX19 {}",
        serde_json::json!({
            "action": action,
            "history": history,
            "build": build(),
            "n": n,
            "p50_ms": (p50 * 1000.0).round() / 1000.0,
            "p95_ms": (p95 * 1000.0).round() / 1000.0,
            "max_ms": (max * 1000.0).round() / 1000.0,
            "budget_ms": budget_ms,
            "pass": pass,
        })
    );
}

/// From the input to a settled test frame.
fn timed(cx: &mut VisualTestContext, act: impl FnOnce(&mut VisualTestContext)) -> Duration {
    let start = Instant::now();
    act(cx);
    cx.run_until_parked();
    start.elapsed()
}

fn load(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    records: Vec<InboxConversation>,
) {
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.inbox_conversations = records;
        workspace.inbox_filter = InboxFilter::Inbox;
        workspace.open_inbox_view(window, cx);
    });
    cx.run_until_parked();
}

fn set_search(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, text: &str) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.inbox_search_input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
    });
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
}

/// Opening Inbox from another page, then a redraw of the list as it stands.
fn open_and_redraw(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    shape: History,
    runs: usize,
) {
    let mut open = Vec::new();
    for run in 0..runs + 2 {
        workspace.update(cx, |workspace, cx| {
            workspace.active_view = AppView::Calendar;
            cx.notify();
        });
        cx.run_until_parked();
        let sample = timed(cx, |cx| {
            workspace.update_in(cx, |workspace, window, cx| {
                workspace.open_inbox_view(window, cx);
            });
        });
        if run >= 2 {
            open.push(sample);
        }
    }
    report(
        shape.label,
        "open Inbox from another page",
        open,
        Some(FRAME_BUDGET_MS),
    );
    assert!(cx.debug_bounds(card(shape.conversations - 1)).is_some());
    let redraw = (0..runs)
        .map(|_| timed(cx, |cx| workspace.update(cx, |_, cx| cx.notify())))
        .collect();
    report(
        shape.label,
        "redraw the list",
        redraw,
        Some(FRAME_BUDGET_MS),
    );
}

/// One keystroke at a time into the search field, each to its frame.
fn search_typing(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, shape: History) {
    let target = shape.conversations / 2;
    let query = format!("ticket-{target:05}");
    for (label, text) in [
        ("search keystroke, matching query", query.as_str()),
        ("search keystroke, no match", "quartzabsent"),
    ] {
        let mut samples = Vec::new();
        for _round in 0..3 {
            set_search(workspace, cx, "");
            for character in text.chars() {
                let character = character.to_string();
                samples.push(timed(cx, |cx| cx.simulate_input(&character)));
            }
        }
        report(shape.label, label, samples, Some(FRAME_BUDGET_MS));
    }
    // The finished query finds the one conversation deep in its messages.
    set_search(workspace, cx, &query);
    assert!(cx.debug_bounds(card(target)).is_some(), "{query} finds it");
    assert!(cx.debug_bounds(card(target + 1)).is_none());
    let clear = (0..11)
        .map(|_| {
            set_search(workspace, cx, &query);
            timed(cx, |cx| cx.simulate_keystrokes("cmd-a backspace"))
        })
        .collect();
    report(shape.label, "clear search", clear, Some(FRAME_BUDGET_MS));
    set_search(workspace, cx, "");
}

/// Clicking each view in turn: in the docked sidebar, else the page's tabs.
fn filter_switching(cx: &mut VisualTestContext, shape: History) {
    let prefix = if cx.debug_bounds("desktop-inbox-view-Unread").is_some() {
        "desktop-inbox-view-"
    } else {
        "desktop-inbox-filter-"
    };
    let mut samples = Vec::new();
    for _round in 0..4 {
        for filter in [
            InboxFilter::Unread,
            InboxFilter::Snoozed,
            InboxFilter::Archived,
            InboxFilter::All,
            InboxFilter::Inbox,
        ] {
            let selector: &'static str =
                Box::leak(format!("{prefix}{}", filter.label()).into_boxed_str());
            samples.push(timed(cx, |cx| click(cx, selector)));
        }
    }
    report(
        shape.label,
        "switch view (filter)",
        samples,
        Some(FRAME_BUDGET_MS),
    );
}

/// Tab from row to row, then Enter on a row and Back to Inbox.
fn keyboard_rows(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, shape: History) {
    let first = conversation_id(shape.conversations - 1);
    let handle = workspace
        .read_with(cx, |workspace, _| {
            workspace.inbox_row_focus.borrow().get(&first).cloned()
        })
        .expect("the first row's focus handle");
    workspace.update_in(cx, |_, window, cx| handle.focus(window, cx));
    cx.run_until_parked();
    let tabs = (0..20)
        .map(|_| timed(cx, |cx| cx.simulate_keystrokes("tab")))
        .collect();
    report(
        shape.label,
        "Tab to the next row",
        tabs,
        Some(FRAME_BUDGET_MS),
    );
    let focused_row = cx.update(|window, cx| {
        let focused = window.focused(cx);
        workspace
            .read(cx)
            .inbox_row_focus
            .borrow()
            .iter()
            .find_map(|(id, handle)| (focused.as_ref() == Some(handle)).then(|| id.clone()))
    });
    let focused_row = focused_row.expect("Tab stays on the rows");
    assert_ne!(focused_row, first, "Tab moved down the list");
    let mut open = Vec::new();
    let mut back = Vec::new();
    for _ in 0..11 {
        open.push(timed(cx, |cx| {
            let keystroke = gpui::Keystroke::parse("enter").unwrap();
            cx.simulate_event(gpui::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(gpui::KeyUpEvent { keystroke });
        }));
        assert!(matches!(
            workspace.read_with(cx, |workspace, _| workspace.active_view.clone()),
            AppView::ConversationDetail { .. }
        ));
        back.push(timed(cx, |cx| {
            workspace.update_in(cx, |workspace, window, cx| {
                workspace.back_to_inbox(window, cx)
            });
        }));
    }
    report(
        shape.label,
        "Enter on a row (open conversation)",
        open,
        Some(FRAME_BUDGET_MS),
    );
    report(
        shape.label,
        "Back to Inbox (row refocused)",
        back,
        Some(FRAME_BUDGET_MS),
    );
}

/// Clicking rows: ordinary conversations, then the long newest thread and
/// typing a reply in it.
fn open_conversations(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, shape: History) {
    let mut samples = Vec::new();
    for offset in 0..11 {
        // Skip the newest (long) thread and the archived or snoozed ones.
        let index = (2..shape.conversations)
            .map(|back| shape.conversations - back)
            .filter(|index| index % 20 != 7 && index % 50 != 13)
            // The first rows, which a 1280x800 window shows without scrolling.
            .nth(offset % 6)
            .unwrap();
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_inbox_view(window, cx);
            workspace
                .library_pages
                .inbox_scroll
                .set_offset(gpui::Point::default());
        });
        cx.run_until_parked();
        samples.push(timed(cx, |cx| click(cx, card(index))));
        assert_eq!(
            workspace.read_with(cx, |workspace, _| workspace.active_view.clone()),
            AppView::ConversationDetail {
                conversation_id: conversation_id(index)
            }
        );
    }
    report(
        shape.label,
        "click a row (open conversation)",
        samples,
        Some(FRAME_BUDGET_MS),
    );

    let newest = shape.conversations - 1;
    let long = format!(
        "open the newest thread ({} messages)",
        shape.newest_messages
    );
    let mut samples = Vec::new();
    for _ in 0..7 {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_inbox_view(window, cx)
        });
        cx.run_until_parked();
        samples.push(timed(cx, |cx| click(cx, card(newest))));
    }
    report(shape.label, &long, samples, Some(FRAME_BUDGET_MS));
    let label = format!(
        "redraw the newest thread ({} messages)",
        shape.newest_messages
    );
    let redraw = (0..11)
        .map(|_| timed(cx, |cx| workspace.update(cx, |_, cx| cx.notify())))
        .collect();
    report(shape.label, &label, redraw, Some(FRAME_BUDGET_MS));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .inbox_reply_input
            .update(cx, |input, cx| input.focus(window, cx));
    });
    cx.run_until_parked();
    let typing = "Friday works for me."
        .chars()
        .map(|character| {
            let character = character.to_string();
            timed(cx, |cx| cx.simulate_input(&character))
        })
        .collect();
    let label = format!(
        "reply keystroke in the newest thread ({} messages)",
        shape.newest_messages
    );
    report(shape.label, &label, typing, Some(FRAME_BUDGET_MS));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .inbox_reply_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        workspace.open_inbox_view(window, cx);
    });
    cx.run_until_parked();
}

/// The UI-thread part of a save: the snapshot taken after the debounce.
fn save_snapshot(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, shape: History) {
    let samples = (0..11)
        .map(|_| {
            let start = Instant::now();
            workspace.read_with(cx, |workspace, cx| black_box(workspace.snapshot(cx)));
            start.elapsed()
        })
        .collect();
    report(
        shape.label,
        "save snapshot on the UI thread",
        samples,
        Some(FRAME_BUDGET_MS),
    );
}

fn run_actions(cx: &mut TestAppContext, shape: History) {
    let (workspace, cx) = fixture(cx);
    let records = history(shape);
    load(&workspace, cx, records);
    open_and_redraw(&workspace, cx, shape, 11);
    search_typing(&workspace, cx, shape);
    filter_switching(cx, shape);
    keyboard_rows(&workspace, cx, shape);
    open_conversations(&workspace, cx, shape);
    save_snapshot(&workspace, cx, shape);
}

#[gpui::test]
#[ignore = "INBOX-19 timings; see the module docs for the command"]
fn inbox_costs_small_history(cx: &mut TestAppContext) {
    run_actions(cx, SMALL);
}

#[gpui::test]
#[ignore = "INBOX-19 timings; see the module docs for the command"]
fn inbox_costs_large_history(cx: &mut TestAppContext) {
    run_actions(cx, LARGE);
}

/// Only the conversation steps on the large history: opening rows, the
/// 2,000-message thread, and replying in it.
#[gpui::test]
#[ignore = "INBOX-19 timings; see the module docs for the command"]
fn inbox_costs_large_thread(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    load(&workspace, cx, history(LARGE));
    open_conversations(&workspace, cx, LARGE);
}

/// Startup: read the saved file, build the workspace and draw its first
/// frame; then the first Inbox frame.
#[gpui::test]
#[ignore = "INBOX-19 timings; see the module docs for the command"]
fn inbox_costs_startup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().unwrap());
    });
    let files = bruhs_os::temp::tempdir().unwrap();
    for shape in [SMALL, LARGE] {
        let path = files.path().join(format!("{}.json", shape.label));
        let state = PersistedWorkspaceState {
            inbox_conversations: history(shape),
            ..Default::default()
        };
        std::fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
        let bytes = std::fs::metadata(&path).unwrap().len();
        let mut launch = Vec::new();
        let mut first_inbox = Vec::new();
        for _ in 0..5 {
            let mut app = cx.clone();
            let start = Instant::now();
            let loaded = load_desktop_state_with_backup(&path);
            let captured = Rc::new(RefCell::new(None));
            let capture = captured.clone();
            let (_, window) = app.add_window_view(move |window, cx| {
                let workspace = cx.new(|cx| {
                    Workspace::from_loaded_state(
                        loaded,
                        window,
                        cx,
                        RestoredRecords::take_from_persisted,
                        Workspace::restore_threads,
                    )
                });
                *capture.borrow_mut() = Some(workspace.clone());
                bruhs_ui::Root::new(workspace, window, cx)
            });
            window.run_until_parked();
            launch.push(start.elapsed());
            let workspace = captured.borrow().clone().unwrap();
            assert_eq!(
                workspace.read_with(window, |workspace, _| workspace.inbox_conversations.len()),
                shape.conversations,
                "every conversation loads"
            );
            first_inbox.push(timed(window, |cx| {
                workspace.update_in(cx, |workspace, window, cx| {
                    workspace.open_inbox_view(window, cx);
                });
            }));
            assert!(window.debug_bounds(card(shape.conversations - 1)).is_some());
            window.update(|window, _| window.remove_window());
            window.run_until_parked();
        }
        let label = format!("{} ({bytes} byte state file)", shape.label);
        report(
            &label,
            "startup: read file, build workspace, first frame",
            launch,
            None,
        );
        report(
            &label,
            "startup: first Inbox frame",
            first_inbox,
            Some(FRAME_BUDGET_MS),
        );
    }
}

/// A raw TCP listener that accepts and never answers: a provider link that
/// is up but stalled.
fn stalled_server() -> (
    String,
    std::thread::JoinHandle<()>,
    std::sync::mpsc::Sender<()>,
) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let worker = std::thread::spawn(move || {
        let mut held = Vec::new();
        loop {
            if stopped.try_recv().is_ok() {
                return;
            }
            if let Ok((stream, _)) = listener.accept() {
                held.push(stream);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    (base, worker, stop)
}

/// An HTTP server that answers the mail routes after `delay`: a slow link.
fn slow_server(
    delay: Duration,
) -> (
    String,
    std::thread::JoinHandle<()>,
    std::sync::mpsc::Sender<()>,
) {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let worker = std::thread::spawn(move || loop {
        if stopped.try_recv().is_ok() {
            return;
        }
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        std::thread::spawn(move || {
            stream.set_nonblocking(false).unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0; 4096];
            while !bytes.windows(4).any(|part| part == b"\r\n\r\n") {
                let size = stream.read(&mut buffer).unwrap();
                if size == 0 {
                    return;
                }
                bytes.extend_from_slice(&buffer[..size]);
            }
            let request = String::from_utf8_lossy(&bytes).to_string();
            let path = request
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_string();
            let body = if path == "/api/mail" {
                serde_json::json!({"host_id": "host-a", "mailboxes": [{
                    "mailbox_id": "mailbox-a", "provider": "gmail",
                    "last_connection_id": "generation", "account_label": "you@example.test",
                    "revision": 1, "threads": 0, "drafts": 0
                }]})
            } else {
                serde_json::json!({"host_id": "host-a", "mailbox_id": "mailbox-a",
                    "revision": 1, "page": 0, "total_matches": 0, "rows": []})
            };
            std::thread::sleep(delay);
            let body = body.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        });
    });
    (base, worker, stop)
}

/// Runs the test window while real time passes, redrawing every few
/// milliseconds; returns each redraw's interval and whether `done` held.
fn redraw_while(
    workspace: &Entity<Workspace>,
    mail: &Entity<ConnectedInbox>,
    cx: &mut VisualTestContext,
    limit: Duration,
    done: impl Fn(&ConnectedInbox) -> bool,
) -> (Vec<Duration>, Option<Duration>) {
    let start = Instant::now();
    let mut samples = Vec::new();
    while start.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(10));
        samples.push(timed(cx, |cx| workspace.update(cx, |_, cx| cx.notify())));
        if mail.read_with(cx, |view, _| done(view)) {
            return (samples, Some(start.elapsed()));
        }
    }
    (samples, None)
}

/// The Email view against a provider server that refuses connections, one
/// that accepts and never answers, and one that answers after 1.5 s. The
/// window keeps drawing within a frame while each request is out, and
/// local Inbox search stays live beside it.
#[gpui::test]
#[ignore = "INBOX-19 timings; see the module docs for the command"]
fn inbox_costs_impaired_provider(cx: &mut TestAppContext) {
    // Real sockets and the real Tokio clock; GPUI's fake clock stays put.
    cx.executor().allow_parking();
    let (workspace, cx) = fixture(cx);
    load(&workspace, cx, history(LARGE));
    let mail = workspace.read_with(cx, |workspace, _| workspace.connected_inbox.clone());
    let refused = (
        "down (connection refused)",
        "http://127.0.0.1:9".to_string(),
    );
    let (stalled_base, stalled_worker, stop_stalled) = stalled_server();
    let (slow_base, slow_worker, stop_slow) = slow_server(Duration::from_millis(1500));
    for (label, base, limit) in [
        (refused.0, refused.1, Duration::from_secs(5)),
        (
            "stalled (accepts, never answers)",
            stalled_base,
            Duration::from_secs(3),
        ),
        ("slow (1.5 s per reply)", slow_base, Duration::from_secs(8)),
    ] {
        let history = format!("{} + provider {label}", LARGE.label);
        mail.update(cx, |view, _| {
            view.set_test_client(ServerClient::new(&base, &base).unwrap());
        });
        let open = timed(cx, |cx| {
            workspace.update(cx, |workspace, cx| workspace.open_connected_inbox(cx));
        });
        // A refused connection can fail before the open's frame is done.
        assert!(
            label.starts_with("down") || mail.read_with(cx, |view, _| view.test_loading()),
            "the request is still out after the open's frame"
        );
        report(
            &history,
            "open the Email view",
            vec![open],
            Some(FRAME_BUDGET_MS),
        );
        // Back to the imported list while the request is out: local search
        // still answers each key within a frame.
        workspace.update(cx, |workspace, cx| {
            workspace.inbox_mail_visible = false;
            cx.notify();
        });
        set_search(&workspace, cx, "");
        let typing = "ticket-05000"
            .chars()
            .map(|character| {
                let character = character.to_string();
                timed(cx, |cx| cx.simulate_input(&character))
            })
            .collect();
        report(
            &history,
            "local search keystroke while the request is out",
            typing,
            Some(FRAME_BUDGET_MS),
        );
        set_search(&workspace, cx, "");
        workspace.update(cx, |workspace, cx| {
            workspace.inbox_mail_visible = true;
            cx.notify();
        });
        cx.run_until_parked();
        let (redraws, finished) =
            redraw_while(&workspace, &mail, cx, limit, |view| !view.test_loading());
        report(
            &history,
            "redraw while the request is out",
            redraws,
            Some(FRAME_BUDGET_MS),
        );
        let outcome = mail.read_with(cx, |view, _| view.test_error().map(str::to_owned));
        println!(
            "INBOX19 {}",
            serde_json::json!({
                "action": "provider outcome",
                "history": history,
                "build": build(),
                "settled_after_ms": finished.map(millis),
                "still_loading": finished.is_none(),
                "error": outcome,
            })
        );
        match label {
            "stalled (accepts, never answers)" => assert!(finished.is_none(), "still waiting"),
            _ => assert!(finished.is_some(), "{label} settles"),
        }
        if label.starts_with("down") {
            assert!(outcome.is_some(), "a refused connection says so");
        }
        if label.starts_with("slow") {
            assert!(outcome.is_none(), "a slow reply still arrives");
        }
        // Leave the Email view; the next server gets a fresh view state.
        workspace.update(cx, |workspace, cx| {
            workspace.inbox_mail_visible = false;
            cx.notify();
        });
        mail.update(cx, |view, _| view.reset_test_requests());
        cx.run_until_parked();
    }
    stop_stalled.send(()).unwrap();
    stop_slow.send(()).unwrap();
    stalled_worker.join().unwrap();
    slow_worker.join().unwrap();
}

/// Bounded mounting with 10,000 conversations: the list draws one page of
/// rows, and every conversation stays reachable by paging and by search.
#[gpui::test]
fn ten_thousand_conversations_draw_one_page_and_stay_reachable(cx: &mut TestAppContext) {
    use bruhs_models::INBOX_PAGE_SIZE;
    let shape = History {
        label: "bounded-10k",
        conversations: 10_000,
        long_every: 0,
        long_messages: 0,
        newest_messages: 3,
    };
    let (workspace, cx) = fixture(cx);
    workspace.update(cx, |workspace, cx| {
        workspace.inbox_filter = InboxFilter::All;
        cx.notify();
    });
    load(&workspace, cx, {
        let mut records = history(shape);
        for record in &mut records {
            record.archived = false;
            record.snoozed_until_ms = None;
        }
        records
    });
    workspace.update(cx, |workspace, cx| {
        workspace.inbox_filter = InboxFilter::All;
        cx.notify();
    });
    cx.run_until_parked();
    let drawn = |cx: &mut VisualTestContext| {
        (0..shape.conversations)
            .filter(|index| cx.debug_bounds(card(*index)).is_some())
            .count()
    };
    assert_eq!(drawn(cx), INBOX_PAGE_SIZE, "one page of rows is drawn");
    assert!(cx.debug_bounds(card(9_999)).is_some());
    assert!(cx.debug_bounds(card(9_999 - INBOX_PAGE_SIZE)).is_none());
    // Paging reaches the oldest conversation, with its whole history.
    click(cx, "desktop-inbox-next");
    cx.run_until_parked();
    assert!(cx.debug_bounds(card(9_999 - INBOX_PAGE_SIZE)).is_some());
    let last_page = shape.conversations.div_ceil(INBOX_PAGE_SIZE) - 2;
    workspace.update(cx, |workspace, cx| {
        workspace.inbox_page = last_page;
        cx.notify();
    });
    cx.run_until_parked();
    click(cx, "desktop-inbox-next");
    cx.run_until_parked();
    assert!(cx.debug_bounds("desktop-inbox-next").is_some());
    assert_eq!(
        drawn(cx),
        INBOX_PAGE_SIZE,
        "the last page draws only its rows"
    );
    workspace.update(cx, |workspace, cx| {
        workspace.library_pages.inbox_scroll.scroll_to_bottom();
        cx.notify();
    });
    cx.run_until_parked();
    click(cx, card(0));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.active_view,
            AppView::ConversationDetail {
                conversation_id: conversation_id(0)
            }
        );
        let oldest = workspace
            .inbox_conversations
            .iter()
            .find(|conversation| conversation.id == conversation_id(0))
            .unwrap();
        assert_eq!(oldest.messages.len(), 3, "no message is dropped");
    });
    // Search finds a conversation from the middle by its last message.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_inbox_view(window, cx)
    });
    set_search(&workspace, cx, "ticket-04321-2");
    assert!(cx.debug_bounds(card(4_321)).is_some());
    assert_eq!(drawn(cx), 1);
}

fn leaked(selector: String) -> &'static str {
    Box::leak(selector.into_boxed_str())
}

/// Rows out of view draw empty at the same height, keeping their name and
/// Tab stop, so the list neither jumps nor loses rows; scrolling draws the
/// rows that come into view.
#[gpui::test]
fn rows_out_of_view_keep_their_place_and_draw_when_scrolled_to(cx: &mut TestAppContext) {
    use bruhs_models::INBOX_PAGE_SIZE;
    let shape = History {
        label: "rows-100",
        conversations: INBOX_PAGE_SIZE,
        long_every: 0,
        long_messages: 0,
        newest_messages: 3,
    };
    let (workspace, cx) = fixture(cx);
    let mut records = history(shape);
    for record in &mut records {
        record.archived = false;
        record.snoozed_until_ms = None;
    }
    load(&workspace, cx, records);
    workspace.update(cx, |workspace, cx| {
        workspace.inbox_filter = InboxFilter::All;
        cx.notify();
    });
    cx.run_until_parked();
    let bodies: Vec<&'static str> = (0..shape.conversations)
        .map(|index| {
            leaked(format!(
                "desktop-inbox-card-body-{}",
                super::super::element_key(&conversation_id(index))
            ))
        })
        .collect();
    let drawn = |cx: &mut VisualTestContext| {
        bodies
            .iter()
            .filter(|body| cx.debug_bounds(body).is_some())
            .count()
    };
    let heights = |cx: &mut VisualTestContext| {
        (0..shape.conversations)
            .map(|index| {
                cx.debug_bounds(card(index))
                    .unwrap_or_else(|| panic!("row {index} keeps its place"))
                    .size
                    .height
            })
            .collect::<Vec<_>>()
    };
    let uniform = |heights: &[gpui::Pixels]| {
        heights
            .iter()
            .all(|height| (*height - heights[0]).abs() < gpui::px(0.5))
    };
    // The newest row is first.
    let first = shape.conversations - 1;
    assert!(
        cx.debug_bounds(bodies[first]).is_some(),
        "the first row is drawn"
    );
    assert!(
        cx.debug_bounds(bodies[0]).is_none(),
        "the last row waits out of view"
    );
    let top = drawn(cx);
    assert!(
        top < shape.conversations / 2,
        "only rows in view are laid out, not {top} of {}",
        shape.conversations
    );
    assert!(
        uniform(&heights(cx)),
        "empty rows are as tall as drawn ones"
    );

    workspace.update(cx, |workspace, cx| {
        workspace.library_pages.inbox_scroll.scroll_to_bottom();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds(bodies[0]).is_some(),
        "scrolling draws the last row"
    );
    assert!(cx.debug_bounds(bodies[first]).is_none());
    assert!(drawn(cx) < shape.conversations / 2);
    assert!(uniform(&heights(cx)));

    // Tab walks the rows in order through the empty ones.
    workspace.update(cx, |workspace, cx| {
        workspace
            .library_pages
            .inbox_scroll
            .set_offset(gpui::Point::default());
        cx.notify();
    });
    cx.run_until_parked();
    let handle = workspace
        .read_with(cx, |workspace, _| {
            workspace
                .inbox_row_focus
                .borrow()
                .get(&conversation_id(first))
                .cloned()
        })
        .expect("the first row's focus handle");
    workspace.update_in(cx, |_, window, cx| handle.focus(window, cx));
    cx.run_until_parked();
    for _ in 0..40 {
        cx.simulate_keystrokes("tab");
    }
    let focused = cx.update(|window, cx| {
        let focused = window.focused(cx);
        workspace
            .read(cx)
            .inbox_row_focus
            .borrow()
            .iter()
            .find_map(|(id, handle)| (focused.as_ref() == Some(handle)).then(|| id.clone()))
    });
    assert_eq!(focused, Some(conversation_id(first - 40)));
}

/// A 2,000-message thread lays out the messages in view, not all of them,
/// and scrolling reaches its last message.
#[gpui::test]
fn a_long_thread_lays_out_the_messages_in_view_and_reaches_its_last(cx: &mut TestAppContext) {
    let shape = History {
        label: "thread-2000",
        conversations: 1,
        long_every: 0,
        long_messages: 0,
        newest_messages: 2_000,
    };
    let (workspace, cx) = fixture(cx);
    load(&workspace, cx, history(shape));
    click(cx, card(0));
    cx.run_until_parked();
    let messages: Vec<&'static str> = (0..shape.newest_messages)
        .map(|index| leaked(format!("desktop-inbox-message-{index}")))
        .collect();
    let drawn = |cx: &mut VisualTestContext| {
        messages
            .iter()
            .filter(|message| cx.debug_bounds(message).is_some())
            .count()
    };
    assert!(
        cx.debug_bounds(messages[0]).is_some(),
        "the thread opens at its top"
    );
    let top = drawn(cx);
    assert!(top > 0 && top < 100, "{top} messages laid out on opening");
    let last = shape.newest_messages - 1;
    // Each pass measures more messages, so the end settles in a few.
    for _ in 0..6 {
        if cx.debug_bounds(messages[last]).is_some() {
            break;
        }
        workspace.update(cx, |workspace, cx| {
            workspace
                .library_pages
                .conversation_scroll
                .scroll_to_bottom();
            cx.notify();
        });
        cx.run_until_parked();
    }
    assert!(
        cx.debug_bounds(messages[last]).is_some(),
        "scrolling reaches the last message"
    );
    assert!(cx.debug_bounds(messages[0]).is_none());
    let bottom = drawn(cx);
    assert!(bottom < 100, "{bottom} messages laid out at the end");
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.inbox_conversations[0].messages.len(),
            shape.newest_messages,
            "no message is dropped"
        );
    });
}
