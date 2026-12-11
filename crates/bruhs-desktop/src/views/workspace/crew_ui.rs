//! The Crew app: its sidebar lists every bruh with its face, status and
//! unread count and the rooms under them; the page with no bruh open; and
//! the New bruh dialog (the room dialog is `room_ui.rs`). Bruhs and rooms
//! never mix into the Chat app's thread sorting, folds or keyboard rows.

use super::sidebar_ui::{
    SIDEBAR_CARD_X_PADDING_PX, SIDEBAR_CONTROLS_GAP_PX, SIDEBAR_CONTROLS_X_PADDING_PX,
    SIDEBAR_ICON_BUTTON_PX, SIDEBAR_LIST_SCROLLBAR_PADDING_PX, SIDEBAR_SECTION_LABEL_INSET_PX,
};
use super::*;
use crate::views::crew_face::bruh_face;
use crate::views::reactive_automations::local_time;
use bruhs_models::crew::room::{
    new_room_block, room_rail_rows, RoomRailRow, NEW_ROOM, NO_BRUHS_YET,
};
use bruhs_models::crew::{
    rail_order, status_line, BruhState, BruhStatus, ServiceNotice, RAIL_FACE_PX,
};
use bruhs_models::reactive::ReactiveCommand;
use bruhs_ui::press::on_press_view;

const CREW_TITLE: &str = "Crew";
const CREW_PAGE_HEADING: &str = "Your crew";
const CREW_PAGE_DESCRIPTION: &str =
    "Bruhs are agents that keep working on their own. Make one, or a room for a few to share.";
const NEW_BRUH_LABEL: &str = "New bruh";
const SERVICE_INSTALL_CMD: &str = "bruhs-server service install";
/// Short enough for one line at the default sidebar width. The poll keeps
/// reading, so Retry turns to Retrying on its own while it does.
const CREW_OFFLINE_TITLE: &str = "Crew offline";
const CREW_OFFLINE_REASON: &str = "Server isn't answering.";
const CREW_REFUSED_TITLE: &str = "Crew error";
const CREW_REFUSED_REASON: &str = "Server sent an error.";
const CREW_RETRY_LABEL: &str = "Retry";
const CREW_RETRYING_LABEL: &str = "Retrying…";
/// Web `px-2 pb-2` around the rail, `px-1` inside it.
const CREW_X_PADDING_PX: f32 = SIDEBAR_CONTROLS_X_PADDING_PX;
const CREW_BOTTOM_PADDING_PX: f32 = 8.0;
const CREW_INNER_X_PADDING_PX: f32 = 4.0;
const CREW_GAP_PX: f32 = 4.0;
/// A notice card's right inset inside the rail, so its edges sit where the
/// Chat app's thread cards do, whose list keeps room for its scrollbar.
const CREW_CARD_RIGHT_INSET_PX: f32 = SIDEBAR_LIST_SCROLLBAR_PADDING_PX - CREW_X_PADDING_PX;
/// Web `space-y-0.5` between rows.
const CREW_ROW_GAP_PX: f32 = 2.0;
/// A row's transparent focus border. The web draws an outline instead, so
/// the border comes out of the row's padding.
const CREW_ROW_BORDER_PX: f32 = 1.0;
/// Web `px-2 py-1` on a row, less the focus border.
const CREW_ROW_X_PADDING_PX: f32 = 8.0 - CREW_ROW_BORDER_PX;
const CREW_ROW_Y_PADDING_PX: f32 = 4.0 - CREW_ROW_BORDER_PX;
/// Web `max-h-[40vh]` on the lists: they take at most this share of the
/// window's height, and scroll beyond it.
const CREW_RADIUS_GRAPE_PX: f32 = 8.0;
const CREW_RADIUS_SEED_PX: f32 = 4.0;
const CREW_LABEL_TEXT_PX: f32 = 12.0;
const CREW_NAME_TEXT_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
const CREW_UNREAD_X_PADDING_PX: f32 = 6.0;
const CREW_HAIRLINE_OPACITY: f32 = 0.80;
const CREW_DISABLED_OPACITY: f32 = 0.50;

/// The bruhs in rail order.
fn rail_rows(bruhs: &[BruhState]) -> Vec<BruhState> {
    let mut rows = bruhs.to_vec();
    rail_order(&mut rows);
    rows
}

/// The line under a bruh's name, with its next wake in local time.
fn row_status(state: &BruhState) -> String {
    let wake = state.next_wake_ms.map(local_time);
    status_line(state.status, wake.as_deref())
}

/// Compact wake time for the single-line sidebar row: time only when today
/// (e.g. "12:00 PM"), or short month + day + time otherwise ("Nov 5, 9:00 AM").
fn short_wake_time(at: bruhs_models::EpochMs) -> String {
    bruhs_time::Timestamp::from_millis(at.as_millis()).map_or_else(
        || at.to_string(),
        |time| {
            let date = time.to_local();
            let today = bruhs_time::Zoned::now().date();
            if date.date() == today {
                date.format(crate::clock_format::pattern()).to_string()
            } else {
                format!(
                    "{}, {}",
                    date.format("%b %-d"),
                    date.format(crate::clock_format::pattern())
                )
            }
        },
    )
}

/// Compact right-hand status badge/chip for a bruh row.
fn status_chip(status: BruhStatus, next_wake: Option<bruhs_models::EpochMs>) -> AnyElement {
    match status {
        BruhStatus::Working => div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .px_1p5()
            .py(px(2.0))
            .rounded_full()
            .bg(theme::pandan_500().opacity(0.10))
            .border_1()
            .border_color(theme::pandan_500().opacity(0.20))
            .text_size(px(11.0))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::pandan_300())
            .child(div().size(px(6.0)).rounded_full().bg(theme::pandan_400()))
            .child("Working")
            .into_any_element(),
        BruhStatus::NeedsYou => div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .px_1p5()
            .py(px(2.0))
            .rounded_full()
            .bg(theme::persimmon_500().opacity(0.15))
            .border_1()
            .border_color(theme::persimmon_500().opacity(0.25))
            .text_size(px(11.0))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::persimmon_300())
            .child(
                div()
                    .size(px(6.0))
                    .rounded_full()
                    .bg(theme::persimmon_400()),
            )
            .child("Needs you")
            .into_any_element(),
        BruhStatus::Paused => div()
            .flex_shrink_0()
            .px_1p5()
            .py(px(2.0))
            .rounded_full()
            .bg(theme::longan_800().opacity(0.8))
            .text_size(px(11.0))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_400())
            .child("Paused")
            .into_any_element(),
        BruhStatus::Off => div()
            .flex_shrink_0()
            .text_size(px(11.0))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_600())
            .child("Off")
            .into_any_element(),
        BruhStatus::Asleep => {
            let label = next_wake.map_or_else(|| "Asleep".to_string(), short_wake_time);
            div()
                .flex_shrink_0()
                .text_size(px(11.0))
                .font_family(theme::UI_SMALL_FONT_FAMILY)
                .text_color(theme::rambutan_500())
                .child(label)
                .into_any_element()
        }
    }
}

fn unread_text(unread: usize) -> String {
    if unread > 99 {
        "99+".into()
    } else {
        unread.to_string()
    }
}

/// What a row reads as: its name and line, then any unread count.
fn row_label(state: &BruhState) -> String {
    let line = format!("{} {}", state.name, row_status(state));
    if state.unread > 0 {
        format!("{line}, {} unread", state.unread)
    } else {
        line
    }
}

fn crew_text(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .text_size(px(CREW_LABEL_TEXT_PX))
        .font_family(theme::UI_SMALL_FONT_FAMILY)
        .text_color(theme::rambutan_500())
        .child(text.into())
}

impl Workspace {
    /// The rail between the sidebar controls and the thread list.
    pub(super) fn render_crew_rail(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let panel = self.reactive_automations.read(cx);
        let ready = panel.crew_ready();
        let new_title = self.new_bruh_title(cx);
        let rows = rail_rows(panel.crew());
        let any_paused = rows.iter().any(|bruh| bruh.status == BruhStatus::Paused);
        let any_awake = rows
            .iter()
            .any(|bruh| !matches!(bruh.status, BruhStatus::Paused | BruhStatus::Off));
        let header = div()
            .flex()
            .items_center()
            .gap(px(SIDEBAR_CONTROLS_GAP_PX))
            .flex_shrink_0()
            // The Crew app's own list: a heading, not a fold.
            .child(
                div()
                    .id("desktop-crew-title")
                    .debug_selector(|| "desktop-crew-title".to_string())
                    .role(Role::Heading)
                    .aria_label(CREW_TITLE)
                    .min_h(px(theme::CONTROL_PX))
                    .min_w_0()
                    .flex_1()
                    .pl(px(SIDEBAR_SECTION_LABEL_INSET_PX))
                    .py_1()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(CREW_LABEL_TEXT_PX))
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_color(theme::rambutan_500())
                    .child(div().flex_shrink_0().child(CREW_TITLE))
                    .child(
                        div()
                            .flex_1()
                            .h(px(1.0))
                            .bg(theme::longan_800().opacity(CREW_HAIRLINE_OPACITY)),
                    ),
            )
            // Stop all, as ⌘. stops the bruhs: it works on an older service too.
            .when(any_awake, |el| {
                el.child(on_press_view(
                    div()
                        .id("desktop-crew-stop-all")
                        .debug_selector(|| "desktop-crew-stop-all".to_string())
                        .role(Role::Button)
                        .aria_label("Stop all")
                        .tooltip(|window, cx| Tooltip::new("Stop all (⌘.)").build(window, cx))
                        .size(px(SIDEBAR_ICON_BUTTON_PX))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .rounded(px(CREW_RADIUS_GRAPE_PX))
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .tab_index(0)
                        .cursor_pointer()
                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                        .hover(|el| el.bg(theme::lychee_500().opacity(0.15)))
                        .child(
                            svg()
                                .path(assets::SQUARE_ICON_PATH)
                                .size(px(12.0))
                                .text_color(theme::lychee_400().opacity(0.85)),
                        ),
                    cx,
                    |this, _window, cx| this.stop_crew(cx),
                ))
            })
            .when(any_paused, |el| {
                let resume_enabled = ready && !panel.crew_busy();
                let btn = div()
                    .id("desktop-crew-resume-all")
                    .debug_selector(|| "desktop-crew-resume-all".to_string())
                    .role(Role::Button)
                    .aria_label("Resume all")
                    .tooltip(|window, cx| Tooltip::new("Resume all").build(window, cx))
                    .size(px(SIDEBAR_ICON_BUTTON_PX))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .rounded(px(CREW_RADIUS_GRAPE_PX))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .child(
                        svg()
                            .path(bruhs_ui::IconName::Play.path())
                            .size(px(12.0))
                            .text_color(theme::pandan_400().opacity(0.85)),
                    );
                el.child(if resume_enabled {
                    on_press_view(
                        btn.tab_index(0)
                            .cursor_pointer()
                            .focus_visible(|el| el.border_color(theme::persimmon_400()))
                            .hover(|el| el.bg(theme::pandan_500().opacity(0.15))),
                        cx,
                        |this, _window, cx| {
                            this.reactive_automations.update(cx, |panel, cx| {
                                panel.send_crew(ReactiveCommand::ResumeAll, cx);
                            });
                        },
                    )
                } else {
                    btn.opacity(CREW_DISABLED_OPACITY)
                })
            })
            .child(
                div()
                    .id("desktop-crew-new")
                    .debug_selector(|| "desktop-crew-new".to_string())
                    .role(Role::Button)
                    .aria_label(NEW_BRUH_LABEL)
                    .tooltip(move |window, cx| Tooltip::new(new_title).build(window, cx))
                    .size(px(SIDEBAR_ICON_BUTTON_PX))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .rounded(px(CREW_RADIUS_GRAPE_PX))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .child(
                        svg()
                            .path(assets::USER_PLUS_ICON_PATH)
                            .size(px(15.0))
                            .text_color(theme::rambutan_400()),
                    )
                    .map(|el| {
                        if ready {
                            on_press_view(
                                el.track_focus(&self.crew_new_focus)
                                    .tab_index(0)
                                    .cursor_pointer()
                                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                                    .hover(|el| el.bg(theme::fill_hover())),
                                cx,
                                |this, window, cx| this.open_create_bruh_dialog(window, cx),
                            )
                        } else {
                            el.opacity(CREW_DISABLED_OPACITY)
                        }
                    }),
            )
            .child(self.render_new_room_button(cx));
        let body = {
            let mut body = div()
                .id("desktop-crew-body")
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(CREW_GAP_PX));
            if let Some(notice) = panel.crew_notice().filter(|_| !panel.service_updating()) {
                body = body.child(self.render_crew_notice(notice, cx));
            }
            if panel.crew_protocol().is_none() {
                if let Some(error) = panel.crew_load_error() {
                    body = body.child(self.render_crew_load_error(error.to_string(), cx));
                }
            } else if rows.is_empty() {
                body = body.child(crew_text(NO_BRUHS_YET).px(px(CREW_INNER_X_PADDING_PX)));
            }
            if let Some(message) = panel.crew_error() {
                body = body.child(
                    div()
                        .id("desktop-crew-error")
                        .role(Role::Alert)
                        .mx(px(CREW_INNER_X_PADDING_PX))
                        .text_size(px(CREW_LABEL_TEXT_PX))
                        .text_color(theme::lychee_200())
                        .child(message.to_string()),
                );
            }
            let rooms = room_rail_rows(panel.rooms(), panel.crew());
            // One scroll region for both lists, rooms under the bruhs.
            body.child(
                div()
                    .id("desktop-crew-lists")
                    .debug_selector(|| "desktop-crew-lists".to_string())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.crew_scroll)
                    .flex()
                    .flex_col()
                    .gap(px(CREW_ROW_GAP_PX))
                    .child(
                        div()
                            .id("desktop-crew-list")
                            .debug_selector(|| "desktop-crew-list".to_string())
                            .role(Role::List)
                            .aria_label("Bruhs")
                            .flex()
                            .flex_col()
                            .gap(px(CREW_ROW_GAP_PX))
                            .children(
                                rows.iter().enumerate().map(|(index, bruh)| {
                                    self.render_crew_row(bruh, index == 0, cx)
                                }),
                            ),
                    )
                    // No empty list for a screen reader to announce.
                    .when(!rooms.is_empty(), |el| {
                        el.child(
                            div()
                                .id("desktop-crew-rooms")
                                .debug_selector(|| "desktop-crew-rooms".to_string())
                                .role(Role::List)
                                .aria_label("Rooms")
                                .flex()
                                .flex_col()
                                .gap(px(CREW_ROW_GAP_PX))
                                .children(rooms.iter().map(|row| self.render_room_row(row, cx))),
                        )
                    })
                    .vertical_scrollbar(&self.crew_scroll),
            )
        };
        Some(
            div()
                .id("desktop-crew-rail")
                .debug_selector(|| "desktop-crew-rail".to_string())
                .role(Role::Region)
                .aria_label(CREW_TITLE)
                .px(px(CREW_X_PADDING_PX))
                .pb(px(CREW_BOTTOM_PADDING_PX))
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(header)
                .child(body)
                .into_any_element(),
        )
    }

    /// The crew could not be read: what failed, why, and Retry, with the
    /// server's own words in the reason's tooltip. The rail keeps polling
    /// too, so the card clears on its own once the server answers.
    fn render_crew_load_error(&self, detail: String, cx: &Context<'_, Self>) -> Stateful<Div> {
        let panel = self.reactive_automations.read(cx);
        let reloading = panel.crew_reloading();
        let label = detail.clone();
        let (title, reason) = if panel.crew_load_offline() {
            (CREW_OFFLINE_TITLE, CREW_OFFLINE_REASON)
        } else {
            (CREW_REFUSED_TITLE, CREW_REFUSED_REASON)
        };
        let retry = div()
            .id("desktop-crew-retry")
            .debug_selector(|| "desktop-crew-retry".to_string())
            .role(Role::Button)
            .aria_label(if reloading {
                CREW_RETRYING_LABEL
            } else {
                "Retry loading the crew"
            })
            .min_h(px(theme::CONTROL_XS_PX))
            .px(px(6.0))
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .rounded(px(CREW_RADIUS_SEED_PX))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_size(px(11.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::blueberry_300())
            .child(
                svg()
                    .path(assets::REFRESH_ICON_PATH)
                    .size(px(12.0))
                    .flex_shrink_0()
                    .text_color(theme::blueberry_300()),
            )
            .child(if reloading {
                CREW_RETRYING_LABEL
            } else {
                CREW_RETRY_LABEL
            });
        let retry: AnyElement = if reloading {
            retry.opacity(CREW_DISABLED_OPACITY).into_any_element()
        } else {
            on_press_view(
                retry
                    .tab_index(0)
                    .cursor_pointer()
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .hover(|el| {
                        el.bg(theme::fill_hover())
                            .text_color(theme::blueberry_200())
                    }),
                cx,
                |this, _window, cx| {
                    this.reactive_automations
                        .update(cx, |panel, cx| panel.reload_crew(cx));
                },
            )
            .into_any_element()
        };
        div()
            .id("desktop-crew-load-error")
            .debug_selector(|| "desktop-crew-load-error".to_string())
            .role(Role::Alert)
            .aria_label(format!("{title}. {reason} {label}"))
            .mr(px(CREW_CARD_RIGHT_INSET_PX))
            .px(px(SIDEBAR_CARD_X_PADDING_PX))
            .py_1()
            .rounded(px(CREW_RADIUS_GRAPE_PX))
            .bg(theme::lychee_500().opacity(0.08))
            .border_1()
            .border_color(theme::lychee_500().opacity(0.22))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .text_size(px(CREW_LABEL_TEXT_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                svg()
                                    .path(assets::ALERT_TRIANGLE_ICON_PATH)
                                    .size(px(13.0))
                                    .flex_shrink_0()
                                    .text_color(theme::lychee_400()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::lychee_200())
                                    .child(title),
                            ),
                    )
                    .child(retry),
            )
            .child(
                // The server's own words sit behind the reason, for when
                // the plain sentence is not enough.
                div()
                    .id("desktop-crew-load-error-reason")
                    .debug_selector(|| "desktop-crew-load-error-reason".to_string())
                    .pl(px(13.0 + 6.0))
                    .text_size(px(11.0))
                    .text_color(theme::rambutan_400())
                    .tooltip(move |window, cx| Tooltip::new(detail.clone()).build(window, cx))
                    .child(reason),
            )
    }

    /// Compact single-line older-service strip with inline Update or Fix drawer.
    fn render_crew_notice(&self, notice: ServiceNotice, cx: &Context<'_, Self>) -> Div {
        let panel = self.reactive_automations.read(cx);
        let can_update = panel.can_update_service();
        let expanded = !can_update && self.crew_notice_expanded;
        let msg = notice.message();
        let action: AnyElement = if can_update {
            on_press_view(
                div()
                    .id("desktop-crew-update-service")
                    .debug_selector(|| "desktop-crew-update-service".to_string())
                    .role(Role::Button)
                    .aria_label("Update service")
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(CREW_RADIUS_SEED_PX))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .bg(theme::durian_500().opacity(0.20))
                    .hover(|el| el.bg(theme::durian_500().opacity(0.30)))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::durian_100())
                    .tab_index(0)
                    .cursor_pointer()
                    .child("Update"),
                cx,
                |this, _window, cx| {
                    this.reactive_automations
                        .update(cx, |panel, cx| panel.update_service(cx));
                },
            )
            .into_any_element()
        } else {
            on_press_view(
                div()
                    .id("desktop-crew-notice-toggle")
                    .role(Role::Button)
                    .aria_label("Show service update steps")
                    .aria_expanded(expanded)
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(CREW_RADIUS_SEED_PX))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .hover(|el| el.bg(theme::durian_500().opacity(0.15)))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::durian_300())
                    .tab_index(0)
                    .cursor_pointer()
                    .child("Fix")
                    .child(
                        svg()
                            .path(assets::CHEVRON_DOWN_ICON_PATH)
                            .size(px(12.0))
                            .text_color(theme::durian_300())
                            .when(expanded, |el| {
                                el.with_transformation(Transformation::rotate(Radians(
                                    std::f32::consts::PI,
                                )))
                            }),
                    ),
                cx,
                |this, _window, cx| {
                    this.crew_notice_expanded = !this.crew_notice_expanded;
                    cx.notify();
                },
            )
            .into_any_element()
        };
        div()
            .debug_selector(|| "desktop-crew-notice".to_string())
            .mr(px(CREW_CARD_RIGHT_INSET_PX))
            .px(px(SIDEBAR_CARD_X_PADDING_PX))
            .py_1()
            .rounded(px(CREW_RADIUS_GRAPE_PX))
            .bg(theme::durian_500().opacity(0.10))
            .border_1()
            .border_color(theme::durian_500().opacity(0.25))
            .flex()
            .flex_col()
            .gap_1p5()
            .text_size(px(CREW_LABEL_TEXT_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::durian_200())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .id("desktop-crew-notice-label")
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .tooltip(move |window, cx| Tooltip::new(msg).build(window, cx))
                            .child(
                                svg()
                                    .path(assets::ALERT_TRIANGLE_ICON_PATH)
                                    .size(px(13.0))
                                    .flex_shrink_0()
                                    .text_color(theme::durian_400()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("Service outdated"),
                            ),
                    )
                    .child(action),
            )
            .when(expanded, |el| {
                el.child(
                    div()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(theme::durian_500().opacity(0.20))
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .text_size(px(11.0))
                        .text_color(theme::rambutan_300())
                        .child(msg)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .px_2()
                                .py_1()
                                .rounded(px(CREW_RADIUS_SEED_PX))
                                .bg(theme::longan_950().opacity(0.70))
                                .border_1()
                                .border_color(theme::longan_800())
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .truncate()
                                        .font_family(theme::CODE_FONT_FAMILY)
                                        .text_size(px(11.0))
                                        .text_color(theme::rambutan_200())
                                        .child(SERVICE_INSTALL_CMD),
                                )
                                .child(on_press_view(
                                    div()
                                        .id("desktop-crew-copy-service-cmd")
                                        .role(Role::Button)
                                        .aria_label("Copy command")
                                        .tooltip(|window, cx| {
                                            Tooltip::new("Copy command").build(window, cx)
                                        })
                                        .size(px(20.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .rounded(px(CREW_RADIUS_SEED_PX))
                                        .border_1()
                                        .border_color(gpui::transparent_black())
                                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                                        .hover(|el| el.bg(theme::fill_hover()))
                                        .tab_index(0)
                                        .cursor_pointer()
                                        .child(
                                            svg()
                                                .path(assets::COPY_ICON_PATH)
                                                .size(px(12.0))
                                                .text_color(theme::rambutan_400()),
                                        ),
                                    cx,
                                    |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            SERVICE_INSTALL_CMD.to_string(),
                                        ));
                                    },
                                )),
                        ),
                )
            })
            .when_some(panel.service_update_error(), |el, error| {
                el.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme::lychee_200())
                        .child(error.to_string()),
                )
            })
    }

    fn render_crew_row(&self, bruh: &BruhState, first: bool, cx: &Context<'_, Self>) -> AnyElement {
        let agent_id = bruh.agent_id.clone();
        let current = matches!(
            &self.active_view,
            AppView::Bruh { agent_id: open } if *open == agent_id
        );
        let selector = format!("desktop-crew-row-{agent_id}");
        let tooltip_label = format!("{} — {}", bruh.name, row_status(bruh));
        on_press_view(
            div()
                // Keyed by the bruh, so focus stays on it when the rail
                // re-sorts.
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .role(Role::Button)
                .aria_label(row_label(bruh))
                .tooltip(move |window, cx| Tooltip::new(tooltip_label.clone()).build(window, cx))
                .when(first, |el| el.track_focus(&self.crew_row_focus))
                .tab_index(0)
                .w_full()
                .min_h(px(theme::CONTROL_PX))
                .min_w_0()
                .px(px(CREW_ROW_X_PADDING_PX))
                .py(px(CREW_ROW_Y_PADDING_PX))
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .rounded(px(CREW_RADIUS_GRAPE_PX))
                .border(px(CREW_ROW_BORDER_PX))
                .border_color(gpui::transparent_black())
                .focus_visible(|el| el.border_color(theme::persimmon_400()))
                .map(|el| {
                    if current {
                        el.bg(theme::selection())
                    } else {
                        el.hover(|el| el.bg(theme::fill_hover()))
                    }
                })
                .child(bruh_face(
                    SharedString::from(format!("crew-{agent_id}")),
                    RAIL_FACE_PX,
                    bruh.look.clone(),
                    bruh.status,
                    cx,
                ))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .text_size(px(CREW_NAME_TEXT_PX))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::rambutan_100())
                        .child(bruh.name.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(status_chip(bruh.status, bruh.next_wake_ms))
                        .when(bruh.unread > 0, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(CREW_UNREAD_X_PADDING_PX))
                                    .rounded_full()
                                    .bg(theme::blueberry_400())
                                    .text_size(px(CREW_LABEL_TEXT_PX))
                                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                                    .text_color(theme::longan_950())
                                    .child(unread_text(bruh.unread)),
                            )
                        }),
                ),
            cx,
            move |this, window, cx| {
                this.activate_sidebar_view(
                    AppView::Bruh {
                        agent_id: agent_id.clone(),
                    },
                    window,
                    cx,
                );
            },
        )
        .into_any_element()
    }

    /// Why New room is off, or `None` when it works: read from the serving
    /// service, whose frames bring the crew and its version together.
    /// New bruh's tooltip: why it is off, as the web's title says, or its
    /// name.
    pub(super) fn new_bruh_title(&self, cx: &App) -> &'static str {
        self.reactive_automations
            .read(cx)
            .crew_reason()
            .unwrap_or(NEW_BRUH_LABEL)
    }

    pub(super) fn new_room_block(&self, cx: &App) -> Option<&'static str> {
        let panel = self.reactive_automations.read(cx);
        new_room_block(panel.crew_protocol(), panel.crew().len())
    }

    /// The rail's New room, beside New bruh, titled with why it is off.
    fn render_new_room_button(&self, cx: &Context<'_, Self>) -> Stateful<Div> {
        let block = self.new_room_block(cx);
        let title = block.unwrap_or(NEW_ROOM);
        div()
            .id("desktop-crew-new-room")
            .debug_selector(|| "desktop-crew-new-room".to_string())
            .role(Role::Button)
            .aria_label(NEW_ROOM)
            .size(px(SIDEBAR_ICON_BUTTON_PX))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .rounded(px(CREW_RADIUS_GRAPE_PX))
            .border_1()
            .border_color(gpui::transparent_black())
            .tooltip(move |window, cx| Tooltip::new(title).build(window, cx))
            .child(
                svg()
                    .path(assets::PLUS_ICON_PATH)
                    .size(px(theme::ICON_PX))
                    .text_color(theme::rambutan_400()),
            )
            .map(|el| {
                if block.is_none() {
                    on_press_view(
                        el.tab_index(0)
                            .cursor_pointer()
                            .focus_visible(|el| el.border_color(theme::persimmon_400()))
                            .hover(|el| el.bg(theme::fill_hover())),
                        cx,
                        |this, window, cx| this.open_room_dialog(None, window, cx),
                    )
                } else {
                    el.opacity(CREW_DISABLED_OPACITY)
                }
            })
    }

    /// One room's row: the room icon in a face's width, its name and who is
    /// working or who is in it.
    fn render_room_row(&self, row: &RoomRailRow, cx: &Context<'_, Self>) -> AnyElement {
        let room_id = row.id.clone();
        let current = matches!(
            &self.active_view,
            AppView::Room { room_id: open } if *open == room_id
        );
        let selector = format!("desktop-crew-room-{room_id}");
        let icon_selector = format!("desktop-crew-room-icon-{room_id}");
        on_press_view(
            div()
                // Keyed by the room, so focus stays on it when the rail re-sorts.
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .role(Role::Button)
                .aria_label(format!("{} {}", row.name, row.line))
                .tab_index(0)
                .w_full()
                .min_h(px(theme::CONTROL_PX))
                .min_w_0()
                .px(px(CREW_ROW_X_PADDING_PX))
                .py(px(CREW_ROW_Y_PADDING_PX))
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .rounded(px(CREW_RADIUS_GRAPE_PX))
                .border(px(CREW_ROW_BORDER_PX))
                .border_color(gpui::transparent_black())
                .focus_visible(|el| el.border_color(theme::persimmon_400()))
                .map(|el| {
                    if current {
                        el.bg(theme::selection())
                    } else {
                        el.hover(|el| el.bg(theme::fill_hover()))
                    }
                })
                .child(
                    // As wide as a bruh's face, so room and bruh names line up.
                    div()
                        .debug_selector(move || icon_selector)
                        .size(px(RAIL_FACE_PX))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path(assets::USERS_ICON_PATH)
                                .size(px(15.0))
                                .text_color(theme::rambutan_400()),
                        ),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .text_size(px(CREW_NAME_TEXT_PX))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::rambutan_100())
                        .child(row.name.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .max_w(px(92.0))
                        .truncate()
                        .text_size(px(11.0))
                        .font_family(theme::UI_SMALL_FONT_FAMILY)
                        .text_color(theme::rambutan_500())
                        .child(row.line.clone()),
                ),
            cx,
            move |this, window, cx| {
                this.activate_sidebar_view(
                    AppView::Room {
                        room_id: room_id.clone(),
                    },
                    window,
                    cx,
                );
            },
        )
        .into_any_element()
    }

    /// ⌘⇧B: switch to the Crew app and focus its first bruh, or the
    /// New bruh button when there is none.
    pub(super) fn focus_crew(
        &mut self,
        _: &FocusCrew,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.sidebar_mode() == super::sidebar_ui::SidebarMode::Crew {
            self.focus_crew_target(window, cx);
            return;
        }
        self.open_crew_app(window, cx);
        // The rows draw next frame; focus them once they have.
        cx.defer_in(window, |this, window, cx| {
            this.focus_crew_target(window, cx)
        });
    }

    fn focus_crew_target(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.reactive_automations.read(cx).crew().is_empty() {
            self.crew_new_focus.focus(window, cx);
        } else {
            self.crew_row_focus.focus(window, cx);
        }
    }

    /// ⌘.: stop the thread on screen as its Interrupt does, then every bruh.
    pub(super) fn stop_all(
        &mut self,
        _: &StopAll,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) {
            chat.update(cx, |chat, cx| chat.stop_streaming(cx));
        }
        self.stop_crew(cx);
    }

    /// Stop every bruh, then say how it went.
    fn stop_crew(&mut self, cx: &mut Context<'_, Self>) {
        let stopping = self
            .reactive_automations
            .update(cx, |panel, cx| panel.stop_all_crew(cx));
        // The notice waits for the sends, so it never claims a failed stop.
        let hub = self.meetings_hub.clone();
        cx.spawn(async move |_, cx| {
            let outcome = stopping.await;
            hub.update(cx, |hub, cx| match outcome {
                Ok(message) => hub.show_notice(message, false, cx),
                Err(error) => hub.show_notice(error, true, cx),
            });
        })
        .detach();
    }

    /// The Crew app: the first bruh's page, or the page that makes one when
    /// there is none yet.
    pub(super) fn open_crew_app(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let first = rail_rows(self.reactive_automations.read(cx).crew())
            .into_iter()
            .next();
        match first {
            Some(bruh) => self.activate_sidebar_view(
                AppView::Bruh {
                    agent_id: bruh.agent_id,
                },
                window,
                cx,
            ),
            None => {
                self.active_view = AppView::Crew;
                self.compact_sidebar_open = false;
                self.close_transient_surfaces();
                self.persist_and_notify(cx);
            }
        }
    }

    /// The Crew app with no bruh or room open: what the crew is, and the two
    /// ways to start one.
    pub(super) fn render_crew_page(&self, cx: &Context<'_, Self>) -> Div {
        let ready = self.reactive_automations.read(cx).crew_ready();
        let new_room_block = self.new_room_block(cx);
        let action = |id: &'static str, label: &'static str, enabled: bool| {
            crate::views::web_button::web_button(
                id,
                crate::views::web_button::WebButtonVariant::Outline,
                crate::views::web_button::WebButtonSize::Default,
                crate::views::web_button::ButtonState::disabled_if(!enabled),
            )
            .debug_selector(move || id.to_string())
            .aria_label(label)
            .child(label)
        };
        div()
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.in_top_bar(crate::views::page_header::page_header(CREW_TITLE, None)))
            .child(
                div()
                    .id("desktop-crew-page")
                    .debug_selector(|| "desktop-crew-page".to_string())
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        bruhs_ui::empty_state::EmptyState::new()
                            .child(bruhs_ui::empty_state::empty_state_heading(
                                CREW_PAGE_HEADING,
                            ))
                            .child(bruhs_ui::empty_state::empty_state_description(
                                CREW_PAGE_DESCRIPTION,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(on_press_view(
                                        action("desktop-crew-page-new-bruh", NEW_BRUH_LABEL, ready),
                                        cx,
                                        |this, window, cx| this.open_create_bruh_dialog(window, cx),
                                    ))
                                    .child(on_press_view(
                                        action(
                                            "desktop-crew-page-new-room",
                                            "New room",
                                            new_room_block.is_none(),
                                        ),
                                        cx,
                                        |this, window, cx| this.open_room_dialog(None, window, cx),
                                    )),
                            ),
                    ),
            )
    }

    /// The rail's New bruh: a blank dialog, once the service speaks crew.
    pub(super) fn open_create_bruh_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.reactive_automations.read(cx).crew_ready() {
            return;
        }
        let roles = self.roles.resolved("");
        self.reactive_automations
            .update(cx, |panel, cx| panel.open_create_bruh(roles, window, cx));
        self.open_overlay(Overlay::CreateBruh);
        self.focus_first_modal_tab_stop(window, cx);
        cx.notify();
    }

    /// Move in's **Make this bruh** (or By prompt's **Make a bruh** with an
    /// answer): the New bruh dialog on the import's name and job, its
    /// memory waiting to be proposed once the bruh exists (F28). Opening it
    /// closes Move in.
    pub(super) fn open_create_bruh_from_import_dialog(
        &mut self,
        prefill: bruhs_models::imports::ImportPrefill,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.reactive_automations.read(cx).crew_ready() {
            return;
        }
        let roles = self.roles.resolved("");
        self.reactive_automations.update(cx, |panel, cx| {
            panel.open_create_bruh_from_import(roles, prefill, window, cx);
        });
        self.open_overlay(Overlay::CreateBruh);
        self.focus_first_modal_tab_stop(window, cx);
        cx.notify();
    }

    /// The New bruh dialog: the panel's fields in the shared modal shell.
    pub(super) fn render_create_bruh(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let (fields, disabled) = self.reactive_automations.update(cx, |panel, cx| {
            (panel.render_create_bruh(cx), panel.create_bruh_disabled())
        });
        let cancel = on_press_view(
            web_button(
                "desktop-create-bruh-cancel",
                WebButtonVariant::Ghost,
                WebButtonSize::Small,
                ButtonState::Enabled,
            )
            .debug_selector(|| "desktop-create-bruh-cancel".to_string())
            .aria_label("Cancel")
            .role(Role::Button)
            .tab_index(0)
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .child("Cancel"),
            cx,
            |this, _window, cx| {
                this.close_transient_surfaces();
                cx.notify();
            },
        );
        let create = web_button(
            "desktop-create-bruh-submit",
            WebButtonVariant::Primary,
            WebButtonSize::Small,
            ButtonState::disabled_if(disabled),
        )
        .debug_selector(|| "desktop-create-bruh-submit".to_string())
        .aria_label("Create")
        .role(Role::Button)
        .child("Create");
        let create = if disabled {
            create
        } else {
            on_press_view(
                create
                    .tab_index(0)
                    .focus_visible(|el| el.border_color(theme::persimmon_400())),
                cx,
                |this, _window, cx| {
                    this.reactive_automations
                        .update(cx, |panel, cx| panel.submit_create_bruh(cx));
                },
            )
        };
        let footer = div()
            .pt_3()
            .flex()
            .justify_end()
            .gap_2()
            .child(cancel)
            .child(create);
        self.render_modal_shell_sized(
            NEW_BRUH_LABEL,
            fields.unwrap_or_else(div),
            Some(footer),
            DESKTOP_DIALOG_2XL_WIDTH_PX,
            window,
            cx,
        )
    }

    /// A dialog closed by Escape, the backdrop or another surface forgets its
    /// bruh, so a late answer never opens it.
    pub(super) fn sync_create_bruh(&mut self, cx: &mut Context<'_, Self>) {
        if !matches!(self.overlay, Some(Overlay::CreateBruh))
            && self.reactive_automations.read(cx).create_bruh_open()
        {
            self.reactive_automations
                .update(cx, |panel, cx| panel.close_create_bruh(cx));
        }
    }

    /// The service made the dialog's bruh: open its page.
    pub(super) fn open_created_bruh(
        &mut self,
        agent_id: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.activate_sidebar_view(AppView::Bruh { agent_id }, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{performance_tests::fixture as chat_fixture, Workspace};
    use super::{rail_rows, row_status, unread_text};
    use bruhs_models::crew::room::{
        Room, RoomState, ADD_A_BRUH_FIRST, DELETE_ROOM_CONFIRM, NEW_ROOM,
    };
    use bruhs_models::crew::{
        BruhAccess, BruhLook, BruhState, BruhStatus, ServiceNotice, CREW_PROTOCOL, RAIL_FACE_PX,
    };
    use bruhs_models::reactive::{ReactiveCommand, ReactiveSnapshot};
    use bruhs_models::EpochMs;
    use gpui::{Entity, VisualTestContext};

    fn bruh(name: &str, status: BruhStatus) -> BruhState {
        BruhState {
            agent_id: format!("id-{name}"),
            name: name.into(),
            look: BruhLook::default(),
            access: BruhAccess::default(),
            effort: None,
            status,
            next_wake_ms: None,
            unread: 0,
            computer: false,
            vault: Vec::new(),
            apps: Vec::new(),
            mail: Vec::new(),
        }
    }

    fn show(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
        states: Vec<BruhState>,
        protocol: u32,
    ) {
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.reactive_automations.update(cx, |panel, cx| {
                panel.show_crew_for_test(states, protocol, cx);
            });
            cx.notify();
        });
        cx.run_until_parked();
    }

    /// A workspace on the Crew app, whose sidebar lists the crew.
    fn fixture(cx: &mut gpui::TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = chat_fixture(cx);
        workspace.update(cx, |workspace, cx| {
            workspace.active_view = bruhs_models::AppView::Crew;
            cx.notify();
        });
        cx.run_until_parked();
        (workspace, cx)
    }

    fn leak(text: String) -> &'static str {
        Box::leak(text.into_boxed_str())
    }

    #[gpui::test]
    fn crew_rows_are_as_tall_as_the_web_rows(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show(
            &workspace,
            cx,
            vec![bruh("amy", BruhStatus::Asleep)],
            CREW_PROTOCOL,
        );
        let row = cx.debug_bounds("desktop-crew-row-id-amy").expect("amy");
        // Web: single-line compact control row (`min-h-control` = 32px) with
        // face, name, and right-aligned status chip.
        let web = crate::theme::CONTROL_PX;
        assert!(
            (f32::from(row.size.height) - web).abs() < 0.5,
            "row {:?}, web {web}",
            row.size.height
        );
    }

    #[gpui::test]
    fn the_crew_and_the_threads_each_have_their_own_app(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.new_thread_in_project("proj".into(), "/tmp/bruhs-crew".into(), window, cx);
        });
        show(
            &workspace,
            cx,
            vec![
                bruh("amy", BruhStatus::Asleep),
                bruh("zed", BruhStatus::NeedsYou),
            ],
            CREW_PROTOCOL,
        );
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.activate_sidebar_view(bruhs_models::AppView::Crew, window, cx);
        });
        cx.run_until_parked();
        let rail = cx.debug_bounds("desktop-crew-rail").expect("the crew rail");
        assert!(
            cx.debug_bounds("desktop-sidebar-threads").is_none(),
            "the Crew app shows no threads"
        );
        // New bruh and New room sit where Chat's folder and new-thread
        // buttons do, under the command palette button.
        let palette = cx
            .debug_bounds("desktop-sidebar-command-palette")
            .expect("the palette button");
        let new_room = cx.debug_bounds("desktop-crew-new-room").expect("New room");
        assert_eq!(new_room.center().x, palette.center().x);
        let zed = cx.debug_bounds("desktop-crew-row-id-zed").expect("zed");
        let amy = cx.debug_bounds("desktop-crew-row-id-amy").expect("amy");
        assert!(zed.top() < amy.top(), "whoever needs you comes first");
        assert!(rail.contains(&zed.center()) && rail.contains(&amy.center()));
        // A row is a control: at least 32px tall, with a 20px face.
        assert!(zed.size.height >= gpui::px(crate::theme::CONTROL_PX));
        let face = cx
            .debug_bounds("desktop-bruh-face-crew-id-zed")
            .expect("zed's face");
        assert_eq!(face.size.width, gpui::px(20.0));
        // Clicking a row opens the bruh.
        cx.simulate_click(amy.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert_eq!(
                workspace.active_view,
                bruhs_models::AppView::Bruh {
                    agent_id: "id-amy".into()
                }
            );
            assert_eq!(
                workspace.reactive_automations.read(cx).bruh_page_agent(),
                Some("id-amy")
            );
        });
        assert!(
            cx.debug_bounds("desktop-bruh-page").is_some(),
            "its page shows"
        );
        // Chat shows its threads and no crew.
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.activate_sidebar_view(bruhs_models::AppView::Chat, window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-sidebar-threads").is_some());
        assert!(cx.debug_bounds("desktop-crew-rail").is_none());
        // Leaving the bruh closes its page; Automations draws the panel again.
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.activate_sidebar_view(bruhs_models::AppView::Automations, window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-bruh-page").is_none());
        workspace.update(cx, |workspace, cx| {
            assert_eq!(
                workspace.reactive_automations.read(cx).bruh_page_agent(),
                None
            );
        });
    }

    #[gpui::test]
    fn crew_faces_sweep_only_with_motion(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show(
            &workspace,
            cx,
            vec![bruh("bo", BruhStatus::Working)],
            CREW_PROTOCOL,
        );
        let face = leak("desktop-bruh-face-crew-id-bo".to_string());
        let sweep = leak("desktop-bruh-face-sweep-crew-id-bo".to_string());
        for reduced in [false, true] {
            cx.update(|_, cx| crate::motion::set_reduced_motion(reduced, cx));
            workspace.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            assert!(cx.debug_bounds(face).is_some(), "the face shows");
            assert_eq!(
                cx.debug_bounds(sweep).is_some(),
                !reduced,
                "reduced: {reduced}"
            );
        }
    }

    #[gpui::test]
    fn a_failed_crew_load_says_why_and_retries(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = chat_fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let thread = workspace.update_in(cx, |workspace, window, cx| {
            workspace.new_thread_in_project("proj".into(), "/tmp/bruhs-crew".into(), window, cx);
            workspace.active_thread_id.clone().expect("the new thread")
        });
        cx.run_until_parked();
        let thread_row = cx
            .debug_bounds(leak(format!(
                "desktop-thread-row-{}",
                super::super::element_key(&thread)
            )))
            .expect("the thread row");
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.activate_sidebar_view(bruhs_models::AppView::Crew, window, cx);
        });
        cx.run_until_parked();
        let fail = |cx: &mut VisualTestContext, offline: bool| {
            workspace.update_in(cx, |workspace, _, cx| {
                workspace.reactive_automations.update(cx, |panel, cx| {
                    panel.fail_crew_load_for_test("snapshot → 500", offline, cx);
                });
                cx.notify();
            });
            cx.run_until_parked();
        };
        fail(cx, true);
        let card = cx
            .debug_bounds("desktop-crew-load-error")
            .expect("the load error card");
        let retry = cx.debug_bounds("desktop-crew-retry").expect("retry");
        assert!(card.contains(&retry.center()), "Retry sits in the card");
        let reason = cx
            .debug_bounds("desktop-crew-load-error-reason")
            .expect("the reason");
        assert!(
            reason.top() >= retry.top(),
            "the reason sits under the title row"
        );
        assert!(retry.size.height >= gpui::px(crate::theme::CONTROL_XS_PX));
        // The card's edges sit where Chat's thread cards do, so switching
        // apps keeps them still.
        assert_eq!(
            card.left(),
            thread_row.left(),
            "card {card:?}, thread {thread_row:?}"
        );
        assert_eq!(
            card.right(),
            thread_row.right(),
            "card {card:?}, thread {thread_row:?}"
        );
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.reactive_automations.read(cx).crew_load_offline());
        });
        fail(cx, false);
        workspace.update(cx, |workspace, cx| {
            assert!(!workspace.reactive_automations.read(cx).crew_load_offline());
        });
        // Retry reads again; tests never reach a server, so the card stays.
        cx.simulate_click(retry.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-crew-load-error").is_some());
        // Once the crew loads, the card goes.
        show(&workspace, cx, Vec::new(), CREW_PROTOCOL);
        assert!(cx.debug_bounds("desktop-crew-load-error").is_none());
    }

    #[gpui::test]
    fn an_older_service_shows_a_notice(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show(&workspace, cx, Vec::new(), CREW_PROTOCOL);
        assert!(cx.debug_bounds("desktop-crew-notice").is_none());
        show(&workspace, cx, Vec::new(), 0);
        assert!(cx.debug_bounds("desktop-crew-notice").is_some());
        // New bruh needs the newer service.
        let new = cx.debug_bounds("desktop-crew-new").expect("new bruh");
        cx.simulate_click(new.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        workspace.update(cx, |workspace, _| assert!(workspace.overlay.is_none()));
        // Like the web title, New bruh says why it is off.
        workspace.update(cx, |workspace, cx| {
            assert_eq!(
                workspace.new_bruh_title(cx),
                ServiceNotice::ServingOld.message()
            );
        });
        show(&workspace, cx, Vec::new(), CREW_PROTOCOL);
        workspace.update(cx, |workspace, cx| {
            assert_eq!(workspace.new_bruh_title(cx), super::NEW_BRUH_LABEL);
        });
    }

    #[gpui::test]
    fn resume_all_sends_one_command(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show(
            &workspace,
            cx,
            vec![bruh("cy", BruhStatus::Paused)],
            CREW_PROTOCOL,
        );
        let resume = cx
            .debug_bounds("desktop-crew-resume-all")
            .expect("resume all");
        cx.simulate_click(resume.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            assert_eq!(
                workspace.reactive_automations.read(cx).sent_for_test(),
                [ReactiveCommand::ResumeAll]
            );
        });
    }

    fn queued_run(id: &str) -> bruhs_models::reactive::ReactiveRun {
        serde_json::from_value(serde_json::json!({
            "id": id, "agent_id": "id-amy", "source_id": null, "subscription_id": null,
            "event_id": null, "status": "queued", "prompt": id, "thread_id": "t",
            "session_id": null, "created_at": 1, "updated_at": 1,
            "not_before": 1, "result": null, "error": null,
        }))
        .unwrap()
    }

    fn show_runs(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
        protocol: u32,
        runs: Vec<bruhs_models::reactive::ReactiveRun>,
    ) {
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.reactive_automations.update(cx, |panel, cx| {
                panel.show_snapshot_for_test(
                    bruhs_models::reactive::ReactiveSnapshot {
                        protocol,
                        runs,
                        ..Default::default()
                    },
                    cx,
                );
            });
        });
        cx.run_until_parked();
    }

    fn sent(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<ReactiveCommand> {
        workspace.update(cx, |workspace, cx| {
            workspace
                .reactive_automations
                .read(cx)
                .sent_for_test()
                .to_vec()
        })
    }

    fn dispatch(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
        action: Box<dyn gpui::Action>,
    ) {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.workspace_focus_handle.focus(window, cx);
            window.dispatch_action(action, cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn stop_all_stops_the_streaming_thread_and_every_bruh(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.new_thread_in_project("proj".into(), "/tmp/bruhs-crew".into(), window, cx);
            let chat = workspace.active_thread().unwrap().chat.clone();
            chat.update(cx, |chat, _| chat.is_streaming = true);
        });
        show_runs(&workspace, cx, CREW_PROTOCOL, vec![queued_run("q")]);
        dispatch(&workspace, cx, Box::new(super::StopAll));
        workspace.update(cx, |workspace, cx| {
            let chat = workspace.active_thread().unwrap().chat.read(cx);
            assert!(!chat.is_streaming, "the thread on screen stopped");
        });
        assert_eq!(sent(&workspace, cx), [ReactiveCommand::StopAll]);
        workspace.update(cx, |workspace, cx| {
            let notice = workspace.meetings_hub.read(cx).notice.as_ref();
            assert_eq!(
                notice.map(|n| n.message.as_str()),
                Some("Stopped all bruhs.")
            );
        });
    }

    /// ⌘. never waits behind a command in flight, and says when it failed.
    #[gpui::test]
    fn stop_all_skips_the_queue_and_reports_a_failure(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show_runs(&workspace, cx, CREW_PROTOCOL, vec![queued_run("q")]);
        workspace.update(cx, |workspace, cx| {
            workspace.reactive_automations.update(cx, |panel, _| {
                panel.set_busy_for_test(true);
                panel.fail_stops_for_test("offline");
            });
        });
        dispatch(&workspace, cx, Box::new(super::StopAll));
        assert_eq!(sent(&workspace, cx), [ReactiveCommand::StopAll]);
        workspace.update(cx, |workspace, cx| {
            let notice = workspace.meetings_hub.read(cx).notice.as_ref();
            assert_eq!(
                notice.map(|n| n.message.as_str()),
                Some("Couldn't stop every bruh: offline")
            );
        });
    }

    /// The rail's Stop all stops the bruhs without touching the chat on screen.
    #[gpui::test]
    fn the_rail_stop_all_stops_every_bruh(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show(
            &workspace,
            cx,
            vec![bruh("amy", BruhStatus::Working)],
            CREW_PROTOCOL,
        );
        assert!(cx.debug_bounds("desktop-crew-resume-all").is_none());
        let stop = cx.debug_bounds("desktop-crew-stop-all").expect("stop all");
        cx.simulate_click(stop.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(sent(&workspace, cx), [ReactiveCommand::StopAll]);
        workspace.update(cx, |workspace, cx| {
            let notice = workspace.meetings_hub.read(cx).notice.as_ref();
            assert_eq!(
                notice.map(|n| n.message.as_str()),
                Some("Stopped all bruhs.")
            );
        });
    }

    /// With no answer from the service yet, ⌘. sends nothing and says so.
    #[gpui::test]
    fn stop_all_before_the_service_answers_reports_a_failure(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        dispatch(&workspace, cx, Box::new(super::StopAll));
        assert_eq!(sent(&workspace, cx), Vec::<ReactiveCommand>::new());
        workspace.update(cx, |workspace, cx| {
            let notice = workspace.meetings_hub.read(cx).notice.as_ref();
            assert_eq!(
                notice.map(|n| n.message.as_str()),
                Some("Couldn't stop every bruh: the background service hasn't answered yet")
            );
        });
    }

    #[gpui::test]
    fn stop_all_cancels_each_live_run_on_an_old_service(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show_runs(&workspace, cx, 0, vec![queued_run("q")]);
        dispatch(&workspace, cx, Box::new(super::StopAll));
        assert_eq!(
            sent(&workspace, cx),
            [ReactiveCommand::CancelRun { id: "q".into() }]
        );
    }

    #[gpui::test]
    fn cmd_shift_b_focuses_the_first_crew_row(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = chat_fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show(
            &workspace,
            cx,
            vec![
                bruh("amy", BruhStatus::Asleep),
                bruh("zed", BruhStatus::NeedsYou),
            ],
            CREW_PROTOCOL,
        );
        // Chat's sidebar has no crew: the shortcut switches to the Crew app.
        assert!(cx.debug_bounds("desktop-crew-row-id-zed").is_none());
        dispatch(&workspace, cx, Box::new(super::FocusCrew));
        cx.run_until_parked();
        workspace.update_in(cx, |workspace, window, _| {
            assert_eq!(
                workspace.sidebar_mode(),
                super::super::sidebar_ui::SidebarMode::Crew
            );
            assert!(
                workspace.crew_row_focus.is_focused(window),
                "the first row (whoever needs you) has focus"
            );
        });
        assert!(cx.debug_bounds("desktop-crew-row-id-zed").is_some());
    }

    #[gpui::test]
    fn cmd_shift_b_with_no_bruhs_focuses_the_new_button(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = chat_fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show(&workspace, cx, Vec::new(), CREW_PROTOCOL);
        dispatch(&workspace, cx, Box::new(super::FocusCrew));
        cx.run_until_parked();
        workspace.update_in(cx, |workspace, window, _| {
            assert_eq!(workspace.active_view, bruhs_models::AppView::Crew);
            assert!(workspace.crew_new_focus.is_focused(window));
        });
        assert!(
            cx.debug_bounds("desktop-crew-page").is_some(),
            "with no bruh to open, the Crew page offers to make one"
        );
    }

    #[gpui::test]
    fn new_bruh_opens_the_dialog(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show(
            &workspace,
            cx,
            vec![bruh("dee", BruhStatus::Asleep)],
            CREW_PROTOCOL,
        );
        assert!(cx.debug_bounds("desktop-crew-row-id-dee").is_some());
        assert!(
            cx.debug_bounds("desktop-crew-toggle").is_none(),
            "the Crew app's list does not fold"
        );
        let new = cx.debug_bounds("desktop-crew-new").expect("new bruh");
        cx.simulate_click(new.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-create-bruh").is_some());
        assert!(cx.debug_bounds("desktop-bruh-face-editor").is_some());
        // Web `max-w-2xl`.
        let dialog = cx.debug_bounds("desktop-modal-dialog").expect("dialog");
        assert_eq!(dialog.size.width, gpui::px(672.0));
        // Cancel closes it, and the panel forgets its bruh.
        let cancel = cx
            .debug_bounds("desktop-create-bruh-cancel")
            .expect("cancel");
        cx.simulate_click(cancel.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-create-bruh").is_none());
        workspace.update(cx, |workspace, cx| {
            assert!(!workspace.reactive_automations.read(cx).create_bruh_open());
        });
    }

    fn named(id: &str, name: &str) -> BruhState {
        BruhState {
            agent_id: id.into(),
            ..bruh(name, BruhStatus::Asleep)
        }
    }

    /// A room whose id is its name, so its rail selector reads as its name.
    fn room(name: &str, members: &[&str]) -> RoomState {
        RoomState {
            room: Room {
                id: name.into(),
                name: name.into(),
                members: members.iter().map(|id| (*id).to_string()).collect(),
                lead: None,
            },
            last_seq: 0,
            working: Vec::new(),
        }
    }

    fn snapshot(protocol: u32, bruhs: Vec<BruhState>, rooms: Vec<RoomState>) -> ReactiveSnapshot {
        ReactiveSnapshot {
            protocol,
            bruhs,
            rooms,
            ..Default::default()
        }
    }

    fn show_rooms(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
        bruhs: Vec<BruhState>,
        rooms: Vec<RoomState>,
        protocol: u32,
    ) {
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.reactive_automations.update(cx, |panel, cx| {
                panel.show_snapshot_for_test(snapshot(protocol, bruhs, rooms), cx);
            });
        });
        cx.run_until_parked();
    }

    /// The service answers the last command with `answer`.
    fn answer(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, answer: ReactiveSnapshot) {
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.reactive_automations.update(cx, |panel, cx| {
                panel.answer_last_for_test(answer, cx);
            });
        });
        cx.run_until_parked();
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is drawn"));
        cx.simulate_click(bounds.center(), gpui::Modifiers::default());
        cx.run_until_parked();
    }

    /// A key press as the app gets it, without the newline the test
    /// platform would also type into a one-line field.
    fn press(cx: &mut VisualTestContext, key: &'static str) {
        let keystroke = gpui::Keystroke::parse(key).expect("keystroke");
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(gpui::KeyUpEvent { keystroke });
        cx.run_until_parked();
    }

    fn room_dialog_open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
        workspace.update(cx, |workspace, cx| {
            matches!(workspace.overlay, Some(super::Overlay::RoomDialog))
                && workspace.reactive_automations.read(cx).room_dialog_open()
        })
    }

    #[gpui::test]
    fn rooms_sit_under_the_bruhs_in_the_rail(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show_rooms(
            &workspace,
            cx,
            vec![named("a", "Ada")],
            // Byte order would put "Beta" first; the rail ignores case.
            vec![room("Beta", &["a"]), room("alpha", &[])],
            CREW_PROTOCOL,
        );
        let ada = cx.debug_bounds("desktop-crew-row-a").expect("Ada");
        let alpha = cx.debug_bounds("desktop-crew-room-alpha").expect("alpha");
        let beta = cx.debug_bounds("desktop-crew-room-Beta").expect("Beta");
        assert!(ada.bottom() <= alpha.top(), "rooms come after the bruhs");
        assert!(alpha.bottom() <= beta.top(), "rooms go by name, not case");
        assert!(
            (f32::from(alpha.size.height) - f32::from(ada.size.height)).abs() < 0.5,
            "room {:?}, bruh {:?}",
            alpha.size.height,
            ada.size.height
        );
        // The icon takes a face's width, so the names line up.
        let icon = cx
            .debug_bounds("desktop-crew-room-icon-alpha")
            .expect("the room icon");
        assert_eq!(icon.size.width, gpui::px(RAIL_FACE_PX));
        let lists = cx
            .debug_bounds("desktop-crew-lists")
            .expect("one list region");
        assert!(lists.contains(&ada.center()) && lists.contains(&beta.center()));
        // Clicking a room opens it.
        click(cx, "desktop-crew-room-Beta");
        workspace.update(cx, |workspace, _| {
            assert_eq!(
                workspace.active_view,
                bruhs_models::AppView::Room {
                    room_id: "Beta".into()
                }
            );
        });
    }

    /// Web `max-h-[40vh]` on the lists, not on the whole rail: a long
    /// crew scrolls inside 40% of the window, under the header and Stop all.
    #[gpui::test]
    fn a_long_crew_scrolls_inside_the_sidebar(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let names: Vec<String> = (0..30).map(|ix| format!("Bruh{ix:02}")).collect();
        let crew = names.iter().map(|name| named(name, name)).collect();
        show_rooms(
            &workspace,
            cx,
            crew,
            vec![room("Launch", &["Bruh00"]), room("Busy", &["Bruh01"])],
            CREW_PROTOCOL,
        );
        let lists = cx
            .debug_bounds("desktop-crew-lists")
            .expect("one list region");
        let footer = cx
            .debug_bounds("desktop-sidebar-apps-trigger")
            .expect("the app switcher");
        assert!(
            lists.bottom() <= footer.top(),
            "the list {lists:?} stops above the switcher {footer:?}"
        );
        let scroll = workspace.read_with(cx, |workspace, _| workspace.crew_scroll.clone());
        assert!(scroll.max_offset().y > gpui::px(0.0), "the rest scrolls");
    }

    #[gpui::test]
    fn new_room_creates_a_room_with_members_and_lead(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let crew = vec![named("a", "Ada"), named("b", "Bo")];
        show_rooms(&workspace, cx, crew.clone(), Vec::new(), CREW_PROTOCOL);
        click(cx, "desktop-crew-new-room");
        assert!(room_dialog_open(&workspace, cx));
        // Web `max-w-xl`.
        let dialog = cx.debug_bounds("desktop-modal-dialog").expect("dialog");
        assert_eq!(dialog.size.width, gpui::px(576.0));
        click(cx, "desktop-room-name");
        cx.simulate_input("Launch");
        click(cx, "desktop-room-member-a");
        click(cx, "desktop-room-lead");
        click(cx, "desktop-room-lead-option-a");
        assert!(
            cx.debug_bounds("desktop-room-lead-list").is_none(),
            "picking closes the list"
        );
        click(cx, "desktop-room-name");
        press(cx, "enter");
        let sent = sent(&workspace, cx);
        let [ReactiveCommand::CreateRoom { room }] = sent.as_slice() else {
            panic!("one CreateRoom, got {sent:?}");
        };
        assert_eq!(room.name, "Launch");
        assert_eq!(room.members, ["a"]);
        assert_eq!(room.lead.as_deref(), Some("a"));
        let made = RoomState {
            room: room.clone(),
            last_seq: 0,
            working: Vec::new(),
        };
        answer(&workspace, cx, snapshot(CREW_PROTOCOL, crew, vec![made]));
        assert!(!room_dialog_open(&workspace, cx));
        workspace.update(cx, |workspace, _| {
            assert_eq!(
                workspace.active_view,
                bruhs_models::AppView::Room {
                    room_id: room.id.clone()
                }
            );
        });
        cx.run_until_parked();
        // The new room's composer, not the New room button, has focus.
        workspace.update_in(cx, |workspace, window, cx| {
            let panel = workspace.reactive_automations.read(cx);
            assert!(panel.room_composer_focused_for_test(window, cx));
        });
    }

    #[gpui::test]
    fn a_refused_room_keeps_the_dialog_open_to_try_again(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show_rooms(
            &workspace,
            cx,
            vec![named("a", "Ada")],
            Vec::new(),
            CREW_PROTOCOL,
        );
        click(cx, "desktop-crew-new-room");
        click(cx, "desktop-room-name");
        cx.simulate_input("Launch");
        click(cx, "desktop-room-member-a");
        click(cx, "desktop-room-submit");
        assert_eq!(sent(&workspace, cx).len(), 1);
        workspace.update(cx, |workspace, cx| {
            assert!(
                workspace
                    .reactive_automations
                    .read(cx)
                    .room_dialog_disabled(),
                "one save at a time"
            );
        });
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.reactive_automations.update(cx, |panel, cx| {
                panel.refuse_room_for_test("A room needs a name.", cx);
            });
        });
        cx.run_until_parked();
        assert!(room_dialog_open(&workspace, cx), "the dialog stays");
        assert!(
            cx.debug_bounds("desktop-room-error").is_some(),
            "with the reason"
        );
        workspace.update(cx, |workspace, cx| {
            assert!(!workspace
                .reactive_automations
                .read(cx)
                .room_dialog_disabled());
        });
        // Create works again, and the reason goes with the next try.
        click(cx, "desktop-room-submit");
        let sent = sent(&workspace, cx);
        assert_eq!(sent.len(), 2);
        assert!(matches!(sent[1], ReactiveCommand::CreateRoom { .. }));
        assert!(cx.debug_bounds("desktop-room-error").is_none());
    }

    #[gpui::test]
    fn the_lead_list_closes_on_escape_and_the_dialog_stays(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show_rooms(
            &workspace,
            cx,
            vec![named("a", "Ada")],
            Vec::new(),
            CREW_PROTOCOL,
        );
        click(cx, "desktop-crew-new-room");
        click(cx, "desktop-room-member-a");
        click(cx, "desktop-room-lead");
        assert!(cx.debug_bounds("desktop-room-lead-list").is_some());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-room-lead-list").is_none());
        assert!(room_dialog_open(&workspace, cx), "only the list closed");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(
            !room_dialog_open(&workspace, cx),
            "a second Escape closes it"
        );
    }

    /// Like the web Dialog, New room and Room settings open with focus
    /// on Name, the first field, not on the close button.
    #[gpui::test]
    fn the_room_dialog_opens_with_focus_on_name(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        show_rooms(
            &workspace,
            cx,
            vec![named("a", "Ada")],
            vec![room("r", &["a"])],
            CREW_PROTOCOL,
        );
        let name_focused = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
            workspace.update_in(cx, |workspace, window, cx| {
                workspace
                    .reactive_automations
                    .read(cx)
                    .room_name_focused_for_test(window, cx)
            })
        };
        click(cx, "desktop-crew-new-room");
        assert!(room_dialog_open(&workspace, cx));
        assert!(name_focused(&workspace, cx), "New room starts on Name");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_room_dialog(Some("r".into()), window, cx);
        });
        cx.run_until_parked();
        assert!(name_focused(&workspace, cx), "Room settings starts on Name");
    }

    #[gpui::test]
    fn an_older_service_keeps_new_room_off_with_the_reason(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        // Before the service answers, New room is off with its plain title.
        workspace.update(cx, |workspace, cx| {
            assert_eq!(workspace.new_room_block(cx), Some(NEW_ROOM));
        });
        show_rooms(
            &workspace,
            cx,
            vec![bruh("amy", BruhStatus::Asleep)],
            Vec::new(),
            1,
        );
        workspace.update(cx, |workspace, cx| {
            assert_eq!(
                workspace.new_room_block(cx),
                Some(ServiceNotice::ServingOld.message())
            );
        });
        click(cx, "desktop-crew-new-room");
        assert!(!room_dialog_open(&workspace, cx));
        // Stop all still works on the older service.
        click(cx, "desktop-crew-stop-all");
        assert_eq!(sent(&workspace, cx), [ReactiveCommand::StopAll]);
        // A current service with nobody in the crew asks for a bruh first.
        show_rooms(&workspace, cx, Vec::new(), Vec::new(), CREW_PROTOCOL);
        workspace.update(cx, |workspace, cx| {
            assert_eq!(workspace.new_room_block(cx), Some(ADD_A_BRUH_FIRST));
        });
    }

    #[gpui::test]
    fn room_settings_delete_asks_first(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let crew = vec![named("a", "Ada")];
        show_rooms(
            &workspace,
            cx,
            crew.clone(),
            vec![room("r", &["a"])],
            CREW_PROTOCOL,
        );
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_room_dialog(Some("r".into()), window, cx);
        });
        cx.run_until_parked();
        assert!(room_dialog_open(&workspace, cx));
        assert!(cx.debug_bounds("desktop-room-delete-confirm").is_none());
        click(cx, "desktop-room-delete");
        assert!(
            cx.debug_bounds("desktop-room-delete-confirm").is_some(),
            "{DELETE_ROOM_CONFIRM}"
        );
        assert!(cx.debug_bounds("desktop-room-delete").is_none());
        assert!(sent(&workspace, cx).is_empty(), "nothing yet");
        let focus = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
            workspace.update_in(cx, |workspace, window, cx| {
                let (delete, keep) = workspace
                    .reactive_automations
                    .read(cx)
                    .room_focus_for_test()
                    .expect("the dialog is open");
                (delete.is_focused(window), keep.is_focused(window))
            })
        };
        assert_eq!(focus(&workspace, cx), (false, true), "focus is on Keep");
        click(cx, "desktop-room-delete-keep");
        assert!(cx.debug_bounds("desktop-room-delete-confirm").is_none());
        assert_eq!(focus(&workspace, cx), (true, false), "back on Delete room");
        assert!(sent(&workspace, cx).is_empty());
        click(cx, "desktop-room-delete");
        click(cx, "desktop-room-delete-yes");
        assert_eq!(
            sent(&workspace, cx),
            [ReactiveCommand::DeleteRoom { id: "r".into() }]
        );
        answer(&workspace, cx, snapshot(CREW_PROTOCOL, crew, Vec::new()));
        assert!(!room_dialog_open(&workspace, cx), "it closes once deleted");
    }

    /// A room opens its own page, not Automations; Room settings there
    /// opens the room dialog, and deleting the room leaves a notice with
    /// focus on it.
    #[gpui::test]
    fn a_room_row_opens_the_room_page_and_its_settings(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let crew = vec![named("a", "Ada")];
        show_rooms(
            &workspace,
            cx,
            crew.clone(),
            vec![room("Beta", &["a"])],
            CREW_PROTOCOL,
        );
        click(cx, "desktop-crew-room-Beta");
        workspace.update(cx, |workspace, cx| {
            assert_eq!(
                workspace.active_view,
                bruhs_models::AppView::Room {
                    room_id: "Beta".into()
                }
            );
            let panel = workspace.reactive_automations.read(cx);
            assert_eq!(panel.room_page_id(), Some("Beta"));
            assert_eq!(panel.bruh_page_agent(), None);
        });
        assert!(
            cx.debug_bounds("desktop-room-page").is_some(),
            "its page shows"
        );
        assert!(cx.debug_bounds("reactive-introduction").is_none());
        click(cx, "desktop-room-settings");
        assert!(room_dialog_open(&workspace, cx));
        workspace.update(cx, |workspace, cx| {
            assert!(workspace
                .reactive_automations
                .read(cx)
                .room_dialog_editing());
        });
        click(cx, "desktop-room-delete");
        click(cx, "desktop-room-delete-yes");
        answer(&workspace, cx, snapshot(CREW_PROTOCOL, crew, Vec::new()));
        assert!(!room_dialog_open(&workspace, cx));
        assert!(cx.debug_bounds("desktop-room-gone").is_some());
        assert!(cx.debug_bounds("desktop-room-settings").is_none());
        assert!(cx.debug_bounds("desktop-room-composer").is_none());
        workspace.update_in(cx, |workspace, window, cx| {
            assert!(workspace
                .reactive_automations
                .read(cx)
                .room_gone_focused_for_test(window));
        });
        // Leaving the room closes its page; Automations draws the panel again.
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.activate_sidebar_view(bruhs_models::AppView::Automations, window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-room-page").is_none());
        workspace.update(cx, |workspace, cx| {
            assert_eq!(workspace.reactive_automations.read(cx).room_page_id(), None);
        });
    }

    #[test]
    fn rows_put_whoever_needs_you_first_and_say_when_a_sleeper_wakes() {
        let rows = rail_rows(&[
            bruh("Off", BruhStatus::Off),
            bruh("Zed", BruhStatus::Asleep),
            bruh("Ann", BruhStatus::NeedsYou),
            bruh("Bo", BruhStatus::Paused),
        ]);
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["Ann", "Zed", "Bo", "Off"]);
        let mut sleeper = bruh("Zed", BruhStatus::Asleep);
        assert_eq!(row_status(&sleeper), "Asleep");
        sleeper.next_wake_ms = Some(EpochMs::saturating_from_i64(1_000));
        assert!(row_status(&sleeper).starts_with("Wakes "));
    }

    #[test]
    fn the_unread_pill_caps_at_ninety_nine() {
        assert_eq!(unread_text(3), "3");
        assert_eq!(unread_text(99), "99");
        assert_eq!(unread_text(100), "99+");
    }
}
