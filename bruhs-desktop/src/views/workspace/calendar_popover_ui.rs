//! The Calendar page's popovers: an event's card, opened by a click on the
//! event, and the composer for a new event drawn on the grid.

use super::*;
use bruhs_models::num::{ToFloatLossy, ToIntSaturating};
use bruhs_ui::press::on_press_view;
use bruhs_ui::zoom::px;

const CARD_WIDTH_PX: f32 = 288.0;
const CARD_GAP_PX: f32 = 8.0;
const CARD_PADDING_PX: f32 = 12.0;
const CARD_TITLE_TEXT_SIZE_PX: f32 = 14.0;
const CARD_META_TEXT_SIZE_PX: f32 = 12.0;
const CARD_NOTES_MAX_LINES: usize = 4;
const CARD_ACCENT_BAR_PX: f32 = 3.0;
const CARD_RADIUS_PX: f32 = 8.0;
const FIELD_RADIUS_PX: f32 = 4.0;
const DRAFT_BG_OPACITY: f32 = 0.55;
pub(super) const CALENDAR_DRAFT_TITLE_PLACEHOLDER: &str = "Add a title";
pub(super) const CALENDAR_MORE_OPTIONS_LABEL: &str = "More options";

/// Which side of its record a popover opens on, so it covers neither the
/// record nor the window edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CalendarPopoverSide {
    Right,
    Left,
    /// Over the record's right end: a Day column fills the page.
    Inside,
}

impl CalendarPopoverSide {
    /// Columns left of the middle open right, the rest open left, and a
    /// single column opens inside.
    pub(super) fn for_column(column: usize, columns: usize) -> Self {
        if columns <= 1 {
            Self::Inside
        } else if column * 2 < columns {
            Self::Right
        } else {
            Self::Left
        }
    }

    /// For a record in a week or month column.
    pub(super) fn for_date(date: Date, columns: usize) -> Self {
        let column = usize::try_from(date.weekday().num_days_from_sunday()).unwrap_or(0);
        Self::for_column(column, columns)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum CalendarPopover {
    /// An event's card: what, when, its notes and its actions.
    Event {
        event_id: String,
        /// The day it was opened on: an event over several days shows on
        /// each, and the card hangs from this one.
        date: Date,
        side: CalendarPopoverSide,
    },
    /// A new event drawn on the grid, waiting for its title.
    Draft {
        start_at: DateTime,
        end_at: DateTime,
        all_day: bool,
        side: CalendarPopoverSide,
    },
}

/// A range being drawn down a day column, in seconds from its midnight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CalendarRangeDraw {
    pub(super) date: Date,
    pub(super) anchor_seconds: i64,
    pub(super) pointer_seconds: i64,
    pub(super) side: CalendarPopoverSide,
}

impl CalendarRangeDraw {
    /// The drawn range, at least the grid's shortest event and inside the
    /// day.
    pub(super) fn range(&self) -> (DateTime, DateTime) {
        let (low, high) = if self.pointer_seconds < self.anchor_seconds {
            (self.pointer_seconds, self.anchor_seconds)
        } else {
            (self.anchor_seconds, self.pointer_seconds)
        };
        let low = low.clamp(
            0,
            DESKTOP_DAY_SECONDS - DESKTOP_TIMEGRID_MIN_DURATION_SECONDS,
        );
        let high = high
            .max(low + DESKTOP_TIMEGRID_MIN_DURATION_SECONDS)
            .min(DESKTOP_DAY_SECONDS);
        let midnight = at_hour(self.date, 0);
        (
            midnight + Span::seconds(low),
            midnight + Span::seconds(high),
        )
    }
}

/// Seconds from midnight at `offset_px` down a day column, rounded down to
/// the grid's snap so a range starts in the slot the pointer pressed.
pub(super) fn timegrid_floor_seconds(offset_px: f32) -> i64 {
    let minutes = (offset_px.max(0.0) / DESKTOP_HOUR_ROW_PX) * 60.0;
    let snap = DESKTOP_TIMEGRID_SNAP_MINUTES.to_f32_lossy();
    ((minutes / snap).floor() * snap).to_i64_saturating() * 60
}

/// The drag payload for drawing a range. Nothing follows the pointer: the
/// draft block in the column shows the range.
#[derive(Clone)]
pub(super) struct CalendarRangeDrag {
    pub(super) date: Date,
}

impl Render for CalendarRangeDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

pub(super) struct CalendarPageState {
    pub(super) open: Option<CalendarPopover>,
    pub(super) drawing: Option<CalendarRangeDraw>,
    pub(super) title_input: Entity<InputState>,
    /// The card's own focus, so keys reach it and Tab starts inside it.
    pub(super) card_focus: FocusHandle,
    /// Where focus goes back to when the popover closes.
    return_focus: Option<FocusHandle>,
    /// The month the rail's mini month shows, when stepped away from the
    /// page's own.
    pub(super) rail_month: Option<(i32, u32)>,
    /// Where a task dragged from the rail would land.
    pub(super) task_drop: Option<CalendarTaskDrop>,
    /// Where the pointer went down on the grid, in window pixels: a drawn
    /// range starts there, not where the drag began to move.
    pub(super) press_y: Option<Pixels>,
}

impl Workspace {
    pub(super) fn new_calendar_page_state(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        subscriptions: &mut Vec<Subscription>,
    ) -> CalendarPageState {
        let title_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(CALENDAR_DRAFT_TITLE_PLACEHOLDER));
        subscriptions.push(cx.subscribe_in(
            &title_input,
            window,
            |this: &mut Self, _input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.create_calendar_draft(window, cx);
                }
            },
        ));
        CalendarPageState {
            open: None,
            drawing: None,
            title_input,
            card_focus: cx.focus_handle(),
            return_focus: None,
            rail_month: None,
            task_drop: None,
            press_y: None,
        }
    }

    /// Whether the Calendar shows a card or composer.
    pub(super) fn calendar_popover_open(&self) -> bool {
        self.calendar_page.open.is_some()
    }

    pub(super) fn open_calendar_event_card(
        &mut self,
        event_id: String,
        date: Date,
        side: CalendarPopoverSide,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(
            &self.calendar_page.open,
            Some(CalendarPopover::Event { event_id: open, date: on, .. })
                if *open == event_id && *on == date
        ) {
            self.close_calendar_popover(window, cx);
            return;
        }
        if self.calendar_page.open.is_none() {
            self.calendar_page.return_focus = window.focused(cx);
        }
        self.calendar_page.drawing = None;
        self.calendar_page.open = Some(CalendarPopover::Event {
            event_id,
            date,
            side,
        });
        self.calendar_page.card_focus.focus(window, cx);
        cx.notify();
    }

    /// Closes the card or composer and puts focus back on what opened it.
    pub(super) fn close_calendar_popover(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        self.calendar_page.drawing = None;
        if self.calendar_page.open.take().is_none() {
            return false;
        }
        if let Some(focus) = self.calendar_page.return_focus.take() {
            focus.focus(window, cx);
        }
        cx.notify();
        true
    }

    /// Drops the popover without moving focus: another surface takes over.
    pub(super) fn dismiss_calendar_popover(&mut self) {
        self.calendar_page.open = None;
        self.calendar_page.drawing = None;
        self.calendar_page.return_focus = None;
    }

    pub(super) fn open_calendar_draft(
        &mut self,
        (start_at, end_at): (DateTime, DateTime),
        all_day: bool,
        side: CalendarPopoverSide,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.calendar_page.open.is_none() {
            self.calendar_page.return_focus = window.focused(cx);
        }
        self.calendar_page.drawing = None;
        self.calendar_page.open = Some(CalendarPopover::Draft {
            start_at,
            end_at,
            all_day,
            side,
        });
        let input = self.calendar_page.title_input.clone();
        input.update(cx, |input, cx| input.set_value("", window, cx));
        cx.defer_in(window, move |_this, window, cx| {
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        cx.notify();
    }

    /// Enter in the composer: the drawn event, with its title. An empty
    /// title leaves the composer open.
    pub(super) fn create_calendar_draft(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(CalendarPopover::Draft {
            start_at,
            end_at,
            all_day,
            ..
        }) = self.calendar_page.open.clone()
        else {
            return;
        };
        let title = self
            .calendar_page
            .title_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if title.is_empty() {
            return;
        }
        self.calendar_events.push(DesktopCalendarEvent {
            id: bruhs_models::Uuid::new_v4().to_string(),
            title,
            start_at,
            end_at,
            all_day,
            color: Some("persimmon".to_string()),
            ..Default::default()
        });
        self.close_calendar_popover(window, cx);
        self.persist_and_notify(cx);
    }

    /// The full dialog for the drawn event, keeping its title and times.
    pub(super) fn calendar_draft_more_options(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(CalendarPopover::Draft {
            start_at,
            end_at,
            all_day,
            ..
        }) = self.calendar_page.open.clone()
        else {
            return;
        };
        let title = self.calendar_page.title_input.read(cx).value().to_string();
        self.dismiss_calendar_popover();
        self.open_event_create(Some(start_at), window, cx);
        self.set_event_create_form(
            DesktopEventFormValues {
                title: &title,
                start_at,
                end_at,
                all_day,
                color: "persimmon",
                notes: None,
            },
            window,
            cx,
        );
    }

    /// The card's Edit: the full dialog for the event.
    fn calendar_card_edit(
        &mut self,
        event_id: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.dismiss_calendar_popover();
        self.open_event_edit(event_id, window, cx);
    }

    pub(super) fn begin_calendar_range(
        &mut self,
        date: Date,
        offset_y_px: f32,
        side: CalendarPopoverSide,
        cx: &mut Context<'_, Self>,
    ) {
        let anchor_seconds = timegrid_floor_seconds(offset_y_px);
        self.calendar_page.open = None;
        self.calendar_page.drawing = Some(CalendarRangeDraw {
            date,
            anchor_seconds,
            pointer_seconds: anchor_seconds + DESKTOP_TIMEGRID_MIN_DURATION_SECONDS,
            side,
        });
        cx.notify();
    }

    pub(super) fn update_calendar_range(
        &mut self,
        drag: &DragMoveEvent<CalendarRangeDrag>,
        date: Date,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(mut drawing) = self.calendar_page.drawing else {
            return;
        };
        if drag.drag(cx).date != date || drawing.date != date {
            return;
        }
        let pointer_y_px = bruhs_ui::zoom::css_px(drag.event.position.y - drag.bounds.origin.y)
            .clamp(0.0, timegrid_total_height_px());
        let snapped = snap_timegrid_offset_seconds(pointer_y_px);
        // Down the column the range ends at the pointer; up it, the range
        // starts there and ends where the press was.
        drawing.pointer_seconds = if snapped > drawing.anchor_seconds {
            snapped
        } else {
            timegrid_floor_seconds(pointer_y_px)
        };
        cx.stop_propagation();
        if self.calendar_page.drawing != Some(drawing) {
            self.calendar_page.drawing = Some(drawing);
            cx.notify();
        }
    }

    /// The pointer let go of a drawn range: its composer opens.
    pub(super) fn finish_calendar_range(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(drawing) = self.calendar_page.drawing.take() else {
            return;
        };
        self.open_calendar_draft(drawing.range(), false, drawing.side, window, cx);
    }

    /// The drawn or waiting range on `date`, for its day column.
    pub(super) fn calendar_draft_on(&self, date: Date) -> Option<(DateTime, DateTime)> {
        if let Some(drawing) = self.calendar_page.drawing.filter(|d| d.date == date) {
            return Some(drawing.range());
        }
        match &self.calendar_page.open {
            Some(CalendarPopover::Draft {
                start_at,
                end_at,
                all_day: false,
                ..
            }) if start_at.date() == date => Some((*start_at, *end_at)),
            _ => None,
        }
    }

    /// The draft block in a day column: the selection tint with a persimmon
    /// ring, its times, and the composer beside it once drawn.
    pub(super) fn render_calendar_draft_block(
        &self,
        date: Date,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let (start_at, end_at) = self.calendar_draft_on(date)?;
        let top = timegrid_datetime_offset_px(start_at, date);
        let height =
            (timegrid_datetime_offset_px(end_at, date) - top).max(DESKTOP_TIMEGRID_MIN_DISPLAY_PX);
        let composer = match &self.calendar_page.open {
            Some(popover @ CalendarPopover::Draft { side, .. }) => Some(
                self.calendar_popover_anchor(*side, self.render_calendar_composer(popover, cx)),
            ),
            _ => None,
        };
        Some(
            div()
                .debug_selector(move || format!("desktop-calendar-draft-{date}"))
                .absolute()
                .top(px(top))
                .h(px(height))
                .left(px(CALENDAR_TIMEGRID_EVENT_INSET_PX))
                .right(px(CALENDAR_TIMEGRID_EVENT_INSET_PX))
                .child(
                    div()
                        .size_full()
                        .overflow_hidden()
                        .rounded(px(CALENDAR_TIMEGRID_EVENT_RADIUS_PX))
                        .bg(theme::selection().opacity(DRAFT_BG_OPACITY))
                        .border_1()
                        .border_color(theme::persimmon_400())
                        .px(px(CALENDAR_TIMEGRID_EVENT_X_PADDING_PX))
                        .py(px(CALENDAR_TIMEGRID_EVENT_Y_PADDING_PX))
                        .text_size(px(CALENDAR_TIMEGRID_EVENT_TIME_TEXT_SIZE_PX))
                        .font_family(theme::UI_SMALL_FONT_FAMILY)
                        .text_color(theme::rambutan_100())
                        .child(format_time_range(start_at, end_at)),
                )
                .children(composer)
                .into_any_element(),
        )
    }

    /// A zero-size point on a record's edge that a popover hangs from.
    pub(super) fn calendar_popover_anchor(
        &self,
        side: CalendarPopoverSide,
        popover: AnyElement,
    ) -> AnyElement {
        let (anchor, offset) = match side {
            CalendarPopoverSide::Right => (Anchor::TopLeft, point(px(CARD_GAP_PX), px(0.0))),
            CalendarPopoverSide::Left => (Anchor::TopRight, point(px(-CARD_GAP_PX), px(0.0))),
            CalendarPopoverSide::Inside => {
                (Anchor::TopRight, point(px(-CARD_GAP_PX), px(CARD_GAP_PX)))
            }
        };
        div()
            .absolute()
            .top_0()
            .size_0()
            .map(|el| match side {
                CalendarPopoverSide::Left => el.left_0(),
                CalendarPopoverSide::Right | CalendarPopoverSide::Inside => el.right_0(),
            })
            .child(
                deferred(
                    anchored()
                        .anchor(anchor)
                        .offset(offset)
                        .snap_to_window_with_margin(Edges {
                            top: px(theme::APP_HEADER_HEIGHT_PX + 8.0),
                            right: px(8.0),
                            bottom: px(8.0),
                            left: px(8.0),
                        })
                        .child(popover),
                )
                .with_priority(1),
            )
            .into_any_element()
    }

    /// The popover's surface: the floating tone with its ring, no shadow.
    fn calendar_popover_surface(id: &'static str) -> Stateful<Div> {
        div()
            .id(id)
            .debug_selector(move || format!("desktop-{id}"))
            .occlude()
            .w(px(CARD_WIDTH_PX))
            .rounded(px(CARD_RADIUS_PX))
            .bg(theme::longan_900())
            .border_1()
            .border_color(theme::longan_700())
            .flex()
            .flex_col()
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .cursor_default()
    }

    /// The card of an open event, or nothing once the event is gone.
    pub(super) fn render_calendar_event_card(
        &self,
        event: &DesktopCalendarEvent,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let event_id = event.id.clone();
        let read_only = event.is_read_only();
        let source_task_id = self.event_source_task_id(&event.id);
        let provider_link = event
            .provider
            .as_ref()
            .and_then(|provider| provider.html_link.clone())
            .filter(|link| is_provider_web_link(link));
        let when = if event.all_day {
            let last_day = (event.end_at - Span::seconds(1))
                .date()
                .max(event.start_at.date());
            if last_day == event.start_at.date() {
                format!("{} · All day", event.start_at.format("%a, %b %-d"))
            } else {
                format!(
                    "{} to {} · All day",
                    event.start_at.format("%a, %b %-d"),
                    last_day.format("%a, %b %-d")
                )
            }
        } else if event.start_at.date() == event.end_at.date() {
            format!(
                "{} · {}",
                event.start_at.format("%a, %b %-d"),
                format_time_range(event.start_at, event.end_at)
            )
        } else {
            format!(
                "{} {} to {} {}",
                event.start_at.format("%a, %b %-d"),
                event.start_at.format("%H:%M"),
                event.end_at.format("%a, %b %-d"),
                event.end_at.format("%H:%M")
            )
        };
        let source = if read_only {
            "Google Calendar, read only"
        } else if source_task_id.is_some() {
            "Focus block"
        } else {
            "On this device"
        };
        let notes = event
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|notes| !notes.is_empty())
            .map(|notes| {
                notes
                    .lines()
                    .take(CARD_NOTES_MAX_LINES)
                    .collect::<Vec<_>>()
                    .join("\n")
            });
        let edit_id = event_id.clone();
        let details_id = event_id.clone();
        let delete_id = event_id.clone();
        let key_id = event_id;

        Self::calendar_popover_surface("calendar-event-card")
            .track_focus(&self.calendar_page.card_focus)
            .role(Role::Dialog)
            .aria_label(format!("Event {}", event.title))
            .on_mouse_down_out(cx.listener(|this, _ev, window, cx| {
                this.close_calendar_popover(window, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                // Enter on the card itself opens the event's dialog: its
                // edit form, or a provider event's detail. Its buttons
                // take their own Enter.
                if event.keystroke.key == "enter"
                    && this.calendar_page.card_focus.is_focused(window)
                {
                    cx.stop_propagation();
                    this.calendar_card_edit(key_id.clone(), window, cx);
                }
            }))
            .child(
                div()
                    .p(px(CARD_PADDING_PX))
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(CARD_ACCENT_BAR_PX))
                            .flex_shrink_0()
                            .rounded(px(2.0))
                            .bg(event_color(event.color.as_deref())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .debug_selector(|| "desktop-calendar-card-title".to_string())
                                    .text_size(px(CARD_TITLE_TEXT_SIZE_PX))
                                    .font_family(theme::UI_FONT_FAMILY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::rambutan_100())
                                    .child(event.title.clone()),
                            )
                            .child(
                                div()
                                    .debug_selector(|| "desktop-calendar-card-when".to_string())
                                    .text_size(px(CARD_META_TEXT_SIZE_PX))
                                    .text_color(theme::rambutan_300())
                                    .child(when),
                            )
                            .child(
                                div()
                                    .text_size(px(CARD_META_TEXT_SIZE_PX))
                                    .text_color(theme::rambutan_500())
                                    .child(source),
                            )
                            .when_some(notes, |el, notes| {
                                el.child(
                                    div()
                                        .pt(px(4.0))
                                        .text_size(px(CARD_META_TEXT_SIZE_PX))
                                        .line_height(relative(1.5))
                                        .text_color(theme::rambutan_400())
                                        .child(notes),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .px(px(CARD_PADDING_PX))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(theme::longan_800())
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .when(!read_only, |el| {
                        el.child(
                            web_button(
                                "calendar-card-edit",
                                WebButtonVariant::Soft,
                                WebButtonSize::Small,
                                ButtonState::Enabled,
                            )
                            .debug_selector(|| "desktop-calendar-card-edit".to_string())
                            .aria_label(EVENT_EDIT_LABEL)
                            .map(|el| {
                                on_press_view(el, cx, move |this, window, cx| {
                                    this.calendar_card_edit(edit_id.clone(), window, cx);
                                })
                            })
                            .child("Edit"),
                        )
                    })
                    .when(read_only, |el| {
                        el.child(
                            web_button(
                                "calendar-card-details",
                                WebButtonVariant::Outline,
                                WebButtonSize::Small,
                                ButtonState::Enabled,
                            )
                            .debug_selector(|| "desktop-calendar-card-details".to_string())
                            .aria_label("Details")
                            .map(|el| {
                                on_press_view(el, cx, move |this, window, cx| {
                                    this.calendar_card_edit(details_id.clone(), window, cx);
                                })
                            })
                            .child("Details"),
                        )
                    })
                    .when_some(source_task_id, |el, task_id| {
                        el.child(
                            web_button(
                                "calendar-card-open-task",
                                WebButtonVariant::Ghost,
                                WebButtonSize::Small,
                                ButtonState::Enabled,
                            )
                            .debug_selector(|| "desktop-calendar-card-open-task".to_string())
                            .aria_label(EVENT_OPEN_TASK_LABEL)
                            .map(|el| {
                                on_press_view(el, cx, move |this, window, cx| {
                                    this.dismiss_calendar_popover();
                                    this.open_calendar_task(&task_id, window, cx);
                                })
                            })
                            .child(EVENT_OPEN_TASK_LABEL),
                        )
                    })
                    .when_some(provider_link, |el, link| {
                        el.child(
                            web_button(
                                "calendar-card-provider-link",
                                WebButtonVariant::Ghost,
                                WebButtonSize::Small,
                                ButtonState::Enabled,
                            )
                            .debug_selector(|| "desktop-calendar-card-provider-link".to_string())
                            .aria_label(EVENT_PROVIDER_LINK_LABEL)
                            .map(|el| {
                                on_press_view(el, cx, move |_this, _window, cx| {
                                    cx.open_url(&link);
                                })
                            })
                            .child(EVENT_PROVIDER_LINK_LABEL),
                        )
                    })
                    .child(div().flex_1())
                    .when(!read_only, |el| {
                        el.child(
                            web_button(
                                "calendar-card-delete",
                                WebButtonVariant::SoftDanger,
                                WebButtonSize::Small,
                                ButtonState::Enabled,
                            )
                            .debug_selector(|| "desktop-calendar-card-delete".to_string())
                            .aria_label(EVENT_DELETE_LABEL)
                            .map(|el| {
                                on_press_view(el, cx, move |this, window, cx| {
                                    this.close_calendar_popover(window, cx);
                                    this.delete_calendar_event_by_id(&delete_id, cx);
                                })
                            })
                            .child(EVENT_DELETE_LABEL),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The composer beside a drawn range: a title field, its times, and
    /// the full dialog a click away.
    fn render_calendar_composer(
        &self,
        popover: &CalendarPopover,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let CalendarPopover::Draft {
            start_at,
            end_at,
            all_day,
            ..
        } = popover
        else {
            return div().into_any_element();
        };
        let when = if *all_day {
            format!("{} · All day", start_at.format("%a, %b %-d"))
        } else {
            format!(
                "{} · {}",
                start_at.format("%a, %b %-d"),
                format_time_range(*start_at, *end_at)
            )
        };
        let can_create = !self
            .calendar_page
            .title_input
            .read(cx)
            .value()
            .trim()
            .is_empty();
        Self::calendar_popover_surface("calendar-composer")
            .role(Role::Dialog)
            .aria_label("New event")
            .on_mouse_down_out(cx.listener(|this, _ev, window, cx| {
                this.close_calendar_popover(window, cx);
            }))
            .p(px(CARD_PADDING_PX))
            .gap(px(8.0))
            .child(
                div()
                    .rounded(px(FIELD_RADIUS_PX))
                    .bg(theme::control_surface())
                    .border_1()
                    .border_color(theme::ring_card())
                    .px(px(theme::FIELD_PADDING_X_PX))
                    .py(px(4.0))
                    .text_size(px(CARD_TITLE_TEXT_SIZE_PX))
                    .child(
                        Input::new(&self.calendar_page.title_input)
                            .appearance(false)
                            .px_0()
                            .w_full()
                            .aria_label("Event title"),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "desktop-calendar-composer-when".to_string())
                    .text_size(px(CARD_META_TEXT_SIZE_PX))
                    .text_color(theme::rambutan_300())
                    .child(when),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        web_button(
                            "calendar-composer-more",
                            WebButtonVariant::Ghost,
                            WebButtonSize::Small,
                            ButtonState::Enabled,
                        )
                        .debug_selector(|| "desktop-calendar-composer-more".to_string())
                        .aria_label(CALENDAR_MORE_OPTIONS_LABEL)
                        .map(|el| {
                            on_press_view(el, cx, |this, window, cx| {
                                this.calendar_draft_more_options(window, cx);
                            })
                        })
                        .child(CALENDAR_MORE_OPTIONS_LABEL),
                    )
                    .child(div().flex_1())
                    .child(
                        web_button(
                            "calendar-composer-create",
                            WebButtonVariant::Soft,
                            WebButtonSize::Small,
                            if can_create {
                                ButtonState::Enabled
                            } else {
                                ButtonState::Disabled
                            },
                        )
                        .debug_selector(|| "desktop-calendar-composer-create".to_string())
                        .aria_label(EVENT_CREATE_SUBMIT_LABEL)
                        .when(can_create, |el| {
                            el.map(|el| {
                                on_press_view(el, cx, |this, window, cx| {
                                    this.create_calendar_draft(window, cx);
                                })
                            })
                        })
                        .child(EVENT_CREATE_SUBMIT_LABEL),
                    ),
            )
            .into_any_element()
    }

    /// The open card when it belongs to `event_id`, anchored to its record.
    pub(super) fn calendar_card_for(
        &self,
        event: &DesktopCalendarEvent,
        date: Date,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        match &self.calendar_page.open {
            Some(CalendarPopover::Event {
                event_id,
                date: on,
                side,
            }) if *event_id == event.id && *on == date => Some(
                self.calendar_popover_anchor(*side, self.render_calendar_event_card(event, cx)),
            ),
            _ => None,
        }
    }

    /// The month or all-day composer, hung from the cell or row it was
    /// opened on.
    pub(super) fn calendar_day_composer_for(
        &self,
        date: Date,
        all_day_row: bool,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        match &self.calendar_page.open {
            Some(
                popover @ CalendarPopover::Draft {
                    start_at,
                    all_day,
                    side,
                    ..
                },
            ) if start_at.date() == date
                && (self.calendar_mode == DesktopCalendarMode::Month
                    || (*all_day && all_day_row)) =>
            {
                Some(
                    self.calendar_popover_anchor(*side, self.render_calendar_composer(popover, cx)),
                )
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{timegrid_floor_seconds, CalendarPopoverSide, CalendarRangeDraw};
    use bruhs_time::Date;

    #[test]
    fn popovers_open_away_from_the_window_edge() {
        assert_eq!(
            CalendarPopoverSide::for_column(0, 7),
            CalendarPopoverSide::Right
        );
        assert_eq!(
            CalendarPopoverSide::for_column(3, 7),
            CalendarPopoverSide::Right
        );
        assert_eq!(
            CalendarPopoverSide::for_column(4, 7),
            CalendarPopoverSide::Left
        );
        assert_eq!(
            CalendarPopoverSide::for_column(0, 1),
            CalendarPopoverSide::Inside
        );
    }

    #[test]
    fn drawn_ranges_snap_and_turn_around_their_press() {
        // 40px an hour: 50px is 01:15.
        assert_eq!(timegrid_floor_seconds(50.0), 75 * 60);
        let date = Date::new(2026, 12, 8).expect("date");
        let down = CalendarRangeDraw {
            date,
            anchor_seconds: 9 * 3600,
            pointer_seconds: 10 * 3600 + 30 * 60,
            side: CalendarPopoverSide::Right,
        };
        let (start, end) = down.range();
        assert_eq!((start.hour(), start.minute()), (9, 0));
        assert_eq!((end.hour(), end.minute()), (10, 30));
        let up = CalendarRangeDraw {
            pointer_seconds: 8 * 3600,
            ..down
        };
        let (start, end) = up.range();
        assert_eq!((start.hour(), end.hour()), (8, 9));
        // A press with no drag is the shortest event.
        let still = CalendarRangeDraw {
            pointer_seconds: 9 * 3600,
            ..down
        };
        let (start, end) = still.range();
        assert_eq!((end - start).num_seconds(), 15 * 60);
    }
}
