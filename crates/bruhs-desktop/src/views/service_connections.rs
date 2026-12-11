//! Native account controls, shared by settings and private operation review.
use super::web_button::{web_button, ButtonState, WebButtonSize, WebButtonVariant};
use crate::{
    app_state::{spawn_tokio, DesktopState},
    theme,
};
use bruhs_core::secrets::SecretManager;
use bruhs_models::{connections::*, ids::ThreadId};
use bruhs_ui::press::on_press_view;
use bruhs_ui::zoom::px;
use gpui::{prelude::*, *};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    Idle,
    Loading,
    SignIn(ServiceProvider),
    Disconnect(ServiceProvider),
}

pub(crate) struct ServiceConnections {
    providers: Vec<ServiceProvider>,
    rows: Vec<ServiceConnection>,
    scope: Option<(ThreadId, String)>,
    work: Work,
    error: Option<String>,
    task: Option<Task<()>>,
}

struct LoginGuard {
    manager: SecretManager,
    id: String,
}
impl Drop for LoginGuard {
    fn drop(&mut self) {
        self.manager.connections().cancel(&self.id);
    }
}

/// Start a browser login for `provider` and wait for it: sign in
/// `reconnect`'s account again, or add an account (the provider's chooser,
/// with `hint` filled in). Opens the browser, polls the attempt until it
/// ends, then reads every account again. `done` gets the attempt's message
/// or error (`None` when it worked) and the fresh accounts when they could
/// be read. Dropping the task cancels the login.
pub(crate) fn browser_login<T: 'static>(
    provider: ServiceProvider,
    reconnect: Option<String>,
    hint: Option<String>,
    cx: &mut Context<'_, T>,
    done: impl FnOnce(&mut T, Option<String>, Option<Vec<ServiceConnection>>, &mut Context<'_, T>)
        + 'static,
) -> Task<()> {
    let manager = cx.global::<DesktopState>().app.secrets().clone();
    let operation = spawn_tokio(cx, async move {
        let connections = manager.connections();
        let started = match reconnect {
            Some(id) => connections.reconnect(provider, &id).await,
            None => connections.start(provider).await,
        }?;
        let guard = LoginGuard {
            manager,
            id: started.id.clone(),
        };
        Ok::<_, bruhs_core::connections::ConnectionError>((started, guard))
    });
    cx.spawn(async move |this, cx| {
        let (started, guard) = match operation.await {
            Ok(result) => result,
            Err(error) => {
                let _ = this.update(cx, |this, cx| done(this, Some(error.to_string()), None, cx));
                return;
            }
        };
        let url = match hint.as_deref() {
            Some(hint) => with_login_hint(&started.auth_url, hint),
            None => started.auth_url.clone(),
        };
        if this.update(cx, |_, cx| cx.open_url(&url)).is_err() {
            return;
        }
        let message = loop {
            match guard.manager.connections().attempt(&started.id) {
                Ok(status) if status.state == AttemptState::Pending => {}
                Ok(status) => break status.message,
                Err(error) => break Some(error.to_string()),
            }
            // Same polling cadence as the Calendar connect.
            cx.background_executor()
                .timer(std::time::Duration::from_secs(2))
                .await;
        };
        let manager = guard.manager.connections().clone();
        let Ok(list) = this.update(cx, move |_, cx| {
            spawn_tokio(cx, async move { manager.list().await })
        }) else {
            return;
        };
        let rows = list.await;
        let _ = this.update(cx, |this, cx| done(this, message, rows.ok(), cx));
    })
}

/// `url` with `login_hint` set to `hint`, unless the login already names
/// an account. Google and Microsoft both read it.
fn with_login_hint(url: &str, hint: &str) -> String {
    let Ok(mut parsed) = reqwest::Url::parse(url) else {
        return url.to_owned();
    };
    if hint.trim().is_empty() || parsed.query_pairs().any(|(key, _)| key == "login_hint") {
        return url.to_owned();
    }
    parsed
        .query_pairs_mut()
        .append_pair("login_hint", hint.trim());
    parsed.into()
}

impl ServiceConnections {
    pub fn new(
        provider: Option<ServiceProvider>,
        scope: Option<(ThreadId, String)>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut this = Self {
            // Settings, Vault lists every service but mail, whose accounts
            // live in Settings, Inbox.
            providers: provider.map_or_else(
                || {
                    ServiceProvider::ALL
                        .into_iter()
                        .filter(|provider| !provider.multi_account())
                        .collect()
                },
                |p| vec![p],
            ),
            rows: Vec::new(),
            scope,
            work: Work::Idle,
            error: None,
            task: None,
        };
        this.refresh(cx);
        this
    }

    /// The provider's first connected account, else its first row. Gmail and
    /// Outlook can list several accounts; this view shows one per provider
    /// (Settings, Inbox lists each).
    pub fn current(&self, provider: ServiceProvider) -> Option<&ServiceConnection> {
        let mut rows = self.rows.iter().filter(|row| row.provider == provider);
        let first = rows.clone().next();
        rows.find(|row| row.state == ConnectionState::Connected)
            .or(first)
    }

    pub fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        if self.work != Work::Idle {
            return;
        }
        self.work = Work::Loading;
        let manager = cx
            .global::<DesktopState>()
            .app
            .secrets()
            .connections()
            .clone();
        let operation = spawn_tokio(cx, async move { manager.list().await });
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update(cx, |this, cx| {
                this.work = Work::Idle;
                match result {
                    Ok(rows) => {
                        this.rows = rows;
                        this.error = None;
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn connect(&mut self, provider: ServiceProvider, cx: &mut Context<'_, Self>) {
        if self.work != Work::Idle {
            return;
        }
        self.work = Work::SignIn(provider);
        self.error = None;
        let manager = cx.global::<DesktopState>().app.secrets().clone();
        let scope = self.scope.clone();
        // Reconnect signs in to the shown account again; Connect adds one.
        let current = self.current(provider).and_then(|row| row.id.clone());
        let operation = spawn_tokio(cx, async move {
            let started = if let Some((thread, request)) = scope {
                manager.connect_request(&thread, &request, provider).await
            } else if let Some(id) = current {
                manager
                    .connections()
                    .reconnect(provider, &id)
                    .await
                    .map_err(bruhs_core::secrets::SecretError::from)
            } else {
                manager
                    .connections()
                    .start(provider)
                    .await
                    .map_err(bruhs_core::secrets::SecretError::from)
            }?;
            let guard = LoginGuard {
                manager,
                id: started.id.clone(),
            };
            Ok::<_, bruhs_core::secrets::SecretError>((started, guard))
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let (started, guard) = match operation.await {
                Ok(result) => result,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.work = Work::Idle;
                        this.error = Some(error.to_string());
                        cx.notify();
                    });
                    return;
                }
            };
            if this
                .update(cx, |_, cx| cx.open_url(&started.auth_url))
                .is_err()
            {
                return;
            }
            loop {
                let status = guard.manager.connections().attempt(&started.id);
                match status {
                    Ok(status) if status.state == AttemptState::Pending => {}
                    result => {
                        let _ = this.update(cx, |this, cx| {
                            this.work = Work::Idle;
                            this.error = match result {
                                Ok(status) => status.message,
                                Err(error) => Some(error.to_string()),
                            };
                            let manager = guard.manager.connections().clone();
                            let operation = spawn_tokio(cx, async move { manager.list().await });
                            this.task = Some(cx.spawn(async move |this, cx| {
                                let result = operation.await;
                                let _ = this.update(cx, |this, cx| {
                                    match result {
                                        Ok(rows) => this.rows = rows,
                                        Err(error) => this.error = Some(error.to_string()),
                                    };
                                    cx.notify();
                                });
                            }));
                            cx.notify();
                        });
                        break;
                    }
                }
                // Same polling cadence as the existing Calendar connect UI.
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
            }
        }));
        cx.notify();
    }

    fn disconnect(&mut self, provider: ServiceProvider, cx: &mut Context<'_, Self>) {
        if self.work != Work::Idle {
            return;
        }
        let Some(id) = self.current(provider).and_then(|row| row.id.clone()) else {
            return;
        };
        self.work = Work::Disconnect(provider);
        self.error = None;
        let manager = cx
            .global::<DesktopState>()
            .app
            .secrets()
            .connections()
            .clone();
        let operation = spawn_tokio(cx, async move {
            manager.disconnect(provider, &id).await?;
            manager.list().await
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update(cx, |this, cx| {
                this.work = Work::Idle;
                match result {
                    Ok(rows) => this.rows = rows,
                    Err(error) => this.error = Some(error.to_string()),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn button(
        &self,
        provider: ServiceProvider,
        action: &'static str,
        label: &'static str,
        disabled: bool,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement {
        web_button(
            SharedString::from(format!("service-{}-{action}", provider.id())),
            WebButtonVariant::Outline,
            WebButtonSize::Small,
            ButtonState::disabled_if(disabled),
        )
        .min_h(px(theme::CONTROL_PX))
        .aria_label(format!("{label} {}", provider.name()))
        .when(action == "connect" && self.scope.is_none(), |button| {
            button.tooltip(move |window, cx| {
                bruhs_ui::tooltip::Tooltip::new(provider.access_summary()).build(window, cx)
            })
        })
        .child(label)
        .map(|el| {
            on_press_view(el, cx, move |this, _, cx| match action {
                "connect" => this.connect(provider, cx),
                "disconnect" => this.disconnect(provider, cx),
                "cancel" => {
                    this.cancel(cx);
                }
                _ => this.refresh(cx),
            })
        })
    }

    fn cancel(&mut self, cx: &mut Context<'_, Self>) {
        if matches!(self.work, Work::SignIn(_)) {
            self.task = None;
            self.work = Work::Idle;
            self.error = None;
            cx.notify();
        }
    }
}

impl Render for ServiceConnections {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let compact = self.scope.is_none();
        let rows: Vec<_> = self
            .providers
            .iter()
            .map(|provider| {
                let provider = *provider;
                let row = self.current(provider);
                let configured = row.is_some_and(|r| r.configured);
                let connected = row.is_some_and(|r| r.id.is_some());
                let status = if self.work == Work::Disconnect(provider) {
                    "Disconnecting…"
                } else if self.work == Work::SignIn(provider) {
                    "Waiting for browser login…"
                } else {
                    match row {
                        Some(row) if !row.configured => {
                            "This service is not set up on this device."
                        }
                        Some(row) => match row.state {
                            ConnectionState::Connected => "Connected",
                            ConnectionState::Disconnected => "Not connected",
                            ConnectionState::NeedsSignIn => "Needs login",
                            ConnectionState::Unavailable => "Keychain needs attention",
                        },
                        None => "Loading account…",
                    }
                };
                let details = div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().font_weight(FontWeight::MEDIUM).child(provider.name()))
                    .when(!compact, |el| {
                        el.child(
                            div()
                                .text_color(theme::rambutan_400())
                                .child(format!("Requested access: {}", provider.access_summary())),
                        )
                    })
                    .when_some(
                        row.and_then(|r| r.account.clone())
                            .or_else(|| (!compact).then(|| "No account connected".into())),
                        |el, account| {
                            el.child(div().text_color(theme::rambutan_400()).child(account))
                        },
                    )
                    .child(
                        div()
                            .id("service-account-status")
                            .role(Role::Status)
                            .text_color(theme::rambutan_400())
                            .child(if compact && row.is_some_and(|r| !r.configured) {
                                "Unavailable on this device"
                            } else {
                                status
                            }),
                    )
                    .when_some(
                        row.filter(|r| !compact && !r.scopes.is_empty())
                            .map(|r| r.scopes.join(", ")),
                        |element, scopes| {
                            element.child(
                                div()
                                    .text_color(theme::rambutan_400())
                                    .child(format!("Permissions: {scopes}")),
                            )
                        },
                    );
                let actions = div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.button(
                        provider,
                        "connect",
                        if connected { "Reconnect" } else { "Connect" },
                        self.work != Work::Idle || !configured,
                        cx,
                    ))
                    .when(self.work == Work::SignIn(provider), |row| {
                        row.child(self.button(provider, "cancel", "Cancel", false, cx))
                    })
                    .when(connected, |row| {
                        row.child(self.button(
                            provider,
                            "disconnect",
                            "Disconnect",
                            self.work != Work::Idle,
                            cx,
                        ))
                    })
                    .when(!compact, |row| {
                        row.child(self.button(
                            provider,
                            "refresh",
                            "Refresh",
                            self.work != Work::Idle,
                            cx,
                        ))
                    });
                div()
                    .id(SharedString::from(format!("service-{}", provider.id())))
                    .py_2()
                    .border_b_1()
                    .border_color(theme::longan_800())
                    .flex()
                    .gap_2()
                    .when(compact, |el| el.flex_wrap().items_center())
                    .when(!compact, |el| el.flex_col())
                    .child(details)
                    .when(!compact || configured || connected, |el| el.child(actions))
            })
            .collect();
        div()
            .id("service-connections")
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_size(px(12.0))
            .text_color(theme::rambutan_200())
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| {
                el.child(
                    div().flex().justify_end().child(on_press_view(
                        web_button(
                            "service-refresh",
                            WebButtonVariant::Outline,
                            WebButtonSize::Small,
                            ButtonState::disabled_if(self.work != Work::Idle),
                        )
                        .aria_label("Refresh connected accounts")
                        .child("Refresh"),
                        cx,
                        |this, _, cx| this.refresh(cx),
                    )),
                )
            })
            .when(!compact, |el| {
                el.child(div().font_weight(FontWeight::MEDIUM).child("Connected accounts"))
                    .child("Connect in your browser to reuse an existing login. Your provider may still require consent or MFA. Each agent operation needs approval.")
            })
            .children(rows)
            .when_some(self.error.clone(), |element, error| {
                element.child(div().id("service-connection-error").role(Role::Alert)
                    .text_color(theme::lychee_300()).child(error))
            })
            .when(!compact || self.rows.iter().any(|row| row.id.is_some()), |el| {
                el.child(div().text_color(theme::rambutan_400()).child(
                    if compact {
                        "Disconnect only removes access from Bruhs. Manage service permissions with the provider."
                    } else {
                        "Disconnect removes this local connection. It keeps your browser signed in and does not revoke access at the service."
                    }
                ))
            })
    }
}
