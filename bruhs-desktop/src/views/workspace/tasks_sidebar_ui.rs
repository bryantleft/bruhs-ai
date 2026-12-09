//! The Tasks app's sidebar: All tasks, then each project with its open
//! tasks' count, then New project. While this sidebar is hidden or a
//! drawer, the page's "Projects" button opens the same list in a dialog.

use super::inbox_sidebar_ui::{app_sidebar_row, sidebar_section_heading};
use super::sidebar_ui::SIDEBAR_CONTROLS_X_PADDING_PX;
use super::*;
use bruhs_ui::press::on_press_view;
use std::collections::HashMap;

const PROJECTS_TITLE: &str = "Projects";
const TASKS_SIDEBAR_GAP_PX: f32 = 2.0;
/// Where a project's Delete sits, over the count it replaces on hover.
const TASKS_SIDEBAR_ACTION_RIGHT_PX: f32 = 4.0;

impl Workspace {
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
                self.selected_project_id.is_none(),
                None,
            ),
            cx,
            |this, _window, cx| this.select_project(None, cx),
        );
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
            app_sidebar_row(
                "desktop-project-new".to_string(),
                bruhs_ui::icons::PLUS,
                SharedString::from(TASKS_NEW_PROJECT_LABEL),
                None,
                false,
                None,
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
            .child(all)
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
