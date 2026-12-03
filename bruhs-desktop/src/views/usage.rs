//! The native Usage window, shared by the desktop entry points.
use super::web_button::{web_button, ButtonState, WebButtonSize, WebButtonVariant};
use crate::{app_state::DesktopState, server_client::ServerClient, theme};
use bruhs_core::agent_extensions::dashboard;
use bruhs_models::{
    agent::AgentProvider,
    agent_extensions::{
        usage_provider_bit, QuotaWindow, UsageDashboardReport as HistoryData,
        UsageDashboardRequest, UsageHistoryPeriod, UsageLimitSnapshot, ALL_USAGE_PROVIDERS,
        THIS_COMPUTER as LOCAL,
    },
    logic::usage_dashboard::ModelKey,
};
use bruhs_ui::dropdown::{
    Dropdown, DropdownGroup, DropdownOption, DropdownTriggerVariant, Listbox,
};
use bruhs_ui::icons::refresh_icon;
use bruhs_ui::{press::on_press_view, zoom::px};
use gpui::{prelude::*, *};
use std::rc::Rc;

mod history;
mod limits;
mod pools;
mod pricing;

pub(super) use bruhs_models::logic::usage_dashboard::Metric as View;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    Environment,
    Provider,
}

impl Filter {
    fn id(self) -> &'static str {
        match self {
            Self::Environment => "usage-environment",
            Self::Provider => "usage-provider",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Environment => "All environments",
            Self::Provider => "All providers",
        }
    }
}

const ALL: &str = "all";
const MODEL_PRICES: &str = "usage-model-prices";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Period {
    Last24h,
    Days(u16),
}

pub(super) enum UsageShortcut {
    View(View),
    Period(Period),
}

impl UsageShortcut {
    pub(super) fn from_command(command: &str) -> Option<Self> {
        Some(match command {
            "usage.cost" => Self::View(View::Cost),
            "usage.tokens" => Self::View(View::Tokens),
            "usage.limits" => Self::View(View::Limits),
            "usage.period.day" => Self::Period(Period::Last24h),
            "usage.period.week" => Self::Period(Period::Days(7)),
            "usage.period.month" => Self::Period(Period::Days(30)),
            "usage.period.quarter" => Self::Period(Period::Days(90)),
            _ => return None,
        })
    }
}

struct Report<T> {
    data: Option<T>,
    error: Option<String>,
    loading: bool,
    loaded_at: Option<i64>,
}
impl<T> Default for Report<T> {
    fn default() -> Self {
        Self {
            data: None,
            error: None,
            loading: false,
            loaded_at: None,
        }
    }
}
impl<T> Report<T> {
    fn finish(&mut self, result: Result<T, String>) {
        self.loading = false;
        match result {
            Ok(data) => {
                self.data = Some(data);
                self.loaded_at = Some(chrono::Utc::now().timestamp());
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Selection {
    provider: String,
    row: usize,
    account: usize,
}

#[derive(Default)]
struct Credit {
    confirming: bool,
    pending: bool,
    message: Option<String>,
}

pub(super) struct UsageWindow {
    scroll: ScrollHandle,
    view: View,
    breakdown: history::Breakdown,
    period: Period,
    environment: Option<String>,
    selected_environments: Option<Vec<String>>,
    history_providers: u8,
    provider: Option<String>,
    environments: Vec<String>,
    history_environments: Vec<String>,
    providers: Vec<String>,
    open_filter: Option<Filter>,
    limit_revision: u64,
    history_revision: u64,
    limits: Report<UsageLimitSnapshot>,
    recorded: Report<Vec<QuotaWindow>>,
    history: Report<HistoryData>,
    history_refreshing: bool,
    local_history: Option<HistoryData>,
    linked_history: Option<HistoryData>,
    local_history_pending: bool,
    linked_history_pending: bool,
    local_history_dirty: bool,
    history_total: bruhs_ui::animated_number::AnimatedNumber,
    detail: Option<ModelKey>,
    detail_focus: FocusHandle,
    detail_origin: Option<FocusHandle>,
    detail_scroll: ScrollHandle,
    detail_price_focus: FocusHandle,
    selection: Option<Selection>,
    reveal_email: bool,
    credit: Credit,
    show_recorded: bool,
    prices: Option<pricing::PricePage>,
    usage_focus: FocusHandle,
}

pub(super) struct ManageSources;
impl EventEmitter<ManageSources> for UsageWindow {}
pub(super) struct CloseUsage;
impl EventEmitter<CloseUsage> for UsageWindow {}

impl UsageWindow {
    pub(super) fn new(cx: &mut Context<'_, Self>) -> Self {
        let mut view = Self {
            scroll: ScrollHandle::new(),
            view: View::Limits,
            breakdown: history::Breakdown::default(),
            period: Period::Days(30),
            environment: None,
            selected_environments: None,
            history_providers: ALL_USAGE_PROVIDERS,
            provider: None,
            environments: vec![LOCAL.into()],
            history_environments: vec![LOCAL.into()],
            providers: Vec::new(),
            open_filter: None,
            limit_revision: 0,
            history_revision: 0,
            limits: Report::default(),
            recorded: Report::default(),
            history: Report::default(),
            history_refreshing: false,
            local_history: None,
            linked_history: None,
            local_history_pending: false,
            linked_history_pending: false,
            local_history_dirty: false,
            history_total: Default::default(),
            detail: None,
            detail_focus: cx.focus_handle().tab_stop(true),
            detail_origin: None,
            detail_scroll: ScrollHandle::new(),
            detail_price_focus: cx.focus_handle().tab_stop(true),
            selection: None,
            reveal_email: false,
            credit: Credit::default(),
            show_recorded: false,
            prices: None,
            usage_focus: cx.focus_handle(),
        };
        view.refresh_limits(cx);
        view
    }

    pub(super) fn reopen(&mut self, cx: &mut Context<'_, Self>) {
        self.selection = None;
        self.open_filter = None;
        self.detail = None;
        self.detail_origin = None;
        self.prices = None;
        self.reveal_email = false;
        self.credit.confirming = false;
        if self.view == View::Limits {
            self.refresh_limits(cx);
        } else {
            self.reconcile_visible_history(cx);
        }
    }

    pub(super) fn escape(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.credit.pending {
            return;
        }
        if self.prices.is_some() {
            self.back_from_model_prices(window, cx);
            return;
        }
        if self.open_filter.take().is_some() {
            cx.notify();
        } else if self.detail.is_some() {
            self.close_model_detail(window, cx);
        } else if self.view == View::Limits && self.selection.is_some() {
            self.close_limit_details(cx);
        } else {
            cx.emit(CloseUsage);
        }
    }

    pub(super) fn can_close(&self) -> bool {
        !self.credit.pending && self.prices.as_ref().is_none_or(|page| !page.saving())
    }

    fn close_limit_details(&mut self, cx: &mut Context<'_, Self>) {
        if self.credit.pending || self.selection.take().is_none() {
            return;
        }
        self.reveal_email = false;
        if self.credit.confirming {
            self.credit = Credit::default();
        }
        cx.notify();
    }

    fn refresh_limits(&mut self, cx: &mut Context<'_, Self>) {
        if self.limits.loading || self.credit.pending {
            return;
        }
        let Some(runtime) = cx
            .try_global::<DesktopState>()
            .map(|state| state.runtime.clone())
        else {
            self.limits.error = Some("The desktop usage service is unavailable.".into());
            cx.notify();
            return;
        };
        self.limits.loading = true;
        let revision = self.limit_revision;
        let environment = self.environment.clone();
        let provider = self.provider.clone();
        let request = runtime.spawn(async move {
            ServerClient::workbench_client()
                .usage_limits(environment.as_deref(), provider.as_deref())
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = match request.await {
                Ok(result) => result.map_err(|error| error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |this, cx| {
                if this.limit_revision != revision {
                    return;
                }
                if let Ok(snapshot) = &result {
                    if !snapshot.environments.is_empty() {
                        this.environments.clone_from(&snapshot.environments);
                    }
                    if !snapshot.providers.is_empty() {
                        this.providers.clone_from(&snapshot.providers);
                    }
                    this.selection = None;
                    this.reveal_email = false;
                    this.credit.confirming = false;
                }
                this.limits.finish(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn refresh_history(&mut self, cx: &mut Context<'_, Self>) {
        self.load_history(true, true, cx);
    }

    pub(super) fn usage_history_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.local_history_dirty = true;
        if self.view != View::Limits && self.prices.is_none() {
            self.load_history(false, false, cx);
        }
    }

    pub(super) fn reconcile_visible_history(&mut self, cx: &mut Context<'_, Self>) {
        if self.view != View::Limits && self.prices.is_none() {
            self.local_history_dirty = true;
            self.load_history(false, true, cx);
        }
    }

    fn history_period(&self) -> UsageHistoryPeriod {
        let (days, last_24h_ending_at) = match self.period {
            // Receipts use whole seconds and the range excludes its end.
            Period::Last24h => (None, Some(chrono::Utc::now().timestamp() + 1)),
            Period::Days(days) => (Some(days), None),
        };
        UsageHistoryPeriod {
            days,
            last_24h_ending_at,
            provider: None,
            providers: (self.history_providers != ALL_USAGE_PROVIDERS)
                .then_some(self.history_providers),
        }
    }

    fn load_history(&mut self, show_progress: bool, reconcile: bool, cx: &mut Context<'_, Self>) {
        let Some(runtime) = cx
            .try_global::<DesktopState>()
            .map(|state| state.runtime.clone())
        else {
            if show_progress {
                self.history.error = Some("The desktop usage service is unavailable.".into());
                cx.notify();
            }
            return;
        };
        let revision = self.history_revision;
        let period = self.history_period();
        let selection = UsageDashboardRequest {
            period,
            environments: self.selected_environments.clone(),
        };
        let refresh_local =
            show_progress || self.local_history_dirty || self.local_history.is_none();
        if refresh_local && !self.local_history_pending {
            self.local_history_pending = true;
            self.local_history_dirty = false;
            let local = selection.clone();
            let request = runtime.spawn(async move { dashboard::local(&local).await });
            cx.spawn(async move |this, cx| {
                let result = request
                    .await
                    .map_err(|error| error.to_string())
                    .and_then(|result| result);
                let _ = this.update(cx, |this, cx| {
                    if this.history_revision == revision {
                        this.local_history_pending = false;
                        match result {
                            Ok(data) => {
                                if data.has_source {
                                    this.history.loaded_at = Some(chrono::Utc::now().timestamp());
                                }
                                this.local_history = Some(data);
                                this.history.error = None;
                            }
                            Err(error)
                                if this.history_refreshing || this.local_history.is_none() =>
                            {
                                this.history.error = Some(error);
                            }
                            Err(_) => {}
                        }
                        this.publish_history(cx);
                        if this.local_history_dirty
                            && this.view != View::Limits
                            && this.prices.is_none()
                        {
                            this.load_history(false, false, cx);
                        }
                    }
                });
            })
            .detach();
        }
        if reconcile && !self.linked_history_pending {
            self.linked_history_pending = true;
            let request = runtime.spawn(async move {
                dashboard::linked(&selection, async {
                    ServerClient::workbench_client()
                        .remote_hosts(None)
                        .await
                        .ok()
                })
                .await
            });
            cx.spawn(async move |this, cx| {
                let result = request.await;
                let _ = this.update(cx, |this, cx| {
                    if this.history_revision == revision {
                        this.linked_history_pending = false;
                        if result.as_ref().is_ok_and(|data| data.has_source) {
                            this.history.loaded_at = Some(chrono::Utc::now().timestamp());
                        }
                        this.linked_history = Some(result.unwrap_or_else(|error| HistoryData {
                            last_24h_ending_at: period.last_24h_ending_at,
                            notices: vec![error.to_string()],
                            ..HistoryData::default()
                        }));
                        this.publish_history(cx);
                    }
                });
            })
            .detach();
        }
        if show_progress {
            self.history_refreshing = self.local_history_pending || self.linked_history_pending;
            self.history.error = None;
            cx.notify();
        }
    }

    fn publish_history(&mut self, cx: &mut Context<'_, Self>) {
        self.history_refreshing &= self.local_history_pending || self.linked_history_pending;
        if self.local_history.is_some() || self.linked_history.is_some() {
            let mut data = self.local_history.clone().unwrap_or_default();
            if let Some(linked) = &self.linked_history {
                data.merge(linked.clone());
                self.history_environments.clone_from(&data.environments);
            }
            self.history.data = Some(data);
        }
        cx.notify();
    }

    fn switch_view(&mut self, view: View, cx: &mut Context<'_, Self>) {
        if self.view == view || self.credit.pending {
            return;
        }
        self.close_limit_details(cx);
        let previous = self.view;
        self.view = view;
        self.history_total = Default::default();
        self.open_filter = None;
        self.scroll.set_offset(Point::default());
        if view == View::Limits {
            if self.limits.data.is_none() {
                self.refresh_limits(cx);
            }
        } else if self.history.data.is_none() {
            self.refresh_history(cx);
        } else if previous == View::Limits {
            self.reconcile_visible_history(cx);
        }
        cx.notify();
    }

    fn set_period(&mut self, period: Period, cx: &mut Context<'_, Self>) {
        if self.period != period && self.view != View::Limits {
            self.period = period;
            self.reset_history();
            self.refresh_history(cx);
        }
    }

    pub(super) fn apply_shortcut(
        &mut self,
        shortcut: UsageShortcut,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if self.open_filter.is_some()
            || self.prices.is_some()
            || self.detail.is_some()
            || self.credit.confirming
            || self.credit.pending
        {
            return false;
        }
        match shortcut {
            UsageShortcut::View(view) => self.switch_view(view, cx),
            UsageShortcut::Period(period) => self.set_period(period, cx),
        }
        true
    }

    pub(super) fn select_environment(&mut self, environment: String, cx: &mut Context<'_, Self>) {
        self.change_filter(Filter::Environment, Some(environment), cx);
    }

    fn change_filter(&mut self, filter: Filter, value: Option<String>, cx: &mut Context<'_, Self>) {
        self.open_filter = None;
        if self.view != View::Limits {
            if filter == Filter::Environment {
                self.selected_environments = value.map(|name| vec![name]);
                self.reset_history();
                self.refresh_history(cx);
            }
            return;
        }
        let field = match filter {
            Filter::Environment => &mut self.environment,
            Filter::Provider => &mut self.provider,
        };
        if *field != value && !self.credit.pending {
            *field = value;
            if self.view == View::Limits || filter == Filter::Provider {
                self.limit_revision = self.limit_revision.wrapping_add(1);
                self.limits = Report::default();
                self.selection = None;
                self.reveal_email = false;
                self.credit = Credit::default();
            }
            if self.view != View::Limits || filter == Filter::Provider {
                self.reset_history();
            }
            if self.view == View::Limits {
                self.refresh_limits(cx);
            } else {
                self.refresh_history(cx);
            }
        }
        cx.notify();
    }

    fn reset_history(&mut self) {
        self.invalidate_history_requests();
        self.history = Report::default();
        self.detail = None;
        self.detail_origin = None;
        self.local_history = None;
        self.linked_history = None;
        self.local_history_dirty = false;
        self.history_total = Default::default();
    }

    fn invalidate_history_requests(&mut self) {
        self.history_revision = self.history_revision.wrapping_add(1);
        self.history_refreshing = false;
        self.local_history_pending = false;
        self.linked_history_pending = false;
    }

    fn render_filter(&self, filter: Filter, cx: &Context<'_, Self>) -> AnyElement {
        if self.view != View::Limits {
            return self.render_history_filter(filter, cx);
        }
        let (selected, choices) = match filter {
            Filter::Environment => (&self.environment, self.environments.as_slice()),
            Filter::Provider => (&self.provider, self.providers.as_slice()),
        };
        let toggle = cx.entity().downgrade();
        let select = toggle.clone();
        let options = std::iter::once(DropdownOption {
            value: ALL.into(),
            label: filter.label().into(),
            description: None,
        })
        .chain(
            choices
                .iter()
                .chain(selected.iter().filter(|name| !choices.contains(name)))
                .map(|name| DropdownOption {
                    value: format!("{}:{name}", filter.id()).into(),
                    label: name.clone(),
                    description: None,
                }),
        )
        .chain((filter == Filter::Environment).then(|| DropdownOption {
            value: MODEL_PRICES.into(),
            label: "Model prices".into(),
            description: None,
        }))
        .collect();
        let selected_value = selected
            .as_ref()
            .map(|name| format!("{}:{name}", filter.id()));
        Dropdown::new(
            filter.id(),
            filter.label(),
            selected_value.as_deref().unwrap_or(ALL),
            vec![DropdownGroup {
                label: None,
                mark: None,
                options,
            }],
            if self.open_filter == Some(filter) {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            Rc::new(move |_, cx| {
                let _ = toggle.update(cx, |this, cx| {
                    if this.credit.pending {
                        return;
                    }
                    this.close_limit_details(cx);
                    this.open_filter = (this.open_filter != Some(filter)).then_some(filter);
                    cx.notify();
                });
            }),
            Rc::new(move |value, window, cx| {
                let value = value.to_owned();
                let _ = select.update(cx, |this, cx| {
                    if value == MODEL_PRICES {
                        this.open_model_prices(None, window, cx);
                        return;
                    }
                    let value = value.split_once(':').map(|(_, name)| name.to_owned());
                    this.change_filter(filter, value, cx);
                });
            }),
        )
        .compact()
        .trigger_variant(DropdownTriggerVariant::Toolbar)
        .into_any_element()
    }

    fn render_history_filter(&self, filter: Filter, cx: &Context<'_, Self>) -> AnyElement {
        let (all_selected, choices): (bool, Vec<(SharedString, String, bool)>) = match filter {
            Filter::Environment => (
                self.selected_environments.is_none(),
                self.history_environments
                    .iter()
                    .chain(
                        self.selected_environments
                            .iter()
                            .flatten()
                            .filter(|name| !self.history_environments.contains(name)),
                    )
                    .map(|name| {
                        (
                            format!("environment:{name}").into(),
                            name.clone(),
                            self.selected_environments
                                .as_ref()
                                .is_none_or(|names| names.contains(name)),
                        )
                    })
                    .collect(),
            ),
            Filter::Provider => (
                self.history_providers == ALL_USAGE_PROVIDERS,
                AgentProvider::ALL
                    .into_iter()
                    .map(|provider| {
                        (
                            provider.as_str().into(),
                            provider.label().into(),
                            self.history_providers & usage_provider_bit(provider) != 0,
                        )
                    })
                    .collect(),
            ),
        };
        let selected: Vec<_> = choices.iter().filter(|(_, _, checked)| *checked).collect();
        let (none, plural) = match filter {
            Filter::Environment => ("No environments", "environments"),
            Filter::Provider => ("No providers", "providers"),
        };
        let summary = if all_selected {
            filter.label().into()
        } else {
            match selected.as_slice() {
                [] => none.into(),
                [single] => single.1.clone(),
                many => format!("{} {plural}", many.len()),
            }
        };
        let checked = selected.into_iter().map(|(id, _, _)| id.clone()).collect();
        let options = choices
            .into_iter()
            .map(|(value, label, _)| DropdownOption {
                value,
                label,
                description: None,
            })
            .collect();
        let mut groups = vec![
            DropdownGroup {
                label: None,
                mark: None,
                options: vec![DropdownOption {
                    value: ALL.into(),
                    label: filter.label().into(),
                    description: None,
                }],
            },
            DropdownGroup {
                label: None,
                mark: None,
                options,
            },
        ];
        if filter == Filter::Environment {
            groups.push(DropdownGroup {
                label: None,
                mark: None,
                options: vec![DropdownOption {
                    value: MODEL_PRICES.into(),
                    label: "Model prices".into(),
                    description: None,
                }],
            });
        }
        let toggle = cx.weak_entity();
        let choose = toggle.clone();
        Dropdown::new(
            filter.id(),
            filter.label(),
            if all_selected { ALL } else { "" },
            groups,
            if self.open_filter == Some(filter) {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            Rc::new(move |_, cx| {
                let _ = toggle.update(cx, |this, cx| {
                    this.open_filter = (this.open_filter != Some(filter)).then_some(filter);
                    cx.notify();
                });
            }),
            Rc::new(move |value, window, cx| {
                let _ = choose.update(cx, |this, cx| {
                    if value == MODEL_PRICES {
                        this.open_model_prices(None, window, cx);
                        return;
                    }
                    this.toggle_history_filter(filter, value, cx);
                });
            }),
        )
        .group_selection(summary, checked, vec![ALL.into()])
        .compact()
        .trigger_variant(DropdownTriggerVariant::Toolbar)
        .into_any_element()
    }

    fn toggle_history_filter(&mut self, filter: Filter, value: &str, cx: &mut Context<'_, Self>) {
        match filter {
            Filter::Environment if value == ALL => {
                self.selected_environments = self.selected_environments.is_none().then(Vec::new);
            }
            Filter::Environment => {
                let Some(name) = value.strip_prefix("environment:") else {
                    return;
                };
                let mut selected = self
                    .selected_environments
                    .take()
                    .unwrap_or_else(|| self.history_environments.clone());
                if let Some(index) = selected.iter().position(|choice| choice == name) {
                    selected.remove(index);
                } else {
                    selected.push(name.into());
                }
                self.selected_environments = (selected.len() != self.history_environments.len()
                    || !selected
                        .iter()
                        .all(|name| self.history_environments.contains(name)))
                .then_some(selected);
            }
            Filter::Provider if value == ALL => {
                self.history_providers = if self.history_providers == ALL_USAGE_PROVIDERS {
                    0
                } else {
                    ALL_USAGE_PROVIDERS
                };
            }
            Filter::Provider => {
                let Ok(provider) = value.parse() else {
                    return;
                };
                self.history_providers ^= usage_provider_bit(provider);
            }
        }
        self.reset_history();
        self.refresh_history(cx);
        cx.notify();
    }

    fn button(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        variant: WebButtonVariant,
        disabled: bool,
        cx: &Context<'_, Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<'_, Self>) + 'static,
    ) -> Stateful<Div> {
        let label = label.into();
        on_press_view(
            web_button(
                id,
                variant,
                WebButtonSize::Small,
                ButtonState::disabled_if(disabled),
            )
            .aria_label(label.clone())
            .child(label),
            cx,
            move |this, window, cx| {
                if !disabled {
                    action(this, window, cx);
                }
            },
        )
    }

    fn control_group() -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(8.))
            .bg(theme::longan_900())
    }

    fn header(&self, cx: &Context<'_, Self>) -> Div {
        // Match the compact dropdown's horizontal padding and border.
        let filter_inset = px(9.);
        let limits = self.view == View::Limits;
        let refreshing = if limits {
            self.limits.loading
        } else {
            self.history_refreshing
        };
        let refresh_label = if limits {
            "Refresh limits"
        } else {
            "Refresh usage"
        };
        let views =
            Self::control_group().children([View::Cost, View::Tokens, View::Limits].map(|view| {
                let selected = view == self.view;
                Self::button(
                    view.label(),
                    view.label(),
                    WebButtonVariant::Ghost,
                    self.credit.pending,
                    cx,
                    move |this, _, cx| this.switch_view(view, cx),
                )
                .min_h(px(24.))
                .px(px(11.))
                .py_0()
                .text_size(px(14.))
                .text_color(if selected {
                    theme::rambutan_100()
                } else {
                    theme::rambutan_400()
                })
                .when(selected, |el| el.bg(theme::longan_700()))
                .aria_selected(selected)
                .debug_selector(move || format!("usage-view-{}", view.label()))
            }));
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .when(!limits, |el| {
                let periods = [
                    Period::Last24h,
                    Period::Days(7),
                    Period::Days(30),
                    Period::Days(90),
                ];
                el.child(
                    Self::control_group().children(periods.into_iter().enumerate().map(
                        |(index, period)| {
                            let (label, description) = match period {
                                Period::Last24h => ("Past 24h".into(), "Past 24 hours".into()),
                                Period::Days(days) => (format!("{days}d"), format!("{days} days")),
                            };
                            let variant = if self.period == period {
                                WebButtonVariant::Outline
                            } else {
                                WebButtonVariant::Ghost
                            };
                            Self::button(
                                ("usage-period", index),
                                label,
                                variant,
                                false,
                                cx,
                                move |this, _, cx| this.set_period(period, cx),
                            )
                            .aria_label(description)
                            .aria_selected(self.period == period)
                            .when(self.period == period, |el| {
                                el.debug_selector(move || format!("usage-selected-period-{index}"))
                            })
                        },
                    )),
                )
            })
            .child(views)
            .when(limits, |el| {
                el.child(
                    Self::button(
                        "usage-sources",
                        "Sources",
                        WebButtonVariant::Ghost,
                        self.credit.pending,
                        cx,
                        |_, _, cx| cx.emit(ManageSources),
                    )
                    .debug_selector(|| "usage-sources".into()),
                )
            })
            .child(on_press_view(
                web_button(
                    "usage-refresh",
                    WebButtonVariant::Ghost,
                    WebButtonSize::IconSmall,
                    ButtonState::disabled_if(refreshing || (limits && self.credit.pending)),
                )
                .debug_selector(|| "usage-refresh".into())
                .aria_label(refresh_label)
                .when(refreshing, |el| el.aria_description("Refresh in progress"))
                .tooltip(move |window, cx| {
                    bruhs_ui::tooltip::Tooltip::new(refresh_label).build(window, cx)
                })
                .child(refresh_icon(
                    px(14.),
                    theme::rambutan_400(),
                    refreshing,
                    cx,
                )),
                cx,
                move |this, _, cx| {
                    if limits {
                        this.refresh_limits(cx);
                    } else {
                        this.refresh_history(cx);
                    }
                },
            ))
            .child(on_press_view(
                web_button(
                    "usage-close",
                    WebButtonVariant::Ghost,
                    WebButtonSize::IconSmall,
                    ButtonState::disabled_if(self.credit.pending),
                )
                .aria_label("Close usage")
                .child(
                    svg()
                        .path(crate::assets::CLOSE_ICON_PATH)
                        .size(px(14.))
                        .text_color(theme::rambutan_400()),
                ),
                cx,
                |this, _, cx| {
                    if this.can_close() {
                        cx.emit(CloseUsage);
                    }
                },
            ));
        div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .min_h(px(48.))
            .pl(px(20.))
            .pr(px(8.))
            .py(px(6.))
            .border_b_1()
            .border_color(theme::longan_800())
            .bg(theme::longan_900())
            .child(
                bruhs_ui::breadcrumb::Breadcrumb::new(
                    "usage-breadcrumb",
                    vec![
                        bruhs_ui::breadcrumb::BreadcrumbItem::custom(
                            div()
                                .pr(filter_inset)
                                .text_size(px(14.))
                                .text_color(theme::rambutan_400())
                                .child("Usage"),
                        ),
                        bruhs_ui::breadcrumb::BreadcrumbItem::custom(
                            div()
                                .mr(px(-2.))
                                .child(self.render_filter(Filter::Environment, cx)),
                        ),
                        bruhs_ui::breadcrumb::BreadcrumbItem::custom(
                            self.render_filter(Filter::Provider, cx),
                        ),
                    ],
                )
                .gap_px(5.0),
            )
            .child(actions)
    }
}

fn muted(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(theme::rambutan_400())
        .child(text.into())
}

fn meta_pill(text: impl Into<SharedString>) -> Div {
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

fn info_pill(text: impl Into<SharedString>) -> Div {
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

fn title(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

fn figure(content: impl IntoElement) -> Div {
    div()
        .text_size(px(30.))
        .line_height(px(36.))
        .font_features(theme::tabular_nums())
        .font_weight(FontWeight::SEMIBOLD)
        .child(content)
}

impl Render for UsageWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let narrow = bruhs_ui::zoom::css_px(window.viewport_size().width) < 740.;
        if let Some(prices) = &self.prices {
            return self
                .render_model_prices(prices, window, cx)
                .into_any_element();
        }
        let view = self.view.label();
        let content = match self.view {
            View::Limits => self.render_limits(narrow, window.viewport_size(), cx),
            View::Tokens | View::Cost => self.render_history(narrow, window, cx),
        };
        div()
            .id("usage-window")
            .debug_selector(move || format!("usage-mode-{view}"))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .track_focus(&self.usage_focus)
            .text_color(theme::rambutan_100())
            .font_family(theme::UI_FONT_FAMILY)
            .when(self.selection.is_some(), |el| {
                el.on_click(cx.listener(|this, _, _, cx| this.close_limit_details(cx)))
            })
            .child(self.header(cx))
            .child(
                div()
                    .id("usage-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .w_full()
                            .max_w(px(1024.))
                            .mx_auto()
                            .p(px(if narrow { 16. } else { 24. }))
                            .child(content),
                    ),
            )
            .children(self.render_model_detail(window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
