//! Edit receiver URLs on the server that actually exports each signal.
use super::*;
use crate::{app_state::spawn_tokio, server_client::ServerClient};
use bruhs_models::telemetry::{ExportSettings, SetEndpoint, Signal};

pub(super) struct Editor {
    fields: [Entity<InputState>; 3],
    _subscriptions: Vec<Subscription>,
    settings: Option<ExportSettings>,
    messages: [Option<String>; 3],
    working: [bool; 3],
    loading: bool,
    error: Option<String>,
}
impl Editor {
    pub(super) fn new(window: &mut Window, cx: &mut Context<'_, Workspace>) -> Self {
        // Empty means off; the card says so, and a full example URL would
        // not fit the field.
        let fields =
            Signal::ALL.map(|_| cx.new(|cx| InputState::new(window, cx).placeholder("Off")));
        // A receiver saves as other text settings do: on Enter or on leaving
        // the field, and only when it changed.
        let subscriptions = Signal::ALL
            .map(|signal| {
                cx.subscribe_in(
                    &fields[signal.index()],
                    window,
                    move |this: &mut Workspace, _, event: &InputEvent, _, cx| {
                        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                            this.save_export_if_changed(signal, cx);
                        }
                    },
                )
            })
            .into();
        Self {
            fields,
            _subscriptions: subscriptions,
            settings: None,
            messages: Default::default(),
            working: [false; 3],
            loading: false,
            error: None,
        }
    }
}
impl Workspace {
    pub(super) fn read_export_settings(&mut self, cx: &mut Context<'_, Self>) {
        if self.telemetry.loading || self.telemetry.working.iter().any(|busy| *busy) {
            return;
        }
        self.telemetry.loading = true;
        let before = self
            .telemetry
            .fields
            .each_ref()
            .map(|f| f.read(cx).value().to_string());
        let request = spawn_tokio(cx, async {
            ServerClient::workbench_client().export_settings(None).await
        });
        let window = self.workflow_window;
        cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = window.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| {
                    let editor = &mut this.telemetry;
                    editor.loading = false;
                    match result {
                        Ok(settings) => {
                            for s in Signal::ALL {
                                let i = s.index();
                                let value = &settings.signals[i].url;
                                // A refresh may finish after the owner starts typing.
                                let untouched = editor.fields[i].read(cx).value().as_ref()
                                    == before[i]
                                    && editor
                                        .settings
                                        .as_ref()
                                        .is_none_or(|old| old.signals[i].url == before[i]);
                                if untouched || settings.signals[i].environment.is_some() {
                                    editor.fields[i]
                                        .update(cx, |f, cx| f.set_value(value.clone(), window, cx));
                                }
                            }
                            editor.settings = Some(settings);
                            editor.error = None;
                        }
                        Err(e) => editor.error = Some(settings_ui::friendly_server_error(&e)),
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
    fn save_export_if_changed(&mut self, signal: Signal, cx: &mut Context<'_, Self>) {
        let i = signal.index();
        let editor = &self.telemetry;
        let Some(saved) = editor.settings.as_ref().map(|s| &s.signals[i]) else {
            return;
        };
        if saved.environment.is_none() && editor.fields[i].read(cx).value().trim() != saved.url {
            self.run_export_action(signal, false, cx);
        }
    }
    fn run_export_action(&mut self, signal: Signal, check: bool, cx: &mut Context<'_, Self>) {
        let i = signal.index();
        let editor = &mut self.telemetry;
        if editor.working[i] || editor.loading {
            return;
        }
        let Some(settings) = &editor.settings else {
            return;
        };
        if !check && settings.signals[i].environment.is_some() {
            return;
        }
        let url = editor.fields[i].read(cx).value().trim().to_owned();
        if !(url.is_empty() && !check)
            && !reqwest::Url::parse(&url).is_ok_and(|u| {
                matches!(u.scheme(), "http" | "https")
                    && u.host().is_some()
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.fragment().is_none()
            })
        {
            editor.messages[i] = Some("Use an http:// or https:// URL.".into());
            cx.notify();
            return;
        }
        editor.working[i] = true;
        editor.messages[i] = None;
        let submitted = url.clone();
        let request = spawn_tokio(cx, async move {
            let c = ServerClient::workbench_client();
            let change = SetEndpoint { signal, url };
            if check {
                c.check_export_endpoint(&change).await.map(|_| None)
            } else {
                c.export_settings(Some(&change)).await.map(Some)
            }
        });
        let window = self.workflow_window;
        cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = window.update(cx, |_, w, cx| {
                this.update(cx, |this, cx| {
                    let editor = &mut this.telemetry;
                    editor.working[i] = false;
                    let unchanged = editor.fields[i].read(cx).value().trim() == submitted;
                    let message = match result {
                        Ok(Some(saved)) => {
                            let endpoint = saved.signals[i].clone();
                            if unchanged {
                                editor.fields[i].update(cx, |field, cx| {
                                    field.set_value(endpoint.url.clone(), w, cx)
                                });
                            }
                            if let Some(current) = &mut editor.settings {
                                current.signals[i] = endpoint;
                            }
                            if submitted.is_empty() {
                                "Off".into()
                            } else {
                                "Saved".into()
                            }
                        }
                        Ok(None) => "Receiver answered".into(),
                        Err(e) => e
                            .conflict_message()
                            .unwrap_or_else(|| settings_ui::friendly_server_error(&e)),
                    };
                    if unchanged {
                        editor.messages[i] = Some(message);
                    }
                    cx.notify();
                })
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn render_export_rows(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let editor = &self.telemetry;
        let mut rows = Vec::new();
        if let Some(error) = &editor.error {
            rows.push(
                self.settings_row(
                    "settings-diagnostic-export",
                    "Couldn't load export settings",
                    error.clone(),
                    on_press_view(
                        web_button(
                            "diagnostic-export-refresh",
                            WebButtonVariant::Outline,
                            WebButtonSize::Default,
                            ButtonState::disabled_if(editor.loading),
                        )
                        .aria_label("Try loading export settings again")
                        .child("Retry"),
                        cx,
                        |this, _, cx| this.read_export_settings(cx),
                    )
                    .into_any_element(),
                ),
            );
        }
        for signal in Signal::ALL {
            let i = signal.index();
            let configured = editor
                .settings
                .as_ref()
                .map(|settings| &settings.signals[i]);
            let env = configured.and_then(|e| e.environment.as_deref());
            let waiting = editor.working[i] || configured.is_none() || editor.loading;
            let check = on_press_view(
                web_button(
                    format!("diagnostic-export-{i}-Check"),
                    WebButtonVariant::Outline,
                    WebButtonSize::Default,
                    ButtonState::disabled_if(waiting),
                )
                .aria_label(format!("Check {} receiver", signal.label()))
                .child("Check"),
                cx,
                move |this, _, cx| this.run_export_action(signal, true, cx),
            );
            let form = div()
                .w(px(SETTINGS_ROW_CONTROL_WIDTH_PX))
                .max_w_full()
                .min_w_0()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&editor.fields[i])
                            .aria_label(format!("{} receiver URL", signal.label()))
                            .disabled(env.is_some() || configured.is_none()),
                    ),
                )
                .child(check);
            // Only status goes under the title: who set it, or the last result.
            let description = env.map_or_else(
                || editor.messages[i].clone().unwrap_or_default(),
                |key| format!("Set by {key}"),
            );
            rows.push(self.settings_row(
                [
                    "settings-export-traces",
                    "settings-export-metrics",
                    "settings-export-logs",
                ][i],
                signal.label(),
                description,
                form.into_any_element(),
            ));
        }
        rows
    }
}
