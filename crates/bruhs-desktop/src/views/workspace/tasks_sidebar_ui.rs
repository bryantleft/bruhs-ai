//! The Tasks app's sidebar: All tasks, the Overdue and Waiting on views,
//! then each project with its open tasks' count, then New project. While
//! this sidebar is hidden or a drawer, the page's "Projects" button opens
//! the same list in a dialog.

use super::inbox_sidebar_ui::{app_sidebar_add_row, app_sidebar_row, sidebar_section_heading};
use super::sidebar_ui::SIDEBAR_CONTROLS_X_PADDING_PX;
use super::*;
use bruhs_ui::press::on_press_view;
use std::collections::HashMap;

const PROJECTS_TITLE: &str = "Projects";
const TASKS_SIDEBAR_GAP_PX: f32 = 2.0;
/// Where a project's Delete sits, over the count it replaces on hover.
const TASKS_SIDEBAR_ACTION_RIGHT_PX: f32 = 4.0;

/// Which tasks the page lists: every task (narrowed by the chosen
/// project), or the open ones that are overdue or waiting on someone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TaskView {
    #[default]
    All,
    Overdue,
    WaitingOn,
}

impl TaskView {
    /// The views the sidebar lists under All tasks.
    pub(super) const VIEWS: [Self; 2] = [Self::Overdue, Self::WaitingOn];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => TASKS_ALL_PROJECTS_LABEL,
            Self::Overdue => "Overdue",
            Self::WaitingOn => "Waiting on",
        }
    }

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Overdue => "overdue",
            Self::WaitingOn => "waiting",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::All => bruhs_ui::icons::LIST_CHECKS,
            Self::Overdue => assets::ALERT_TRIANGLE_ICON_PATH,
            Self::WaitingOn => assets::CLOCK_ICON_PATH,
        }
    }

    /// The list's words when the view holds nothing.
    pub(super) fn empty_heading(self) -> &'static str {
        match self {
            Self::All => "No tasks yet",
            Self::Overdue => bruhs_models::planning_copy::OVERDUE_EMPTY,
            Self::WaitingOn => bruhs_models::planning_copy::WAITING_ON_EMPTY,
        }
    }
}

impl Workspace {
    /// Today's date as tasks store due dates, `YYYY-MM-DD`.
    pub(super) fn task_today_key(&self) -> String {
        self.planning_now()
            .date()
            .format(DESKTOP_DATE_FORMAT)
            .to_string()
    }

    /// Whether `item` belongs in `view` on the day `today_key`.
    pub(super) fn task_in_view(item: &DesktopWorkItem, view: TaskView, today_key: &str) -> bool {
        let completed = item.status.is_completed();
        match view {
            TaskView::All => true,
            TaskView::Overdue => {
                bruhs_models::task_is_overdue(completed, item.due_date.as_deref(), today_key)
            }
            TaskView::WaitingOn => bruhs_models::task_is_waiting(completed, &item.planning),
        }
    }

    /// How many tasks `view` lists, across every project.
    pub(super) fn task_view_count(&self, view: TaskView) -> usize {
        let today = self.task_today_key();
        self.work_items
            .iter()
            .filter(|item| Self::task_in_view(item, view, &today))
            .count()
    }

    /// Show `view` across every project.
    pub(super) fn select_task_view(&mut self, view: TaskView, cx: &mut Context<'_, Self>) {
        self.select_project(None, cx);
        self.task_view = view;
        self.reset_task_pages();
        cx.notify();
    }

    /// Open tasks in all, and in each project.
    pub(super) fn open_task_counts(&self) -> (usize, HashMap<&str, usize>) {
        let mut by_project = HashMap::new();
        let mut total = 0;
        for item in self
            .work_items
            .iter()
            .filter(|item| !item.status.is_completed())
        {
            total += 1;
            if let Some(project) = item.project_id.as_deref() {
                *by_project.entry(project).or_insert(0) += 1;
            }
        }
        (total, by_project)
    }

    pub(super) fn render_tasks_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let (total, by_project) = self.open_task_counts();
        let all = on_press_view(
            app_sidebar_row(
                "desktop-project-all".to_string(),
                bruhs_ui::icons::LIST_CHECKS,
                SharedString::from(TASKS_ALL_PROJECTS_LABEL),
                Some(total).filter(|count| *count > 0),
                self.selected_project_id.is_none() && self.task_view == TaskView::All,
                None,
            ),
            cx,
            |this, _window, cx| this.select_project(None, cx),
        );
        let views = TaskView::VIEWS.map(|view| {
            on_press_view(
                app_sidebar_row(
                    format!("desktop-tasks-view-{}", view.key()),
                    view.icon(),
                    SharedString::from(view.label()),
                    Some(self.task_view_count(view)).filter(|count| *count > 0),
                    self.task_view == view,
                    None,
                ),
                cx,
                move |this, _window, cx| this.select_task_view(view, cx),
            )
        });
        let projects = self.projects.iter().map(|project| {
            let key = element_key(&project.id);
            let group = SharedString::from(format!("desktop-project-row-{key}"));
            let chosen = self.selected_project_id.as_deref() == Some(project.id.as_str());
            let id = project.id.clone();
            on_press_view(
                app_sidebar_row(
                    format!("desktop-project-row-{key}"),
                    bruhs_ui::icons::FOLDER,
                    SharedString::from(project.name.clone()),
                    by_project.get(project.id.as_str()).copied(),
                    chosen,
                    Some(group.clone()),
                )
                .relative()
                .group(group.clone())
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right(px(TASKS_SIDEBAR_ACTION_RIGHT_PX))
                        .flex()
                        .items_center()
                        .child(self.render_project_delete(&project.id, group, cx)),
                ),
                cx,
                move |this, _window, cx| this.select_project(Some(id.clone()), cx),
            )
        });
        let new_project = on_press_view(
            app_sidebar_add_row(
                "desktop-project-new".to_string(),
                SharedString::from(TASKS_NEW_PROJECT_LABEL),
            ),
            cx,
            |this, _window, cx| this.create_project(cx),
        );
        div()
            .id("desktop-project-sidebar")
            .debug_selector(|| "desktop-project-sidebar".to_string())
            .role(Role::Navigation)
            .aria_label("Tasks")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(SIDEBAR_CONTROLS_X_PADDING_PX))
            .pb_2()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(TASKS_SIDEBAR_GAP_PX))
                    .child(all)
                    .children(views),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(TASKS_SIDEBAR_GAP_PX))
                    .child(sidebar_section_heading(PROJECTS_TITLE))
                    .child(
                        div()
                            .id("desktop-tasks-projects")
                            .role(Role::List)
                            .aria_label(PROJECTS_TITLE)
                            .flex()
                            .flex_col()
                            .gap(px(TASKS_SIDEBAR_GAP_PX))
                            .children(projects)
                            .child(new_project),
                    ),
            )
            .into_any_element()
    }
}
