use super::*;

#[gpui::test]
fn thread_details_branch_row_switches_the_active_checkout(cx: &mut gpui::TestAppContext) {
    let fixture = bruhs_os::temp::tempdir().unwrap();
    let git = |args: &[&str]| {
        let result = std::process::Command::new("git")
            .current_dir(fixture.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-b", "main"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "--allow-empty",
        "-m",
        "fixture",
    ]);
    git(&["branch", "feature"]);

    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(px(820.), px(720.)));
    let chat = workspace.update_in(cx, |ws, window, cx| {
        ws.new_thread_in_project(
            "Test".into(),
            fixture.path().to_str().unwrap().into(),
            window,
            cx,
        );
        let chat = ws.active_thread().unwrap().chat.clone();
        chat.update(cx, |chat, cx| {
            chat.choose_run_choice(
                bruhs_models::logic::run_place::WorkspaceChoice::Checkout,
                cx,
            );
            chat.refresh_git_branches(cx);
        });
        chat
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-thread-details-toggle");
    cx.run_until_parked();
    click_debug_selector(cx, "detail-branch");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-git-branch-menu");
    assert_rendered_bounds(cx, "thread-details-card");
    assert_rendered_bounds(cx, "detail-branch-option-feature");
    click_debug_selector(cx, "detail-branch-option-feature");
    cx.run_until_parked();
    assert_eq!(git(&["branch", "--show-current"]), "feature");
    assert_eq!(
        chat.read_with(cx, |chat, _| chat.branch_chip_label())
            .as_deref(),
        Some("feature")
    );
    assert_no_rendered_bounds(cx, "detail-branch-list");
    assert_rendered_bounds(cx, "thread-details-card");
    click_debug_selector(cx, "detail-changes");
    cx.run_until_parked();
    workspace.read_with(cx, |ws, _| assert!(ws.diff_panel_visible));
}
