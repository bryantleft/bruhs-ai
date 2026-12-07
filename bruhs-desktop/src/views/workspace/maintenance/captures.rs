//! The companion server owns browser capture storage and its cleanup policy.
use super::*;

#[derive(Default)]
pub(super) struct Retention {
    pub(super) days: Option<u16>,
    busy: bool,
    message: Option<String>,
}

impl Workspace {
    pub(in crate::views::workspace) fn refresh_capture_retention(
        &mut self,
        desired: Option<u16>,
        cx: &mut Context<'_, Self>,
    ) {
        let state = &mut self.maintenance.captures;
        if state.busy {
            return;
        }
        state.busy = true;
        state.message = None;
        let task = spawn_tokio(cx, async move {
            crate::server_client::ServerClient::workbench_client()
                .browser_capture_retention(desired)
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.maintenance.captures;
                state.busy = false;
                match result {
                    Ok(days) => state.days = Some(days),
                    Err(error) => {
                        state.message = Some(settings_ui::friendly_server_error(&error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn set_capture_days(&mut self, days: u16, cx: &mut Context<'_, Self>) {
        if days <= bruhs_core::uploads::browser_captures::MAX_DAYS {
            self.refresh_capture_retention(Some(days), cx);
        }
    }

    pub(super) fn capture_retention_row(&self, cx: &Context<'_, Self>) -> AnyElement {
        let state = &self.maintenance.captures;
        let label = "Delete old browser captures";
        let help = state.message.clone().unwrap_or_else(|| {
            if state.days.is_some() {
                "Remove saved browser captures after the selected number of days.".into()
            } else {
                "Loading capture policy…".into()
            }
        });
        let control = if state.message.is_some() && state.days.is_none() {
            on_press_view(
                web_button(
                    "settings-browser-capture-retry",
                    WebButtonVariant::Outline,
                    WebButtonSize::Default,
                    ButtonState::disabled_if(state.busy),
                )
                .aria_label("Retry browser capture settings")
                .child("Retry"),
                cx,
                |this, _, cx| this.refresh_capture_retention(None, cx),
            )
            .into_any_element()
        } else {
            let days = state.days.unwrap_or_default();
            settings_ui::control_column(
                self.settings_options_dropdown(
                    "settings-capture-retention",
                    label,
                    &days.to_string(),
                    self.retention_options(days),
                    cx,
                )
                .disabled(state.busy || state.days.is_none())
                .into_any_element(),
            )
        };
        self.environment_maintenance_row(
            "desktop-settings-row-browser-captures",
            label,
            help,
            match state.days {
                Some(days) => retention_label(days),
                None => "Unavailable".into(),
            },
            control,
        )
    }
}
