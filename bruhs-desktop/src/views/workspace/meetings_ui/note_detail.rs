use super::*;
use crate::views::workspace::navigation_ui::PageBarDensity;
use bruhs_ui::press::on_press_view;
use bruhs_ui::zoom::px;

/// A note's title, as a meeting's.
const NOTE_TITLE_PX: f32 = 20.0;
const NOTE_META_ICON_PX: f32 = 14.0;

impl Workspace {
    pub(in crate::views::workspace) fn open_local_meeting_note(
        &mut self,
        note_id: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.active_view = AppView::MeetingNoteDetail { note_id };
        self.close_transient_surfaces();
        self.search_record_focus.focus(window, cx);
        cx.notify();
    }

    /// A note's page, laid out as a meeting's: back, folders and actions
    /// in the window's top bar; the title, when it was edited and the text
    /// in the page's column.
    pub(in crate::views::workspace) fn render_local_meeting_note(
        &self,
        note_id: &str,
        cx: &Context<'_, Self>,
    ) -> Div {
        let note = bruhs_models::MeetingNote::find_unique(&self.meeting_notes, note_id);
        // A linked recording that is no longer on this device keeps its
        // link; the note says so and the Recording button stays disabled.
        let linked = note.as_ref().ok().and_then(|note| {
            note.recording_id.as_ref().map(|id| {
                let available = self
                    .meetings_hub
                    .read(cx)
                    .meetings
                    .iter()
                    .filter(|meeting| meeting.id == *id)
                    .count()
                    == 1;
                (id.clone(), available)
            })
        });
        let recording_missing = linked.as_ref().is_some_and(|(_, available)| !available);
        let content = match &note {
            Ok(note) => div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .id("desktop-local-meeting-note-title")
                        .role(Role::Heading)
                        .aria_level(1)
                        .aria_label(note.title.clone())
                        .font_family(theme::HEADING_FONT_FAMILY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(NOTE_TITLE_PX))
                        .line_height(relative(1.35))
                        .text_color(theme::rambutan_100())
                        .child(note.title.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            svg()
                                .path(assets::FILE_TEXT_ICON_PATH)
                                .size(px(NOTE_META_ICON_PX))
                                .text_color(theme::rambutan_400()),
                        )
                        .child(label(
                            format!(
                                "Edited {}",
                                crate::views::meetings_hub::format_started_at(
                                    bruhs_models::num::ToFloatLossy::to_f64_lossy(note.updated_at)
                                )
                            ),
                            LABEL_SM_PX,
                            theme::rambutan_400(),
                        )),
                )
                .when(recording_missing, |el| {
                    el.child(body(
                        "Linked recording is not available locally. The note and link are retained.",
                        BODY_SM_PX,
                        theme::rambutan_400(),
                    ))
                })
                .child(
                    body(note.body.clone(), BODY_PX, theme::rambutan_200())
                        .id("desktop-local-meeting-note-content")
                        .debug_selector(|| "desktop-local-meeting-note-content".into())
                        .aria_label("Meeting note content")
                        .tab_index(0)
                        .border_2()
                        .border_color(gpui::transparent_black())
                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                        .mt_4(),
                ),
            Err(message) => div().child(
                body(message.message(), BODY_SM_PX, theme::rambutan_300())
                    .debug_selector(|| "desktop-local-meeting-note-error".into()),
            ),
        };
        // The note's row in the window's top bar, like a meeting's: back,
        // space that drags the window, then its folders and actions.
        let words = self.page_bar_density() > PageBarDensity::Icons;
        let header = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Self::page_bar_button(
                    "desktop-back-to-meeting-notes",
                    WebButtonVariant::Ghost,
                    bruhs_ui::icons::ARROW_LEFT,
                    "Notes",
                    "Back to meeting notes",
                    words,
                )
                .map(|el| {
                    on_press_view(el, cx, |this, window, cx| {
                        this.activate_sidebar_view(AppView::Meetings, window, cx)
                    })
                }),
            )
            .child(crate::views::page_header::drag_space())
            .when_some(note.as_ref().ok(), |el, note| {
                let edit_id = note.id.clone();
                el.child(self.render_folder_menu(
                    bruhs_models::MeetingFolderItem::Note(note.id.clone()),
                    words,
                    cx,
                ))
                .when_some(linked.clone(), |el, (id, available)| {
                    el.child(
                        web_button(
                            "desktop-open-linked-recording",
                            WebButtonVariant::Ghost,
                            if words {
                                WebButtonSize::Small
                            } else {
                                WebButtonSize::IconSmall
                            },
                            ButtonState::disabled_if(!available),
                        )
                        .debug_selector(|| "desktop-open-linked-recording".into())
                        .aria_label("Open linked recording")
                        .when(!words, |el| {
                            el.tooltip(|window, cx| {
                                bruhs_ui::tooltip::Tooltip::new("Open linked recording")
                                    .build(window, cx)
                            })
                        })
                        .when(available, |button| {
                            on_press_view(button, cx, move |this, _, cx| {
                                this.open_meeting_detail(id.clone(), cx)
                            })
                        })
                        .child(
                            svg()
                                .path(assets::MIC_ICON_PATH)
                                .size(px(theme::ICON_XS_PX))
                                .text_color(theme::rambutan_400()),
                        )
                        .when(words, |el| el.child("Recording")),
                    )
                })
                .child(
                    Self::page_bar_button(
                        "desktop-edit-meeting-note",
                        WebButtonVariant::Outline,
                        bruhs_ui::icons::PENCIL,
                        "Edit",
                        "Edit note",
                        words,
                    )
                    .map(|el| {
                        on_press_view(el, cx, move |this, window, cx| {
                            this.edit_note_by_id(&edit_id, window, cx)
                        })
                    }),
                )
            });
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .child(self.in_top_bar_from(0.0, header))
            .child(
                div()
                    .id("desktop-local-meeting-note")
                    .debug_selector(|| "desktop-local-meeting-note".into())
                    .aria_label("Local meeting note")
                    .track_focus(&self.search_record_focus)
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scroll()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(PAGE_MAX_WIDTH_PX))
                            .px(px(PAGE_GUTTER_PX))
                            .pt_4()
                            .pb_6()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(self.render_note_editor(cx))
                            .child(content),
                    ),
            )
    }
}
