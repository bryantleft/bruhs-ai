//! Meetings, meeting detail, live pill, universal search, people (with the
//! voice-enroll modal), the auto-record prompt and the notice toast. Data
//! comes from `MeetingsHub`.

use super::meetings_sidebar_ui::MeetingsView;
use super::navigation_ui::PageBarDensity;
use crate::views::page_header::PAGE_GUTTER_PX;
use bruhs_ui::zoom::px;
use std::collections::{hash_map::DefaultHasher, BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use bruhs_models::api::MeetingAudioMode;
use bruhs_models::ids::{self, MeetingId};
use bruhs_models::speaker_id::ColorIndex;
use bruhs_models::{
    AppView, CaptureKind, Meeting, MeetingStatus, ObservationKind, PersonObservation,
    PersonProfile, RelationshipItemKind, RelationshipProfile, SearchDocument, SearchHit,
    SearchIndex, SearchKind, Speaker, SpeakerIdentity,
};
use bruhs_ui::checkbox::Checkbox;
use bruhs_ui::input::{
    Escape as InputEscape, Input, InputEvent, InputState, Textarea, TextareaState,
};
use gpui::prelude::*;
use gpui::*;
use std::sync::Arc;

use super::{
    element_key, meetings_client, redraw_on_edit, DesktopLifeTab, PersistedWorkspaceState,
    Workspace,
};
use super::{library_pages_ui::LibraryPage, tasks_ui::TASK_LIST_PAGE_SIZE};
use crate::app_state::DesktopState;
use crate::views::dropdown::{
    dropdown, DropdownGroup, DropdownOption, Listbox, SelectHandler, ToggleHandler,
};
use crate::views::meetings_hub::{
    format_duration, format_elapsed, format_started_at, summary_preview, AudioAction, AudioPrompt,
    EnrollState, HubEvent, MeetingsHub, SEARCH_LIMIT,
};
use crate::views::web_button::{web_button, ButtonState, WebButtonSize, WebButtonVariant};
use crate::{assets, theme};
use bruhs_models::EpochMs;
use bruhs_ui::press::on_press_view;

mod actions;
mod note_detail;
pub(super) mod note_editor;
mod notes;
pub(super) mod people_view;
pub(super) mod suggestions;
pub(super) mod transcript_view;

// Type scale on these pages (text-body 14px, body-sm and label 13px,
// label-sm 12px, h4 16px), not the design system's.
const BODY_PX: f32 = 14.0;
const BODY_SM_PX: f32 = 13.0;
const LABEL_PX: f32 = 13.0;
const LABEL_SM_PX: f32 = 12.0;
const H4_PX: f32 = 16.0;
const DISPLAY_SM_PX: f32 = 32.0;
const BODY_FONT: &str = "Monaspace Neon";
const LABEL_FONT: &str = "Monaspace Argon";
const PAGE_MAX_WIDTH_PX: f32 = 768.0;
/// Delete meeting: its menu entry and confirmation title.
pub(super) const DELETE_MEETING_TITLE: &str = "Delete meeting";
/// What Delete meeting removes and what stays.
pub(super) const DELETE_MEETING_DETAIL: &str = "This permanently deletes the meeting, its transcript and summary, and the observations People learned from it. Notes linked to it and tasks made from it stay. Audio files that capture saved on this Mac are not deleted.";
const LIVE_PANEL_WIDTH_PX: f32 = 480.0;
const LIVE_PANEL_MAX_HEIGHT_PX: f32 = 260.0;
const SEARCH_RESULT_PREVIEW_CHARS: usize = 120;
/// Space between a view's header row and a floating notice.
const NOTICE_TOP_GAP_PX: f32 = 8.0;

pub const MERGE_DROPDOWN_ID: &str = "desktop-people-merge-target";
const LOCAL_FOCUS_PRIVACY_NOTE: &str =
    "Local app name + bundle ID only, sampled every 2s, not shared-screen evidence. No \
    images, titles, URLs or AI upload.";
/// Web `MergePanel`: the person row whose merge panel is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PersonMergePanel {
    pub(super) person_id: String,
    /// The profile picked to merge into, if any yet.
    pub(super) target_id: Option<String>,
    pub(super) dropdown_open: bool,
    /// The confirmation step is showing; only its button sends the merge.
    pub(super) confirming: bool,
}

/// A transcript speaker chip: the one being renamed, or whose link menu is
/// open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SpeakerRef {
    pub(super) meeting_id: MeetingId,
    pub(super) speaker_id: ids::SpeakerId,
}

impl SpeakerRef {
    /// `None` when either is not a valid id, which no server-sent id is.
    fn new(meeting_id: &str, speaker_id: &str) -> Option<Self> {
        Some(Self {
            meeting_id: meeting_id.parse().ok()?,
            speaker_id: speaker_id.parse().ok()?,
        })
    }

    fn is(&self, meeting_id: &str, speaker_id: &str) -> bool {
        self.meeting_id.as_str() == meeting_id && self.speaker_id.as_str() == speaker_id
    }
}

/// Web `text-label*`: Argon at weight 500, with the web's 1.5 line height.
fn label(text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
    div()
        .font_family(crate::theme::FontFace::Interface.with_default(LABEL_FONT))
        // Web `text-label-sm` is tracked .025em; the wider Argon instance matches it.
        .when(size <= 12.0, |el| {
            el.font_family(theme::UI_SMALL_FONT_FAMILY)
        })
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(size))
        .line_height(relative(1.5))
        .text_color(color)
        .child(text.into())
}

/// Web `text-body*`: Neon, with the web's 1.5 line height.
fn body(text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
    div()
        .font_family(crate::theme::FontFace::Interface.with_default(BODY_FONT))
        .text_size(px(size))
        .line_height(relative(1.5))
        .text_color(color)
        .child(text.into())
}

fn meeting_heading(title: &'static str, level: usize) -> Stateful<Div> {
    label(
        title,
        if level == 2 { 18.0 } else { LABEL_PX },
        theme::rambutan_100(),
    )
    .id(title)
    .role(Role::Heading)
    .aria_level(level)
    .aria_label(title)
}

fn search_join(parts: impl IntoIterator<Item = String>) -> String {
    parts
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn search_preview(value: &str) -> String {
    let value = value.trim();
    let Some((end, _)) = value.char_indices().nth(SEARCH_RESULT_PREVIEW_CHARS) else {
        return value.to_string();
    };
    let mut preview = value[..end].to_string();
    preview.push('…');
    preview
}

pub(super) struct CachedUniversalSearch {
    revision: u64,
    index: SearchIndex,
    last_search: Option<(String, Vec<SearchHit>)>,
}

fn search_result_icon(kind: SearchKind) -> &'static str {
    match kind {
        SearchKind::Thread => assets::MESSAGE_SQUARE_ICON_PATH,
        SearchKind::Task => assets::LIST_CHECKS_ICON_PATH,
        SearchKind::Project => assets::FOLDER_ICON_PATH,
        SearchKind::Event => assets::CALENDAR_ICON_PATH,
        SearchKind::SchedulingLink => assets::CALENDAR_ICON_PATH,
        SearchKind::Meeting | SearchKind::Transcript => assets::MIC_ICON_PATH,
        SearchKind::Person => assets::USERS_ICON_PATH,
        SearchKind::Document | SearchKind::Clip | SearchKind::MeetingNote => {
            assets::TOOL_FILE_ICON_PATH
        }
        SearchKind::Conversation => assets::MESSAGE_SQUARE_ICON_PATH,
        SearchKind::Finance | SearchKind::Health => assets::ACTIVITY_ICON_PATH,
    }
}

/// Web `inset-ring inset-ring-longan-700 rounded-seed px-2 py-0.5` text button.
fn ring_text_button(
    id: impl Into<ElementId>,
    text: &'static str,
    color: Hsla,
    hover: Hsla,
) -> Stateful<Div> {
    div()
        .id(id)
        .rounded(px(4.0))
        .border_1()
        .border_color(theme::longan_700())
        .px_2()
        .py(px(2.0))
        .font_family(crate::theme::FontFace::Interface.with_default(LABEL_FONT))
        .text_size(px(LABEL_PX))
        .text_color(color)
        .tab_index(0)
        .role(Role::Button)
        .aria_label(text)
        .focus_visible(|el| el.border_color(theme::persimmon_400()))
        .cursor_pointer()
        .hover(move |el| el.text_color(hover))
        .child(text)
}

/// Web `text-label-sm text-rambutan-500 hover:text-rambutan-300` link-style button.
fn text_button(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    color: Hsla,
    hover: Hsla,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .font_family(theme::UI_SMALL_FONT_FAMILY)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(LABEL_SM_PX))
        .line_height(relative(1.5))
        .text_color(color)
        .tab_index(0)
        .role(Role::Button)
        .aria_label(text.clone())
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|el| el.border_color(theme::persimmon_400()))
        .cursor_pointer()
        .hover(move |el| el.text_color(hover))
        .child(text)
}

fn status_label(s: MeetingStatus) -> &'static str {
    match s {
        MeetingStatus::Live => "Live",
        MeetingStatus::Ended => "Ended",
        MeetingStatus::Failed => "Failed",
    }
}

fn status_color(s: MeetingStatus) -> Hsla {
    match s {
        MeetingStatus::Live => theme::persimmon_400(),
        MeetingStatus::Ended => theme::rambutan_400(),
        MeetingStatus::Failed => theme::lychee_400(),
    }
}

/// Web `speaker_colors`: `(text, ring)` for a speaker slot.
pub fn speaker_colors(speaker_id: Option<&str>) -> (Hsla, Hsla) {
    let identity = SpeakerIdentity::resolve(speaker_id, &[]);
    match identity.color_index {
        ColorIndex::Me => (
            theme::dragonfruit_400(),
            theme::dragonfruit_500().opacity(0.6),
        ),
        ColorIndex::Them => (theme::pandan_300(), theme::pandan_500().opacity(0.6)),
        ColorIndex::Cluster(n) => match n % 4 {
            0 => (theme::pandan_300(), theme::pandan_500().opacity(0.6)),
            1 => (theme::lychee_300(), theme::lychee_500().opacity(0.6)),
            2 => (theme::blueberry_400(), theme::blueberry_500()),
            _ => (theme::durian_300(), theme::durian_500().opacity(0.6)),
        },
        ColorIndex::Unknown => (theme::rambutan_300(), theme::longan_700()),
    }
}

pub fn speaker_label(speakers: &[Speaker], id: Option<&str>) -> String {
    SpeakerIdentity::resolve(id, speakers).display
}

fn observation_kind_label(kind: ObservationKind) -> &'static str {
    match kind {
        ObservationKind::Topic => "Topics",
        ObservationKind::Decision => "Decisions",
        ObservationKind::ActionItemOwner => "Action items",
        ObservationKind::Tone => "Tone",
        ObservationKind::Quote => "Quotes",
    }
}

impl Workspace {
    pub(super) fn open_meeting_detail(&mut self, meeting_id: String, cx: &mut Context<'_, Self>) {
        self.library_pages.meeting_tasks = 0;
        if let Some(view) = self.meeting_transcript_view.borrow().as_ref() {
            view.invalidate_summary();
        }
        self.meetings_hub.update(cx, |hub, cx| {
            hub.ensure_segments(&meeting_id, cx);
            hub.load_local_focus(&meeting_id);
        });
        self.active_view = AppView::MeetingDetail { meeting_id };
        self.editing_speaker = None;
        self.speaker_menu = None;
        self.close_transient_surfaces();
        self.persist_and_notify(cx);
    }

    /// Delete meeting, after the confirmation: the hub asks the server.
    pub(super) fn delete_current_meeting(&mut self, cx: &mut Context<'_, Self>) {
        let AppView::MeetingDetail { meeting_id } = &self.active_view else {
            return;
        };
        let id = meeting_id.clone();
        self.meetings_hub
            .update(cx, |hub, cx| hub.delete_meeting(id, cx));
    }

    /// The server deleted the meeting. Leave its page and drop it from
    /// meeting folders. Notes linked to it keep the link and say the
    /// recording is no longer here, and tasks made from it keep their source,
    /// as for any recording missing from this device.
    pub(super) fn finish_meeting_delete(&mut self, meeting_id: &str, cx: &mut Context<'_, Self>) {
        bruhs_models::forget_folder_item(
            &mut self.meeting_folders,
            &bruhs_models::MeetingFolderItem::Meeting(meeting_id.to_string()),
        );
        if matches!(&self.active_view, AppView::MeetingDetail { meeting_id: open } if open == meeting_id)
        {
            self.active_view = AppView::Meetings;
            self.close_transient_surfaces();
        }
        self.persist_and_notify(cx);
    }

    pub(super) fn open_meetings_list(&mut self, cx: &mut Context<'_, Self>) {
        self.meetings_hub.update(cx, |hub, cx| {
            hub.refresh_meetings(cx);
            hub.refresh_capture_status(cx);
        });
        self.active_view = AppView::Meetings;
        self.close_transient_surfaces();
        self.persist_and_notify(cx);
    }

    // ── Meetings page ────────────────────────────────────────────────────

    /// Web `MeetingsPage`.
    pub(super) fn render_meetings_page(&self, cx: &Context<'_, Self>) -> AnyElement {
        let hub = self.meetings_hub.read(cx);
        let running = hub.capture_status.is_running();
        let live = hub.live_meeting().is_some();
        let record_disabled = !running && !live;
        // With the sidebar docked the page lists its chosen view; without
        // it, every meeting with the notes above them.
        let docked = self.sidebar_docked_now.get();
        let view = if docked {
            self.current_meetings_view()
        } else {
            MeetingsView::All
        };
        let title: SharedString = match &view {
            MeetingsView::Folder(id) => self
                .meeting_folder(id)
                .map_or_else(|| "Meetings".into(), |folder| folder.name.clone().into()),
            view => view.label().into(),
        };
        div()
            .id("desktop-meetings-page")
            .debug_selector(|| "desktop-meetings-page".to_string())
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(theme::longan_950())
            .text_color(theme::rambutan_300())
            .child(
                self.in_top_bar(
                    crate::views::page_header::page_header(
                        title,
                        Some(
                            if live {
                                "Recording in progress"
                            } else if running
                                && hub.prefs.audio_mode == Some(MeetingAudioMode::MicrophoneOnly)
                            {
                                "Microphone only"
                            } else if running
                                && cfg!(target_os = "macos")
                                && hub.prefs.audio_mode.is_none()
                            {
                                "Choose audio when you record"
                            } else if running {
                                "Ready to record"
                            } else {
                                "Capture daemon not running"
                            }
                            .into(),
                        ),
                    )
                    .when(cfg!(target_os = "macos") && !live, |header| {
                        let button = web_button(
                            "desktop-meeting-audio-setup",
                            WebButtonVariant::Outline,
                            WebButtonSize::Small,
                            ButtonState::disabled_if(!running),
                        )
                        .debug_selector(|| "desktop-meeting-audio-setup".into())
                        .aria_label("Set up meeting audio")
                        .child("Set up meeting audio");
                        header.child(button.when(running, |button| {
                            on_press_view(button, cx, |this, _, cx| {
                                this.meetings_hub.update(cx, |hub, cx| {
                                    hub.begin_audio_action(AudioAction::Configure, cx)
                                });
                            })
                        }))
                    })
                    .child(
                        web_button(
                            "desktop-meetings-record",
                            WebButtonVariant::Primary,
                            WebButtonSize::Small,
                            ButtonState::disabled_if(record_disabled),
                        )
                        .aria_label(if live {
                            "Open recording"
                        } else {
                            "Record a meeting"
                        })
                        .when(!record_disabled, |el| {
                            el.on_click(cx.listener(move |this, _ev, window, cx| {
                                if live {
                                    this.open_meeting_dock(window, cx);
                                } else {
                                    this.meetings_hub.update(cx, |hub, cx| hub.record_now(cx));
                                }
                            }))
                        })
                        .child(if live {
                            "Open recording"
                        } else {
                            "Record"
                        }),
                    ),
                ),
            )
            .when(!docked || view == MeetingsView::Notes, |page| {
                page.child(self.render_meeting_notes(cx))
            })
            .child(match &view {
                MeetingsView::Notes => div().flex_1().into_any_element(),
                MeetingsView::Folder(id) => self.render_meeting_folder_page(id, cx),
                MeetingsView::All => self.render_all_meetings(running, cx),
                MeetingsView::FollowUps | MeetingsView::Decisions => self
                    .render_meetings_recent_page(&view, cx)
                    .unwrap_or_else(|| div().flex_1().into_any_element()),
            })
            .into_any_element()
    }

    /// Every meeting, newest first as the hub keeps them.
    fn render_all_meetings(&self, running: bool, cx: &Context<'_, Self>) -> AnyElement {
        let meetings = &self.meetings_hub.read(cx).meetings;
        if meetings.is_empty() {
            bruhs_ui::empty_state::EmptyState::new()
                .flex_1()
                .min_h_0()
                .heading("No meetings yet")
                .description(if running {
                    "Press + Record to start one manually."
                } else {
                    "Recording needs the bruhs-capture daemon. Start it, and Record turns on here."
                })
                .into_any_element()
        } else {
            div()
                .id("desktop-meetings-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(
                    meetings
                        .iter()
                        .enumerate()
                        .map(|(index, meeting)| self.render_meeting_row(index, meeting, cx)),
                )
                .into_any_element()
        }
    }

    /// A folder's meetings, then its notes.
    fn render_meeting_folder_page(&self, folder_id: &str, cx: &Context<'_, Self>) -> AnyElement {
        let Some(folder) = self.meeting_folder(folder_id) else {
            return div().flex_1().into_any_element();
        };
        let hub = self.meetings_hub.read(cx);
        let meetings: Vec<&Meeting> = folder
            .meeting_ids()
            .filter_map(|id| hub.meeting(id))
            .collect();
        let notes: Vec<&bruhs_models::MeetingNote> = folder
            .note_ids()
            .filter_map(|id| self.meeting_notes.iter().find(|note| note.id == id))
            .collect();
        if meetings.is_empty() && notes.is_empty() {
            return bruhs_ui::empty_state::EmptyState::new()
                .flex_1()
                .min_h_0()
                .heading("Nothing filed here yet")
                .description("Open a meeting or a note and choose this folder under its title.")
                .into_any_element();
        }
        div()
            .id("desktop-meetings-folder-list")
            .debug_selector(|| "desktop-meetings-folder-list".to_string())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(
                meetings
                    .into_iter()
                    .enumerate()
                    .map(|(index, meeting)| self.render_meeting_row(index, meeting, cx)),
            )
            .children(notes.into_iter().map(|note| {
                let id = note.id.clone();
                let key = element_key(&id);
                // Shaped as a meeting row, so the two kinds line up.
                on_press_view(
                    div()
                        .id(("meeting-folder-note", key))
                        .debug_selector(move || format!("desktop-meetings-folder-note-{key}"))
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px(px(PAGE_GUTTER_PX))
                        .py_3()
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .tab_index(0)
                        .role(Role::Button)
                        .aria_label(note.title.clone())
                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                        .cursor_pointer()
                        .hover(|el| el.bg(theme::fill_hover()))
                        .relative()
                        .child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .h(px(1.0))
                                .bg(theme::longan_800()),
                        )
                        .child(
                            svg()
                                .path(bruhs_ui::icons::FILE_TEXT)
                                .flex_shrink_0()
                                .size(px(theme::ICON_PX))
                                .text_color(theme::rambutan_400()),
                        )
                        .child(body(note.title.clone(), BODY_SM_PX, theme::rambutan_100())),
                    cx,
                    move |this, window, cx| this.open_local_meeting_note(id.clone(), window, cx),
                )
            }))
            .into_any_element()
    }

    fn prompt_meeting_audio(
        &mut self,
        prompt: AudioPrompt,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let recording = matches!(
            self.meetings_hub.read(cx).pending_audio_action,
            Some(AudioAction::Record(_))
        );
        let mic_only = if recording {
            "Record my microphone only"
        } else {
            "Use microphone only"
        };
        let cancel = PromptButton::Cancel("Cancel".into());
        let microphone = PromptButton::Other(mic_only.into());
        let settings = PromptButton::Ok("Open System Settings".into());
        let (title, detail, buttons) = match prompt {
            AudioPrompt::Choose => (
                "Set up meeting audio",
                "Bruhs uses your microphone to hear you and system audio to hear the other people on the call. macOS calls this permission Screen & System Audio Recording.",
                vec![PromptButton::Ok("Continue with call audio".into()), microphone, cancel],
            ),
            AudioPrompt::SystemAudioDenied => (
                "Call audio access is off",
                "To include other people on the call, enable Bruhs in System Settings under Privacy & Security → Screen & System Audio Recording.",
                vec![settings, microphone, cancel],
            ),
            AudioPrompt::MicrophoneDenied => (
                "Microphone access is off",
                "Enable Bruhs in System Settings under Privacy & Security → Microphone, then try again.",
                vec![settings, cancel],
            ),
        };
        let answer = window.prompt(PromptLevel::Info, title, Some(detail), &buttons, cx);
        cx.spawn(async move |this, cx| {
            let answer = answer.await.ok();
            let _ = this.update(cx, |this, cx| {
                this.meetings_hub.update(cx, |hub, cx| match (prompt, answer) {
                    (AudioPrompt::Choose, Some(0)) => {
                        hub.choose_meeting_audio(MeetingAudioMode::MicrophoneAndSystem);
                    }
                    (AudioPrompt::Choose | AudioPrompt::SystemAudioDenied, Some(1)) => {
                        hub.choose_meeting_audio(MeetingAudioMode::MicrophoneOnly);
                    }
                    _ => {
                        hub.pending_audio_action = None;
                        if answer == Some(0) {
                            let pane = match prompt {
                                AudioPrompt::MicrophoneDenied => "Privacy_Microphone",
                                _ => "Privacy_ScreenCapture",
                            };
                            cx.open_url(&format!("x-apple.systempreferences:com.apple.preference.security?{pane}"));
                        }
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }

    fn render_meeting_row(
        &self,
        index: usize,
        meeting: &Meeting,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let id_for_click = meeting.id.clone();
        let is_live = meeting.status == MeetingStatus::Live;
        let duration = match meeting.status {
            MeetingStatus::Live => None,
            _ => meeting
                .ended_at_ms
                .map(|end| format_duration(end - meeting.started_at_ms)),
        };
        let action_items = meeting.summary.as_ref().map_or(0, |s| s.action_items.len());
        let preview = meeting
            .summary
            .as_ref()
            .filter(|s| !s.tldr.is_empty())
            .map(|s| summary_preview(&s.tldr, 80));
        let has_thread = meeting.thread_id.is_some();
        let key = element_key(&meeting.id);
        div()
            .id(("desktop-meeting-row", key))
            .debug_selector(move || format!("desktop-meeting-row-{index}"))
            .w_full()
            .flex()
            .items_start()
            .justify_between()
            .px(px(PAGE_GUTTER_PX))
            .py_3()
            .relative()
            .border_1()
            .border_color(gpui::transparent_black())
            .tab_index(0)
            .role(Role::Button)
            .aria_label(if has_thread {
                format!("{}, has a chat", meeting.title)
            } else {
                meeting.title.to_string()
            })
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .hover(|el| el.bg(theme::fill_hover()))
            .on_click(cx.listener(move |this, _ev, _window, cx| {
                this.open_meeting_detail(id_for_click.clone(), cx);
            }))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(1.0))
                    .bg(theme::longan_800()),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .pr_4()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                body(meeting.title.clone(), BODY_SM_PX, theme::rambutan_100())
                                    .min_w_0()
                                    .whitespace_nowrap()
                                    .overflow_hidden(),
                            )
                            .when(has_thread, |el| {
                                el.child(
                                    svg()
                                        .path(bruhs_ui::icons::MESSAGE_SQUARE)
                                        .flex_shrink_0()
                                        .size(px(theme::ICON_XS_PX))
                                        .text_color(theme::rambutan_400()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(label(
                                format_started_at(meeting.started_at_ms),
                                LABEL_PX,
                                theme::rambutan_500(),
                            ))
                            .when(is_live, |el| {
                                el.child(label("live now", LABEL_PX, theme::persimmon_400()))
                            })
                            .children(duration.map(|d| label(d, LABEL_PX, theme::rambutan_500())))
                            .when(action_items > 0, |el| {
                                el.child(label(
                                    format!("📋 {action_items}"),
                                    LABEL_PX,
                                    theme::rambutan_400(),
                                ))
                            }),
                    )
                    .children(
                        preview.map(|p| label(p, LABEL_PX, theme::rambutan_500()).truncate()),
                    ),
            )
            .child(
                label(
                    status_label(meeting.status),
                    LABEL_PX,
                    status_color(meeting.status),
                )
                .flex_shrink_0(),
            )
            .into_any_element()
    }

    // ── Meeting detail ───────────────────────────────────────────────────

    fn render_meeting_tasks(&self, meeting_id: &str, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let related = self.work_items.iter().filter(|item| {
            item.source
                .as_ref()
                .is_some_and(|source| source.is_meeting(meeting_id))
        });
        let total = related.clone().count();
        if total == 0 {
            return None;
        }
        let start = self
            .library_pages
            .start(LibraryPage::MeetingTasks, total, TASK_LIST_PAGE_SIZE);
        let rows = related
            .skip(start)
            .take(TASK_LIST_PAGE_SIZE)
            .map(|item| {
                let id = item.id.clone();
                let item_title = item.title.clone();
                let status_label = item.status.label();
                let aria = format!("{item_title} ({status_label})");
                web_button(
                    SharedString::from(format!("meeting-task-{}", item.id)),
                    WebButtonVariant::Ghost,
                    WebButtonSize::Default,
                    ButtonState::Enabled,
                )
                .debug_selector(|| "desktop-meeting-linked-task".into())
                .aria_label(aria)
                .w_full()
                .min_w_0()
                .justify_between()
                .gap_2()
                .child(div().min_w_0().flex_1().text_ellipsis().child(item_title))
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(6.))
                        .py(px(1.5))
                        .rounded(px(4.))
                        .bg(theme::longan_800())
                        .text_xs()
                        .text_color(theme::rambutan_300())
                        .child(status_label),
                )
                .map(|el| {
                    on_press_view(el, cx, move |this, window, cx| {
                        this.active_view = AppView::Tasks;
                        this.select_work_item_by_id(&id, window, cx);
                    })
                })
                .into_any_element()
            })
            .collect::<Vec<_>>();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(label(
                    "Tasks from this meeting",
                    LABEL_SM_PX,
                    theme::rambutan_400(),
                ))
                .children(rows)
                .children(self.render_library_pages(
                    LibraryPage::MeetingTasks,
                    total,
                    TASK_LIST_PAGE_SIZE,
                    "Meeting tasks",
                    cx,
                ))
                .into_any_element(),
        )
    }

    /// Web `MeetingDetailPage`.
    pub(super) fn render_meeting_detail(
        &self,
        meeting_id: &str,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        div()
            .id("desktop-meeting-detail")
            .debug_selector(|| "desktop-meeting-detail".to_string())
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .bg(theme::longan_950())
            .text_color(theme::rambutan_300())
            .flex()
            .flex_col()
            .child(self.render_meeting_toolbar(meeting_id, cx))
            .when(
                self.meetings_hub.read(cx).live_meeting_id.as_deref() == Some(meeting_id),
                |el| el.child(self.render_local_focus(meeting_id, cx)),
            )
            .child(self.render_transcript_list(meeting_id, true, cx))
            .into_any_element()
    }

    fn render_local_focus(&self, meeting_id: &str, cx: &Context<'_, Self>) -> AnyElement {
        let hub = self.meetings_hub.read(cx);
        let enabled = hub.local_focus.enabled_for(meeting_id);
        let live = hub.live_meeting_id.as_deref() == Some(meeting_id);
        let rows = hub.local_focus.rows.get(meeting_id);
        let title = hub.local_focus.current_label(meeting_id);
        let key = meeting_id.to_owned();
        div()
            .id("desktop-local-focus")
            .debug_selector(|| "desktop-local-focus".into())
            .flex_shrink_0()
            .max_h(px(200.0))
            .overflow_y_scroll()
            .px(px(PAGE_GUTTER_PX))
            .py_3()
            .border_b_1()
            .border_color(theme::longan_800())
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(label(title, LABEL_SM_PX, theme::rambutan_300()))
                    .when(live, |el| {
                        el.child(
                            web_button(
                                "desktop-local-focus-toggle",
                                WebButtonVariant::Outline,
                                WebButtonSize::Small,
                                ButtonState::disabled_if(hub.capture_action_in_flight()),
                            )
                            .debug_selector(|| "desktop-local-focus-toggle".into())
                            .min_h(px(theme::CONTROL_PX))
                            .min_w(px(theme::CONTROL_PX))
                            .aria_label(if enabled {
                                "Turn off local app context"
                            } else {
                                "Enable local app context for this meeting"
                            })
                            .map(|el| {
                                on_press_view(el, cx, move |this, _, cx| {
                                    this.meetings_hub.update(cx, |hub, cx| {
                                        if hub.live_meeting_id.as_ref() == Some(&key) {
                                            hub.toggle_local_focus(cx);
                                        }
                                    });
                                })
                            })
                            .child(if enabled {
                                "Turn off app context"
                            } else {
                                "Enable app context"
                            }),
                        )
                    }),
            )
            .child(label(
                LOCAL_FOCUS_PRIVACY_NOTE,
                LABEL_SM_PX,
                theme::rambutan_500(),
            ))
            .when(live && !hub.local_focus.feedback.is_empty(), |el| {
                el.child(
                    label(
                        hub.local_focus.feedback.clone(),
                        LABEL_SM_PX,
                        theme::rambutan_400(),
                    )
                    .id("desktop-local-focus-status")
                    .role(Role::Status),
                )
            })
            .when_some(hub.local_focus.load_errors.get(meeting_id), |el, error| {
                el.child(
                    label(error.clone(), LABEL_SM_PX, theme::lychee_400())
                        .id("desktop-local-focus-load-error")
                        .role(Role::Status),
                )
            })
            .when_some(rows.filter(|rows| !rows.is_empty()), |el, rows| {
                el.child(label(
                    format!(
                        "Latest {} of {} saved app changes, screenshot unavailable",
                        rows.len().min(10),
                        rows.len()
                    ),
                    LABEL_SM_PX,
                    theme::rambutan_500(),
                ))
                .children(rows.iter().rev().take(10).map(|row| {
                    label(
                        format!(
                            "{}, {}",
                            format_started_at(
                                EpochMs::saturating_from_i64(row.observed_at_ms).as_f64()
                            ),
                            row.label()
                        ),
                        LABEL_SM_PX,
                        theme::rambutan_400(),
                    )
                }))
            })
            .into_any_element()
    }

    fn render_meeting_toolbar(&self, meeting_id: &str, cx: &Context<'_, Self>) -> AnyElement {
        let density = self.page_bar_density();
        let hub = self.meetings_hub.read(cx);
        let meeting = hub.meeting(meeting_id);
        let blocked = hub.meeting_action_blocked(meeting_id);
        let meeting_id = meeting_id.to_owned();
        // The meeting's row in the window's top bar: back and the section
        // jumps, space that drags the window, then the meeting's actions.
        let header = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .child(
                        Self::page_bar_button(
                            "desktop-meeting-back",
                            WebButtonVariant::Ghost,
                            bruhs_ui::icons::ARROW_LEFT,
                            "Meetings",
                            "Back to Meetings",
                            density > PageBarDensity::Icons,
                        )
                        .map(|el| on_press_view(el, cx, |this, _, cx| this.open_meetings_list(cx))),
                    )
                    .when(density == PageBarDensity::Full, |el| {
                        el.children([(true, "Summary"), (false, "Transcript")].map(
                            |(summary, title)| {
                                web_button(
                                    SharedString::from(format!("desktop-meeting-jump-{title}")),
                                    WebButtonVariant::Ghost,
                                    WebButtonSize::Small,
                                    ButtonState::Enabled,
                                )
                                .debug_selector(move || format!("desktop-meeting-jump-{title}"))
                                .child(title)
                                .map(|el| {
                                    on_press_view(el, cx, move |this, window, cx| {
                                        this.jump_to_meeting_section(summary, window, cx);
                                    })
                                })
                            },
                        ))
                    }),
            )
            .child(crate::views::page_header::drag_space())
            .when_some(meeting, |el, meeting| {
                let mut commands = Vec::new();
                if !blocked {
                    if meeting.summary.is_some() {
                        commands.push((
                            "regenerate",
                            "Re-summarize",
                            assets::CLIPBOARD_LIST_ICON_PATH,
                        ));
                    }
                    commands.push(("check", "Check server requests", assets::REFRESH_ICON_PATH));
                    commands.push((
                        "observations",
                        if meeting.skip_observations {
                            "Allow observation extraction"
                        } else {
                            "Skip observation extraction"
                        },
                        bruhs_ui::icons::SETTINGS,
                    ));
                    if meeting.summary.is_some()
                        && !meeting.skip_observations
                        && hub.prefs.personality.extract_observations
                    {
                        commands.push((
                            "extract",
                            "Extract observations again",
                            bruhs_ui::icons::LIST_CHECKS,
                        ));
                    }
                    // A recording meeting cannot be deleted; stop it first.
                    if hub.live_meeting_id.as_deref() != Some(meeting_id.as_str()) {
                        commands.push((
                            "delete",
                            DELETE_MEETING_TITLE,
                            bruhs_ui::icons::IconName::Trash.path(),
                        ));
                    }
                }
                let chat_id = meeting_id.clone();
                el.child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .child(self.render_folder_menu(
                            bruhs_models::MeetingFolderItem::Meeting(meeting_id.clone()),
                            density > PageBarDensity::Icons,
                            cx,
                        ))
                        .child(self.linked_note_button(
                            &meeting_id,
                            density == PageBarDensity::Full,
                            cx,
                        ))
                        .child(
                            Self::page_bar_button(
                                "desktop-meeting-chat",
                                WebButtonVariant::Outline,
                                assets::MESSAGE_SQUARE_ICON_PATH,
                                "Chat",
                                "Chat with this meeting",
                                density == PageBarDensity::Full,
                            )
                            .map(|el| {
                                on_press_view(el, cx, move |this, _, cx| {
                                    this.meetings_hub.update(cx, |hub, cx| {
                                        hub.open_meeting_chat(chat_id.clone(), cx)
                                    });
                                })
                            }),
                        )
                        .when(!commands.is_empty(), |el| {
                            let skip = meeting.skip_observations;
                            el.child(self.detail_actions_menu(
                                "desktop-meeting-more-actions",
                                "More meeting actions",
                                commands,
                                move |this, command, window, cx| {
                                    let id = meeting_id.clone();
                                    let action = match command {
                                        "delete" => {
                                            this.request_record_delete(window, cx);
                                            return;
                                        }
                                        "regenerate" => actions::MeetingButtonAction::Generate,
                                        "check" => actions::MeetingButtonAction::DiscoverPending,
                                        "extract" => actions::MeetingButtonAction::Reextract,
                                        "observations" => {
                                            this.meetings_hub.update(cx, |hub, cx| {
                                                hub.set_skip_observations(id, !skip, cx)
                                            });
                                            return;
                                        }
                                        _ => return,
                                    };
                                    this.invoke_meeting_action(id, action, cx);
                                },
                                cx,
                            ))
                        }),
                )
            });
        self.in_top_bar(header).into_any_element()
    }

    fn render_meeting_header(&self, meeting_id: &str, cx: &Context<'_, Self>) -> AnyElement {
        let hub = self.meetings_hub.read(cx);
        let meeting = hub.meeting(meeting_id);
        let title = meeting.map_or_else(|| "Meeting".to_string(), |m| m.title.clone());
        let status = hub.meeting_action_status(meeting_id);
        let blocked = hub.meeting_action_blocked(meeting_id);

        div()
            .id("desktop-meeting-header")
            .when_some(self.transcript_section_focus(true), |el, focus| {
                el.track_focus(&focus)
            })
            .w_full()
            .max_w(px(PAGE_MAX_WIDTH_PX))
            .px(px(PAGE_GUTTER_PX))
            .pt_4()
            .pb_3()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .id("desktop-meeting-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(title.clone())
                            .font_family(theme::HEADING_FONT_FAMILY)
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(20.0))
                            .line_height(relative(1.35))
                            .text_color(theme::rambutan_100())
                            .child(title),
                    )
                    .when_some(meeting, |el, m| {
                        el.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    svg()
                                        .path(assets::CALENDAR_ICON_PATH)
                                        .size(px(14.0))
                                        .text_color(theme::rambutan_400()),
                                )
                                .child(label(
                                    format_started_at(m.started_at_ms),
                                    LABEL_SM_PX,
                                    theme::rambutan_400(),
                                ))
                                .children(m.ended_at_ms.map(|end| {
                                    label(
                                        format_duration(end - m.started_at_ms),
                                        LABEL_SM_PX,
                                        theme::rambutan_400(),
                                    )
                                })),
                        )
                    }),
            )
            .children(
                status
                    .as_ref()
                    .map(|status| self.render_meeting_action_status(meeting_id, status, cx)),
            )
            .when_some(meeting, |el, meeting| {
                let summary = meeting.summary.as_ref();
                el.child(
                    div()
                        .id("desktop-meeting-summary")
                        .debug_selector(|| "desktop-meeting-summary".into())
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(theme::longan_800())
                        .bg(theme::longan_900().opacity(0.4))
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(meeting_heading("Summary", 2))
                                .when(summary.is_none(), |el| {
                                    el.child(self.meeting_action_button(
                                        "desktop-meeting-resummarize",
                                        "Generate summary",
                                        meeting_id,
                                        actions::MeetingButtonAction::Generate,
                                        blocked,
                                        cx,
                                    ))
                                }),
                        )
                        .child(match summary {
                            Some(summary) => self.render_meeting_recap(meeting_id, summary, cx),
                            None => body(
                                if status.as_ref().is_some_and(|status| status.busy) {
                                    "Working on this meeting…"
                                } else {
                                    "Generate a summary from the saved transcript."
                                },
                                BODY_PX,
                                theme::rambutan_400(),
                            )
                            .into_any_element(),
                        }),
                )
                .children(self.render_meeting_tasks(meeting_id, cx))
            })
            .into_any_element()
    }

    fn render_meeting_recap(
        &self,
        meeting_id: &str,
        summary: &bruhs_models::MeetingSummary,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let hub = self.meetings_hub.read(cx);
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                body(summary.tldr.clone(), H4_PX, theme::rambutan_200()).line_height(relative(1.6)),
            )
            .when(!summary.decisions.is_empty(), |el| {
                el.child(
                    div().child(meeting_heading("Decisions", 3)).children(
                        summary
                            .decisions
                            .iter()
                            .enumerate()
                            .map(|(index, decision)| {
                                let source = hub.segments.get(meeting_id).and_then(|rows| {
                                    bruhs_models::TranscriptSegment::find_excerpt(rows, decision)
                                });
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .py_2()
                                    .when(index > 0, |el| {
                                        el.border_t_1().border_color(theme::longan_800())
                                    })
                                    .child(
                                        body(decision.clone(), BODY_PX, theme::rambutan_200())
                                            .min_w_0()
                                            .flex_1(),
                                    )
                                    .when_some(source, |row, (position, segment)| {
                                        let time = segment.time_label();
                                        let id = segment.id.clone();
                                        row.child(
                                            web_button(
                                                ("meeting-decision-source", index),
                                                WebButtonVariant::Ghost,
                                                WebButtonSize::Small,
                                                ButtonState::Enabled,
                                            )
                                            .debug_selector(move || {
                                                format!("desktop-meeting-decision-source-{index}")
                                            })
                                            .flex_shrink_0()
                                            .bg(theme::blueberry_500().opacity(0.1))
                                            .text_color(theme::blueberry_400())
                                            .aria_label(format!("Go to transcript at {time}"))
                                            .child(
                                                svg()
                                                    .path(bruhs_ui::icons::LIST_CHECKS)
                                                    .size(px(12.0))
                                                    .text_color(theme::blueberry_400()),
                                            )
                                            .child(time)
                                            .map(
                                                |el| {
                                                    on_press_view(
                                                        el,
                                                        cx,
                                                        move |this, window, cx| {
                                                            this.reveal_transcript_row(
                                                                position,
                                                                id.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )
                                                },
                                            ),
                                        )
                                    })
                            }),
                    ),
                )
            })
            .when(!summary.action_items.is_empty(), |el| {
                el.child(
                    div().child(meeting_heading("Action items", 3)).children(
                        summary
                            .action_items
                            .iter()
                            .enumerate()
                            .map(|(index, item)| {
                                div()
                                    .py_2()
                                    .when(index > 0, |el| {
                                        el.border_t_1().border_color(theme::longan_800())
                                    })
                                    .child(body(item.text.clone(), BODY_PX, theme::rambutan_200()))
                                    .children(
                                        item.due_hint
                                            .as_ref()
                                            .filter(|due| !due.trim().is_empty())
                                            .map(|due| {
                                                label(
                                                    due.clone(),
                                                    LABEL_SM_PX,
                                                    theme::rambutan_400(),
                                                )
                                            }),
                                    )
                            }),
                    ),
                )
            })
            .when(!summary.topics.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(meeting_heading("Topics", 3))
                        .children(summary.topics.iter().map(|topic| {
                            div()
                                .child(label(topic.title.clone(), LABEL_PX, theme::rambutan_200()))
                                .children(topic.bullets.iter().map(|bullet| {
                                    body(bullet.clone(), BODY_SM_PX, theme::rambutan_400()).pl_2()
                                }))
                        })),
                )
            })
            .into_any_element()
    }

    fn render_meeting_transcript_header(
        &self,
        meeting_id: &str,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let hub = self.meetings_hub.read(cx);
        let empty = hub.segments.get(meeting_id).is_none_or(Vec::is_empty);
        div()
            .id("desktop-meeting-transcript-heading")
            .debug_selector(|| "desktop-meeting-transcript-heading".into())
            .when_some(self.transcript_section_focus(false), |el, focus| {
                el.track_focus(&focus)
            })
            .w_full()
            .max_w(px(PAGE_MAX_WIDTH_PX))
            .px(px(PAGE_GUTTER_PX))
            .pt_3()
            .pb_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(meeting_heading("Transcript", 2))
            .when(empty, |el| {
                el.child(
                    self.render_muted_box("No transcript has been saved for this meeting yet."),
                )
            })
            .into_any_element()
    }

    fn render_muted_box(&self, text: &'static str) -> AnyElement {
        div()
            .rounded(px(8.0))
            .border_1()
            .border_color(theme::longan_800())
            .bg(theme::longan_900().opacity(0.4))
            .px_3()
            .py_2()
            .font_family(crate::theme::FontFace::Interface.with_default(BODY_FONT))
            .text_size(px(BODY_SM_PX))
            .text_color(theme::rambutan_500())
            .child(text)
            .into_any_element()
    }

    /// Web `SpeakerChip`: click renames inline, `▾` links clustered
    /// speakers to a person.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors the web SpeakerChip's props one to one"
    )]
    fn render_speaker_chip(
        &self,
        meeting_id: String,
        speaker_id: Option<String>,
        group_index: usize,
        label_text: String,
        text_color: Hsla,
        ring_color: Hsla,
        people: &[Arc<PersonProfile>],
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let Some(sid) = speaker_id else {
            return div()
                .rounded(px(4.0))
                .border_1()
                .border_color(ring_color)
                .px_2()
                .py(px(2.0))
                .opacity(0.6)
                .font_family(crate::theme::FontFace::Interface.with_default(LABEL_FONT))
                .text_size(px(LABEL_PX))
                .text_color(text_color)
                .child(label_text)
                .into_any_element();
        };
        let editing = self
            .editing_speaker
            .as_ref()
            .is_some_and(|speaker| speaker.is(&meeting_id, &sid))
            && self.transcript_editor_is_at(group_index);
        if editing {
            return div()
                .debug_selector(move || format!("desktop-speaker-editor-{group_index}"))
                .w(px(120.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(ring_color)
                // Web `px-2` inside an inset ring; here the 1px border takes one.
                .px(px(7.0))
                .capture_action(cx.listener(|this, _: &InputEscape, _window, cx| {
                    this.cancel_speaker_rename(cx);
                    cx.stop_propagation();
                }))
                .child(
                    Input::new(&self.speaker_rename_input)
                        .appearance(false)
                        .px_0()
                        .aria_label("Speaker name"),
                )
                .into_any_element();
        }
        let is_linkable = sid.starts_with("them_") || sid == "them";
        let menu_open = self
            .speaker_menu
            .as_ref()
            .is_some_and(|speaker| speaker.is(&meeting_id, &sid));
        let speaker_ref = SpeakerRef::new(&meeting_id, &sid);
        let (speaker_edit, label_edit) = (speaker_ref.clone(), label_text.clone());
        let speaker_menu = speaker_ref;
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(
                div()
                    .id(("desktop-speaker-chip", group_index))
                    .debug_selector(move || format!("desktop-speaker-chip-{group_index}"))
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(ring_color)
                    .px_2()
                    .py(px(2.0))
                    .font_family(crate::theme::FontFace::Interface.with_default(LABEL_FONT))
                    .text_size(px(LABEL_PX))
                    .text_color(text_color)
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(format!("Rename speaker {label_text}"))
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .cursor_pointer()
                    .hover(|el| el.opacity(0.8))
                    .on_click(cx.listener(move |this, _ev, window, cx| {
                        if let Some(speaker) = speaker_edit.clone() {
                            this.begin_speaker_rename(
                                speaker,
                                label_edit.clone(),
                                group_index,
                                window,
                                cx,
                            );
                        }
                    }))
                    .child(label_text),
            )
            .when(is_linkable, |el| {
                el.child(
                    div()
                        .id(("desktop-speaker-link", group_index))
                        .debug_selector(move || format!("desktop-speaker-link-{group_index}"))
                        .px(px(2.0))
                        .font_family(crate::theme::FontFace::Interface.with_default(LABEL_FONT))
                        .text_size(px(LABEL_SM_PX))
                        .text_color(text_color)
                        .opacity(0.6)
                        .tab_index(0)
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                        .role(Role::Button)
                        .aria_label("Link to person...")
                        .cursor_pointer()
                        .hover(|el| el.opacity(1.0))
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.speaker_menu = if this.speaker_menu == speaker_menu {
                                None
                            } else {
                                speaker_menu.clone()
                            };
                            cx.notify();
                        }))
                        .child("▾"),
                )
            })
            .when(menu_open, |el| {
                el.child(self.render_speaker_link_menu(meeting_id.clone(), sid.clone(), people, cx))
            })
            .into_any_element()
    }

    fn render_speaker_link_menu(
        &self,
        meeting_id: String,
        speaker_id: String,
        people: &[Arc<PersonProfile>],
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let mut menu = div()
            .absolute()
            .top(relative(1.0))
            .left_0()
            .mt_1()
            .occlude()
            .min_w(px(160.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(theme::longan_700())
            .bg(theme::longan_900())
            .py_1()
            .flex()
            .flex_col()
            .child(
                label("Link to person...", LABEL_SM_PX, theme::rambutan_500())
                    .px_2()
                    .pb_1(),
            );
        if people.is_empty() {
            menu = menu.child(
                label("No profiles yet", LABEL_PX, theme::rambutan_500())
                    .px_2()
                    .py_1(),
            );
        } else {
            for (i, person) in people.iter().enumerate() {
                let (mid, sid) = (meeting_id.clone(), speaker_id.clone());
                let (pid, name) = (person.id.clone(), person.display_name.clone());
                menu = menu.child(
                    div()
                        .id(("desktop-speaker-link-person", i))
                        .w_full()
                        .px_2()
                        .py_1()
                        .font_family(crate::theme::FontFace::Interface.with_default(LABEL_FONT))
                        .text_size(px(LABEL_PX))
                        .text_color(theme::rambutan_200())
                        .tab_index(0)
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                        .role(Role::Button)
                        .aria_label(format!("Link to {}", person.display_name))
                        .cursor_pointer()
                        .hover(|el| el.bg(theme::fill_hover()))
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.speaker_menu = None;
                            let (mid, sid, pid, name) =
                                (mid.clone(), sid.clone(), pid.clone(), name.clone());
                            this.meetings_hub
                                .update(cx, |hub, cx| hub.link_speaker(mid, sid, pid, name, cx));
                        }))
                        .child(person.display_name.clone()),
                );
            }
        }
        menu.child(
            div()
                .id("desktop-speaker-link-cancel")
                .w_full()
                .px_2()
                .py_1()
                .mt_1()
                .font_family(crate::theme::FontFace::Interface.with_default(LABEL_FONT))
                .text_size(px(LABEL_PX))
                .text_color(theme::rambutan_500())
                .tab_index(0)
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(|el| el.border_color(theme::persimmon_400()))
                .role(Role::Button)
                .aria_label("Cancel")
                .cursor_pointer()
                .hover(|el| el.bg(theme::fill_hover()))
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    this.speaker_menu = None;
                    cx.notify();
                }))
                .child("Cancel"),
        )
        .into_any_element()
    }

    fn begin_speaker_rename(
        &mut self,
        speaker: SpeakerRef,
        current: String,
        group_index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.speaker_menu = None;
        self.editing_speaker = Some(speaker);
        self.pin_transcript_editor(Some(group_index), cx);
        self.speaker_rename_input.update(cx, |input, cx| {
            input.set_value(current, window, cx);
        });
        self.speaker_rename_input
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
        cx.notify();
    }

    /// Enter in the speaker input: commit; Escape: cancel.
    pub(super) fn commit_speaker_rename(&mut self, cx: &mut Context<'_, Self>) {
        self.pin_transcript_editor(None, cx);
        let Some(SpeakerRef {
            meeting_id,
            speaker_id,
        }) = self.editing_speaker.take()
        else {
            return;
        };
        let label = self.speaker_rename_input.read(cx).value().to_string();
        if !label.trim().is_empty() {
            self.meetings_hub.update(cx, |hub, cx| {
                hub.rename_speaker(
                    meeting_id.into_inner(),
                    speaker_id.into_inner(),
                    label.trim().to_string(),
                    cx,
                )
            });
        }
        cx.notify();
    }

    pub(super) fn cancel_speaker_rename(&mut self, cx: &mut Context<'_, Self>) {
        self.pin_transcript_editor(None, cx);
        self.editing_speaker = None;
        cx.notify();
    }

    // ── Live pill ────────────────────────────────────────────────────────

    pub(super) fn open_meeting_dock(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.meetings_hub.read(cx).live_meeting().is_none() {
            return;
        }
        if let Some(dock) = self.meeting_dock {
            // Re-entering from the workspace also recovers a pill left on a
            // disconnected monitor. Do not reuse unverified screen coordinates.
            let _ = dock.update(cx, |_, dock, _| dock.remove_window());
        }
        match crate::views::meeting_dock::open(self.meetings_hub.clone(), window, cx) {
            Ok(dock) => self.meeting_dock = Some(dock),
            Err(error) => {
                tracing::warn!("could not open the meeting dock: {error}");
                self.meetings_hub.update(cx, |hub, cx| {
                    hub.show_notice(
                        format!("Could not open the meeting dock: {error}"),
                        true,
                        cx,
                    )
                });
            }
        }
    }

    /// Web `MeetingLive`: bottom-centre pill (dot · elapsed · levels ·
    /// title · Stop) with the live segments above it.
    pub(super) fn render_live_meeting_pill(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let hub = self.meetings_hub.read(cx);
        let meeting = hub.live_meeting()?;
        let has_segments = hub
            .segments
            .get(&meeting.id)
            .is_some_and(|segments| !segments.is_empty());
        let elapsed = format_elapsed((EpochMs::now().as_f64() - meeting.started_at_ms).max(0.0));
        let mut stack = div()
            .absolute()
            .bottom(px(16.0))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .occlude();
        if let Some(panel) = self.render_meeting_suggestions(cx) {
            stack = stack.child(panel);
        }
        if has_segments {
            stack = stack.child(
                div()
                    .id("desktop-live-segments")
                    .w(px(LIVE_PANEL_WIDTH_PX))
                    .max_h(px(LIVE_PANEL_MAX_HEIGHT_PX))
                    .rounded(px(8.0))
                    .bg(theme::longan_900().opacity(0.95))
                    .border_1()
                    .border_color(theme::longan_700())
                    .px_3()
                    .py_2()
                    .child(self.render_transcript_list(&meeting.id, false, cx)),
            );
        }
        let levels = hub.audio_meter.clone();
        stack = stack.child(
            div()
                .debug_selector(|| "desktop-live-pill".to_string())
                .flex()
                .items_center()
                .gap_3()
                .rounded(px(8.0))
                .bg(theme::longan_900().opacity(0.95))
                .border_1()
                .border_color(theme::longan_700())
                .px_4()
                .py(px(10.0))
                .child(
                    div()
                        .size(px(8.0))
                        .rounded_full()
                        .bg(theme::persimmon_500()),
                )
                .child(
                    label(elapsed, LABEL_PX, theme::persimmon_400())
                        .font_features(theme::tabular_nums()),
                )
                .child(levels)
                .child(
                    web_button(
                        "desktop-live-dock",
                        WebButtonVariant::Ghost,
                        WebButtonSize::Default,
                        ButtonState::Enabled,
                    )
                    .aria_label("Compact meeting dock")
                    .map(|el| {
                        on_press_view(el, cx, |this, window, cx| {
                            this.open_meeting_dock(window, cx)
                        })
                    })
                    .child("Dock"),
                )
                .child(body(
                    meeting.title.clone(),
                    BODY_SM_PX,
                    theme::rambutan_100(),
                ))
                .children(
                    self.render_meeting_suggestions_toggle(cx)
                        .unwrap_or_default(),
                )
                .child(
                    web_button(
                        "desktop-live-stop",
                        WebButtonVariant::Ghost,
                        WebButtonSize::Default,
                        ButtonState::Enabled,
                    )
                    .aria_label("Stop recording")
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.meetings_hub.update(cx, |hub, cx| hub.stop_live(cx));
                    }))
                    .child("Stop"),
                ),
        );
        Some(stack.into_any_element())
    }

    // ── Search page ──────────────────────────────────────────────────────

    fn build_universal_search_index(&self, cx: &Context<'_, Self>) -> SearchIndex {
        let hub = self.meetings_hub.read(cx);
        let mut documents = Vec::new();
        let project_names = self
            .projects
            .iter()
            .map(|project| (project.id.as_str(), project.name.as_str()))
            .collect::<HashMap<_, _>>();
        let mut project_task_counts = HashMap::<&str, usize>::new();
        for item in &self.work_items {
            if let Some(project_id) = item.project_id.as_deref() {
                *project_task_counts.entry(project_id).or_default() += 1;
            }
        }

        documents.extend(self.threads.iter().map(|thread| {
            let chat = thread.chat.read(cx);
            SearchDocument::new(
                &thread.id,
                SearchKind::Thread,
                &chat.thread_title,
                &thread.project_name,
                search_join([
                    thread.branch.clone().unwrap_or_default(),
                    thread.project_path.clone(),
                ]),
                thread.updated_at_ms.as_millis(),
            )
        }));
        documents.extend(self.work_items.iter().map(|item| {
            SearchDocument::new(
                &item.id,
                SearchKind::Task,
                &item.title,
                item.project_id
                    .as_deref()
                    .and_then(|id| project_names.get(id).copied())
                    .unwrap_or("No project"),
                search_join([
                    item.description.clone().unwrap_or_default(),
                    item.due_date.clone().unwrap_or_default(),
                    item.status.label().to_string(),
                    item.priority.label().to_string(),
                    item.planning.cycle.clone().unwrap_or_default(),
                    item.planning.waiting_on.clone().unwrap_or_default(),
                    item.planning
                        .recurrence
                        .map_or_else(String::new, |rule| rule.label().to_string()),
                ]),
                item.updated_at.as_millis(),
            )
        }));
        documents.extend(self.projects.iter().map(|project| {
            let task_count = project_task_counts
                .get(project.id.as_str())
                .copied()
                .unwrap_or_default();
            SearchDocument::new(
                &project.id,
                SearchKind::Project,
                &project.name,
                format!(
                    "{task_count} task{}",
                    if task_count == 1 { "" } else { "s" }
                ),
                "",
                0,
            )
        }));
        documents.extend(self.calendar_events.iter().map(|event| {
            SearchDocument::new(
                &event.id,
                SearchKind::Event,
                &event.title,
                if event.all_day {
                    "All day event"
                } else {
                    "Calendar event"
                },
                event.notes.clone().unwrap_or_default(),
                event.start_at.assume_utc().as_millis(),
            )
        }));
        documents.extend(self.scheduling_preferences.links.iter().map(|link| {
            SearchDocument::new(
                &link.id,
                SearchKind::SchedulingLink,
                &link.title,
                format!("{} minutes, #/book/{}", link.duration_minutes, link.slug),
                format!(
                    "{} hour notice, {} day window",
                    link.minimum_notice_hours, link.booking_window_days
                ),
                self.scheduling_preferences.updated_at_ms,
            )
        }));
        documents.extend(self.life_context.finance.accounts.iter().map(|account| {
            SearchDocument::new(
                &account.id,
                SearchKind::Finance,
                &account.name,
                format!("{} account", account.kind.label()),
                account.institution.clone().unwrap_or_default(),
                account.updated_at_ms,
            )
        }));
        documents.extend(
            self.life_context
                .finance
                .transactions
                .iter()
                .map(|transaction| {
                    SearchDocument::new(
                        &transaction.id,
                        SearchKind::Finance,
                        &transaction.merchant,
                        &transaction.category,
                        transaction.note.clone().unwrap_or_default(),
                        transaction.occurred_at_ms,
                    )
                }),
        );
        documents.extend(self.life_context.finance.budgets.iter().map(|budget| {
            SearchDocument::new(
                &budget.id,
                SearchKind::Finance,
                &budget.category,
                "Monthly budget",
                "",
                self.life_context.finance.updated_at_ms,
            )
        }));
        documents.extend(
            self.life_context
                .finance
                .income_streams
                .iter()
                .map(|income| {
                    SearchDocument::new(
                        &income.id,
                        SearchKind::Finance,
                        &income.name,
                        "Income stream",
                        "",
                        self.life_context.finance.updated_at_ms,
                    )
                }),
        );
        documents.extend(self.life_context.finance.holdings.iter().map(|holding| {
            SearchDocument::new(
                &holding.id,
                SearchKind::Finance,
                &holding.symbol,
                "Holding",
                &holding.name,
                holding.updated_at_ms,
            )
        }));
        documents.extend(self.life_context.health.workouts.iter().map(|workout| {
            SearchDocument::new(
                &workout.id,
                SearchKind::Health,
                &workout.activity,
                "Workout",
                format!("{} minutes", workout.duration_minutes),
                workout.occurred_at_ms,
            )
        }));
        documents.extend(self.life_context.health.sleep.iter().map(|sleep| {
            SearchDocument::new(
                &sleep.id,
                SearchKind::Health,
                "Sleep log",
                format!("{} minutes", sleep.duration_minutes),
                format!("{}% quality", sleep.quality_percent),
                sleep.ended_at_ms,
            )
        }));
        documents.extend(self.life_context.health.recovery.iter().map(|recovery| {
            SearchDocument::new(
                &recovery.id,
                SearchKind::Health,
                "Recovery log",
                format!("{}%", recovery.score_percent),
                recovery.note.clone().unwrap_or_default(),
                recovery.recorded_at_ms,
            )
        }));
        documents.extend(self.life_context.health.habits.iter().map(|habit| {
            SearchDocument::new(
                &habit.id,
                SearchKind::Health,
                &habit.title,
                "Habit",
                format!("{} days/week", habit.target_days_per_week),
                self.life_context.health.updated_at_ms,
            )
        }));
        documents.extend(hub.shown_google_events().map(|event| {
            SearchDocument::new(
                &event.id,
                SearchKind::Event,
                &event.title,
                "Google Calendar",
                search_join(
                    event
                        .notes
                        .clone()
                        .into_iter()
                        .chain(event.location.clone())
                        .chain(event.attendees.iter().map(|attendee| {
                            attendee
                                .display_name
                                .clone()
                                .unwrap_or_else(|| attendee.email.clone())
                        })),
                ),
                event.updated_at,
            )
        }));
        documents.extend(hub.meetings.iter().map(|meeting| {
            let summary = meeting
                .summary
                .as_ref()
                .map_or_else(String::new, |summary| {
                    search_join(
                        std::iter::once(summary.tldr.clone())
                            .chain(summary.decisions.iter().cloned())
                            .chain(summary.action_items.iter().map(|item| item.text.clone()))
                            .chain(summary.topics.iter().flat_map(|topic| {
                                std::iter::once(topic.title.clone())
                                    .chain(topic.bullets.iter().cloned())
                            })),
                    )
                });
            SearchDocument::new(
                &meeting.id,
                SearchKind::Meeting,
                &meeting.title,
                match meeting.status {
                    MeetingStatus::Live => "Live meeting",
                    MeetingStatus::Ended => "Meeting",
                    MeetingStatus::Failed => "Interrupted meeting",
                },
                summary,
                meeting.updated_at,
            )
        }));
        documents.extend(self.meeting_notes.iter().map(SearchDocument::from));
        documents.extend(hub.people.iter().map(|person| {
            SearchDocument::new(
                &person.id,
                SearchKind::Person,
                &person.display_name,
                format!(
                    "{} observation{}",
                    person.observations.len(),
                    if person.observations.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
                search_join(
                    person
                        .aliases
                        .iter()
                        .cloned()
                        .chain(person.observations.iter().map(|item| item.text.clone())),
                ),
                person.updated_at,
            )
        }));
        documents.extend(self.captures.iter().filter_map(|record| {
            if record.target_id.is_some() {
                return None;
            }
            let (kind, subtitle) = match record.kind {
                CaptureKind::Note => (SearchKind::Document, "Captured note"),
                CaptureKind::MessageDraft => (SearchKind::Conversation, "Message draft"),
                CaptureKind::Task | CaptureKind::Event | CaptureKind::Contact => return None,
            };
            Some(SearchDocument::new(
                &record.id,
                kind,
                &record.title,
                subtitle,
                &record.body,
                record.updated_at_ms,
            ))
        }));
        documents.extend(self.inbox_conversations.iter().map(|conversation| {
            SearchDocument::new(
                &conversation.id,
                SearchKind::Conversation,
                &conversation.subject,
                format!(
                    "{}, {}",
                    conversation.source.label(),
                    conversation
                        .participants
                        .iter()
                        .map(|participant| participant.display_name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                search_join(
                    conversation
                        .messages
                        .iter()
                        .map(|message| message.body.clone()),
                ),
                conversation.updated_at_ms,
            )
        }));
        documents.extend(self.knowledge_documents.iter().map(|document| {
            SearchDocument::new(
                &document.id,
                SearchKind::Document,
                &document.title,
                document
                    .tags
                    .iter()
                    .map(|tag| format!("#{tag}"))
                    .collect::<Vec<_>>()
                    .join(" "),
                search_join(
                    std::iter::once(document.body_markdown.clone())
                        .chain(document.links.iter().map(|link| link.label.clone())),
                ),
                document.updated_at_ms,
            )
        }));
        documents.extend(self.source_clips.iter().map(|clip| {
            SearchDocument::new(
                &clip.id,
                SearchKind::Clip,
                &clip.title,
                &clip.source_url,
                search_join([
                    clip.excerpt.clone(),
                    clip.source_name.clone(),
                    clip.author.clone(),
                    clip.tags.join(" "),
                ]),
                clip.updated_at_ms,
            )
        }));

        let meeting_metadata = hub
            .meetings
            .iter()
            .map(|meeting| {
                (
                    meeting.id.as_str(),
                    (meeting.title.as_str(), meeting.updated_at),
                )
            })
            .collect::<HashMap<_, _>>();
        let mut seen_segments = HashSet::new();
        for segment in hub
            .segments
            .values()
            .flatten()
            .filter(|segment| !segment.partial)
        {
            if !seen_segments.insert(segment.id.as_str()) {
                continue;
            }
            let (title, updated_at) = meeting_metadata
                .get(segment.meeting_id.as_str())
                .copied()
                .unwrap_or(("Unknown meeting", 0));
            documents.push(SearchDocument::new(
                &segment.meeting_id,
                SearchKind::Transcript,
                title,
                "Meeting transcript",
                &segment.text,
                updated_at,
            ));
        }

        SearchIndex::new(documents)
    }

    pub(super) fn universal_search(
        &self,
        query: &str,
        cx: &Context<'_, Self>,
    ) -> (usize, Vec<SearchHit>) {
        let mut revision = DefaultHasher::new();
        self.meetings_hub
            .read(cx)
            .search_revision()
            .hash(&mut revision);
        self.threads.len().hash(&mut revision);
        self.work_items.len().hash(&mut revision);
        self.projects.len().hash(&mut revision);
        self.calendar_events.len().hash(&mut revision);
        self.scheduling_preferences
            .updated_at_ms
            .hash(&mut revision);
        self.life_context.finance.updated_at_ms.hash(&mut revision);
        self.life_context.health.updated_at_ms.hash(&mut revision);
        self.captures.len().hash(&mut revision);
        self.meeting_notes.len().hash(&mut revision);
        for document in &self.knowledge_documents {
            document.id.hash(&mut revision);
            document.updated_at_ms.hash(&mut revision);
        }
        for clip in &self.source_clips {
            clip.id.hash(&mut revision);
            clip.updated_at_ms.hash(&mut revision);
        }
        let source_revision = revision.finish();
        let mut cache = self.universal_search_index.borrow_mut();
        if cache
            .as_ref()
            .is_some_and(|cached| cached.revision != source_revision)
        {
            *cache = None;
        }
        let cached = cache.get_or_insert_with(|| CachedUniversalSearch {
            revision: source_revision,
            index: self.build_universal_search_index(cx),
            last_search: None,
        });
        // Repaints and keyboard navigation reuse the current ranking.
        let query = query.trim();
        if let Some((_, hits)) = cached
            .last_search
            .as_ref()
            .filter(|(last, _)| last == query)
        {
            return (cached.index.len(), hits.clone());
        }
        let hits = cached.index.search(query, SEARCH_LIMIT);
        cached.last_search = Some((query.to_owned(), hits.clone()));
        (cached.index.len(), hits)
    }

    pub(super) fn open_universal_search_hit(
        &mut self,
        hit: SearchHit,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        use super::search_record_detail::SelectedSearchRecord;

        self.selected_search_record = None;
        let id = &hit.document.id;
        match hit.document.kind {
            SearchKind::Thread => self.select_thread_by_id(id, cx),
            SearchKind::Task => {
                self.active_view = AppView::Tasks;
                self.selected_project_id = None;
                self.close_transient_surfaces();
                self.select_work_item_by_id(id, window, cx);
            }
            SearchKind::Project => {
                self.selected_project_id = Some(id.clone());
                self.selected_work_item_id = None;
                self.active_view = AppView::Tasks;
                self.close_transient_surfaces();
                self.persist_and_notify(cx);
            }
            SearchKind::Event => {
                if self.calendar_events.iter().any(|event| event.id == *id) {
                    self.open_event_edit(id.clone(), window, cx);
                } else {
                    self.open_search_record(
                        SelectedSearchRecord::ExternalEvent(id.clone()),
                        window,
                        cx,
                    );
                }
            }
            SearchKind::SchedulingLink => {
                self.open_search_record(
                    SelectedSearchRecord::SchedulingLink(id.clone()),
                    window,
                    cx,
                );
            }
            SearchKind::Meeting | SearchKind::Transcript => {
                self.open_meeting_detail(id.clone(), cx);
            }
            SearchKind::MeetingNote => self.open_local_meeting_note(id.clone(), window, cx),
            SearchKind::Person => {
                self.activate_sidebar_view(AppView::People, window, cx);
                self.expanded_person_id = Some(id.clone());
                cx.notify();
            }
            SearchKind::Document => {
                if self
                    .knowledge_documents
                    .iter()
                    .any(|document| document.id == *id)
                {
                    self.select_knowledge_document(id, window, cx);
                } else {
                    self.open_capture_record(id.clone(), window, cx);
                }
            }
            SearchKind::Conversation => {
                if self
                    .inbox_conversations
                    .iter()
                    .any(|conversation| conversation.id == *id)
                {
                    self.select_inbox_conversation(id, window, cx);
                } else {
                    self.open_capture_record(id.clone(), window, cx);
                }
            }
            SearchKind::Clip => self.select_source_clip(id, window, cx),
            SearchKind::Finance => {
                self.open_search_record(
                    SelectedSearchRecord::Life(bruhs_models::SelectedLifeRecord {
                        section: DesktopLifeTab::Finance,
                        id: id.clone(),
                    }),
                    window,
                    cx,
                );
            }
            SearchKind::Health => {
                self.open_search_record(
                    SelectedSearchRecord::Life(bruhs_models::SelectedLifeRecord {
                        section: DesktopLifeTab::Health,
                        id: id.clone(),
                    }),
                    window,
                    cx,
                );
            }
        }
    }

    /// Web `SearchPage`: ranked local results across every hydrated domain.
    /// Web's Search keys while the search field has focus: Up and Down
    /// choose a result, Enter opens it, Escape clears the search. Returns
    /// whether the key was used.
    pub(super) fn search_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        if (!matches!(key, "enter" | "escape")
            && Self::move_command_selected_index(0, 0, key).is_none())
            || event.keystroke.modifiers != Modifiers::default()
            || !self.search_query_input.focus_handle(cx).is_focused(window)
            || self.search_query_input.read(cx).is_composing()
        {
            return false;
        }
        let query = self.search_query_input.read(cx).text();
        match key {
            "enter" => {
                let hits = self.search_page_hits(query, cx).1;
                let Some(hit) = hits.get(self.search_selected.min(hits.len().saturating_sub(1)))
                else {
                    return false;
                };
                self.open_universal_search_hit(hit.clone(), window, cx);
                true
            }
            "escape" => {
                self.search_query_input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.search_selected = 0;
                cx.notify();
                true
            }
            _ => {
                let count = self.search_page_hits(query, cx).1.len();
                let Some(next) =
                    Self::move_command_selected_index(self.search_selected, count, key)
                else {
                    return false;
                };
                self.search_selected = next;
                cx.notify();
                true
            }
        }
    }

    pub(super) fn render_search_page(&self, window: &Window, cx: &Context<'_, Self>) -> AnyElement {
        let search_focused = self.search_query_input.focus_handle(cx).is_focused(window);
        let query = self.search_query_input.read(cx).text();
        let (indexed_count, results) = self.search_page_hits(query, cx);
        let selected = self.search_selected.min(results.len().saturating_sub(1));
        let transcripts_loading = self.meetings_hub.read(cx).search_loading;

        let status: AnyElement = if query.trim().is_empty() {
            div()
                .rounded(px(8.0))
                .border_1()
                .border_color(theme::longan_800())
                .bg(theme::longan_900().opacity(0.3))
                .px_4()
                .py_3()
                .child(body(
                    bruhs_models::search_copy::HINT,
                    BODY_SM_PX,
                    theme::rambutan_500(),
                ))
                .into_any_element()
        } else if results.is_empty() {
            body(
                format!("No results for “{}”.", query.trim()),
                BODY_SM_PX,
                theme::rambutan_500(),
            )
            .into_any_element()
        } else {
            div()
                .id("desktop-search-results")
                .role(Role::ListBox)
                .aria_label("Search results")
                .flex()
                .flex_col()
                .gap_1()
                .children(results.into_iter().enumerate().map(|(index, hit)| {
                    let title = hit.document.title.clone();
                    let subtitle = hit.document.subtitle.clone();
                    let preview = search_preview(&hit.document.body);
                    let kind = hit.document.kind.label();
                    let icon = search_result_icon(hit.document.kind);
                    let aria_label = if subtitle.is_empty() {
                        format!("{kind}: {title}")
                    } else {
                        format!("{kind}: {title}, {subtitle}")
                    };
                    div()
                        .id(("desktop-search-hit", index))
                        .debug_selector(move || format!("desktop-search-hit-{index}"))
                        .w_full()
                        // Web: the selected result is lit and announced.
                        .aria_selected(index == selected)
                        .when(index == selected, |row| row.bg(theme::longan_800()))
                        .on_mouse_move(cx.listener(move |this, _event, _window, cx| {
                            if this.search_selected != index {
                                this.search_selected = index;
                                cx.notify();
                            }
                        }))
                        .rounded(px(8.0))
                        .px_3()
                        .py(px(10.0))
                        .flex()
                        .items_start()
                        .gap_3()
                        .tab_index(0)
                        .role(Role::ListBoxOption)
                        .aria_label(aria_label)
                        .cursor_pointer()
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .focus_visible(|element| element.border_color(theme::persimmon_400()))
                        .hover(|element| {
                            element
                                .bg(theme::fill_hover())
                                .border_1()
                                .border_color(theme::longan_700())
                        })
                        .on_click(cx.listener(move |this, _event, window, cx| {
                            this.open_universal_search_hit(hit.clone(), window, cx);
                        }))
                        .child(
                            div()
                                .mt(px(2.0))
                                .size(px(28.0))
                                .flex_shrink_0()
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(theme::ring_card())
                                .bg(theme::longan_800().opacity(0.7))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    svg()
                                        .path(icon)
                                        .size(px(14.0))
                                        .text_color(theme::rambutan_400()),
                                ),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            label(title, LABEL_PX, theme::rambutan_100())
                                                .min_w_0()
                                                .truncate(),
                                        )
                                        .child(label(kind, LABEL_SM_PX, theme::rambutan_500())),
                                )
                                .when(!subtitle.is_empty(), |element| {
                                    element.child(
                                        label(subtitle, LABEL_SM_PX, theme::blueberry_400())
                                            .truncate(),
                                    )
                                })
                                .when(!preview.is_empty(), |element| {
                                    element.child(
                                        body(preview, BODY_SM_PX, theme::rambutan_500()).truncate(),
                                    )
                                }),
                        )
                }))
                .into_any_element()
        };

        div()
            .id("desktop-search-page")
            .debug_selector(|| "desktop-search-page".to_string())
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.search_key(event, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(theme::longan_950())
            .text_color(theme::rambutan_300())
            .child(
                self.in_top_bar(
                    crate::views::page_header::page_header(
                        "Search everything",
                        Some(format!("{indexed_count} indexed").into()),
                    )
                    .child(
                        web_button(
                            "desktop-search-back",
                            WebButtonVariant::Ghost,
                            WebButtonSize::Small,
                            ButtonState::Enabled,
                        )
                        .debug_selector(|| "desktop-search-back".to_string())
                        .aria_label("Back to chat")
                        .child(
                            svg()
                                .path(bruhs_ui::icons::ARROW_LEFT)
                                .size(px(theme::ICON_XS_PX))
                                .flex_shrink_0()
                                .text_color(theme::rambutan_400()),
                        )
                        .child("Chat")
                        .on_click(cx.listener(
                            |this, _event, window, cx| {
                                this.activate_sidebar_view(AppView::Chat, window, cx);
                            },
                        )),
                    ),
                ),
            )
            .child(
                div()
                    .id("desktop-search-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(PAGE_MAX_WIDTH_PX))
                            // Start under the page title rather than centred.
                            .px(px(PAGE_GUTTER_PX))
                            .py_4()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .w_full()
                                    .h(px(theme::CONTROL_PX))
                                    .rounded(px(8.0))
                                    .bg(theme::control_surface())
                                    .border_1()
                                    .border_color(if search_focused {
                                        theme::persimmon_400()
                                    } else {
                                        theme::ring_card()
                                    })
                                    // Web `px-2.5` (the shared Input), less the 1px border.
                                    .px(px(9.0))
                                    .flex()
                                    .items_center()
                                    .child(
                                        div().flex_1().min_w_0().child(
                                            Input::new(&self.search_query_input)
                                                .appearance(false)
                                                .px_0()
                                                .aria_label("Search everything"),
                                        ),
                                    )
                                    .when(!query.is_empty(), |element| {
                                        element.child(
                                            div()
                                                .id("desktop-search-clear")
                                                .debug_selector(|| {
                                                    "desktop-search-clear".to_string()
                                                })
                                                .size(px(16.0))
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded_full()
                                                .cursor_pointer()
                                                .role(Role::Button)
                                                .aria_label("Clear search")
                                                .tab_index(0)
                                                .border_1()
                                                .border_color(gpui::transparent_black())
                                                .focus_visible(|element| {
                                                    element.border_color(theme::persimmon_400())
                                                })
                                                .on_click(cx.listener(
                                                    |this, _event, window, cx| {
                                                        this.search_query_input.update(
                                                            cx,
                                                            |input, cx| {
                                                                input.set_value("", window, cx)
                                                            },
                                                        );
                                                        cx.notify();
                                                    },
                                                ))
                                                .child(
                                                    svg()
                                                        .path(assets::CLOSE_ICON_PATH)
                                                        .size(px(12.0))
                                                        .text_color(theme::rambutan_100()),
                                                ),
                                        )
                                    }),
                            )
                            .child(status)
                            .when(transcripts_loading, |element| {
                                element.child(label(
                                    "Adding transcript history…",
                                    LABEL_SM_PX,
                                    theme::rambutan_500(),
                                ))
                            }),
                    ),
            )
            .into_any_element()
    }

    /// Web `VoiceEnrollModal`.
    fn render_enroll_modal(
        &self,
        person_name: String,
        state: EnrollState,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let busy = matches!(state, EnrollState::Recording | EnrollState::Uploading);
        let status: AnyElement = match &state {
            EnrollState::Idle => {
                label("Click Record to begin.", LABEL_PX, theme::rambutan_300()).into_any_element()
            }
            EnrollState::Countdown(n) => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .font_family(crate::theme::FontFace::Heading)
                        .text_size(px(DISPLAY_SM_PX))
                        .line_height(relative(1.0))
                        .text_color(theme::persimmon_400())
                        .child(n.to_string()),
                )
                .child(label("Get ready…", LABEL_PX, theme::rambutan_400()))
                .into_any_element(),
            EnrollState::Recording => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .size(px(10.0))
                                .rounded_full()
                                .bg(theme::persimmon_500()),
                        )
                        .child(body("Recording 5s…", BODY_SM_PX, theme::persimmon_400())),
                )
                .child(label(
                    "Speak clearly and naturally.",
                    LABEL_SM_PX,
                    theme::rambutan_300(),
                ))
                .into_any_element(),
            EnrollState::Uploading => {
                label("Uploading…", LABEL_PX, theme::rambutan_400()).into_any_element()
            }
            EnrollState::Success => {
                body("Voice enrolled", BODY_SM_PX, theme::pandan_400()).into_any_element()
            }
            EnrollState::Error(message) => label(message.clone(), LABEL_PX, theme::lychee_400())
                .text_center()
                .into_any_element(),
        };
        let is_idle = state == EnrollState::Idle;
        let is_error = matches!(state, EnrollState::Error(_));
        bruhs_ui::dialog::dialog_backdrop("desktop-enroll-overlay")
            .debug_selector(|| "desktop-enroll-overlay".to_string())
            .on_click(cx.listener(|this, _ev, _window, cx| {
                this.meetings_hub.update(cx, |hub, cx| hub.close_enroll(cx));
            }))
            .child(
                bruhs_ui::dialog::dialog_panel(
                    "desktop-enroll-dialog",
                    "Enroll voice",
                    Role::Dialog,
                    cx,
                )
                .w(px(384.0))
                .p_5()
                .gap_4()
                .on_click(cx.listener(|_this, _ev, _window, cx| cx.stop_propagation()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            label("Enroll voice", H4_PX, theme::rambutan_100())
                                .font_weight(FontWeight::MEDIUM),
                        )
                        .child(
                            text_button(
                                "desktop-enroll-close",
                                "✕",
                                theme::rambutan_500(),
                                theme::rambutan_300(),
                            )
                            .text_size(px(LABEL_PX))
                            .on_click(cx.listener(
                                |this, _ev, _window, cx| {
                                    this.meetings_hub.update(cx, |hub, cx| hub.close_enroll(cx));
                                },
                            )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .font_family(crate::theme::FontFace::Interface.with_default(LABEL_FONT))
                        .text_size(px(LABEL_PX))
                        .text_color(theme::rambutan_400())
                        .child("Record a clean 5-second voice sample for ")
                        .child(div().text_color(theme::rambutan_200()).child(person_name))
                        .child(". Speak naturally. This replaces any existing voice reference."),
                )
                .child(
                    div()
                        .min_h(px(60.0))
                        .py_3()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .child(status),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .when(!busy, |el| {
                            el.child(
                                div()
                                    .id("desktop-enroll-cancel")
                                    .px_3()
                                    .py_1()
                                    .rounded(px(4.0))
                                    .font_family(
                                        crate::theme::FontFace::Interface.with_default(LABEL_FONT),
                                    )
                                    .text_size(px(LABEL_PX))
                                    .text_color(theme::rambutan_400())
                                    .tab_index(0)
                                    .border_1()
                                    .border_color(gpui::transparent_black())
                                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                                    .role(Role::Button)
                                    .aria_label("Cancel")
                                    .cursor_pointer()
                                    .hover(|el| el.text_color(theme::rambutan_200()))
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.meetings_hub
                                            .update(cx, |hub, cx| hub.close_enroll(cx));
                                    }))
                                    .child("Cancel"),
                            )
                        })
                        .when(is_idle, |el| {
                            el.child(
                                div()
                                    .id("desktop-enroll-record")
                                    .debug_selector(|| "desktop-enroll-record".to_string())
                                    .px_3()
                                    .py_1()
                                    .rounded(px(4.0))
                                    .bg(theme::persimmon_600())
                                    .font_family(
                                        crate::theme::FontFace::Interface.with_default(LABEL_FONT),
                                    )
                                    .text_size(px(LABEL_PX))
                                    .text_color(gpui::white())
                                    .tab_index(0)
                                    .border_1()
                                    .border_color(gpui::transparent_black())
                                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                                    .role(Role::Button)
                                    .aria_label("Record a 5 second sample")
                                    .cursor_pointer()
                                    .hover(|el| el.bg(theme::persimmon_500()))
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.meetings_hub
                                            .update(cx, |hub, cx| hub.start_enrollment(cx));
                                    }))
                                    .child("Record (5s)"),
                            )
                        })
                        .when(is_error, |el| {
                            el.child(
                                div()
                                    .id("desktop-enroll-retry")
                                    .px_3()
                                    .py_1()
                                    .rounded(px(4.0))
                                    .bg(theme::longan_800())
                                    .font_family(
                                        crate::theme::FontFace::Interface.with_default(LABEL_FONT),
                                    )
                                    .text_size(px(LABEL_PX))
                                    .text_color(theme::rambutan_200())
                                    .tab_index(0)
                                    .border_1()
                                    .border_color(gpui::transparent_black())
                                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                                    .role(Role::Button)
                                    .aria_label("Try again")
                                    .cursor_pointer()
                                    .hover(|el| el.bg(theme::fill_hover()))
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.meetings_hub
                                            .update(cx, |hub, cx| hub.enroll_reset(cx));
                                    }))
                                    .child("Try again"),
                            )
                        }),
                ),
            )
            .into_any_element()
    }

    // ── Auto-record prompt ───────────────────────────────────────────────

    /// Web `AutoRecordPromptModal`.
    pub(super) fn render_auto_record_prompt(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let hub = self.meetings_hub.read(cx);
        let event = hub.pending_auto_record.clone()?;
        let countdown = hub.prompt_countdown.max(0);
        let paused = hub.prompt_paused;
        Some(
            bruhs_ui::dialog::dialog_backdrop("desktop-auto-record-overlay")
                .debug_selector(|| "desktop-auto-record-overlay".to_string())
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    this.meetings_hub
                        .update(cx, |hub, cx| hub.prompt_skip_once(cx));
                }))
                .child(
                    bruhs_ui::dialog::dialog_panel(
                        "desktop-auto-record-dialog",
                        "Record this meeting?",
                        Role::Dialog,
                        cx,
                    )
                    .debug_selector(|| "desktop-auto-record-dialog".into())
                    .w(px(448.0))
                    .p_4()
                    .gap_3()
                    .on_click(cx.listener(|_this, _ev, _window, cx| cx.stop_propagation()))
                    .child(
                        label("Record this meeting?", H4_PX, theme::rambutan_100())
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        body(event.title, BODY_SM_PX, theme::rambutan_300())
                            .line_height(relative(1.375)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                label(
                                    if paused {
                                        "Automatic recording paused".to_string()
                                    } else {
                                        format!("Automatic recording in {countdown}s")
                                    },
                                    LABEL_PX,
                                    theme::rambutan_400(),
                                )
                                .font_features(theme::tabular_nums()),
                            )
                            .child(
                                text_button(
                                    "desktop-auto-record-pause",
                                    if paused { "Resume" } else { "Pause" },
                                    theme::rambutan_300(),
                                    theme::rambutan_100(),
                                )
                                .rounded(px(4.0))
                                .px(px(6.0))
                                .py(px(2.0))
                                .hover(|el| el.bg(theme::fill_hover()))
                                .on_click(cx.listener(
                                    |this, _ev, _window, cx| {
                                        this.meetings_hub
                                            .update(cx, |hub, cx| hub.prompt_toggle_pause(cx));
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .pt_1()
                            .child(
                                web_button(
                                    "desktop-auto-record-record",
                                    WebButtonVariant::Primary,
                                    WebButtonSize::Small,
                                    ButtonState::Enabled,
                                )
                                .aria_label("Record")
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.meetings_hub
                                        .update(cx, |hub, cx| hub.prompt_record(cx));
                                }))
                                .child("Record"),
                            )
                            .child(
                                web_button(
                                    "desktop-auto-record-skip",
                                    WebButtonVariant::Outline,
                                    WebButtonSize::Small,
                                    ButtonState::Enabled,
                                )
                                .aria_label("Skip once")
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.meetings_hub
                                        .update(cx, |hub, cx| hub.prompt_skip_once(cx));
                                }))
                                .child("Skip once"),
                            )
                            .child(
                                web_button(
                                    "desktop-auto-record-always-skip",
                                    WebButtonVariant::Ghost,
                                    WebButtonSize::Small,
                                    ButtonState::Enabled,
                                )
                                .aria_label("Always skip this event")
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.meetings_hub
                                        .update(cx, |hub, cx| hub.prompt_always_skip(cx));
                                }))
                                .child("Always skip this event"),
                            ),
                    ),
                )
                .into_any_element(),
        )
    }

    // ── Notice toast ─────────────────────────────────────────────────────

    fn run_notice_action(
        &mut self,
        action: crate::views::meetings_hub::NoticeAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.meetings_hub
            .update(cx, |hub, cx| hub.dismiss_notice(cx));
        match action {
            crate::views::meetings_hub::NoticeAction::OpenThread(id) => {
                self.select_thread_by_id(&id, cx)
            }
            crate::views::meetings_hub::NoticeAction::OpenLinkedThread { host, thread } => {
                self.activate_sidebar_view(
                    AppView::LinkedProjectThread { host, thread },
                    window,
                    cx,
                );
            }
            crate::views::meetings_hub::NoticeAction::OpenAutomations => {
                self.activate_sidebar_view(AppView::Automations, window, cx);
            }
        }
    }

    pub(super) fn settings_has_notice(&self, cx: &Context<'_, Self>) -> bool {
        self.settings_visible()
            && self
                .meetings_hub
                .read(cx)
                .notice
                .as_ref()
                .is_some_and(|n| n.show_in_settings)
    }

    /// Web `BannerStack`: a compact top-right floating toast below the header.
    pub(super) fn render_hub_notice(
        &self,
        _window: &Window,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let notice = self.meetings_hub.read(cx).notice.clone()?;
        let tone = if notice.warning {
            bruhs_ui::banner::BannerTone::Error
        } else {
            bruhs_ui::banner::BannerTone::Neutral
        };
        let dismiss_ws = cx.entity().downgrade();
        let mut card =
            bruhs_ui::notice_stack::NoticeCard::new("desktop-hub-notice", tone, notice.message)
                .on_dismiss(std::rc::Rc::new(move |window, cx| {
                    let _ = dismiss_ws.update(cx, |this, cx| {
                        if this.settings_visible() {
                            this.modal_start_focus_handle.focus(window, cx);
                        } else {
                            this.workspace_focus_handle.focus(window, cx);
                        }
                        this.meetings_hub
                            .update(cx, |hub, cx| hub.dismiss_notice(cx));
                    });
                }));
        if let Some(action) = notice.action {
            let action_ws = cx.entity().downgrade();
            let label = action.label();
            card = card.action(bruhs_ui::notice_stack::NoticeAction::new(
                "desktop-hub-notice-action",
                label,
                std::rc::Rc::new(move |window, cx| {
                    let _ = action_ws.update(cx, |this, cx| {
                        this.run_notice_action(action.clone(), window, cx);
                    });
                }),
            ));
        }
        Some(
            bruhs_ui::notice_stack::NoticeStack::new("desktop-notification-rail", vec![card])
                .top_offset_px(theme::APP_HEADER_HEIGHT_PX + NOTICE_TOP_GAP_PX)
                .into_any_element(),
        )
    }
}

/// The relationship editor, universal search and rename fields.
pub(super) struct PeopleInputs {
    pub(super) relationship_company_input: Entity<InputState>,
    pub(super) relationship_role_input: Entity<InputState>,
    pub(super) relationship_email_input: Entity<InputState>,
    pub(super) relationship_phone_input: Entity<InputState>,
    pub(super) relationship_location_input: Entity<InputState>,
    pub(super) relationship_notes_input: Entity<TextareaState>,
    pub(super) relationship_item_input: Entity<InputState>,
    pub(super) search_query_input: Entity<InputState>,
    pub(super) person_rename_input: Entity<InputState>,
    pub(super) speaker_rename_input: Entity<InputState>,
    pub(super) meeting_folder_input: Entity<InputState>,
    pub(super) people_page: people_view::PeoplePageState,
}

impl Workspace {
    /// The meetings / people hub, restored from the saved caches and started.
    pub(super) fn new_meetings_hub(
        persisted: Option<&PersistedWorkspaceState>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Entity<MeetingsHub> {
        let meeting_prefs = persisted
            .and_then(|state| state.meeting_prefs.clone())
            .unwrap_or_default();
        let desktop_runtime = cx.global::<DesktopState>().runtime.clone();
        let meetings_hub = cx.new(|cx| {
            let mut hub = MeetingsHub::new(meetings_client(), desktop_runtime, meeting_prefs, cx);
            if let Some(state) = persisted {
                hub.restore_people(state.people_cache.clone());
                hub.restore_meetings(state.meeting_cache.clone());
                hub.restore_action_checkpoints(state.meeting_actions.clone());
                hub.restore_google_events(state.google_events.clone());
            }
            hub
        });
        subscriptions.push(cx.observe(&meetings_hub, |this, _hub, cx| {
            if let Some(view) = this.meeting_transcript_view.borrow().as_ref() {
                view.invalidate_summary();
                view.invalidate_footer();
            }
            cx.notify();
        }));
        subscriptions.push(cx.subscribe_in(
            &meetings_hub,
            window,
            |this: &mut Self, _hub, event: &HubEvent, window, cx| match event {
                HubEvent::TranscriptChanged { meeting_id, range } => {
                    let focus = this.speaker_rename_input.read(cx).focus_handle(cx);
                    for slot in [&this.meeting_transcript_view, &this.live_transcript_view] {
                        if let Some(view) = slot.borrow_mut().as_mut() {
                            view.invalidate(meeting_id, range.as_ref());
                            if range.is_none() {
                                view.rebase_editor(this.meetings_hub.read(cx), &focus);
                            }
                        }
                    }
                }
                HubEvent::MeetingAudioPrompt(prompt) => {
                    this.prompt_meeting_audio(*prompt, window, cx)
                }
                HubEvent::PrefsChanged
                | HubEvent::MeetingsChanged
                | HubEvent::GoogleEventsChanged => this.persist(cx),
                HubEvent::PeopleChanged => {
                    this.repair_retired_person_references(cx);
                    this.persist(cx);
                }
                HubEvent::PersonMergeResolved(redirect) => {
                    if let Err(error) = this.reconcile_person_merge(redirect, cx) {
                        this.meetings_hub
                            .update(cx, |hub, cx| hub.report_person_merge_conflict(error, cx));
                    } else {
                        this.repair_retired_person_references(cx);
                    }
                }
                HubEvent::PersonMergesResolved(redirects) => {
                    this.reconcile_person_merges(redirects, cx);
                }
                HubEvent::RefreshPeople => {
                    this.repair_retired_person_references(cx);
                    let referenced_ids = this.referenced_person_ids(cx);
                    this.meetings_hub.update(cx, |hub, cx| {
                        hub.refresh_people_reconciled(referenced_ids, cx)
                    });
                }
                HubEvent::ShowMeeting { meeting_id } => {
                    this.open_meeting_detail(meeting_id.clone(), cx);
                }
                HubEvent::EnterMeetingDock => this.open_meeting_dock(window, cx),
                HubEvent::CalendarConflict { local, remote } => {
                    let already_pending =
                        this.scheduling_preferences
                            .conflicts
                            .iter()
                            .any(|conflict| {
                                conflict.event_id == local.id && conflict.resolution.is_none()
                            });
                    if !already_pending {
                        this.scheduling_preferences.conflicts.push(
                            bruhs_models::SchedulingConflict::detected(
                                local,
                                remote,
                                EpochMs::now().as_millis(),
                            ),
                        );
                        this.scheduling_preferences.updated_at_ms = EpochMs::now().as_millis();
                        this.persist_and_notify(cx);
                    }
                }
                HubEvent::OpenMeetingChat { meeting_title, .. } => {
                    this.open_meeting_chat_thread(meeting_title.clone(), window, cx)
                }
                HubEvent::PersonDeleted { person, local_only } => {
                    this.finish_person_delete(person.as_ref().clone(), *local_only, cx);
                }
                HubEvent::MeetingDeleted { meeting_id } => {
                    this.finish_meeting_delete(meeting_id, cx);
                }
                HubEvent::PersonRestored { person_id } => {
                    this.finish_person_restore(person_id, window, cx);
                }
                HubEvent::PersonUnmerged { source_id } => {
                    this.finish_person_unmerge(source_id, window, cx);
                }
                HubEvent::PeopleUndoReady(undo) => {
                    this.people_page.undo = Some(undo.as_ref().clone());
                    cx.notify();
                }
                HubEvent::PeopleUndoFailed(message) => {
                    this.people_undo_failed(message.clone(), cx);
                }
            },
        ));
        meetings_hub.update(cx, |hub, cx| hub.start(cx));
        meetings_hub
    }
    /// The relationship editor, universal search and person / speaker rename fields.
    pub(super) fn new_people_inputs(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        subscriptions: &mut Vec<Subscription>,
    ) -> PeopleInputs {
        let relationship_company_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(redraw_on_edit(&relationship_company_input, window, cx));
        let relationship_role_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(redraw_on_edit(&relationship_role_input, window, cx));
        let relationship_email_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(redraw_on_edit(&relationship_email_input, window, cx));
        let relationship_phone_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(redraw_on_edit(&relationship_phone_input, window, cx));
        let relationship_location_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(redraw_on_edit(&relationship_location_input, window, cx));
        // Web: a four-row notes field.
        let relationship_notes_input = cx.new(|cx| TextareaState::new(window, cx).rows(4));
        subscriptions.push(redraw_on_edit(&relationship_notes_input, window, cx));
        let relationship_item_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Interaction, commitment, reminder, or note…")
        });
        subscriptions.push(redraw_on_edit(&relationship_item_input, window, cx));
        let search_query_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(bruhs_models::search_copy::PLACEHOLDER)
        });
        subscriptions.push(cx.subscribe_in(
            &search_query_input,
            window,
            |this: &mut Self, _input, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.search_selected = 0;
                    this.meetings_hub
                        .update(cx, |hub, cx| hub.ensure_search_cache(cx));
                    cx.notify();
                }
            },
        ));
        let person_rename_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.subscribe_in(
            &person_rename_input,
            window,
            |this: &mut Self, _input, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_person_rename(cx);
                }
            },
        ));
        let speaker_rename_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.subscribe_in(
            &speaker_rename_input,
            window,
            |this: &mut Self, _input, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_speaker_rename(cx);
                }
            },
        ));
        let meeting_folder_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.subscribe_in(
            &meeting_folder_input,
            window,
            |this: &mut Self, _input, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_meeting_folder_rename(cx);
                }
            },
        ));
        let people_page = people_view::PeoplePageState::new(window, cx, subscriptions);
        PeopleInputs {
            people_page,
            relationship_company_input,
            relationship_role_input,
            relationship_email_input,
            relationship_phone_input,
            relationship_location_input,
            relationship_notes_input,
            relationship_item_input,
            search_query_input,
            person_rename_input,
            speaker_rename_input,
            meeting_folder_input,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{speaker_colors, speaker_label, status_label};
    use bruhs_models::{MeetingStatus, Speaker};

    struct KeyHarness {
        focus: gpui::FocusHandle,
        presses: usize,
    }

    impl gpui::Render for KeyHarness {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            cx: &mut gpui::Context<'_, Self>,
        ) -> impl gpui::IntoElement {
            use gpui::{InteractiveElement, ParentElement, StatefulInteractiveElement};
            gpui::div().child(
                super::text_button(
                    "people-key-test",
                    "rename",
                    crate::theme::rambutan_500(),
                    crate::theme::rambutan_300(),
                )
                .track_focus(&self.focus)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.presses += 1;
                    cx.notify();
                })),
            )
        }
    }

    /// PEOPLE-16: People text buttons (rename, track, merge, enroll, delete,
    /// alias remove, reminder edit and delete) press with Enter and Space.
    #[gpui::test]
    fn people_text_buttons_activate_from_the_keyboard(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| KeyHarness {
            focus: cx.focus_handle(),
            presses: 0,
        });
        view.update_in(cx, |view, window, cx| view.focus.focus(window, cx));
        cx.run_until_parked();
        for key in ["enter", "space"] {
            let keystroke = gpui::Keystroke::parse(key).unwrap();
            cx.simulate_event(gpui::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(gpui::KeyUpEvent { keystroke });
            cx.run_until_parked();
        }
        view.update_in(cx, |view, _, _| assert_eq!(view.presses, 2));
    }

    #[test]
    fn speaker_labels_and_colors_follow_the_shared_grammar() {
        let speakers = vec![Speaker {
            id: "them_1".into(),
            label: "Alice".into(),
            person_id: None,
            color: None,
        }];
        assert_eq!(speaker_label(&speakers, Some("them_1")), "Alice");
        assert_eq!(speaker_label(&speakers, None), "Unknown");
        assert_ne!(speaker_colors(Some("me")).0, speaker_colors(Some("them")).0);
        assert_eq!(status_label(MeetingStatus::Live), "Live");
    }
}
