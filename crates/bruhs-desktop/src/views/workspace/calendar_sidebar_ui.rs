//! The Calendar app's sidebar: the mini month to move the page, then the
//! calendars shown. The page's right rail keeps what acts on the grid,
//! open tasks to place and scheduling, and carries the month and the
//! calendars itself only while this sidebar is hidden or a drawer.

use super::inbox_sidebar_ui::sidebar_section_heading;
use super::sidebar_ui::{SIDEBAR_CONTROLS_X_PADDING_PX, SIDEBAR_SECTION_LABEL_INSET_PX};
use super::*;

const CALENDARS_TITLE: &str = "Calendars";
const CALENDAR_SIDEBAR_GAP_PX: f32 = 2.0;
/// The month's own padding, so its title lines up with the headings.
const CALENDAR_SIDEBAR_MONTH_INSET_PX: f32 = 2.0;

impl Workspace {
    pub(super) fn render_calendar_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let rows = self
            .render_calendar_list(SIDEBAR_SECTION_LABEL_INSET_PX, cx)
            .into_iter()
            .map(|row| {
                div()
                    .min_h(px(theme::APP_COMPACT_CONTROL_HEIGHT_PX))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
                    .child(row)
            });
        div()
            .id("desktop-calendar-sidebar")
            .debug_selector(|| "desktop-calendar-sidebar".to_string())
            .role(Role::Navigation)
            .aria_label("Calendar")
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
                    .px(px(CALENDAR_SIDEBAR_MONTH_INSET_PX))
                    .child(self.render_rail_mini_month(cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(CALENDAR_SIDEBAR_GAP_PX))
                    .child(sidebar_section_heading(CALENDARS_TITLE))
                    .child(
                        div()
                            .id("desktop-calendar-sidebar-calendars")
                            .debug_selector(|| "desktop-calendar-sidebar-calendars".to_string())
                            .role(Role::List)
                            .aria_label(CALENDARS_TITLE)
                            .flex()
                            .flex_col()
                            .gap(px(CALENDAR_SIDEBAR_GAP_PX))
                            .children(rows),
                    ),
            )
            .into_any_element()
    }
}
