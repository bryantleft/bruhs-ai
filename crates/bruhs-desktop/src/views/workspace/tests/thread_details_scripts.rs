use super::*;
use bruhs_core::git::ProjectAction;

#[gpui::test]
fn thread_details_scripts_open_the_project_editor_when_empty(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, _, code) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(px(820.), px(720.)));
    workspace.update_in(cx, |ws, _, cx| {
        ws.project_actions.clear();
        ws.select_thread_by_id(&code, cx);
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-thread-details-toggle");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "detail-script-picker");
    click_debug_selector(cx, "detail-add-script");
    cx.run_until_parked();
    workspace.read_with(cx, |ws, _| {
        assert!(ws.action_editor.open);
        assert_eq!(ws.settings_project_scope, "/tmp/alpha");
    });
}

#[gpui::test]
fn thread_details_scripts_remember_the_selected_action_per_project(cx: &mut gpui::TestAppContext) {
    // Running the script opens a real terminal: its PTY output reaches the
    // view from the Tokio runtime's thread, outside the test scheduler.
    cx.executor().allow_parking();
    let (workspace, cx, _, code) = thread_menu_workspace(cx);
    let checkout = bruhs_os::temp::tempdir().unwrap();
    cx.simulate_resize(gpui::size(px(820.), px(720.)));
    let action = |id: &str| ProjectAction {
        id: id.into(),
        name: id.into(),
        command: "pwd".into(),
        lifecycle: Default::default(),
        auto_open_preview: false,
        preview_url: None,
        shortcut: None,
    };
    workspace.update_in(cx, |ws, _, cx| {
        ws.select_thread_by_id(&code, cx);
        ws.active_thread().unwrap().chat.update(cx, |chat, cx| {
            chat.worktree_path = Some(checkout.path().to_string_lossy().into_owned());
            cx.notify();
        });
        ws.project_actions
            .insert("/tmp/alpha".into(), vec![action("build")]);
        ws.project_actions
            .insert(String::new(), vec![action("lint")]);
        ws.details
            .preferred_scripts
            .insert("/tmp/alpha".into(), "removed".into());
        cx.notify();
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-thread-details-toggle");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "detail-run-script");
    click_debug_selector(cx, "detail-script-picker");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "detail-script-picker-option-manage");
    assert_no_rendered_bounds(cx, "detail-script-picker-option-run-build");
    click_debug_selector(cx, "detail-script-picker-option-run-lint");
    cx.run_until_parked();
    workspace.read_with(cx, |ws, cx| {
        assert!(ws.active_view == AppView::Terminal);
        assert_eq!(
            ws.snapshot(cx).thread_preferred_scripts["/tmp/alpha"],
            "lint"
        );
    });
    // End the shell here, so its output pump is dropped on this thread
    // instead of waking a task after the test has finished, which aborts
    // the whole test binary.
    let panel = workspace.read_with(cx, |ws, _| ws.terminal_panel.clone());
    panel.update(cx, |panel, cx| {
        for id in panel.session_ids(cx) {
            panel.close(&id, cx);
        }
    });
    cx.run_until_parked();
}
