//! Manage the local host's SSH profiles through the same service as Workbench.
use super::*;
use crate::{app_state::spawn_tokio, server_client::ServerClient, views::dropdown::Dropdown};
use bruhs_models::remote_hosts::{
    RemoteHost, RemoteHostCommand, RemoteHostProfile, RemoteHostSnapshot, RemoteHostState,
};
use bruhs_models::Uuid;

fn default_share_favorite_models() -> bool {
    true
}

/// Persisted load-balancing and pull-request sharing preferences across environments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct EnvironmentSharingPrefs {
    pub load_balancing_enabled: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub load_balancing_weights: BTreeMap<String, u8>,
    pub pull_request_sharing: bool,
    #[serde(default = "default_share_favorite_models")]
    pub share_favorite_models: bool,
}

impl Default for EnvironmentSharingPrefs {
    fn default() -> Self {
        Self {
            load_balancing_enabled: false,
            load_balancing_weights: BTreeMap::new(),
            pull_request_sharing: false,
            share_favorite_models: true,
        }
    }
}

impl EnvironmentSharingPrefs {
    pub(super) fn weight_for(&self, key: &str) -> u8 {
        self.load_balancing_weights
            .get(key)
            .copied()
            .unwrap_or(100)
            .clamp(10, 200)
    }

    pub(super) fn step_weight(&mut self, key: String, delta: i16) {
        let next =
            u8::try_from((i16::from(self.weight_for(&key)) + delta).clamp(10, 200)).unwrap_or(100);
        if next == 100 {
            self.load_balancing_weights.remove(&key);
        } else {
            self.load_balancing_weights.insert(key, next);
        }
    }

    /// Pick the candidate environment with the highest weighted free-capacity score.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by shared-project thread placement and load-balancing tests"
        )
    )]
    pub(super) fn select_weighted_target(&self, candidates: &[(&str, f32)]) -> Option<String> {
        candidates
            .iter()
            .max_by(|(a_id, a_free), (b_id, b_free)| {
                let a_score = (*a_free).max(0.0) * f32::from(self.weight_for(a_id));
                let b_score = (*b_free).max(0.0) * f32::from(self.weight_for(b_id));
                a_score.total_cmp(&b_score)
            })
            .map(|(id, _)| (*id).to_owned())
    }
}

const FIELDS: [&str; 6] = [
    "Name",
    "SSH alias or user@host",
    "SSH port",
    "Local port",
    "Remote task port",
    "Connection timeout (seconds)",
];

pub(super) struct Environments {
    snapshot: Option<RemoteHostSnapshot>,
    fields: [Entity<InputState>; 6],
    editing: Option<Uuid>,
    deleting: Option<Uuid>,
    error: Option<String>,
    saving: bool,
    reading: bool,
    revision: u64,
    pub(super) poll: Option<Task<()>>,
}

impl Environments {
    pub(super) fn new(window: &mut Window, cx: &mut Context<'_, Workspace>) -> Self {
        Self {
            snapshot: None,
            fields: FIELDS.map(|label| cx.new(|cx| InputState::new(window, cx).placeholder(label))),
            editing: None,
            deleting: None,
            error: None,
            saving: false,
            reading: false,
            revision: 0,
            poll: None,
        }
    }
    fn profile(&self, cx: &App) -> Result<RemoteHostProfile, String> {
        let [name, host, ssh, local, remote, timeout] = self
            .fields
            .each_ref()
            .map(|f| f.read(cx).value().trim().to_owned());
        let profile = RemoteHostProfile {
            id: self.editing.ok_or("Choose an environment to edit.")?,
            name,
            host,
            ssh_port: ssh
                .parse()
                .map_err(|_| "Enter an SSH port between 1 and 65535.")?,
            local_port: local
                .parse()
                .map_err(|_| "Enter a local port between 1024 and 65535.")?,
            remote_port: remote
                .parse()
                .map_err(|_| "Enter a remote task port between 1 and 65535.")?,
            connect_timeout_seconds: timeout
                .parse()
                .map_err(|_| "Enter a positive timeout in seconds.")?,
        };
        profile.validate().map_err(str::to_owned)?;
        Ok(profile)
    }
}

impl Workspace {
    pub(super) fn open_environments(&mut self, cx: &mut Context<'_, Self>) {
        self.refresh_environments(None, cx);
        self.environments.poll = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(3))
                .await;
            if this
                .update(cx, |this, cx| {
                    if !this.settings_visible()
                        || this.settings_section != SettingsSection::Environments
                    {
                        return false;
                    }
                    if this.environments.error.is_none() {
                        this.refresh_environments(None, cx);
                    }
                    true
                })
                .ok()
                != Some(true)
            {
                break;
            }
        }));
    }

    fn refresh_environments(
        &mut self,
        command: Option<RemoteHostCommand>,
        cx: &mut Context<'_, Self>,
    ) {
        let state = &mut self.environments;
        if state.saving || (command.is_none() && state.reading) {
            return;
        }
        let delete_profile = matches!(command, Some(RemoteHostCommand::Delete { .. }));
        let save_form = matches!(command, Some(RemoteHostCommand::Save { .. }));
        state.saving = command.is_some();
        state.reading = command.is_none();
        state.revision = state.revision.wrapping_add(1);
        let revision = state.revision;
        let request = spawn_tokio(cx, async move {
            ServerClient::workbench_client()
                .remote_hosts(command.as_ref())
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.environments;
                if state.revision != revision {
                    return;
                }
                state.saving = false;
                state.reading = false;
                match result {
                    Ok(snapshot) => {
                        state.error = snapshot.error.clone();
                        this.linked_keybindings.update_tunnels(&snapshot);
                        this.linked_projects.update_tunnels(&snapshot);
                        state.snapshot = Some(snapshot);
                        if delete_profile {
                            state.deleting = None;
                        }
                        if save_form {
                            state.editing = None;
                        }
                    }
                    Err(error) => {
                        state.error = Some(
                            error
                                .conflict_message()
                                .unwrap_or_else(|| settings_ui::friendly_server_error(&error)),
                        )
                    }
                }
                cx.notify();
            });
        })
        .detach();
        if self.environments.saving {
            cx.notify();
        }
    }

    fn edit_environment(
        &mut self,
        profile: Option<&RemoteHostProfile>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let state = &mut self.environments;
        state.deleting = None;
        state.error = None;
        state.editing = Some(profile.map_or_else(Uuid::new_v4, |p| p.id));
        let values = profile.map_or_else(
            || {
                let port = (45001..=65535)
                    .find(|port| {
                        !state
                            .snapshot
                            .iter()
                            .flat_map(|s| &s.hosts)
                            .any(|h| h.profile.local_port == *port)
                    })
                    .unwrap_or(45001);
                [
                    String::new(),
                    String::new(),
                    "22".into(),
                    port.to_string(),
                    "45000".into(),
                    "15".into(),
                ]
            },
            |p| {
                [
                    p.name.clone(),
                    p.host.clone(),
                    p.ssh_port.to_string(),
                    p.local_port.to_string(),
                    p.remote_port.to_string(),
                    p.connect_timeout_seconds.to_string(),
                ]
            },
        );
        for (field, value) in state.fields.iter().zip(values) {
            field.update(cx, |f, cx| f.set_value(value, window, cx));
        }
        state.fields[0].update(cx, |f, cx| f.focus(window, cx));
        cx.notify();
    }

    fn remote_environment_menu(
        &self,
        host: &RemoteHost,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        if self.environments.saving {
            return None;
        }

        let mut options = Vec::new();
        let mut add = |value: &'static str, label: &'static str| {
            options.push(DropdownOption {
                value: value.into(),
                label: label.into(),
                description: None,
            });
        };
        if host.state == RemoteHostState::Connected {
            add("open", "Open in browser");
            #[cfg(unix)]
            if host.forwarding_socket.is_some() {
                add("link-projects", "Link projects");
                if !self.linked_keybindings.linking_busy() {
                    add("link-shortcuts", "Link keybindings");
                }
            }
        } else if !host.state.active() {
            add("edit", "Edit");
            add("remove", "Remove");
        }
        if options.is_empty() {
            return None;
        }

        let trigger = SharedString::from(format!("environment-actions-{}", host.profile.id));
        let name = format!("Actions for {}", host.profile.name);
        let (toggle, _) = self.settings_dropdown_handlers(trigger.clone(), cx);
        let listbox = self.settings_listbox(trigger.as_ref());
        let workspace = cx.entity().downgrade();
        let host = host.clone();
        let select: SelectHandler = Rc::new(move |action, window, cx| {
            let _ = workspace.update(cx, |this, cx| {
                this.set_settings_open_dropdown(None);
                match action {
                    "open" => {
                        cx.open_url(&format!("http://127.0.0.1:{}/", host.profile.local_port))
                    }
                    #[cfg(unix)]
                    "link-projects" => this.open_project_link(Some(&host), window, cx),
                    #[cfg(unix)]
                    "link-shortcuts" => this.open_shortcut_link(Some(&host), window, cx),
                    "edit" => this.edit_environment(Some(&host.profile), window, cx),
                    "remove" => this.environments.deleting = Some(host.profile.id),
                    _ => {}
                };
                cx.notify();
            });
        });
        Some(
            Dropdown::new(
                trigger,
                &name,
                "",
                vec![DropdownGroup {
                    label: None,
                    mark: None,
                    options,
                }],
                listbox,
                toggle,
                select,
            )
            .action_menu(
                bruhs_ui::icons::ELLIPSIS,
                |action| {
                    let (icon, color) = match action {
                        "edit" => (bruhs_ui::icons::PENCIL, theme::rambutan_400()),
                        "remove" => (bruhs_ui::icons::IconName::Trash.path(), theme::lychee_300()),
                        "open" => (bruhs_ui::icons::EXTERNAL_LINK, theme::rambutan_400()),
                        _ => (bruhs_ui::icons::EXTERNAL_LINK, theme::rambutan_400()),
                    };
                    svg()
                        .path(icon)
                        .size(px(14.))
                        .text_color(color)
                        .into_any_element()
                },
                Some("remove"),
            )
            .end_aligned_popover(px(180.))
            .into_any_element(),
        )
    }

    pub(super) fn render_environments(&self, cx: &Context<'_, Self>) -> AnyElement {
        let state = &self.environments;
        let button = |id: SharedString, label: &'static str, disabled: bool| {
            web_button(
                id,
                WebButtonVariant::Outline,
                WebButtonSize::Small,
                ButtonState::disabled_if(disabled),
            )
            .aria_label(label)
            .child(label)
        };
        let local = self.settings_row(
            "settings-environment-local",
            "This computer",
            "",
            on_press_view(
                button("environment-sharing".into(), "Sharing & access", false),
                cx,
                |this, _, cx| this.set_settings_section(SettingsSection::Access, cx),
            )
            .into_any_element(),
        );
        let mut remotes = Vec::new();
        if state.editing.is_none() {
            remotes.push(
                self.settings_row(
                    "settings-remote-environments",
                    "Remote environments",
                    "",
                    on_press_view(
                        web_button(
                            "environment-add",
                            WebButtonVariant::Primary,
                            WebButtonSize::Small,
                            ButtonState::disabled_if(state.saving),
                        )
                        .aria_label("Add remote environment")
                        .gap_1p5()
                        .child(
                            svg()
                                .path(bruhs_ui::icons::PLUS)
                                .size(px(14.))
                                .text_color(theme::longan_950()),
                        )
                        .child("Add remote environment"),
                        cx,
                        |this, w, cx| this.edit_environment(None, w, cx),
                    )
                    .into_any_element(),
                ),
            );
        }
        if let Some(error) = state.error.as_ref().filter(|_| state.editing.is_none()) {
            remotes.push(
                self.settings_row(
                    "settings-environment-error",
                    "Connection status",
                    error.clone(),
                    on_press_view(
                        button("environment-retry".into(), "Retry", state.saving),
                        cx,
                        |this, _, cx| this.refresh_environments(None, cx),
                    )
                    .into_any_element(),
                ),
            );
        }
        for h in state.snapshot.iter().flat_map(|s| &s.hosts) {
            let p = &h.profile;
            let id = p.id;
            let (status, status_color) = match h.state {
                RemoteHostState::Disconnected => ("Disconnected", theme::rambutan_500()),
                RemoteHostState::Connecting => ("Connecting", theme::persimmon_300()),
                RemoteHostState::Connected => ("Connected", theme::pandan_300()),
                RemoteHostState::Disconnecting => ("Disconnecting", theme::persimmon_300()),
                RemoteHostState::Interrupted => ("Interrupted", theme::lychee_300()),
                RemoteHostState::Failed => ("Failed", theme::lychee_300()),
            };
            let active = h.state.active();
            let name = p.name.clone();
            let action_label = if active { "Disconnect" } else { "Connect" };
            let mut controls = div().flex().items_center().flex_wrap().gap_2();
            if !active && state.deleting == Some(id) {
                controls = controls
                    .child(on_press_view(
                        web_button(
                            format!("environment-confirm-{id}"),
                            WebButtonVariant::Destructive,
                            WebButtonSize::Small,
                            ButtonState::disabled_if(state.saving),
                        )
                        .child("Confirm removal"),
                        cx,
                        move |this, _, cx| {
                            this.refresh_environments(Some(RemoteHostCommand::Delete { id }), cx)
                        },
                    ))
                    .child(on_press_view(
                        button(
                            format!("environment-keep-{id}").into(),
                            "Cancel",
                            state.saving,
                        ),
                        cx,
                        |this, _, cx| {
                            this.environments.deleting = None;
                            cx.notify();
                        },
                    ));
            } else {
                controls = controls
                    .child(on_press_view(
                        button(
                            format!("environment-connect-{id}").into(),
                            action_label,
                            state.saving || h.state == RemoteHostState::Disconnecting,
                        )
                        .aria_label(format!("{action_label} {name}")),
                        cx,
                        move |this, _, cx| {
                            let action = if active {
                                RemoteHostCommand::Disconnect { id }
                            } else {
                                RemoteHostCommand::Connect { id }
                            };
                            this.refresh_environments(Some(action), cx);
                        },
                    ))
                    .children(self.remote_environment_menu(h, cx));
            }
            let connection = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .text_size(px(12.))
                .text_color(theme::rambutan_400())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .text_color(status_color)
                        .child(
                            div()
                                .size(px(6.))
                                .flex_none()
                                .rounded_full()
                                .bg(status_color),
                        )
                        .child(status),
                )
                .child("·")
                .child(p.host.clone());
            remotes.push(self.settings_row_with_label_action(
                format!("settings-environment-{id}"),
                name,
                h.error.clone().unwrap_or_default().into(),
                connection.into_any_element(),
                controls.into_any_element(),
            ));
        }
        if state.editing.is_some() {
            let fields = state.fields.iter().zip(FIELDS).map(|(field, label)| {
                div()
                    .w(px(270.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::rambutan_300())
                            .child(label),
                    )
                    .child(Input::new(field).aria_label(label))
            });
            let form = div()
                .w_full()
                .flex()
                .flex_col()
                .gap_3()
                .child(div().flex().flex_wrap().gap_3().children(fields));
            remotes.push(
                self.stacked_settings_row(
                    "settings-environment-editor",
                    "SSH connection",
                    svg()
                        .path(bruhs_ui::icons::TERMINAL)
                        .size(px(14.))
                        .text_color(theme::rambutan_400())
                        .into_any_element(),
                    "Use an OpenSSH alias or a user and host you trust.".into(),
                    form.when_some(state.error.clone(), |form, error| {
                        form.child(
                            div()
                                .id("environment-editor-error")
                                .role(Role::Alert)
                                .text_size(px(12.))
                                .text_color(theme::lychee_300())
                                .child(error),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(on_press_view(
                                button("environment-save".into(), "Save", state.saving),
                                cx,
                                |this, _, cx| match this.environments.profile(cx) {
                                    Ok(profile) => this.refresh_environments(
                                        Some(RemoteHostCommand::Save { profile }),
                                        cx,
                                    ),
                                    Err(error) => {
                                        this.environments.error = Some(error);
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(on_press_view(
                                button("environment-cancel".into(), "Cancel", state.saving),
                                cx,
                                |this, _, cx| {
                                    this.environments.editing = None;
                                    this.environments.error = None;
                                    cx.notify();
                                },
                            )),
                    )
                    .into_any_element(),
                ),
            );
        }
        let mut balancing = vec![self.settings_row(
            "settings-environment-load-balancing",
            "Load balancing",
            "Send new shared-project threads to machines with spare CPU and memory.",
            settings_ui::switch(
                "settings-toggle-load-balancing",
                self.environment_sharing.load_balancing_enabled,
                false,
                "Automatically balance load",
                cx,
                |this, _, cx| {
                    this.environment_sharing.load_balancing_enabled =
                        !this.environment_sharing.load_balancing_enabled;
                    this.persist_and_notify(cx);
                },
            ),
        )];
        if self.environment_sharing.load_balancing_enabled {
            let mut targets: Vec<(String, String)> = vec![("local".into(), "This computer".into())];
            for (id, name, _connected) in self.linked_projects.host_summaries() {
                targets.push((id, name));
            }
            for (key, label) in targets {
                let weight = self.environment_sharing.weight_for(&key);
                let dec_key = key.clone();
                let inc_key = key.clone();
                let controls = div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(on_press_view(
                        web_button(
                            SharedString::from(format!("lb-weight-dec-{key}")),
                            WebButtonVariant::Outline,
                            WebButtonSize::Small,
                            ButtonState::disabled_if(weight <= 10),
                        )
                        .aria_label(format!("Decrease weight for {label}"))
                        .child("−"),
                        cx,
                        move |this, _, cx| {
                            this.environment_sharing.step_weight(dec_key.clone(), -10);
                            this.persist_and_notify(cx);
                        },
                    ))
                    .child(
                        div()
                            .min_w(px(44.0))
                            .text_center()
                            .text_xs()
                            .text_color(theme::rambutan_200())
                            .child(format!("{weight}%")),
                    )
                    .child(on_press_view(
                        web_button(
                            SharedString::from(format!("lb-weight-inc-{key}")),
                            WebButtonVariant::Outline,
                            WebButtonSize::Small,
                            ButtonState::disabled_if(weight >= 200),
                        )
                        .aria_label(format!("Increase weight for {label}"))
                        .child("+"),
                        cx,
                        move |this, _, cx| {
                            this.environment_sharing.step_weight(inc_key.clone(), 10);
                            this.persist_and_notify(cx);
                        },
                    ));
                balancing.push(self.settings_row(
                    format!("settings-lb-weight-{key}"),
                    label,
                    "",
                    controls.into_any_element(),
                ));
            }
        }
        let mut sharing = vec![self.settings_row(
            "settings-environment-pr-sharing",
            "Pull request sharing",
            "Sync pull request status, review guides, and branch links.",
            settings_ui::switch(
                "settings-toggle-pr-sharing",
                self.environment_sharing.pull_request_sharing,
                false,
                "Pull request sharing",
                cx,
                |this, _, cx| {
                    this.environment_sharing.pull_request_sharing =
                        !this.environment_sharing.pull_request_sharing;
                    this.persist_and_notify(cx);
                },
            ),
        )];
        sharing.push(self.settings_row(
            "settings-environment-share-favorites",
            "Share favorite models",
            "",
            settings_ui::switch(
                "settings-toggle-share-favorites",
                self.environment_sharing.share_favorite_models,
                false,
                "Share favorite models",
                cx,
                |this, _, cx| {
                    this.environment_sharing.share_favorite_models =
                        !this.environment_sharing.share_favorite_models;
                    this.sync_linked_model_favorites(cx);
                    this.persist_and_notify(cx);
                },
            ),
        ));
        sharing.extend(self.project_environment_rows(cx));
        sharing.extend(self.shortcut_environment_rows(cx));
        let sharing_heading = div()
            .flex()
            .items_center()
            .justify_between()
            .pr_4()
            .child(self.settings_heading("Sharing", ""))
            .child(on_press_view(
                button("manage-environment-access".into(), "Manage access", false),
                cx,
                |_, _, cx| {
                    if let Ok(url) =
                        crate::server_client::ServerClient::workbench_client().shortcut_access_url()
                    {
                        cx.open_url(url.as_str());
                    }
                },
            ));
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.settings_card("", "", vec![local, self.render_environment_icon_row(cx)]))
            .child(self.settings_card("", "", remotes))
            .child(self.settings_card_with_heading(sharing_heading.into_any_element(), sharing))
            .child(self.settings_card("Thread placement", "", balancing))
            .into_any_element()
    }
}
