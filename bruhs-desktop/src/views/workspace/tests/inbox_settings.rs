//! Settings, Inbox: accounts from the `inbox-fixture` scene, their switches
//! and menus, by pointer and by keyboard.

use super::*;

const GMAIL: &str = "inbox-google-sample@gmail.com";
const WORK: &str = "inbox-google-work@example.com";
const OUTLOOK: &str = "inbox-microsoft-sample@outlook.com";

fn selector(text: String) -> &'static str {
    leaked_debug_selector(text)
}

/// Settings open on Inbox, filled by the smoke fixture.
fn inbox_page(cx: &mut gpui::TestAppContext) -> (Entity<Workspace>, &mut gpui::VisualTestContext) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(gpui::px(1400.0), gpui::px(2000.0)));
    workspace.update_in(cx, |ws, window, cx| {
        ws.open_settings(&OpenSettings, window, cx);
        ws.set_settings_section(super::super::SettingsSection::Inbox, cx);
        assert!(ws.smoke_scene("inbox-fixture", window, cx));
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn inbox_requests(workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
    workspace.read_with(cx, |ws, cx| {
        ws.apps_settings.read(cx).inbox_requests_for_test()
    })
}

fn top(cx: &mut gpui::VisualTestContext, selector: &'static str) -> gpui::Pixels {
    rendered_bounds(cx, selector).top()
}

#[gpui::test]
fn the_inbox_tab_lists_each_account_with_its_mail_and_calendars(cx: &mut gpui::TestAppContext) {
    let (_, cx) = inbox_page(cx);
    rendered_bounds(cx, "desktop-settings-nav-inbox");
    rendered_bounds(cx, "desktop-inbox-add");
    // Google first, then Microsoft, each by address.
    let rows =
        [GMAIL, WORK, OUTLOOK].map(|key| top(cx, selector(format!("desktop-inbox-account-{key}"))));
    assert!(rows[0] < rows[1] && rows[1] < rows[2], "{rows:?}");
    // Every account has a Mail switch; only Google accounts have Calendar's.
    for key in [GMAIL, WORK, OUTLOOK] {
        rendered_bounds(cx, selector(format!("desktop-inbox-mail-{key}")));
    }
    rendered_bounds(cx, selector(format!("desktop-inbox-calendar-{GMAIL}")));
    rendered_bounds(cx, selector(format!("desktop-inbox-calendar-{WORK}")));
    assert_no_rendered_bounds(cx, selector(format!("desktop-inbox-calendar-{OUTLOOK}")));
    // Each Google account shows its own calendars.
    for calendar in ["primary", "team"] {
        rendered_bounds(
            cx,
            selector(format!("desktop-inbox-calendar-sync-{GMAIL}-{calendar}")),
        );
    }
    rendered_bounds(
        cx,
        selector(format!("desktop-inbox-calendar-sync-{WORK}-work-primary")),
    );
    assert_no_rendered_bounds(
        cx,
        selector(format!("desktop-inbox-calendar-sync-{WORK}-team")),
    );
    // A connected mailbox has its bruhs line; the calendar-only account
    // has none.
    rendered_bounds(cx, "desktop-apps-access-sample-mail");
    rendered_bounds(cx, "desktop-apps-access-sample-outlook-mail");
    assert_no_rendered_bounds(cx, "desktop-inbox-empty");
    // A Mail line's bruhs and a Calendar line's calendars start in its
    // name's column, under the line's mark.
    let mail_line = rendered_bounds(cx, selector(format!("desktop-inbox-mail-{GMAIL}")));
    let calendars = rendered_bounds(cx, selector(format!("desktop-inbox-calendars-{GMAIL}")));
    let access = rendered_bounds(cx, "desktop-apps-access-sample-mail");
    assert!(calendars.left() < mail_line.left());
    assert!(access.left() < mail_line.left());
    // The bruhs line's chevron is centered on the calendar checkboxes'
    // column (a 16px box at the checkbox's left edge).
    let chevron = rendered_bounds(cx, "desktop-apps-access-chevron-sample-mail");
    let checkbox = rendered_bounds(
        cx,
        selector(format!("desktop-inbox-calendar-sync-{GMAIL}-primary")),
    );
    let chevron_center = chevron.left() + chevron.size.width / 2.0;
    let box_center = checkbox.left() + gpui::px(8.0);
    assert!(
        (chevron_center - box_center).abs() < gpui::px(0.5),
        "chevron center {chevron_center:?} vs checkbox center {box_center:?}"
    );
}

#[gpui::test]
fn turning_a_calendar_off_pauses_that_account_alone(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = inbox_page(cx);
    let switch = selector(format!("desktop-inbox-calendar-{WORK}"));
    click_debug_selector(cx, switch);
    cx.run_until_parked();
    assert_eq!(
        inbox_requests(&workspace, cx).last().map(String::as_str),
        Some("CALENDAR pause sample-work")
    );
    assert!(!inbox_requests(&workspace, cx)
        .iter()
        .any(|request| request.to_lowercase().contains("disconnect")));
    // Paused (as the hub records it), the switch is off, its calendars
    // hide, and turning it on resumes without a sign-in.
    workspace.update_in(cx, |ws, window, cx| {
        assert!(ws.smoke_scene("inbox-paused", window, cx));
    });
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, selector(format!("desktop-inbox-calendars-{WORK}")));
    rendered_bounds(cx, selector(format!("desktop-inbox-calendars-{GMAIL}")));
    click_debug_selector(cx, switch);
    cx.run_until_parked();
    let requests = inbox_requests(&workspace, cx);
    assert_eq!(
        requests.last().map(String::as_str),
        Some("CALENDAR resume sample-work")
    );
    assert!(!requests.iter().any(|request| request.contains("connect ")));
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(ws.meetings_hub.read(cx).google_accounts.len(), 2);
    });
}

fn provider_event(id: &str, calendar: &str) -> bruhs_models::CalendarEvent {
    bruhs_models::CalendarEvent {
        id: id.into(),
        title: id.into(),
        start_at_ms: 0.0,
        end_at_ms: 3_600_000.0,
        all_day: false,
        color: None,
        notes: None,
        created_at: 1,
        updated_at: 1,
        source: bruhs_models::EventSource::Google,
        google_event_id: Some(format!("g-{id}")),
        calendar_id: Some(calendar.into()),
        attendees: Vec::new(),
        organizer: None,
        location: None,
        conferencing: None,
        recurring_event_id: None,
        html_link: None,
    }
}

/// A paused account's events and an unchecked calendar's hide from the
/// calendar and search; they stay stored.
#[gpui::test]
fn paused_and_unchecked_calendars_hide_their_events(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = inbox_page(cx);
    let shown = |workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext| {
        workspace.read_with(cx, |ws, cx| {
            ws.meetings_hub
                .read(cx)
                .distinct_google_events()
                .map(|event| event.id.clone())
                .collect::<Vec<_>>()
        })
    };
    workspace.update(cx, |ws, cx| {
        ws.meetings_hub.update(cx, |hub, _| {
            hub.google_events = vec![
                provider_event("home", "primary"),
                provider_event("team", "team"),
                provider_event("work", "work-primary"),
                provider_event("unknown", "elsewhere"),
            ];
        });
    });
    // Team is unchecked in the fixture.
    assert_eq!(shown(&workspace, cx), ["home", "work", "unknown"]);
    workspace.update_in(cx, |ws, window, cx| {
        assert!(ws.smoke_scene("inbox-paused", window, cx));
    });
    assert_eq!(shown(&workspace, cx), ["home", "unknown"]);
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(ws.meetings_hub.read(cx).google_events.len(), 4, "kept");
    });
}

#[gpui::test]
fn mail_switches_and_menus_sign_in_or_disconnect_one_account(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = inbox_page(cx);
    // The calendar-only account's Mail switch adds its mailbox.
    click_debug_selector(cx, selector(format!("desktop-inbox-mail-{WORK}")));
    cx.run_until_parked();
    assert_eq!(
        inbox_requests(&workspace, cx).last().map(String::as_str),
        Some("ADD gmail")
    );
    rendered_bounds(cx, "desktop-inbox-signing-in");
    click_debug_selector(cx, "desktop-inbox-cancel");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-inbox-signing-in");
    // Disconnect account on Outlook's menu asks first, then disconnects
    // its mail alone.
    let menu = format!("desktop-apps-actions-{OUTLOOK}");
    click_debug_selector(cx, selector(menu.clone()));
    cx.run_until_parked();
    click_debug_selector(cx, selector(format!("{menu}-option-disconnect")));
    cx.run_until_parked();
    rendered_bounds(cx, "desktop-inbox-question");
    assert!(!inbox_requests(&workspace, cx)
        .iter()
        .any(|request| request.starts_with("DISCONNECT")));
    click_debug_selector(cx, "desktop-inbox-confirm");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-inbox-question");
    let requests = inbox_requests(&workspace, cx);
    assert_eq!(
        requests.last().map(String::as_str),
        Some("DISCONNECT outlook sample-outlook")
    );
    assert!(!requests
        .iter()
        .any(|request| request.starts_with("CALENDAR")));
}

#[gpui::test]
fn keep_and_escape_leave_the_account_connected(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = inbox_page(cx);
    let menu = format!("desktop-apps-actions-{GMAIL}");
    for leave in ["keep", "escape"] {
        click_debug_selector(cx, selector(menu.clone()));
        cx.run_until_parked();
        click_debug_selector(cx, selector(format!("{menu}-option-disconnect")));
        cx.run_until_parked();
        rendered_bounds(cx, "desktop-inbox-question");
        // Keep holds focus, so Enter or Escape never disconnects by
        // accident.
        let keep_focused = workspace.update_in(cx, |ws, window, cx| {
            ws.apps_settings
                .read(cx)
                .inbox_keep_focused_for_test(window, cx)
        });
        assert!(keep_focused);
        if leave == "keep" {
            click_debug_selector(cx, "desktop-inbox-keep");
        } else {
            press_key(cx, "escape");
        }
        cx.run_until_parked();
        assert_no_rendered_bounds(cx, "desktop-inbox-question");
        // Settings stays open on Inbox.
        rendered_bounds(cx, selector(format!("desktop-inbox-account-{GMAIL}")));
    }
    assert!(!inbox_requests(&workspace, cx)
        .iter()
        .any(|request| request.contains("DISCONNECT") || request.contains("disconnect")));
}

#[gpui::test]
fn tab_reaches_add_account_every_switch_and_menu(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = inbox_page(cx);
    let handles = workspace.read_with(cx, |ws, cx| {
        ws.apps_settings.read(cx).inbox_focus_for_test(cx)
    });
    // Add account, five switches (three Mail, two Calendar), three menus.
    assert_eq!(
        handles.len(),
        9,
        "{:?}",
        handles.iter().map(|(key, _)| key).collect::<Vec<_>>()
    );
    let mut reached = std::collections::HashSet::new();
    for _ in 0..200 {
        press_key(cx, "tab");
        let focused = cx.update(|window, cx| window.focused(cx));
        if let Some((key, _)) = handles
            .iter()
            .find(|(_, handle)| Some(handle) == focused.as_ref())
        {
            reached.insert(key.clone());
        }
        if reached.len() == handles.len() {
            break;
        }
    }
    let missed: Vec<_> = handles
        .iter()
        .filter(|(key, _)| !reached.contains(key))
        .map(|(key, _)| key)
        .collect();
    assert!(missed.is_empty(), "Tab never reached {missed:?}");
    // Enter opens Add account and picks Microsoft.
    let add = handles[0].1.clone();
    cx.update(|window, cx| add.focus(window, cx));
    press_key(cx, "enter");
    rendered_bounds(cx, "desktop-inbox-add-option-microsoft");
    press_key(cx, "down");
    press_key(cx, "enter");
    assert_eq!(
        inbox_requests(&workspace, cx).last().map(String::as_str),
        Some("ADD outlook")
    );
}

#[gpui::test]
fn an_empty_inbox_offers_each_family_by_its_mark(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(gpui::px(1400.0), gpui::px(2000.0)));
    workspace.update_in(cx, |ws, window, cx| {
        ws.open_settings(&OpenSettings, window, cx);
        ws.set_settings_section(super::super::SettingsSection::Inbox, cx);
        ws.apps_settings
            .update(cx, |apps, cx| apps.smoke_inbox_fixture(Vec::new(), cx));
    });
    cx.run_until_parked();
    rendered_bounds(cx, "desktop-inbox-empty");
    rendered_bounds(cx, "desktop-inbox-add-google");
    click_debug_selector(cx, "desktop-inbox-add-microsoft");
    cx.run_until_parked();
    assert_eq!(
        inbox_requests(&workspace, cx).last().map(String::as_str),
        Some("ADD outlook")
    );
}
