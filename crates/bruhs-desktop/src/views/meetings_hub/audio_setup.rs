//! Meeting audio choices belong to this device. Only a setup button may
//! request a macOS grant. Timers and restored preferences use preflight.
use super::*;
use bruhs_models::api::{MeetingAudioAccess, MeetingAudioMode};

#[derive(Clone, Debug)]
pub enum AudioAction {
    Configure,
    EnableAutoRecord,
    Record(CreateMeetingBody),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioPrompt {
    Choose,
    MicrophoneDenied,
    SystemAudioDenied,
}

impl MeetingsHub {
    pub fn begin_audio_action(&mut self, action: AudioAction, cx: &mut Context<'_, Self>) {
        self.prepare_audio(action, false, cx);
    }

    pub(super) fn prepare_audio(
        &mut self,
        action: AudioAction,
        automatic: bool,
        cx: &mut Context<'_, Self>,
    ) {
        if self.pending_audio_action.is_some()
            || self.auto_record_in_flight
            || (matches!(action, AudioAction::Record(_)) && self.live_meeting_id.is_some())
        {
            return;
        }
        if !cfg!(target_os = "macos") {
            self.finish_audio_action(action, cx);
            return;
        }
        let configure = matches!(action, AudioAction::Configure)
            || (self.prefs.audio_mode.is_none() && !automatic);
        self.pending_audio_action = Some(action);
        if configure {
            cx.emit(HubEvent::MeetingAudioPrompt(AudioPrompt::Choose));
            return;
        }
        // Existing automatic schedules on older installations can continue if
        // both grants are in place. The GET never requests either permission.
        let mode = self
            .prefs
            .audio_mode
            .unwrap_or(MeetingAudioMode::MicrophoneAndSystem);
        let client = self.client.clone();
        self.run(
            async move { client.meeting_audio_access(None).await },
            move |hub, result, cx| {
                if !automatic && result.as_ref().is_ok_and(|access| !access.allows(mode)) {
                    cx.emit(HubEvent::MeetingAudioPrompt(AudioPrompt::Choose));
                } else {
                    hub.audio_access_result(mode, automatic, result, cx);
                }
            },
        );
    }

    pub fn choose_meeting_audio(&mut self, mode: MeetingAudioMode) {
        if self.pending_audio_action.is_none() {
            return;
        }
        let client = self.client.clone();
        self.run(
            async move { client.meeting_audio_access(Some(mode)).await },
            move |hub, result, cx| {
                hub.audio_access_result(mode, false, result, cx);
            },
        );
    }

    fn audio_access_result(
        &mut self,
        mode: MeetingAudioMode,
        automatic: bool,
        result: Result<MeetingAudioAccess, ServerError>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(action) = self.pending_audio_action.take() else {
            return;
        };
        if automatic && !self.prefs.auto_record.enabled {
            return;
        }
        match result {
            Ok(access) if access.allows(mode) => {
                if self.prefs.audio_mode != Some(mode) {
                    self.update_prefs(|prefs| prefs.audio_mode = Some(mode), cx);
                }
                self.finish_audio_action(action, cx);
            }
            Ok(_) if automatic => {
                if let AudioAction::Record(body) = action {
                    if let Some(key) = body.calendar_event_id {
                        self.session_skipped.insert(key);
                    }
                }
                self.notify_notice(
                    "Automatic recording skipped. Set up meeting audio in Meetings.",
                    true,
                    cx,
                );
            }
            Ok(access) => {
                self.pending_audio_action = Some(action);
                cx.emit(HubEvent::MeetingAudioPrompt(if access.microphone {
                    AudioPrompt::SystemAudioDenied
                } else {
                    AudioPrompt::MicrophoneDenied
                }));
            }
            Err(error) => {
                self.notify_notice(
                    format!("Couldn’t check meeting audio access. {error}"),
                    true,
                    cx,
                );
                if let Some(notice) = self.notice.as_mut() {
                    notice.show_in_settings = true;
                }
            }
        }
    }

    fn finish_audio_action(&mut self, action: AudioAction, cx: &mut Context<'_, Self>) {
        match action {
            AudioAction::Configure => {
                let message = match self.prefs.audio_mode {
                    Some(MeetingAudioMode::MicrophoneOnly) => "Meeting audio is ready. Meetings will record your microphone only.",
                    _ => "Meeting audio is ready. Meetings will record your microphone and call audio.",
                };
                self.notify_notice(message, false, cx);
            }
            AudioAction::EnableAutoRecord => {
                self.update_prefs(|prefs| prefs.auto_record.enabled = true, cx)
            }
            AudioAction::Record(mut body) => {
                let Some(now) = self.clock_reading(EpochMs::now().as_f64(), cx) else {
                    return;
                };
                body.started_at_ms = now;
                self.create_and_capture(body, cx);
            }
        }
    }
}
