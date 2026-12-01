use bruhs_models::{
    agent::{model_label, AgentProvider},
    agent_extensions::{
        usage_provider_bit, FastPricing, SharedUsageHistory, UsageEstimate, UsageHistoryBreakdown,
        UsageModelHistory, UsageSpeed, UsageTotal, ALL_USAGE_PROVIDERS,
    },
    logic::{
        context_meter::format_tokens,
        usage_dashboard::{
            cache_hit, cost_per_million, dollars, percentage, processed, ranked_models, rollup,
            row_cost, share, summary, Breakdown, Metric, ModelKey,
        },
    },
    num::ToFloatLossy as _,
};
use leptos::prelude::*;
use wasm_bindgen::JsValue;

use crate::{
    components::provider::provider_logo_src,
    ui::{
        BrandMark, Button, ButtonSize, ButtonVariant, Dialog, Icon, Menu, MenuItem, MenuSeparator,
    },
};

use super::{history_state::HistoryState, now_unix_secs};

mod chart;

#[component]
pub(super) fn HistoryControls(
    history: HistoryState,
    open_prices: Callback<Option<String>>,
) -> impl IntoView {
    let environment_menu = RwSignal::new(false);
    let provider_menu = RwSignal::new(false);
    let environment_name = move || {
        history
            .filters
            .with(|filters| match filters.environments.as_deref() {
                None => "All environments".into(),
                Some([]) => "No environments".into(),
                Some([name]) => name.clone(),
                Some(names) => format!("{} environments", names.len()),
            })
    };
    let provider_name = move || {
        history.filters.with(|filters| {
            if filters.providers == ALL_USAGE_PROVIDERS {
                return "All providers".into();
            }
            let visible: Vec<_> = AgentProvider::ALL
                .into_iter()
                .filter(|provider| filters.providers & usage_provider_bit(*provider) != 0)
                .collect();
            match visible.as_slice() {
                [] => "No providers".into(),
                [one] => one.label().into(),
                many => format!("{} providers", many.len()),
            }
        })
    };
    view! {
        <Menu open=environment_menu label="Environments"
            trigger=ViewFn::from(move || view! {
                <Button variant=ButtonVariant::Ghost size=ButtonSize::Small
                    attr:aria-expanded=move || environment_menu.get().to_string()
                    on_click=Callback::new(move |_| environment_menu.update(|open| *open = !*open))>
                    {environment_name} <Icon name="chevron-down" size=12 />
                </Button>
            })>
            <FilterChoice label="All environments" checked=Signal::derive(move || history.filters.with(|filters| filters.environments.is_none()))
                toggle=Callback::new(move |_| history.filters.update(|filters| filters.environments = filters.environments.is_none().then(Vec::new))) />
            <MenuSeparator />
            {move || {
                let mut names = history.environments();
                for name in history.filters.with(|filters| filters.environments.clone()).into_iter().flatten() {
                    if !names.contains(&name) { names.push(name); }
                }
                names.into_iter().map(move |name| {
                    let selected_name = name.clone();
                    let item_name = name.clone();
                    view! {
                        <FilterChoice label=name
                            checked=Signal::derive(move || history.filters.with(|filters| filters.environments.as_ref().is_none_or(|names| names.contains(&selected_name))))
                            toggle=Callback::new(move |_| {
                                let defaults = history.environments();
                                history.filters.update(|filters| {
                                    let mut selected = filters.environments.take().unwrap_or_else(|| defaults.clone());
                                    if let Some(index) = selected.iter().position(|choice| choice == &item_name) {
                                        selected.remove(index);
                                    } else {
                                        selected.push(item_name.clone());
                                    }
                                    filters.environments = (selected.len() != defaults.len() || !selected.iter().all(|name| defaults.contains(name))).then_some(selected);
                                });
                            }) />
                    }
                }).collect_view()
            }}
            <MenuSeparator />
            <MenuItem on_select=Callback::new(move |_| {
                environment_menu.set(false);
                open_prices.run(None);
            })>
                <Icon name="settings" size=14 />"Model prices"
            </MenuItem>
        </Menu>
        <Menu open=provider_menu label="Providers"
            trigger=ViewFn::from(move || view! {
                <Button variant=ButtonVariant::Ghost size=ButtonSize::Small
                    attr:aria-expanded=move || provider_menu.get().to_string()
                    on_click=Callback::new(move |_| provider_menu.update(|open| *open = !*open))>
                    {provider_name} <Icon name="chevron-down" size=12 />
                </Button>
            })>
            <FilterChoice label="All providers"
                checked=Signal::derive(move || history.filters.with(|filters| filters.providers == ALL_USAGE_PROVIDERS))
                toggle=Callback::new(move |_| history.filters.update(|filters| {
                    filters.providers = if filters.providers == ALL_USAGE_PROVIDERS { 0 } else { ALL_USAGE_PROVIDERS };
                })) />
            <MenuSeparator />
            {AgentProvider::ALL.into_iter().map(move |provider| {
                view! {
                    <FilterChoice label=provider.label() provider=provider
                        checked=Signal::derive(move || history.filters.with(|filters| filters.providers & usage_provider_bit(provider) != 0))
                        toggle=Callback::new(move |_| history.filters.update(|filters| filters.providers ^= usage_provider_bit(provider))) />
                }
            }).collect_view()}
        </Menu>
    }
}

#[component]
fn FilterChoice(
    #[prop(into)] label: String,
    checked: Signal<bool>,
    toggle: Callback<()>,
    #[prop(optional)] provider: Option<AgentProvider>,
) -> impl IntoView {
    view! {
        <button type="button" role="menuitemcheckbox"
            aria-checked=move || checked.get().to_string()
            class="flex min-h-control w-full items-center gap-2 rounded-seed px-2 text-left text-label-sm text-rambutan-200 hover:bg-longan-800 focus-visible:outline-2 focus-visible:outline-blueberry-400"
            on:click=move |_| toggle.run(())>
            <span class="flex size-4 shrink-0 items-center justify-center">
                <Show when=move || checked.get()><Icon name="check" size=13 class="text-blueberry-400" /></Show>
            </span>
            {provider.map(|provider| view! { <BrandMark src=provider_logo_src(provider) /> })}
            <span class="min-w-0 truncate">{label}</span>
        </button>
    }
}

#[derive(Clone)]
enum Key {
    Day(String),
    Hour(i64),
}

pub(super) struct Bucket {
    key: Key,
    pub(super) label: String,
    pub(super) axis: String,
}

impl Bucket {
    fn totals<'a>(&self, history: &'a SharedUsageHistory) -> Option<&'a UsageTotal> {
        match &self.key {
            Key::Day(day) => history.by_day.get(day),
            Key::Hour(hour) => history.by_hour.get(hour),
        }
    }

    fn provider<'a>(
        &self,
        history: &'a SharedUsageHistory,
        provider: AgentProvider,
    ) -> Option<&'a UsageTotal> {
        let providers = match &self.key {
            Key::Day(day) => history.breakdown.by_day_provider.get(day),
            Key::Hour(hour) => history.breakdown.by_hour_provider.get(hour),
        }?;
        providers.get(provider.as_str())
    }

    fn model<'a>(&self, history: &'a UsageModelHistory) -> Option<&'a UsageTotal> {
        match &self.key {
            Key::Day(day) => history.by_day.get(day),
            Key::Hour(hour) => history.by_hour.get(hour),
        }
    }
}

fn timeline(days: u16, end: Option<i64>) -> Vec<Bucket> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let format_interval = |timestamp: i64, hourly: bool| {
        let date = js_sys::Date::new(&JsValue::from_f64(timestamp.to_f64_lossy() * 1_000.));
        let month = MONTHS[usize::try_from(date.get_utc_month())
            .unwrap_or_default()
            .min(11)];
        let day = date.get_utc_date();
        let short = format!("{month} {day}");
        if hourly {
            let axis = format!("{:02}:00", date.get_utc_hours());
            Bucket {
                key: Key::Hour(timestamp),
                label: format!("{short} {axis}"),
                axis,
            }
        } else {
            let key = format!(
                "{:04}-{:02}-{day:02}",
                date.get_utc_full_year(),
                date.get_utc_month() + 1
            );
            Bucket {
                key: Key::Day(key),
                label: short.clone(),
                axis: short,
            }
        }
    };
    if days == 1 {
        let end = end.unwrap_or_else(|| now_unix_secs() + 1);
        let start = (end - 86_400).div_euclid(3600) * 3600;
        (start..end)
            .step_by(3600)
            .map(|hour| format_interval(hour, true))
            .collect()
    } else {
        let today = now_unix_secs().div_euclid(86_400) * 86_400;
        (0..days)
            .rev()
            .map(|offset| format_interval(today - i64::from(offset) * 86_400, false))
            .collect()
    }
}

fn metric_point(total: Option<&UsageTotal>, metric: Metric) -> (Option<f64>, String) {
    match (total, metric) {
        (Some(row), Metric::Cost) => (row.estimated_usd, row_cost(row)),
        (Some(row), _) => (
            Some(processed(row).to_f64_lossy()),
            processed(row).to_string(),
        ),
        (None, Metric::Cost) => (Some(0.), "$0.00".into()),
        (None, _) => (Some(0.), "0".into()),
    }
}

fn providers(history: &SharedUsageHistory, timeline: &[Bucket]) -> Vec<AgentProvider> {
    AgentProvider::ALL
        .into_iter()
        .filter(|provider| {
            timeline
                .iter()
                .any(|bucket| bucket.provider(history, *provider).is_some())
        })
        .collect()
}

fn bar_style(share: Option<f64>) -> String {
    format!("{}%", share.unwrap_or(0.).clamp(0., 1.) * 100.)
}

#[component]
pub(super) fn HistoryDashboard(
    history: HistoryState,
    metric: Metric,
    breakdown: RwSignal<Breakdown>,
    open_prices: Callback<Option<String>>,
) -> impl IntoView {
    let selected_model = RwSignal::new(None::<ModelKey>);
    view! {
        <div class="flex flex-col gap-5" data-testid="usage-history-dashboard">
            {move || {
                let loaded_at = history.loaded_at().and_then(|time| bruhs_models::logic::usage_dashboard::reading_age(time, super::now_unix_secs()));
                let report = history.report();
                let days = history.filters.with(|filters| filters.days);
                let history = &report.report;
                let bins = timeline(days, report.last_24h_ending_at);
                let provider_list = providers(history, &bins);
                let total = summary(history);
                let sessions: u64 = history.breakdown.sessions_by_provider.values().copied().fold(0, u64::saturating_add);
                let activity = activity_label(total.turns, sessions);
                let value = if total.turns == 0 { "—".into() }
                    else if metric == Metric::Cost { row_cost(&total) }
                    else { format_tokens(processed(&total)) };
                let heading = match (days == 1, metric) {
                    (true, Metric::Cost) => "Hourly estimated cost",
                    (false, Metric::Cost) => "Daily estimated cost",
                    (true, _) => "Hourly processed tokens",
                    (false, _) => "Daily processed tokens",
                };
                let period = period_label(days, &bins);
                let series = provider_list.iter().map(|&provider| chart::Series {
                    provider,
                    points: bins.iter().map(|bin| metric_point(bin.provider(history, provider), metric)).collect(),
                }).collect();
                let show_totals = total.turns > 0;
                view! {
                    {report.notices.into_iter().map(|notice| view! { <p role="status" class="text-label-sm text-rambutan-400">{notice}</p> }).collect_view()}
                    <section class="grid gap-5 min-[860px]:grid-cols-[15rem_minmax(0,1fr)]">
                        <div class="min-w-0">
                            <div class="space-y-1" aria-label="Usage summary">
                                <p class="text-label text-rambutan-400">{if metric == Metric::Cost { "Estimated API cost" } else { "Processed tokens" }}</p>
                                <div data-testid="usage-history-total" class="text-[30px] font-semibold tabular-nums text-rambutan-100">{value}</div>
                                <p class="text-label-sm text-rambutan-400">{activity}</p>
                                <p class="text-label-sm text-rambutan-400">{period}</p>
                                {(metric == Metric::Cost && total.turns > 0).then(|| view! {
                                    <p class="text-label-sm text-rambutan-400">{bruhs_models::logic::usage_dashboard::pricing_coverage(total.turns, total.unpriced_turns)}</p>
                                })}
                                {loaded_at.map(|time| view! { <p class="text-label-sm text-rambutan-400">{format!("Latest history load {time}")}</p> })}
                            </div>
                            {provider_totals(history, &bins, &provider_list, &total, metric)}
                        </div>
                        {chart::trend(heading, &bins, series, metric)}
                    </section>
                    {show_totals.then(|| totals_panel(&total, history, metric))}
                    {(metric == Metric::Cost && !history.breakdown.cli_costs.is_empty())
                        .then(|| cli_reported_costs(&history.breakdown))}
                    <section aria-label="Usage breakdown" class="flex flex-col gap-2">
                        <div class="flex items-center justify-between gap-2">
                            <h2 class="text-label font-semibold text-rambutan-100">"Breakdown"</h2>
                            <div role="group" aria-label="Time or model" class="inline-flex rounded-grape bg-longan-900 p-0.5">
                                {[Breakdown::Model, Breakdown::Day].into_iter().map(|choice| view! {
                                    <button type="button"
                                        class=move || if choice == breakdown.get() {
                                            "min-h-control-sm rounded-seed bg-longan-700 px-2 text-label-sm text-rambutan-100"
                                        } else {
                                            "min-h-control-sm rounded-seed px-2 text-label-sm text-rambutan-400 hover:text-rambutan-100"
                                        }
                                        aria-pressed=move || (breakdown.get() == choice).to_string()
                                        on:click=move |_| breakdown.set(choice)>
                                        {choice.label(days == 1)}
                                    </button>
                                }).collect_view()}
                            </div>
                        </div>
                        {if breakdown.get() == Breakdown::Model {
                            model_table(history, &total, &report.local_unpriced_models, metric, selected_model, open_prices).into_any()
                        } else {
                            time_table(history, &bins, &provider_list, days == 1, metric).into_any()
                        }}
                    </section>
                    {(report.imported_records > 0).then(|| view! {
                        <p class="text-label-sm text-rambutan-400">{format!("{} CLI history records are tracked separately.", report.imported_records)}</p>
                    })}
                }
            }}
        </div>
        <Dialog open=Signal::derive(move || selected_model.with(Option::is_some))
            on_close=Callback::new(move |_| selected_model.set(None)) label="Model usage"
            max_width="max-w-2xl">
            {move || selected_model.get().and_then(|key| {
                let report = history.report();
                let days = history.filters.with(|filters| filters.days);
                let entry = ranked_models(&report.report, metric).into_iter()
                    .find(|row| row.provider == key.provider && row.model == key.model)?;
                let can_price = report.local_unpriced_models.contains(entry.model);
                let has_cost = entry.total.priced_subtotal().is_some();
                let trend_metric = if has_cost { metric } else { Metric::Tokens };
                let cost_share = share(entry.total, &summary(&report.report), Metric::Cost)
                    .map(|amount| format!(" · {} of cost", percentage(amount))).unwrap_or_default();
                let bins = timeline(days, report.last_24h_ending_at);
                let period = period_label(days, &bins);
                let stats = [
                    ("Estimated cost", Some(row_cost(entry.total))),
                    ("Processed tokens", Some(format_tokens(processed(entry.total)))),
                    ("Per 1M tokens", cost_per_million(entry.total).map(dollars)),
                    ("Cache hit", cache_hit(entry.total).map(percentage)),
                ];
                let name = model_label(entry.model);
                let model = key.model;
                let provider = entry.provider;
                let detail = entry.detail;
                Some(view! {
                    <div class="flex items-start justify-between gap-3 border-b border-longan-700 p-4">
                        <div class="min-w-0">
                            <div class="flex items-center gap-2 text-label font-semibold text-rambutan-100">
                                <BrandMark src=provider_logo_src(provider) />{name}
                            </div>
                            <p class="mt-1 text-label-sm text-rambutan-400">{format!("{}{cost_share} · {period}", provider.label())}</p>
                        </div>
                        <Button variant=ButtonVariant::Ghost size=ButtonSize::Small
                            on_click=Callback::new(move |_| selected_model.set(None))>"Close"</Button>
                    </div>
                    <div class="flex max-h-[70vh] flex-col gap-4 overflow-auto p-4" data-testid="usage-model-detail">
                        <dl class="grid grid-cols-2 gap-3 sm:grid-cols-4">
                            {stats.into_iter().filter_map(|(label, value)| Some(stat(label, value?))).collect_view()}
                        </dl>
                        {can_price.then(|| view! {
                            <div class="flex items-center justify-between gap-3">
                                <p class="text-label-sm text-rambutan-400">"Some usage is unpriced."</p>
                                <Button variant=ButtonVariant::Outline size=ButtonSize::Small on_click=Callback::new(move |_| {
                                    selected_model.set(None);
                                    open_prices.run(Some(model.clone()));
                                })>"Set price"</Button>
                            </div>
                        })}
                        {detail.map(|detail| {
                            let series = vec![chart::Series {
                                provider,
                                points: bins.iter().map(|bin| metric_point(bin.model(detail), trend_metric)).collect(),
                            }];
                            chart::trend(if trend_metric == Metric::Cost { "Cost trend" } else { "Token trend" }, &bins, series, trend_metric)
                        })}
                        {detail.is_none().then(|| view! { <p class="text-label-sm text-rambutan-400">"Model trends are unavailable for this report."</p> })}
                        <div class="grid gap-4 sm:grid-cols-2">
                            {detail.filter(|_| has_cost).map(|detail| cost_types(&detail.cost_by_type))}
                            {token_types(entry.total)}
                            {detail.and_then(|detail| speed_types(&detail.cost_by_speed, &detail.fast_pricing))}
                        </div>
                    </div>
                })
            })}
        </Dialog>
    }
}

fn period_label(days: u16, bins: &[Bucket]) -> String {
    if days == 1 {
        return "Rolling 24 hours (UTC)".into();
    }
    let Some((first, last)) = bins.first().zip(bins.last()) else {
        return String::new();
    };
    format!("{} – {} (UTC)", first.label, last.label)
}

fn stat(label: &'static str, value: String) -> impl IntoView {
    view! {
        <div class="min-w-0">
            <dt class="text-label-sm text-rambutan-400">{label}</dt>
            <dd class="mt-0.5 text-label font-semibold tabular-nums text-rambutan-100">{value}</dd>
        </div>
    }
}

fn activity_label(turns: u64, sessions: u64) -> String {
    match sessions {
        0 if turns == 1 => "1 turn".into(),
        0 => format!("{turns} turns"),
        1 => "1 session".into(),
        _ => format!("{sessions} sessions"),
    }
}

fn provider_totals(
    history: &SharedUsageHistory,
    bins: &[Bucket],
    providers: &[AgentProvider],
    total: &UsageTotal,
    metric: Metric,
) -> impl IntoView {
    let mut providers: Vec<_> = providers
        .iter()
        .map(|&provider| {
            (
                provider,
                rollup(
                    bins.iter()
                        .filter_map(|bin| bin.provider(history, provider)),
                ),
            )
        })
        .collect();
    providers.sort_by(|(_, a), (_, b)| {
        if metric == Metric::Cost {
            b.priced_subtotal()
                .unwrap_or(-1.)
                .total_cmp(&a.priced_subtotal().unwrap_or(-1.))
        } else {
            processed(b).cmp(&processed(a))
        }
    });
    view! {
        <div class="mt-3 flex flex-col">
            {providers.into_iter().map(|(provider, row)| {
                let count = history.breakdown.sessions_by_provider.get(provider.as_str()).copied().unwrap_or_default();
                let activity = activity_label(row.turns, count);
                let cost = row_cost(&row);
                let tokens = format_tokens(processed(&row));
                let (amount, context, metric_name) = if metric == Metric::Cost {
                    (cost, format!("{tokens} tokens"), "cost")
                } else {
                    (tokens, cost, "tokens")
                };
                let share = share(&row, total, metric).map(|share| format!("{} {metric_name}", percentage(share)));
                view! {
                    <div class="border-t border-longan-800 py-2">
                        <div class="flex items-center gap-2 text-label-sm">
                            <span class=format!("h-0.5 w-3 shrink-0 rounded-full {}", chart::swatch(provider))></span>
                            <BrandMark src=provider_logo_src(provider) />
                            <span class="min-w-0 flex-1 truncate text-rambutan-300">{provider.label()}</span>
                            <span class="font-semibold tabular-nums text-rambutan-100">{amount}</span>
                        </div>
                        <p class="mt-1 flex flex-wrap gap-x-2 text-label-sm text-rambutan-400">
                            <span>{activity}</span>
                            {share.map(|share| view! { <span>{share}</span> })}
                            <span>{context}</span>
                        </p>
                    </div>
                }
            }).collect_view()}
        </div>
    }
}

fn totals_panel(total: &UsageTotal, history: &SharedUsageHistory, metric: Metric) -> impl IntoView {
    let cached = total.cache_read.saturating_add(total.cache_write);
    let savings = if cached == 0 {
        "$0.00".into()
    } else if history.breakdown.cache_savings.priced_tokens == 0 {
        "Unavailable".into()
    } else {
        dollars(history.breakdown.cache_savings.estimated_usd)
    };
    let partial_cache = history.breakdown.cache_savings.priced_tokens > 0
        && history.breakdown.cache_savings.priced_tokens < cached;
    let stats = [
        ("Processed tokens", format_tokens(processed(total))),
        ("Cached input", format_tokens(cached)),
        ("Uncached input", format_tokens(total.input)),
        ("Output", format_tokens(total.output)),
        ("Est. cache savings", savings),
    ];
    let type_breakdown = if metric == Metric::Cost {
        cost_types(&history.breakdown.cost_by_type).into_any()
    } else {
        token_types(total).into_any()
    };
    let speed_breakdown = (metric == Metric::Cost)
        .then(|| {
            speed_types(
                &history.breakdown.cost_by_speed,
                &history.breakdown.fast_pricing,
            )
        })
        .flatten();
    let type_columns = if speed_breakdown.is_some() {
        "min-[870px]:grid-cols-2"
    } else {
        ""
    };
    view! {
        <section class="border-t border-longan-800 pt-4" aria-label="Totals">
            <h2 class="mb-2 text-label font-semibold text-rambutan-100">"Totals"</h2>
            <dl class="grid grid-cols-2 gap-x-5 gap-y-3 min-[820px]:grid-cols-5">
                {stats.into_iter().map(|(label, value)| stat(label, value)).collect_view()}
            </dl>
            {partial_cache.then(|| view! { <p class="mt-1 text-label-sm text-rambutan-400">"Cache savings cover priced tokens only."</p> })}
        </section>
        <div class=format!("grid gap-4 border-t border-longan-800 pt-4 {type_columns}")>
            {type_breakdown}
            {speed_breakdown}
        </div>
    }
}

fn cli_reported_costs(breakdown: &UsageHistoryBreakdown) -> impl IntoView {
    let rows = AgentProvider::ALL
        .into_iter()
        .filter_map(|provider| {
            let cost = breakdown.cli_costs.get(provider.as_str())?;
            let amount = dollars(cost.usd);
            let runs = if cost.runs == 1 {
                "1 run".into()
            } else {
                format!("{} runs", cost.runs)
            };
            Some(view! {
                <li class="flex flex-wrap items-center gap-2 text-label-sm text-rambutan-300">
                    <BrandMark src=provider_logo_src(provider) />
                    <span>{provider.label()}</span>
                    <span class="text-rambutan-400">{runs}</span>
                    <span class="tabular-nums text-rambutan-100">{amount}</span>
                </li>
            })
        })
        .collect_view();
    view! {
        <section class="space-y-2 border-t border-longan-800 pt-4" data-testid="usage-cli-reported-cost">
            <h2 class="text-label font-semibold text-rambutan-100">"CLI-reported cost"</h2>
            <p class="text-label-sm text-rambutan-400">"API-equivalent amounts. Subscription billing is separate."</p>
            <ul class="space-y-1">{rows}</ul>
        </section>
    }
}

fn speed_types(
    speed: &std::collections::BTreeMap<UsageSpeed, f64>,
    fast: &FastPricing,
) -> Option<impl IntoView> {
    let parts = [
        (
            "Standard",
            speed.get(&UsageSpeed::Standard).copied().unwrap_or(0.),
            "bg-blueberry-400",
        ),
        (
            "Fast",
            speed.get(&UsageSpeed::Fast).copied().unwrap_or(0.),
            "bg-pandan-400",
        ),
        (
            "Unknown",
            speed.get(&UsageSpeed::Unknown).copied().unwrap_or(0.),
            "bg-rambutan-400",
        ),
    ];
    let premium = (fast.tier_priced_turns > 0)
        .then(|| format!("Est. fast premium {}", dollars(fast.premium_usd)));
    (parts[1].1 > 0. || premium.is_some())
        .then(|| segments("Cost by speed", parts, dollars, premium))
}

fn cost_types(costs: &UsageEstimate) -> impl IntoView {
    segments(
        "Cost by type",
        [
            ("Input", costs.input, "bg-blueberry-400"),
            ("Cache read", costs.cache_read, "bg-mangosteen-400"),
            ("Cache write", costs.cache_write, "bg-durian-400"),
            ("Output", costs.output, "bg-pandan-400"),
        ],
        dollars,
        None,
    )
}

fn token_types(tokens: &UsageTotal) -> impl IntoView {
    use bruhs_models::num::ToIntSaturating as _;
    segments(
        "Tokens by type",
        [
            ("Input", tokens.input.to_f64_lossy(), "bg-blueberry-400"),
            (
                "Cache read",
                tokens.cache_read.to_f64_lossy(),
                "bg-mangosteen-400",
            ),
            (
                "Cache write",
                tokens.cache_write.to_f64_lossy(),
                "bg-durian-400",
            ),
            ("Output", tokens.output.to_f64_lossy(), "bg-pandan-400"),
        ],
        |value| format_tokens(value.to_u64_saturating()),
        None,
    )
}

fn segments<const N: usize>(
    heading: &'static str,
    parts: [(&'static str, f64, &'static str); N],
    format: fn(f64) -> String,
    aside: Option<String>,
) -> impl IntoView {
    let parts: Vec<_> = parts
        .into_iter()
        .filter(|(_, value, _)| *value > 0. && value.is_finite())
        .collect();
    let total: f64 = parts.iter().map(|(_, value, _)| *value).sum();
    view! {
        <section class="min-w-0" aria-label=heading>
            <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-label font-semibold text-rambutan-100">{heading}</h2>
                {aside.map(|aside| view! { <span class="text-label-sm text-rambutan-400">{aside}</span> })}
            </div>
            {if parts.is_empty() {
                view! { <p class="text-label-sm text-rambutan-400">"No usage in this period."</p> }.into_any()
            } else {
                view! {
                    <div aria-hidden="true" class="flex h-1.5 overflow-hidden rounded-full bg-longan-700">
                        {parts.iter().map(|(_, value, color)| {
                            view! { <span class=*color style:width=bar_style(Some(value / total))></span> }
                        }).collect_view()}
                    </div>
                    <div class="mt-2 flex flex-wrap gap-x-3 gap-y-1 text-label-sm text-rambutan-400">
                        {parts.into_iter().map(|(label, value, color)| view! {
                            <span class="inline-flex items-center gap-1.5">
                                <span class=format!("size-2 rounded-full {color}")></span>
                                {label}<span class="tabular-nums text-rambutan-100">{format(value)}</span>
                            </span>
                        }).collect_view()}
                    </div>
                }.into_any()
            }}
        </section>
    }
}

fn model_table(
    history: &SharedUsageHistory,
    total: &UsageTotal,
    local_unpriced: &std::collections::BTreeSet<String>,
    metric: Metric,
    selected: RwSignal<Option<ModelKey>>,
    open_prices: Callback<Option<String>>,
) -> impl IntoView {
    let rows = ranked_models(history, metric);
    let peak = rows.first().map(|row| row.total);
    view! {
        <table class="w-full table-fixed text-label-sm tabular-nums" data-testid="usage-model-breakdown">
            <thead class="border-b border-longan-700 text-rambutan-400">
                <tr>
                    <th scope="col" class="w-8 py-2 pl-2 text-left font-normal">"#"</th>
                    <th scope="col" class="py-2 text-left font-normal">"Model"</th>
                    <th scope="col" class="w-24 px-2 text-right font-normal">"Cost"</th>
                    <th scope="col" class="hidden w-20 px-2 text-right font-normal sm:table-cell">"Share"</th>
                    <th scope="col" class="w-[4.25rem] px-2 text-right font-normal sm:w-24">"Tokens"</th>
                </tr>
            </thead>
            <tbody>
                {if rows.is_empty() {
                    view! { <tr><td colspan="5" class="py-6 text-center text-rambutan-400">"No activity in this period."</td></tr> }.into_any()
                } else {
                    rows.into_iter().enumerate().map(|(index, row)| {
                        let model = row.key();
                        let price_id = model.model.clone();
                        let name = model_label(row.model);
                        let aria = format!("View usage for {name}");
                        let bar = peak.and_then(|peak| share(row.total, peak, metric));
                        let share = share(row.total, total, metric);
                        let cost = row_cost(row.total);
                        let can_price = local_unpriced.contains(row.model) && row.total.priced_subtotal().is_none();
                        view! {
                            <tr class="border-b border-longan-800 hover:bg-longan-900/50">
                                <td class="py-2 pl-2 align-middle text-rambutan-400">{index + 1}</td>
                                <td class="min-w-0 py-1">
                                    <button type="button" aria-label=aria
                                        class="flex min-h-control-sm w-full items-center gap-2 rounded-seed px-1 text-left text-rambutan-100 focus-visible:outline-2 focus-visible:outline-blueberry-400"
                                        on:click=move |_| selected.set(Some(model.clone()))>
                                        <BrandMark src=provider_logo_src(model.provider) />
                                        <span class="min-w-0 truncate">{name}</span>
                                    </button>
                                    <div aria-hidden="true" class="mx-1 mb-1 h-0.5 overflow-hidden rounded-full bg-longan-800">
                                        <div class=format!("h-full {}", chart::swatch(row.provider)) style:width=bar_style(bar)></div>
                                    </div>
                                </td>
                                <td class="px-2 text-right text-rambutan-100">
                                    {if can_price {
                                        view! { <Button variant=ButtonVariant::Ghost size=ButtonSize::Small class="whitespace-nowrap"
                                            on_click=Callback::new(move |_| open_prices.run(Some(price_id.clone())))>"Set price"</Button> }.into_any()
                                    } else { cost.into_any() }}
                                </td>
                                <td class="hidden px-2 text-right text-rambutan-400 sm:table-cell">{share.map_or_else(|| "—".into(), percentage)}</td>
                                <td class="px-2 text-right text-rambutan-400">{format_tokens(processed(row.total))}</td>
                            </tr>
                        }
                    }).collect_view().into_any()
                }}
            </tbody>
        </table>
    }
}

fn time_table(
    history: &SharedUsageHistory,
    bins: &[Bucket],
    providers: &[AgentProvider],
    hourly: bool,
    metric: Metric,
) -> impl IntoView {
    let rows: Vec<_> = bins
        .iter()
        .rev()
        .filter_map(|bin| bin.totals(history).map(|total| (bin, total)))
        .collect();
    let value = |row: &UsageTotal| {
        if metric == Metric::Cost {
            row_cost(row)
        } else {
            format_tokens(processed(row))
        }
    };
    view! {
        <div class="overflow-x-auto" tabindex="0" role="region" aria-label="Usage breakdown by time">
            <table class="w-full min-w-max text-label-sm tabular-nums" data-testid="usage-time-breakdown">
                <thead class="border-b border-longan-700 text-rambutan-400">
                    <tr>
                        <th scope="col" class="min-w-24 py-2 pl-2 text-left font-normal">{if hourly { "Hour (UTC)" } else { "Day" }}</th>
                        {providers.iter().map(|&provider| view! {
                            <th scope="col" class="px-3 text-right font-normal">
                                <span class="inline-flex items-center gap-1.5"><BrandMark src=provider_logo_src(provider) />{provider.label()}</span>
                            </th>
                        }).collect_view()}
                        <th scope="col" class="px-3 text-right font-normal">"Total"</th>
                        <th scope="col" class="px-2 text-right font-normal">{if metric == Metric::Cost { "Tokens" } else { "Cost" }}</th>
                    </tr>
                </thead>
                <tbody>
                    {if rows.is_empty() {
                        view! { <tr><td colspan={providers.len()+3} class="py-6 text-center text-rambutan-400">"No activity in this period."</td></tr> }.into_any()
                    } else {
                        rows.into_iter().map(|(bin,total)| view! {
                            <tr class="border-b border-longan-800">
                                <td class="py-2 pl-2 text-rambutan-200">{bin.label.clone()}</td>
                                {providers.iter().map(|&provider| view! {
                                    <td class="px-3 text-right text-rambutan-400">{bin.provider(history,provider).map_or_else(|| "—".into(), value)}</td>
                                }).collect_view()}
                                <td class="px-3 text-right text-rambutan-100">{value(total)}</td>
                                <td class="px-2 text-right text-rambutan-400">{if metric == Metric::Cost { format_tokens(processed(total)) } else { row_cost(total) }}</td>
                            </tr>
                        }).collect_view().into_any()
                    }}
                </tbody>
            </table>
        </div>
    }
}
