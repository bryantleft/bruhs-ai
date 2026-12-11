//! Prefer one microphone, with the system input as its fallback.
use super::*;

impl Workspace {
    pub(in crate::views::workspace) fn choose_voice_microphone(
        &mut self,
        value: &str,
        cx: &mut Context<'_, Self>,
    ) {
        let order = if value == "default" {
            vec![None]
        } else if let Some(name) = value.strip_prefix("device:") {
            vec![Some(name.to_owned()), None]
        } else {
            return;
        };
        self.dictation_prefs.set_microphone_order(order);
        self.stamp_run_prefs_on_threads(cx);
        self.persist_and_notify(cx);
    }

    pub(super) fn microphone_rows(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let order = self.dictation_prefs.ordered_microphones();
        let selected = order.first().and_then(Option::as_deref);
        let devices = self.voice_devices.as_ref().and_then(|r| r.as_ref().ok());
        let mut options = vec![DropdownOption {
            value: "default".into(),
            label: "System default".into(),
            description: None,
        }];
        let mut names = devices.cloned().unwrap_or_default();
        if let Some(name) = selected {
            if !names.iter().any(|n| n == name) {
                names.push(name.to_owned());
            }
        }
        for name in names {
            options.push(DropdownOption {
                value: format!("device:{name}").into(),
                label: name,
                description: None,
            });
        }
        let status = match &self.voice_devices {
            Some(Err(error)) => error.clone(),
            Some(Ok(names)) if names.is_empty() => "No microphone detected.".to_owned(),
            Some(Ok(names)) if selected.is_some_and(|name| !names.iter().any(|n| n == name)) => {
                let fallback = crate::voice_capture::preferred_input(
                    &order,
                    |name| names.iter().any(|n| n == name),
                    true,
                )
                .and_then(|index| order[index].as_deref())
                .unwrap_or("system default");
                format!("Disconnected. Using {fallback}.")
            }
            _ => String::new(),
        };
        let id = "settings-voice-microphone";
        let (toggle, select) = self.settings_dropdown_handlers(id, cx);
        let picker = bruhs_ui::dropdown::Dropdown::new(
            id,
            "Microphone",
            &selected.map_or_else(|| "default".to_owned(), |name| format!("device:{name}")),
            vec![DropdownGroup {
                label: None,
                mark: None,
                options,
            }],
            self.settings_listbox(id),
            toggle,
            select,
        )
        .leading_icon(crate::assets::MIC_ICON_PATH)
        .into_any_element();
        let controls = div()
            .id("desktop-settings-row-voice-mic")
            .flex()
            .flex_col()
            .p_4()
            .gap_3()
            .child(picker)
            .when(!status.is_empty(), |el| {
                el.child(div().text_sm().child(status))
            })
            .child(self.microphone_test_control(cx));
        vec![controls.into_any_element()]
    }
}
