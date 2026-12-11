//! The Calendar page's right rail: open tasks to drag onto the grid,
//! scheduling links and planning. The mini month and the calendars shown
//! live in the app's sidebar; while that sidebar is hidden or a drawer, the
//! rail carries them on top. On a narrow page the rail opens over the grid
//! as a drawer.

use super::*;
use bruhs_ui::press::on_press_view;
use bruhs_ui::zoom::px;
use std::rc::Rc;

pub(super) const CALENDAR_RAIL_WIDTH_PX: f32 = 264.0;
/// The page keeps the rail docked from this width; below it the rail is a
/// drawer over the grid.
pub(super) const CALENDAR_RAIL_DOCK_MIN_PX: f32 = 960.0;
const RAIL_PADDING_PX: f32 = 12.0;
const RAIL_SECTION_GAP_PX: f32 = 18.0;
const RAIL_HEADING_TEXT_SIZE_PX: f32 = 12.0;
const RAIL_ROW_TEXT_SIZE_PX: f32 = 12.0;
const RAIL_META_TEXT_SIZE_PX: f32 = 11.0;
const RAIL_ROW_RADIUS_PX: f32 = 6.0;
const RAIL_LIST_X_PADDING_PX: f32 = 6.0;
const RAIL_TASKS_SHOWN: usize = 8;
const TASK_DRAG_BG_OPACITY: f32 = 0.32;
const TASK_PREVIEW_BG_OPACITY: f32 = 0.22;

/// A task dragged from the rail onto a day column, to become a focus
/// block of its estimate.
#[derive(Clone)]
pub(super) struct CalendarTaskDrag {
    pub(super) task_id: String,
    pub(super) title: String,
    pub(super) minutes: u32,
}

impl Render for CalendarTaskDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .rounded(px(RAIL_ROW_RADIUS_PX))
            .border_1()
            .border_color(theme::blueberry_400())
            .bg(theme::blueberry_500().opacity(TASK_DRAG_BG_OPACITY))
            .px_2()
            .py_1()
            .text_xs()
            .text_color(theme::rambutan_100())
            .flex()
            .gap_2()
            .child(self.title.clone())
            .child(
                div()
                    .text_color(theme::rambutan_300())
                    .child(format!("{}m", self.minutes)),
            )
    }
}

/// Where a dragged task would land: its day and start, in seconds from
/// that day's midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CalendarTaskDrop {
    pub(super) date: Date,
    pub(super) start_seconds: i64,
    pub(super) minutes: u32,
}

impl CalendarTaskDrop {
    pub(super) fn range(&self) -> (DateTime, DateTime) {
        let length = i64::from(self.minutes.max(15)) * 60;
        let start = self
            .start_seconds
            .clamp(0, (DESKTOP_DAY_SECONDS - length).max(0));
        let midnight = at_hour(self.date, 0);
        (
            midnight + Span::seconds(start),
            midnight + Span::seconds((start + length).min(DESKTOP_DAY_SECONDS)),
        )
    }
}

/// A task's estimate as the rail and a focus block use it.
pub(super) fn task_block_minutes(item: &DesktopWorkItem) -> u32 {
    u32::from(item.planning.estimate_minutes.unwrap_or(60).max(15))
}

impl Workspace {
    /// Tasks still open with no time block: what the rail offers to place.
    pub(super) fn unscheduled_tasks(&self) -> impl Iterator<Item = &DesktopWorkItem> {
        self.work_items.iter().filter(|item| {
            !item.status.is_completed() && item.planning.time_block_event_ids.is_empty()
        })
    }

    /// Whether the page is wide enough to keep the rail beside the grid.
    pub(super) fn calendar_rail_docks(&self) -> bool {
        self.page_width_css.get() >= CALENDAR_RAIL_DOCK_MIN_PX
    }

    /// Whether the rail shows: docked unless hidden, or as a drawer once
    /// asked for on a narrow page.
    pub(super) fn calendar_rail_shown(&self) -> bool {
        if self.calendar_rail_docks() {
            !self.calendar_rail_hidden
        } else {
            self.scheduling_visible
        }
    }

    /// Places `task_id` as a focus block from `start_at` to `end_at`, linked
    /// to the task as its time block.
    pub(super) fn place_task_block(
        &mut self,
        task_id: &str,
        start_at: DateTime,
        end_at: DateTime,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some(task_index) = self.work_items.iter().position(|item| item.id == task_id) else {
            return false;
        };
        let event_id = bruhs_models::Uuid::new_v4().to_string();
        let title = self.work_items[task_index].title.clone();
        self.work_items[task_index]
            .planning
            .time_block_event_ids
            .push(event_id.clone());
        self.work_items[task_index].updated_at = EpochMs::now();
        self.calendar_events.push(DesktopCalendarEvent {
            id: event_id,
            title: format!("Focus: {title}"),
            start_at,
            end_at,
            all_day: false,
            color: Some("blueberry".to_string()),
            notes: Some(format!("Time block for task {task_id}")),
            ..Default::default()
        });
        self.scheduling_selected_task_id = None;
        self.scheduling_error = None;
        self.persist_and_notify(cx);
        true
    }

    pub(super) fn preview_task_drop(
        &mut self,
        drag: &DragMoveEvent<CalendarTaskDrag>,
        date: Date,
        cx: &mut Context<'_, Self>,
    ) {
        if !drag.bounds.contains(&drag.event.position) {
            return;
        }
        let minutes = drag.drag(cx).minutes;
        let pointer_y_px = bruhs_ui::zoom::css_px(drag.event.position.y - drag.bounds.origin.y);
        let drop = CalendarTaskDrop {
            date,
            start_seconds: timegrid_floor_seconds(pointer_y_px),
            minutes,
        };
        if self.calendar_page.task_drop != Some(drop) {
            self.calendar_page.task_drop = Some(drop);
            cx.notify();
        }
    }

    pub(super) fn drop_task_on(
        &mut self,
        drag: &CalendarTaskDrag,
        date: Date,
        cx: &mut Context<'_, Self>,
    ) {
        let drop = self
            .calendar_page
            .task_drop
            .take()
            .filter(|drop| drop.date == date)
            .unwrap_or(CalendarTaskDrop {
                date,
                start_seconds: 9 * 3600,
                minutes: drag.minutes,
            });
        let (start_at, end_at) = drop.range();
        self.place_task_block(&drag.task_id, start_at, end_at, cx);
    }

    pub(super) fn clear_task_drop(&mut self, cx: &mut Context<'_, Self>) {
        if self.calendar_page.task_drop.take().is_some() {
            cx.notify();
        }
    }

    /// Where a dragged task would land on `date`: a blueberry outline.
    pub(super) fn render_task_drop_preview(&self, date: Date) -> Option<AnyElement> {
        let drop = self
            .calendar_page
            .task_drop
            .filter(|drop| drop.date == date)?;
        let (start_at, end_at) = drop.range();
        let top = timegrid_datetime_offset_px(start_at, date);
        let height = timegrid_datetime_offset_px(end_at, date) - top;
        Some(
            div()
                .debug_selector(move || format!("desktop-calendar-task-drop-{date}"))
                .absolute()
                .top(px(top))
                .h(px(height.max(DESKTOP_TIMEGRID_MIN_DISPLAY_PX)))
                .left(px(CALENDAR_TIMEGRID_EVENT_INSET_PX))
                .right(px(CALENDAR_TIMEGRID_EVENT_INSET_PX))
                .rounded(px(CALENDAR_TIMEGRID_EVENT_RADIUS_PX))
                .border_1()
                .border_color(theme::blueberry_400())
                .bg(theme::blueberry_500().opacity(TASK_PREVIEW_BG_OPACITY))
                .px(px(CALENDAR_TIMEGRID_EVENT_X_PADDING_PX))
                .py(px(CALENDAR_TIMEGRID_EVENT_Y_PADDING_PX))
                .text_size(px(CALENDAR_TIMEGRID_EVENT_TIME_TEXT_SIZE_PX))
                .font_family(theme::UI_SMALL_FONT_FAMILY)
                .text_color(theme::blueberry_200())
                .child(format_time_range(start_at, end_at))
                .into_any_element(),
        )
    }

    /// The header's panel button: hides or shows the docked rail, or opens
    /// the drawer on a narrow page.
    pub(super) fn toggle_calendar_rail(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.calendar_rail_docks() {
            self.calendar_rail_hidden = !self.calendar_rail_hidden;
            self.scheduling_visible = false;
            self.persist_and_notify(cx);
        } else {
            self.toggle_scheduling_panel(window, cx);
        }
    }

    pub(super) fn rail_heading(text: &'static str) -> Div {
        div()
            .text_size(px(RAIL_HEADING_TEXT_SIZE_PX))
            .font_family(theme::UI_FONT_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::rambutan_400())
            .child(text)
    }

    pub(super) fn rail_section(heading: &'static str) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(Self::rail_heading(heading))
    }

    pub(super) fn render_rail_mini_month(&self, cx: &Context<'_, Self>) -> AnyElement {
        let anchor = self.calendar_anchor;
        let (year, month) = self
            .calendar_page
            .rail_month
            .unwrap_or((anchor.year(), anchor.month()));
        let step_view = cx.entity().downgrade();
        let pick_view = cx.entity().downgrade();
        let grid = bruhs_ui::date_picker::MonthGrid::new(
            year,
            month,
            Some((anchor.year(), anchor.month(), anchor.day())),
            Rc::new(move |delta, _window, cx| {
                let _ = step_view.update(cx, |this, cx| {
                    let first = Date::new(year, month, 1).unwrap_or(this.calendar_anchor);
                    let shown = shift_month(first, delta);
                    this.calendar_page.rail_month = Some((shown.year(), shown.month()));
                    cx.notify();
                });
            }),
            Rc::new(move |(y, m, d), _window, cx| {
                if let Some(date) = Date::new(y, m, d) {
                    let _ = pick_view.update(cx, |this, cx| {
                        this.calendar_anchor = date;
                        this.calendar_page.rail_month = None;
                        this.calendar_timegrid_autoscroll.set(true);
                        this.persist_and_notify(cx);
                    });
                }
            }),
        )
        .selector_prefix("desktop-calendar-mini");
        div()
            .debug_selector(|| "desktop-calendar-mini-month".to_string())
            .child(grid)
            .into_any_element()
    }

    fn render_rail_tasks(&self, cx: &Context<'_, Self>) -> AnyElement {
        let tasks: Vec<&DesktopWorkItem> = self.unscheduled_tasks().collect();
        let extra = tasks.len().saturating_sub(RAIL_TASKS_SHOWN);
        let rows = tasks.into_iter().take(RAIL_TASKS_SHOWN).map(|item| {
            let key = element_key(&item.id);
            let minutes = task_block_minutes(item);
            let drag = CalendarTaskDrag {
                task_id: item.id.clone(),
                title: item.title.clone(),
                minutes,
            };
            let find_id = item.id.clone();
            div()
                .id(("calendar-rail-task", key))
                .debug_selector(move || format!("desktop-calendar-rail-task-{key}"))
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(6.0))
                .py(px(3.0))
                .rounded(px(RAIL_ROW_RADIUS_PX))
                .text_size(px(RAIL_ROW_TEXT_SIZE_PX))
                .font_family(theme::UI_SMALL_FONT_FAMILY)
                .text_color(theme::rambutan_300())
                .cursor_grab()
                .hover(|el| el.bg(theme::fill_hover()))
                .on_drag(drag, |drag: &CalendarTaskDrag, _offset, _window, cx| {
                    cx.stop_propagation();
                    cx.new(|_| drag.clone())
                })
                .child(
                    div()
                        .size(px(CALENDAR_PILL_DOT_SIZE_PX))
                        .flex_shrink_0()
                        .rounded(px(CALENDAR_PILL_DOT_RADIUS_PX))
                        .border_1()
                        .border_color(theme::blueberry_400()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(item.title.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(RAIL_META_TEXT_SIZE_PX))
                        .text_color(theme::rambutan_500())
                        .child(format!("{minutes}m")),
                )
                .child(
                    div()
                        .id(("calendar-rail-task-find", key))
                        .debug_selector(move || format!("desktop-calendar-rail-task-find-{key}"))
                        .flex_shrink_0()
                        .px(px(4.0))
                        .rounded(px(4.0))
                        .text_size(px(RAIL_META_TEXT_SIZE_PX))
                        .text_color(theme::blueberry_300())
                        .tab_index(0)
                        .role(Role::Button)
                        .aria_label(format!("Find time for {}", item.title))
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                        .cursor_pointer()
                        .hover(|el| el.text_color(theme::blueberry_200()))
                        .map(|el| {
                            on_press_view(el, cx, move |this, _window, cx| {
                                this.scheduling_selected_task_id = Some(find_id.clone());
                                this.schedule_selected_task(cx);
                            })
                        })
                        .child("Find time"),
                )
                .into_any_element()
        });
        let empty = self.unscheduled_tasks().next().is_none();
        Self::rail_section("Unscheduled tasks")
            .debug_selector(|| "desktop-calendar-rail-tasks".to_string())
            .when(empty, |el| {
                el.child(
                    div()
                        .text_size(px(RAIL_META_TEXT_SIZE_PX))
                        .text_color(theme::rambutan_500())
                        .child("Every open task has time on the calendar."),
                )
            })
            .when(!empty, |el| {
                el.child(
                    div()
                        .text_size(px(RAIL_META_TEXT_SIZE_PX))
                        .text_color(theme::rambutan_500())
                        .child("Drag one onto the week or day to block time."),
                )
            })
            .children(rows)
            .when(extra > 0, |el| {
                el.child(
                    div()
                        .px(px(6.0))
                        .text_size(px(RAIL_META_TEXT_SIZE_PX))
                        .text_color(theme::rambutan_500())
                        .child(format!("+{extra} more in Tasks")),
                )
            })
            .into_any_element()
    }

    fn render_rail_calendars(&self, cx: &Context<'_, Self>) -> AnyElement {
        Self::rail_section("Calendars")
            .debug_selector(|| "desktop-calendar-rail-calendars".to_string())
            .text_size(px(RAIL_ROW_TEXT_SIZE_PX))
            .children(self.render_calendar_list(RAIL_LIST_X_PADDING_PX, cx))
            .into_any_element()
    }

    /// The calendars shown: this device's, then each Google calendar with
    /// its checkbox, or a link to connect one. `inset` lines the rows up
    /// with the list they sit in, which also sets their text size.
    pub(super) fn render_calendar_list(
        &self,
        inset: f32,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let hub = self.meetings_hub.read(cx);
        let mut calendars: Vec<&bruhs_models::Calendar> = hub.calendars.iter().collect();
        calendars.sort_by(|a, b| b.primary.cmp(&a.primary).then_with(|| a.name.cmp(&b.name)));
        let local_count = self.calendar_events.len();
        let rows = calendars.into_iter().map(|calendar| {
            let id = calendar.id.clone();
            let enabled = calendar.sync_enabled;
            let hub = self.meetings_hub.downgrade();
            div()
                .min_w_0()
                .px(px(inset))
                .child(
                    bruhs_ui::checkbox::Checkbox::new(SharedString::from(format!(
                        "desktop-calendar-rail-calendar-{}",
                        element_key(&calendar.id)
                    )))
                    .debug_selector(format!(
                        "desktop-calendar-rail-calendar-{}",
                        element_key(&calendar.id)
                    ))
                    .label(calendar.name.clone())
                    .aria_label(format!("Show {}", calendar.name))
                    .checked(enabled)
                    .color(event_color(calendar.color.as_deref()))
                    .on_click(move |checked, _window, cx| {
                        let id = id.clone();
                        let _ = hub.update(cx, |hub, cx| hub.set_calendar_sync(id, *checked, cx));
                    }),
                )
                .into_any_element()
        });
        let no_google = hub.calendars.is_empty();
        let mut list = vec![div()
            .px(px(inset))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_color(theme::rambutan_300())
            .child(
                div()
                    .size(px(CALENDAR_PILL_DOT_SIZE_PX + 2.0))
                    .rounded(px(CALENDAR_PILL_DOT_RADIUS_PX))
                    .bg(theme::persimmon_400()),
            )
            .child(div().flex_1().child("On this device"))
            .child(
                div()
                    .text_size(px(RAIL_META_TEXT_SIZE_PX))
                    .text_color(theme::rambutan_500())
                    .child(local_count.to_string()),
            )
            .into_any_element()];
        list.extend(rows);
        if no_google {
            list.push(
                div()
                    .id("calendar-rail-connect")
                    .debug_selector(|| "desktop-calendar-rail-connect".to_string())
                    .px(px(inset))
                    .text_size(px(RAIL_META_TEXT_SIZE_PX))
                    .text_color(theme::blueberry_300())
                    .tab_index(0)
                    .role(Role::Link)
                    .aria_label("Connect Google Calendar in Settings")
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .rounded(px(4.0))
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .cursor_pointer()
                    .hover(|el| el.text_color(theme::blueberry_200()))
                    .map(|el| {
                        on_press_view(el, cx, |this, window, cx| {
                            this.open_settings(&OpenSettings, window, cx);
                            this.set_settings_section(SettingsSection::Inbox, cx);
                        })
                    })
                    .child("Connect Google Calendar")
                    .into_any_element(),
            );
        }
        list
    }

    /// The rail: docked beside the grid, or a drawer over it on a narrow
    /// page. It keeps the scheduling panel's scroll and selectors.
    pub(super) fn render_calendar_rail(&self, cx: &Context<'_, Self>) -> AnyElement {
        let docked = self.calendar_rail_docks();
        // The docked sidebar already shows the month and the calendars.
        let sidebar_has_month = self.sidebar_docked_now.get();
        div()
            .id("desktop-scheduling-scroll")
            .debug_selector(|| "desktop-scheduling-scroll".into())
            .h_full()
            .w(px(CALENDAR_RAIL_WIDTH_PX))
            .flex_shrink_0()
            .when(docked, |el| {
                el.border_l_1()
                    .border_color(theme::longan_800().opacity(CALENDAR_HEADER_BORDER_OPACITY))
            })
            .when(!docked, |el| {
                el.absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .max_w_full()
                    .occlude()
                    .bg(theme::longan_900())
                    .border_l_1()
                    .border_color(theme::longan_700())
            })
            .overflow_y_scroll()
            .track_scroll(&self.scheduling_scroll)
            .child(
                div()
                    .p(px(RAIL_PADDING_PX))
                    .flex()
                    .flex_col()
                    .gap(px(RAIL_SECTION_GAP_PX))
                    .when(!sidebar_has_month, |el| {
                        el.child(self.render_rail_mini_month(cx))
                    })
                    .child(self.render_rail_tasks(cx))
                    .when(!sidebar_has_month, |el| {
                        el.child(self.render_rail_calendars(cx))
                    })
                    .child(self.render_scheduling_sections(cx)),
            )
            .vertical_scrollbar(&self.scheduling_scroll)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::CalendarTaskDrop;
    use bruhs_time::Date;

    #[test]
    fn a_dropped_task_keeps_its_estimate_inside_the_day() {
        let date = Date::new(2026, 12, 8).expect("date");
        let drop = CalendarTaskDrop {
            date,
            start_seconds: 14 * 3600 + 15 * 60,
            minutes: 45,
        };
        let (start, end) = drop.range();
        assert_eq!((start.hour(), start.minute()), (14, 15));
        assert_eq!((end.hour(), end.minute()), (15, 0));
        let late = CalendarTaskDrop {
            start_seconds: 23 * 3600 + 30 * 60,
            minutes: 90,
            ..drop
        };
        let (start, end) = late.range();
        assert_eq!((start.hour(), start.minute()), (22, 30));
        assert_eq!(
            end,
            Date::new(2026, 12, 9)
                .expect("date")
                .and_hms(0, 0, 0)
                .expect("midnight")
        );
    }
}
