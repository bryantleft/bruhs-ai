//! Where Today's lists went when the Today app was removed: Tasks has
//! Overdue and Waiting on views, Meetings has Follow ups and Decisions,
//! and Calendar plans the day.

use super::*;
use crate::views::workspace::tasks_sidebar_ui::TaskView;

fn task(id: &str, due: Option<&str>, waiting: Option<&str>, done: bool) -> DesktopWorkItem {
    DesktopWorkItem {
        id: id.into(),
        project_id: None,
        title: id.into(),
        description: None,
        status: if done {
            DesktopWorkItemStatus::Done
        } else {
            DesktopWorkItemStatus::Todo
        },
        priority: DesktopPriority::Medium,
        due_date: due.map(Into::into),
        planning: WorkItemPlanning {
            waiting_on: waiting.map(Into::into),
            ..WorkItemPlanning::default()
        },
        source: None,
        updated_at: EpochMs::UNIX_EPOCH,
    }
}

fn listed(workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
    workspace.read_with(cx, |workspace, _| {
        workspace
            .filtered_work_items()
            .map(|item| item.id.clone())
            .collect()
    })
}

fn press(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    click_debug_selector(cx, selector);
    cx.run_until_parked();
}

/// Tasks' sidebar lists Overdue and Waiting on under All tasks, with
/// counts of open tasks only; each narrows the page to those tasks across
/// every project, and choosing All tasks or a project leaves the view.
#[gpui::test]
fn tasks_list_overdue_and_waiting_work(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = docked_workspace(cx, AppView::Tasks, 800.0);
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.projects = vec![DesktopProject {
            id: "launch".into(),
            name: "Launch".into(),
        }];
        let mut in_project = task("late-in-project", Some("2000-01-02"), None, false);
        in_project.project_id = Some("launch".into());
        workspace.work_items = vec![
            task("late", Some("2000-01-01"), None, false),
            task("late-done", Some("2000-01-01"), None, true),
            task("blocked", None, Some("Grace"), false),
            task("blocked-blank", None, Some("  "), false),
            task("later", Some("2999-01-01"), None, false),
            in_project,
        ];
        cx.notify();
    });
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.task_view_count(TaskView::Overdue), 2);
        assert_eq!(workspace.task_view_count(TaskView::WaitingOn), 1);
    });

    press(cx, "desktop-tasks-view-overdue");
    assert_eq!(listed(&workspace, cx), ["late", "late-in-project"]);
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.selected_project_name(), "Overdue");
    });

    press(cx, "desktop-tasks-view-waiting");
    assert_eq!(listed(&workspace, cx), ["blocked"]);

    press(
        cx,
        leaked_debug_selector(format!(
            "desktop-project-row-{}",
            crate::views::workspace::element_key("launch")
        )),
    );
    assert_eq!(
        listed(&workspace, cx),
        ["late-in-project"],
        "a project leaves the view"
    );

    press(cx, "desktop-tasks-view-overdue");
    press(cx, "desktop-project-all");
    assert_eq!(listed(&workspace, cx).len(), 6, "All tasks leaves the view");
}

/// Meetings' sidebar lists Follow ups and Decisions from the last two
/// weeks of meetings. A follow up opens its person on People, even past a
/// People search that hides them; a decision opens its meeting.
#[gpui::test]
fn meetings_list_follow_ups_and_decisions(cx: &mut gpui::TestAppContext) {
    use bruhs_models::{
        Meeting, MeetingSummary, ObservationKind, PersonObservation, PersonProfile,
    };

    // Opening a meeting reads through the real Tokio adapter.
    cx.executor().allow_parking();
    let (workspace, cx) = docked_workspace(cx, AppView::Meetings, 800.0);
    let hour_ago = EpochMs::now().as_f64() - 3_600_000.0;
    let month_ago = EpochMs::now().as_f64() - 30.0 * 86_400_000.0;
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.meetings_hub.update(cx, |hub, _| {
            let summary = |decision: &str| MeetingSummary {
                tldr: String::new(),
                action_items: vec![],
                decisions: vec![decision.into()],
                topics: vec![],
                generated_by: "fixture".into(),
                generated_at: 1,
            };
            let mut roadmap = Meeting::new("Roadmap review", hour_ago);
            roadmap.id = "meeting-roadmap".into();
            roadmap.summary = Some(summary("Ship the beta on Friday"));
            let mut old = Meeting::new("Old sync", month_ago);
            old.id = "meeting-old".into();
            old.summary = Some(summary("Too old to list"));
            hub.meetings = vec![roadmap, old];
            let mut ada = PersonProfile::new("Ada");
            ada.id = "person-ada".into();
            ada.observations.push(PersonObservation {
                at_meeting_id: "meeting-roadmap".into(),
                kind: ObservationKind::ActionItemOwner,
                text: "Send the launch notes".into(),
                created_at: EpochMs::saturating_from_f64(hour_ago).as_millis(),
            });
            hub.people = vec![ada.into(), PersonProfile::new("Grace").into()];
        });
        workspace
            .people_page
            .search_input
            .update(cx, |input, cx| input.set_value("Grace", window, cx));
        cx.notify();
    });
    cx.run_until_parked();

    press(cx, "desktop-meetings-view-follow-ups");
    assert_rendered_bounds(cx, "desktop-meetings-follow-ups");
    assert_no_rendered_bounds(cx, "desktop-meetings-follow-up-1");
    press(cx, "desktop-meetings-follow-up-0");
    workspace.update_in(cx, |workspace, window, cx| {
        assert_eq!(workspace.active_view, AppView::People);
        assert_eq!(workspace.expanded_person_id.as_deref(), Some("person-ada"));
        assert_eq!(
            workspace.people_page.search_input.read(cx).value().as_ref(),
            "",
            "a search that hides the profile is cleared"
        );
        assert!(workspace.workspace_focus_handle.is_focused(window));
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_sidebar_view(AppView::Meetings, window, cx);
    });
    cx.run_until_parked();
    press(cx, "desktop-meetings-view-decisions");
    assert_rendered_bounds(cx, "desktop-meetings-decisions");
    assert_no_rendered_bounds(cx, "desktop-meetings-decision-1");
    press(cx, "desktop-meetings-decision-0");
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.active_view,
            AppView::MeetingDetail {
                meeting_id: "meeting-roadmap".into()
            }
        );
    });
}
