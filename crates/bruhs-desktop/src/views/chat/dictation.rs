use super::*;
use bruhs_ui::dialog::{dialog_backdrop, dialog_panel};
use bruhs_ui::press::on_press_view;
use std::sync::mpsc;

/// Maximum recording time for one composer dictation.
const MAX_RECORDING: std::time::Duration = std::time::Duration::from_secs(5 * 60);

#[derive(Default)]
enum DictationPhase {
    #[default]
    Idle,
    Starting(mpsc::Sender<bool>),
    Recording(mpsc::Sender<bool>),
    Transcribing,
    Cleaning(crate::voice_capture::SkipCleanup),
}

enum Notice {
    Error(String),
    Warning(&'static str),
    #[cfg(target_os = "macos")]
    Access(crate::voice_capture::permission::AccessError),
}

#[derive(Default)]
pub(super) struct ComposerDictation {
    phase: DictationPhase,
    notice: Option<Notice>,
    preview: String,
    generation: u64,
    task: Option<Task<()>>,
}

impl ComposerDictation {
    pub fn active(&self) -> bool {
        !matches!(self.phase, DictationPhase::Idle)
    }
    pub fn recording(&self) -> bool {
        matches!(self.phase, DictationPhase::Recording(_))
    }
    pub(super) fn visible(&self) -> bool {
        self.active() || self.notice.is_some()
    }
    fn capture_started(&mut self) {
        self.phase = match std::mem::take(&mut self.phase) {
            DictationPhase::Starting(stop) => DictationPhase::Recording(stop),
            phase => phase,
        };
    }
    pub(super) fn cancel(&mut self) {
        if let DictationPhase::Starting(stop) | DictationPhase::Recording(stop) =
            std::mem::take(&mut self.phase)
        {
            let _ = stop.send(false);
        }
        self.generation = self.generation.wrapping_add(1);
        self.notice = None;
        self.preview.clear();
        self.task = None;
    }
}

pub(super) struct DictationDialog {
    focus: FocusHandle,
    dismiss: FocusHandle,
    primary: FocusHandle,
    shown: bool,
}

impl DictationDialog {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(false),
            dismiss: cx.focus_handle(),
            primary: cx.focus_handle(),
            shown: false,
        }
    }
}

impl ChatView {
    pub(crate) fn begin_dictation_shortcut(&mut self, cx: &mut Context<'_, Self>) -> Option<u64> {
        match self.dictation.phase {
            DictationPhase::Starting(_) => self.cancel_dictation(cx),
            DictationPhase::Recording(_) => self.stop_dictation(cx),
            DictationPhase::Idle => {
                self.start_dictation(cx);
                return self.dictation.active().then_some(self.dictation.generation);
            }
            _ => {}
        }
        None
    }

    pub(crate) fn finish_dictation_shortcut(
        &mut self,
        generation: u64,
        cx: &mut Context<'_, Self>,
    ) {
        if self.dictation.generation == generation {
            if matches!(self.dictation.phase, DictationPhase::Starting(_)) {
                self.cancel_dictation(cx);
            } else {
                self.stop_dictation(cx);
            }
        }
    }

    pub(crate) fn cancel_dictation(&mut self, cx: &mut Context<'_, Self>) {
        if self.dictation.visible() {
            self.dictation.cancel();
            cx.notify();
        }
    }

    fn fail_dictation(&mut self, generation: u64, notice: Notice, cx: &mut Context<'_, Self>) {
        if self.dictation.generation == generation {
            self.dictation.phase = DictationPhase::Idle;
            self.dictation.preview.clear();
            self.dictation.notice = Some(notice);
            cx.notify();
        }
    }

    pub(super) fn skip_dictation_cleanup(&mut self, cx: &mut Context<'_, Self>) {
        if matches!(self.dictation.phase, DictationPhase::Cleaning(_)) {
            if let DictationPhase::Cleaning(skip) =
                std::mem::replace(&mut self.dictation.phase, DictationPhase::Transcribing)
            {
                let _ = skip.send(());
                cx.notify();
            }
        }
    }
    pub(super) fn stop_dictation(&mut self, cx: &mut Context<'_, Self>) {
        if !self.dictation.recording() {
            return;
        }
        if let DictationPhase::Recording(stop) =
            std::mem::replace(&mut self.dictation.phase, DictationPhase::Transcribing)
        {
            let _ = stop.send(true);
            cx.notify();
        }
    }

    pub(super) fn start_dictation(&mut self, cx: &mut Context<'_, Self>) {
        if self.dictation.active() {
            return;
        }
        self.close_composer_menus(cx);
        if let Err(message) = self.dictation_prefs.selected_service() {
            self.dictation.notice = Some(Notice::Error(message.into()));
            cx.notify();
            return;
        }
        let input = self.input_state.read(cx);
        let original = input.value().to_string();
        let selection = input.selected_range();
        let cleanup_model = self.text_generation_model.clone();
        let nearby = if self.dictation_prefs.cleanup.enabled {
            bruhs_core::dictation_cleanup::DraftContext::around(&original, selection.clone())
        } else {
            Default::default()
        };
        let thread = self.thread_id.clone();
        let microphone = self.dictation_prefs.ordered_microphones();
        let preferences = self.dictation_prefs.clone();
        let project_name = self.project_scoped.then(|| self.project_name.clone());
        let project = self
            .project_scoped
            .then(|| self.settings_project_path().to_owned());
        self.dictation.notice = None;
        self.dictation.preview.clear();
        self.dictation.generation = self.dictation.generation.wrapping_add(1);
        let generation = self.dictation.generation;
        let (stop, receiver) = mpsc::channel();
        self.dictation.phase = DictationPhase::Starting(stop);
        let (chunks, preview_worker) = if preferences.streaming
            && preferences.destination == crate::voice_capture::Destination::Local
        {
            let (chunks, audio) = tokio::sync::mpsc::channel(1);
            let (updates, mut previews) = tokio::sync::watch::channel(String::new());
            let preview_worker = crate::app_state::spawn_tokio(
                cx,
                crate::voice_capture::preview::transcribe(audio, preferences.options(), updates),
            );
            cx.spawn(async move |this, cx| {
                while previews.changed().await.is_ok() {
                    let preview = previews.borrow_and_update().clone();
                    if !this
                        .update(cx, |this, cx| {
                            if this.dictation.generation != generation
                                || !this.dictation.recording()
                            {
                                return false;
                            }
                            this.dictation.preview = preview;
                            cx.notify();
                            true
                        })
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
            })
            .detach();
            (Some(chunks), Some(preview_worker))
        } else {
            (None, None)
        };
        self.dictation.task = Some(cx.spawn(async move |this, cx| {
            #[cfg(target_os = "macos")]
            if let Err(error) = crate::voice_capture::permission::request().await {
                let _ = this.update(cx, |this, cx| {
                    this.fail_dictation(generation, Notice::Access(error), cx);
                });
                return;
            }
            let (started, ready) = tokio::sync::oneshot::channel();
            let Ok(capture) = this.update(cx, |_, cx| {
                spawn_tokio(cx, async move {
                    tokio::task::spawn_blocking(move || {
                        crate::voice_capture::capture_voice_until_stop(
                            receiver,
                            started,
                            MAX_RECORDING,
                            &microphone,
                            chunks,
                        )
                    })
                    .await
                    .map_err(|error| format!("Microphone worker stopped: {error}"))?
                })
            }) else {
                return;
            };
            if ready.await.is_ok() {
                let _ = this.update(cx, |this, cx| {
                    if this.dictation.generation == generation
                        && matches!(this.dictation.phase, DictationPhase::Starting(_))
                    {
                        this.dictation.capture_started();
                        cx.notify();
                    }
                });
            }
            let audio = match capture.await {
                Ok(audio) => audio,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.fail_dictation(generation, Notice::Error(error), cx);
                    });
                    return;
                }
            };
            // The capture host serializes Whisper inference. Let an already-running
            // preview finish before submitting the full audio for the final pass.
            if let Some(worker) = preview_worker {
                worker.await;
            }
            let request = this.update(cx, |this, cx| {
                if this.dictation.generation != generation || this.thread_id != thread {
                    return None;
                }
                this.dictation.phase = DictationPhase::Transcribing;
                cx.notify();
                let control = if preferences.cleanup.enabled {
                    let (ready, signal) = tokio::sync::oneshot::channel();
                    cx.spawn(async move |this, cx| {
                        if let Ok(skip) = signal.await {
                            let _ = this.update(cx, |this, cx| {
                                if this.dictation.generation == generation
                                    && matches!(this.dictation.phase, DictationPhase::Transcribing)
                                {
                                    this.dictation.phase = DictationPhase::Cleaning(skip);
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                    Some(ready)
                } else {
                    None
                };
                Some(crate::app_state::spawn_tokio(cx, async move {
                    preferences
                        .transcribe(
                            audio,
                            project.as_deref(),
                            project_name.as_deref(),
                            &cleanup_model,
                            nearby,
                            control,
                        )
                        .await
                }))
            });
            let Ok(Some(request)) = request else {
                return;
            };
            let result = request.await;
            let _ = this.update(cx, |this, cx| {
                if this.dictation.generation != generation || this.thread_id != thread {
                    return;
                }
                this.dictation.phase = DictationPhase::Idle;
                this.dictation.preview.clear();
                match result {
                    Ok(result) => {
                        let text = result.text;
                        this.dictation.notice = result.warning.map(Notice::Warning);
                        let current = this
                            .pending_composer
                            .clone()
                            .unwrap_or_else(|| this.input_state.read(cx).value().to_string());
                        match bruhs_models::local_tools::insert_dictation(
                            &current, &original, selection, &text,
                        ) {
                            Ok(draft) => {
                                this.dismiss_prompt_suggestion(cx);
                                this.pending_composer = Some(draft);
                                this.focus_pending_composer = this.dictation.notice.is_none();
                            }
                            Err(error) => {
                                this.dictation.notice =
                                    Some(Notice::Error(format!("{error} Transcript: {text}")))
                            }
                        }
                    }
                    Err(error) => this.dictation.notice = Some(Notice::Error(error)),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

type DictationAction = fn(&mut ChatView, &mut Context<'_, ChatView>);

impl ChatView {
    fn dictation_action(&self) -> Option<(&'static str, &'static str, DictationAction)> {
        match self.dictation.phase {
            DictationPhase::Recording(_) => Some((
                "desktop-dictation-stop",
                "Stop and insert",
                Self::stop_dictation,
            )),
            DictationPhase::Cleaning(_) => Some((
                "desktop-dictation-skip-cleanup",
                "Skip cleanup",
                Self::skip_dictation_cleanup,
            )),
            #[cfg(target_os = "macos")]
            DictationPhase::Idle
                if matches!(
                    self.dictation.notice,
                    Some(Notice::Access(
                        crate::voice_capture::permission::AccessError::Denied
                    ))
                ) =>
            {
                Some((
                    "desktop-dictation-settings",
                    "Open System Settings",
                    |_, cx| {
                        cx.open_url(crate::voice_capture::permission::MICROPHONE_SETTINGS_URL);
                    },
                ))
            }
            _ => None,
        }
    }

    pub(super) fn sync_dictation_dialog_focus(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let shown = self.dictation.visible();
        let was_shown = std::mem::replace(&mut self.dictation_dialog.shown, shown);
        if shown && !was_shown {
            self.close_model_picker(window, cx);
        }
        if shown
            && (!was_shown
                || (self.dictation_dialog.primary.is_focused(window)
                    && self.dictation_action().is_none()))
        {
            cx.defer_in(window, |this, window, cx| {
                if this.dictation.visible() {
                    this.dictation_dialog.dismiss.focus(window, cx);
                }
            });
        } else if !shown && was_shown && self.dictation_dialog.focus.contains_focused(window, cx) {
            cx.defer_in(window, |this, window, cx| {
                if !this.dictation.visible() {
                    this.focus_composer(window, cx);
                }
            });
        }
    }

    pub(super) fn step_dictation_dialog_focus(&self, window: &mut Window, cx: &mut App) -> bool {
        let dialog = &self.dictation_dialog;
        if !self.dictation.visible() || !dialog.focus.contains_focused(window, cx) {
            return false;
        }
        if dialog.dismiss.is_focused(window) && self.dictation_action().is_some() {
            dialog.primary.focus(window, cx);
        } else {
            dialog.dismiss.focus(window, cx);
        }
        true
    }

    pub(super) fn render_dictation_dialog(&self, cx: &Context<'_, Self>) -> AnyElement {
        let (title, detail) = match &self.dictation.phase {
            DictationPhase::Starting(_) => (
                "Starting microphone…",
                Some("Allow microphone access if prompted.".to_owned()),
            ),
            DictationPhase::Recording(_) => ("Recording", None),
            DictationPhase::Transcribing => ("Transcribing…", None),
            DictationPhase::Cleaning(_) => ("Cleaning up transcript…", None),
            DictationPhase::Idle => match &self.dictation.notice {
                Some(Notice::Error(message)) => {
                    ("Dictation couldn’t finish", Some(message.clone()))
                }
                Some(Notice::Warning(message)) => ("Transcript inserted", Some((*message).into())),
                #[cfg(target_os = "macos")]
                Some(Notice::Access(error)) => ("Microphone access", Some(error.to_string())),
                None => return div().into_any_element(),
            },
        };
        let recording = self.dictation.recording();
        let dismiss_label = if self.dictation.active() {
            "Cancel"
        } else {
            "Done"
        };
        let ink = if recording {
            theme::lychee_300()
        } else {
            theme::rambutan_300()
        };

        dialog_backdrop("desktop-dictation-overlay")
            .child(
                dialog_panel("desktop-dictation-dialog", "Dictation", Role::Dialog, cx)
                    .debug_selector(|| "desktop-dictation-dialog".into())
                    .track_focus(&self.dictation_dialog.focus)
                    .w(px(400.))
                    .max_h(relative(1.))
                    .p_4()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .size(px(32.))
                                    .flex_shrink_0()
                                    .rounded(px(8.))
                                    .bg(if recording {
                                        theme::lychee_500().opacity(0.20)
                                    } else {
                                        theme::longan_700()
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        svg()
                                            .path(assets::MIC_ICON_PATH)
                                            .size(px(16.))
                                            .text_color(ink),
                                    ),
                            )
                            .child(
                                div()
                                    .id("desktop-dictation-status")
                                    .debug_selector(|| "desktop-dictation-status".into())
                                    .role(Role::Status)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(14.))
                                    .text_color(theme::rambutan_100())
                                    .child(title),
                            ),
                    )
                    .when_some(detail, |card, detail| {
                        card.child(
                            div()
                                .id("desktop-dictation-detail")
                                .debug_selector(|| "desktop-dictation-detail".into())
                                .when(self.dictation.notice.is_some(), |el| el.role(Role::Alert))
                                .min_h_0()
                                .overflow_y_scroll()
                                .text_size(px(13.))
                                .text_color(theme::rambutan_300())
                                .child(detail),
                        )
                    })
                    .when(!self.dictation.preview.is_empty(), |card| {
                        card.child(
                            div()
                                .id("dictation-live-preview")
                                .role(Role::Status)
                                .aria_label("Live transcript")
                                .min_h_0()
                                .max_h(px(100.))
                                .overflow_y_scroll()
                                .rounded(px(8.))
                                .bg(theme::longan_900())
                                .p_2()
                                .text_size(px(13.))
                                .text_color(theme::rambutan_200())
                                .child(self.dictation.preview.clone()),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .flex_shrink_0()
                            .justify_end()
                            .gap_2()
                            .child(on_press_view(
                                web_button(
                                    "desktop-dictation-cancel",
                                    WebButtonVariant::Ghost,
                                    WebButtonSize::Default,
                                    ButtonState::Enabled,
                                )
                                .debug_selector(|| "desktop-dictation-cancel".into())
                                .track_focus(&self.dictation_dialog.dismiss)
                                .child(dismiss_label),
                                cx,
                                |this, _, cx| this.cancel_dictation(cx),
                            ))
                            .when_some(self.dictation_action(), |row, (id, label, action)| {
                                row.child(on_press_view(
                                    web_button(
                                        id,
                                        WebButtonVariant::Primary,
                                        WebButtonSize::Default,
                                        ButtonState::Enabled,
                                    )
                                    .debug_selector(move || id.into())
                                    .track_focus(&self.dictation_dialog.primary)
                                    .child(label),
                                    cx,
                                    move |this, _, cx| action(this, cx),
                                ))
                            }),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn cancellation_stops_capture_and_invalidates_pending_results() {
        for recording in [false, true] {
            let (stop, receiver) = mpsc::channel();
            let mut dictation = ComposerDictation {
                phase: DictationPhase::Starting(stop),
                generation: 3,
                ..Default::default()
            };
            if recording {
                dictation.capture_started();
            }
            dictation.cancel();
            assert!(!dictation.visible());
            assert_eq!(receiver.try_recv(), Ok(false));
            assert_ne!(dictation.generation, 3);
        }
    }

    #[gpui::test]
    fn dictation_dialog_preserves_composer_geometry_and_keyboard_focus(cx: &mut TestAppContext) {
        cx.update(|cx| {
            bruhs_ui::init(cx);
            bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
            theme::apply_bruhs_theme(cx);
            cx.set_global(DesktopState::new().unwrap());
        });
        let (chat, cx) = cx.add_window_view(ChatView::new);
        let composer_bounds = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            [
                "desktop-composer-input",
                "desktop-status-bar",
                "desktop-composer-dictate",
            ]
            .map(|id| cx.debug_bounds(id).expect(id))
        };

        for docked in [false, true] {
            if docked {
                chat.update(cx, |chat, cx| {
                    chat.messages.push(Message::user("Earlier message"));
                    cx.notify();
                });
            }
            chat.update_in(cx, |chat, window, cx| {
                chat.write_composer("Existing draft", window, cx);
                chat.focus_composer(window, cx);
            });
            let before = composer_bounds(cx);
            let (stop, receiver) = mpsc::channel();
            chat.update(cx, |chat, cx| {
                chat.dictation.phase = DictationPhase::Starting(stop);
                cx.notify();
            });
            assert_eq!(composer_bounds(cx), before);
            assert!(cx.debug_bounds("desktop-dictation-dialog").is_some());
            assert!(cx.debug_bounds("desktop-dictation-stop").is_none());
            chat.update_in(cx, |chat, window, _| {
                assert!(chat.dictation_dialog.dismiss.is_focused(window));
            });

            chat.update(cx, |chat, cx| {
                chat.dictation.capture_started();
                chat.dictation.preview = "A long live transcript. ".repeat(100);
                cx.notify();
            });
            assert_eq!(composer_bounds(cx), before);
            cx.simulate_keystrokes("tab");
            chat.update_in(cx, |chat, window, _| {
                assert!(chat.dictation_dialog.primary.is_focused(window));
            });
            cx.simulate_keystrokes("enter");
            assert_eq!(receiver.try_recv(), Ok(true));
            assert_eq!(composer_bounds(cx), before);
            assert!(cx.debug_bounds("desktop-dictation-stop").is_none());

            chat.update(cx, |chat, cx| {
                let generation = chat.dictation.generation;
                #[cfg(target_os = "macos")]
                let notice = Notice::Access(crate::voice_capture::permission::AccessError::Denied);
                #[cfg(not(target_os = "macos"))]
                let notice = Notice::Error("Could not open the microphone.".into());
                chat.fail_dictation(generation, notice, cx);
            });
            assert_eq!(composer_bounds(cx), before);
            assert!(cx.debug_bounds("desktop-dictation-detail").is_some());
            #[cfg(target_os = "macos")]
            assert!(cx.debug_bounds("desktop-dictation-settings").is_some());
            cx.simulate_keystrokes("escape");
            assert_eq!(composer_bounds(cx), before);
            assert!(cx.debug_bounds("desktop-dictation-dialog").is_none());
            chat.update_in(cx, |chat, window, cx| {
                assert!(chat.input_state.focus_handle(cx).is_focused(window));
                assert_eq!(chat.input_state.read(cx).value().as_ref(), "Existing draft");
            });
        }
    }
}
