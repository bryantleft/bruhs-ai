//! Device and hub account usage in the Usage dashboard.
use super::provider_editor::editor_button;
use super::*;
use bruhs_core::{
    agent_extensions::{directory, usage_revision_at},
    secret_sources::{validate_reference, SecretReference},
    usage_hubs::{self as api, AccountUsage, Hub, ManagementKey},
};
use std::time::{Duration, Instant};

const JOURNAL_CHECK_INTERVAL: Duration = Duration::from_millis(350);
const HISTORY_RECONCILE_INTERVAL: Duration = Duration::from_secs(30);

fn hub_pill(text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .px(px(6.))
        .py(px(1.5))
        .rounded(px(4.))
        .bg(theme::longan_800())
        .text_size(px(11.))
        .line_height(px(14.))
        .text_color(theme::rambutan_300())
        .child(text.into())
}

fn hub_info_pill(text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .px(px(6.))
        .py(px(1.5))
        .rounded(px(4.))
        .bg(theme::blueberry_500().opacity(0.14))
        .text_size(px(11.))
        .line_height(px(14.))
        .text_color(theme::blueberry_300())
        .child(text.into())
}

struct AddForm {
    url: Entity<InputState>,
    key: Entity<InputState>,
    label: Entity<InputState>,
    reference: Entity<InputState>,
    source: Option<String>,
    _events: Vec<Subscription>,
}
#[derive(Clone)]
struct CreditChoice {
    hub: Hub,
    account: String,
    label: String,
    credit: api::ResetCredit,
}
enum CreditResult {
    Pending,
    Finished(String),
    Retry(String),
}
struct CreditAction {
    choice: CreditChoice,
    result: CreditResult,
}
enum Dialog {
    Add(AddForm),
    Remove(Hub),
    Redeem(CreditChoice),
}
type LinkedUsageReport = (String, Option<Result<Vec<AccountUsage>, String>>);

pub(super) struct UsageHubs {
    dashboard: Option<Entity<crate::views::usage::UsageWindow>>,
    dashboard_subscriptions: Option<[Subscription; 3]>,
    managing_sources: bool,
    pub(super) source_dropdown: Option<SharedString>,
    dashboard_watch: Option<Task<()>>,
    dashboard_trigger: Option<FocusHandle>,
    pub(super) dashboard_footer_focus: FocusHandle,
    dashboard_settings_scroll: Point<Pixels>,
    rows: Vec<Hub>,
    device_accounts: Vec<AccountUsage>,
    linked: Vec<LinkedUsageReport>,
    linked_revision: u64,
    reports: BTreeMap<String, Result<Vec<AccountUsage>, String>>,
    generation: u64,
    loading: bool,
    pending: usize,
    loaded: bool,
    busy: bool,
    error: Option<String>,
    dialog: Option<Dialog>,
    credit_action: Option<CreditAction>,
    start: FocusHandle,
    end: FocusHandle,
    add: FocusHandle,
    cancel: FocusHandle,
    trigger: Option<FocusHandle>,
}
impl UsageHubs {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            dashboard: None,
            dashboard_subscriptions: None,
            managing_sources: false,
            source_dropdown: None,
            dashboard_watch: None,
            dashboard_trigger: None,
            dashboard_footer_focus: cx.focus_handle().tab_stop(true),
            dashboard_settings_scroll: Point::default(),
            rows: vec![],
            device_accounts: vec![],
            linked: Vec::new(),
            linked_revision: 0,
            reports: Default::default(),
            generation: 0,
            loading: false,
            pending: 0,
            loaded: false,
            busy: false,
            error: None,
            dialog: None,
            credit_action: None,
            start: cx.focus_handle(),
            end: cx.focus_handle(),
            add: cx.focus_handle().tab_stop(true),
            cancel: cx.focus_handle().tab_stop(true),
            trigger: None,
        }
    }
    fn account_groups(&self, linked_revision: u64) -> Vec<api::AccountGroup<'_>> {
        let mut readings = self
            .device_accounts
            .iter()
            .map(|account| api::Reading {
                origin: api::Origin::Device,
                account,
            })
            .collect::<Vec<_>>();
        for hub in &self.rows {
            if let Some(Ok(accounts)) = self.reports.get(&hub.url) {
                readings.extend(accounts.iter().map(|account| api::Reading {
                    origin: api::Origin::Hub(hub),
                    account,
                }));
            }
        }
        if linked_revision == self.linked_revision {
            for (name, result) in &self.linked {
                if let Some(Ok(accounts)) = result {
                    readings.extend(accounts.iter().map(|account| api::Reading {
                        origin: api::Origin::Environment(name),
                        account,
                    }));
                }
            }
        }
        api::group_accounts(readings)
    }

    pub(super) fn bounds(&self) -> Option<(FocusHandle, FocusHandle)> {
        self.dialog
            .as_ref()
            .map(|_| (self.start.clone(), self.end.clone()))
    }
    pub(super) fn close(&mut self) {
        self.dialog = None;
        self.source_dropdown = None;
        self.trigger = None;
    }
}
impl Workspace {
    pub(super) fn apply_usage_shortcut(
        &mut self,
        shortcut: crate::views::usage::UsageShortcut,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        !self.usage_hubs.managing_sources
            && self.usage_hubs.dashboard.as_ref().is_some_and(|dashboard| {
                dashboard.update(cx, |dashboard, cx| dashboard.apply_shortcut(shortcut, cx))
            })
    }

    pub(super) fn open_usage_dashboard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if matches!(self.overlay, Some(Overlay::Usage { .. })) {
            return;
        }
        self.usage_hubs.managing_sources = false;
        let from_settings = self.settings_visible();
        self.usage_hubs.dashboard_trigger = window.focused(cx);
        self.usage_hubs.dashboard_settings_scroll = self.modal_scroll.offset();
        self.open_overlay(Overlay::Usage { from_settings });
        if let Some(dashboard) = &self.usage_hubs.dashboard {
            dashboard.update(cx, |view, cx| view.reopen(cx));
        } else {
            let dashboard = cx.new(crate::views::usage::UsageWindow::new);
            let close = cx.subscribe_in(
                &dashboard,
                window,
                |this, _, _: &crate::views::usage::CloseUsage, window, cx| {
                    this.close_usage_dashboard(window, cx);
                },
            );
            let redraw = cx.observe_in(&dashboard, window, |this, _, window, cx| {
                if this.usage_dashboard_open() {
                    cx.notify();
                    window.on_next_frame(|window, _| window.refresh());
                }
            });
            let sources = cx.subscribe_in(
                &dashboard,
                window,
                |this, _, _: &crate::views::usage::ManageSources, w, cx| {
                    this.usage_hubs.managing_sources = true;
                    this.load_usage_hubs(cx);
                    let focus = this.usage_hubs.add.clone();
                    cx.defer_in(w, move |_, w, cx| focus.focus(w, cx));
                    cx.notify();
                },
            );
            self.usage_hubs.dashboard_subscriptions = Some([close, redraw, sources]);
            self.usage_hubs.dashboard = Some(dashboard);
        }
        let root = directory().ok();
        self.usage_hubs.dashboard_watch = Some(cx.spawn_in(window, async move |workspace, cx| {
            let mut previous = None;
            let mut reconcile_at = Instant::now() + HISTORY_RECONCILE_INTERVAL;
            loop {
                let path = root.clone();
                let revision = cx
                    .background_executor()
                    .spawn(async move { usage_revision_at(path.as_deref()?).ok() })
                    .await;
                let changed = revision.is_some() && revision != previous;
                if revision.is_some() {
                    previous = revision;
                }
                let now = Instant::now();
                let reconcile = now >= reconcile_at;
                if reconcile {
                    reconcile_at = now + HISTORY_RECONCILE_INTERVAL;
                }
                let keep_watching = workspace.update_in(cx, |workspace, _, cx| {
                    if !workspace.usage_dashboard_open() {
                        return false;
                    }
                    if let Some(dashboard) = &workspace.usage_hubs.dashboard {
                        dashboard.update(cx, |usage, cx| {
                            if changed {
                                tracing::debug!("Saved local usage changed");
                                usage.usage_history_changed(cx);
                            }
                            if reconcile {
                                usage.reconcile_visible_history(cx);
                            }
                        });
                    }
                    true
                });
                if !keep_watching.unwrap_or(false) {
                    break;
                }
                cx.background_executor().timer(JOURNAL_CHECK_INTERVAL).await;
            }
        }));
        self.focus_modal_dialog(window, cx);
        cx.notify();
    }

    fn usage_dashboard_open(&self) -> bool {
        match &self.overlay {
            Some(Overlay::Usage { .. }) => true,
            Some(Overlay::RestartConfirm { previous }) => {
                matches!(previous.as_deref(), Some(Overlay::Usage { .. }))
            }
            _ => false,
        }
    }

    pub(super) fn reconcile_usage_on_focus(&mut self, cx: &mut Context<'_, Self>) {
        if self.usage_dashboard_open() {
            if let Some(dashboard) = &self.usage_hubs.dashboard {
                dashboard.update(cx, |usage, cx| usage.reconcile_visible_history(cx));
            }
        }
    }

    pub(super) fn open_environment_usage(
        &mut self,
        environment: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_usage_dashboard(window, cx);
        if let Some(dashboard) = &self.usage_hubs.dashboard {
            dashboard.update(cx, |dashboard, cx| {
                dashboard.select_environment(environment, cx)
            });
        }
    }

    fn close_usage_dashboard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(Overlay::Usage { from_settings }) = self.overlay else {
            return;
        };
        if self
            .usage_hubs
            .dashboard
            .as_ref()
            .is_some_and(|view| !view.read(cx).can_close())
        {
            return;
        }
        if from_settings {
            self.modal_scroll
                .set_offset(self.usage_hubs.dashboard_settings_scroll);
        }
        self.usage_hubs.dashboard_watch = None;
        self.overlay = from_settings.then_some(Overlay::Settings {
            open_dropdown: None,
        });
        let target = self.usage_hubs.dashboard_trigger.take().unwrap_or_else(|| {
            if from_settings {
                self.modal_start_focus_handle.clone()
            } else {
                self.workspace_focus_handle.clone()
            }
        });
        cx.defer_in(window, move |_, window, cx| target.focus(window, cx));
        cx.notify();
    }

    pub(super) fn escape_usage(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        if self.top_layer.is_some() || !matches!(self.overlay, Some(Overlay::Usage { .. })) {
            return false;
        }
        if self.usage_hubs.dialog.is_some() {
            self.dismiss_hub(window, cx);
            return true;
        }
        if self.usage_hubs.managing_sources {
            self.return_to_usage(window, cx);
            return true;
        }
        if let Some(dashboard) = &self.usage_hubs.dashboard {
            dashboard.update(cx, |view, cx| view.escape(window, cx));
        }
        true
    }

    fn return_to_usage(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.usage_hubs.managing_sources = false;
        if let Some(dashboard) = &self.usage_hubs.dashboard {
            dashboard.update(cx, |view, cx| view.reopen(cx));
        }
        self.focus_modal_dialog(window, cx);
        cx.notify();
    }

    pub(super) fn render_usage_overlay(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let viewport = window.viewport_size();
        bruhs_ui::dialog::dialog_backdrop("usage-overlay")
            .on_click(cx.listener(|this, _, window, cx| this.close_usage_dashboard(window, cx)))
            .child(
                bruhs_ui::dialog::dialog_card(
                    "usage-dialog",
                    "Usage",
                    Role::Dialog,
                    &self.blur_scrim,
                    cx,
                )
                .debug_selector(|| "desktop-usage-dialog".into())
                .bg(theme::glass_surface(theme::longan_950()))
                .track_focus(&self.modal_start_focus_handle)
                .w(viewport.width - px(40.))
                .max_w(px(1280.))
                .h((viewport.height * 0.9).min(px(960.)))
                .on_key_down(cx.listener(|this, event, window, cx| {
                    this.trap_modal_tab_focus(event, window, cx)
                }))
                .on_click(|_, _, cx| cx.stop_propagation())
                .when(self.usage_hubs.managing_sources, |panel| {
                    panel.child(
                        div()
                            .id("usage-sources-panel")
                            .size_full()
                            .overflow_y_scroll()
                            .p_4()
                            .child(self.usage_hubs_card(cx)),
                    )
                })
                .when(!self.usage_hubs.managing_sources, |panel| {
                    panel.children(self.usage_hubs.dashboard.clone())
                })
                .child(self.render_modal_focus_sentinel()),
            )
            .children(self.render_hub_dialog(window, cx))
            .into_any_element()
    }

    fn load_usage_hubs(&mut self, cx: &mut Context<'_, Self>) {
        if self.usage_hubs.busy || self.usage_hubs.loading || self.usage_hubs.pending != 0 {
            return;
        }
        if cfg!(test) {
            // Tests use an empty usage catalog without probing this device or its hubs.
            self.usage_hubs.loaded = true;
            return;
        }
        self.usage_hubs.loading = true;
        let generation = self.usage_hubs.generation;
        let task = cx.background_spawn(async { api::list() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |ws, cx| {
                if ws.usage_hubs.generation != generation {
                    return;
                }
                ws.usage_hubs.loading = false;
                match result {
                    Ok(rows) => {
                        ws.usage_hubs.error = None;
                        ws.probe_usage_hubs(rows, cx);
                    }
                    Err(e) => ws.usage_hubs.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn probe_usage_hubs(&mut self, rows: Vec<Hub>, cx: &mut Context<'_, Self>) {
        self.usage_hubs.generation += 1;
        self.usage_hubs.loaded = true;
        let generation = self.usage_hubs.generation;
        self.usage_hubs.reports.retain(|url, _| {
            rows.iter()
                .any(|new| &new.url == url && self.usage_hubs.rows.contains(new))
        });
        self.usage_hubs.rows = rows.clone();
        self.usage_hubs.pending = rows.len();
        let Some(runtime) = cx
            .try_global::<DesktopState>()
            .map(|state| state.runtime.clone())
        else {
            self.usage_hubs.pending = 0;
            self.usage_hubs.error = Some("The desktop usage service is unavailable.".into());
            return;
        };
        {
            self.usage_hubs.pending += 1;
            let probe = runtime.spawn(api::device_accounts());
            cx.spawn(async move |this, cx| {
                let accounts = probe.await.unwrap_or_default();
                let _ = this.update(cx, |ws, cx| {
                    if ws.usage_hubs.generation == generation {
                        ws.usage_hubs.pending -= 1;
                        ws.usage_hubs.device_accounts = accounts;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.usage_hubs.linked.clear();
        self.usage_hubs.linked_revision = self.linked_projects.usage_revision();
        for (name, read) in self.linked_projects.usage_readers() {
            let index = self.usage_hubs.linked.len();
            self.usage_hubs.linked.push((name, None));
            self.usage_hubs.pending += 1;
            let task = runtime.spawn(read);
            cx.spawn(async move |this, cx| {
                let result = task
                    .await
                    .unwrap_or_else(|_| Err("The usage check was interrupted.".into()));
                let _ = this.update(cx, |ws, cx| {
                    if ws.usage_hubs.generation == generation {
                        ws.usage_hubs.pending -= 1;
                        ws.usage_hubs.linked[index].1 = Some(result);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        for hub in rows {
            let id = hub.url.clone();
            let task =
                runtime.spawn(async move { api::report(&hub).await.map_err(|e| e.to_string()) });
            cx.spawn(async move |this, cx| {
                let result = task
                    .await
                    .unwrap_or_else(|_| Err("The hub usage check was interrupted.".into()));
                let _ = this.update(cx, |ws, cx| {
                    if ws.usage_hubs.generation == generation {
                        ws.usage_hubs.pending -= 1;
                        ws.usage_hubs.reports.insert(id, result);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn open_hub(&mut self, previous: Option<Hub>, w: &mut Window, cx: &mut Context<'_, Self>) {
        if self.usage_hubs.busy {
            return;
        }
        self.usage_hubs.trigger = w.focused(cx);
        self.usage_hubs.error = None;
        self.usage_hubs.dialog = Some(match previous {
            Some(hub) => {
                self.usage_hubs.cancel.focus(w, cx);
                Dialog::Remove(hub)
            }
            None => {
                let sources = self.vault_settings.read(cx).secret_sources();
                sources.update(cx, |view, cx| view.reload(cx));
                let mut field = |placeholder: &'static str, masked| {
                    cx.new(|cx| {
                        InputState::new(w, cx)
                            .placeholder(placeholder)
                            .masked(masked)
                    })
                };
                let url = field("https://hub.example.ts.net:8318", false);
                let key = field("Not set", true);
                let label = field("Defaults to the hub’s host name", false);
                let reference = field("op://vault/item/field", false);
                let events = [&url, &key, &reference]
                    .into_iter()
                    .map(|i| {
                        cx.subscribe(i, |ws, _, e: &InputEvent, cx| {
                            if matches!(e, InputEvent::Change) {
                                ws.usage_hubs.error = None;
                                cx.notify();
                            }
                        })
                    })
                    .collect();
                url.update(cx, |i, cx| i.focus(w, cx));
                Dialog::Add(AddForm {
                    url,
                    key,
                    label,
                    reference,
                    source: None,
                    _events: events,
                })
            }
        });
        cx.notify();
    }
    pub(super) fn select_hub_key_source(&mut self, value: &str) {
        if let Some(Dialog::Add(form)) = &mut self.usage_hubs.dialog {
            form.source = value.strip_prefix("source:").map(str::to_owned);
        }
    }
    fn dismiss_hub(&mut self, w: &mut Window, cx: &mut Context<'_, Self>) {
        if self.usage_hubs.busy {
            return;
        }
        if self.settings_open_dropdown().is_some() {
            self.set_settings_open_dropdown(None);
        } else {
            self.usage_hubs.dialog = None;
            self.usage_hubs.error = None;
            self.usage_hubs
                .trigger
                .take()
                .unwrap_or_else(|| self.usage_hubs.add.clone())
                .focus(w, cx);
        }
        cx.notify();
    }
    fn can_add_hub(&self, f: &AddForm, cx: &App) -> bool {
        api::normalize_url(&f.url.read(cx).value()).is_ok()
            && match &f.source {
                Some(id) => {
                    self.vault_settings
                        .read(cx)
                        .secret_sources()
                        .read(cx)
                        .sources()
                        .contains_key(id)
                        && validate_reference(f.reference.read(cx).value().trim()).is_ok()
                }
                None => !f.key.read(cx).value().trim().is_empty(),
            }
    }
    fn confirm_credit(&mut self, choice: CreditChoice, w: &mut Window, cx: &mut Context<'_, Self>) {
        if self.usage_hubs.busy {
            return;
        }
        self.usage_hubs.error = None;
        self.usage_hubs.trigger = w.focused(cx);
        self.set_settings_open_dropdown(None);
        self.usage_hubs.dialog = Some(Dialog::Redeem(choice));
        self.usage_hubs.cancel.focus(w, cx);
        cx.notify();
    }

    fn use_credit(&mut self, choice: CreditChoice, w: &mut Window, cx: &mut Context<'_, Self>) {
        self.dismiss_hub(w, cx);
        self.usage_hubs.busy = true;
        self.usage_hubs.credit_action = Some(CreditAction {
            choice: choice.clone(),
            result: CreditResult::Pending,
        });
        let job = crate::app_state::spawn_tokio(cx, async move {
            api::redeem(&choice.hub, &choice.credit).await
        });
        cx.spawn(async move |ws, cx| {
            let result = job.await;
            let _ = ws.update(cx, |ws, cx| {
                ws.usage_hubs.busy = false;
                let Some(action) = ws.usage_hubs.credit_action.as_mut() else {
                    return;
                };
                action.result = match result {
                    Ok(outcome) => {
                        let mut message = outcome.message.to_owned();
                        if outcome.cooldown_warning {
                            message.push_str(" The hub cooldown could not be cleared. Routing may resume when it expires.");
                        }
                        CreditResult::Finished(message)
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => {
                        CreditResult::Finished(e.to_string())
                    }
                    Err(e) => CreditResult::Retry(e.to_string()),
                };
                // A poll that began before redemption may still be in flight.
                ws.usage_hubs.generation += 1;
                ws.usage_hubs.loading = false;
                ws.usage_hubs.pending = 0;
                ws.load_usage_hubs(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn credit_controls(
        &self,
        hub: &Hub,
        id: &str,
        label: &str,
        bank: Option<&api::ResetCredits>,
        action: Option<&CreditAction>,
        cx: &Context<'_, Self>,
    ) -> Div {
        let mut controls = div().flex().flex_col().gap_1();
        let mut retry = None;
        if let Some(action) = action {
            let message = match &action.result {
                CreditResult::Pending => "Using reset credit…",
                CreditResult::Finished(s) => s,
                CreditResult::Retry(s) => {
                    retry = Some(action.choice.clone());
                    s
                }
            };
            controls = controls.child(
                div()
                    .id("credit-status")
                    .role(Role::Status)
                    .child(message.to_owned()),
            );
        }
        let mut line = div()
            .flex()
            .items_center()
            .flex_wrap()
            .justify_between()
            .gap_2();
        let mut choice = None;
        if let Some(bank) = bank {
            let summary = match bank.count {
                0 => "No reset credits banked".into(),
                1 => "1 reset credit banked".into(),
                n => format!("{n} reset credits banked"),
            };
            let mut expiry_badge = None;
            if let Some(credit) = &bank.next {
                let remaining = credit
                    .expires_at
                    .duration_since(bruhs_time::Timestamp::now());
                if remaining > bruhs_time::Span::ZERO {
                    let time = super::thread_details::usage::countdown(remaining.num_seconds());
                    expiry_badge = Some(format!("Next expires in {time}"));
                    choice = Some(CreditChoice {
                        hub: hub.clone(),
                        account: id.to_owned(),
                        label: label.to_owned(),
                        credit: credit.clone(),
                    });
                }
            }
            line = line
                .child(hub_pill(summary))
                .when_some(expiry_badge, |el, badge| el.child(hub_pill(badge)));
        }
        let label = if retry.is_some() {
            "Retry reset"
        } else {
            "Use reset"
        };
        if let Some(choice) = retry.or(choice) {
            line = line.child(editor_button(
                format!("usage-credit-{}-{}", choice.hub.url, choice.account),
                label,
                WebButtonVariant::Outline,
                self.usage_hubs.busy,
                cx,
                move |ws, w, cx| ws.confirm_credit(choice.clone(), w, cx),
            ));
        }
        controls.child(line)
    }

    fn submit_hub(&mut self, w: &mut Window, cx: &mut Context<'_, Self>) {
        if self.usage_hubs.busy {
            return;
        }
        let task = match &self.usage_hubs.dialog {
            Some(Dialog::Add(f)) if self.can_add_hub(f, cx) => {
                let url = f.url.read(cx).value().trim().to_owned();
                let label = f.label.read(cx).value().to_string();
                let previous = api::normalize_url(&url)
                    .ok()
                    .and_then(|url| {
                        self.usage_hubs
                            .rows
                            .iter()
                            .find(|row| row.url == url.as_str())
                    })
                    .cloned();
                let key = match &f.source {
                    Some(source) => ManagementKey::Reference(SecretReference {
                        source: source.clone(),
                        reference: f.reference.read(cx).value().trim().into(),
                    }),
                    None => ManagementKey::Device(f.key.read(cx).value().trim().to_owned().into()),
                };
                cx.background_spawn(async move { api::save(&url, &label, key, previous.as_ref()) })
            }
            Some(Dialog::Redeem(choice)) => {
                self.use_credit(choice.clone(), w, cx);
                return;
            }
            Some(Dialog::Remove(hub)) => {
                let hub = hub.clone();
                cx.background_spawn(async move { api::remove(&hub) })
            }
            _ => return,
        };
        self.usage_hubs.busy = true;
        self.usage_hubs.generation += 1;
        self.usage_hubs.loading = false;
        self.usage_hubs.pending = 0;
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |ws, w, cx| {
                ws.usage_hubs.busy = false;
                match result {
                    Ok(rows) => {
                        let displayed = ws.usage_hubs.dialog.is_some() && ws.usage_dashboard_open();
                        ws.usage_hubs.close();
                        ws.usage_hubs.error = None;
                        if displayed {
                            ws.usage_hubs.add.focus(w, cx);
                        }
                        ws.probe_usage_hubs(rows, cx);
                    }
                    Err(e) => ws.usage_hubs.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn pooled_usage_row(
        &self,
        index: usize,
        group: &api::AccountGroup<'_>,
        action: Option<&CreditAction>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let sample = group.quota.account;
        let label = &group.readings[0].account.label;
        let mut header = div().flex().flex_wrap().items_center().gap_1p5();
        if label != sample.provider {
            header = header.child(hub_info_pill(sample.provider.to_owned()));
        }
        header = header.child(
            div()
                .text_sm()
                .text_color(theme::rambutan_100())
                .child(label.clone()),
        );
        if group.show_workspace {
            header = header.child(hub_pill(
                group
                    .workspace
                    .unwrap_or("Unspecified workspace")
                    .to_owned(),
            ));
        }
        let mut sources = Vec::new();
        for reading in &group.readings {
            let label = reading.origin.label();
            if !sources.contains(&label) {
                sources.push(label);
            }
        }
        let mut row = div()
            .id(("usage-account", index))
            .flex()
            .flex_col()
            .gap_1p5()
            .px_4()
            .py_2()
            .text_xs()
            .text_color(theme::rambutan_400())
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .children(sources.into_iter().map(hub_pill)),
            );
        row = match &sample.windows {
            Err(e) => row.child(e.to_string()),
            Ok(w) if w.is_empty() => row.child("No quota windows reported."),
            Ok(windows) => row.children(windows.iter().map(|w| {
                super::thread_details::usage::window_row(w, bruhs_time::Timestamp::now().as_secs())
            })),
        };
        if sample.windows.as_ref().is_ok_and(|w| !w.is_empty()) {
            for reading in &group.readings {
                match &reading.account.windows {
                    Err(e) => {
                        row = row.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child(hub_pill(reading.origin.label()))
                                .child(e.to_string()),
                        )
                    }
                    Ok(w) if matches!(reading.origin, api::Origin::Device) && w.is_empty() => {
                        row = row.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child(hub_pill(reading.origin.label()))
                                .child("No limits reported."),
                        )
                    }
                    _ => {}
                }
            }
        }
        if let Some(api::Reading {
            origin: api::Origin::Hub(hub),
            account,
        }) = group.credits
        {
            row = row.child(self.credit_controls(
                hub,
                &account.id,
                &account.label,
                account.credits.as_ref(),
                action,
                cx,
            ));
        } else if let Some(a) = action {
            row = row.child(self.credit_controls(
                &a.choice.hub,
                &a.choice.account,
                &a.choice.label,
                None,
                Some(a),
                cx,
            ));
        }
        row.into_any_element()
    }

    fn usage_hubs_card(&self, cx: &Context<'_, Self>) -> AnyElement {
        let state = &self.usage_hubs;
        let mut rows = Vec::new();
        let revision = self.linked_projects.usage_revision();
        let linked = if state.linked_revision == revision {
            state.linked.as_slice()
        } else {
            &[]
        };
        if linked.is_empty() && state.rows.is_empty() && state.device_accounts.is_empty() {
            rows.push(
                div()
                    .px_4()
                    .py_3()
                    .text_sm()
                    .text_color(theme::rambutan_400())
                    .child(if state.error.is_some() {
                        "Account usage unavailable."
                    } else if state.loading || state.pending != 0 || !state.loaded {
                        "Checking account usage…"
                    } else {
                        "No subscription limits reported."
                    })
                    .into_any_element(),
            );
        }
        for hub in &state.rows {
            let target = hub.clone();
            let remove = editor_button(
                format!("usage-hub-remove-{}", hub.url),
                "Remove",
                WebButtonVariant::Outline,
                state.busy,
                cx,
                move |ws, w, cx| ws.open_hub(Some(target.clone()), w, cx),
            );
            rows.push(self.settings_row(
                format!("usage-hub-{}", hub.url),
                hub.label.clone(),
                format!("CLI Proxy ({})", hub.url),
                remove,
            ));
            let status = match state.reports.get(&hub.url) {
                None => Some("Checking account usage…".into()),
                Some(Err(e)) => Some(e.clone()),
                Some(Ok(accounts)) if accounts.is_empty() => {
                    Some("No enabled accounts report usage.".into())
                }
                Some(Ok(_)) => None,
            };
            if let Some(status) = status {
                rows.push(
                    div()
                        .px_4()
                        .py_2()
                        .text_xs()
                        .text_color(theme::rambutan_400())
                        .child(status)
                        .into_any_element(),
                );
            }
        }
        for (name, result) in linked {
            let status = match result {
                None => "Checking usage limits…",
                Some(Err(error)) => error,
                Some(Ok(accounts)) if accounts.is_empty() => "No accounts reported.",
                Some(Ok(_)) => "Linked environment",
            };
            rows.push(
                div()
                    .px_4()
                    .py_2()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(theme::rambutan_400())
                    .child(hub_pill(name.clone()))
                    .child(status.to_owned())
                    .into_any_element(),
            );
        }
        let mut outstanding = state
            .credit_action
            .as_ref()
            .filter(|a| state.rows.contains(&a.choice.hub));
        for (index, group) in state.account_groups(revision).into_iter().enumerate() {
            let action = outstanding.take_if(|a| {
                group.readings.iter().any(|r| {
                    matches!(r.origin,api::Origin::Hub(h) if h==&a.choice.hub)
                        && r.account.id == a.choice.account
                })
            });
            rows.push(self.pooled_usage_row(index, &group, action, cx));
        }
        if let Some(action) = outstanding {
            rows.push(
                div()
                    .px_4()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .child(hub_pill(action.choice.hub.label.clone()))
                            .child(div().text_sm().child(action.choice.label.clone())),
                    )
                    .child(self.credit_controls(
                        &action.choice.hub,
                        &action.choice.account,
                        &action.choice.label,
                        None,
                        Some(action),
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        if state.dialog.is_none() {
            if let Some(e) = &state.error {
                rows.push(
                    div()
                        .px_4()
                        .py_2()
                        .text_sm()
                        .text_color(theme::lychee_400())
                        .child(e.clone())
                        .into_any_element(),
                );
            }
        }
        let add = web_button(
            "usage-hub-add",
            WebButtonVariant::Outline,
            WebButtonSize::Small,
            ButtonState::disabled_if(state.busy),
        )
        .track_focus(&state.add)
        .aria_label("Add hub")
        .child("Add hub");
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(editor_button(
                "usage-hub-view",
                "Back to usage",
                WebButtonVariant::Ghost,
                false,
                cx,
                Self::return_to_usage,
            ))
            .child(editor_button(
                "usage-hub-refresh",
                "Refresh",
                WebButtonVariant::Ghost,
                state.busy || state.loading || state.pending != 0,
                cx,
                |ws, _, cx| ws.load_usage_hubs(cx),
            ))
            .child(on_press_view(add, cx, |ws, w, cx| ws.open_hub(None, w, cx)));
        let header = self.settings_row(
            "settings-row-usage-providers",
            "Usage sources",
            "",
            actions.into_any_element(),
        );
        self.settings_card_with_heading(header, rows)
    }
    fn render_hub_dialog(
        &self,
        w: &Window,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let state = &self.usage_hubs;
        let dialog = state.dialog.as_ref()?;
        let confirming_credit = matches!(dialog, Dialog::Redeem(_));
        let mut body = div()
            .id("hub-fields")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .px_5()
            .py_4();
        let (title, submit, enabled, variant) = match dialog {
            Dialog::Add(f) => {
                body=body.child(div().text_sm().text_color(theme::rambutan_400()).child("Show quota for the accounts this hub pools. The management key stays on this computer."));
                let field = |label, input: &Entity<InputState>| {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_sm().child(label))
                        .child(Input::new(input).aria_label(label).disabled(state.busy))
                };
                body = body.child(field("Hub URL", &f.url));
                let sources = self.vault_settings.read(cx).secret_sources();
                let sources = sources.read(cx).sources();
                let mut key = div().flex().gap_2().items_center();
                if !sources.is_empty() || f.source.is_some() {
                    let mut options = vec![DropdownOption {
                        value: "value".into(),
                        label: "Value".into(),
                        description: None,
                    }];
                    for (id, s) in sources {
                        options.push(DropdownOption {
                            value: format!("source:{id}").into(),
                            label: s.name.clone(),
                            description: None,
                        });
                    }
                    let selected = f.source.as_ref().map(|s| format!("source:{s}"));
                    let id = "usage-hub-key-source";
                    let (toggle, select) = self.settings_dropdown_handlers(id, cx);
                    key = key.child(
                        bruhs_ui::dropdown::Dropdown::new(
                            id,
                            "Management key source",
                            selected.as_deref().unwrap_or("value"),
                            vec![DropdownGroup {
                                label: None,
                                mark: None,
                                options,
                            }],
                            self.settings_listbox(id),
                            toggle,
                            select,
                        )
                        .icon_trigger(if f.source.is_some() {
                            "icons/shield.svg"
                        } else {
                            assets::TOOL_PENCIL_ICON_PATH
                        }),
                    );
                }
                let input = if f.source.is_some() {
                    &f.reference
                } else {
                    &f.key
                };
                body = body
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_sm().child("Management key"))
                            .child(
                                key.child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(input)
                                            .aria_label("Management key")
                                            .disabled(state.busy),
                                    ),
                                ),
                            ),
                    )
                    .child(field("Label (optional)", &f.label));
                (
                    "Add a CLIProxyAPI hub".to_owned(),
                    "Add hub",
                    self.can_add_hub(f, cx),
                    WebButtonVariant::Primary,
                )
            }
            Dialog::Redeem(choice) => {
                body = body
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .child(hub_pill(choice.hub.label.clone()))
                            .child(div().text_sm().child(choice.label.clone())),
                    )
                    .child(div().text_sm().text_color(theme::rambutan_400()).child("Using one credit clears this account’s current rate-limit windows. This action is permanent."));
                (
                    "Use a reset credit?".into(),
                    "Use credit",
                    true,
                    WebButtonVariant::Primary,
                )
            }
            Dialog::Remove(hub) => {
                body =
                    body.child(div().text_sm().text_color(theme::rambutan_400()).child(
                        "This removes its accounts from the usage display on this computer.",
                    ));
                (
                    format!("Remove {}?", hub.label),
                    "Remove",
                    true,
                    WebButtonVariant::Destructive,
                )
            }
        };
        if let Some(e) = &state.error {
            body = body.child(
                div()
                    .id("hub-form-error")
                    .role(Role::Alert)
                    .text_sm()
                    .text_color(theme::lychee_400())
                    .child(e.clone()),
            );
        }
        let close = web_button(
            "usage-hub-close",
            WebButtonVariant::Ghost,
            WebButtonSize::Small,
            ButtonState::disabled_if(state.busy),
        )
        .aria_label("Close dialog")
        .child(super::updates_ui::icon_svg(
            assets::CLOSE_ICON_PATH,
            14.,
            theme::rambutan_400(),
        ));
        let cancel = web_button(
            "usage-hub-cancel",
            WebButtonVariant::Outline,
            WebButtonSize::Small,
            ButtonState::disabled_if(state.busy),
        )
        .track_focus(&state.cancel)
        .child("Cancel");
        let footer = div()
            .flex()
            .justify_end()
            .gap_2()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(theme::longan_700())
            .child(on_press_view(cancel, cx, Self::dismiss_hub))
            .child(editor_button(
                "usage-hub-submit",
                submit,
                variant,
                state.busy || !enabled,
                cx,
                Self::submit_hub,
            ));
        Some(
            div()
                .id("usage-hub-overlay")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::longan_950().opacity(0.72))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("usage-hub-dialog")
                        .role(if confirming_credit {
                            Role::AlertDialog
                        } else {
                            Role::Dialog
                        })
                        .aria_label(title.clone())
                        .track_focus(&state.start)
                        .tab_group()
                        .on_key_down(cx.listener(Self::trap_modal_tab_focus))
                        .w(px(if confirming_credit { 560. } else { 470. }))
                        .max_w(w.viewport_size().width - px(32.))
                        .max_h(w.viewport_size().height - px(32.))
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .rounded_xl()
                        .border_1()
                        .border_color(theme::longan_700())
                        .bg(theme::longan_900())
                        .child(
                            div()
                                .px_5()
                                .pt_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(title),
                                )
                                .when(!confirming_credit, |header| {
                                    header.child(on_press_view(close, cx, Self::dismiss_hub))
                                }),
                        )
                        .child(body)
                        .child(footer)
                        .child(div().size(px(0.)).track_focus(&state.end)),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod dashboard_tests {
    #[gpui::test]
    fn usage_footer_opens_an_overlay_in_the_workspace_window(cx: &mut gpui::TestAppContext) {
        let (_, visual, _, _) = super::super::tests::thread_menu_workspace(cx);
        visual.run_until_parked();
        let button = visual
            .debug_bounds("desktop-sidebar-nav-usage")
            .expect("Usage footer action");
        visual.simulate_click(button.center(), gpui::Modifiers::default());
        visual.run_until_parked();
        assert!(visual.debug_bounds("desktop-usage-dialog").is_some());
        assert_eq!(visual.cx.windows().len(), 1);
        visual.simulate_keystrokes("escape");
        visual.run_until_parked();
        assert!(visual.debug_bounds("desktop-usage-dialog").is_none());
    }
}
