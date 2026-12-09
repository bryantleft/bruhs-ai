//! System notifications for agent updates, and the login service that keeps
//! agents running after the app quits.
use super::*;
use crate::views::language::Language;
use bruhs_models::api::{BackgroundService, BackgroundServiceAction};
use bruhs_models::reactive::NOTIFICATIONS_NOTE;
use bruhs_ui::press::on_press_view;
use bruhs_ui::text_field::TextInput as _;
use bruhs_ui::zoom::px;

/// A quiet hours field's width in its settings row, as the page's other
/// row controls.
const QUIET_HOURS_FIELD_PX: f32 = 240.0;
/// The note and Save under the settings card line up with its heading
/// (`SETTINGS_ROW_X_PADDING_PX` and its 1px ring).
const QUIET_HOURS_FOOTER_X_PX: f32 = 16.0;

/// The same notification form is available in Settings and on the Automations page.
#[derive(IntoElement)]
pub(crate) struct AgentNotificationSettings(pub Entity<ReactiveAutomations>, pub Language);

impl RenderOnce for AgentNotificationSettings {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.update(cx, |panel, cx| {
            if !panel.loaded {
                panel.refresh_snapshot(cx);
            }
            panel.ensure_notification_form(window, cx);
            if panel.notify_form.is_some() {
                return panel.notification_settings_card(self.1, cx);
            }
            // Settings draws it as its other cards: a heading over a
            // framed row.
            let retry = (!panel.reading).then(|| {
                ghost_control(
                    "settings-retry-notifications",
                    self.1.text("Retry"),
                    panel.busy,
                )
                .on_activate(cx, |this, _, cx| this.refresh_snapshot(cx))
                .into_any_element()
            });
            crate::views::workspace::settings_titled_card(
                crate::views::workspace::settings_heading_label(
                    self.1.text("Agent notifications").into(),
                    None,
                ),
                vec![crate::views::workspace::plain_settings_row(
                    "settings-agent-notifications-status",
                    self.1.text(if panel.reading {
                        "Loading notification preferences…"
                    } else {
                        "Connect the local automation server to manage agent notifications."
                    }),
                    "",
                    retry,
                )],
            )
        })
    }
}

pub(super) struct NotificationForm {
    /// The settings this form was opened from.
    pub(super) base: NotificationSettings,
    /// A toggle changed; keep the form even if the server's settings move.
    pub(super) dirty: bool,
    system_notify: bool,
    system_ask: bool,
    quiet: bool,
    start: Entity<InputState>,
    end: Entity<InputState>,
    time_zone: Entity<InputState>,
}

#[derive(Default)]
pub(super) struct ServiceState {
    pub(super) loaded: bool,
    status: Option<BackgroundService>,
    error: Option<String>,
    pending: bool,
    request: Option<Task<()>>,
}

/// The settings a form saves. Quiet hours keep their text as typed; the server validates it.
pub(super) fn settings_from_form(
    system_notify: bool,
    system_ask: bool,
    quiet: bool,
    start: &str,
    end: &str,
    time_zone: &str,
) -> NotificationSettings {
    NotificationSettings {
        system_notify,
        system_ask,
        quiet_hours: quiet.then(|| QuietHours {
            start: start.trim().to_string(),
            end: end.trim().to_string(),
            time_zone: time_zone.trim().to_string(),
        }),
    }
}

/// The service button, or none when this platform has no service manager.
pub(super) fn service_action(
    status: &BackgroundService,
) -> Option<(BackgroundServiceAction, &'static str)> {
    if !status.supported {
        None
    } else if status.installed {
        Some((
            BackgroundServiceAction::Uninstall,
            "Stop running after quit",
        ))
    } else {
        Some((
            BackgroundServiceAction::Install,
            "Keep agents running after quit",
        ))
    }
}

/// The toolkit switch named `label`. Its debug selector is
/// `reactive-{label}`.
fn toggle(label: &'static str, on: bool, disabled: bool) -> bruhs_ui::press::Control {
    bruhs_ui::switch::switch(
        format!("reactive-{label}"),
        label,
        on,
        bruhs_ui::press::Interactivity::disabled_if(disabled),
    )
}

/// The switch with a `reactive-{label}-checked` marker while it is on, so a
/// test can read its state.
fn marked(label: &'static str, on: bool, switch: bruhs_ui::press::Control) -> Div {
    div()
        .flex()
        .when(on, |el| {
            el.debug_selector(move || format!("reactive-{label}-checked"))
        })
        .child(switch)
}

/// The Automations page's switch row: the words, then the switch.
fn toggle_row(label: &'static str, on: bool, switch: bruhs_ui::press::Control) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .min_h(px(32.0))
        .text_size(px(13.0))
        .line_height(relative(1.5))
        .text_color(theme::rambutan_300())
        .child(div().min_w_0().child(label))
        .child(marked(label, on, switch))
}

impl ReactiveAutomations {
    pub(super) fn ensure_notification_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.notify_form.is_some() {
            return;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let base = snapshot.notification_settings.clone();
        let zone = editor_fields::local_zone();
        let (start, end, time_zone) = base.quiet_hours.as_ref().map_or_else(
            || ("22:00".to_string(), "07:00".to_string(), zone.clone()),
            |quiet| {
                (
                    quiet.start.clone(),
                    quiet.end.clone(),
                    quiet.time_zone.clone(),
                )
            },
        );
        self.notify_form = Some(NotificationForm {
            dirty: false,
            system_notify: base.system_notify,
            system_ask: base.system_ask,
            quiet: base.quiet_hours.is_some(),
            start: edit_input(&start, window, cx),
            end: edit_input(&end, window, cx),
            time_zone: edit_input(&time_zone, window, cx),
            base,
        });
    }

    fn update_form(
        &mut self,
        change: impl FnOnce(&mut NotificationForm),
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(form) = &mut self.notify_form {
            change(form);
            form.dirty = true;
        }
        cx.notify();
    }

    /// Web `NotificationsPanel`: a card with its switches, the quiet hours
    /// fields when on, then the note and Save.
    pub(super) fn render_notifications(&self, cx: &Context<'_, Self>) -> Div {
        self.notification_form_in(Language::En, cx)
    }

    /// The three switches, each wired to the form.
    fn notification_switches(
        &self,
        language: Language,
        cx: &Context<'_, Self>,
    ) -> Option<[(&'static str, bool, bruhs_ui::press::Control); 3]> {
        let form = self.notify_form.as_ref()?;
        let busy = self.busy;
        let updates = language.text("System notification for updates");
        let questions = language.text("System notification for questions");
        let quiet = language.text("Quiet hours");
        Some([
            (
                updates,
                form.system_notify,
                toggle(updates, form.system_notify, busy).on_activate(cx, |this, _, cx| {
                    this.update_form(|form| form.system_notify = !form.system_notify, cx)
                }),
            ),
            (
                questions,
                form.system_ask,
                toggle(questions, form.system_ask, busy).on_activate(cx, |this, _, cx| {
                    this.update_form(|form| form.system_ask = !form.system_ask, cx)
                }),
            ),
            (
                quiet,
                form.quiet,
                toggle(quiet, form.quiet, busy).on_activate(cx, |this, _, cx| {
                    this.update_form(|form| form.quiet = !form.quiet, cx)
                }),
            ),
        ])
    }

    /// Save: the server checks the quiet hours as typed, so the form
    /// saves on request rather than on every change.
    fn save_notifications_button(
        &self,
        language: Language,
        cx: &Context<'_, Self>,
    ) -> bruhs_ui::press::Control {
        control(
            "reactive-save-notifications",
            language.text("Save notification settings"),
            self.busy,
        )
        .on_activate(cx, |this, _, cx| {
            let Some(form) = &this.notify_form else {
                return;
            };
            let settings = settings_from_form(
                form.system_notify,
                form.system_ask,
                form.quiet,
                &value(&form.start, cx),
                &value(&form.end, cx),
                &value(&form.time_zone, cx),
            );
            this.send_in(
                ReactiveCommand::SetNotificationSettings { settings },
                Scope::Notifications,
                cx,
            );
        })
    }

    fn notification_form_in(&self, language: Language, cx: &Context<'_, Self>) -> Div {
        let note = muted(language.text(NOTIFICATIONS_NOTE)).text_color(theme::rambutan_500());
        let mut section = card()
            .debug_selector(|| "reactive-notifications".to_string())
            .child(heading(language.text("Agent notifications")));
        let (Some(form), Some(switches)) =
            (&self.notify_form, self.notification_switches(language, cx))
        else {
            return section.child(note);
        };
        let busy = self.busy;
        section = section
            .child(
                div().flex().flex_col().gap_1().children(
                    switches
                        .into_iter()
                        .map(|(label, on, switch)| toggle_row(label, on, switch)),
                ),
            )
            .when(form.quiet, |section| {
                section
                    .child(field(language.text("Start"), &form.start, false, busy))
                    .child(field(language.text("End"), &form.end, false, busy))
                    .child(field(
                        language.text("Time zone"),
                        &form.time_zone,
                        false,
                        busy,
                    ))
            })
            .child(note)
            .child(
                div()
                    .flex()
                    .child(self.save_notifications_button(language, cx)),
            )
            // Web: a failed save is reported under the button.
            .children(self.scoped_error(&Scope::Notifications));
        section
    }

    /// Settings, Notifications: the same form drawn as the page's other
    /// cards, a heading over framed rows with a switch on the right, and
    /// the note and Save under the card.
    fn notification_settings_card(&self, language: Language, cx: &Context<'_, Self>) -> Div {
        let note = muted(language.text(NOTIFICATIONS_NOTE)).text_color(theme::rambutan_500());
        let (Some(form), Some(switches)) =
            (&self.notify_form, self.notification_switches(language, cx))
        else {
            return div();
        };
        let busy = self.busy;
        let mut rows: Vec<AnyElement> = switches
            .into_iter()
            .map(|(label, on, switch)| {
                crate::views::workspace::plain_settings_row(
                    format!("settings-agent-notifications-{label}"),
                    label,
                    "",
                    Some(marked(label, on, switch).into_any_element()),
                )
            })
            .collect();
        if form.quiet {
            for (label, input) in [
                (language.text("Start"), &form.start),
                (language.text("End"), &form.end),
                (language.text("Time zone"), &form.time_zone),
            ] {
                rows.push(crate::views::workspace::plain_settings_row(
                    format!("settings-agent-notifications-{label}"),
                    label,
                    "",
                    Some(
                        div()
                            .w(px(QUIET_HOURS_FIELD_PX))
                            .max_w_full()
                            .min_w_0()
                            .child(input.text_element(label.into(), busy).h(px(32.0)))
                            .into_any_element(),
                    ),
                ));
            }
        }
        crate::views::workspace::settings_titled_card(
            crate::views::workspace::settings_heading_label(
                language.text("Agent notifications").into(),
                None,
            ),
            rows,
        )
        .debug_selector(|| "reactive-notifications".to_string())
        .child(
            div()
                .px(px(QUIET_HOURS_FOOTER_X_PX))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .child(note.flex_1())
                .child(self.save_notifications_button(language, cx)),
        )
        .children(
            self.scoped_error(&Scope::Notifications)
                .map(|error| error.px(px(QUIET_HOURS_FOOTER_X_PX))),
        )
    }

    pub(super) fn load_service(&mut self, cx: &mut Context<'_, Self>) {
        self.service.loaded = true;
        let client = self.client.clone();
        let operation = spawn_tokio(cx, async move { client.background_service().await });
        self.service.request = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update(cx, |this, cx| {
                if this.service.pending {
                    return;
                }
                match result {
                    Ok(status) => {
                        this.service.status = Some(status);
                        this.service.error = None;
                    }
                    Err(error) => this.service.error = Some(reactive_error(error)),
                }
                cx.notify();
            });
        }));
    }

    fn apply_service(&mut self, action: BackgroundServiceAction, cx: &mut Context<'_, Self>) {
        if self.service.pending {
            return;
        }
        self.service.pending = true;
        self.service.error = None;
        let client = self.client.clone();
        let operation = spawn_tokio(
            cx,
            async move { client.set_background_service(action).await },
        );
        self.service.request = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update(cx, |this, cx| {
                this.service.pending = false;
                match result {
                    Ok(status) => this.service.status = Some(status),
                    Err(error) => this.service.error = Some(reactive_error(error)),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn render_background_service(&self, cx: &Context<'_, Self>) -> Option<Div> {
        if self.service.status.is_none() && self.service.error.is_none() {
            return None;
        }
        // Web `BackgroundServicePanel`: a card beside Notifications.
        let mut section = card()
            .debug_selector(|| "reactive-background-service".to_string())
            .child(heading("Background service"));
        if let Some(status) = &self.service.status {
            section = section.child(
                div()
                    .min_w_0()
                    .font_family(theme::CODE_FONT_FAMILY)
                    .text_size(px(13.0))
                    .line_height(relative(1.5))
                    .text_color(theme::rambutan_300())
                    .child(status.detail.clone()),
            );
            if let Some((action, label)) = service_action(status) {
                section = section.child(
                    div().flex().child(
                        control_as(
                            "reactive-background-service",
                            label,
                            self.service.pending,
                            true,
                        )
                        .map(|el| {
                            on_press_view(el, cx, move |this, _, cx| this.apply_service(action, cx))
                        }),
                    ),
                );
            }
        }
        if let Some(error) = &self.service.error {
            section = section.child(
                div()
                    .id("reactive-service-error")
                    .role(Role::Alert)
                    .text_size(px(13.0))
                    .text_color(theme::lychee_300())
                    .child(error.clone()),
            );
        }
        Some(section)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        service_action, settings_from_form, BackgroundService, BackgroundServiceAction,
        ReactiveAutomations,
    };
    use crate::theme;
    use bruhs_models::reactive::{NotificationSettings, QuietHours, ReactiveSnapshot};
    use gpui::AppContext as _;

    /// PM-48: the web's order (Refresh under the introduction, Updates,
    /// Weekly engineering reports, then New automation and the empty line)
    /// and Notifications beside Background service from the `lg`
    /// breakpoint, stacked below it.
    #[gpui::test]
    fn agent_workflows_follow_the_web_order(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            bruhs_ui::init(cx);
            theme::apply_bruhs_theme(cx);
        });
        let holder = std::rc::Rc::new(std::cell::RefCell::new(None));
        let capture = holder.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let panel = cx.new(ReactiveAutomations::new);
            *capture.borrow_mut() = Some(panel.clone());
            bruhs_ui::Root::new(panel, window, cx)
        });
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(2400.0)));
        let panel = holder.borrow().clone().unwrap();
        panel.update_in(cx, |panel, _, cx| {
            panel.service.status = Some(BackgroundService {
                supported: true,
                detail: "Automations stop when this server stops.".into(),
                ..BackgroundService::default()
            });
            panel.show_snapshot_for_test(ReactiveSnapshot::default(), cx);
        });
        cx.run_until_parked();
        let bounds = |cx: &mut gpui::VisualTestContext, selector: &'static str| {
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} is drawn"))
        };
        let introduction = bounds(cx, "reactive-introduction");
        let refresh = bounds(cx, "reactive-Refresh");
        let updates = bounds(cx, "reactive-updates");
        let weekly = bounds(cx, "reactive-New report preset");
        let new_automation = bounds(cx, "reactive-New automation");
        assert!(
            refresh.top() > introduction.bottom(),
            "Refresh under the introduction"
        );
        assert!(refresh.left() <= introduction.left() + gpui::px(1.0));
        assert!(refresh.bottom() < updates.top(), "then Updates");
        assert!(updates.bottom() < weekly.top(), "then the weekly reports");
        assert!(
            weekly.bottom() < new_automation.top(),
            "then New automation"
        );
        let notifications = bounds(cx, "reactive-notifications");
        let service = bounds(cx, "reactive-background-service");
        assert!(notifications.top() > new_automation.bottom());
        assert_eq!(notifications.top(), service.top(), "side by side");
        assert!(notifications.right() < service.left());
        assert_eq!(notifications.size.width, service.size.width);

        cx.simulate_resize(gpui::size(gpui::px(900.0), gpui::px(2400.0)));
        cx.run_until_parked();
        let notifications = bounds(cx, "reactive-notifications");
        let service = bounds(cx, "reactive-background-service");
        assert!(
            service.top() > notifications.bottom(),
            "stacked below the web's lg breakpoint"
        );
    }

    #[test]
    fn notification_form_saves_quiet_hours_only_when_enabled() {
        assert_eq!(
            settings_from_form(true, false, false, "22:00", "07:00", "UTC"),
            NotificationSettings {
                system_notify: true,
                system_ask: false,
                quiet_hours: None,
            }
        );
        assert_eq!(
            settings_from_form(false, true, true, " 22:00", "07:30 ", " Europe/Paris "),
            NotificationSettings {
                system_notify: false,
                system_ask: true,
                quiet_hours: Some(QuietHours {
                    start: "22:00".into(),
                    end: "07:30".into(),
                    time_zone: "Europe/Paris".into(),
                }),
            }
        );
    }

    #[test]
    fn service_button_follows_install_state_and_hides_when_unsupported() {
        let mut status = BackgroundService {
            supported: false,
            detail: "Unavailable on this platform.".into(),
            ..BackgroundService::default()
        };
        assert_eq!(service_action(&status), None);
        status.supported = true;
        assert_eq!(
            service_action(&status),
            Some((
                BackgroundServiceAction::Install,
                "Keep agents running after quit"
            ))
        );
        status.installed = true;
        assert_eq!(
            service_action(&status),
            Some((
                BackgroundServiceAction::Uninstall,
                "Stop running after quit"
            ))
        );
    }
}
