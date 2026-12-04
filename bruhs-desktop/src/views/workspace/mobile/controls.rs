use super::*;
use bruhs_ui::press::Pressable;
use bruhs_ui::zoom::px;
fn note(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .text_size(px(12.0))
        .text_color(theme::rambutan_400())
        .child(text.into())
}
fn field(label: &'static str, input: &Entity<InputState>, disabled: bool) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w_0()
        .child(note(label))
        .child(Input::new(input).aria_label(label).disabled(disabled))
}
fn control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    let label = label.into();
    web_button(
        id,
        WebButtonVariant::Outline,
        WebButtonSize::Small,
        ButtonState::disabled_if(disabled),
    )
    .aria_label(label.clone())
    .child(label)
}
impl Workspace {
    pub(in crate::views::workspace) fn select_access_option(
        &mut self,
        id: &str,
        value: &str,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if id != "settings-environment-icon" {
            return false;
        }
        if AccessPreferences::ICONS.iter().any(|(k, _)| *k == value) {
            self.access_preferences.environment_icon = value.to_owned();
            self.persist_and_notify(cx);
        }
        true
    }

    pub(in crate::views::workspace) fn sync_relay_to_server(&mut self, cx: &mut Context<'_, Self>) {
        if cx.try_global::<crate::app_state::DesktopState>().is_none() {
            return;
        }
        let config = self.access_preferences.to_relay_config();
        let task = crate::app_state::spawn_tokio(cx, async move {
            crate::server_client::ServerClient::workbench_client()
                .relay_update(&config)
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(snap) => {
                        this.mobile.held_webhooks = snap.held_webhook_count;
                        this.mobile.relay_notice = Some(if snap.config.enabled {
                            format!("Managed relay saved ({}).", snap.config.relay_url)
                        } else {
                            "Relay settings synced with local server.".into()
                        });
                    }
                    Err(err) => {
                        this.mobile.relay_notice = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::views::workspace) fn flush_held_webhooks(&mut self, cx: &mut Context<'_, Self>) {
        if cx.try_global::<crate::app_state::DesktopState>().is_none() {
            return;
        }
        let task = crate::app_state::spawn_tokio(cx, async move {
            crate::server_client::ServerClient::workbench_client()
                .relay_flush_webhooks()
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(reply) => {
                        this.mobile.held_webhooks = reply.remaining;
                        this.mobile.relay_notice = Some(format!(
                            "Flushed {} held webhook{} ({} expired).",
                            reply.flushed,
                            if reply.flushed == 1 { "" } else { "s" },
                            reply.expired
                        ));
                    }
                    Err(err) => {
                        this.mobile.relay_notice = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::views::workspace) fn render_environment_icon_row(
        &self,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        self.settings_row(
            "settings-access-environment-icon",
            "Environment icon",
            "",
            settings_ui::control_column(self.choice_control(
                "settings-environment-icon",
                "Environment icon",
                &self.access_preferences.environment_icon,
                AccessPreferences::ICONS,
                cx,
            )),
        )
    }

    pub(in crate::views::workspace) fn render_sharing_access(
        &self,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let device_rows = vec![
            self.settings_row(
                "settings-access-require-approval",
                "Require approval for new devices",
                "",
                settings_ui::switch(
                    "settings-toggle-require-device-approval",
                    self.access_preferences.require_device_approval,
                    false,
                    "Require approval for new devices",
                    cx,
                    |this, _, cx| {
                        this.access_preferences.require_device_approval =
                            !this.access_preferences.require_device_approval;
                        this.sync_relay_to_server(cx);
                        this.persist_and_notify(cx);
                    },
                ),
            ),
            self.settings_row(
                "settings-access-publish-activity",
                "Share agent activity",
                "Send notifications and Live Activities to paired phones.",
                settings_ui::switch(
                    "settings-toggle-publish-agent-activity",
                    self.access_preferences.publish_agent_activity,
                    false,
                    "Share agent activity",
                    cx,
                    |this, _, cx| {
                        this.access_preferences.publish_agent_activity =
                            !this.access_preferences.publish_agent_activity;
                        this.sync_relay_to_server(cx);
                        this.persist_and_notify(cx);
                    },
                ),
            ),
        ];
        let mut advanced =
            vec![self.settings_advanced_button("access-advanced", "Advanced access settings", cx)];
        if self.show_settings_advanced("access-advanced") {
            advanced.extend(self.advanced_access_rows(cx));
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_mobile(cx))
            .child(self.settings_card("Device permissions", "", device_rows))
            .child(self.render_trusted_folders(cx))
            .child(self.settings_card("", "", advanced))
            .into_any_element()
    }

    fn advanced_access_rows(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let tailscale_origin = self.mobile.origin.read(cx).value().trim().to_owned();
        const TAILSCALE_TEMPLATE: &str = "https://this-machine.tailnet.ts.net";
        let tailscale_configured = tailscale_origin != TAILSCALE_TEMPLATE
            && reqwest::Url::parse(&tailscale_origin).is_ok_and(|url| {
                url.scheme() == "https"
                    && url.host_str().is_some_and(|host| host.ends_with(".ts.net"))
            });
        let tailscale_action = control(
            "access-tailscale-template",
            if tailscale_configured {
                "Using Tailscale"
            } else {
                "Use Tailscale Serve"
            },
            tailscale_configured || !matches!(self.mobile.connection, Connection::Off),
        )
        .activate(cx, |this, window, cx| {
            this.mobile.proxy = true;
            this.mobile.origin.update(cx, |input, cx| {
                input.set_value(TAILSCALE_TEMPLATE, window, cx);
                input.set_selected_range("https://".len()..input.value().len(), cx);
                input.focus(window, cx);
            });
            this.settings_scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        let relay_controls = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_2()
                    .child(
                        field(
                            "Managed relay HTTPS URL",
                            &self.mobile.relay_url_input,
                            false,
                        )
                        .w(px(360.))
                        .max_w_full(),
                    )
                    .child(
                        control("access-relay-save", "Save relay", false)
                            .min_h(px(32.))
                            .debug_selector(|| "access-relay-save".into())
                            .activate(cx, |this, _, cx| {
                                let url = this
                                    .mobile
                                    .relay_url_input
                                    .read(cx)
                                    .value()
                                    .trim()
                                    .to_owned();
                                let candidate = AccessPreferences {
                                    relay_url: url.clone(),
                                    ..this.access_preferences.clone()
                                };
                                if let Err(msg) = candidate.to_relay_config().validate() {
                                    this.mobile.relay_notice = Some(msg.into());
                                    cx.notify();
                                    return;
                                }
                                this.access_preferences.relay_url = url;
                                this.sync_relay_to_server(cx);
                                this.persist_and_notify(cx);
                            }),
                    ),
            )
            .when_some(self.mobile.relay_notice.clone(), |el, msg| {
                el.child(note(msg))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .border_t_1()
                    .border_color(theme::longan_800())
                    .pt_2()
                    .child(note(if self.mobile.held_webhooks > 0 {
                        let count = self.mobile.held_webhooks;
                        format!("{count} held webhook{}", if count == 1 { "" } else { "s" })
                    } else {
                        "Webhook queue".into()
                    }))
                    .child(
                        control("access-relay-flush", "Flush held webhooks", false)
                            .debug_selector(|| "access-relay-flush".into())
                            .activate(cx, |this, _, cx| this.flush_held_webhooks(cx)),
                    ),
            );
        let mut rows = Vec::new();
        if matches!(self.mobile.connection, Connection::Off) {
            rows.push(
                self.stacked_settings_row(
                    "settings-access-phone-network",
                    "Phone network",
                    svg()
                        .path(bruhs_ui::icons::SMARTPHONE)
                        .size(px(14.))
                        .text_color(theme::rambutan_400())
                        .into_any_element(),
                    "".into(),
                    self.phone_network_fields(cx).into_any_element(),
                ),
            );
        }
        rows.extend([
            self.settings_row(
                "settings-access-hold-webhooks",
                "Hold webhooks while offline",
                "Keep webhook requests for up to 24 hours while this environment is offline.",
                settings_ui::switch(
                    "settings-toggle-hold-webhooks-offline",
                    self.access_preferences.hold_webhooks_while_offline,
                    false,
                    "Hold webhooks while offline",
                    cx,
                    |this, _, cx| {
                        this.access_preferences.hold_webhooks_while_offline =
                            !this.access_preferences.hold_webhooks_while_offline;
                        this.sync_relay_to_server(cx);
                        this.persist_and_notify(cx);
                    },
                ),
            ),
            self.settings_row(
                "settings-access-preview-tunnel",
                "Preview tunnel",
                "Open local previews on paired devices through an authenticated tunnel.",
                settings_ui::switch(
                    "settings-toggle-preview-tunnel",
                    self.access_preferences.preview_tunnel,
                    false,
                    "Preview tunnel",
                    cx,
                    |this, _, cx| {
                        this.access_preferences.preview_tunnel =
                            !this.access_preferences.preview_tunnel;
                        this.sync_relay_to_server(cx);
                        this.persist_and_notify(cx);
                    },
                ),
            ),
            self.stacked_settings_row(
                "settings-access-managed-relay",
                "Managed relay",
                svg()
                    .path(bruhs_ui::icons::SERVER)
                    .size(px(14.))
                    .text_color(theme::rambutan_400())
                    .into_any_element(),
                "Use an HTTPS relay to reach this computer remotely and hold webhooks while it’s offline.".into(),
                relay_controls.into_any_element(),
            ),
            self.settings_row(
                "settings-access-tailscale",
                "Tailscale HTTPS",
                if tailscale_configured {
                    format!("Configured with {tailscale_origin} over loopback proxy.")
                } else {
                    "Use a Tailscale Serve address for phone access."
                        .into()
                },
                tailscale_action.into_any_element(),
            ),
        ]);
        rows
    }

    fn phone_network_fields(&self, cx: &Context<'_, Self>) -> Div {
        let mode = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(note("Transport"))
            .child(
                div()
                    .id("mobile-mode")
                    .role(Role::RadioGroup)
                    .aria_label("Phone network transport")
                    .flex()
                    .gap_0p5()
                    .p_0p5()
                    .rounded(px(8.))
                    .bg(theme::control_surface())
                    .children(
                        [
                            ("mobile-https-proxy", "HTTPS proxy", true),
                            ("mobile-direct-tls", "Direct TLS", false),
                        ]
                        .map(|(id, label, proxy)| {
                            let selected = self.mobile.proxy == proxy;
                            web_button(
                                id,
                                WebButtonVariant::Ghost,
                                WebButtonSize::Small,
                                ButtonState::Enabled,
                            )
                            .role(Role::RadioButton)
                            .aria_label(label)
                            .aria_toggled(selected.into())
                            .flex_1()
                            .when(selected, |button| {
                                button
                                    .bg(theme::longan_700())
                                    .text_color(theme::rambutan_100())
                            })
                            .child(label)
                            .activate(cx, move |this, _, cx| {
                                this.mobile.proxy = proxy;
                                cx.notify();
                            })
                        }),
                    ),
            );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_4()
                    .child(
                        field("Listen address", &self.mobile.bind, false)
                            .w(px(270.))
                            .max_w_full(),
                    )
                    .child(mode.w(px(200.)).max_w_full()),
            )
            .when(self.mobile.proxy, |el| {
                el.child(note("HTTPS proxy mode listens on loopback only."))
            })
            .when(!self.mobile.proxy, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .child(
                            field("Certificate PEM path", &self.mobile.certificate, false)
                                .w(px(270.))
                                .max_w_full(),
                        )
                        .child(
                            field("Private key PEM path", &self.mobile.key, false)
                                .w(px(270.))
                                .max_w_full(),
                        ),
                )
            })
    }

    pub(in crate::views::workspace) fn render_mobile(
        &self,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        let off = matches!(self.mobile.connection, Connection::Off);
        let offering = self.mobile.offer.is_some();
        let panel = div()
            .id("desktop-mobile-access")
            .debug_selector(|| "desktop-mobile-access".into())
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(self.settings_heading("Phone access", ""));
        let mut body = div()
            .px(px(15.))
            .py(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(gpui::white().opacity(0.05))
            .bg(theme::longan_900())
            .flex()
            .flex_col()
            .gap_3();
        if off {
            body = body
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_end()
                        .gap_2()
                        .child(
                            field("HTTPS address", &self.mobile.origin, false)
                                .w(px(360.))
                                .max_w_full(),
                        )
                        .child(
                            web_button(
                                "mobile-start",
                                WebButtonVariant::Primary,
                                WebButtonSize::Default,
                                ButtonState::Enabled,
                            )
                            .debug_selector(|| "mobile-start".into())
                            .child("Start phone access")
                            .activate(cx, |this, _, cx| this.start_mobile(cx)),
                        ),
                )
                .when(self.mobile.error.is_none(), |body| {
                    body.child(note(
                        "Use an HTTPS address your phone trusts, then pair with a QR code.",
                    ))
                })
                .when(!self.settings_visible(), |body| {
                    body.child(self.phone_network_fields(cx))
                });
        } else if let Some(host) = self.mobile.host() {
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .child(div().child("Phone access is on"))
                            .child(note(host.origin().to_string()))
                            .child(note(format!("Listening on {}", host.address()))),
                    )
                    .child(
                        control("mobile-stop", "Stop phone access", false)
                            .debug_selector(|| "mobile-stop".into())
                            .activate(cx, |this, _, cx| this.stop_mobile(cx)),
                    ),
            );
            let mut scopes = div()
                .flex()
                .flex_col()
                .gap_2()
                .border_t_1()
                .border_color(theme::longan_800())
                .pt_3()
                .child(div().child("Pair a device"))
                .child(note("Paired devices can read chats."));
            for (scope, label) in [
                (MobileScope::Prompt, "Send prompts"),
                (MobileScope::Approve, "Approve tools"),
                (MobileScope::Diff, "Review diffs and linked project files"),
                (MobileScope::LinkedDrafts, "Open linked drafts"),
            ] {
                scopes = scopes.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(note(label))
                        .child(settings_ui::switch(
                            format!("mobile-scope-{scope:?}"),
                            self.mobile.scopes.contains(&scope),
                            offering,
                            label,
                            cx,
                            move |this, _, cx| {
                                if this.mobile.offer.is_some() {
                                    return;
                                }
                                if !this.mobile.scopes.remove(&scope) {
                                    this.mobile.scopes.insert(scope);
                                }
                                cx.notify();
                            },
                        )),
                );
            }
            body = body
                .child(scopes)
                .when(self.mobile.scopes.contains(&MobileScope::LinkedDrafts), |body| {
                    body.child(note("Linked draft access can confirm repository clones and pull request checkouts that run saved project setup."))
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id("mobile-pair-lifetime")
                                .relative()
                                .w(px(112.))
                                .max_w_full()
                                .tooltip(|window, cx| {
                                    bruhs_ui::tooltip::Tooltip::new("Device lifetime (1–24 hours)")
                                        .build(window, cx)
                                })
                                .child(
                                    Input::new(&self.mobile.hours)
                                        .aria_label("Device lifetime (1–24 hours)")
                                        .disabled(offering)
                                        .pl(px(30.))
                                        .pr(px(48.)),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left(px(9.))
                                        .flex()
                                        .items_center()
                                        .child(
                                            svg()
                                                .path(bruhs_ui::icons::CLOCK)
                                                .size(px(14.))
                                                .text_color(theme::rambutan_400()),
                                        ),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .right(px(9.))
                                        .flex()
                                        .items_center()
                                        .child(note("hours")),
                                ),
                        )
                        .child(
                            web_button(
                                "mobile-pair",
                                WebButtonVariant::Primary,
                                WebButtonSize::Default,
                                ButtonState::Enabled,
                            )
                            .debug_selector(|| "mobile-pair".into())
                            .child("Show pairing QR")
                            .activate(cx, |this, _, cx| this.offer_mobile(cx)),
                        ),
                );
            if let Some((_, qr)) = &self.mobile.offer {
                let qr = qr.clone();
                let side = (qr.size + 8).to_f32_lossy() * 4.0;
                body=body.child(note("Scan now. This one-use QR expires in five minutes. Tokens expire at the selected lifetime or when the desktop restarts."))
                    .child(canvas(|_,_,_|{},move|bounds,(),window,_|{
                        window.paint_quad(fill(bounds,rgb(0xffffff)));
                        for y in 0..qr.size {for x in 0..qr.size {if qr.modules[y*qr.size+x] {
                            let origin=point(bounds.origin.x+px((x+4).to_f32_lossy()*4.0),bounds.origin.y+px((y+4).to_f32_lossy()*4.0));
                            window.paint_quad(fill(Bounds::new(origin,size(px(4.0),px(4.0))),rgb(0x000000)));
                        }}}
                    }).size(px(side)).flex_none())
                    .child(div().flex().flex_wrap().gap_2()
                        .child(control("mobile-copy","Copy pairing link",false).activate(cx,|this,_,cx|{if let Some((offer,_))=&this.mobile.offer{cx.write_to_clipboard(ClipboardItem::new_string(offer.url.to_string()));}}))
                        .child(control("mobile-close-qr","Close QR",false).activate(cx,|this,_,cx|{this.close_mobile_offer();cx.notify();})));
            }
            match host.authority().devices() {
                Ok(devices) => {
                    body = body.child(note("Paired devices (restart requires pairing again)"));
                    if devices.is_empty() {
                        body = body.child(note("No devices paired."));
                    }
                    for device in devices {
                        let expired =
                            device.expires_at_ms <= bruhs_time::Timestamp::now().as_millis();
                        let last = device
                            .last_seen_ms
                            .and_then(bruhs_time::Timestamp::from_millis)
                            .map_or_else(
                                || "never".into(),
                                |time| time.format("%Y-%m-%d %H:%M UTC").to_string(),
                            );
                        let expiry = bruhs_time::Timestamp::from_millis(device.expires_at_ms)
                            .map_or_else(
                                || "unknown".into(),
                                |time| time.format("%Y-%m-%d %H:%M UTC").to_string(),
                            );
                        let state = if device.revoked {
                            "revoked"
                        } else if expired {
                            "expired"
                        } else {
                            "active"
                        };
                        body = body.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .border_t_1()
                                .border_color(theme::longan_800())
                                .pt_2()
                                .child(note(format!(
                                    "{}, {state}, {:?}",
                                    device.name, device.scopes
                                )))
                                .child(note(format!("Last seen {last}, expires {expiry}")))
                                .child(
                                    control(
                                        SharedString::from(format!("mobile-revoke-{}", device.id)),
                                        "Revoke device",
                                        device.revoked,
                                    )
                                    .activate(cx, move |this, _, cx| {
                                        this.revoke_mobile(device.id, cx)
                                    }),
                                ),
                        );
                    }
                }
                Err(error) => body = body.child(note(error.to_string())),
            }
        } else {
            body = body.child(note(
                if matches!(self.mobile.connection, Connection::Starting(_)) {
                    "Starting phone access…"
                } else {
                    "Stopping phone access…"
                },
            ));
        }
        if let Some(error) = &self.mobile.error {
            body = body.child(note(error.clone()).text_color(theme::lychee_300()));
        }
        panel.child(body)
    }
}
