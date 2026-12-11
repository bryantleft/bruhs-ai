//! Meetings' Follow ups and Decisions views: what people took on and what
//! was decided in the last two weeks of meetings, newest first. A follow
//! up opens its person on People; a decision opens its meeting.

use super::meetings_sidebar_ui::MeetingsView;
use super::*;
use bruhs_models::{planning_copy, FollowUp, RecentDecision};
use bruhs_ui::press::on_press_view;

/// The lists' column, as wide as a conversation's.
const RECENT_COLUMN_MAX_PX: f32 = 760.0;

impl Workspace {
    pub(super) fn meeting_follow_ups(&self, cx: &App) -> Vec<FollowUp> {
        let hub = self.meetings_hub.read(cx);
        bruhs_models::recent_follow_ups(hub.people.iter().map(Arc::as_ref), EpochMs::now().as_f64())
    }

    pub(super) fn meeting_decisions(&self, cx: &App) -> Vec<RecentDecision> {
        bruhs_models::recent_decisions(
            &self.meetings_hub.read(cx).meetings,
            EpochMs::now().as_f64(),
        )
    }

    /// The Follow ups or Decisions page; `None` for any other view.
    pub(super) fn render_meetings_recent_page(
        &self,
        view: &MeetingsView,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let (id, rows, empty): (&'static str, Vec<AnyElement>, &'static str) = match view {
            MeetingsView::FollowUps => (
                "desktop-meetings-follow-ups",
                self.meeting_follow_ups(cx)
                    .iter()
                    .enumerate()
                    .map(|(index, item)| self.render_follow_up_row(index, item, cx))
                    .collect(),
                planning_copy::FOLLOW_UPS_EMPTY,
            ),
            MeetingsView::Decisions => (
                "desktop-meetings-decisions",
                self.meeting_decisions(cx)
                    .iter()
                    .enumerate()
                    .map(|(index, item)| self.render_decision_row(index, item, cx))
                    .collect(),
                planning_copy::DECISIONS_EMPTY,
            ),
            _ => return None,
        };
        if rows.is_empty() {
            return Some(
                bruhs_ui::empty_state::EmptyState::new()
                    .flex_1()
                    .min_h_0()
                    .heading(empty)
                    .description("They come from meeting summaries of the last two weeks.")
                    .into_any_element(),
            );
        }
        Some(
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .id("desktop-meetings-recent-list")
                        .role(Role::List)
                        .aria_label(view.label())
                        .w_full()
                        .max_w(px(RECENT_COLUMN_MAX_PX + 2.0 * PAGE_GUTTER_PX))
                        .px(px(PAGE_GUTTER_PX))
                        .py_3()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// A row that opens a record: the theme's quiet list button.
    fn recent_record_row(id: ElementId, label: String) -> Stateful<Div> {
        div()
            .id(id)
            .w_full()
            .rounded(px(6.0))
            .px_2()
            .py_2()
            .flex()
            .flex_col()
            .hover(|element| element.bg(theme::fill_hover()))
            .cursor_pointer()
            .tab_index(0)
            .role(Role::Button)
            .aria_label(label)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
    }

    /// The person's name over two lines of what they took on.
    fn render_follow_up_row(
        &self,
        index: usize,
        item: &FollowUp,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let person_id = item.person_id.clone();
        on_press_view(
            Self::recent_record_row(
                ElementId::from(("desktop-meetings-follow-up", index)),
                format!("Open {}: {}", item.person_name, item.text),
            )
            .debug_selector(move || format!("desktop-meetings-follow-up-{index}")),
            cx,
            move |this, window, cx| {
                this.open_person_profile(&person_id, window, cx);
                this.workspace_focus_handle.focus(window, cx);
            },
        )
        .child(
            div()
                .font_family(theme::UI_FONT_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(13.0))
                .text_color(theme::rambutan_200())
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(item.person_name.clone()),
        )
        .child(
            div()
                .mt(px(2.0))
                .line_clamp(2)
                .font_family(theme::CODE_FONT_FAMILY)
                .text_size(px(13.0))
                .text_color(theme::rambutan_400())
                .child(item.text.clone()),
        )
        .into_any_element()
    }

    /// Two lines of the decision over its meeting's title.
    fn render_decision_row(
        &self,
        index: usize,
        item: &RecentDecision,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let meeting_id = item.meeting_id.clone();
        on_press_view(
            Self::recent_record_row(
                ElementId::from(("desktop-meetings-decision", index)),
                format!("Open meeting {}: {}", item.meeting_title, item.text),
            )
            .debug_selector(move || format!("desktop-meetings-decision-{index}")),
            cx,
            move |this, window, cx| {
                this.open_meeting_detail(meeting_id.clone(), cx);
                this.workspace_focus_handle.focus(window, cx);
            },
        )
        .child(
            div()
                .line_clamp(2)
                .font_family(theme::CODE_FONT_FAMILY)
                .text_size(px(13.0))
                .text_color(theme::rambutan_300())
                .child(item.text.clone()),
        )
        .child(
            div()
                .mt(px(2.0))
                .font_family(theme::UI_SMALL_FONT_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(12.0))
                .text_color(theme::rambutan_400())
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(item.meeting_title.clone()),
        )
        .into_any_element()
    }
}
