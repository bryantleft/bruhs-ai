//! INBOX-18 for the local Inbox (docs/inbox-completion-2026-11-13.md):
//! quitting while a change waits to be written, and a newer edit made while
//! an older save is on disk. Each runs through GPUI test frames on a real
//! state file and restarts from it.

use super::launch::{init, launch, quit, saved};
use super::*;
use bruhs_models::{InboxConversation, InboxMessage, InboxParticipant, InboxSource};

fn conversation(id: &str, subject: &str, sender: &str, at: i64) -> InboxConversation {
    let mut conversation = InboxConversation::new(
        InboxSource::Email,
        subject,
        vec![InboxParticipant {
            id: format!("participant-{id}"),
            display_name: sender.into(),
            address: String::new(),
            person_id: None,
        }],
        at,
    );
    conversation.id = id.into();
    conversation.receive(InboxMessage::incoming(sender, format!("{subject}?"), at));
    conversation
}

fn card(id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-inbox-card-{}",
        crate::views::workspace::element_key(id)
    ))
}

fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    click_debug_selector(cx, selector);
    cx.run_until_parked();
}

fn open(workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext, id: &'static str) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_inbox_view(window, cx);
    });
    cx.run_until_parked();
    click(cx, card(id));
}

fn type_reply(workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext, text: &str) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.inbox_reply_input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
        });
    });
}

fn stored(path: &std::path::Path, id: &str) -> InboxConversation {
    load_desktop_state_from_path(path)
        .expect("a readable state file")
        .expect("a state file")
        .inbox_conversations
        .into_iter()
        .find(|conversation| conversation.id == id)
        .expect("the conversation")
}

/// Quitting (Command Q) right after Save draft and Archive, before the
/// save's short batching delay is over, still writes both: the next launch
/// has the draft in the reply box and the conversation archived.
#[gpui::test]
async fn quitting_right_after_a_change_still_saves_it(cx: &mut gpui::TestAppContext) {
    init(cx);
    let files = bruhs_os::temp::tempdir().expect("a temporary directory");
    let path = files.path().join("state.json");
    let app = cx.clone();
    let mut relaunch = cx.clone();
    let (workspace, cx) = launch(cx, &path);
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.inbox_conversations = vec![conversation("lunch", "Lunch plans", "Ada", 2)];
        workspace.persist_and_notify(cx);
    });
    saved(&workspace, cx).await;
    open(&workspace, cx, "lunch");
    saved(&workspace, cx).await;

    type_reply(&workspace, cx, "Friday works");
    workspace.update(cx, |workspace, cx| {
        workspace.save_inbox_draft(cx);
        // What Archive does.
        workspace.inbox_conversations[0].set_archived(true);
        workspace.persist_and_notify(cx);
    });
    workspace.read_with(cx, |workspace, _| {
        assert!(
            !workspace.save_status.is_saved(),
            "the change is still waiting to be written"
        );
    });
    // The app quits before the batching delay ends.
    app.quit();

    let lunch = stored(&path, "lunch");
    assert_eq!(lunch.draft_body(), "Friday works");
    assert!(lunch.archived, "the archive was written too");

    let (restarted, cx) = launch(&mut relaunch, &path);
    restarted.read_with(cx, |workspace, cx| {
        let lunch = workspace
            .inbox_conversations
            .iter()
            .find(|conversation| conversation.id == "lunch")
            .expect("the conversation");
        assert_eq!(lunch.draft_body(), "Friday works");
        assert!(lunch.archived);
        assert_eq!(
            workspace.inbox_reply_input.read(cx).value().as_ref(),
            "Friday works",
            "the conversation left open reopens with its draft"
        );
    });
}

/// A draft saved again while the earlier save is still being written keeps
/// the newer text: the older write, landing late, does not replace it, and
/// a restart has the newer draft and the read state set after it.
#[gpui::test]
async fn a_newer_draft_saved_during_an_older_write_wins(cx: &mut gpui::TestAppContext) {
    init(cx);
    let files = bruhs_os::temp::tempdir().expect("a temporary directory");
    let path = files.path().join("state.json");
    let mut relaunch = cx.clone();
    let (workspace, cx) = launch(cx, &path);
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.inbox_conversations = vec![conversation("lunch", "Lunch plans", "Ada", 2)];
        workspace.persist_and_notify(cx);
    });
    saved(&workspace, cx).await;
    open(&workspace, cx, "lunch");
    saved(&workspace, cx).await;

    // The older save's batch: its snapshot and generation, taken as the
    // writer takes them. Its write has not landed yet.
    type_reply(&workspace, cx, "Older text");
    let older = workspace.update(cx, |workspace, cx| {
        workspace.save_inbox_draft(cx);
        let generation = workspace
            .persistence
            .latest_generation
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
            + 1;
        (
            workspace.snapshot(cx),
            workspace.persistence.clone(),
            generation,
        )
    });
    type_reply(&workspace, cx, "Newer text, written last");
    workspace.update(cx, |workspace, cx| {
        workspace.save_inbox_draft(cx);
        // What Mark unread does.
        workspace.inbox_conversations[0].mark_read(false);
        workspace.persist_and_notify(cx);
    });
    saved(&workspace, cx).await;
    // The older write lands last.
    let (state, coordinator, generation) = older;
    assert_eq!(
        state.inbox_conversations[0].draft_body(),
        "Older text",
        "the older batch holds the older text"
    );
    crate::views::workspace::persistence::save_desktop_state(
        Some(path.clone()),
        state,
        coordinator,
        generation,
    )
    .expect("the late write is set aside, not failed");

    let lunch = stored(&path, "lunch");
    assert_eq!(lunch.draft_body(), "Newer text, written last");
    assert!(lunch.unread, "the change made after the older save is kept");
    quit(&workspace, cx);

    let (restarted, cx) = launch(&mut relaunch, &path);
    restarted.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.inbox_reply_input.read(cx).value().as_ref(),
            "Newer text, written last"
        );
    });
}

/// Pressing Log reply twice (a repeated click or Command Enter) logs the
/// reply once, and a restart shows one logged reply.
#[gpui::test]
async fn logging_a_reply_twice_logs_it_once(cx: &mut gpui::TestAppContext) {
    init(cx);
    let files = bruhs_os::temp::tempdir().expect("a temporary directory");
    let path = files.path().join("state.json");
    let mut relaunch = cx.clone();
    let (workspace, cx) = launch(cx, &path);
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.inbox_conversations = vec![conversation("lunch", "Lunch plans", "Ada", 2)];
        workspace.persist_and_notify(cx);
    });
    saved(&workspace, cx).await;
    open(&workspace, cx, "lunch");
    type_reply(&workspace, cx, "See you Friday");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.send_inbox_draft(window, cx);
        workspace.send_inbox_draft(window, cx);
    });
    click(cx, "desktop-inbox-log-reply");
    saved(&workspace, cx).await;
    let logged = |conversation: &InboxConversation| {
        conversation
            .messages
            .iter()
            .filter(|message| message.body == "See you Friday")
            .count()
    };
    assert_eq!(logged(&stored(&path, "lunch")), 1);
    quit(&workspace, cx);

    let (restarted, cx) = launch(&mut relaunch, &path);
    restarted.read_with(cx, |workspace, _| {
        assert_eq!(logged(&workspace.inbox_conversations[0]), 1);
    });
}

fn reply(workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext) -> String {
    workspace.read_with(cx, |workspace, cx| {
        workspace.inbox_reply_input.read(cx).value().to_string()
    })
}

fn draft(workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext, id: &str) -> String {
    workspace.read_with(cx, |workspace, _| {
        workspace
            .inbox_conversations
            .iter()
            .find(|conversation| conversation.id == id)
            .expect("the conversation")
            .draft_body()
            .to_owned()
    })
}

/// Types into the reply box the way a person does: with it focused.
fn type_focused(workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext, text: &str) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.inbox_reply_input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_value(text, window, cx);
        });
    });
    cx.run_until_parked();
}

/// INBOX-18: reply text never saved with Save draft becomes the
/// conversation's draft when another conversation opens, when the reply
/// loses focus going back to the list, and when the app quits with the
/// conversation open. Leaving without a change leaves the conversation as it
/// was.
#[gpui::test]
async fn unsaved_reply_text_survives_leaving_and_quitting(cx: &mut gpui::TestAppContext) {
    init(cx);
    let files = bruhs_os::temp::tempdir().expect("a temporary directory");
    let path = files.path().join("state.json");
    let app = cx.clone();
    let mut relaunch = cx.clone();
    let (workspace, cx) = launch(cx, &path);
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.inbox_conversations = vec![
            conversation("lunch", "Lunch plans", "Ada", 2),
            conversation("trip", "Trip", "Grace", 1),
        ];
        workspace.persist_and_notify(cx);
    });
    saved(&workspace, cx).await;

    // Another conversation opens: the first keeps its text.
    open(&workspace, cx, "lunch");
    type_reply(&workspace, cx, "Friday works");
    open(&workspace, cx, "trip");
    assert_eq!(draft(&workspace, cx, "lunch"), "Friday works");
    assert_eq!(reply(&workspace, cx), "", "the trip has no draft");

    // Back to the list with the reply focused: the trip keeps its text.
    // Focus events need an active window.
    cx.update(|window, _| window.activate_window());
    type_focused(&workspace, cx, "Window seat");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.back_to_inbox(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(draft(&workspace, cx, "trip"), "Window seat");

    // Opening and leaving without typing changes nothing.
    let updated = |workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace
                .inbox_conversations
                .iter()
                .find(|conversation| conversation.id == "trip")
                .expect("the trip")
                .updated_at_ms
        })
    };
    let before = updated(&workspace, cx);
    open(&workspace, cx, "trip");
    assert_eq!(reply(&workspace, cx), "Window seat");
    type_focused(&workspace, cx, "Window seat");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.back_to_inbox(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        updated(&workspace, cx),
        before,
        "an unchanged reply is not saved again"
    );

    // Quitting with a conversation open writes its text.
    open(&workspace, cx, "lunch");
    assert_eq!(reply(&workspace, cx), "Friday works");
    type_reply(&workspace, cx, "Friday works, 1pm");
    app.quit();
    assert_eq!(stored(&path, "lunch").draft_body(), "Friday works, 1pm");
    assert_eq!(stored(&path, "trip").draft_body(), "Window seat");

    let (restarted, cx) = launch(&mut relaunch, &path);
    assert_eq!(
        reply(&restarted, cx),
        "Friday works, 1pm",
        "the conversation left open reopens with its text"
    );
}
