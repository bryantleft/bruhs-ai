//! The Calendar's popovers and rail, by what a pointer and the keys do:
//! an event's card, drafting in place, drawing a range, dropping a task on
//! the grid, and the rail beside it.

use super::*;

fn calendar(cx: &mut gpui::TestAppContext) -> (Entity<Workspace>, &mut gpui::VisualTestContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().expect("desktop state should initialize"));
        crate::clock_format::set_for_test(true);
    });
    let cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let captured = cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *captured.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = cell.borrow().clone().expect("workspace");
    cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Calendar;
        workspace.calendar_mode = DesktopCalendarMode::Week;
        workspace.calendar_anchor = Date::new(2026, 5, 12).expect("a date");
        workspace.calendar_events.clear();
        workspace.work_items.clear();
        workspace.calendar_timegrid_autoscroll.set(false);
        workspace.calendar_timegrid_scroll.set_offset(gpui::point(
            gpui::px(0.0),
            -gpui::px(DESKTOP_HOUR_ROW_PX * 8.0),
        ));
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn hour_slot(date: &str, hour: u32) -> &'static str {
    leaked_debug_selector(format!("desktop-calendar-timegrid-hour-{date}-{hour}"))
}

#[gpui::test]
fn an_event_opens_a_card_that_edits_deletes_and_closes(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = calendar(cx);
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.calendar_events = vec![DesktopCalendarEvent {
            id: "review".into(),
            title: "Design review".into(),
            start_at: dt(2026, 5, 12, 10, 0),
            end_at: dt(2026, 5, 12, 11, 30),
            color: Some("pandan".into()),
            notes: Some("Bring the mocks".into()),
            ..Default::default()
        }];
        cx.notify();
    });
    cx.run_until_parked();
    let block = calendar_timegrid_event_debug_selector("review");

    click_debug_selector(cx, block);
    cx.run_until_parked();
    let card = rendered_bounds(cx, "desktop-calendar-event-card");
    let block_bounds = rendered_bounds(cx, block);
    assert!(
        card.left() >= block_bounds.right(),
        "a Tuesday card opens to the right: {card:?} {block_bounds:?}"
    );
    workspace.read_with(cx, |workspace, _| {
        assert!(
            !workspace.event_create_visible(),
            "a click opens the card, not the dialog"
        );
    });

    // Escape closes the card and keeps the event.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-calendar-event-card");

    click_debug_selector(cx, block);
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-calendar-card-delete");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.calendar_events.is_empty());
        assert!(!workspace.calendar_popover_open());
    });
}

#[gpui::test]
fn a_click_on_the_grid_drafts_an_event_named_in_place(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = calendar(cx);
    click_debug_selector(cx, hour_slot("2026-05-12", 14));
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-calendar-composer");
    assert_rendered_bounds(cx, "desktop-calendar-draft-2026-05-12");

    // An empty title creates nothing.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.calendar_events.is_empty())
    });

    cx.simulate_input("Pairing");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        let [event] = workspace.calendar_events.as_slice() else {
            panic!("one event, not {}", workspace.calendar_events.len());
        };
        assert_eq!(event.title, "Pairing");
        assert_eq!(event.start_at, dt(2026, 5, 12, 14, 0));
        assert_eq!(event.end_at, dt(2026, 5, 12, 15, 0));
        assert!(!workspace.calendar_popover_open());
    });
    assert_no_rendered_bounds(cx, "desktop-calendar-composer");
}

#[gpui::test]
fn a_drag_down_a_day_draws_the_event_range(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = calendar(cx);
    let nine = rendered_bounds(cx, hour_slot("2026-05-13", 9));
    let eleven = rendered_bounds(cx, hour_slot("2026-05-13", 11));
    let from = gpui::point(nine.center().x, nine.top() + gpui::px(4.0));
    let to = gpui::point(
        eleven.center().x,
        eleven.top() + gpui::px(DESKTOP_HOUR_ROW_PX / 2.0),
    );
    cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(
        gpui::point(from.x, from.y + gpui::px(12.0)),
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        to,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-calendar-draft-2026-05-13");
    cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-calendar-composer");
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.calendar_draft_on(Date::new(2026, 5, 13).expect("a date")),
            Some((dt(2026, 5, 13, 9, 0), dt(2026, 5, 13, 11, 30)))
        );
    });
    more_options_from_calendar_composer(cx);
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.event_create_visible());
        assert_eq!(
            workspace.event_create_end_input.read(cx).value().as_ref(),
            "2026-05-13T11:30"
        );
    });
}

#[gpui::test]
fn a_task_dragged_from_the_rail_becomes_a_focus_block(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = calendar(cx);
    workspace.update_in(cx, |workspace, _window, cx| {
        let planning = WorkItemPlanning {
            estimate_minutes: Some(45),
            ..Default::default()
        };
        workspace.work_items = vec![DesktopWorkItem {
            id: "task-1".into(),
            project_id: None,
            title: "Write the brief".into(),
            description: None,
            status: DesktopWorkItemStatus::Todo,
            priority: DesktopPriority::Medium,
            due_date: None,
            planning,
            source: None,
            updated_at: EpochMs::UNIX_EPOCH,
        }];
        cx.notify();
    });
    cx.run_until_parked();
    let row = rendered_bounds(
        cx,
        leaked_debug_selector(format!(
            "desktop-calendar-rail-task-{}",
            super::super::element_key("task-1")
        )),
    );
    let ten = rendered_bounds(cx, hour_slot("2026-05-14", 10));
    let start = gpui::point(row.left() + gpui::px(24.0), row.center().y);
    let target = gpui::point(ten.center().x, ten.top() + gpui::px(2.0));
    cx.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(
        gpui::point(start.x - gpui::px(20.0), start.y),
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        target,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-calendar-task-drop-2026-05-14");
    cx.simulate_mouse_up(target, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, _| {
        let [block] = workspace.calendar_events.as_slice() else {
            panic!("one block, not {}", workspace.calendar_events.len());
        };
        assert_eq!(block.title, "Focus: Write the brief");
        assert_eq!(block.start_at, dt(2026, 5, 14, 10, 0));
        assert_eq!(block.end_at, dt(2026, 5, 14, 10, 45));
        assert!(workspace.work_items[0].planning.has_time_block(&block.id));
        assert_eq!(workspace.calendar_page.task_drop, None);
    });
    assert_no_rendered_bounds(cx, "desktop-calendar-task-drop-2026-05-14");
}

#[gpui::test]
fn the_rail_docks_beside_the_grid_and_hides_from_the_header(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = calendar(cx);
    let rail = rendered_bounds(cx, "desktop-scheduling-scroll");
    let page = rendered_bounds(cx, "desktop-calendar-page");
    assert!((rail.right() - page.right()).abs() < gpui::px(1.0));
    assert_rendered_bounds(cx, "desktop-calendar-mini-month");
    let grid = rendered_bounds(cx, "desktop-calendar-timegrid-7");
    assert!(
        grid.right() <= rail.left() + gpui::px(1.0),
        "the grid ends at the rail"
    );

    // A day in the mini month moves the page there.
    click_debug_selector(cx, "desktop-calendar-mini-day-2026-05-20");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.calendar_anchor,
            Date::new(2026, 5, 20).expect("a date")
        );
    });

    click_debug_selector(cx, "desktop-calendar-scheduling");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-scheduling-scroll");
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.calendar_rail_hidden);
        assert!(
            workspace.snapshot(cx).calendar_rail_hidden,
            "it stays hidden"
        );
    });
    click_debug_selector(cx, "desktop-calendar-scheduling");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-scheduling-scroll");
}

/// The docked sidebar holds the month and the calendars; the rail keeps
/// the tasks and scheduling, and takes the month back when the sidebar
/// hides.
#[gpui::test]
fn the_sidebar_holds_the_month_and_the_calendars(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = calendar(cx);
    let sidebar = rendered_bounds(cx, "desktop-calendar-sidebar");
    let month = rendered_bounds(cx, "desktop-calendar-mini-month");
    let calendars = rendered_bounds(cx, "desktop-calendar-sidebar-calendars");
    assert!(
        sidebar.contains(&month.center()),
        "the month is in the sidebar"
    );
    assert!(sidebar.contains(&calendars.center()));
    assert_no_rendered_bounds(cx, "desktop-calendar-rail-calendars");
    let rail = rendered_bounds(cx, "desktop-scheduling-scroll");
    assert!(rail.contains(&rendered_bounds(cx, "desktop-calendar-rail-tasks").center()));

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.sidebar_visible = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-calendar-sidebar");
    let rail = rendered_bounds(cx, "desktop-scheduling-scroll");
    let month = rendered_bounds(cx, "desktop-calendar-mini-month");
    assert!(
        rail.contains(&month.center()),
        "the rail takes the month back"
    );
    assert_rendered_bounds(cx, "desktop-calendar-rail-calendars");
}

/// The page's keys wait while a card or composer is open.
#[gpui::test]
fn calendar_keys_wait_for_an_open_popover(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = calendar(cx);
    click_debug_selector(cx, hour_slot("2026-05-12", 9));
    cx.run_until_parked();
    cx.simulate_input("j");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(
            workspace.calendar_anchor,
            Date::new(2026, 5, 12).expect("a date")
        );
        assert_eq!(
            workspace
                .calendar_page
                .title_input
                .read(cx)
                .value()
                .as_ref(),
            "j",
            "j is typed into the title"
        );
    });
}

/// Narrow, the Calendar's bar stays one row in the window's top bar: the
/// year and New event's words go, then Day / Week / Month become a menu,
/// rather than the bar wrapping over the grid.
#[gpui::test]
fn the_calendar_bar_narrows_inside_the_top_bar(cx: &mut gpui::TestAppContext) {
    let (_workspace, cx) = calendar(cx);
    for width in [1280.0, 900.0, 640.0, 420.0] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(800.0)));
        cx.run_until_parked();
        let bar = cx
            .debug_bounds("desktop-workspace-navigation")
            .expect("the top bar");
        for control in [
            "desktop-calendar-title",
            "desktop-calendar-prev",
            "desktop-calendar-today",
            "desktop-calendar-next",
            "desktop-calendar-scheduling",
            if cx.debug_bounds("desktop-calendar-mode-week").is_some() {
                "desktop-calendar-mode-week"
            } else {
                "desktop-calendar-mode-menu"
            },
            "desktop-calendar-new-event",
        ] {
            let bounds = cx.debug_bounds(control).expect(control);
            assert!(
                bounds.top() >= bar.top()
                    && bounds.bottom() <= bar.bottom()
                    && bounds.right() <= bar.right(),
                "{control} at {width}: {bounds:?} outside {bar:?}"
            );
        }
        if width < 700.0 {
            assert!(
                cx.debug_bounds("desktop-calendar-mode-menu").is_some(),
                "narrow, the views are a menu"
            );
        }
    }
}

#[gpui::test]
fn the_narrow_view_menu_works_from_the_keyboard(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = calendar(cx);
    cx.simulate_resize(gpui::size(gpui::px(420.0), gpui::px(800.0)));
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-calendar-mode-menu");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.calendar_mode_menu_open, "a click opens the menu");
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.calendar_mode_menu_open, "Escape closes it");
    });
    // Focus stays on the trigger: Enter opens it, Down lands on the
    // current view (Week), a second Down on Month, and Enter picks it.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.calendar_mode_menu_open, "Enter opens the menu");
    });
    cx.simulate_keystrokes("down down enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.calendar_mode, DesktopCalendarMode::Month);
        assert!(
            !workspace.calendar_mode_menu_open,
            "picking closes the menu"
        );
    });
}
