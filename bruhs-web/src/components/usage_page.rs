//! Live provider limits and ranged Cost and Tokens dashboards.

use std::collections::BTreeMap;
use std::sync::Arc;

use bruhs_models::agent_extensions::{
    ModelPrice, UsageLimitAccount, UsageLimitSnapshot, UsageModelPricing, UsageModelPricingChange,
    UsageSnapshot, UsageTotal,
};
use bruhs_models::{
    logic::usage_dashboard::{Breakdown, Metric},
    num::ToFloatLossy,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast as _;

use crate::ui::{Badge, BadgeTone, Button, ButtonSize, ButtonVariant, Icon, RefreshIcon};
use crate::{
    api,
    state::{AppView, SetActiveView},
};

mod history;
mod history_state;
mod limits;
mod live;
use history::{HistoryControls, HistoryDashboard};
use history_state::HistoryState;
use limits::{QuotaLimit, RedeemCredit};
pub(crate) use live::UsageLive;

fn usage_tab_id(metric: Metric) -> &'static str {
    match metric {
        Metric::Cost => "usage-tab-cost",
        Metric::Tokens => "usage-tab-tokens",
        Metric::Limits => "usage-tab-limits",
    }
}

fn segment_class(active: bool) -> &'static str {
    if active {
        "min-h-control-sm shrink-0 rounded-seed bg-longan-700 px-2 text-label-sm text-rambutan-100 focus-visible:outline-2 focus-visible:outline-blueberry-400"
    } else {
        "min-h-control-sm shrink-0 rounded-seed px-2 text-label-sm text-rambutan-400 hover:text-rambutan-100 focus-visible:outline-2 focus-visible:outline-blueberry-400"
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct UsageSummary {
    turns: u64,
    unpriced_turns: u64,
    total_tokens: u64,
    estimated_usd: f64,
    has_priced: bool,
    cache_savings_usd: f64,
}

fn summarize_snapshot(snapshot: &UsageSnapshot) -> UsageSummary {
    let mut summary = UsageSummary {
        cache_savings_usd: snapshot.breakdown.cache_savings.estimated_usd,
        ..Default::default()
    };
    for total in snapshot.by_model.values() {
        summary.turns = summary.turns.saturating_add(total.turns);
        summary.unpriced_turns = summary.unpriced_turns.saturating_add(total.unpriced_turns);
        summary.total_tokens = summary.total_tokens.saturating_add(total_tokens(total));
        if let Some(usd) = total.priced_subtotal() {
            summary.estimated_usd += usd;
            summary.has_priced = true;
        }
    }
    summary
}

fn total_tokens(total: &UsageTotal) -> u64 {
    total
        .input
        .saturating_add(total.output)
        .saturating_add(total.cache_read)
        .saturating_add(total.cache_write)
}

fn format_tokens(count: u64) -> String {
    if count >= 1_000_000_000 {
        format!("{:.2}B", count.to_f64_lossy() / 1_000_000_000.0)
    } else if count >= 1_000_000 {
        format!("{:.2}M", count.to_f64_lossy() / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count.to_f64_lossy() / 1_000.0)
    } else {
        count.to_string()
    }
}

fn format_usd(amount: f64) -> String {
    if !amount.is_finite() || amount <= 0.0 {
        "$0.00".to_string()
    } else if amount < 0.01 {
        format!("${amount:.4}")
    } else {
        format!("${amount:.2}")
    }
}

fn now_unix_secs() -> i64 {
    bruhs_models::EpochMs::saturating_from_f64(js_sys::Date::now()).as_millis() / 1000
}

#[component]
pub fn UsagePage() -> impl IntoView {
    let live = expect_context::<UsageLive>();
    let active_tab = RwSignal::new(live.view.get_value());
    let close_usage = expect_context::<SetActiveView>().0;
    let pricing_open = RwSignal::new(false);
    let visible = RwSignal::new(!document().hidden());
    let history_active =
        Signal::derive(move || !pricing_open.get() && active_tab.get() != Metric::Limits);
    let history = HistoryState::install(live, history_active, visible);
    let breakdown = RwSignal::new(Breakdown::Model);
    let select_view = move |metric| {
        active_tab.set(metric);
        live.view.set_value(metric);
        pricing_open.set(false);
    };
    let snapshot = RwSignal::new(live.cached.get_value());
    let recorded_limits = Memo::new(move |_| {
        snapshot.with(|value| {
            value
                .as_ref()
                .map(|value| value.limits.clone())
                .unwrap_or_default()
        })
    });
    let pools = RwSignal::new(None::<UsageLimitSnapshot>);
    let loading = RwSignal::new(true);
    let refreshing = RwSignal::new(false);
    let history_pending = RwSignal::new(false);
    let explicit_pending = RwSignal::new(true);
    let snapshot_request = RwSignal::new(0u64);
    let attempted = RwSignal::new(None::<String>);
    let loaded = StoredValue::new(None::<String>);
    let error_banner = RwSignal::new(None::<String>);
    let credit_notice = RwSignal::new(None::<String>);
    let redeeming_handle = RwSignal::new(None::<bruhs_models::Uuid>);
    let selected_env = RwSignal::new(String::new());
    let selected_provider = RwSignal::new(String::new());

    let model_prices = RwSignal::new(BTreeMap::<String, UsageModelPricing>::new());
    let editing_model = RwSignal::new(None::<String>);
    let edit_model_name = RwSignal::new(String::new());
    let edit_input_rate = RwSignal::new(String::new());
    let edit_output_rate = RwSignal::new(String::new());
    let edit_cache_read = RwSignal::new(String::new());
    let edit_cache_write = RwSignal::new(String::new());
    let edit_alias = RwSignal::new(String::new());
    let pricing_saving = RwSignal::new(false);
    let pricing_notice = RwSignal::new(None::<String>);

    let start_edit_price = move |model: String, current: Option<UsageModelPricing>| {
        edit_model_name.set(model.clone());
        let price = current.as_ref().and_then(|c| c.price.as_ref());
        edit_input_rate.set(price.map_or_else(String::new, |p| format!("{}", p.input_per_million)));
        edit_output_rate
            .set(price.map_or_else(String::new, |p| format!("{}", p.output_per_million)));
        edit_cache_read
            .set(price.map_or_else(String::new, |p| format!("{}", p.cache_read_per_million)));
        edit_cache_write
            .set(price.map_or_else(String::new, |p| format!("{}", p.cache_write_per_million)));
        edit_alias.set(current.and_then(|c| c.alias).unwrap_or_default());
        pricing_notice.set(None);
        editing_model.set(Some(model));
    };

    let open_prices = Callback::new(move |model: Option<String>| {
        if let Some(model) = model {
            let price = model_prices.with_untracked(|map| map.get(&model).cloned());
            start_edit_price(model, price);
        } else {
            editing_model.set(None);
            pricing_notice.set(None);
        }
        pricing_open.set(true);
    });

    let save_price = move || {
        let model = edit_model_name.get_untracked().trim().to_string();
        if model.is_empty() {
            pricing_notice.set(Some("Enter a model ID.".to_string()));
            return;
        }
        let alias_str = edit_alias.get_untracked().trim().to_string();
        let alias = (!alias_str.is_empty()).then_some(alias_str);
        let parse_rate = |s: String| -> Result<f64, String> {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Ok(0.0);
            }
            trimmed
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .ok_or_else(|| format!("Invalid rate: {trimmed}"))
        };
        let input = match parse_rate(edit_input_rate.get_untracked()) {
            Ok(v) => v,
            Err(e) => {
                pricing_notice.set(Some(e));
                return;
            }
        };
        let output = match parse_rate(edit_output_rate.get_untracked()) {
            Ok(v) => v,
            Err(e) => {
                pricing_notice.set(Some(e));
                return;
            }
        };
        let cache_read = match parse_rate(edit_cache_read.get_untracked()) {
            Ok(v) => v,
            Err(e) => {
                pricing_notice.set(Some(e));
                return;
            }
        };
        let cache_write = match parse_rate(edit_cache_write.get_untracked()) {
            Ok(v) => v,
            Err(e) => {
                pricing_notice.set(Some(e));
                return;
            }
        };
        let has_rates = input > 0.0 || output > 0.0 || cache_read > 0.0 || cache_write > 0.0;
        let expected = model_prices
            .with_untracked(|map| map.get(&model).cloned())
            .unwrap_or(UsageModelPricing {
                price: None,
                alias: None,
            });
        let edit = UsageModelPricing {
            price: has_rates.then_some(ModelPrice {
                input_per_million: input,
                output_per_million: output,
                cache_read_per_million: cache_read,
                cache_write_per_million: cache_write,
                fast: expected.price.as_ref().and_then(|p| p.fast),
            }),
            alias,
        };
        let change = UsageModelPricingChange {
            model: model.clone(),
            expected,
            edit,
        };
        pricing_saving.set(true);
        pricing_notice.set(None);
        spawn_local(async move {
            match api::save_usage_model_pricing(&change).await {
                Ok(saved) => {
                    model_prices.update(|map| {
                        map.insert(model.clone(), saved);
                    });
                    editing_model.set(None);
                    pricing_notice.set(Some(format!("Saved pricing for {model}.")));
                }
                Err(err) => {
                    pricing_notice.set(Some(format!("Could not save model pricing ({err}).")));
                }
            }
            pricing_saving.set(false);
        });
    };

    let publish_snapshot = move |data: UsageSnapshot, revision: Option<String>| {
        let data = Arc::new(data);
        live.cached.set_value(Some(data.clone()));
        snapshot.set(Some(data));
        loaded.set_value(revision);
        error_banner.set(None);
    };

    let fetch_all = move |force_refresh: bool| {
        let request = snapshot_request.get_untracked().wrapping_add(1);
        snapshot_request.set(request);
        explicit_pending.set(true);
        let revision = live.revision.get_untracked();
        attempted.set(revision.clone());
        let refresh_limits = force_refresh && active_tab.get_untracked() == Metric::Limits;
        if force_refresh {
            refreshing.set(true);
        } else {
            loading.set(true);
        }
        let env_filter = selected_env.get_untracked();
        let prov_filter = selected_provider.get_untracked();
        spawn_local(async move {
            let usage_res = if refresh_limits {
                api::refresh_usage().await
            } else {
                api::usage_snapshot().await
            };
            if snapshot_request.try_get_untracked() != Some(request) {
                return;
            }
            match usage_res {
                Ok(data) => publish_snapshot(data, revision),
                Err(err) => {
                    error_banner.set(Some(format!(
                        "Could not reach bruhs-server for usage data ({err})."
                    )));
                }
            }
            explicit_pending.set(false);
            let pools_res = api::usage_pools(
                (!env_filter.is_empty()).then_some(env_filter.as_str()),
                (!prov_filter.is_empty()).then_some(prov_filter.as_str()),
            )
            .await;
            if let Ok(pool_data) = pools_res {
                let _ = pools.try_set(Some(pool_data));
            }
            if let Ok(prices) = api::usage_model_prices().await {
                let _ = model_prices.try_set(prices);
            }
            let _ = loading.try_set(false);
            let _ = refreshing.try_set(false);
        });
    };

    Effect::new(move |_| {
        fetch_all(false);
    });

    // Remember the version at request start. Changes received while a request
    // is in flight get another pass after it settles.
    Effect::new(move |_| {
        let Some(revision) = live.revision.get() else {
            return;
        };
        if history_active.get()
            || pricing_open.get()
            || explicit_pending.get()
            || history_pending.get()
            || !visible.get()
            || attempted.get().as_ref() == Some(&revision)
        {
            return;
        }
        let request = snapshot_request.get_untracked();
        history_pending.set(true);
        attempted.set(Some(revision.clone()));
        spawn_local(async move {
            let result = api::usage_snapshot().await;
            if snapshot_request.try_get_untracked() == Some(request) {
                if let Ok(data) = result {
                    publish_snapshot(data, Some(revision));
                }
            }
            let _ = history_pending.try_set(false);
        });
    });
    live.follow_page(visible, move |revision| {
        if history_active.get_untracked() {
            history.retry_failed(revision);
        } else if !pricing_open.get_untracked()
            && !explicit_pending.get_untracked()
            && !history_pending.get_untracked()
            && loaded.with_value(|loaded| loaded.as_deref() != Some(revision))
            && attempted.with_untracked(|attempted| attempted.as_deref() == Some(revision))
        {
            attempted.set(None);
        }
    });

    let reload_pools = move || {
        let env_filter = selected_env.get_untracked();
        let prov_filter = selected_provider.get_untracked();
        spawn_local(async move {
            if let Ok(pool_data) = api::usage_pools(
                (!env_filter.is_empty()).then_some(env_filter.as_str()),
                (!prov_filter.is_empty()).then_some(prov_filter.as_str()),
            )
            .await
            {
                pools.set(Some(pool_data));
            }
        });
    };

    let summary = Memo::new(move |_| {
        snapshot.with(|snap| snap.as_deref().map(summarize_snapshot).unwrap_or_default())
    });

    let account_count =
        Memo::new(move |_| pools.with(|p| p.as_ref().map_or(0, |snap| snap.accounts.len())));
    let provider_count =
        Memo::new(move |_| pools.with(|p| p.as_ref().map_or(0, |snap| snap.providers.len())));

    let redeem_credit = RedeemCredit::new(move |(handle, completed)| {
        if redeeming_handle.get_untracked().is_some() {
            return;
        }
        redeeming_handle.set(Some(handle));
        credit_notice.set(None);
        spawn_local(async move {
            match api::redeem_usage_credit(handle).await {
                Ok(msg) => {
                    completed.try_run(Ok(()));
                    credit_notice.set(Some(msg));
                    let env_filter = selected_env.get_untracked();
                    let prov_filter = selected_provider.get_untracked();
                    if let Ok(pool_data) = api::usage_pools(
                        (!env_filter.is_empty()).then_some(env_filter.as_str()),
                        (!prov_filter.is_empty()).then_some(prov_filter.as_str()),
                    )
                    .await
                    {
                        pools.set(Some(pool_data));
                    }
                }
                Err(err) => {
                    let message = format!("Could not use reset credit: {err}");
                    if completed.try_run(Err(message.clone())).is_none() {
                        credit_notice.set(Some(message));
                    }
                }
            }
            redeeming_handle.set(None);
        });
    });
    let redeeming = Signal::derive(move || redeeming_handle.get().is_some());

    let refresh_busy = Signal::derive(move || {
        if history_active.get() {
            history.refreshing()
        } else {
            refreshing.get() || loading.get()
        }
    });
    let keydown =
        window_event_listener(leptos::ev::keydown, move |event: web_sys::KeyboardEvent| {
            if event.default_prevented()
                || event.is_composing()
                || event.alt_key()
                || document()
                    .query_selector("[role=dialog], [role=menu]")
                    .ok()
                    .flatten()
                    .is_some()
                || event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                    .is_some_and(|element| {
                        element
                            .closest("input, textarea, select, [contenteditable]")
                            .ok()
                            .flatten()
                            .is_some()
                    })
                || redeeming.get_untracked()
            {
                return;
            }
            if (event.meta_key() || event.ctrl_key())
                && event.shift_key()
                && history_active.get_untracked()
            {
                let days = match event.code().as_str() {
                    "Digit1" => 1,
                    "Digit2" => 7,
                    "Digit3" => 30,
                    "Digit4" => 90,
                    _ => return,
                };
                event.prevent_default();
                history.filters.update(|filters| filters.days = days);
            } else if !event.meta_key() && !event.ctrl_key() && !event.shift_key() {
                match event.key().as_str() {
                    "c" if !pricing_open.get_untracked() => select_view(Metric::Cost),
                    "t" if !pricing_open.get_untracked() => select_view(Metric::Tokens),
                    "l" if !pricing_open.get_untracked() => select_view(Metric::Limits),
                    "Escape" if pricing_open.get_untracked() => pricing_open.set(false),
                    "Escape" => close_usage.set(AppView::Chat),
                    _ => return,
                };
                event.prevent_default();
            }
        });
    on_cleanup(move || keydown.remove());

    view! {
        <div
            data-testid="usage-page"
            class="flex min-h-0 flex-1 flex-col overflow-y-auto bg-longan-950 px-4 py-4 sm:px-6 sm:py-6"
        >
            <div class="mx-auto flex w-full max-w-5xl flex-col gap-5">
                <header class="flex flex-wrap items-center justify-between gap-2">
                    <div class="flex flex-wrap items-center gap-2">
                        <h1 class="text-h3 font-semibold text-rambutan-100">"Usage"</h1>
                        <Show when=move || history_active.get()>
                            <HistoryControls history=history open_prices=open_prices />
                        </Show>
                        <Show when=move || !history_active.get() && !pricing_open.get()>
                            <Button variant=ButtonVariant::Ghost size=ButtonSize::Small
                                disabled=redeeming
                                on_click=Callback::new(move |_| open_prices.run(None))>
                                "Model prices"
                            </Button>
                        </Show>
                        <Show when=move || pricing_open.get()>
                            <Button variant=ButtonVariant::Ghost size=ButtonSize::Small
                                on_click=Callback::new(move |_| pricing_open.set(false))>
                                <Icon name="arrow-left" size=14 />"Back to usage"
                            </Button>
                        </Show>
                    </div>
                    <div class="flex flex-wrap items-center gap-1">
                        <Show when=move || history_active.get()>
                            <div role="group" aria-label="Usage period" class="inline-flex rounded-grape bg-longan-900 p-0.5">
                                {[(1, "Past 24h", "Past 24 hours"), (7, "7d", "7 days"), (30, "30d", "30 days"), (90, "90d", "90 days")]
                                    .into_iter().map(|(days, label, title)| view! {
                                        <button type="button"
                                            class=move || segment_class(history.filters.with(|filters| filters.days == days))
                                            aria-pressed=move || history.filters.with(|filters| (filters.days == days).to_string())
                                            aria-label=title
                                            on:click=move |_| history.filters.update(|filters| filters.days = days)>
                                            {label}
                                        </button>
                                }).collect_view()}
                            </div>
                        </Show>
                        <Show when=move || !pricing_open.get()>
                            <div role="tablist" aria-label="Usage views" class="inline-flex rounded-grape bg-longan-900 p-0.5">
                                {Metric::ALL.into_iter().map(|metric| view! {
                                    <button type="button"
                                        role="tab"
                                        data-testid=usage_tab_id(metric)
                                        aria-selected=move || (active_tab.get() == metric).to_string()
                                        disabled=move || redeeming.get()
                                        class=move || segment_class(active_tab.get() == metric)
                                        on:click=move |_| select_view(metric)>
                                        {metric.label()}
                                    </button>
                                }).collect_view()}
                            </div>
                            <Button variant=ButtonVariant::Ghost size=ButtonSize::IconSmall
                                disabled=Signal::derive(move || refresh_busy.get() || redeeming.get())
                                title="Refresh usage" attr:aria-label="Refresh usage"
                                attr:aria-busy=move || refresh_busy.get().then_some("true")
                                on_click=Callback::new(move |_| {
                                    if history_active.get_untracked() { history.refresh(); } else { fetch_all(true); }
                                })>
                                <RefreshIcon busy=refresh_busy />
                            </Button>
                            <Button variant=ButtonVariant::Ghost size=ButtonSize::IconSmall
                                disabled=redeeming title="Close usage" attr:aria-label="Close usage"
                                on_click=Callback::new(move |_| close_usage.set(AppView::Chat))>
                                <Icon name="x" size=14 />
                            </Button>
                        </Show>
                    </div>
                </header>

                // Offline / error banner
                <Show when=move || !history_active.get() && !pricing_open.get() && error_banner.get().is_some()>
                    <div
                        role="status"
                        class="flex items-start gap-2.5 rounded-lychee bg-longan-900 px-4 py-3 text-label-sm text-rambutan-300 inset-ring inset-ring-persimmon-500/25"
                    >
                        <Icon name="alert-triangle" size=15 class="mt-[2px] shrink-0 text-persimmon-400" />
                        <span>{move || error_banner.get().unwrap_or_default()}</span>
                    </div>
                </Show>

                // Credit redemption notice
                <Show when=move || credit_notice.get().is_some()>
                    <div
                        role="status"
                        class="flex items-center justify-between gap-2.5 rounded-lychee bg-longan-900 px-4 py-2.5 text-label-sm text-rambutan-200 inset-ring inset-ring-white/10"
                    >
                        <span>{move || credit_notice.get().unwrap_or_default()}</span>
                        <button
                            type="button"
                            aria-label="Dismiss notice"
                            class="inline-flex size-6 items-center justify-center rounded-seed text-rambutan-500 hover:bg-longan-800 hover:text-rambutan-100 cursor-pointer"
                            on:click=move |_| credit_notice.set(None)
                        >
                            <Icon name="x" size=14 />
                        </button>
                    </div>
                </Show>

                <Show when=move || !history_active.get() && !pricing_open.get()>
                <section
                    aria-label="Usage summary"
                    class="grid grid-cols-2 gap-3 sm:grid-cols-4"
                >
                    <div class="rounded-lychee bg-longan-900 px-4 py-3.5 inset-ring inset-ring-white/5">
                        <div class="text-label-sm text-rambutan-500">"Estimated spend"</div>
                        <div class="mt-1 font-mono text-h3 font-semibold text-rambutan-100">
                            {move || {
                                let s = summary.get();
                                if s.has_priced { format_usd(s.estimated_usd) } else { "—".to_string() }
                            }}
                        </div>
                        <div class="mt-0.5 text-[11px] text-pandan-400">
                            {move || {
                                let saved = summary.get().cache_savings_usd;
                                if saved >= 0.01 {
                                    format!("{} saved via cache", format_usd(saved))
                                } else {
                                    "Priced model turns".to_string()
                                }
                            }}
                        </div>
                    </div>

                    <div class="rounded-lychee bg-longan-900 px-4 py-3.5 inset-ring inset-ring-white/5">
                        <div class="text-label-sm text-rambutan-500">"Total tokens"</div>
                        <div class="mt-1 font-mono text-h3 font-semibold text-rambutan-100">
                            {move || format_tokens(summary.get().total_tokens)}
                        </div>
                        <div class="mt-0.5 text-[11px] text-rambutan-500">
                            "Input, output & cache"
                        </div>
                    </div>

                    <div class="rounded-lychee bg-longan-900 px-4 py-3.5 inset-ring inset-ring-white/5">
                        <div class="text-label-sm text-rambutan-500">"Turns recorded"</div>
                        <div class="mt-1 font-mono text-h3 font-semibold text-rambutan-100">
                            {move || summary.get().turns.to_string()}
                        </div>
                        <div class="mt-0.5 text-[11px] text-rambutan-500">
                            {move || {
                                let unpriced = summary.get().unpriced_turns;
                                if unpriced > 0 {
                                    format!("{unpriced} unpriced")
                                } else {
                                    "All turns priced".to_string()
                                }
                            }}
                        </div>
                    </div>

                    <div class="rounded-lychee bg-longan-900 px-4 py-3.5 inset-ring inset-ring-white/5">
                        <div class="text-label-sm text-rambutan-500">"Connected accounts"</div>
                        <div class="mt-1 font-mono text-h3 font-semibold text-rambutan-100">
                            {move || account_count.get().to_string()}
                        </div>
                        <div class="mt-0.5 text-[11px] text-rambutan-500">
                            {move || {
                                let p = provider_count.get();
                                match p {
                                    0 => "No providers polled".to_string(),
                                    1 => "1 provider".to_string(),
                                    n => format!("{n} providers"),
                                }
                            }}
                        </div>
                    </div>
                </section>

                </Show>

                {move || match (pricing_open.get(), active_tab.get()) {
                    (false, Metric::Limits) => {
                        let now_secs = now_unix_secs();
                        let pool_snap = pools.get();
                        let envs = pool_snap
                            .as_ref()
                            .map(|p| p.environments.clone())
                            .unwrap_or_default();
                        let provs = pool_snap
                            .as_ref()
                            .map(|p| p.providers.clone())
                            .unwrap_or_default();
                        let accounts: Vec<UsageLimitAccount> = pool_snap
                            .as_ref()
                            .map(|p| p.accounts.clone())
                            .unwrap_or_default();
                        let notices = pool_snap
                            .as_ref()
                            .map(|p| p.notices.clone())
                            .unwrap_or_default();
                        let external = pool_snap
                            .as_ref()
                            .map(|p| p.external.clone())
                            .unwrap_or_default();
                        let fallback_limits = if accounts.is_empty() {
                            recorded_limits.get()
                        } else {
                            Vec::new()
                        };
                        let observed_at = accounts.iter().flat_map(|account| &account.windows).chain(&fallback_limits)
                            .map(|window| window.observed_at).filter(|&time| time > 0).min()
                            .and_then(|time| bruhs_models::logic::usage_dashboard::reading_age(time, now_secs));
                        view! {
                            <div class="flex flex-col gap-4">
                                {observed_at.map(|time| view! { <p class="text-label-sm text-rambutan-400">{format!("Oldest quota reading {time}")}</p> })}
                                // Filters when multiple environments or providers exist
                                {((envs.len() > 1) || (provs.len() > 1)).then(|| view! {
                                    <div class="flex flex-wrap items-center gap-2">
                                        {(envs.len() > 1).then(|| {
                                            let envs_clone = envs.clone();
                                            view! {
                                                <div class="flex flex-wrap items-center gap-1">
                                                    <button
                                                        type="button"
                                                        class=move || format!(
                                                            "rounded-orb px-2.5 py-1 text-[11px] font-medium transition-colors cursor-pointer {}",
                                                            if selected_env.get().is_empty() {
                                                                "bg-longan-700 text-rambutan-100"
                                                            } else {
                                                                "bg-longan-900 text-rambutan-500 hover:text-rambutan-200"
                                                            }
                                                        )
                                                        on:click=move |_| {
                                                            selected_env.set(String::new());
                                                            reload_pools();
                                                        }
                                                    >
                                                        "All environments"
                                                    </button>
                                                    {envs_clone.into_iter().map(|env_name| {
                                                        let cmp = env_name.clone();
                                                        let set_val = env_name.clone();
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class=move || format!(
                                                                    "rounded-orb px-2.5 py-1 text-[11px] font-medium transition-colors cursor-pointer {}",
                                                                    if selected_env.get() == cmp {
                                                                        "bg-longan-700 text-rambutan-100"
                                                                    } else {
                                                                        "bg-longan-900 text-rambutan-500 hover:text-rambutan-200"
                                                                    }
                                                                )
                                                                on:click=move |_| {
                                                                    selected_env.set(set_val.clone());
                                                                    reload_pools();
                                                                }
                                                            >
                                                                {env_name}
                                                            </button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }
                                        })}
                                        {(provs.len() > 1).then(|| {
                                            let provs_clone = provs.clone();
                                            view! {
                                                <div class="flex flex-wrap items-center gap-1">
                                                    <button
                                                        type="button"
                                                        class=move || format!(
                                                            "rounded-orb px-2.5 py-1 text-[11px] font-medium transition-colors cursor-pointer {}",
                                                            if selected_provider.get().is_empty() {
                                                                "bg-longan-700 text-rambutan-100"
                                                            } else {
                                                                "bg-longan-900 text-rambutan-500 hover:text-rambutan-200"
                                                            }
                                                        )
                                                        on:click=move |_| {
                                                            selected_provider.set(String::new());
                                                            reload_pools();
                                                        }
                                                    >
                                                        "All providers"
                                                    </button>
                                                    {provs_clone.into_iter().map(|prov_name| {
                                                        let cmp = prov_name.clone();
                                                        let set_val = prov_name.clone();
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class=move || format!(
                                                                    "rounded-orb px-2.5 py-1 text-[11px] font-medium transition-colors cursor-pointer {}",
                                                                    if selected_provider.get() == cmp {
                                                                        "bg-longan-700 text-rambutan-100"
                                                                    } else {
                                                                        "bg-longan-900 text-rambutan-500 hover:text-rambutan-200"
                                                                    }
                                                                )
                                                                on:click=move |_| {
                                                                    selected_provider.set(set_val.clone());
                                                                    reload_pools();
                                                                }
                                                            >
                                                                {prov_name}
                                                            </button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }
                                        })}
                                    </div>
                                })}

                                // Account pool cards
                                {if !accounts.is_empty() {
                                    view! {
                                        <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
                                            {accounts.into_iter().map(|account| {
                                                let account = Arc::new(account);
                                                let label = account.label.clone();
                                                let provider = account.provider.clone();
                                                let plan = account.plan.clone();
                                                let subtitle = account
                                                    .email
                                                    .clone()
                                                    .or_else(|| account.workspace.clone());
                                                let sources: Vec<String> = if !account.sources.is_empty() {
                                                    account.sources.clone()
                                                } else if account.on_device {
                                                    vec!["This computer".to_string()]
                                                } else {
                                                    Vec::new()
                                                };
                                                view! {
                                                    <article class="flex flex-col gap-3 rounded-lychee bg-longan-900 p-4 inset-ring inset-ring-white/5">
                                                        <div class="flex items-start justify-between gap-2">
                                                            <div class="min-w-0">
                                                                <div class="flex flex-wrap items-center gap-1.5">
                                                                    <h2 class="truncate text-label font-semibold text-rambutan-100">
                                                                        {label}
                                                                    </h2>
                                                                    <Badge tone=BadgeTone::Neutral>{provider}</Badge>
                                                                    {plan.map(|plan| view! {
                                                                        <Badge tone=BadgeTone::Accent>{plan}</Badge>
                                                                    })}
                                                                    {account.zero_spend_cap.then(|| view! {
                                                                        <Badge tone=BadgeTone::Warning>"$0 cap"</Badge>
                                                                    })}
                                                                </div>
                                                                {subtitle.map(|text| view! {
                                                                    <p class="mt-0.5 truncate text-[11px] text-rambutan-500">{text}</p>
                                                                })}
                                                                {(!sources.is_empty()).then(|| view! {
                                                                    <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                                                                        {sources.into_iter().map(|src| view! {
                                                                            <Badge tone=BadgeTone::Neutral>{src}</Badge>
                                                                        }).collect_view()}
                                                                    </div>
                                                                })}
                                                            </div>
                                                        </div>
                                                        {if account.windows.is_empty() {
                                                            view! {
                                                                <p class="text-label-sm text-rambutan-500">
                                                                    "No active quota windows reported for this account."
                                                                </p>
                                                                {account.reset_credit_summary(now_secs).map(|_| view! {
                                                                    <QuotaLimit account=account.clone() redeem=redeem_credit busy=redeeming />
                                                                })}
                                                            }.into_any()
                                                        } else {
                                                            view! {
                                                                <div class="flex flex-col gap-2.5">
                                                                    {account.windows.iter().map(|window| view! {
                                                                        <QuotaLimit quota=window.clone() account=account.clone() redeem=redeem_credit busy=redeeming />
                                                                    }).collect_view()}
                                                                </div>
                                                            }.into_any()
                                                        }}
                                                    </article>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                } else if !fallback_limits.is_empty() {
                                    view! {
                                        <div class="flex flex-col gap-3 rounded-lychee bg-longan-900 p-4 inset-ring inset-ring-white/5">
                                            <h2 class="text-label font-semibold text-rambutan-100">"Provider quota windows"</h2>
                                            {fallback_limits.into_iter().map(|window| view! {
                                                <QuotaLimit quota=window />
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                } else if loading.get() {
                                    view! {
                                        <div class="rounded-lychee bg-longan-900 px-5 py-8 text-center text-label-sm text-rambutan-500 inset-ring inset-ring-white/5">
                                            "Loading provider limits and usage history…"
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="flex flex-col items-center gap-2 rounded-lychee bg-longan-900 px-5 py-10 text-center inset-ring inset-ring-white/5">
                                            <Icon name="activity" size=20 class="text-rambutan-500" />
                                            <p class="text-label text-rambutan-200">"No live rate-limit windows yet"</p>
                                            <p class="max-w-md text-label-sm text-rambutan-500">
                                                "Run a session with Claude, Codex, or another connected provider — or link a usage hub — and hit Refresh to inspect live windows."
                                            </p>
                                        </div>
                                    }.into_any()
                                }}

                                // Notices & external usage management links
                                {(!notices.is_empty()).then(|| view! {
                                    <div class="flex flex-col gap-1.5 rounded-lychee bg-longan-900/70 px-4 py-3 text-label-sm text-rambutan-400 inset-ring inset-ring-white/5">
                                        {notices.into_iter().map(|n| view! { <p>{n}</p> }).collect_view()}
                                    </div>
                                })}
                                {(!external.is_empty()).then(|| view! {
                                    <div class="flex flex-wrap items-center gap-2">
                                        {external.into_iter().map(|page| view! {
                                            <a
                                                href=page.url
                                                target="_blank"
                                                rel="noopener noreferrer"
                                                class="inline-flex items-center gap-1.5 rounded-grape bg-longan-900 px-3 py-1.5 text-label-sm text-rambutan-200 inset-ring inset-ring-white/10 hover:bg-longan-800"
                                            >
                                                <span>{page.label}</span>
                                                <Icon name="external-link" size=12 class="text-rambutan-500" />
                                            </a>
                                        }).collect_view()}
                                    </div>
                                })}
                            </div>
                        }.into_any()
                    }
                    (false, metric) => view! {
                        <HistoryDashboard history=history metric=metric breakdown=breakdown open_prices=open_prices />
                    }.into_any(),
                    (true, _) => {
                        let prices = model_prices.get();
                        view! {
                            <section
                                data-testid="usage-pricing-panel"
                                class="flex flex-col gap-4 rounded-lychee bg-longan-900 p-4 inset-ring inset-ring-white/5"
                            >
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <div>
                                        <h2 class="text-label font-semibold text-rambutan-100">"Model pricing overrides"</h2>
                                        <p class="mt-0.5 text-label-sm text-rambutan-500">
                                            "Per-million token rates (USD) and pricing aliases used to estimate spend."
                                        </p>
                                    </div>
                                    <Button
                                        variant=ButtonVariant::Outline
                                        size=ButtonSize::Small
                                        on_click=Callback::new(move |_| start_edit_price(String::new(), None))
                                    >
                                        "Add model rate"
                                    </Button>
                                </div>

                                <Show when=move || pricing_notice.get().is_some()>
                                    <p class="text-label-sm text-rambutan-300">
                                        {move || pricing_notice.get().unwrap_or_default()}
                                    </p>
                                </Show>

                                <Show when=move || editing_model.get().is_some()>
                                    <div class="flex flex-col gap-3 rounded-grape bg-longan-950/60 p-3.5 inset-ring inset-ring-white/10">
                                        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                            <label class="flex flex-col gap-1.5">
                                                <span class="text-label-sm text-rambutan-400">"Model ID"</span>
                                                <input
                                                    type="text"
                                                    placeholder="claude-sonnet-4-6"
                                                    class="h-9 rounded-grape bg-longan-950 px-3 font-mono text-body-sm text-rambutan-100 inset-ring inset-ring-white/10"
                                                    prop:value=move || edit_model_name.get()
                                                    on:input=move |ev| edit_model_name.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label class="flex flex-col gap-1.5">
                                                <span class="text-label-sm text-rambutan-400">"Alias (optional)"</span>
                                                <input
                                                    type="text"
                                                    placeholder="claude-3-7-sonnet"
                                                    class="h-9 rounded-grape bg-longan-950 px-3 font-mono text-body-sm text-rambutan-100 inset-ring inset-ring-white/10"
                                                    prop:value=move || edit_alias.get()
                                                    on:input=move |ev| edit_alias.set(event_target_value(&ev))
                                                />
                                            </label>
                                        </div>
                                        <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
                                            <label class="flex flex-col gap-1.5">
                                                <span class="text-label-sm text-rambutan-400">"Input $/1M"</span>
                                                <input
                                                    type="number"
                                                    step="0.01"
                                                    min="0"
                                                    class="h-9 rounded-grape bg-longan-950 px-3 font-mono text-body-sm text-rambutan-100 inset-ring inset-ring-white/10"
                                                    prop:value=move || edit_input_rate.get()
                                                    on:input=move |ev| edit_input_rate.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label class="flex flex-col gap-1.5">
                                                <span class="text-label-sm text-rambutan-400">"Output $/1M"</span>
                                                <input
                                                    type="number"
                                                    step="0.01"
                                                    min="0"
                                                    class="h-9 rounded-grape bg-longan-950 px-3 font-mono text-body-sm text-rambutan-100 inset-ring inset-ring-white/10"
                                                    prop:value=move || edit_output_rate.get()
                                                    on:input=move |ev| edit_output_rate.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label class="flex flex-col gap-1.5">
                                                <span class="text-label-sm text-rambutan-400">"Cache read $/1M"</span>
                                                <input
                                                    type="number"
                                                    step="0.01"
                                                    min="0"
                                                    class="h-9 rounded-grape bg-longan-950 px-3 font-mono text-body-sm text-rambutan-100 inset-ring inset-ring-white/10"
                                                    prop:value=move || edit_cache_read.get()
                                                    on:input=move |ev| edit_cache_read.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <label class="flex flex-col gap-1.5">
                                                <span class="text-label-sm text-rambutan-400">"Cache write $/1M"</span>
                                                <input
                                                    type="number"
                                                    step="0.01"
                                                    min="0"
                                                    class="h-9 rounded-grape bg-longan-950 px-3 font-mono text-body-sm text-rambutan-100 inset-ring inset-ring-white/10"
                                                    prop:value=move || edit_cache_write.get()
                                                    on:input=move |ev| edit_cache_write.set(event_target_value(&ev))
                                                />
                                            </label>
                                        </div>
                                        <div class="flex items-center justify-end gap-2">
                                            <Button
                                                variant=ButtonVariant::Ghost
                                                size=ButtonSize::Small
                                                on_click=Callback::new(move |_| editing_model.set(None))
                                            >
                                                "Cancel"
                                            </Button>
                                            <Button
                                                variant=ButtonVariant::Primary
                                                size=ButtonSize::Small
                                                disabled=Signal::derive(move || pricing_saving.get())
                                                on_click=Callback::new(move |_| save_price())
                                            >
                                                {move || if pricing_saving.get() { "Saving…" } else { "Save rate" }}
                                            </Button>
                                        </div>
                                    </div>
                                </Show>

                                {if prices.is_empty() {
                                    view! {
                                        <p class="py-6 text-center text-label-sm text-rambutan-500">
                                            "No custom model prices saved yet."
                                        </p>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="flex flex-col gap-2">
                                            {prices.into_iter().map(|(model, entry)| {
                                                let edit_model = model.clone();
                                                let edit_entry = entry.clone();
                                                view! {
                                                    <div class="flex flex-wrap items-center justify-between gap-3 rounded-grape bg-longan-950/50 px-3.5 py-2.5 inset-ring inset-ring-white/5">
                                                        <div class="flex flex-wrap items-center gap-2 min-w-0">
                                                            <span class="font-mono text-label-sm text-rambutan-100">{model}</span>
                                                            {entry.alias.map(|alias| view! {
                                                                <Badge tone=BadgeTone::Info>{format!("Alias: {alias}")}</Badge>
                                                            })}
                                                            {entry.price.map(|p| view! {
                                                                <div class="flex flex-wrap items-center gap-1.5">
                                                                    <Badge tone=BadgeTone::Neutral>{format!("In ${:.2}", p.input_per_million)}</Badge>
                                                                    <Badge tone=BadgeTone::Neutral>{format!("Out ${:.2}", p.output_per_million)}</Badge>
                                                                    {(p.cache_read_per_million > 0.0).then(|| view! {
                                                                        <Badge tone=BadgeTone::Neutral>{format!("Read ${:.2}", p.cache_read_per_million)}</Badge>
                                                                    })}
                                                                    {(p.cache_write_per_million > 0.0).then(|| view! {
                                                                        <Badge tone=BadgeTone::Neutral>{format!("Write ${:.2}", p.cache_write_per_million)}</Badge>
                                                                    })}
                                                                </div>
                                                            })}
                                                        </div>
                                                        <Button
                                                            variant=ButtonVariant::Outline
                                                            size=ButtonSize::Small
                                                            on_click=Callback::new(move |_| {
                                                                start_edit_price(edit_model.clone(), Some(edit_entry.clone()));
                                                            })
                                                        >
                                                            "Edit"
                                                        </Button>
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                }}
                            </section>
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_tokens_and_usd() {
        assert_eq!(format_tokens(420), "420");
        assert_eq!(format_tokens(12_500), "12.5K");
        assert_eq!(format_tokens(3_450_000), "3.45M");
        assert_eq!(format_usd(0.0), "$0.00");
        assert_eq!(format_usd(0.0025), "$0.0025");
        assert_eq!(format_usd(14.728), "$14.73");
    }

    #[test]
    fn summarizes_usage_snapshot_totals() {
        let mut snap = UsageSnapshot::default();
        snap.by_model.insert(
            "claude-sonnet-4-6".into(),
            UsageTotal {
                turns: 4,
                unpriced_turns: 0,
                input: 10_000,
                output: 2_000,
                cache_read: 50_000,
                cache_write: 1_000,
                estimated_usd: Some(0.42),
                priced_usd: Some(0.42),
            },
        );
        snap.by_model.insert(
            "gpt-5.4".into(),
            UsageTotal {
                turns: 2,
                unpriced_turns: 1,
                input: 5_000,
                output: 1_000,
                cache_read: 0,
                cache_write: 0,
                estimated_usd: None,
                priced_usd: Some(0.18),
            },
        );
        snap.breakdown.cache_savings.estimated_usd = 0.15;

        let summary = summarize_snapshot(&snap);
        assert_eq!(summary.turns, 6);
        assert_eq!(summary.unpriced_turns, 1);
        assert_eq!(summary.total_tokens, 69_000);
        assert!(summary.has_priced);
        assert!((summary.estimated_usd - 0.60).abs() < 1e-6);
        assert!((summary.cache_savings_usd - 0.15).abs() < 1e-6);
    }
}
