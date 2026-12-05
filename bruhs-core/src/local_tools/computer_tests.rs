use std::{path::Path, sync::Arc, time::Duration};

use bruhs_models::crew::{
    handed_back_note, ACTION_STOPPED, ACTION_TIMED_OUT, CLOSED_BY_OWNER, COMPUTERS_FULL,
    COMPUTER_OFF_DENIAL, FILL_FAILED, FILL_MAY_HAVE_RUN, LIVE_VIEW_ENDED, LOCAL_HOST_DENIAL,
    LOGIN_WRONG_ORIGIN, NOT_FOR_BRUHS, OWNER_HAS_COMPUTER, PAGE_CHANGED, PAGE_UNKNOWN,
    SCREENSHOT_AFTER_FILL, SELECTOR_AFTER_FILL, SUBMIT_ONLY_SIGNS_IN, TAKE_CONTROL_FIRST,
    TURN_ON_IN_SETTINGS, USE_THE_WINDOW, VAULT_FOR_BRUHS,
};
use bruhs_models::local_tools::{
    BrowserAction, ComputerInput, ComputerRequest, Control, GrantRequest, MouseButton, MouseKind,
    SecretRef, ToolReply, ToolScope,
};
use bruhs_models::vault::SecretField;

use super::{BruhComputer, FakePages, FillValue, LocalToolsHost};
use crate::local_tools::{screencast::fake_chrome::FakeChrome, ComputerWatch, ToolError};

/// A bruh whose profile is `<home>/bruhs/<id>/browser`.
fn bruh_in(home: &Path, id: &str) -> BruhComputer {
    BruhComputer {
        agent_id: id.into(),
        name: id.to_uppercase(),
        paused: false,
        profile_dir: home.join("bruhs").join(id).join("browser"),
    }
}

fn navigate(url: &str) -> BrowserAction {
    BrowserAction::Navigate { url: url.into() }
}

/// Lets spawned tasks run, without moving a paused clock.
async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

/// Waits for `check`, failing after a few seconds of real time.
async fn eventually(mut check: impl FnMut() -> bool) {
    for _ in 0..500 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the condition never held");
}

#[tokio::test]
async fn sync_turns_computers_on_and_off() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    assert_eq!(host.computer_state("a").await.unwrap().session_id, None);
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    let launch = &fake.launches()[0];
    assert!(
        launch.headless
            && launch.url == "about:blank"
            && launch.profile_dir.ends_with("bruhs/a/browser")
    );
    assert!(host.computer_state("a").await.unwrap().session_id.is_some());
    host.sync_bruhs(vec![]).await;
    assert_eq!(fake.closes("a"), 1);
    assert_eq!(
        host.bruh_command("a", BrowserAction::Snapshot)
            .await
            .unwrap_err()
            .to_string(),
        COMPUTER_OFF_DENIAL
    );
    assert!(matches!(
        host.computer_state("a").await,
        Err(ToolError::NotFound(message)) if message == TURN_ON_IN_SETTINGS
    ));
}

/// Where the guard can't read this computer's addresses or recover a
/// crashed profile (off Unix), a Computer says so and never launches.
#[tokio::test]
async fn a_system_without_the_guard_opens_no_bruh_browser() {
    use bruhs_models::crew::COMPUTER_UNSUPPORTED;
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages_refusing(COMPUTER_UNSUPPORTED);
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    let state = host.computer_state("a").await.unwrap();
    assert_eq!(state.error.as_deref(), Some(COMPUTER_UNSUPPORTED));
    assert!(state.unsupported, "the apps learn it from the state");
    assert!(matches!(
        host.open_computer("a").await,
        Err(ToolError::Unavailable(message)) if message == COMPUTER_UNSUPPORTED
    ));
    assert_eq!(
        host.bruh_command("a", BrowserAction::Snapshot)
            .await
            .unwrap_err()
            .to_string(),
        COMPUTER_UNSUPPORTED
    );
    assert!(fake.launches().is_empty());
    let state = host.computer_state("a").await.unwrap();
    assert_eq!(state.error.as_deref(), Some(COMPUTER_UNSUPPORTED));
    assert!(state.unsupported);
    // The production host refuses exactly off Unix.
    assert_eq!(
        super::platform_refusal(),
        (!cfg!(unix)).then_some(COMPUTER_UNSUPPORTED)
    );
}

#[tokio::test]
async fn a_bruh_browser_starts_on_first_use_and_reopens_at_its_last_url() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    assert!(fake.launches().is_empty(), "syncing starts no browser");
    assert!(!host.computer_state("a").await.unwrap().unsupported);
    host.bruh_command("a", navigate("https://a.test/x"))
        .await
        .unwrap();
    assert_eq!(
        host.computer_state("a").await.unwrap().url.as_deref(),
        Some("https://a.test/x")
    );
    let closed = host.close_computer("a").await.unwrap();
    assert_eq!(closed.session_id, None);
    assert_eq!(fake.closes("a"), 1);
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    let launches = fake.launches();
    assert_eq!(launches.len(), 2);
    assert_eq!(launches[1].url, "https://a.test/x");
    assert_eq!(
        fake.actions("a"),
        [navigate("https://a.test/x"), BrowserAction::Snapshot]
    );
}

#[tokio::test]
async fn bruhs_cannot_script_read_logs_or_reach_this_computer() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    for action in [
        BrowserAction::Evaluate {
            expression: "document.cookie".into(),
        },
        BrowserAction::Console,
        BrowserAction::Network,
    ] {
        let error = host.bruh_command("a", action).await.unwrap_err();
        assert!(
            matches!(&error, ToolError::Refused(message) if message == NOT_FOR_BRUHS),
            "{error:?}"
        );
    }
    let error = host
        .bruh_command("a", navigate("http://localhost:3000"))
        .await
        .unwrap_err();
    assert!(
        matches!(&error, ToolError::Refused(message) if message == LOCAL_HOST_DENIAL),
        "{error:?}"
    );
    let error = host
        .bruh_command("a", BrowserAction::ClickAt { x: 5000.0, y: 10.0 })
        .await
        .unwrap_err();
    assert!(matches!(error, ToolError::Invalid(_)), "{error:?}");
    assert!(fake.launches().is_empty());
    assert!(fake.actions("a").is_empty());
}

#[tokio::test]
async fn at_most_four_bruh_browsers_run_at_once() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    let ids = ["a", "b", "c", "d", "e"];
    host.sync_bruhs(ids.iter().map(|id| bruh_in(home.path(), id)).collect())
        .await;
    for id in &ids[..4] {
        host.open_computer(id).await.unwrap();
    }
    let error = host.open_computer("e").await.unwrap_err();
    assert!(
        matches!(&error, ToolError::Refused(message) if message == COMPUTERS_FULL),
        "{error:?}"
    );
    assert_eq!(
        host.computer_state("e").await.unwrap().error.as_deref(),
        Some(COMPUTERS_FULL)
    );
    host.close_computer("a").await.unwrap();
    let opened = host.open_computer("e").await.unwrap();
    assert!(opened.session_id.is_some());
    assert_eq!(opened.error, None);
    assert_eq!(fake.launches().len(), 5);
}

#[tokio::test]
async fn concurrent_first_uses_never_open_a_fifth_browser() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    let ids = ["a", "b", "c", "d", "e", "f"];
    host.sync_bruhs(ids.iter().map(|id| bruh_in(home.path(), id)).collect())
        .await;
    let results = futures_util::future::join_all(
        ids.iter()
            .map(|id| host.bruh_command(id, BrowserAction::Snapshot)),
    )
    .await;
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 4);
    assert_eq!(fake.launches().len(), 4);
}

#[tokio::test(start_paused = true)]
async fn an_idle_browser_closes_after_ten_minutes_unless_watched_or_held() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    let reaper = host.start_idle_reaper();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    tokio::time::advance(Duration::from_secs(9 * 60)).await;
    settle().await;
    assert!(host.computer_state("a").await.unwrap().session_id.is_some());
    assert_eq!(fake.closes("a"), 0);
    tokio::time::advance(Duration::from_secs(2 * 60)).await;
    settle().await;
    assert_eq!(host.computer_state("a").await.unwrap().session_id, None);
    assert_eq!(fake.closes("a"), 1);
    reaper.abort();
}

/// The owner takes control of an idle open page just as the reaper looks:
/// the page stays open for them.
#[tokio::test(start_paused = true)]
async fn the_reaper_never_closes_a_page_the_owner_just_took() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    tokio::time::advance(Duration::from_secs(11 * 60)).await;
    // Between the reaper's first look and its page lock, as Take control
    // on an open page takes no lock.
    *host.computers.before_reap.lock().unwrap() =
        Some(Box::new(|slot| slot.set_control(Control::Owner, None)));
    host.close_idle().await;
    assert_eq!(fake.closes("a"), 0);
    let state = host.computer_state("a").await.unwrap();
    assert!(state.session_id.is_some());
    assert_eq!(state.control, Control::Owner);
}

/// A failed step isn't use: a bruh retrying a broken page doesn't keep its
/// browser from closing when idle.
#[tokio::test(start_paused = true)]
async fn a_failed_step_doesnt_keep_the_browser_awake() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    tokio::time::advance(Duration::from_secs(9 * 60)).await;
    fake.fail_next_action("a");
    assert!(host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .is_err());
    tokio::time::advance(Duration::from_secs(2 * 60)).await;
    host.close_idle().await;
    assert_eq!(fake.closes("a"), 1);
}

/// A page whose target ended (a crash, or a page that closed itself) while
/// Chrome lives on is closed, and the next step reopens it where it was.
#[tokio::test]
async fn a_dead_page_reopens_on_the_next_step() {
    use bruhs_models::crew::BROWSER_PAGE_STOPPED;
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", navigate("https://a.test/x"))
        .await
        .unwrap();
    fake.kill_target("a");
    let error = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), BROWSER_PAGE_STOPPED);
    assert_eq!(fake.closes("a"), 1);
    assert_eq!(host.computer_state("a").await.unwrap().session_id, None);
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    let launches = fake.launches();
    assert_eq!(launches.len(), 2);
    assert_eq!(launches[1].url, "https://a.test/x");
    // The owner's input reopens a page that died between steps too.
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    fake.kill_target("a");
    assert!(host.owner_input("a", ComputerInput::Reload).await.is_err());
    host.owner_input("a", ComputerInput::Reload).await.unwrap();
    assert_eq!(fake.launches().len(), 3);
}

/// A step that acts (a click on something that closes the page, say) may
/// have landed before the page died, so the bruh isn't told to repeat it.
#[tokio::test]
async fn a_page_that_dies_during_a_step_that_acts_says_it_may_have_run() {
    use bruhs_models::crew::{BROWSER_PAGE_CLOSED_DURING_STEP, BROWSER_PAGE_STOPPED};
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", navigate("https://a.test/x"))
        .await
        .unwrap();
    for action in [
        BrowserAction::Click {
            selector: "#close".into(),
        },
        navigate("https://a.test/y"),
    ] {
        fake.kill_target("a");
        let error = host.bruh_command("a", action).await.unwrap_err();
        assert_eq!(error.to_string(), BROWSER_PAGE_CLOSED_DURING_STEP);
        host.bruh_command("a", BrowserAction::Snapshot)
            .await
            .unwrap();
    }
    assert!(!BROWSER_PAGE_CLOSED_DURING_STEP.contains("try"));
    // A read changes nothing, so it can simply be tried again.
    fake.kill_target("a");
    let error = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), BROWSER_PAGE_STOPPED);
}

#[tokio::test(start_paused = true)]
async fn the_idle_reaper_ends_with_its_host() {
    let (host, _fake) = LocalToolsHost::with_fake_pages();
    let reaper = host.start_idle_reaper();
    drop(host);
    tokio::time::timeout(Duration::from_secs(40), reaper)
        .await
        .expect("the reaper holds no strong reference")
        .unwrap();
}

#[tokio::test]
async fn stop_interrupts_a_pending_action_and_keeps_the_browser() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.open_computer("a").await.unwrap();
    let _held = fake.hold_next_action("a");
    let click = BrowserAction::Click {
        selector: "#go".into(),
    };
    let pending = tokio::spawn({
        let host = Arc::clone(&host);
        let click = click.clone();
        async move { host.bruh_command("a", click).await }
    });
    eventually(|| fake.actions("a").len() == 1).await;
    let mut paused = bruh_in(home.path(), "a");
    paused.paused = true;
    host.sync_bruhs(vec![paused.clone()]).await;
    let error = pending.await.unwrap().unwrap_err();
    assert_eq!(error.to_string(), ACTION_STOPPED);
    assert_eq!(fake.closes("a"), 0);
    assert_eq!(
        fake.releases("a"),
        1,
        "a cut-off click lets go of the button"
    );
    assert!(host.computer_state("a").await.unwrap().session_id.is_some());
    // Paused, the bruh can't act; resumed, it can.
    host.sync_bruhs(vec![paused]).await;
    assert_eq!(
        host.bruh_command("a", click.clone())
            .await
            .unwrap_err()
            .to_string(),
        ACTION_STOPPED
    );
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", click).await.unwrap();
    assert_eq!(fake.launches().len(), 1);
}

#[tokio::test]
async fn turning_computer_off_ends_a_pending_action_and_closes_the_browser() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.open_computer("a").await.unwrap();
    let _held = fake.hold_next_action("a");
    let pending = tokio::spawn({
        let host = Arc::clone(&host);
        async move { host.bruh_command("a", BrowserAction::Snapshot).await }
    });
    eventually(|| fake.actions("a").len() == 1).await;
    host.sync_bruhs(vec![]).await;
    assert_eq!(fake.closes("a"), 1);
    assert_eq!(fake.closed_with_tree("a"), [true]);
    let error = pending.await.unwrap().unwrap_err();
    assert!(
        matches!(&error, ToolError::Refused(message) if message == COMPUTER_OFF_DENIAL),
        "{error:?}"
    );
}

#[tokio::test]
async fn each_bruh_has_its_own_profile_and_bruh_grants_stay_out_of_verification() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a"), bruh_in(home.path(), "b")])
        .await;
    host.open_computer("a").await.unwrap();
    host.open_computer("b").await.unwrap();
    let launches = fake.launches();
    assert_eq!(launches.len(), 2);
    assert_ne!(launches[0].profile_dir, launches[1].profile_dir);
    assert!(launches
        .iter()
        .all(|launch| launch.profile_dir.join("Cookies").exists()));
    let snapshot = host.snapshot().await.unwrap();
    assert!(!snapshot
        .grants
        .iter()
        .any(|grant| grant.principal.starts_with("bruh:")));
    assert!(
        snapshot.browsers.is_empty(),
        "bruh pages stay out of Verification"
    );
    let error = host
        .grant(GrantRequest {
            principal: "bruh:a".into(),
            scope: ToolScope::Browser,
        })
        .unwrap_err();
    assert!(
        matches!(&error, ToolError::Invalid(message) if message == TURN_ON_IN_SETTINGS),
        "{error:?}"
    );
    assert!(host.snapshot().await.unwrap().grants.is_empty());
}

#[tokio::test]
async fn a_bruh_session_belongs_to_its_bruh_grant() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    let state = host.open_computer("a").await.unwrap();
    let launch = &fake.launches()[0];
    assert_eq!(launch.agent_id, "a");
    let (principal, grant_id) = host.bruh_grant("a").unwrap();
    assert_eq!(principal, "bruh:a");
    assert_eq!(launch.grant_id, grant_id);
    assert_eq!(fake.session("a").unwrap().grant_id, grant_id);
    assert_eq!(
        state.session_id,
        fake.session("a").map(|session| session.id)
    );
    // A thread route can't reach a bruh grant.
    assert!(host.require(&grant_id, ToolScope::Browser).is_err());
}

#[tokio::test]
async fn the_page_url_comes_from_the_open_page() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    assert_eq!(host.page_url("a").await, None);
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", navigate("https://a.test/1"))
        .await
        .unwrap();
    fake.set_url("a", "https://a.test/2");
    assert_eq!(
        host.page_url("a").await.as_deref(),
        Some("https://a.test/2")
    );
    host.close_computer("a").await.unwrap();
    assert_eq!(
        host.page_url("a").await.as_deref(),
        Some("https://a.test/2")
    );
}

#[tokio::test]
async fn an_open_page_that_does_not_answer_is_on_an_unknown_page() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", navigate("https://a.test/1"))
        .await
        .unwrap();
    // The page answers nothing now; where it was last doesn't count.
    fake.close_window("a");
    assert_eq!(host.page_url("a").await, None);
}

#[tokio::test]
async fn bruh_input_runs_only_on_the_page_it_was_allowed_on() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", navigate("https://shop.test/cart"))
        .await
        .unwrap();
    let click = || BrowserAction::Click {
        selector: "#buy".into(),
    };
    let allowed_on = Some("https://shop.test/");
    host.bruh_command_on("a", click(), allowed_on)
        .await
        .unwrap();
    // The page moved itself to GitHub after the gate looked.
    fake.set_url("a", "https://github.com/o/r/pull/1");
    let refused = |result: Result<_, ToolError>| matches!(result, Err(ToolError::Refused(message)) if message == PAGE_CHANGED);
    assert!(refused(
        host.bruh_command_on("a", click(), allowed_on).await
    ));
    // Reads and navigation don't act on the page, so they still run.
    host.bruh_command_on("a", BrowserAction::Snapshot, allowed_on)
        .await
        .unwrap();
    // Input allowed on GitHub runs there.
    host.bruh_command_on("a", click(), Some("https://github.com/o/r"))
        .await
        .unwrap();
    // Input allowed on a page nobody could name says so.
    let unknown = |result: Result<_, ToolError>| matches!(result, Err(ToolError::Refused(message)) if message == PAGE_UNKNOWN);
    assert!(unknown(host.bruh_command_on("a", click(), None).await));
    // A page that doesn't say where it is takes no input.
    fake.close_window("a");
    assert!(unknown(
        host.bruh_command_on("a", click(), Some("https://github.com/o/r"))
            .await
    ));
    let clicks = fake
        .actions("a")
        .into_iter()
        .filter(|action| *action == click())
        .count();
    assert_eq!(clicks, 2);
}

#[tokio::test]
async fn the_command_route_can_repeat_the_hosts_refusals() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    let evaluate = BrowserAction::Evaluate {
        expression: "1".into(),
    };
    let refusal = |result: Result<(), ToolError>| match result {
        Err(ToolError::Refused(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert_eq!(
        refusal(host.check_bruh_command("a", &BrowserAction::Snapshot)),
        COMPUTER_OFF_DENIAL
    );
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    assert_eq!(
        refusal(host.check_bruh_command("a", &evaluate)),
        NOT_FOR_BRUHS
    );
    assert_eq!(
        refusal(host.check_bruh_command("a", &navigate("http://127.0.0.1:1"))),
        LOCAL_HOST_DENIAL
    );
    assert!(matches!(
        host.check_bruh_command("a", &BrowserAction::ClickAt { x: 5000.0, y: 1.0 }),
        Err(ToolError::Invalid(_))
    ));
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    assert_eq!(
        refusal(host.check_bruh_command("a", &BrowserAction::Snapshot)),
        OWNER_HAS_COMPUTER
    );
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    host.check_bruh_command("a", &BrowserAction::Snapshot)
        .unwrap();
    host.sync_bruhs(vec![BruhComputer {
        paused: true,
        ..bruh_in(home.path(), "a")
    }])
    .await;
    assert_eq!(
        refusal(host.check_bruh_command("a", &BrowserAction::Snapshot)),
        ACTION_STOPPED
    );
    // Checking runs nothing.
    assert!(fake.actions("a").is_empty());
}

#[tokio::test]
async fn a_proxy_the_guard_cannot_use_stops_the_launch() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages_and_network(|| {
        Err(ToolError::Unavailable(
            super::super::network::SOCKS_UNSUPPORTED.into(),
        ))
    });
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    let error = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), super::super::network::SOCKS_UNSUPPORTED);
    assert!(fake.launches().is_empty());
    let state = host.computer_state("a").await.unwrap();
    assert_eq!(
        state.error.as_deref(),
        Some(super::super::network::SOCKS_UNSUPPORTED)
    );
    assert_eq!(state.session_id, None);
}

#[tokio::test]
async fn close_all_closes_every_bruh_browser() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a"), bruh_in(home.path(), "b")])
        .await;
    host.open_computer("a").await.unwrap();
    host.open_computer("b").await.unwrap();
    host.close_all().await;
    assert_eq!((fake.closes("a"), fake.closes("b")), (1, 1));
    // Nothing opens after shutdown, so no profile folder comes back.
    let error = host.open_computer("a").await.unwrap_err();
    assert!(
        matches!(&error, ToolError::Refused(message) if message == COMPUTER_OFF_DENIAL),
        "{error:?}"
    );
    assert!(host
        .bruh_command("b", BrowserAction::Snapshot)
        .await
        .is_err());
    assert_eq!(fake.launches().len(), 2);
}

fn press(x: f64, y: f64) -> ComputerInput {
    ComputerInput::Mouse {
        kind: MouseKind::Down,
        x,
        y,
        button: MouseButton::Left,
        clicks: 1,
        modifiers: 0,
    }
}

#[tokio::test]
async fn taking_control_refuses_the_bruh_until_hand_back() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.computer_request("a", ComputerRequest::Open)
        .await
        .unwrap();
    let mut changes = host.control_changes("a").unwrap();
    let held = host
        .computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    assert_eq!(held.control, Control::Owner);
    assert_eq!(changes.borrow_and_update().control, Control::Owner);
    let error = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap_err();
    assert!(
        matches!(&error, ToolError::Refused(message) if message == OWNER_HAS_COMPUTER),
        "{error:?}"
    );
    assert!(fake.actions("a").is_empty());
    host.owner_input("a", press(10.0, 10.0)).await.unwrap();
    assert_eq!(fake.inputs("a"), [press(10.0, 10.0)]);
    let back = host
        .computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    assert_eq!(back.control, Control::Bruh);
    let error = host.owner_input("a", press(10.0, 10.0)).await.unwrap_err();
    assert_eq!(error.to_string(), TAKE_CONTROL_FIRST);
    assert_eq!(fake.inputs("a").len(), 1, "nothing after hand back");
    assert!(changes.has_changed().unwrap());
    assert_eq!(changes.borrow_and_update().control, Control::Bruh);
    assert_eq!(
        fake.launches().len(),
        1,
        "a headless hand back keeps the page"
    );
    assert!(host.control_changes("b").is_none());
}

#[tokio::test]
async fn taking_control_lets_an_action_in_flight_finish() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.open_computer("a").await.unwrap();
    let held = fake.hold_next_action("a");
    let pending = tokio::spawn({
        let host = Arc::clone(&host);
        async move { host.bruh_command("a", BrowserAction::Snapshot).await }
    });
    eventually(|| fake.actions("a").len() == 1).await;
    let state = host
        .computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    assert_eq!(state.control, Control::Owner);
    held.notify_one();
    pending.await.unwrap().unwrap();
}

#[tokio::test]
async fn an_input_after_hand_back_is_refused_once_with_the_note() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.computer_request("a", ComputerRequest::Open)
        .await
        .unwrap();
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    fake.set_url("a", "https://a.test/after");
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    let click = || BrowserAction::Click {
        selector: "#go".into(),
    };
    let error = host.bruh_command("a", click()).await.unwrap_err();
    assert!(matches!(error, ToolError::Invalid(_)), "{error:?}");
    assert_eq!(error.to_string(), handed_back_note("https://a.test/after"));
    assert!(!fake.actions("a").contains(&click()));
    host.bruh_command("a", click()).await.unwrap();
    assert_eq!(fake.actions("a"), [click()]);
    // A read runs and carries the note; the input after it runs.
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    fake.set_url("a", "https://a.test/again");
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    let reply = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    assert_eq!(
        reply.value["note"],
        handed_back_note("https://a.test/again")
    );
    assert_eq!(reply.value["ok"], true);
    host.bruh_command("a", click()).await.unwrap();
    let later = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    assert!(later.value.get("note").is_none(), "the note is read once");
    assert_eq!(
        fake.actions("a"),
        [
            click(),
            BrowserAction::Snapshot,
            click(),
            BrowserAction::Snapshot
        ]
    );
}

#[tokio::test]
async fn owner_input_needs_control_and_stays_in_bounds() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    assert!(matches!(
        host.owner_input("a", press(1.0, 1.0)).await,
        Err(ToolError::NotFound(message)) if message == TURN_ON_IN_SETTINGS
    ));
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.computer_request("a", ComputerRequest::Open)
        .await
        .unwrap();
    let error = host.owner_input("a", press(10.0, 10.0)).await.unwrap_err();
    assert_eq!(error.to_string(), TAKE_CONTROL_FIRST);
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    let error = host
        .owner_input(
            "a",
            ComputerInput::Navigate {
                url: "http://localhost:1".into(),
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&error, ToolError::Refused(message) if message == LOCAL_HOST_DENIAL),
        "{error:?}"
    );
    let error = host
        .owner_input("a", press(1281.0, 10.0))
        .await
        .unwrap_err();
    assert!(matches!(error, ToolError::Invalid(_)), "{error:?}");
    assert!(fake.inputs("a").is_empty());
    assert!(fake.actions("a").is_empty());
}

#[tokio::test]
async fn open_in_a_window_relaunches_headed_on_the_same_profile_and_back() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", navigate("https://a.test"))
        .await
        .unwrap();
    let window = host
        .computer_request("a", ComputerRequest::OpenWindow)
        .await
        .unwrap();
    assert_eq!(fake.closes("a"), 1);
    let launches = fake.launches();
    assert_eq!(launches.len(), 2);
    assert!(!launches[1].headless);
    assert_eq!(launches[1].profile_dir, launches[0].profile_dir);
    assert_eq!(launches[1].url, "https://a.test");
    assert!(
        launches[1].proxy.ip().is_loopback() && launches[1].proxy.port() != 0,
        "the window goes through a network guard too: {}",
        launches[1].proxy
    );
    assert_eq!((window.control, window.headed), (Control::Owner, true));
    assert_eq!(window.session_id, fake.session("a").map(|s| s.id));
    let error = host.owner_input("a", press(10.0, 10.0)).await.unwrap_err();
    assert_eq!(error.to_string(), USE_THE_WINDOW);
    assert!(fake.inputs("a").is_empty());
    let error = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), OWNER_HAS_COMPUTER);
    fake.set_url("a", "https://a.test/signed-in");
    let back = host
        .computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    assert_eq!(fake.closes("a"), 2);
    let launches = fake.launches();
    assert_eq!(launches.len(), 3);
    assert!(launches[2].headless);
    assert_eq!(launches[2].profile_dir, launches[0].profile_dir);
    assert_eq!(launches[2].url, "https://a.test/signed-in");
    assert_eq!((back.control, back.headed), (Control::Bruh, false));
    assert!(back.session_id.is_some());
    let reply = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    assert_eq!(
        reply.value["note"],
        handed_back_note("https://a.test/signed-in")
    );
}

#[tokio::test]
async fn a_failed_read_keeps_the_note_for_the_next_call() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    fake.set_url("a", "https://a.test/after");
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    fake.fail_next_action("a");
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap_err();
    let reply = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    assert_eq!(
        reply.value["note"],
        handed_back_note("https://a.test/after")
    );
}

#[tokio::test]
async fn a_window_closed_by_hand_hands_back_where_the_owner_ended_up() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.bruh_command("a", navigate("https://a.test"))
        .await
        .unwrap();
    host.computer_request("a", ComputerRequest::OpenWindow)
        .await
        .unwrap();
    // The owner signs in; the window's page is never asked where it is.
    fake.browse_window("a", "https://a.test/signed-in");
    let mut changes = host.control_changes("a").unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        changes.wait_for(|state| state.url.as_deref() == Some("https://a.test/signed-in")),
    )
    .await
    .expect("the address follows the window")
    .unwrap();
    fake.close_window("a");
    let state = tokio::time::timeout(
        Duration::from_secs(5),
        changes.wait_for(|state| state.control == Control::Bruh),
    )
    .await
    .expect("a closed window is handed back")
    .unwrap()
    .clone();
    assert!(!state.headed);
    assert!(state.session_id.is_some());
    let launches = fake.launches();
    assert_eq!(launches.len(), 3);
    assert!(launches[2].headless);
    assert_eq!(launches[2].profile_dir, launches[0].profile_dir);
    assert_eq!(launches[2].url, "https://a.test/signed-in");
    assert_eq!(fake.closes("a"), 2, "the dead window is closed too");
    let reply = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    assert_eq!(
        reply.value["note"],
        handed_back_note("https://a.test/signed-in")
    );
    // An older window's feed ending changes nothing.
    host.computer_request("a", ComputerRequest::OpenWindow)
        .await
        .unwrap();
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    settle().await;
    assert_eq!(fake.launches().len(), 5);
    assert_eq!(
        host.computer_state("a").await.unwrap().control,
        Control::Bruh
    );
}

#[tokio::test]
async fn a_failed_window_leaves_control_where_it_was() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    fake.fail_next_launch("a");
    let error = host
        .computer_request("a", ComputerRequest::OpenWindow)
        .await
        .unwrap_err();
    let state = host.computer_state("a").await.unwrap();
    assert_eq!(state.control, Control::Owner, "the owner still holds it");
    assert!(!state.headed);
    assert!(state.session_id.is_some(), "the live view has a page again");
    assert_eq!(state.error, Some(error.to_string()));
    assert!(fake.launches().last().unwrap().headless);
    assert_eq!(
        host.bruh_command("a", BrowserAction::Snapshot)
            .await
            .unwrap_err()
            .to_string(),
        OWNER_HAS_COMPUTER
    );
    // From the bruh, a failed window gives the browser back to it.
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    fake.fail_next_launch("a");
    host.computer_request("a", ComputerRequest::OpenWindow)
        .await
        .unwrap_err();
    assert_eq!(
        host.computer_state("a").await.unwrap().control,
        Control::Bruh
    );
}

#[tokio::test]
async fn closing_while_held_hands_back_with_a_note() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    assert_eq!(fake.launches().len(), 1, "taking control opens the browser");
    let closed = host
        .computer_request("a", ComputerRequest::Close)
        .await
        .unwrap();
    assert_eq!(closed.control, Control::Bruh);
    assert_eq!(closed.session_id, None);
    assert_eq!(fake.closes("a"), 1);
    let reply = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    assert_eq!(fake.launches().len(), 2);
    assert_eq!(reply.value["note"], CLOSED_BY_OWNER);
}

#[tokio::test(start_paused = true)]
async fn a_held_computer_never_closes_for_idleness() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    let reaper = host.start_idle_reaper();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.computer_request("a", ComputerRequest::Open)
        .await
        .unwrap();
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    for _ in 0..3 {
        tokio::time::advance(Duration::from_secs(10 * 60)).await;
        settle().await;
    }
    assert!(host.computer_state("a").await.unwrap().session_id.is_some());
    assert_eq!(fake.closes("a"), 0);
    // Handed back, it idles out like any other.
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    tokio::time::advance(Duration::from_secs(11 * 60)).await;
    settle().await;
    assert_eq!(fake.closes("a"), 1);
    reaper.abort();
}

/// Whether watching failed because there is no such bruh live view.
fn ended(watch: Result<ComputerWatch, ToolError>) -> bool {
    matches!(watch, Err(ToolError::NotFound(message)) if message == LIVE_VIEW_ENDED)
}

#[tokio::test(start_paused = true)]
async fn a_watched_browser_never_closes_for_idleness() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    let reaper = host.start_idle_reaper();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    let state = host.open_computer("a").await.unwrap();
    let watch = host
        .watch_computer(state.session_id.as_deref().unwrap())
        .unwrap_or_else(|_| panic!("the open browser can be watched"));
    for _ in 0..3 {
        tokio::time::advance(Duration::from_secs(10 * 60)).await;
        settle().await;
    }
    assert!(host.computer_state("a").await.unwrap().session_id.is_some());
    assert_eq!(fake.closes("a"), 0);
    // Unwatched, it idles out like any other.
    drop(watch);
    tokio::time::advance(Duration::from_secs(11 * 60)).await;
    settle().await;
    assert_eq!(fake.closes("a"), 1);
    reaper.abort();
}

#[tokio::test]
async fn watching_needs_a_bruh_session() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    assert!(ended(host.watch_computer("nope")));
    assert!(ended(host.watch_computer("")));
    // A thread's verification grant and the bruh's own grant are no live
    // views; thread sessions live outside the bruh slots altogether.
    let thread = host
        .grant(GrantRequest {
            principal: "thread-1".into(),
            scope: ToolScope::Browser,
        })
        .unwrap();
    assert!(ended(host.watch_computer(&thread.id)));
    let (_, bruh_grant) = host.bruh_grant("a").unwrap();
    assert!(ended(host.watch_computer(&bruh_grant)));
    let session = host.open_computer("a").await.unwrap().session_id.unwrap();
    let Ok(mut watch) = host.watch_computer(&session) else {
        panic!("the open browser can be watched");
    };
    assert_eq!(watch.agent_id, "a");
    assert_eq!(
        watch.state.borrow().session_id.as_deref(),
        Some(session.as_str())
    );
    fake.publish_frame("a", vec![1, 2]);
    assert_eq!(&*watch.viewer.next_frame().await.unwrap(), &[1, 2]);
    host.close_computer("a").await.unwrap();
    assert!(ended(host.watch_computer(&session)));
    // Turning Computer off ends the live view.
    host.sync_bruhs(vec![]).await;
    watch.viewer.ack();
    assert!(watch.viewer.next_frame().await.is_none());
}

#[tokio::test]
async fn the_live_view_restarts_after_every_relaunch() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    let mut chrome = FakeChrome::start().await;
    fake.set_page_socket("a", &chrome.url);
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    let session = host.open_computer("a").await.unwrap().session_id.unwrap();
    // Nobody watches yet: no connection.
    chrome.settle(Duration::from_millis(50)).await;
    assert_eq!(chrome.count("Page.enable"), 0);
    let Ok(watch) = host.watch_computer(&session) else {
        panic!("the open browser can be watched");
    };
    chrome
        .wait_for("the first page's screencast", |chrome| {
            chrome.count_on(0, "Page.startScreencast") == 1
        })
        .await;
    // Each relaunch has a new page socket; the old connection goes with
    // its page.
    let relaunched = |n: usize| {
        move |chrome: &FakeChrome| {
            chrome.count_on(n, "Page.startScreencast") == 1 && chrome.closed(n - 1)
        }
    };
    host.computer_request("a", ComputerRequest::OpenWindow)
        .await
        .unwrap();
    chrome
        .wait_for("the window's screencast", relaunched(1))
        .await;
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    chrome
        .wait_for("the handed back page's screencast", relaunched(2))
        .await;
    host.computer_request("a", ComputerRequest::OpenWindow)
        .await
        .unwrap();
    chrome
        .wait_for("the second window's screencast", relaunched(3))
        .await;
    fake.close_window("a");
    chrome
        .wait_for(
            "the screencast after a window closed by hand",
            relaunched(4),
        )
        .await;
    host.computer_request("a", ComputerRequest::Close)
        .await
        .unwrap();
    host.computer_request("a", ComputerRequest::Open)
        .await
        .unwrap();
    chrome
        .wait_for("the reopened page's screencast", relaunched(5))
        .await;
    drop(watch);
    chrome
        .wait_for("the screencast to stop", |chrome| {
            chrome.count_on(5, "Page.stopScreencast") == 1
        })
        .await;
    host.close_all().await;
}

/// A stand-in for a Chrome a crash left behind: a shell whose command line
/// carries `args`, which exits on SIGTERM and takes its `sleep` with it.
/// Returns once the shell runs with its trap set, so `ps` shows `args`.
#[cfg(unix)]
async fn orphan(home: &Path, args: &[String]) -> tokio::process::Child {
    shell(
        home,
        "trap 'kill $! 2>/dev/null; exit 0' TERM; : > \"$READY\"; sleep 30 & wait",
        args,
    )
    .await
}

/// Runs `script` with `args` on its command line, once it has touched
/// `$READY`.
#[cfg(unix)]
async fn shell(home: &Path, script: &str, args: &[String]) -> tokio::process::Child {
    let ready = home.join(format!("ready-{}", bruhs_models::Uuid::new_v4()));
    let child = tokio::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg("sh")
        .args(args)
        .env("READY", &ready)
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    eventually(|| ready.exists()).await;
    child
}

#[cfg(unix)]
async fn stop_orphan(mut child: tokio::process::Child) {
    if let Some(pid) = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok()) {
        // SAFETY: `pid` is this test's own unreaped child.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    let _ = child.wait().await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_chrome_left_by_a_crash_is_stopped_before_its_profile_reopens() {
    use super::super::browser::{release_profile, PROFILE_IN_USE};
    let home = bruhs_os::temp::tempdir().unwrap();
    let policy = crate::local_tools::ProcessPolicy::default();
    let profile = |id: &str| {
        let dir = home.path().join("bruhs").join(id).join("browser");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    };
    let pid_file = |dir: &Path| dir.with_file_name("browser.pid");
    // A pid file naming a live process on this profile: it is stopped.
    let a = profile("a");
    let mut stale = orphan(home.path(), &[format!("--user-data-dir={}", a.display())]).await;
    std::fs::write(pid_file(&a), stale.id().unwrap().to_string()).unwrap();
    let (released, exited) = tokio::join!(release_profile(&a, policy), stale.wait());
    released.unwrap();
    assert!(exited.unwrap().success(), "stopped with SIGTERM");
    assert!(!pid_file(&a).exists());
    // A pid file naming some other process (a reused pid): left alone.
    let b = profile("b");
    let other = orphan(home.path(), &[format!("--user-data-dir={}2", b.display())]).await;
    std::fs::write(pid_file(&b), other.id().unwrap().to_string()).unwrap();
    release_profile(&b, policy).await.unwrap();
    assert!(!pid_file(&b).exists());
    // The lock held by a live Chrome Bruhs didn't start: an error, no kill.
    let c = profile("c");
    let holder = orphan(home.path(), &[format!("--user-data-dir={}", c.display())]).await;
    std::os::unix::fs::symlink(
        format!("host-{}", holder.id().unwrap()),
        c.join("SingletonLock"),
    )
    .unwrap();
    let error = release_profile(&c, policy).await.unwrap_err();
    assert_eq!(error.to_string(), PROFILE_IN_USE);
    // A lock whose process isn't on this profile is stale.
    std::os::unix::fs::symlink(
        format!("host-{}", other.id().unwrap()),
        b.join("SingletonLock"),
    )
    .unwrap();
    release_profile(&b, policy).await.unwrap();
    let mut other = other;
    let mut holder = holder;
    assert!(other.try_wait().unwrap().is_none(), "never killed");
    assert!(holder.try_wait().unwrap().is_none(), "never killed");
    stop_orphan(other).await;
    stop_orphan(holder).await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_stale_chrome_that_ignores_sigterm_is_killed_after_the_grace() {
    use super::super::browser::release_profile_within;
    use std::os::unix::process::ExitStatusExt;
    let home = bruhs_os::temp::tempdir().unwrap();
    let profile = home.path().join("bruhs").join("a").join("browser");
    std::fs::create_dir_all(&profile).unwrap();
    let pid_file = profile.with_file_name("browser.pid");
    // Short sleeps, so nothing outlives the shell for long.
    let mut stubborn = shell(
        home.path(),
        "trap '' TERM; : > \"$READY\"; while :; do sleep 0.05; done",
        &[format!("--user-data-dir={}", profile.display())],
    )
    .await;
    std::fs::write(&pid_file, stubborn.id().unwrap().to_string()).unwrap();
    let grace = Duration::from_millis(300);
    let policy = crate::local_tools::ProcessPolicy::default();
    let (released, exited) = tokio::join!(
        release_profile_within(&profile, policy, grace),
        stubborn.wait()
    );
    released.unwrap();
    assert_eq!(exited.unwrap().signal(), Some(libc::SIGKILL));
    assert!(!pid_file.exists());
}

/// A vault fill of `field` into `selector`.
fn vault_fill(selector: &str, field: SecretField, submit: bool) -> BrowserAction {
    BrowserAction::Fill {
        selector: selector.into(),
        text: None,
        secret: Some(SecretRef {
            login_id: "v1-login".into(),
            field,
        }),
        submit,
    }
}

/// A fill deadline no test reaches.
fn later() -> tokio::time::Instant {
    tokio::time::Instant::now() + Duration::from_secs(60)
}

/// A random value no test output may hold.
fn canary() -> String {
    format!("pw-{}", bruhs_models::Uuid::new_v4().simple())
}

fn fill_value(origin: &str, field: SecretField, value: &str) -> FillValue {
    FillValue {
        login_id: "v1-login".into(),
        origin: origin.into(),
        field,
        value: zeroize::Zeroizing::new(value.into()),
    }
}

fn refused_with(result: Result<ToolReply, ToolError>, expected: &str) -> bool {
    matches!(result, Err(ToolError::Refused(message)) if message == expected)
}

fn invalid_with(result: Result<ToolReply, ToolError>, expected: &str) -> bool {
    matches!(result, Err(ToolError::Invalid(message)) if message == expected)
}

/// A bruh `a` whose open page is on `url`.
async fn bruh_on(url: &str) -> (bruhs_os::temp::TempDir, Arc<LocalToolsHost>, FakePages) {
    let home = bruhs_os::temp::tempdir().unwrap();
    let (host, fake) = LocalToolsHost::with_fake_pages();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    host.open_computer("a").await.unwrap();
    fake.set_url("a", url);
    (home, host, fake)
}

#[tokio::test]
async fn a_login_fills_on_its_origin_and_the_reply_has_no_value() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    let value = canary();
    let reply = host
        .bruh_fill_on(
            "a",
            vault_fill("#pw", SecretField::Password, true),
            fill_value("https://shop.test", SecretField::Password, &value),
            Some("https://shop.test/in"),
            later(),
        )
        .await
        .unwrap();
    assert_eq!(
        reply.value,
        serde_json::json!({"filled": "password", "submitted": true})
    );
    assert!(reply.image.is_none());
    assert!(!serde_json::to_string(&reply).unwrap().contains(&value));
    assert_eq!(
        fake.secret_fills("a"),
        [("#pw".to_string(), SecretField::Password, true, value)]
    );
    // The value path never goes through `run`.
    assert!(fake
        .actions("a")
        .iter()
        .all(|action| !matches!(action, BrowserAction::Fill { .. })));
}

/// Ruling A2 I1: `submit` never presses Enter on a document the bruh typed
/// into itself, so a form it edited still goes through the gated `key`.
/// Nothing is typed when it is refused; another document submits again.
#[tokio::test]
async fn a_fill_never_submits_where_the_bruh_typed() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    let page = Some("https://shop.test/in");
    let value = canary();
    let fill = |submit| {
        host.bruh_fill_on(
            "a",
            vault_fill("#pw", SecretField::Password, submit),
            fill_value("https://shop.test", SecretField::Password, &value),
            page,
            later(),
        )
    };
    fake.set_document("a", "d1");
    host.bruh_command_on(
        "a",
        BrowserAction::Type {
            text: "new-name".into(),
            selector: Some("#rename".into()),
        },
        page,
    )
    .await
    .unwrap();
    assert!(refused_with(fill(true).await, SUBMIT_ONLY_SIGNS_IN));
    assert!(fake.secret_fills("a").is_empty(), "nothing was typed");
    // Without submit it fills, and the bruh presses Enter through the gate.
    fill(false).await.unwrap();
    for (document, typed) in [
        (
            "d2",
            BrowserAction::Key {
                key: "Enter".into(),
            },
        ),
        (
            "d3",
            BrowserAction::Fill {
                selector: "#rename".into(),
                text: Some("x".into()),
                secret: None,
                submit: false,
            },
        ),
    ] {
        fake.set_document("a", document);
        fill(true).await.unwrap();
        host.bruh_command_on("a", typed, page).await.unwrap();
        assert!(refused_with(fill(true).await, SUBMIT_ONLY_SIGNS_IN));
    }
    // A click types nothing; a document never typed on submits.
    fake.set_document("a", "d4");
    host.bruh_command_on(
        "a",
        BrowserAction::Click {
            selector: "#next".into(),
        },
        page,
    )
    .await
    .unwrap();
    fill(true).await.unwrap();
    // Going back to a typed document doesn't make it new.
    fake.set_document("a", "d1");
    assert!(refused_with(fill(true).await, SUBMIT_ONLY_SIGNS_IN));
}

/// Rereview M3: once the bruh has typed on more documents than the page
/// keeps marks for, an old one could come back by Back unmarked, so no fill
/// on the page submits again.
#[tokio::test]
async fn a_dropped_typed_mark_ends_submit_on_the_page() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    let page = Some("https://shop.test/in");
    let value = canary();
    let fill = |submit| {
        host.bruh_fill_on(
            "a",
            vault_fill("#pw", SecretField::Password, submit),
            fill_value("https://shop.test", SecretField::Password, &value),
            page,
            later(),
        )
    };
    let type_on = |document: String| {
        fake.set_document("a", &document);
        host.bruh_command_on(
            "a",
            BrowserAction::Type {
                text: "x".into(),
                selector: Some("#q".into()),
            },
            page,
        )
    };
    // The fake marks one per document: 64 fit.
    for n in 0..64 {
        type_on(format!("t{n}")).await.unwrap();
    }
    fake.set_document("a", "fresh");
    fill(true).await.unwrap();
    type_on("t64".into()).await.unwrap();
    fake.set_document("a", "fresh2");
    assert!(refused_with(fill(true).await, SUBMIT_ONLY_SIGNS_IN));
    // Without submit it still fills.
    fill(false).await.unwrap();
}

fn unavailable_with(result: Result<ToolReply, ToolError>, expected: &str) -> bool {
    matches!(result, Err(ToolError::Unavailable(message)) if message == expected)
}

/// Ruling V Task 10 I1: a fill cut off while it types may have typed or
/// submitted, so the bruh hears that, not "retry".
#[tokio::test(start_paused = true)]
async fn a_fill_cut_off_while_typing_says_it_may_have_run() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    let value = canary();
    let fill = |deadline| {
        host.bruh_fill_on(
            "a",
            vault_fill("#pw", SecretField::Password, true),
            fill_value("https://shop.test", SecretField::Password, &value),
            Some("https://shop.test/in"),
            deadline,
        )
    };
    let typing = fake.hold_next_action("a");
    let started = tokio::time::Instant::now();
    let result = fill(started + Duration::from_secs(5)).await;
    assert!(
        unavailable_with(result, FILL_MAY_HAVE_RUN),
        "a fill cut off while typing may have run"
    );
    assert_eq!(
        started.elapsed(),
        Duration::from_secs(5),
        "cut at the deadline"
    );
    assert!(fake.secret_fills("a").is_empty());
    drop(typing);
    // The page is free again: the next fill types.
    fill(later()).await.unwrap();
    assert_eq!(fake.secret_fills("a").len(), 1);
}

/// A fill still waiting for the page at its deadline never types.
#[tokio::test(start_paused = true)]
async fn a_fill_that_never_reached_the_page_in_time_types_nothing() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    let value = canary();
    let held = fake.hold_next_action("a");
    let busy = {
        let host = Arc::clone(&host);
        tokio::spawn(async move { host.bruh_command("a", BrowserAction::Snapshot).await })
    };
    while !fake.hold_reached("a") {
        tokio::task::yield_now().await;
    }
    let result = host
        .bruh_fill_on(
            "a",
            vault_fill("#pw", SecretField::Password, false),
            fill_value("https://shop.test", SecretField::Password, &value),
            Some("https://shop.test/in"),
            tokio::time::Instant::now() + Duration::from_secs(5),
        )
        .await;
    assert!(unavailable_with(result, ACTION_TIMED_OUT));
    held.notify_one();
    busy.await.unwrap().unwrap();
    // A deadline already past types nothing either.
    let result = host
        .bruh_fill_on(
            "a",
            vault_fill("#pw", SecretField::Password, false),
            fill_value("https://shop.test", SecretField::Password, &value),
            Some("https://shop.test/in"),
            tokio::time::Instant::now(),
        )
        .await;
    assert!(unavailable_with(result, ACTION_TIMED_OUT));
    assert!(fake.secret_fills("a").is_empty());
}

#[tokio::test]
async fn a_fill_never_types_on_another_origin_after_the_gate() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    let value = canary();
    let fill = |allowed_on: Option<&'static str>| {
        let host = Arc::clone(&host);
        let value = value.clone();
        async move {
            host.bruh_fill_on(
                "a",
                vault_fill("#pw", SecretField::Password, false),
                fill_value("https://shop.test", SecretField::Password, &value),
                allowed_on,
                later(),
            )
            .await
        }
    };
    // The page moved to another origin after the gate saw the sign-in page.
    fake.set_url("a", "https://sso.evil.test/");
    assert!(refused_with(
        fill(Some("https://shop.test/in")).await,
        LOGIN_WRONG_ORIGIN
    ));
    // Same host, another scheme: another origin.
    fake.set_url("a", "http://shop.test/");
    assert!(refused_with(
        fill(Some("https://shop.test/in")).await,
        LOGIN_WRONG_ORIGIN
    ));
    // The gate itself looked at another origin.
    fake.set_url("a", "https://shop.test/in");
    assert!(refused_with(
        fill(Some("https://sso.evil.test/")).await,
        LOGIN_WRONG_ORIGIN
    ));
    // Nobody can say which page it is on.
    assert!(refused_with(fill(None).await, PAGE_UNKNOWN));
    fake.close_window("a");
    assert!(refused_with(
        fill(Some("https://shop.test/in")).await,
        PAGE_UNKNOWN
    ));
    assert!(fake.secret_fills("a").is_empty());
}

#[tokio::test]
async fn screenshots_stay_off_on_a_filled_document() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    fake.set_document("a", "d1");
    host.bruh_fill_on(
        "a",
        vault_fill("#pw", SecretField::Password, false),
        fill_value("https://shop.test", SecretField::Password, &canary()),
        Some("https://shop.test/in"),
        later(),
    )
    .await
    .unwrap();
    assert!(refused_with(
        host.bruh_command("a", BrowserAction::Screenshot).await,
        SCREENSHOT_AFTER_FILL
    ));
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    // The next document takes screenshots again.
    fake.set_document("a", "d2");
    host.bruh_command("a", BrowserAction::Screenshot)
        .await
        .unwrap();
    // Back to the filled one, as from the back/forward cache: off again.
    fake.set_document("a", "d1");
    assert!(refused_with(
        host.bruh_command("a", BrowserAction::Screenshot).await,
        SCREENSHOT_AFTER_FILL
    ));
    // A page that can't say which document it is may be the filled one.
    fake.set_document("a", "d2");
    fake.close_window("a");
    assert!(refused_with(
        host.bruh_command("a", BrowserAction::Screenshot).await,
        SCREENSHOT_AFTER_FILL
    ));
    let screenshots = fake
        .actions("a")
        .into_iter()
        .filter(|action| *action == BrowserAction::Screenshot)
        .count();
    assert_eq!(screenshots, 1);
}

#[tokio::test]
async fn value_probing_selectors_are_refused_on_a_filled_document() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    let click = |selector: &str| BrowserAction::Click {
        selector: selector.into(),
    };
    // Before any fill, attribute selectors are fine.
    fake.set_document("a", "d1");
    host.bruh_command("a", click("input[type=password]"))
        .await
        .unwrap();
    host.bruh_fill_on(
        "a",
        vault_fill("#pw", SecretField::Password, false),
        fill_value("https://shop.test", SecretField::Password, &canary()),
        Some("https://shop.test/in"),
        later(),
    )
    .await
    .unwrap();
    for probe in [
        click("#pw[value^=\"a\"]"),
        click("#pw:valid"),
        BrowserAction::Type {
            text: "x".into(),
            selector: Some("form:has(#pw:invalid) #q".into()),
        },
        BrowserAction::Fill {
            selector: "#pw[value^=\"b\"], #q".into(),
            text: Some("x".into()),
            secret: None,
            submit: false,
        },
    ] {
        assert!(
            refused_with(
                host.bruh_command("a", probe.clone()).await,
                SELECTOR_AFTER_FILL
            ),
            "{probe:?}"
        );
    }
    // A vault fill's own selector too.
    let username = |selector: &str| {
        let host = Arc::clone(&host);
        let selector = selector.to_owned();
        async move {
            host.bruh_fill_on(
                "a",
                vault_fill(&selector, SecretField::Username, false),
                fill_value("https://shop.test", SecretField::Username, "owner"),
                Some("https://shop.test/in"),
                later(),
            )
            .await
        }
    };
    assert!(refused_with(
        username("input[value=\"\"]").await,
        SELECTOR_AFTER_FILL
    ));
    // Exact matches on attributes nobody mirrors a value into stay open,
    // so a sign-in goes on after the first fill.
    username("input[name=\"user\"]").await.unwrap();
    for allowed in [
        "input[type=password]",
        "button[type=submit]",
        "[id=\"a:b\"]",
    ] {
        host.bruh_command("a", click(allowed)).await.unwrap();
    }
    host.bruh_command("a", click("#go")).await.unwrap();
    fake.set_document("a", "d2");
    host.bruh_command("a", click("#pw[value^=\"a\"]"))
        .await
        .unwrap();
    assert_eq!(fake.secret_fills("a").len(), 2);
}

#[tokio::test]
async fn a_fill_waits_for_the_owner_and_obeys_stop() {
    let (home, host, fake) = bruh_on("https://shop.test/in").await;
    let fill = || {
        let host = Arc::clone(&host);
        async move {
            host.bruh_fill_on(
                "a",
                vault_fill("#pw", SecretField::Password, true),
                fill_value("https://shop.test", SecretField::Password, &canary()),
                Some("https://shop.test/in"),
                later(),
            )
            .await
        }
    };
    host.computer_request("a", ComputerRequest::TakeControl)
        .await
        .unwrap();
    assert!(refused_with(fill().await, OWNER_HAS_COMPUTER));
    host.computer_request("a", ComputerRequest::HandBack)
        .await
        .unwrap();
    // The bruh reads the hand back note first.
    host.bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    fake.set_document("a", "d1");
    let _held = fake.hold_next_action("a");
    let pending = tokio::spawn(fill());
    eventually(|| fake.hold_reached("a")).await;
    let mut paused = bruh_in(home.path(), "a");
    paused.paused = true;
    host.sync_bruhs(vec![paused]).await;
    assert!(refused_with(pending.await.unwrap(), ACTION_STOPPED));
    assert!(fake.secret_fills("a").is_empty());
    // It may have typed before it stopped, so the document counts as filled.
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    assert!(refused_with(
        host.bruh_command("a", BrowserAction::Screenshot).await,
        SCREENSHOT_AFTER_FILL
    ));
}

/// The page goes back to a filled document by itself while a screenshot
/// is captured: the image is dropped and the screenshot refused.
#[tokio::test]
async fn a_screenshot_that_lands_on_a_filled_document_is_dropped() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    fake.set_document("a", "d1");
    host.bruh_fill_on(
        "a",
        vault_fill("#pw", SecretField::Password, false),
        fill_value("https://shop.test", SecretField::Password, &canary()),
        Some("https://shop.test/in"),
        later(),
    )
    .await
    .unwrap();
    fake.set_document("a", "d2");
    fake.set_document_during_next_action("a", "d1");
    assert!(refused_with(
        host.bruh_command("a", BrowserAction::Screenshot).await,
        SCREENSHOT_AFTER_FILL
    ));
}

/// A relaunched browser is a new page: the documents the last one filled
/// are gone with it.
#[tokio::test]
async fn a_relaunched_browser_starts_with_no_filled_documents() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    fake.set_document("a", "d1");
    host.bruh_fill_on(
        "a",
        vault_fill("#pw", SecretField::Password, false),
        fill_value("https://shop.test", SecretField::Password, &canary()),
        Some("https://shop.test/in"),
        later(),
    )
    .await
    .unwrap();
    assert!(refused_with(
        host.bruh_command("a", BrowserAction::Screenshot).await,
        SCREENSHOT_AFTER_FILL
    ));
    host.close_computer("a").await.unwrap();
    host.bruh_command("a", BrowserAction::Screenshot)
        .await
        .unwrap();
    assert_eq!(fake.launches().len(), 2);
}

/// At most 64 marks (32 documents) are kept; the oldest go first, and a
/// mark seen again isn't kept twice.
#[test]
fn filled_documents_keep_the_newest_64_marks() {
    let mut filled = super::FilledDocuments::default();
    assert!(filled.is_empty());
    filled.mark((0..70).map(|n| format!("m{n}")));
    filled.mark(["m69".to_string()]);
    for evicted in 0..6 {
        assert!(!filled.holds_any(&[format!("m{evicted}")]), "m{evicted}");
    }
    for kept in [6, 7, 40, 69] {
        assert!(filled.holds_any(&[format!("m{kept}")]), "m{kept}");
    }
    // One more evicts only the oldest kept.
    filled.mark(["m70".to_string()]);
    assert!(!filled.holds_any(&["m6".into()]));
    assert!(filled.holds_any(&["m7".into(), "nope".into()]));
}

#[tokio::test]
async fn a_mismatched_field_or_plain_action_is_refused() {
    let (_home, host, fake) = bruh_on("https://shop.test/in").await;
    let value = canary();
    // A value from another login than the one the fill names.
    let other_login = FillValue {
        login_id: "v1-other".into(),
        ..fill_value("https://shop.test", SecretField::Password, &value)
    };
    assert!(invalid_with(
        host.bruh_fill_on(
            "a",
            vault_fill("#pw", SecretField::Password, false),
            other_login,
            Some("https://shop.test/in"),
            later(),
        )
        .await,
        FILL_FAILED
    ));
    assert!(invalid_with(
        host.bruh_fill_on(
            "a",
            vault_fill("#pw", SecretField::Password, false),
            fill_value("https://shop.test", SecretField::Username, &value),
            Some("https://shop.test/in"),
            later(),
        )
        .await,
        FILL_FAILED
    ));
    let text = BrowserAction::Fill {
        selector: "#q".into(),
        text: Some("hi".into()),
        secret: None,
        submit: false,
    };
    assert!(invalid_with(
        host.bruh_fill_on(
            "a",
            text,
            fill_value("https://shop.test", SecretField::Password, &value),
            Some("https://shop.test/in"),
            later(),
        )
        .await,
        FILL_FAILED
    ));
    let secret = vault_fill("#pw", SecretField::Password, false);
    assert!(invalid_with(
        host.bruh_command("a", secret.clone()).await,
        VAULT_FOR_BRUHS
    ));
    assert!(invalid_with(
        host.bruh_command_on("a", secret, Some("https://shop.test/in"))
            .await,
        VAULT_FOR_BRUHS
    ));
    assert!(fake.secret_fills("a").is_empty());
    assert!(fake.actions("a").is_empty());
}

#[tokio::test]
#[ignore = "launches headless Chrome on a temp profile; run explicitly for local acceptance"]
async fn live_bruh_computer_runs_behind_the_guard_and_closes_cleanly() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let host = LocalToolsHost::new().unwrap();
    let bruh = bruh_in(home.path(), "a");
    let pid_file = bruh.profile_dir.with_file_name("browser.pid");
    host.sync_bruhs(vec![bruh.clone()]).await;
    let reply = host
        .bruh_command("a", BrowserAction::Snapshot)
        .await
        .unwrap();
    assert_eq!(reply.value["url"], "about:blank");
    let pid: u32 = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // Chrome runs headless behind the bruh's network guard.
    let command = std::process::Command::new("ps")
        .args(["-ww", "-o", "command=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let command = String::from_utf8_lossy(&command.stdout);
    assert!(
        command.contains("--proxy-server=http://127.0.0.1:"),
        "{command}"
    );
    assert!(
        command.contains("--proxy-bypass-list=<-loopback>"),
        "{command}"
    );
    assert!(command.contains("--headless=new"), "{command}");
    assert!(
        command.contains("--disable-features=BackForwardCache"),
        "{command}"
    );
    host.sync_bruhs(vec![]).await;
    assert!(!pid_file.exists(), "the pid file goes with the browser");
    #[cfg(unix)]
    {
        let pid = libc::pid_t::try_from(pid).unwrap();
        // SAFETY: signal 0 only checks whether `pid` exists.
        let alive = unsafe { libc::kill(pid, 0) } == 0;
        assert!(!alive, "Chrome exited");
    }
    assert!(bruh.profile_dir.join("Default").exists());
}

#[tokio::test]
#[ignore = "launches headless Chrome on a temp profile; run explicitly for local acceptance"]
async fn live_bruh_computer_streams_jpeg_frames_to_its_viewers() {
    let home = bruhs_os::temp::tempdir().unwrap();
    let host = LocalToolsHost::new().unwrap();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    let session = host.open_computer("a").await.unwrap().session_id.unwrap();
    let Ok(mut watch) = host.watch_computer(&session) else {
        panic!("the open browser can be watched");
    };
    let Ok(mut second) = host.watch_computer(&session) else {
        panic!("a second viewer can join");
    };
    for viewer in [&mut watch.viewer, &mut second.viewer] {
        let frame = tokio::time::timeout(Duration::from_secs(10), viewer.next_frame())
            .await
            .expect("Chrome sends a frame")
            .unwrap();
        assert!(frame.starts_with(&[0xff, 0xd8]), "a JPEG");
        viewer.ack();
    }
    // A relaunch while watched streams the new page.
    host.close_computer("a").await.unwrap();
    host.open_computer("a").await.unwrap();
    host.bruh_command("a", BrowserAction::Scroll { dx: 0.0, dy: 10.0 })
        .await
        .unwrap();
    let frame = tokio::time::timeout(Duration::from_secs(10), watch.viewer.next_frame())
        .await
        .expect("the reopened page sends a frame")
        .unwrap();
    assert!(frame.starts_with(&[0xff, 0xd8]), "a JPEG");
    drop((watch, second));
    host.close_all().await;
}

/// A real bruh page a vault fill touched takes no screenshot and no
/// value-probing selector, and keeps refusing both after Back from another
/// page, which reloads it (no back/forward cache) on the same history
/// entry with its form values restored.
#[tokio::test]
#[ignore = "launches headless Chrome on a temp profile; run explicitly for local acceptance"]
async fn live_a_filled_page_takes_no_screenshot_or_probe_even_after_back() {
    use super::super::browser::{Browser, LaunchOptions};
    use super::{ComputerPage, Launcher, PageLaunch};
    use crate::local_tools::{network::Upstream, tests::vault_sites, ProcessPolicy};
    use bruhs_models::local_tools::BrowserStart;
    let (sites, _seen, server) = vault_sites().await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    // A bruh launch, with the fixture sites as its proxy in place of the
    // guard.
    let launcher: Launcher = {
        let client = client.clone();
        Arc::new(move |launch: PageLaunch| {
            let client = client.clone();
            Box::pin(async move {
                let options = LaunchOptions {
                    profile: Some(launch.profile_dir),
                    headless: true,
                    proxy: Some(sites),
                };
                let start = BrowserStart {
                    grant_id: launch.grant_id,
                    url: launch.url,
                };
                let browser =
                    Browser::start(&client, start, ProcessPolicy::default(), &options).await?;
                Ok(Box::new(browser) as Box<dyn ComputerPage>)
            })
        })
    };
    let host = LocalToolsHost::with_parts(
        ProcessPolicy::default(),
        client,
        launcher,
        || Ok(Upstream::default()),
        None,
    )
    .unwrap();
    let home = bruhs_os::temp::tempdir().unwrap();
    host.sync_bruhs(vec![bruh_in(home.path(), "a")]).await;
    let login = "http://shop.test/login";
    host.bruh_command("a", navigate(login)).await.unwrap();
    let screenshot = || async {
        let reply = host.bruh_command("a", BrowserAction::Screenshot).await;
        if let Ok(reply) = &reply {
            let image = reply.image.as_ref().unwrap();
            std::fs::remove_file(&image.path).unwrap();
        }
        reply
    };
    screenshot().await.unwrap();
    let value = canary();
    let reply = host
        .bruh_fill_on(
            "a",
            vault_fill("#p", SecretField::Password, false),
            fill_value("http://shop.test", SecretField::Password, &value),
            Some(login),
            later(),
        )
        .await
        .unwrap();
    assert!(!serde_json::to_string(&reply).unwrap().contains(&value));
    let click = |selector: String| BrowserAction::Click { selector };
    let probes = || {
        [
            click(format!("#p[value^=\"{}\"]", &value[..1])),
            click("#p[value^=\"#\"]".into()),
            click("#p:valid".into()),
        ]
    };
    let refused_here = || async {
        assert!(refused_with(screenshot().await, SCREENSHOT_AFTER_FILL));
        for probe in probes() {
            assert!(
                refused_with(
                    host.bruh_command("a", probe.clone()).await,
                    SELECTOR_AFTER_FILL
                ),
                "{probe:?}"
            );
        }
        // An exact match on the field's type still works.
        host.bruh_command("a", click("input[type=password]".into()))
            .await
            .unwrap();
    };
    refused_here().await;
    let host = &host;
    let arrived = |path: &'static str| async move {
        tokio::time::timeout(Duration::from_secs(5), async {
            while host.page_url("a").await.as_deref() != Some(path) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("the page reached {path}"));
    };
    host.bruh_command("a", click("#next".into())).await.unwrap();
    arrived("http://shop.test/other").await;
    // Another document takes screenshots again.
    screenshot().await.unwrap();
    host.bruh_command("a", click("#back".into())).await.unwrap();
    arrived(login).await;
    refused_here().await;
    host.close_all().await;
    server.abort();
}
