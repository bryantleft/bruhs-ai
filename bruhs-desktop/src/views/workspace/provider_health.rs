//! Local CLI sign-in health, independent of release and package-registry checks.
use super::updates_ui::icon_svg;
use super::*;
use crate::app_state::spawn_tokio;
use bruhs_core::agent_extensions::availability::ProviderAvailability;
use bruhs_models::logic::cli_login::{CliSetup, SwitchAlternative};
use bruhs_ui::icons::refresh_icon;
use std::time::Duration;

impl Workspace {
    pub(super) fn new_health_interval(
        seconds: u32,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Entity<InputState> {
        let field = cx.new(|cx| InputState::new(window, cx).default_value(seconds.to_string()));
        subscriptions.push(cx.subscribe_in(
            &field,
            window,
            |this: &mut Self, field, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    return;
                }
                let raw = field.read(cx).value().to_string();
                let next = raw.trim().parse::<u32>().map_or(this.health_interval, |n| {
                    if n == 0 {
                        0
                    } else {
                        n.clamp(30, 86400)
                    }
                });
                if raw != next.to_string() {
                    field.update(cx, |input, cx| {
                        input.set_value(next.to_string(), window, cx)
                    });
                }
                if this.health_interval != next {
                    this.custom_background();
                    this.health_interval = next;
                    this.schedule_health_checks(cx);
                    this.persist_and_notify(cx);
                }
            },
        ));
        field
    }
    pub(super) fn check_provider_health(&mut self, cx: &mut Context<'_, Self>) {
        if self.health_check.is_some() || self.provider_change_pending {
            return;
        }
        self.acp_models = crate::views::acp_models::load().unwrap_or_default();
        self.provider_availability =
            ProviderAvailability::load_for_project(self.settings_project_scope.as_ref())
                .map_err(|err| err.to_string());
        let Ok(prefs) = self.provider_availability.clone() else {
            cx.notify();
            return;
        };
        let probe = spawn_tokio(cx, crate::views::chat::cli_health(cx, prefs));
        self.health_check = Some(cx.spawn(async move |this, cx| {
            let mut health = probe.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(previous) = &this.health_result {
                    for row in &mut health {
                        if row.status == bruhs_core::agent::health::Status::Disabled {
                            row.version = previous
                                .iter()
                                .find(|old| old.id == row.id)
                                .and_then(|old| old.version.clone());
                        }
                    }
                }
                this.acp_models = crate::views::acp_models::load().unwrap_or_default();
                this.health_result = Some(health);
                this.health_check = None;
                this.sync_chat_provider_health(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn ready_acp_alternatives(&self) -> Vec<SwitchAlternative> {
        let Some(health) = self.health_result.as_deref() else {
            return Vec::new();
        };
        let prefs = self.provider_availability.as_ref().ok();
        health
            .iter()
            .filter(|row| row.provider == AgentProvider::Acp && row.is_ready())
            .filter_map(|row| {
                let id = row.id.strip_prefix("acp/")?;
                let instance = self.acp_models.iter().find(|instance| {
                    instance.id == id && prefs.is_none_or(|prefs| instance.enabled(prefs))
                })?;
                let model = instance.choices.first()?;
                Some(SwitchAlternative::new(model.id.clone(), row.name.clone()))
            })
            .collect()
    }

    pub(super) fn sync_chat_provider_health(&self, cx: &mut Context<'_, Self>) {
        let health = self.health_result.clone().unwrap_or_default();
        let acp = self.ready_acp_alternatives();
        for thread in &self.threads {
            thread.chat.update(cx, |chat, cx| {
                chat.set_provider_health(health.clone(), acp.clone(), cx);
            });
        }
    }

    pub(super) fn start_provider_sign_in(
        &mut self,
        provider: AgentProvider,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if provider.is_external() {
            self.open_cli_setup_terminal(provider, true, window, cx);
            return;
        }
        if self.provider_sign_in_pending.contains(&provider) {
            return;
        }
        let Some(login) = crate::views::chat::run_cli_login(provider, cx) else {
            self.open_cli_setup_terminal(provider, true, window, cx);
            return;
        };
        self.provider_sign_in_pending.insert(provider);
        self.provider_sign_in_notice.remove(&provider);
        let task = spawn_tokio(cx, login);
        cx.spawn(async move |this, cx| {
            let status = task.await;
            let _ = this.update(cx, |this, cx| {
                this.provider_sign_in_pending.remove(&provider);
                if status.is_authenticated() {
                    this.provider_sign_in_notice.remove(&provider);
                } else if let Some(message) = status.message() {
                    this.provider_sign_in_notice
                        .insert(provider, message.to_owned());
                }
                for thread in &this.threads {
                    thread.chat.update(cx, |chat, cx| {
                        chat.apply_provider_auth_status(provider, status.clone(), cx);
                    });
                }
                this.health_check = None;
                this.check_provider_health(cx);
            });
        })
        .detach();
        cx.notify();
    }
    fn change_provider(
        &mut self,
        write: impl FnOnce() -> std::io::Result<()> + Send + 'static,
        cx: &mut Context<'_, Self>,
    ) {
        if self.provider_change_pending {
            return;
        }
        self.provider_change_pending = true;
        self.provider_change_error = None;
        let save = cx.background_spawn(async move { write() });
        cx.spawn(async move |this, cx| {
            let result = save.await;
            let _ = this.update(cx, |this, cx| {
                this.provider_change_pending = false;
                this.provider_change_error = result
                    .err()
                    .map(|err| format!("Could not change provider settings: {err}"));
                this.health_check = None;
                this.check_provider_health(cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn schedule_health_checks(&mut self, cx: &mut Context<'_, Self>) {
        self.health_timer = None;
        let seconds = self.health_interval;
        if seconds == 0 {
            return;
        }
        if !self.background_paused() {
            self.check_provider_health(cx);
        }
        self.health_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_secs(u64::from(seconds)))
                .await;
            if this
                .update(cx, |this, cx| {
                    if !this.background_paused() {
                        this.check_provider_health(cx)
                    }
                })
                .is_err()
            {
                return;
            }
        }));
    }
    pub(super) fn provider_health_card(&self, width: f32, cx: &Context<'_, Self>) -> AnyElement {
        use bruhs_core::agent::health::{ProviderHealth, Status};
        let checking = self.health_check.is_some() || self.provider_change_pending;
        let refresh = web_button(
            "provider-health-check",
            WebButtonVariant::Outline,
            WebButtonSize::Small,
            ButtonState::disabled_if(checking),
        )
        .aria_label("Refresh provider status")
        .when(checking, |el| el.aria_description("Refresh in progress"))
        .child(refresh_icon(px(14.), theme::rambutan_400(), checking, cx))
        .child("Refresh");
        let toolbar = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(on_press_view(refresh, cx, |this, _, cx| {
                this.check_provider_health(cx)
            }))
            .child(on_press_view(
                web_button(
                    "acp-add-provider",
                    WebButtonVariant::Outline,
                    WebButtonSize::Small,
                    ButtonState::disabled_if(self.provider_change_pending),
                )
                .track_focus(&self.provider_add_focus)
                .aria_label("Add provider")
                .debug_selector(|| "acp-add-provider".into())
                .child("Add provider"),
                cx,
                |this, w, cx| this.open_provider_editor(None, w, cx),
            ))
            .into_any_element();
        let mut rows = Vec::new();
        if let Some(error) = self
            .provider_change_error
            .as_ref()
            .or(self.provider_availability.as_ref().err())
        {
            rows.push(
                div()
                    .px_4()
                    .py_2()
                    .text_sm()
                    .text_color(theme::lychee_400())
                    .child(error.clone())
                    .into_any_element(),
            );
        }
        let providers = self.health_result.as_deref().unwrap_or_default();
        let status_label = |provider, name: &str, row: Option<&ProviderHealth>| {
            let status = if self
                .provider_availability
                .as_ref()
                .is_ok_and(|prefs| !prefs.enabled(provider))
            {
                Some(Status::Disabled)
            } else {
                row.map(|row| row.status)
            };
            let status_text = match status {
                Some(Status::Ready | Status::Configured) => {
                    (!row.is_some_and(ProviderHealth::is_ready)).then_some("Needs setup")
                }
                Some(status) => Some(status.label()),
                None if checking => Some("Checking…"),
                None => Some("Not checked"),
            };
            let color = match status {
                // Not installed is a neutral state, so secondary text;
                // lychee is for a check that actually failed.
                Some(Status::Failed) => theme::lychee_400(),
                Some(Status::TimedOut | Status::SignedOut) => theme::durian_400(),
                _ => theme::rambutan_400(),
            };
            let id = row.map_or(provider.as_str(), |r| r.id.as_str());
            let name_selector = format!("provider-health-name-{id}");
            let name_indent = px(assets::PROVIDER_LOGO_SIZE_PX + 12.0);
            div()
                .w_full()
                .min_w_0()
                .pl(name_indent)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div().flex().flex_wrap().items_center().gap_2().child(
                        div()
                            .debug_selector(move || name_selector)
                            .max_w_full()
                            .relative()
                            .font_weight(FontWeight::MEDIUM)
                            .text_sm()
                            .child(div().max_w_full().truncate().child(name.to_owned()))
                            .child(
                                // Anchor the mark to the name even when the version wraps.
                                div()
                                    .absolute()
                                    .left(-name_indent)
                                    .top_0()
                                    .bottom_0()
                                    .flex()
                                    .items_center()
                                    .child(provider_identity_mark(
                                        provider,
                                        row.and_then(|r| r.accent_color),
                                        cx,
                                    )),
                            ),
                    ),
                )
                .when_some(status_text, |el, text| {
                    el.child(
                        div()
                            .id(SharedString::from(format!("provider-health-status-{id}")))
                            .role(Role::Status)
                            .text_xs()
                            .text_color(color)
                            .min_w_0()
                            .truncate()
                            .child(text),
                    )
                })
                .into_any_element()
        };
        let detail_heading = |name: &str, row: Option<&ProviderHealth>| {
            let mut metadata = Vec::new();
            if let Some(version) = row.and_then(|r| r.version.as_ref()) {
                metadata.push(format!("Version {version}"));
            }
            if let Some(count) = row
                .filter(|r| r.status != Status::Disabled)
                .and_then(|r| r.model_count)
            {
                metadata.push(format!(
                    "{count} {}",
                    if count == 1 { "model" } else { "models" }
                ));
            }
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::MEDIUM)
                        .child(name.to_owned()),
                )
                .when(!metadata.is_empty(), |el| {
                    // Each fact its own item, spaced apart.
                    el.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_x_3()
                            .text_sm()
                            .text_color(theme::rambutan_400())
                            .children(metadata.into_iter().map(|fact| div().child(fact))),
                    )
                })
        };
        let selected = if providers
            .iter()
            .any(|row| row.id == self.selected_provider_id)
            || AgentProvider::ALL
                .iter()
                .any(|p| p.as_str() == self.selected_provider_id && *p != AgentProvider::Acp)
        {
            self.selected_provider_id.as_str()
        } else {
            "claude"
        };
        let mut list = div().flex().flex_col().gap_1().p_2();
        let mut detail = div().min_w_0().flex_1().p_4().flex().flex_col().gap_3();
        let choice = |id: &str, name: &str, label: AnyElement| {
            let value = id.to_owned();
            let selector = format!("provider-select-{id}");
            let button = web_button(
                SharedString::from(selector.clone()),
                WebButtonVariant::Ghost,
                WebButtonSize::Small,
                ButtonState::Enabled,
            )
            .w_full()
            .justify_start()
            .px_2()
            .py_2()
            .debug_selector(move || selector)
            .aria_label(format!("Show {name} settings"))
            .when(selected == id, |el| el.bg(theme::selection()))
            .child(label);
            on_press_view(button, cx, move |ws, _, cx| {
                ws.selected_provider_id = value.clone();
                cx.notify();
            })
        };
        for (provider, selector) in [
            (AgentProvider::Claude, "settings-health-claude"),
            (AgentProvider::Codex, "settings-health-codex"),
            (AgentProvider::Cursor, "settings-health-cursor"),
            (AgentProvider::Antigravity, "settings-health-antigravity"),
            (AgentProvider::Grok, "settings-health-grok"),
            (AgentProvider::OpenCode, "settings-health-opencode"),
        ] {
            let row = providers.iter().find(|row| row.provider == provider);
            let prefs = self.provider_availability.as_ref().ok();
            let enabled = prefs.is_some_and(|prefs| prefs.enabled(provider));
            let visible_row = row.filter(|r| !enabled || r.status != Status::Disabled);
            let nav_label = status_label(provider, provider.label(), visible_row);
            list = list.child(choice(provider.as_str(), provider.label(), nav_label));
            if selected != provider.as_str() && self.settings_search_inventory.borrow().is_none() {
                continue;
            }
            let guide = visible_row
                .filter(|row| enabled && row.status == Status::NotInstalled)
                .and_then(|_| CliSetup::for_provider(provider))
                .map(|setup| self.provider_install_guide(setup, cx));
            detail = detail.child(detail_heading(provider.label(), visible_row));
            let label = div()
                .flex()
                .flex_col()
                .items_start()
                .gap_1()
                .child("Enabled")
                .children(guide)
                .into_any_element();
            let notice = enabled
                .then(|| self.provider_sign_in_notice.get(&provider))
                .flatten();
            let label = if let Some(notice) = notice {
                div()
                    .flex()
                    .min_w_0()
                    .flex_col()
                    .gap_1()
                    .child(label)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::durian_200())
                            .line_clamp(2)
                            .child(notice.clone()),
                    )
                    .into_any_element()
            } else {
                label
            };
            let actions = enabled
                .then(|| self.builtin_provider_setup_actions(provider, visible_row, cx))
                .flatten();
            let label = if let Some(actions) = actions {
                div()
                    .flex()
                    .min_w_0()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(div().min_w_0().flex_1().child(label))
                    .child(actions)
                    .into_any_element()
            } else {
                label
            };
            let content = self.provider_switch(
                label,
                provider.as_str(),
                provider.label(),
                enabled,
                prefs.is_some_and(|p| p.environment_enabled(provider)),
                prefs.is_none() || self.provider_change_pending,
                cx,
                move |this, _, cx| {
                    this.change_provider(
                        move || ProviderAvailability::set_enabled(provider, !enabled),
                        cx,
                    )
                },
            );
            let details = self.provider_update_details(provider, cx);
            let content = if details.is_empty() {
                content
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(content)
                    .children(details)
                    .into_any_element()
            };
            detail = detail.child(self.settings_status_row(selector, provider.label(), content));
        }
        for row in providers
            .iter()
            .filter(|r| r.provider == AgentProvider::Acp)
        {
            list = list.child(choice(
                &row.id,
                &row.name,
                status_label(row.provider, &row.name, Some(row)),
            ));
            if selected != row.id {
                continue;
            }
            let Some(id) = row.id.strip_prefix("acp/") else {
                continue;
            };
            detail = detail.child(detail_heading(&row.name, Some(row)));
            let label = div().child("Enabled").into_any_element();
            let id = id.to_owned();
            let target = id.clone();
            let edit = web_button(
                SharedString::from(format!("acp-edit-{id}")),
                WebButtonVariant::Ghost,
                WebButtonSize::Small,
                ButtonState::disabled_if(self.provider_change_pending),
            )
            .aria_label(format!("Edit {}", row.name))
            .child("Edit");
            let label = div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(div().min_w_0().flex_1().child(label))
                .child(on_press_view(edit, cx, move |this, w, cx| {
                    this.open_provider_editor(Some(&target), w, cx)
                }))
                .into_any_element();
            let enabled = row.status != Status::Disabled;
            detail = detail.child(self.provider_switch(
                label,
                &row.id,
                &row.name,
                enabled,
                row.environment_enabled,
                checking,
                cx,
                move |this, _, cx| {
                    let id = id.clone();
                    this.change_provider(
                        move || bruhs_core::agent_extensions::set_acp_enabled(&id, !enabled),
                        cx,
                    );
                },
            ));
        }
        let wide = width >= 600.;
        rows.push(
            div()
                .flex()
                .when(!wide, |el| el.flex_col())
                .child(
                    list.when(wide, |el| el.w(px(220.)).flex_none().border_r_1())
                        .when(!wide, |el| el.border_b_1())
                        .border_color(theme::longan_800()),
                )
                .child(detail)
                .into_any_element(),
        );
        rows.push(self.settings_advanced_button(
            "provider-health-advanced",
            "Advanced provider settings",
            cx,
        ));
        if self.show_settings_advanced("provider-health-advanced") {
            rows.push(
                self.settings_row(
                    "settings-row-provider-health-interval",
                    "Provider health check interval",
                    "Seconds between background status checks. Set to 0 to refresh manually.",
                    settings_ui::control_column(
                        Input::new(&self.health_interval_input)
                            .aria_label("Provider health check interval in seconds")
                            .into_any_element(),
                    ),
                ),
            );
            rows.extend(self.model_api_rows(cx));
        }
        let heading = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(self.defaults_scope_control(cx))
            .child(toolbar)
            .into_any_element();
        self.settings_card_with_heading(heading, rows)
    }
}

impl Workspace {
    fn provider_install_guide(&self, setup: CliSetup, cx: &Context<'_, Self>) -> AnyElement {
        let id = format!("provider-guide-{}", setup.provider.as_str());
        let selector = id.clone();
        on_press_view(
            div()
                .id(SharedString::from(id))
                .debug_selector(move || selector)
                .role(Role::Link)
                .aria_label(format!("{} install guide", setup.provider.label()))
                .tab_index(0)
                .cursor_pointer()
                .rounded(px(4.))
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(|el| el.border_color(theme::persimmon_400()))
                .hover(|el| el.text_color(theme::persimmon_300()))
                .flex()
                .items_center()
                .gap_1()
                .px_1()
                .py_0p5()
                .text_xs()
                .text_color(theme::rambutan_300())
                .child(div().underline().child("Install guide"))
                .child(
                    svg()
                        .path(bruhs_ui::icons::EXTERNAL_LINK)
                        .size(px(theme::ICON_XS_PX)),
                ),
            cx,
            move |_, _, cx| cx.open_url(setup.install_guide),
        )
        .into_any_element()
    }

    fn builtin_provider_setup_actions(
        &self,
        provider: AgentProvider,
        row: Option<&bruhs_core::agent::health::ProviderHealth>,
        cx: &Context<'_, Workspace>,
    ) -> Option<AnyElement> {
        use bruhs_core::agent::health::{setup_terminal_command, Status};
        let row = row?;
        let id = provider.as_str();
        let name = provider.label();
        if row.status == Status::NotInstalled {
            setup_terminal_command(provider, false)?;
            let install_id = format!("provider-install-{id}");
            let install_selector = install_id.clone();
            let install = web_button(
                SharedString::from(install_id),
                WebButtonVariant::Outline,
                WebButtonSize::Small,
                ButtonState::disabled_if(self.provider_change_pending),
            )
            .debug_selector(move || install_selector)
            .aria_label(format!("Install {name}"))
            .child("Install");
            return Some(
                on_press_view(install, cx, move |this, window, cx| {
                    this.open_cli_setup_terminal(provider, false, window, cx);
                })
                .into_any_element(),
            );
        }
        if !row.needs_sign_in() {
            return None;
        }
        let signing_in = self.provider_sign_in_pending.contains(&provider);
        let disabled = signing_in || self.provider_change_pending;
        let label = if signing_in {
            "Signing in…"
        } else if provider == AgentProvider::OpenCode {
            "Set up"
        } else {
            "Sign in"
        };
        let sign_in_id = format!("provider-sign-in-{id}");
        let sign_in_selector = sign_in_id.clone();
        let sign_in = web_button(
            SharedString::from(sign_in_id),
            WebButtonVariant::Outline,
            WebButtonSize::Small,
            ButtonState::disabled_if(disabled),
        )
        .debug_selector(move || sign_in_selector)
        .aria_label(format!("{label} {name}"))
        .child(label);
        let sign_in = sign_in.when(!disabled, |el| {
            on_press_view(el, cx, move |this, window, cx| {
                this.start_provider_sign_in(provider, window, cx);
            })
        });
        let mut controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .child(sign_in);
        if !provider.is_external() && self.provider_sign_in_notice.contains_key(&provider) {
            let terminal_id = format!("provider-terminal-{id}");
            let terminal_selector = terminal_id.clone();
            let terminal = web_button(
                SharedString::from(terminal_id),
                WebButtonVariant::Ghost,
                WebButtonSize::Small,
                ButtonState::disabled_if(self.provider_change_pending),
            )
            .debug_selector(move || terminal_selector)
            .aria_label(format!("Open terminal to sign in to {name}"))
            .child("Open terminal");
            controls = controls.child(on_press_view(terminal, cx, move |this, window, cx| {
                this.open_cli_setup_terminal(provider, true, window, cx);
            }));
        }
        Some(controls.into_any_element())
    }

    fn provider_source_button(
        &self,
        id: &str,
        project: bool,
        device: bool,
        cx: &Context<'_, Workspace>,
    ) -> AnyElement {
        const MENU: &str = "project-provider-source";
        let open =
            self.settings_open_dropdown() == Some(MENU) && self.provider_override_source == id;
        let id = id.to_owned();
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let observed = bounds.clone();
        let trigger = web_button(
            SharedString::from(format!("provider-source-{id}")),
            WebButtonVariant::Ghost,
            WebButtonSize::Small,
            ButtonState::Enabled,
        )
        .aria_label("Overridden for this project. Show where this value comes from")
        .tooltip(|window, cx| Tooltip::new("Overridden for this project").build(window, cx))
        .size(px(24.))
        .p_0()
        .child(icon_svg(
            assets::GIT_BRANCH_ICON_PATH,
            14.,
            theme::persimmon_400(),
        ));
        div()
            .relative()
            .flex_none()
            .on_children_prepainted(move |children, _, _| {
                if let Some(first) = children.first() {
                    observed.set(*first);
                }
            })
            .child(on_press_view(trigger, cx, move |ws, _, cx| {
                ws.provider_override_source.clone_from(&id);
                ws.set_settings_open_dropdown((!open).then_some(MENU.into()));
                cx.notify();
            }))
            .when(open, |wrapper| {
                let menu = div()
                    .id("provider-setting-source")
                    .role(gpui::accesskit::Role::Group)
                    .aria_label("Provider setting sources")
                    .occlude()
                    .w(px(188.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::ring_floating())
                    .bg(theme::longan_900())
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children([("Project", project), ("Device", device)].into_iter().map(
                        |(scope, enabled)| {
                            let effective = scope == "Project";
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .rounded(px(5.))
                                .px_2()
                                .py_1()
                                .text_sm()
                                .when(effective, |row| {
                                    row.bg(theme::longan_800()).font_weight(FontWeight::MEDIUM)
                                })
                                .when(!effective, |row| row.text_color(theme::rambutan_400()))
                                .child(scope)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(if enabled { "On" } else { "Off" })
                                        .child(div().w(px(14.)).when(effective, |el| {
                                            el.child(icon_svg(
                                                assets::CHECK_ICON_PATH,
                                                14.,
                                                theme::persimmon_400(),
                                            ))
                                        })),
                                )
                        },
                    ))
                    .on_mouse_down_out(cx.listener(move |ws, event: &MouseDownEvent, _, cx| {
                        if !bounds.get().contains(&event.position) {
                            ws.set_settings_open_dropdown(None);
                            cx.notify();
                        }
                    }));
                wrapper.child(div().absolute().top_0().left_0().child(
                    bruhs_ui::menu_popover::menu_popover(
                        size(px(24.), px(24.)),
                        menu.into_any_element(),
                    ),
                ))
            })
            .into_any_element()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "provider switch helper threads UI state and toggle callback"
    )]
    fn provider_switch(
        &self,
        label: AnyElement,
        id: &str,
        name: &str,
        enabled: bool,
        environment_enabled: bool,
        disabled: bool,
        cx: &Context<'_, Workspace>,
        action: impl Fn(&mut Workspace, &mut Window, &mut Context<'_, Workspace>) + Clone + 'static,
    ) -> AnyElement {
        let switch = bruhs_ui::switch::switch(
            format!("provider-enabled-{id}"),
            format!("Enable {name}"),
            enabled,
            bruhs_ui::press::Interactivity::disabled_if(disabled),
        );
        let scope = self.settings_project_scope.clone();
        let target = id.to_owned();
        let overridden = !scope.is_empty()
            && self
                .provider_availability
                .as_ref()
                .is_ok_and(|p| p.project_override(id).is_some());
        let switch = switch.when(!disabled, |el| {
            on_press_view(el, cx, move |ws, w, cx| {
                if scope.is_empty() {
                    action(ws, w, cx);
                } else {
                    let scope = scope.clone();
                    let target = target.clone();
                    ws.change_provider(
                        move || {
                            ProviderAvailability::set_project_override(
                                scope.as_ref(),
                                &target,
                                Some(!enabled),
                            )
                        },
                        cx,
                    );
                }
            })
        });
        let scope = self.settings_project_scope.clone();
        let target = id.to_owned();
        div()
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .child(div().min_w_0().flex_1().child(label))
            .when(overridden, |row| {
                let reset = web_button(
                    SharedString::from(format!("reset-provider-{id}")),
                    WebButtonVariant::Ghost,
                    WebButtonSize::Small,
                    ButtonState::disabled_if(disabled),
                )
                .aria_label(format!("Reset {name} to inherited setting"))
                .child("Reset");
                row.child(self.provider_source_button(id, enabled, environment_enabled, cx))
                    .child(reset.when(!disabled, |el| {
                        on_press_view(el, cx, move |ws, _, cx| {
                            let scope = scope.clone();
                            let target = target.clone();
                            ws.change_provider(
                                move || {
                                    ProviderAvailability::set_project_override(
                                        scope.as_ref(),
                                        &target,
                                        None,
                                    )
                                },
                                cx,
                            );
                        })
                    }))
            })
            .child(switch)
            .into_any_element()
    }
}
