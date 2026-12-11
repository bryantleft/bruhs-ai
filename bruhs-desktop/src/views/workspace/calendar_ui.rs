//! Calendar page: header, month grid, week/day time grid, event and task pills, time-grid drag, and the date math behind them.

use super::navigation_ui::PageBarDensity;
use super::*;
pub(super) use crate::views::meetings_hub::local_offset_minutes_east;
use bruhs_models::num::{ToFloatLossy, ToIntSaturating};
use bruhs_ui::press::on_press_view;
use bruhs_ui::zoom::px;
use std::collections::HashMap;

impl DesktopTimegridDrag {
    pub(super) fn new(event: &DesktopCalendarEvent, kind: DesktopTimegridDragKind) -> Self {
        Self {
            event_id: event.id.clone(),
            kind,
            title: event.title.clone(),
            color: event.color.clone(),
        }
    }
}

impl Render for DesktopTimegridDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let color = event_color(self.color.as_deref());
        div()
            .rounded(px(TIMEGRID_DRAG_PREVIEW_RADIUS_PX))
            .border_1()
            .border_color(color.opacity(TIMEGRID_DRAG_PREVIEW_BORDER_OPACITY))
            .bg(color.opacity(TIMEGRID_DRAG_PREVIEW_BG_OPACITY))
            .px_2()
            .py_1()
            .text_xs()
            .text_color(theme::rambutan_100())
            .child(self.title.clone())
    }
}

pub(super) fn shift_month(anchor: Date, delta_months: i32) -> Date {
    let month0 = i32::try_from(anchor.month() - 1).unwrap_or(0);
    let zero_based = anchor.year() * 12 + month0 + delta_months;
    let year = zero_based.div_euclid(12);
    let month = zero_based.rem_euclid(12).unsigned_abs() + 1;
    // `month` is 1–12 by construction; 28 is never used.
    let day = anchor
        .day()
        .min(bruhs_models::time::days_in_month(year, month).unwrap_or(28));
    Date::new(year, month, day).unwrap_or(anchor)
}

pub(super) fn week_start(anchor: Date) -> Date {
    anchor - Span::days(i64::from(anchor.weekday().num_days_from_sunday()))
}

pub(super) fn month_grid_start(anchor: Date) -> Date {
    let first = Date::new(anchor.year(), anchor.month(), 1).unwrap_or(anchor);
    first - Span::days(i64::from(first.weekday().num_days_from_sunday()))
}

pub(super) fn at_hour(date: Date, hour: u32) -> DateTime {
    date.and_hms(hour, 0, 0)
        .or_else(|| date.and_hms(0, 0, 0))
        .expect("midnight is valid for a Date")
}

pub(super) fn default_event_start(now: DateTime) -> DateTime {
    let mut minutes = now.hour() * 60 + now.minute();
    if now.second() > 0 || now.nanosecond() > 0 {
        minutes += 1;
    }
    let rounded = minutes.div_ceil(30) * 30;
    let date = if rounded >= 24 * 60 {
        now.date() + Span::days(1)
    } else {
        now.date()
    };
    let minutes_in_day = rounded % (24 * 60);
    let hour = minutes_in_day / 60;
    let minute = minutes_in_day % 60;
    let time = Time::new(hour, minute, 0).unwrap_or(Time::MIDNIGHT);
    date.at(time)
}

pub(super) fn format_event_form_datetime(value: DateTime) -> String {
    value.format(DESKTOP_DATETIME_INPUT_FORMAT).to_string()
}

pub(super) fn parse_event_form_datetime(value: &str) -> Option<DateTime> {
    DateTime::parse(value.trim(), DESKTOP_DATETIME_INPUT_FORMAT).ok()
}

pub(super) fn normalize_event_form_times(
    start_at: DateTime,
    end_at: DateTime,
    all_day: bool,
) -> (DateTime, DateTime) {
    if all_day {
        let midnight = at_hour(start_at.date(), 0);
        (midnight, midnight + Span::days(1))
    } else if end_at <= start_at {
        (start_at, start_at + Span::hours(1))
    } else {
        (start_at, end_at)
    }
}

pub(super) fn event_form_times_from_inputs(
    start_input: &str,
    end_input: &str,
    all_day: bool,
    fallback_now: DateTime,
) -> (DateTime, DateTime) {
    let start_at =
        parse_event_form_datetime(start_input).unwrap_or_else(|| default_event_start(fallback_now));
    let end_at = parse_event_form_datetime(end_input).unwrap_or_else(|| start_at + Span::hours(1));
    normalize_event_form_times(start_at, end_at, all_day)
}

pub(super) fn calendar_anchor_after_event_dialog_open(
    current_anchor: Date,
    _event_start_at: DateTime,
) -> Date {
    current_anchor
}

/// Wall-clock time of a server timestamp (web: `Date` in the browser zone).
pub(super) fn local_datetime_from_ms(ms: f64) -> Option<DateTime> {
    Timestamp::from_millis(EpochMs::saturating_from_f64(ms).as_millis())
        .map(Timestamp::to_local)
        .map(|dt| dt.datetime())
}

/// The wall clock of a UTC instant in the zone `offset_at` describes
/// (minutes east of UTC at an instant; see `bruhs_models::calendar::zone`).
pub(super) fn wall_clock_from_instant(
    instant_ms: i64,
    offset_at: impl Fn(i64) -> i32,
) -> Option<DateTime> {
    let wall = bruhs_models::calendar::zone::wall_clock_ms(instant_ms, offset_at);
    bruhs_time::Timestamp::from_millis(wall).map(|at| at.datetime())
}

/// The instant a wall-clock time names, as the web's `new Date(y, m, d, h,
/// min)` reads it: a time skipped by spring forward moves past the gap, and
/// a time repeated by fall back is its first occurrence.
pub(super) fn instant_from_wall_clock(
    wall: DateTime,
    offset_at: impl Fn(i64) -> i32 + Copy,
) -> i64 {
    bruhs_models::calendar::zone::instant_from_wall_clock(wall.assume_utc().as_millis(), offset_at)
}

impl DesktopCalendarEvent {
    /// Provider events are read only: no drag, resize, edit or delete.
    pub(super) fn is_read_only(&self) -> bool {
        self.provider.is_some()
    }

    /// The UTC instants of this event in the zone `offset_at` describes.
    /// The instants it was loaded with win while its wall times still read
    /// the same; otherwise (after an edit) the wall times are converted.
    pub(super) fn instants_in(&self, offset_at: impl Fn(i64) -> i32 + Copy) -> (i64, i64) {
        if let Some((start, end)) = self.loaded_instants {
            if wall_clock_from_instant(start, offset_at) == Some(self.start_at)
                && wall_clock_from_instant(end, offset_at) == Some(self.end_at)
            {
                return (start, end);
            }
        }
        (
            instant_from_wall_clock(self.start_at, offset_at),
            instant_from_wall_clock(self.end_at, offset_at),
        )
    }

    /// The event at UTC instants, shown in the zone `offset_at` describes.
    pub(super) fn with_instants_in(
        mut self,
        start_ms: i64,
        end_ms: i64,
        offset_at: impl Fn(i64) -> i32 + Copy,
    ) -> Option<Self> {
        self.start_at = wall_clock_from_instant(start_ms, offset_at)?;
        self.end_at = wall_clock_from_instant(end_ms, offset_at)?;
        self.loaded_instants = Some((start_ms, end_ms));
        Some(self)
    }
}

pub(super) fn event_overlaps_day(event: &DesktopCalendarEvent, date: Date) -> bool {
    let start = at_hour(date, 0);
    let end = at_hour(date + Span::days(1), 0);
    event.start_at < end && event.end_at > start
}

/// The month already displays at most three event/task pills per day. Keep
/// borrowed picks and complete counts, rather than cloning hidden records.
pub(super) struct CalendarMonthDay<'a> {
    pub date: Date,
    pub(super) start: DateTime,
    pub(super) end: DateTime,
    pub events: Vec<&'a DesktopCalendarEvent>,
    pub tasks: Vec<&'a DesktopWorkItem>,
    pub total_records: usize,
}

/// How a day's events are listed: all-day first, then by start, then title.
pub(super) fn day_event_order(
    a: &DesktopCalendarEvent,
    b: &DesktopCalendarEvent,
) -> std::cmp::Ordering {
    b.all_day
        .cmp(&a.all_day)
        .then(a.start_at.cmp(&b.start_at))
        .then_with(|| a.title.cmp(&b.title))
        .then_with(|| a.id.cmp(&b.id))
}

pub(super) fn calendar_month_days<'a>(
    events: &'a [DesktopCalendarEvent],
    tasks: &'a [DesktopWorkItem],
    start: Date,
) -> Vec<CalendarMonthDay<'a>> {
    let mut days = (0..42)
        .map(|index| {
            let date = start + Span::days(index);
            CalendarMonthDay {
                date,
                start: at_hour(date, 0),
                end: at_hour(date + Span::days(1), 0),
                events: Vec::new(),
                tasks: Vec::new(),
                total_records: 0,
            }
        })
        .collect::<Vec<_>>();
    // A day lists all-day events first, then by start, as the web does; a
    // full cell keeps the earliest.
    let mut ordered: Vec<&DesktopCalendarEvent> = events.iter().collect();
    ordered.sort_by(|a, b| day_event_order(a, b));
    for event in ordered {
        let first = days.partition_point(|day| day.end <= event.start_at);
        let end = days.partition_point(|day| day.start < event.end_at);
        if first >= end {
            continue;
        }
        for day in &mut days[first..end] {
            day.total_records += 1;
            if day.events.len() < 3 {
                day.events.push(event);
            }
        }
    }
    // Preserve exact date-string matching, including rejecting noncanonical
    // strings, while formatting each grid date once instead of once per task.
    let by_date = days
        .iter()
        .enumerate()
        .map(|(index, day)| (day.date.format(DESKTOP_DATE_FORMAT).to_string(), index))
        .collect::<HashMap<_, _>>();
    for task in tasks {
        let Some(index) = task.due_date.as_ref().and_then(|due| by_date.get(due)) else {
            continue;
        };
        let day = &mut days[*index];
        day.total_records += 1;
        if day.tasks.len() < 3 {
            day.tasks.push(task);
        }
    }
    days
}

/// Where the Week and Day grid opens: two hours before the current hour, as
/// web's `TimeGridView` does.
pub(super) fn timegrid_opening_scroll_px(hour: u32) -> f32 {
    (hour.to_f32_lossy() - 2.0).max(0.0) * DESKTOP_HOUR_ROW_PX
}

pub(super) fn timegrid_total_height_px() -> f32 {
    DESKTOP_HOUR_ROW_PX * 24.0
}

pub(super) fn timegrid_datetime_offset_px(value: DateTime, date: Date) -> f32 {
    let day_start = at_hour(date, 0);
    let seconds = (value - day_start).num_seconds().clamp(0, 24 * 60 * 60);
    (seconds.to_f32_lossy() / 3600.0) * DESKTOP_HOUR_ROW_PX
}

pub(super) fn snap_timegrid_offset_seconds(offset_px: f32) -> i64 {
    let minutes = (offset_px / DESKTOP_HOUR_ROW_PX) * 60.0;
    let snap = DESKTOP_TIMEGRID_SNAP_MINUTES.to_f32_lossy();
    let snapped_minutes = (minutes / snap).round() * snap;
    snapped_minutes.to_i64_saturating() * 60
}

pub(super) fn move_timegrid_event_to(
    event: &mut DesktopCalendarEvent,
    target_date: Date,
    pointer_y_px: f32,
    grab_offset_y_px: f32,
) -> bool {
    let duration = event.end_at - event.start_at;
    let duration_seconds = duration.num_seconds().max(0);
    let day_start = at_hour(target_date, 0);
    let top_px = (pointer_y_px - grab_offset_y_px).max(0.0);
    let max_start_seconds =
        (DESKTOP_DAY_SECONDS - duration_seconds.min(DESKTOP_DAY_SECONDS)).max(0);
    let offset_seconds = snap_timegrid_offset_seconds(top_px).clamp(0, max_start_seconds);
    let new_start = day_start + Span::seconds(offset_seconds);
    let new_end = new_start + Span::seconds(duration_seconds);

    if event.start_at == new_start && event.end_at == new_end {
        false
    } else {
        event.start_at = new_start;
        event.end_at = new_end;
        true
    }
}

pub(super) fn resize_timegrid_event_end_to(
    event: &mut DesktopCalendarEvent,
    date: Date,
    pointer_y_px: f32,
) -> bool {
    let day_start = at_hour(date, 0);
    let candidate = day_start + Span::seconds(snap_timegrid_offset_seconds(pointer_y_px));
    let min_end = event.start_at + Span::seconds(DESKTOP_TIMEGRID_MIN_DURATION_SECONDS);
    let max_end = day_start + Span::days(1);
    let new_end = candidate.max(min_end).min(max_end);

    if event.end_at == new_end {
        false
    } else {
        event.end_at = new_end;
        true
    }
}

pub(super) fn lay_out_timegrid_events(
    events: &[DesktopCalendarEvent],
    date: Date,
) -> Vec<DesktopLaidOutEvent> {
    let day_start = at_hour(date, 0);
    let day_end = at_hour(date + Span::days(1), 0);
    let clamped: Vec<(&DesktopCalendarEvent, DateTime, DateTime)> = events
        .iter()
        .filter(|event| !event.all_day && event_overlaps_day(event, date))
        .filter_map(|event| {
            let effective_start = event.start_at.max(day_start);
            let effective_end = event.end_at.min(day_end);
            (effective_end > effective_start).then_some((event, effective_start, effective_end))
        })
        .collect();
    let starts_ends: Vec<(i64, i64)> = clamped
        .iter()
        .map(|(_, start, end)| (start.assume_utc().as_secs(), end.assume_utc().as_secs()))
        .collect();
    let layout = bruhs_models::calendar::assign_lanes(&starts_ends);

    layout
        .placements
        .into_iter()
        .map(|placement| {
            let (event, effective_start, effective_end) = clamped[placement.index];
            let top_px = timegrid_datetime_offset_px(effective_start, date);
            let duration_seconds = (effective_end - effective_start)
                .num_seconds()
                .max(DESKTOP_TIMEGRID_MIN_DISPLAY_SECONDS);
            let height_px = ((duration_seconds.to_f32_lossy() / 3600.0) * DESKTOP_HOUR_ROW_PX)
                .max(DESKTOP_TIMEGRID_MIN_DISPLAY_PX);
            DesktopLaidOutEvent {
                event: event.clone(),
                top_px,
                height_px,
                lane: placement.lane,
                lanes: layout.lanes,
            }
        })
        .collect()
}

pub(super) fn format_month_year(date: Date) -> String {
    format!("{} {}", MONTH_NAMES[date.month() as usize - 1], date.year())
}

pub(super) fn format_full_date(date: Date) -> String {
    format!(
        "{} {}, {}",
        SHORT_MONTH_NAMES[date.month() as usize - 1],
        date.day(),
        date.year()
    )
}

pub(super) fn format_week_range(anchor: Date) -> String {
    let start = week_start(anchor);
    let end = start + Span::days(6);
    if start.month() == end.month() {
        format!(
            "{} {} to {}, {}",
            SHORT_MONTH_NAMES[start.month() as usize - 1],
            start.day(),
            end.day(),
            end.year()
        )
    } else {
        format!(
            "{} {} to {} {}, {}",
            SHORT_MONTH_NAMES[start.month() as usize - 1],
            start.day(),
            SHORT_MONTH_NAMES[end.month() as usize - 1],
            end.day(),
            end.year()
        )
    }
}

pub(super) fn format_day_header(date: Date) -> String {
    format!(
        "{} {}",
        WEEKDAY_NAMES[date.weekday().num_days_from_sunday() as usize],
        date.day()
    )
}

/// The ISO 8601 week number of `date`.
pub(super) fn iso_week_number(date: Date) -> u32 {
    let week = (date.ordinal() + 10 - date.weekday().number_from_monday()) / 7;
    if week < 1 {
        iso_weeks_in_year(date.year() - 1)
    } else if week > iso_weeks_in_year(date.year()) {
        1
    } else {
        week
    }
}

fn iso_weeks_in_year(year: i32) -> u32 {
    let Some(first) = Date::new(year, 1, 1) else {
        return 52;
    };
    match first.weekday().number_from_monday() {
        4 => 53,
        3 if first.is_leap_year() => 53,
        _ => 52,
    }
}

/// The number shown for a Sunday-first week: the ISO week of its Monday.
pub(super) fn calendar_week_number(anchor: Date) -> u32 {
    iso_week_number(week_start(anchor) + Span::days(1))
}

/// A calendar title without its trailing year, and the year, so the page
/// can show the year muted.
pub(super) fn split_title_year(title: &str) -> (&str, Option<&str>) {
    match title.rsplit_once(' ') {
        Some((head, year)) if year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) => {
            (head.trim_end_matches(','), Some(year))
        }
        _ => (title, None),
    }
}

/// An hour in the time grid's gutter, in the device's clock: `22:00`, or
/// `10 PM` on a 12-hour clock.
pub(super) fn gutter_hour_label(hour: u8) -> String {
    if crate::clock_format::uses_24_hours() {
        format!("{hour:02}:00")
    } else {
        let meridiem = if hour < 12 { "AM" } else { "PM" };
        let twelve = match hour % 12 {
            0 => 12,
            other => other,
        };
        format!("{twelve} {meridiem}")
    }
}

/// Whether the current-time chip, centred `now_offset` px down the grid,
/// covers `hour`'s gutter label; that label steps aside rather than peek out
/// from behind the chip.
pub(super) fn gutter_label_under_now_chip(hour: u8, now_offset: Option<f32>) -> bool {
    let Some(now) = now_offset else {
        return false;
    };
    let top = f32::from(hour) * DESKTOP_HOUR_ROW_PX + CALENDAR_TIMEGRID_HOUR_TOP_PADDING_PX;
    let bottom = top + CALENDAR_TIMEGRID_HOUR_TEXT_SIZE_PX;
    let half = CALENDAR_NOW_CHIP_HEIGHT_PX / 2.0;
    now - half < bottom && now + half > top
}

/// The current-time chip in the gutter: `22:49`, or `10:49` on a 12-hour
/// clock, whose hour row beside it already says AM or PM (as macOS
/// Calendar does), so the chip fits the gutter.
pub(super) fn now_chip_label(now: DateTime) -> String {
    now.format(if crate::clock_format::uses_24_hours() {
        "%H:%M"
    } else {
        "%-I:%M"
    })
    .to_string()
}

/// A time range as the grid shows it: `09:00 – 10:30`.
pub(super) fn format_time_range(start: DateTime, end: DateTime) -> String {
    let pattern = crate::clock_format::pattern();
    format!("{} – {}", start.format(pattern), end.format(pattern))
}

pub(super) fn event_color(color: Option<&str>) -> Hsla {
    match color.unwrap_or("") {
        "blueberry" => theme::blueberry_400(),
        "pandan" => theme::pandan_400(),
        "lychee" => theme::lychee_400(),
        "durian" => theme::durian_400(),
        "mangosteen" => theme::mangosteen_400(),
        "dragonfruit" => theme::dragonfruit_400(),
        "persimmon" => theme::persimmon_400(),
        _ => theme::rambutan_500(),
    }
}

pub(super) fn event_timegrid_surface_color(color: Option<&str>) -> Hsla {
    match color.unwrap_or("") {
        "persimmon" => theme::persimmon_500(),
        "blueberry" => theme::blueberry_500(),
        "pandan" => theme::pandan_500(),
        "lychee" => theme::lychee_500(),
        "durian" => theme::durian_500(),
        "mangosteen" => theme::mangosteen_500(),
        "dragonfruit" => theme::dragonfruit_500(),
        _ => theme::rambutan_500(),
    }
}

pub(super) fn event_timegrid_text_color(color: Option<&str>) -> Hsla {
    match color.unwrap_or("") {
        "persimmon" => theme::persimmon_100(),
        "pandan" => theme::pandan_100(),
        "lychee" => theme::lychee_100(),
        "durian" => theme::durian_100(),
        _ => theme::rambutan_100(),
    }
}

pub(super) const MONTH_NAMES: &[&str; 12] = &[
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub(super) const SHORT_MONTH_NAMES: &[&str; 12] = &[
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub(super) const WEEKDAY_NAMES: &[&str; 7] = &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub(super) const DESKTOP_DATETIME_INPUT_FORMAT: &str = "%Y-%m-%dT%H:%M";
pub(super) const DESKTOP_HOUR_ROW_PX: f32 = 40.0;
pub(super) const DESKTOP_DAY_SECONDS: i64 = 24 * 60 * 60;
pub(super) const DESKTOP_TIMEGRID_SNAP_MINUTES: i64 = 15;
pub(super) const DESKTOP_TIMEGRID_MIN_DURATION_SECONDS: i64 = 15 * 60;
pub(super) const DESKTOP_TIMEGRID_MIN_DISPLAY_SECONDS: i64 = 30 * 60;
pub(super) const DESKTOP_TIMEGRID_MIN_DISPLAY_PX: f32 = 20.0;
pub(super) const DESKTOP_TIMEGRID_RESIZE_HANDLE_PX: f32 = 6.0;
pub(super) const DESKTOP_TIMEGRID_NOW_DOT_PX: f32 = 8.0;
pub(super) const TIMEGRID_DRAG_PREVIEW_RADIUS_PX: f32 = 6.0;
pub(super) const TIMEGRID_DRAG_PREVIEW_BORDER_OPACITY: f32 = 0.55;
pub(super) const TIMEGRID_DRAG_PREVIEW_BG_OPACITY: f32 = 0.32;
pub(super) const CALENDAR_PREVIOUS_LABEL: &str = "Previous";
pub(super) const CALENDAR_NEXT_LABEL: &str = "Next";
pub(super) const CALENDAR_NEW_EVENT_LABEL: &str = "New event";
pub(super) const CALENDAR_TASK_DUE_LABEL: &str = "Task due";
pub(super) const CALENDAR_BODY_FONT_FAMILY: &str = "Monaspace Neon";
pub(super) const CALENDAR_HEADER_BORDER_OPACITY: f32 = 0.40;
/// The narrow top bar's Day / Week / Month menu.
const CALENDAR_MODE_MENU_WIDTH_PX: f32 = 160.0;
pub(super) const CALENDAR_HEADER_TITLE_GROUP_GAP_PX: f32 = 12.0;
pub(super) const CALENDAR_NAV_GROUP_GAP_PX: f32 = 4.0;
pub(super) const CALENDAR_NAV_BUTTON_SIZE_PX: f32 = theme::CONTROL_PX;
pub(super) const CALENDAR_CONTROL_RADIUS_PX: f32 = 8.0;
pub(super) const CALENDAR_NAV_TEXT_SIZE_PX: f32 = 13.0;
/// Web `px-2` less the 1px border that stands in for its focus outline.
pub(super) const CALENDAR_TODAY_X_PADDING_PX: f32 = 7.0;
/// Web `text-label`.
pub(super) const CALENDAR_TODAY_TEXT_SIZE_PX: f32 = 13.0;
pub(super) const CALENDAR_ACTION_GROUP_GAP_PX: f32 = 8.0;
pub(super) const CALENDAR_MONTH_TODAY_SIZE_PX: f32 = 20.0;
pub(super) const CALENDAR_MONTH_TODAY_RADIUS_PX: f32 = 999.0;
pub(super) const CALENDAR_MONTH_CELL_PADDING_PX: f32 = 6.0;
pub(super) const CALENDAR_MONTH_CELL_BORDER_OPACITY: f32 = 0.30;
pub(super) const CALENDAR_WEEKDAY_X_PADDING_PX: f32 = 8.0;
pub(super) const CALENDAR_WEEKDAY_Y_PADDING_PX: f32 = 6.0;
/// Web `text-label`.
pub(super) const CALENDAR_DATE_TEXT_SIZE_PX: f32 = 13.0;
pub(super) const CALENDAR_PILL_DOT_SIZE_PX: f32 = 6.0;
pub(super) const CALENDAR_PILL_DOT_RADIUS_PX: f32 = 999.0;
pub(super) const CALENDAR_PILL_TEXT_SIZE_PX: f32 = 12.0;
pub(super) const CALENDAR_TIMEGRID_AXIS_WIDTH_PX: f32 = 56.0;
pub(super) const CALENDAR_TIMEGRID_HEADER_X_PADDING_PX: f32 = 8.0;
pub(super) const CALENDAR_TIMEGRID_HEADER_Y_PADDING_PX: f32 = 6.0;
pub(super) const CALENDAR_TIMEGRID_HEADER_BORDER_OPACITY: f32 = 0.40;
pub(super) const CALENDAR_TIMEGRID_COLUMN_BORDER_OPACITY: f32 = 0.30;
/// Web `text-label`.
pub(super) const CALENDAR_TIMEGRID_HEADER_TEXT_SIZE_PX: f32 = 13.0;
pub(super) const CALENDAR_TIMEGRID_HOUR_X_PADDING_PX: f32 = 6.0;
pub(super) const CALENDAR_TIMEGRID_HOUR_TOP_PADDING_PX: f32 = 2.0;
pub(super) const CALENDAR_TIMEGRID_HOUR_LABEL_BORDER_OPACITY: f32 = 0.40;
pub(super) const CALENDAR_TIMEGRID_HOUR_SLOT_BORDER_OPACITY: f32 = 0.30;
pub(super) const CALENDAR_TIMEGRID_HOUR_TEXT_SIZE_PX: f32 = 12.0;
pub(super) const CALENDAR_TIMEGRID_NOW_LINE_HEIGHT_PX: f32 = 1.0;
pub(super) const CALENDAR_TIMEGRID_NOW_DOT_OFFSET_PX: f32 = -4.0;
pub(super) const CALENDAR_TIMEGRID_NOW_DOT_RADIUS_PX: f32 = 999.0;
pub(super) const CALENDAR_TIMEGRID_EVENT_INSET_PX: f32 = 2.0;
pub(super) const CALENDAR_TIMEGRID_EVENT_RADIUS_PX: f32 = 8.0;
pub(super) const CALENDAR_TIMEGRID_EVENT_X_PADDING_PX: f32 = 6.0;
pub(super) const CALENDAR_TIMEGRID_EVENT_Y_PADDING_PX: f32 = 4.0;
pub(super) const CALENDAR_TIMEGRID_EVENT_BORDER_OPACITY: f32 = 0.40;
pub(super) const CALENDAR_TIMEGRID_EVENT_BG_OPACITY: f32 = 0.30;
pub(super) const CALENDAR_TIMEGRID_EVENT_HOVER_BG_OPACITY: f32 = 0.34;
pub(super) const CALENDAR_TIMEGRID_EVENT_TEXT_SIZE_PX: f32 = 12.0;
/// The fruit bar down an event's left edge.
pub(super) const CALENDAR_EVENT_ACCENT_BAR_PX: f32 = 3.0;
/// An event this tall has room for its time under the title.
pub(super) const CALENDAR_TIMEGRID_EVENT_TIME_MIN_PX: f32 = 34.0;
pub(super) const CALENDAR_TIMEGRID_EVENT_TIME_TEXT_SIZE_PX: f32 = 11.0;
pub(super) const CALENDAR_TIMEGRID_EVENT_TIME_OPACITY: f32 = 0.72;
/// The current time in the hour axis, over the hour labels.
pub(super) const CALENDAR_NOW_CHIP_HEIGHT_PX: f32 = 18.0;
pub(super) const CALENDAR_NOW_CHIP_TEXT_SIZE_PX: f32 = 11.0;
pub(super) const CALENDAR_NOW_CHIP_RADIUS_PX: f32 = 4.0;
/// The all-day row's records per day, counting +N more.
pub(super) const CALENDAR_ALL_DAY_LINES: usize = 2;
pub(super) const CALENDAR_ALL_DAY_TEXT_SIZE_PX: f32 = 11.0;
pub(super) const CALENDAR_ALL_DAY_CHIP_RADIUS_PX: f32 = 6.0;
pub(super) const CALENDAR_ALL_DAY_CHIP_BG_OPACITY: f32 = 0.22;
pub(super) const CALENDAR_WEEK_NUMBER_TEXT_SIZE_PX: f32 = 11.0;

/// A Calendar page key: `t`, `j`/`k`, `d`/`w`/`m` and `c` by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CalendarShortcut {
    Today,
    Next,
    Previous,
    View(DesktopCalendarMode),
    NewEvent,
}

impl CalendarShortcut {
    pub(super) fn from_command(command: &str) -> Option<Self> {
        Some(match command {
            "calendar.today" => Self::Today,
            "calendar.next" => Self::Next,
            "calendar.previous" => Self::Previous,
            "calendar.view.day" => Self::View(DesktopCalendarMode::Day),
            "calendar.view.week" => Self::View(DesktopCalendarMode::Week),
            "calendar.view.month" => Self::View(DesktopCalendarMode::Month),
            "calendar.newEvent" => Self::NewEvent,
            _ => return None,
        })
    }
}

impl Workspace {
    pub(super) fn calendar_title(&self) -> String {
        match self.calendar_mode {
            DesktopCalendarMode::Month => format_month_year(self.calendar_anchor),
            DesktopCalendarMode::Week => format_week_range(self.calendar_anchor),
            DesktopCalendarMode::Day => format_full_date(self.calendar_anchor),
        }
    }

    pub(super) fn set_calendar_mode(
        &mut self,
        mode: DesktopCalendarMode,
        cx: &mut Context<'_, Self>,
    ) {
        if self.calendar_mode != mode {
            self.calendar_timegrid_autoscroll.set(true);
        }
        self.calendar_mode = mode;
        self.persist_and_notify(cx);
    }

    pub(super) fn calendar_prev(&mut self, cx: &mut Context<'_, Self>) {
        self.calendar_anchor = match self.calendar_mode {
            DesktopCalendarMode::Month => shift_month(self.calendar_anchor, -1),
            DesktopCalendarMode::Week => self.calendar_anchor - Span::days(7),
            DesktopCalendarMode::Day => self.calendar_anchor - Span::days(1),
        };
        self.persist_and_notify(cx);
    }

    pub(super) fn calendar_next(&mut self, cx: &mut Context<'_, Self>) {
        self.calendar_anchor = match self.calendar_mode {
            DesktopCalendarMode::Month => shift_month(self.calendar_anchor, 1),
            DesktopCalendarMode::Week => self.calendar_anchor + Span::days(7),
            DesktopCalendarMode::Day => self.calendar_anchor + Span::days(1),
        };
        self.persist_and_notify(cx);
    }

    pub(super) fn calendar_today(&mut self, cx: &mut Context<'_, Self>) {
        self.calendar_anchor = today_date();
        self.persist_and_notify(cx);
    }

    /// Day columns in the current view: seven for Week and Month.
    pub(super) fn calendar_columns(&self) -> usize {
        match self.calendar_mode {
            DesktopCalendarMode::Day => 1,
            DesktopCalendarMode::Week | DesktopCalendarMode::Month => 7,
        }
    }

    /// Whether the Calendar page's single-key shortcuts apply: the page is
    /// in front with nothing open over it.
    pub(super) fn calendar_keys_live(&self) -> bool {
        self.active_view == AppView::Calendar
            && !self.overlay_open()
            && !self.calendar_popover_open()
    }

    pub(super) fn apply_calendar_shortcut(
        &mut self,
        shortcut: CalendarShortcut,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.calendar_keys_live() {
            return false;
        }
        match shortcut {
            CalendarShortcut::Today => self.calendar_today(cx),
            CalendarShortcut::Next => self.calendar_next(cx),
            CalendarShortcut::Previous => self.calendar_prev(cx),
            CalendarShortcut::View(mode) => self.set_calendar_mode(mode, cx),
            CalendarShortcut::NewEvent => self.open_event_create(None, window, cx),
        }
        true
    }

    /// A control's tooltip with the key that runs it, as the user bound it.
    pub(super) fn calendar_hint(&self, label: &str, command: &str) -> SharedString {
        match self
            .keybindings
            .iter()
            .rev()
            .find(|rule| rule.command == command && !rule.key.is_empty())
        {
            Some(rule) => format!(
                "{label} ({})",
                super::keybindings_ui::shortcut_label(&rule.key)
            )
            .into(),
            None => label.to_string().into(),
        }
    }

    pub(super) fn delete_calendar_event_by_id(
        &mut self,
        event_id: &str,
        cx: &mut Context<'_, Self>,
    ) {
        self.calendar_events.retain(|event| event.id != event_id);
        if self.selected_calendar_event_id.as_deref() == Some(event_id) {
            self.selected_calendar_event_id = None;
        }
        self.persist_and_notify(cx);
    }

    /// Opens a task from the calendar (a due marker, or a focus block's
    /// source task) in Tasks with its title focused, as Search and the web
    /// do. Selecting it alone left the calendar on screen (CAL-14).
    pub(super) fn open_calendar_task(
        &mut self,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.work_items.iter().any(|item| item.id == task_id) {
            return;
        }
        self.active_view = AppView::Tasks;
        self.selected_project_id = None;
        self.close_transient_surfaces();
        self.select_work_item_by_id(task_id, window, cx);
        let input = self.task_detail_title_input.clone();
        cx.defer_in(window, move |_this, window, cx| {
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        cx.notify();
    }

    pub(super) fn begin_timegrid_drag(
        &mut self,
        drag: &DesktopTimegridDrag,
        grab_offset_y_px: f32,
        cx: &mut Context<'_, Self>,
    ) {
        self.timegrid_drag = Some(DesktopTimegridDragState {
            event_id: drag.event_id.clone(),
            kind: drag.kind,
            grab_offset_y_px,
        });
        cx.notify();
    }

    pub(super) fn clear_timegrid_drag(&mut self, cx: &mut Context<'_, Self>) {
        if self.timegrid_drag.is_some() {
            self.timegrid_drag = None;
            cx.notify();
        }
    }

    pub(super) fn apply_timegrid_drag(
        &mut self,
        drag: &DragMoveEvent<DesktopTimegridDrag>,
        date: Date,
        cx: &mut Context<'_, Self>,
    ) {
        let payload = drag.drag(cx).clone();
        if !drag.bounds.contains(&drag.event.position) {
            return;
        }

        let grab_offset_y_px = self
            .timegrid_drag
            .as_ref()
            .filter(|state| state.event_id == payload.event_id && state.kind == payload.kind)
            .map_or(0.0, |state| state.grab_offset_y_px);
        let pointer_y_px = bruhs_ui::zoom::css_px(drag.event.position.y - drag.bounds.origin.y);
        let changed = self
            .calendar_events
            .iter_mut()
            .find(|event| event.id == payload.event_id)
            .is_some_and(|event| match payload.kind {
                DesktopTimegridDragKind::Move => {
                    move_timegrid_event_to(event, date, pointer_y_px, grab_offset_y_px)
                }
                DesktopTimegridDragKind::ResizeEnd => {
                    resize_timegrid_event_end_to(event, date, pointer_y_px)
                }
            });

        cx.stop_propagation();
        if changed {
            self.persist_and_notify(cx);
        }
    }

    /// Local events plus the Google events streamed by the hub (the web
    /// merges both into one `CalendarEventsSignal`).
    pub(super) fn visible_calendar_events(
        &self,
        cx: &Context<'_, Self>,
    ) -> Vec<DesktopCalendarEvent> {
        #[cfg(test)]
        if self.calendar_legacy_preparation.get() {
            return self.legacy_visible_calendar_events(cx);
        }
        let hub = self.meetings_hub.read(cx);
        let mut seen = self
            .calendar_events
            .iter()
            .map(|event| event.id.as_str())
            .collect::<HashSet<_>>();
        let mut events = self.calendar_events.clone();
        // One copy per Google event: the same invitation can arrive through
        // two accounts.
        for event in hub.distinct_google_events() {
            if seen.contains(event.id.as_str()) {
                continue;
            }
            let (Some(start_at), Some(end_at)) = (
                local_datetime_from_ms(event.start_at_ms),
                local_datetime_from_ms(event.end_at_ms),
            ) else {
                continue;
            };
            // Invalid entries must not hide a later valid entry with this ID.
            seen.insert(event.id.as_str());
            events.push(DesktopCalendarEvent {
                id: event.id.clone(),
                title: event.title.clone(),
                start_at,
                end_at,
                all_day: event.all_day,
                color: event.color.clone(),
                notes: event.notes.clone(),
                provider: event.is_provider_read_only().then(|| DesktopProviderEvent {
                    html_link: event.html_link.clone(),
                }),
                loaded_instants: Some((
                    EpochMs::saturating_from_f64(event.start_at_ms).as_millis(),
                    EpochMs::saturating_from_f64(event.end_at_ms).as_millis(),
                )),
            });
        }
        events
    }

    pub(super) fn render_calendar_page(&self, window: &Window, cx: &Context<'_, Self>) -> Div {
        div()
            .relative()
            .flex_1()
            .h_full()
            .min_w_0()
            .overflow_hidden()
            .debug_selector(|| "desktop-calendar-page".to_string())
            .bg(cx.theme().background)
            .font_family(crate::theme::FontFace::Interface.with_default(CALENDAR_BODY_FONT_FAMILY))
            .flex()
            .flex_row()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    // Always in the top bar: narrow, the bar sheds the year
                    // and words instead of wrapping onto the grid.
                    .child(self.in_top_bar(self.render_calendar_header(cx)))
                    .children(self.render_day_plan_strip(cx))
                    .when_some(self.render_search_record_detail(cx), |page, detail| {
                        page.child(detail)
                    })
                    .child(
                        if self.calendar_mode == DesktopCalendarMode::Day
                            && Self::narrower_than(window, super::MD_BREAKPOINT_PX)
                        {
                            div()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scrollbar()
                                .child(self.render_calendar_day_agenda(self.calendar_anchor, cx))
                                .into_any_element()
                        } else {
                            self.render_calendar_body(cx)
                        },
                    ),
            )
            .when(self.calendar_rail_shown(), |page| {
                page.child(self.render_calendar_rail(cx))
            })
    }

    pub(super) fn render_calendar_header(&self, cx: &Context<'_, Self>) -> Div {
        // Web `calendar_page.rs`: a body-sm title, then ‹ Today › as 32px
        // text buttons; on the right Schedule, the Day/Week/Month group and
        // New event. Borders stand in for web's inset rings, so each nav
        // control gives up 1px of padding to keep web's size.
        let nav_glyph = |id: &'static str,
                         selector: &'static str,
                         label: &'static str,
                         glyph: &'static str,
                         command: &'static str,
                         step: fn(&mut Self, &mut Context<'_, Self>)| {
            let hint = self.calendar_hint(label, command);
            div()
                .id(id)
                .debug_selector(move || selector.to_string())
                .min_w(px(CALENDAR_NAV_BUTTON_SIZE_PX))
                .min_h(px(CALENDAR_NAV_BUTTON_SIZE_PX))
                .rounded(px(CALENDAR_CONTROL_RADIUS_PX))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(CALENDAR_NAV_TEXT_SIZE_PX))
                .font_family(theme::CODE_FONT_FAMILY)
                .line_height(relative(1.5))
                .text_color(theme::rambutan_500())
                .tab_index(0)
                .role(Role::Button)
                .aria_label(label)
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(|el| el.border_color(theme::persimmon_400()))
                .cursor_pointer()
                .hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_300()))
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .map(|el| {
                    on_press_view(el, cx, move |this, _window, cx| {
                        step(this, cx);
                    })
                })
                .child(glyph)
        };
        // The page's row in the window's top bar: the month as the page
        // title, ‹ Today ›, space that drags the window, then the actions.
        // Below full width the year and New event's words go (the title's
        // accessible name and the button's tooltip keep them); at icon width
        // Day / Week / Month become one menu and the title may truncate.
        let density = self.page_bar_density();
        let full = density == PageBarDensity::Full;
        let icons = density == PageBarDensity::Icons;
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .map(|el| {
                        if icons {
                            el.min_w_0()
                        } else {
                            el.flex_shrink_0()
                        }
                    })
                    .flex()
                    .items_center()
                    .gap(px(CALENDAR_HEADER_TITLE_GROUP_GAP_PX))
                    .child({
                        // The year sits muted after the month, week or day.
                        let title = self.calendar_title();
                        let (head, year) = split_title_year(&title);
                        crate::views::page_header::page_title(head.to_string())
                            .aria_label(title.clone())
                            .debug_selector(|| "desktop-calendar-title".to_string())
                            .map(|el| {
                                // Narrow, the title alone gives way, with an ellipsis.
                                if icons {
                                    el.flex_shrink(1.0).min_w_0().truncate()
                                } else {
                                    el.flex().items_baseline()
                                }
                            })
                            .gap(px(6.0))
                            .when_some(year.filter(|_| full), |el, year| {
                                el.child(
                                    div()
                                        .text_color(theme::rambutan_500())
                                        .child(year.to_string()),
                                )
                            })
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(CALENDAR_NAV_GROUP_GAP_PX))
                            .child(nav_glyph(
                                "calendar-prev",
                                "desktop-calendar-prev",
                                CALENDAR_PREVIOUS_LABEL,
                                "‹",
                                "calendar.previous",
                                Self::calendar_prev,
                            ))
                            .child(
                                div()
                                    .id("calendar-today")
                                    .debug_selector(|| "desktop-calendar-today".to_string())
                                    .min_h(px(CALENDAR_NAV_BUTTON_SIZE_PX))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(CALENDAR_CONTROL_RADIUS_PX))
                                    .px(px(CALENDAR_TODAY_X_PADDING_PX))
                                    .text_size(px(CALENDAR_TODAY_TEXT_SIZE_PX))
                                    .font_family(theme::UI_FONT_FAMILY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .line_height(relative(1.5))
                                    .text_color(theme::rambutan_400())
                                    .tab_index(0)
                                    .role(Role::Button)
                                    .aria_label("Today")
                                    .tooltip({
                                        let hint = self.calendar_hint("Today", "calendar.today");
                                        move |window, cx| {
                                            Tooltip::new(hint.clone()).build(window, cx)
                                        }
                                    })
                                    .border_1()
                                    .border_color(gpui::transparent_black())
                                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                                    .cursor_pointer()
                                    .hover(|el| {
                                        el.bg(theme::fill_hover()).text_color(theme::rambutan_200())
                                    })
                                    .map(|el| {
                                        on_press_view(el, cx, |this, _window, cx| {
                                            this.calendar_today(cx);
                                        })
                                    })
                                    .child("Today"),
                            )
                            .child(nav_glyph(
                                "calendar-next",
                                "desktop-calendar-next",
                                CALENDAR_NEXT_LABEL,
                                "›",
                                "calendar.next",
                                Self::calendar_next,
                            )),
                    ),
            )
            .child(crate::views::page_header::drag_space())
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(CALENDAR_ACTION_GROUP_GAP_PX))
                    .child({
                        // The rail's toggle: a panel icon that reads as
                        // pressed while the rail shows.
                        let shown = self.calendar_rail_shown();
                        let label = if shown {
                            "Hide calendar panel"
                        } else {
                            "Show calendar panel"
                        };
                        web_button(
                            "calendar-scheduling",
                            WebButtonVariant::Ghost,
                            WebButtonSize::IconDefault,
                            ButtonState::Enabled,
                        )
                        .debug_selector(|| "desktop-calendar-scheduling".to_string())
                        .aria_label(label)
                        .aria_toggled(if shown {
                            gpui::Toggled::True
                        } else {
                            gpui::Toggled::False
                        })
                        .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
                        .when(shown, |el| el.bg(theme::selection()))
                        .map(|el| {
                            on_press_view(el, cx, |this, window, cx| {
                                this.toggle_calendar_rail(window, cx);
                            })
                        })
                        .child(
                            svg()
                                .path(bruhs_ui::icons::PANEL_RIGHT)
                                .size(px(theme::ICON_PX))
                                .flex_shrink_0()
                                .text_color(if shown {
                                    theme::rambutan_100()
                                } else {
                                    theme::rambutan_400()
                                }),
                        )
                    })
                    .child(self.render_plan_my_day_button(full, cx))
                    .map(|el| {
                        if icons {
                            el.child(self.render_calendar_mode_menu(cx))
                        } else {
                            el.child(self.render_calendar_mode_tabs(cx))
                        }
                    })
                    .child(
                        // The theme's soft button at the header's 32px
                        // size: a 16px plus beside 13px words.
                        web_button(
                            "calendar-new-event",
                            WebButtonVariant::Soft,
                            if full {
                                WebButtonSize::Default
                            } else {
                                WebButtonSize::IconDefault
                            },
                            ButtonState::Enabled,
                        )
                        .debug_selector(|| "desktop-calendar-new-event".to_string())
                        .aria_label(CALENDAR_NEW_EVENT_LABEL)
                        .tooltip({
                            let hint =
                                self.calendar_hint(CALENDAR_NEW_EVENT_LABEL, "calendar.newEvent");
                            move |window, cx| Tooltip::new(hint.clone()).build(window, cx)
                        })
                        .map(|el| {
                            on_press_view(el, cx, |this, window, cx| {
                                this.open_event_create(None, window, cx);
                            })
                        })
                        .child(
                            svg()
                                .path(bruhs_ui::icons::PLUS)
                                .size(px(theme::ICON_PX))
                                .flex_shrink_0()
                                .text_color(theme::accent_soft_text()),
                        )
                        .when(full, |el| el.child(CALENDAR_NEW_EVENT_LABEL)),
                    ),
            )
    }

    /// The Day / Week / Month switcher: the theme's segmented control.
    pub(super) fn render_calendar_mode_tabs(&self, cx: &Context<'_, Self>) -> bruhs_ui::tabs::Tabs {
        const MODES: [DesktopCalendarMode; 3] = [
            DesktopCalendarMode::Day,
            DesktopCalendarMode::Week,
            DesktopCalendarMode::Month,
        ];
        let selected = MODES
            .iter()
            .position(|mode| *mode == self.calendar_mode)
            .unwrap_or(0);
        let view = cx.entity().downgrade();
        bruhs_ui::tabs::Tabs::new(
            "calendar-view-modes",
            "Calendar view",
            bruhs_ui::tabs::TabStyle::Segmented,
            selected,
        )
        .items(MODES.into_iter().map(|mode| {
            bruhs_ui::tabs::TabItem::new(("calendar-mode", mode as usize), mode.label())
                .debug_selector(format!("desktop-calendar-mode-{}", mode.as_str()))
                .child(mode.label())
        }))
        .on_select(move |index, _window, cx| {
            if let Some(&mode) = MODES.get(index) {
                view.update(cx, |this, cx| this.set_calendar_mode(mode, cx))
                    .ok();
            }
        })
    }

    /// Day / Week / Month as one toolbar menu naming the current view, for
    /// a top bar too narrow for the segmented switcher.
    fn render_calendar_mode_menu(&self, cx: &Context<'_, Self>) -> AnyElement {
        use crate::views::dropdown::{
            Dropdown, DropdownGroup, DropdownOption, DropdownTriggerVariant, Listbox,
            SelectHandler, ToggleHandler,
        };
        const MODES: [DesktopCalendarMode; 3] = [
            DesktopCalendarMode::Day,
            DesktopCalendarMode::Week,
            DesktopCalendarMode::Month,
        ];
        let options = MODES
            .iter()
            .map(|mode| DropdownOption {
                value: mode.as_str().into(),
                label: mode.label().into(),
                description: None,
            })
            .collect();
        let toggle_entity = cx.weak_entity();
        let toggle: ToggleHandler = std::rc::Rc::new(move |_, cx| {
            let _ = toggle_entity.update(cx, |this, cx| {
                this.calendar_mode_menu_open = !this.calendar_mode_menu_open;
                cx.notify();
            });
        });
        let select_entity = cx.weak_entity();
        let select: SelectHandler = std::rc::Rc::new(move |value, _, cx| {
            let _ = select_entity.update(cx, |this, cx| {
                this.calendar_mode_menu_open = false;
                if let Some(mode) = MODES.into_iter().find(|mode| mode.as_str() == value) {
                    this.set_calendar_mode(mode, cx);
                }
                cx.notify();
            });
        });
        Dropdown::new(
            "desktop-calendar-mode-menu",
            "Calendar view",
            self.calendar_mode.as_str(),
            vec![DropdownGroup {
                label: None,
                mark: None,
                options,
            }],
            if self.calendar_mode_menu_open {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            toggle,
            select,
        )
        .trigger_variant(DropdownTriggerVariant::Toolbar)
        .compact()
        .end_aligned_popover(px(CALENDAR_MODE_MENU_WIDTH_PX))
        .into_any_element()
    }

    pub(super) fn render_calendar_body(&self, cx: &Context<'_, Self>) -> AnyElement {
        match self.calendar_mode {
            DesktopCalendarMode::Month => self.render_calendar_month(cx).into_any_element(),
            DesktopCalendarMode::Week => self.render_calendar_timegrid(7, cx),
            DesktopCalendarMode::Day => self.render_calendar_timegrid(1, cx),
        }
    }

    pub(super) fn render_calendar_month(&self, cx: &Context<'_, Self>) -> Div {
        #[cfg(test)]
        let legacy = self.calendar_legacy_preparation.get();
        #[cfg(not(test))]
        let legacy = false;
        let start = month_grid_start(self.calendar_anchor);
        let today = today_date();
        let events = if legacy {
            Vec::new()
        } else {
            self.visible_calendar_events(cx)
        };
        let days = if legacy {
            Vec::new()
        } else {
            calendar_month_days(&events, &self.work_items, start)
        };
        let weekday_headers: Vec<AnyElement> = WEEKDAY_NAMES
            .iter()
            .map(|day| {
                div()
                    .flex_1()
                    .px(px(CALENDAR_WEEKDAY_X_PADDING_PX))
                    .py(px(CALENDAR_WEEKDAY_Y_PADDING_PX))
                    // As the week view's day labels: sentence case,
                    // 13px Argon in the secondary text color.
                    .text_size(px(CALENDAR_TIMEGRID_HEADER_TEXT_SIZE_PX))
                    .font_family(theme::UI_FONT_FAMILY)
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(relative(1.5))
                    .text_color(theme::rambutan_400())
                    .flex()
                    .justify_center()
                    .child(*day)
                    .into_any_element()
            })
            .collect();

        let lines = calendar_month_lines(self.calendar_month_row_px);
        let weeks: Vec<AnyElement> = (0..6)
            .map(|week| {
                let cells: Vec<AnyElement> = (0..7)
                    .map(|day| {
                        let index = week * 7 + day;
                        let date = start + Span::days(i64::try_from(index).unwrap_or(0));
                        #[cfg(test)]
                        if legacy {
                            return self.legacy_render_calendar_month_cell(
                                index,
                                date,
                                date.month() == self.calendar_anchor.month()
                                    && date.year() == self.calendar_anchor.year(),
                                date == today,
                                cx,
                            );
                        }
                        self.render_calendar_month_cell(
                            index,
                            lines,
                            &days[index],
                            date.month() == self.calendar_anchor.month()
                                && date.year() == self.calendar_anchor.year(),
                            date == today,
                            cx,
                        )
                    })
                    .collect();
                // Web `grid-rows-6`: the six weeks share the height and a
                // short window clips each day's records, as web's cells do.
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .children(cells)
                    .into_any_element()
            })
            .collect();

        div()
            .flex_1()
            .min_h_0()
            .debug_selector(|| "desktop-calendar-month".to_string())
            // Inset so the first column's dates start under the sidebar
            // toggle, with the same margin on the right.
            .px(px(PAGE_GUTTER_PX - CALENDAR_MONTH_CELL_PADDING_PX))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .border_b_1()
                    .border_color(theme::longan_800().opacity(CALENDAR_HEADER_BORDER_OPACITY))
                    .children(weekday_headers),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .children(weeks)
                    .child(self.calendar_month_row_probe(cx)),
            )
    }

    /// Measures the month's six rows each frame, so a short window's cells
    /// draw only the record lines they have room for.
    fn calendar_month_row_probe(&self, cx: &Context<'_, Self>) -> impl IntoElement {
        let workspace = cx.weak_entity();
        let measured = self.calendar_month_row_px;
        canvas(
            move |bounds, _, cx| {
                let row = bruhs_ui::zoom::css_px(bounds.size.height) / 6.0;
                if (row - measured).abs() >= 0.5 {
                    cx.defer(move |cx| {
                        let _ = workspace.update(cx, |ws, cx| {
                            if (ws.calendar_month_row_px - row).abs() >= 0.5 {
                                ws.calendar_month_row_px = row;
                                cx.notify();
                            }
                        });
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    pub(super) fn render_calendar_month_cell(
        &self,
        index: usize,
        lines: usize,
        day: &CalendarMonthDay<'_>,
        in_month: bool,
        is_today: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let date = day.date;
        let events = &day.events;
        let tasks = &day.tasks;
        // Three lines at most, fewer when the cell is short, so no record is
        // a clipped target: with more records than lines, one line fewer
        // and +N more (as on the web).
        let capacity = if day.total_records > lines {
            lines.saturating_sub(1)
        } else {
            lines
        };
        let event_take = events.len().min(capacity);
        let task_take = capacity.saturating_sub(event_take).min(tasks.len());
        let visible_events: Vec<AnyElement> = events
            .iter()
            .take(event_take)
            .map(|event| self.render_calendar_event_pill(event, date, cx))
            .collect();
        let visible_tasks: Vec<AnyElement> = tasks
            .iter()
            .take(task_take)
            .map(|item| self.render_calendar_task_pill(item, cx))
            .collect();
        let visible_count = event_take + task_take;
        let extra = day.total_records.saturating_sub(visible_count);
        let date_for_new = date;
        let day_key = date.unix_days().cast_unsigned();
        let day_list_label = calendar_day_list_label(day.total_records, date);
        let cell_is_last_col = index % 7 == 6;
        let cell_is_last_row = index / 7 == 5;
        let date_label = if is_today {
            div()
                .size(px(CALENDAR_MONTH_TODAY_SIZE_PX))
                .rounded(px(CALENDAR_MONTH_TODAY_RADIUS_PX))
                .bg(theme::persimmon_500())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(CALENDAR_DATE_TEXT_SIZE_PX))
                .font_family(theme::UI_FONT_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .line_height(relative(1.5))
                .text_color(theme::longan_950())
                .child(date.day().to_string())
        } else {
            div()
                .text_size(px(CALENDAR_DATE_TEXT_SIZE_PX))
                .font_family(theme::UI_FONT_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .line_height(relative(1.5))
                .text_color(if in_month {
                    theme::rambutan_300()
                } else {
                    theme::rambutan_500()
                })
                .child(date.day().to_string())
        };

        // A cell shows three records; the date and +N more open every event
        // and due task of the day, as the web month does.
        let date_header = if day.total_records > 0 {
            div().flex().flex_shrink_0().child(
                self.calendar_day_list_trigger(
                    ("calendar-day-open", day_key),
                    format!("desktop-calendar-day-open-{date}"),
                    day_list_label.clone(),
                    date,
                    cx,
                )
                .child(date_label),
            )
        } else {
            div().flex().flex_shrink_0().child(
                div()
                    .h(px(CALENDAR_MONTH_LINE_PX))
                    .flex()
                    .items_center()
                    .child(date_label),
            )
        };
        // The first column carries the week's number, muted at the right.
        let date_header = if index.is_multiple_of(7) {
            date_header.justify_between().items_center().child(
                div()
                    .text_size(px(CALENDAR_WEEK_NUMBER_TEXT_SIZE_PX))
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_color(theme::rambutan_600())
                    .child(format!("W{}", calendar_week_number(date))),
            )
        } else {
            date_header
        };

        div()
            .id(("calendar-day", date.unix_days().cast_unsigned()))
            .debug_selector(move || format!("desktop-calendar-day-{date}"))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            // Web `p-1.5`; the 1px focus border takes the rest.
            .p(px(CALENDAR_MONTH_CELL_PADDING_PX - 1.0))
            .relative()
            .border_1()
            .border_color(gpui::transparent_black())
            .tab_index(0)
            .role(Role::Button)
            .aria_label(format!("Create event on {}", date.format("%A, %B %-d, %Y")))
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap_1()
            .hover(|el| el.bg(theme::fill_hover()))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .when(!cell_is_last_col, |el| el.border_r_1())
                    .when(!cell_is_last_row, |el| el.border_b_1())
                    .border_color(theme::longan_800().opacity(CALENDAR_MONTH_CELL_BORDER_OPACITY)),
            )
            .map(|el| {
                on_press_view(el, cx, move |this, window, cx| {
                    let start = at_hour(date_for_new, 9);
                    this.open_calendar_draft(
                        (start, start + Span::hours(1)),
                        false,
                        CalendarPopoverSide::for_date(date_for_new, 7),
                        window,
                        cx,
                    );
                })
            })
            .child(date_header)
            .children(visible_events)
            .children(visible_tasks)
            .when(extra > 0 && lines > 0, |el| {
                el.child(
                    div().flex().flex_shrink_0().child(
                        self.calendar_day_list_trigger(
                            ("calendar-day-more", day_key),
                            format!("desktop-calendar-day-more-{date}"),
                            day_list_label,
                            date,
                            cx,
                        )
                        .flex()
                        .items_center()
                        .text_size(px(CALENDAR_PILL_TEXT_SIZE_PX))
                        .font_family(theme::UI_SMALL_FONT_FAMILY)
                        .font_weight(FontWeight::MEDIUM)
                        .line_height(relative(1.5))
                        .text_color(theme::rambutan_500())
                        .hover(|el| el.text_color(theme::rambutan_300()))
                        .child(format!("+{extra} more")),
                    ),
                )
            })
            .children(self.calendar_day_composer_for(date, false, cx))
            .into_any_element()
    }

    pub(super) fn render_calendar_task_pill(
        &self,
        item: &DesktopWorkItem,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let item_id = item.id.clone();
        let debug_key = element_key(&item.id);
        div()
            .id(("calendar-task-pill", element_key(&item.id)))
            .debug_selector(move || format!("desktop-calendar-task-pill-{debug_key}"))
            .min_w_0()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            // A 24px target (docs/ui-standards.md) on a 20px line: the box,
            // with its 1px focus border, bleeds into the cell's padding and
            // the gaps, so the text keeps the cell's full width and rows a
            // 24px pitch with no two targets overlapping.
            .min_h(px(theme::CONTROL_XS_PX))
            .mx(px(-1.0))
            .my(px(CALENDAR_MONTH_TARGET_BLEED_PX))
            .text_size(px(CALENDAR_PILL_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .line_height(relative(1.5))
            .text_color(theme::rambutan_500())
            .italic()
            .tab_index(0)
            .role(Role::Button)
            // Web: "Open task {title}, due this day".
            .aria_label(format!("Open task {}, due this day", item.title))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .hover(|el| el.text_color(theme::rambutan_400()))
            .tooltip(|window, cx| Tooltip::new(CALENDAR_TASK_DUE_LABEL).build(window, cx))
            .map(|el| {
                on_press_view(el, cx, move |this, window, cx| {
                    this.open_calendar_task(&item_id, window, cx);
                })
            })
            .child(
                div()
                    .size(px(CALENDAR_PILL_DOT_SIZE_PX))
                    .rounded(px(CALENDAR_PILL_DOT_RADIUS_PX))
                    .border_1()
                    .border_color(theme::rambutan_500())
                    .flex_shrink_0(),
            )
            .child(div().min_w_0().truncate().child(item.title.clone()))
            .into_any_element()
    }

    pub(super) fn render_calendar_event_pill(
        &self,
        event: &DesktopCalendarEvent,
        date: Date,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let card = self.calendar_card_for(event, date, cx);
        let side = CalendarPopoverSide::for_date(date, self.calendar_columns());
        let event_id = event.id.clone();
        let debug_key = element_key(&event.id);
        div()
            .id(("calendar-event-pill", element_key(&event.id)))
            .debug_selector(move || format!("desktop-calendar-event-pill-{debug_key}"))
            .relative()
            .min_w_0()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            // A 24px target (docs/ui-standards.md) on a 20px line: the box,
            // with its 1px focus border, bleeds into the cell's padding and
            // the gaps, so the text keeps the cell's full width and rows a
            // 24px pitch with no two targets overlapping.
            .min_h(px(theme::CONTROL_XS_PX))
            .mx(px(-1.0))
            .my(px(CALENDAR_MONTH_TARGET_BLEED_PX))
            .text_size(px(CALENDAR_PILL_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .line_height(relative(1.5))
            .text_color(theme::rambutan_400())
            .tab_index(0)
            .role(Role::Button)
            .aria_label(if event.is_read_only() {
                format!("Open Google event {}, read only", event.title)
            } else {
                format!("Open event {}", event.title)
            })
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .hover(|el| el.text_color(theme::rambutan_200()))
            .map(|el| {
                on_press_view(el, cx, move |this, window, cx| {
                    this.open_calendar_event_card(event_id.clone(), date, side, window, cx);
                })
            })
            .child(
                div()
                    .size(px(CALENDAR_PILL_DOT_SIZE_PX))
                    .rounded(px(CALENDAR_PILL_DOT_RADIUS_PX))
                    .bg(event_color(event.color.as_deref()))
                    .flex_shrink_0(),
            )
            .child(div().min_w_0().truncate().child(event.title.clone()))
            .children(card)
            .into_any_element()
    }

    pub(super) fn render_calendar_timegrid(
        &self,
        columns: usize,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        #[cfg(test)]
        let legacy = self.calendar_legacy_preparation.get();
        #[cfg(not(test))]
        let legacy = false;
        if self.calendar_timegrid_autoscroll.replace(false) {
            self.calendar_timegrid_scroll.set_offset(point(
                px(0.0),
                -px(timegrid_opening_scroll_px(Zoned::now().hour())),
            ));
        }
        let start = if columns == 7 {
            week_start(self.calendar_anchor)
        } else {
            self.calendar_anchor
        };
        let days: Vec<Date> = (0..columns)
            .map(|index| start + Span::days(i64::try_from(index).unwrap_or(i64::MAX)))
            .collect();
        let header_cells: Vec<AnyElement> = days
            .iter()
            .map(|date| {
                let is_today = *date == today_date();
                let header_date = *date;
                // Web: `text-label`, centered, wrapping to "Sun" over "15"
                // when seven columns share a narrow window.
                div()
                    .debug_selector(move || format!("desktop-calendar-week-header-{header_date}"))
                    .flex_1()
                    .min_w_0()
                    .px(px(CALENDAR_TIMEGRID_HEADER_X_PADDING_PX))
                    .py(px(CALENDAR_TIMEGRID_HEADER_Y_PADDING_PX))
                    .border_l_1()
                    .border_color(
                        theme::longan_800().opacity(CALENDAR_TIMEGRID_COLUMN_BORDER_OPACITY),
                    )
                    .text_size(px(CALENDAR_TIMEGRID_HEADER_TEXT_SIZE_PX))
                    .font_family(theme::UI_FONT_FAMILY)
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(relative(1.5))
                    .text_center()
                    .text_color(if is_today {
                        theme::persimmon_300()
                    } else {
                        theme::rambutan_400()
                    })
                    .child(format_day_header(*date))
                    .into_any_element()
            })
            .collect();
        let events = if legacy {
            Vec::new()
        } else {
            self.visible_calendar_events(cx)
        };
        let all_day_row = (!legacy)
            .then(|| self.render_calendar_all_day_row(&days, &events, cx))
            .flatten();
        let week_number = calendar_week_number(start);
        let today = today_date();
        let now = Zoned::now().datetime();
        let now_offset = days
            .contains(&today)
            .then(|| timegrid_datetime_offset_px(now, today));
        let now_chip = days.contains(&today).then(|| {
            div()
                .absolute()
                .top(px(
                    timegrid_datetime_offset_px(now, today) - CALENDAR_NOW_CHIP_HEIGHT_PX / 2.0
                ))
                .left(px(2.0))
                .right(px(4.0))
                .h(px(CALENDAR_NOW_CHIP_HEIGHT_PX))
                .debug_selector(|| "desktop-calendar-now-chip".to_string())
                .rounded(px(CALENDAR_NOW_CHIP_RADIUS_PX))
                .bg(theme::persimmon_500())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(CALENDAR_NOW_CHIP_TEXT_SIZE_PX))
                .font_family(theme::UI_SMALL_FONT_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::longan_950())
                .child(now_chip_label(now))
        });
        let day_columns: Vec<AnyElement> = days
            .iter()
            .map(|date| {
                #[cfg(test)]
                if legacy {
                    return self
                        .legacy_render_calendar_timegrid_day_column(*date, cx)
                        .into_any_element();
                }
                self.render_calendar_timegrid_day_column(*date, &events, cx)
                    .into_any_element()
            })
            .collect();
        let hour_rows: Vec<AnyElement> = (0..24u8)
            .map(|hour| {
                div()
                    .h(px(DESKTOP_HOUR_ROW_PX))
                    .border_b_1()
                    .border_color(
                        theme::longan_800().opacity(CALENDAR_TIMEGRID_HOUR_LABEL_BORDER_OPACITY),
                    )
                    .px(px(CALENDAR_TIMEGRID_HOUR_X_PADDING_PX))
                    .pt(px(CALENDAR_TIMEGRID_HOUR_TOP_PADDING_PX))
                    .text_size(px(CALENDAR_TIMEGRID_HOUR_TEXT_SIZE_PX))
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_color(theme::rambutan_500())
                    .when(!gutter_label_under_now_chip(hour, now_offset), |el| {
                        el.child(gutter_hour_label(hour))
                    })
                    .into_any_element()
            })
            .collect();

        div()
            .flex_1()
            .min_h_0()
            .debug_selector(move || format!("desktop-calendar-timegrid-{columns}"))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .border_b_1()
                    .border_color(
                        theme::longan_800().opacity(CALENDAR_TIMEGRID_HEADER_BORDER_OPACITY),
                    )
                    .child(
                        div()
                            .w(px(CALENDAR_TIMEGRID_AXIS_WIDTH_PX))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .id("calendar-week-number")
                            .debug_selector(|| "desktop-calendar-week-number".to_string())
                            .aria_label(format!("Week {week_number}"))
                            .text_size(px(CALENDAR_WEEK_NUMBER_TEXT_SIZE_PX))
                            .font_family(theme::UI_SMALL_FONT_FAMILY)
                            .text_color(theme::rambutan_500())
                            .child(format!("W{week_number}")),
                    )
                    .children(header_cells),
            )
            .children(all_day_row)
            .child(
                div()
                    .id("calendar-timegrid-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.calendar_timegrid_scroll)
                    .child(
                        div()
                            .h(px(timegrid_total_height_px()))
                            .flex()
                            .flex_row()
                            .child(
                                div()
                                    .w(px(CALENDAR_TIMEGRID_AXIS_WIDTH_PX))
                                    .flex_shrink_0()
                                    .border_r_1()
                                    .border_color(
                                        theme::longan_800()
                                            .opacity(CALENDAR_TIMEGRID_COLUMN_BORDER_OPACITY),
                                    )
                                    .relative()
                                    .children(hour_rows)
                                    .children(now_chip),
                            )
                            .children(day_columns),
                    )
                    .vertical_scrollbar(&self.calendar_timegrid_scroll),
            )
            .into_any_element()
    }

    pub(super) fn render_calendar_timegrid_day_column(
        &self,
        date: Date,
        events: &[DesktopCalendarEvent],
        cx: &Context<'_, Self>,
    ) -> Div {
        let side = CalendarPopoverSide::for_date(date, self.calendar_columns());
        let workspace = cx.weak_entity();
        let hour_rows: Vec<AnyElement> = (0..24u8)
            .map(|hour| {
                let start_for_new = at_hour(date, u32::from(hour));
                let workspace = workspace.clone();
                div()
                    .id((
                        "calendar-timegrid-hour",
                        element_key(&format!("{date}-{hour}")),
                    ))
                    .debug_selector(move || format!("desktop-calendar-timegrid-hour-{date}-{hour}"))
                    .h(px(DESKTOP_HOUR_ROW_PX))
                    .relative()
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(format!(
                        "Create event on {} at {}",
                        date.format("%A, %B %-d, %Y"),
                        gutter_hour_label(hour)
                    ))
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(1.0))
                            .bg(theme::longan_800()
                                .opacity(CALENDAR_TIMEGRID_HOUR_SLOT_BORDER_OPACITY)),
                    )
                    .hover(|el| el.bg(theme::fill_hover()))
                    // A drag down the column draws the event's range; a
                    // click drafts an hour.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _window, _cx| {
                            this.calendar_page.press_y = Some(event.position.y);
                        }),
                    )
                    .on_drag(
                        CalendarRangeDrag { date },
                        move |drag: &CalendarRangeDrag, offset, window, cx| {
                            let _ = workspace.update(cx, |this, cx| {
                                // The drag starts after the pointer moved:
                                // step back to where it was pressed.
                                let moved = this
                                    .calendar_page
                                    .press_y
                                    .take()
                                    .map_or(px(0.0), |press| window.mouse_position().y - press);
                                let offset_px = f32::from(hour) * DESKTOP_HOUR_ROW_PX
                                    + bruhs_ui::zoom::css_px(offset.y - moved);
                                this.begin_calendar_range(date, offset_px, side, cx);
                            });
                            cx.new(|_| drag.clone())
                        },
                    )
                    .map(|el| {
                        on_press_view(el, cx, move |this, window, cx| {
                            this.open_calendar_draft(
                                (start_for_new, start_for_new + Span::hours(1)),
                                false,
                                side,
                                window,
                                cx,
                            );
                        })
                    })
                    .into_any_element()
            })
            .collect();
        let event_blocks: Vec<AnyElement> = lay_out_timegrid_events(events, date)
            .into_iter()
            .map(|event| self.render_calendar_timegrid_event_block(event, date, cx))
            .collect();
        let now = Zoned::now().datetime();
        let now_y = timegrid_datetime_offset_px(now, date);

        div()
            .relative()
            .h(px(timegrid_total_height_px()))
            .flex_1()
            .min_w_0()
            .border_l_1()
            .border_color(theme::longan_800().opacity(CALENDAR_TIMEGRID_COLUMN_BORDER_OPACITY))
            .on_drag_move(cx.listener(
                move |this, drag: &DragMoveEvent<DesktopTimegridDrag>, _window, cx| {
                    this.apply_timegrid_drag(drag, date, cx);
                },
            ))
            .on_drag_move(cx.listener(
                move |this, drag: &DragMoveEvent<CalendarRangeDrag>, _window, cx| {
                    this.update_calendar_range(drag, date, cx);
                },
            ))
            .on_drag_move(cx.listener(
                move |this, drag: &DragMoveEvent<CalendarTaskDrag>, _window, cx| {
                    this.preview_task_drop(drag, date, cx);
                },
            ))
            .on_drop(
                cx.listener(move |this, drag: &CalendarTaskDrag, _window, cx| {
                    this.drop_task_on(drag, date, cx);
                }),
            )
            .capture_any_mouse_up(cx.listener(|this, _event, window, cx| {
                this.clear_timegrid_drag(cx);
                this.finish_calendar_range(window, cx);
                // After the drop has read where the task lands.
                cx.defer_in(window, |this, _window, cx| this.clear_task_drop(cx));
            }))
            .children(hour_rows)
            .when(date == today_date(), |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(now_y))
                        .left_0()
                        .right_0()
                        .h(px(CALENDAR_TIMEGRID_NOW_LINE_HEIGHT_PX))
                        .bg(theme::persimmon_500())
                        .child(
                            div()
                                .absolute()
                                .left(px(CALENDAR_TIMEGRID_NOW_DOT_OFFSET_PX))
                                .top(px(CALENDAR_TIMEGRID_NOW_DOT_OFFSET_PX))
                                .size(px(DESKTOP_TIMEGRID_NOW_DOT_PX))
                                .rounded(px(CALENDAR_TIMEGRID_NOW_DOT_RADIUS_PX))
                                .bg(theme::persimmon_500()),
                        ),
                )
            })
            .children(event_blocks)
            .children(self.render_task_drop_preview(date))
            .children(self.render_calendar_draft_block(date, cx))
    }

    pub(super) fn render_calendar_timegrid_event_block(
        &self,
        laid_out: DesktopLaidOutEvent,
        date: Date,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let event = laid_out.event;
        let card = self.calendar_card_for(&event, date, cx);
        let side = CalendarPopoverSide::for_date(date, self.calendar_columns());
        let event_id = event.id.clone();
        let workspace = cx.weak_entity();
        let lane_width = 1.0 / laid_out.lanes.to_f32_lossy();
        let lane_left = lane_width * laid_out.lane.to_f32_lossy();
        let accent_color = event_color(event.color.as_deref());
        let surface_color = event_timegrid_surface_color(event.color.as_deref());
        let text_color = event_timegrid_text_color(event.color.as_deref());
        let move_drag = DesktopTimegridDrag::new(&event, DesktopTimegridDragKind::Move);
        let resize_drag = DesktopTimegridDrag::new(&event, DesktopTimegridDragKind::ResizeEnd);
        let debug_key = element_key(&event.id);
        // Provider events are read only: a pointer opens their detail, and
        // there is no grab cursor, drag preview or resize edge (CAL-06).
        let read_only = event.is_read_only();
        let block_label = if read_only {
            format!("Open Google event {}, read only", event.title)
        } else {
            format!("Open event {}", event.title)
        };
        let show_time = laid_out.height_px >= CALENDAR_TIMEGRID_EVENT_TIME_MIN_PX;
        let time_range = format_time_range(event.start_at, event.end_at);

        div()
            .id(("calendar-time-event", element_key(&event.id)))
            .debug_selector(move || format!("desktop-calendar-time-event-{debug_key}"))
            .absolute()
            .top(px(laid_out.top_px))
            .left(relative(lane_left))
            .w(relative(lane_width))
            .h(px(laid_out.height_px))
            .children(card)
            .child(
                div()
                    .id(("calendar-time-event-inner", element_key(&event.id)))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(CALENDAR_TIMEGRID_EVENT_INSET_PX))
                    .right(px(CALENDAR_TIMEGRID_EVENT_INSET_PX))
                    .overflow_hidden()
                    .rounded(px(CALENDAR_TIMEGRID_EVENT_RADIUS_PX))
                    // A ring in the event's fruit, its color as a bar down
                    // the left edge, and its time under the title.
                    .border_1()
                    .border_color(accent_color.opacity(CALENDAR_TIMEGRID_EVENT_BORDER_OPACITY))
                    .bg(surface_color.opacity(CALENDAR_TIMEGRID_EVENT_BG_OPACITY))
                    .pl(px(
                        CALENDAR_TIMEGRID_EVENT_X_PADDING_PX + CALENDAR_EVENT_ACCENT_BAR_PX
                    ))
                    .pr(px(CALENDAR_TIMEGRID_EVENT_X_PADDING_PX))
                    .py(px(CALENDAR_TIMEGRID_EVENT_Y_PADDING_PX))
                    .text_size(px(CALENDAR_TIMEGRID_EVENT_TEXT_SIZE_PX))
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_color(text_color)
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(block_label)
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .when(read_only, |el| el.cursor_pointer())
                    .when(!read_only, |el| el.cursor_grab())
                    .hover(|el| {
                        el.bg(surface_color.opacity(CALENDAR_TIMEGRID_EVENT_HOVER_BG_OPACITY))
                    })
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(CALENDAR_EVENT_ACCENT_BAR_PX))
                            .bg(accent_color),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(event.title.clone()),
                    )
                    .when(show_time, |el| {
                        el.child(
                            div()
                                .text_size(px(CALENDAR_TIMEGRID_EVENT_TIME_TEXT_SIZE_PX))
                                .text_color(
                                    text_color.opacity(CALENDAR_TIMEGRID_EVENT_TIME_OPACITY),
                                )
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(time_range),
                        )
                    })
                    .when(!read_only, |el| {
                        let workspace = workspace.clone();
                        el.on_drag(
                            move_drag,
                            move |drag: &DesktopTimegridDrag, offset, _window, cx| {
                                let grab_offset_y_px = bruhs_ui::zoom::css_px(offset.y);
                                let _ = workspace.update(cx, |this, cx| {
                                    this.begin_timegrid_drag(drag, grab_offset_y_px, cx);
                                });
                                cx.stop_propagation();
                                cx.new(|_| drag.clone())
                            },
                        )
                    })
                    .map(|el| {
                        on_press_view(el, cx, move |this, window, cx| {
                            this.open_calendar_event_card(event_id.clone(), date, side, window, cx);
                        })
                    })
                    .when(!read_only, |el| {
                        el.child(
                            div()
                                .id(("calendar-time-event-resize", element_key(&event.id)))
                                .debug_selector(move || {
                                    format!("desktop-calendar-time-event-resize-{debug_key}")
                                })
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(DESKTOP_TIMEGRID_RESIZE_HANDLE_PX))
                                .cursor_ns_resize()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_drag(resize_drag, {
                                    move |drag: &DesktopTimegridDrag, _offset, _window, cx| {
                                        let _ = workspace.update(cx, |this, cx| {
                                            this.begin_timegrid_drag(drag, 0.0, cx);
                                        });
                                        cx.stop_propagation();
                                        cx.new(|_| drag.clone())
                                    }
                                })
                                .on_click(|_, _, cx| {
                                    cx.stop_propagation();
                                }),
                        )
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    }),
            )
            .into_any_element()
    }
}

pub(super) const CALENDAR_DAY_LIST_LABEL: &str = "Calendar day";
/// Record lines a month cell shows at most, counting +N more.
const CALENDAR_MONTH_CELL_LINES: usize = 3;
/// A month line's height in the cell's flow: the date, a record pill and +N
/// more each take one, their 24px targets bleeding 2px above and below.
const CALENDAR_MONTH_LINE_PX: f32 = 20.0;
const CALENDAR_MONTH_TARGET_BLEED_PX: f32 = (CALENDAR_MONTH_LINE_PX - theme::CONTROL_XS_PX) / 2.0;
/// The space between a month cell's lines (`gap_1`).
const CALENDAR_MONTH_LINE_GAP_PX: f32 = 4.0;

/// The record lines a month cell of `row_px` (CSS pixels) has room for
/// under its date, up to three. Unmeasured (0) is the full three.
pub(super) fn calendar_month_lines(row_px: f32) -> usize {
    if row_px <= 0.0 {
        return CALENDAR_MONTH_CELL_LINES;
    }
    let room = row_px - 2.0 * CALENDAR_MONTH_CELL_PADDING_PX - CALENDAR_MONTH_LINE_PX;
    let pitch = CALENDAR_MONTH_LINE_GAP_PX + CALENDAR_MONTH_LINE_PX;
    let fit = (room / pitch).floor();
    if fit <= 0.0 {
        0
    } else {
        fit.to_usize_saturating().min(CALENDAR_MONTH_CELL_LINES)
    }
}
const CALENDAR_DAY_LIST_ROW_GAP_PX: f32 = 2.0;
const CALENDAR_DAY_LIST_PADDING_PX: f32 = 8.0;
const CALENDAR_DAY_LIST_ROW_RADIUS_PX: f32 = 8.0;
const CALENDAR_DAY_LIST_DATE_TEXT_SIZE_PX: f32 = 13.0;

/// The accessible name of a day's list triggers, as on the web.
pub(super) fn calendar_day_list_label(total: usize, date: Date) -> String {
    let noun = if total == 1 { "record" } else { "records" };
    format!("Show {total} {noun} on {}", date.format("%A, %B %-d"))
}

impl Workspace {
    /// The row under the Week and Day headers for all-day events and tasks
    /// due that day, which the hour grid has no place for. It shows only
    /// while a day in view has one.
    fn render_calendar_all_day_row(
        &self,
        days: &[Date],
        events: &[DesktopCalendarEvent],
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let per_day: Vec<(Date, Vec<&DesktopCalendarEvent>, Vec<&DesktopWorkItem>)> = days
            .iter()
            .map(|date| {
                let mut all_day: Vec<&DesktopCalendarEvent> = events
                    .iter()
                    .filter(|event| event.all_day && event_overlaps_day(event, *date))
                    .collect();
                all_day.sort_by(|a, b| day_event_order(a, b));
                let due = date.format(DESKTOP_DATE_FORMAT).to_string();
                let tasks = self
                    .work_items
                    .iter()
                    .filter(|item| item.due_date.as_deref() == Some(due.as_str()))
                    .collect();
                (*date, all_day, tasks)
            })
            .collect();
        if per_day
            .iter()
            .all(|(_, events, tasks)| events.is_empty() && tasks.is_empty())
        {
            return None;
        }
        let cells = per_day.into_iter().map(|(date, events, tasks)| {
            let total = events.len() + tasks.len();
            let capacity = if total > CALENDAR_ALL_DAY_LINES {
                CALENDAR_ALL_DAY_LINES - 1
            } else {
                CALENDAR_ALL_DAY_LINES
            };
            let event_take = events.len().min(capacity);
            let task_take = capacity.saturating_sub(event_take).min(tasks.len());
            let extra = total - event_take - task_take;
            let (day_events, _) = self.calendar_day_records(date, cx);
            let day_total = day_events.len() + tasks.len();
            div()
                .flex_1()
                .min_w_0()
                .px(px(4.0))
                .py(px(3.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .border_l_1()
                .border_color(theme::longan_800().opacity(CALENDAR_TIMEGRID_COLUMN_BORDER_OPACITY))
                .children(
                    events
                        .into_iter()
                        .take(event_take)
                        .map(|event| self.render_calendar_all_day_chip(event, date, cx)),
                )
                .children(
                    tasks
                        .into_iter()
                        .take(task_take)
                        .map(|item| self.render_calendar_task_pill(item, cx)),
                )
                .when(extra > 0, |el| {
                    el.child(
                        div().flex().child(
                            self.calendar_day_list_trigger(
                                ("calendar-all-day-more", date.unix_days().cast_unsigned()),
                                format!("desktop-calendar-all-day-more-{date}"),
                                calendar_day_list_label(day_total, date),
                                date,
                                cx,
                            )
                            .text_size(px(CALENDAR_ALL_DAY_TEXT_SIZE_PX))
                            .font_family(theme::UI_SMALL_FONT_FAMILY)
                            .text_color(theme::rambutan_500())
                            .hover(|el| el.text_color(theme::rambutan_300()))
                            .child(format!("+{extra} more")),
                        ),
                    )
                })
                .into_any_element()
        });
        Some(
            div()
                .debug_selector(|| "desktop-calendar-all-day".to_string())
                .flex()
                .flex_row()
                .border_b_1()
                .border_color(theme::longan_800().opacity(CALENDAR_TIMEGRID_HEADER_BORDER_OPACITY))
                .child(
                    div()
                        .w(px(CALENDAR_TIMEGRID_AXIS_WIDTH_PX))
                        .flex_shrink_0()
                        .px(px(4.0))
                        .pt(px(5.0))
                        .text_size(px(CALENDAR_ALL_DAY_TEXT_SIZE_PX))
                        .font_family(theme::UI_SMALL_FONT_FAMILY)
                        .text_color(theme::rambutan_500())
                        .child("all day"),
                )
                .children(cells)
                .into_any_element(),
        )
    }

    /// An all-day event in the Week and Day row: a tinted bar with the
    /// event's fruit down its left edge.
    fn render_calendar_all_day_chip(
        &self,
        event: &DesktopCalendarEvent,
        date: Date,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let card = self.calendar_card_for(event, date, cx);
        let side = CalendarPopoverSide::for_date(date, self.calendar_columns());
        let event_id = event.id.clone();
        let debug_key = element_key(&event.id);
        let surface = event_timegrid_surface_color(event.color.as_deref());
        div()
            .id(("calendar-all-day-event", element_key(&event.id)))
            .debug_selector(move || format!("desktop-calendar-all-day-event-{debug_key}"))
            .relative()
            .min_w_0()
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(CALENDAR_ALL_DAY_CHIP_RADIUS_PX))
            .bg(surface.opacity(CALENDAR_ALL_DAY_CHIP_BG_OPACITY))
            .pl(px(CALENDAR_EVENT_ACCENT_BAR_PX + 5.0))
            .pr(px(5.0))
            .text_size(px(CALENDAR_ALL_DAY_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .line_height(relative(1.6))
            .text_color(event_timegrid_text_color(event.color.as_deref()))
            .tab_index(0)
            .role(Role::Button)
            .aria_label(if event.is_read_only() {
                format!("Open Google event {}, read only", event.title)
            } else {
                format!("Open event {}, all day", event.title)
            })
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .hover(|el| el.bg(surface.opacity(CALENDAR_TIMEGRID_EVENT_BG_OPACITY)))
            .map(|el| {
                on_press_view(el, cx, move |this, window, cx| {
                    this.open_calendar_event_card(event_id.clone(), date, side, window, cx);
                })
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(CALENDAR_EVENT_ACCENT_BAR_PX))
                    .bg(event_color(event.color.as_deref())),
            )
            .child(div().min_w_0().truncate().child(event.title.clone()))
            .children(card)
            .into_any_element()
    }

    /// Every event and due task of `date`, in month order: events (all-day
    /// first, then by start) and then tasks due that day.
    pub(super) fn calendar_day_records(
        &self,
        date: Date,
        cx: &Context<'_, Self>,
    ) -> (Vec<DesktopCalendarEvent>, Vec<DesktopWorkItem>) {
        let mut events: Vec<DesktopCalendarEvent> = self
            .visible_calendar_events(cx)
            .into_iter()
            .filter(|event| event_overlaps_day(event, date))
            .collect();
        events.sort_by(day_event_order);
        let due = date.format(DESKTOP_DATE_FORMAT).to_string();
        let tasks = self
            .work_items
            .iter()
            .filter(|item| item.due_date.as_deref() == Some(due.as_str()))
            .cloned()
            .collect();
        (events, tasks)
    }

    /// Web "Calendar day" dialog: focus moves into it, and closing it
    /// returns focus to the day number or +N more that opened it.
    pub(super) fn open_calendar_day_list(
        &mut self,
        date: Date,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.overlay == Some(Overlay::CalendarDay { date }) {
            return;
        }
        if !self.modal_start_focus_handle.contains_focused(window, cx) {
            self.palette_return_focus = window
                .focused(cx)
                .map(|focus| (self.active_view.clone(), focus));
        }
        self.open_overlay(Overlay::CalendarDay { date });
        self.focus_first_modal_tab_stop(window, cx);
        cx.notify();
    }

    /// The day number or +N more of a month cell: opens the day list
    /// without creating an event in the cell underneath.
    fn calendar_day_list_trigger(
        &self,
        id: (&'static str, u64),
        selector: String,
        label: String,
        date: Date,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .debug_selector(move || selector)
            .flex_shrink_0()
            // A 24px target (docs/ui-standards.md) on a 20px line: the box
            // bleeds into the cell's padding and the gaps, which stay free
            // of other targets, so rows keep a 24px pitch.
            .min_w(px(theme::CONTROL_XS_PX))
            .min_h(px(theme::CONTROL_XS_PX))
            .mx(px(-1.0))
            .my(px(CALENDAR_MONTH_TARGET_BLEED_PX))
            .flex()
            .items_center()
            .tab_index(0)
            .role(Role::Button)
            .aria_label(label)
            .rounded(px(CALENDAR_PILL_DOT_RADIUS_PX))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .map(|el| {
                on_press_view(el, cx, move |this, window, cx| {
                    this.open_calendar_day_list(date, window, cx);
                })
            })
    }

    fn calendar_day_list_row(
        id: (&'static str, u64),
        selector: String,
        label: String,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .debug_selector(move || selector)
            .w_full()
            .min_w_0()
            .min_h(px(theme::APP_CONTROL_HEIGHT_PX))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .rounded(px(CALENDAR_DAY_LIST_ROW_RADIUS_PX))
            .text_size(px(CALENDAR_PILL_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_300())
            .tab_index(0)
            .role(Role::Button)
            .aria_label(label)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
    }

    fn render_calendar_day_list_event(
        &self,
        event: &DesktopCalendarEvent,
        date: Date,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let key = element_key(&event.id);
        let read_only = event.is_read_only();
        let label = if read_only {
            format!("Open Google event {}, read only", event.title)
        } else {
            format!("Open event {}", event.title)
        };
        let time = if event.all_day {
            "All day".into()
        } else if event.start_at.date() < date {
            "Continues".into()
        } else {
            event
                .start_at
                .format(crate::clock_format::pattern())
                .to_string()
        };
        let event_id = event.id.clone();
        Self::calendar_day_list_row(
            ("calendar-day-list-event", key),
            format!("desktop-calendar-day-list-event-{key}"),
            label,
        )
        .map(|el| {
            on_press_view(el, cx, move |this, window, cx| {
                this.dismiss_overlay(|overlay| matches!(overlay, Overlay::CalendarDay { .. }));
                this.open_event_edit(event_id.clone(), window, cx);
            })
        })
        .child(
            div()
                .size(px(CALENDAR_PILL_DOT_SIZE_PX))
                .rounded(px(CALENDAR_PILL_DOT_RADIUS_PX))
                .bg(event_color(event.color.as_deref()))
                .flex_shrink_0(),
        )
        .when(read_only, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .px(px(2.0))
                    .rounded(px(CALENDAR_PILL_DOT_RADIUS_PX))
                    .bg(theme::blueberry_500().opacity(0.15))
                    .text_color(theme::blueberry_200())
                    .child("G"),
            )
        })
        .child(
            div()
                .w(px(76.0))
                .flex_shrink_0()
                .text_color(theme::rambutan_400())
                .child(time),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(event.title.clone()),
        )
        .into_any_element()
    }

    fn render_calendar_day_list_task(
        &self,
        item: &DesktopWorkItem,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let key = element_key(&item.id);
        let item_id = item.id.clone();
        Self::calendar_day_list_row(
            ("calendar-day-list-task", key),
            format!("desktop-calendar-day-list-task-{key}"),
            format!("Open task {}, due this day", item.title),
        )
        .italic()
        .tooltip(|window, cx| Tooltip::new(CALENDAR_TASK_DUE_LABEL).build(window, cx))
        .map(|el| {
            on_press_view(el, cx, move |this, window, cx| {
                this.open_calendar_task(&item_id, window, cx);
            })
        })
        .child(
            div()
                .size(px(CALENDAR_PILL_DOT_SIZE_PX))
                .rounded(px(CALENDAR_PILL_DOT_RADIUS_PX))
                .border_1()
                .border_color(theme::rambutan_300())
                .flex_shrink_0(),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(item.title.clone()),
        )
        .into_any_element()
    }

    /// The web "Calendar day" dialog: every event and due task of `date`,
    /// each opening its editor, its read-only provider detail or its task.
    pub(super) fn render_calendar_day_list(
        &self,
        date: Date,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        self.render_modal_shell(
            CALENDAR_DAY_LIST_LABEL,
            self.render_calendar_day_agenda(date, cx),
            None,
            window,
            cx,
        )
    }

    fn render_calendar_day_agenda(&self, date: Date, cx: &Context<'_, Self>) -> Div {
        let (events, tasks) = self.calendar_day_records(date, cx);
        let rows: Vec<AnyElement> = events
            .iter()
            .map(|event| self.render_calendar_day_list_event(event, date, cx))
            .chain(
                tasks
                    .iter()
                    .map(|item| self.render_calendar_day_list_task(item, cx)),
            )
            .collect();
        div()
            .debug_selector(|| "desktop-calendar-day-list".to_string())
            .p(px(CALENDAR_DAY_LIST_PADDING_PX))
            .flex()
            .flex_col()
            .gap(px(CALENDAR_DAY_LIST_ROW_GAP_PX))
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_size(px(CALENDAR_DAY_LIST_DATE_TEXT_SIZE_PX))
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_color(theme::rambutan_200())
                    .child(date.format("%A, %B %-d").to_string()),
            )
            .when(rows.is_empty(), |list| {
                list.child(
                    div()
                        .px_2()
                        .py_4()
                        .text_color(theme::rambutan_400())
                        .child("No events or tasks for this day."),
                )
            })
            .children(rows)
    }
}

#[cfg(test)]
mod timegrid_scroll_tests {
    use super::timegrid_opening_scroll_px;

    /// Web `TimeGridView`: the grid opens two hours before the current
    /// hour, at 40px an hour, and never above midnight.
    #[test]
    fn the_time_grid_opens_two_hours_before_now_like_web() {
        assert_eq!(timegrid_opening_scroll_px(0), 0.0);
        assert_eq!(timegrid_opening_scroll_px(1), 0.0);
        assert_eq!(timegrid_opening_scroll_px(7), 200.0);
        assert_eq!(timegrid_opening_scroll_px(23), 840.0);
    }
}

#[cfg(test)]
mod day_order_tests {
    use super::{at_hour, calendar_month_days, DesktopCalendarEvent};
    use bruhs_time::{Date, Span};

    fn event(id: &str, title: &str, date: Date, hour: u32, all_day: bool) -> DesktopCalendarEvent {
        DesktopCalendarEvent {
            id: id.into(),
            title: title.into(),
            start_at: at_hour(date, if all_day { 0 } else { hour }),
            end_at: if all_day {
                at_hour(date + Span::days(1), 0)
            } else {
                at_hour(date, hour) + Span::minutes(30)
            },
            all_day,
            ..Default::default()
        }
    }

    /// PM-45: like the web, a day lists all-day events first, then by start,
    /// whatever order they were saved in, and a full cell keeps the earliest.
    #[test]
    fn a_month_day_lists_events_all_day_first_then_by_start() {
        let date = Date::new(2026, 11, 16).unwrap();
        let events = vec![
            event("focus", "Focus block", date, 13, false),
            event("late", "Late review", date, 17, false),
            event("standup", "Standup", date, 9, false),
            event("holiday", "Holiday", date, 0, true),
            event("lunch", "Lunch", date, 12, false),
        ];
        let days = calendar_month_days(&events, &[], date);
        let ids: Vec<&str> = days[0]
            .events
            .iter()
            .map(|event| event.id.as_str())
            .collect();
        assert_eq!(ids, ["holiday", "standup", "lunch"]);
        assert_eq!(days[0].total_records, 5);
    }
}

#[cfg(test)]
mod header_tests {
    use super::{
        calendar_week_number, format_time_range, gutter_hour_label, gutter_label_under_now_chip,
        iso_week_number, now_chip_label, split_title_year, CalendarShortcut, DesktopCalendarMode,
    };
    use bruhs_time::Date;

    fn date(year: i32, month: u32, day: u32) -> Date {
        Date::new(year, month, day).expect("valid date")
    }

    #[test]
    fn iso_week_numbers_cross_year_edges() {
        assert_eq!(iso_week_number(date(2026, 1, 1)), 1);
        assert_eq!(iso_week_number(date(2026, 12, 8)), 50);
        // 2026 starts on a Thursday, so it has a week 53.
        assert_eq!(iso_week_number(date(2026, 12, 31)), 53);
        assert_eq!(iso_week_number(date(2027, 1, 3)), 53);
        assert_eq!(iso_week_number(date(2027, 1, 4)), 1);
        // 2024-12-30 is a Monday in 2025's first week.
        assert_eq!(iso_week_number(date(2024, 12, 30)), 1);
        // A Sunday-first week takes its Monday's number.
        assert_eq!(calendar_week_number(date(2026, 12, 6)), 50);
        assert_eq!(calendar_week_number(date(2026, 12, 12)), 50);
    }

    #[test]
    fn titles_split_off_their_year() {
        assert_eq!(
            split_title_year("December 2026"),
            ("December", Some("2026"))
        );
        assert_eq!(
            split_title_year("May 3 to 9, 2026"),
            ("May 3 to 9", Some("2026"))
        );
        assert_eq!(split_title_year("May 13, 2026"), ("May 13", Some("2026")));
        assert_eq!(split_title_year("Calendar"), ("Calendar", None));
    }

    #[test]
    fn the_gutter_and_now_chip_follow_the_device_clock() {
        let now = date(2026, 12, 9).and_hms(22, 49, 0).expect("time");
        crate::clock_format::set_for_test(true);
        assert_eq!(gutter_hour_label(0), "00:00");
        assert_eq!(gutter_hour_label(22), "22:00");
        assert_eq!(now_chip_label(now), "22:49");
        crate::clock_format::set_for_test(false);
        assert_eq!(gutter_hour_label(0), "12 AM");
        assert_eq!(gutter_hour_label(12), "12 PM");
        assert_eq!(gutter_hour_label(22), "10 PM");
        assert_eq!(now_chip_label(now), "10:49");
    }

    #[test]
    fn an_hour_label_steps_aside_only_under_the_now_chip() {
        let row = super::DESKTOP_HOUR_ROW_PX;
        // 11:02 sits on the 11 o'clock label; by 11:45 the chip has moved
        // below it.
        assert!(gutter_label_under_now_chip(11, Some(row * 11.03)));
        assert!(!gutter_label_under_now_chip(11, Some(row * 11.75)));
        assert!(!gutter_label_under_now_chip(10, Some(row * 11.03)));
        assert!(!gutter_label_under_now_chip(11, None));
    }

    #[test]
    fn time_ranges_use_the_24_hour_clock() {
        crate::clock_format::set_for_test(true);
        let start = date(2026, 12, 8).and_hms(9, 0, 0).expect("time");
        let end = date(2026, 12, 8).and_hms(10, 30, 0).expect("time");
        assert_eq!(format_time_range(start, end), "09:00 – 10:30");
    }

    #[test]
    fn every_calendar_command_has_a_shortcut() {
        assert_eq!(
            CalendarShortcut::from_command("calendar.view.week"),
            Some(CalendarShortcut::View(DesktopCalendarMode::Week))
        );
        assert_eq!(CalendarShortcut::from_command("task.new"), None);
        let calendar_rows: Vec<_> = bruhs_models::logic::keybindings::default_keybindings()
            .into_iter()
            .filter(|rule| rule.command.starts_with("calendar."))
            // Plan my day is an app-wide action (`PlanMyDay`), not a key
            // the Calendar page handles.
            .filter(|rule| rule.command != "calendar.planDay")
            .collect();
        assert_eq!(calendar_rows.len(), 7);
        for rule in calendar_rows {
            assert!(CalendarShortcut::from_command(&rule.command).is_some());
        }
    }
}
