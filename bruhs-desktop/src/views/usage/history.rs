use super::*;
use bruhs_models::{
    agent_extensions::{
        SharedUsageHistory, UsageHistoryBreakdown, UsageModelHistory, UsageSpeed, UsageTotal,
    },
    logic::{
        context_meter::format_tokens,
        usage_dashboard::{
            cache_hit, cost_per_million, dollars, percentage, processed, ranked_models, row_cost,
            share, summary as report_total,
        },
    },
    num::{ToFloatLossy as _, ToIntSaturating as _},
};
use bruhs_time::Timestamp;
use bruhs_ui::line_chart::line_swatch;
use std::collections::BTreeMap;

mod chart;

pub(super) use bruhs_models::logic::usage_dashboard::Breakdown;

#[derive(Default)]
struct PeriodTotal {
    turns: u64,
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    unpriced_buckets: usize,
    priced_buckets: usize,
    priced_usd: f64,
}

impl PeriodTotal {
    fn add(&mut self, day: &UsageTotal) {
        self.turns = self.turns.saturating_add(day.turns);
        self.input = self.input.saturating_add(day.input);
        self.output = self.output.saturating_add(day.output);
        self.cache_read = self.cache_read.saturating_add(day.cache_read);
        self.cache_write = self.cache_write.saturating_add(day.cache_write);
        if day.unpriced_turns > 0 {
            self.unpriced_buckets += 1;
        }
        if let Some(cost) = day.priced_subtotal() {
            self.priced_usd += cost;
            self.priced_buckets += 1;
        }
    }

    fn tokens(&self) -> u64 {
        tokens(self.input, self.output, self.cache_read, self.cache_write)
    }
}

fn tokens(input: u64, output: u64, read: u64, write: u64) -> u64 {
    input
        .saturating_add(output)
        .saturating_add(read)
        .saturating_add(write)
}

struct Bucket<'a> {
    label: String,
    axis_label: String,
    key: BucketKey,
    total: Option<&'a UsageTotal>,
    providers: Option<&'a BTreeMap<String, UsageTotal>>,
}

enum BucketKey {
    Day(String),
    Hour(i64),
}

impl Bucket<'_> {
    fn provider(&self, provider: AgentProvider) -> Option<&UsageTotal> {
        self.providers?.get(provider.as_str())
    }

    fn model<'a>(&self, model: &'a UsageModelHistory) -> Option<&'a UsageTotal> {
        match &self.key {
            BucketKey::Day(day) => model.by_day.get(day),
            BucketKey::Hour(hour) => model.by_hour.get(hour),
        }
    }
}

fn timeline(
    snapshot: &SharedUsageHistory,
    period: Period,
    hourly_end: Option<i64>,
) -> (Vec<Bucket<'_>>, String) {
    if let Some(end) = hourly_end {
        let start = end - 86_400;
        let first_hour = start.div_euclid(3600) * 3600;
        let buckets = (first_hour..end)
            .step_by(3600)
            .filter_map(|hour| {
                let date = Timestamp::from_secs(hour)?;
                Some(Bucket {
                    label: date.format("%b %-d %H:%M").to_string(),
                    axis_label: date.format("%H:%M").to_string(),
                    key: BucketKey::Hour(hour),
                    total: snapshot.by_hour.get(&hour),
                    providers: snapshot.breakdown.by_hour_provider.get(&hour),
                })
            })
            .collect();
        return (buckets, "Rolling 24 hours (UTC)".into());
    }
    let Period::Days(days) = period else {
        return (vec![], String::new());
    };
    let today = Timestamp::now().date();
    let buckets: Vec<_> = (0..u64::from(days))
        .rev()
        .filter_map(|offset| today.checked_sub_days(offset))
        .map(|day| {
            let key = day.to_string();
            let label = day.format("%b %-d").to_string();
            Bucket {
                axis_label: label.clone(),
                label,
                total: snapshot.by_day.get(&key),
                providers: snapshot.breakdown.by_day_provider.get(&key),
                key: BucketKey::Day(key),
            }
        })
        .collect();
    let label = buckets.first().map_or_else(String::new, |first| {
        format!("{} – {} (UTC)", first.label, today.format("%b %-d"))
    });
    (buckets, label)
}

fn activity_label(turns: u64, sessions: u64, detailed: bool) -> String {
    match (sessions, detailed) {
        (0, true) => format!(
            "{turns} measured {}",
            if turns == 1 { "turn" } else { "turns" }
        ),
        (0, false) => format!("{turns} {}", if turns == 1 { "turn" } else { "turns" }),
        (_, true) => format!(
            "{sessions} recorded {}",
            if sessions == 1 { "session" } else { "sessions" }
        ),
        (_, false) => format!(
            "{sessions} {}",
            if sessions == 1 { "session" } else { "sessions" }
        ),
    }
}

fn provider_summaries(
    timeline: &[Bucket<'_>],
    providers: &[AgentProvider],
    sessions: &BTreeMap<String, u64>,
    estimated_cost: Option<f64>,
    token_total: u64,
) -> impl IntoElement {
    let cost = estimated_cost.is_some();
    let mut totals: Vec<_> = providers
        .iter()
        .map(|&provider| {
            let mut total = PeriodTotal::default();
            for row in timeline
                .iter()
                .filter_map(|bucket| bucket.provider(provider))
            {
                total.add(row);
            }
            (provider, total)
        })
        .collect();
    if cost {
        totals.sort_by(|(_, a), (_, b)| b.priced_usd.total_cmp(&a.priced_usd));
    } else {
        totals.sort_by_key(|(_, total)| std::cmp::Reverse(total.tokens()));
    }
    div()
        .id("usage-provider-summaries")
        .debug_selector(|| "usage-provider-summaries".into())
        .flex()
        .flex_col()
        .gap_1()
        .children(totals.into_iter().map(|(provider, total)| {
            let priced = if total.priced_buckets == 0 {
                "Unpriced".into()
            } else {
                dollars(total.priced_usd)
            };
            let partial = total.unpriced_buckets > 0 && total.priced_buckets > 0;
            let amount = if cost {
                priced.clone()
            } else {
                format_tokens(total.tokens())
            };
            let activity = activity_label(
                total.turns,
                sessions.get(provider.as_str()).copied().unwrap_or_default(),
                false,
            );
            let share = estimated_cost
                .filter(|estimate| *estimate > 0. && total.priced_buckets > 0)
                .map(|estimate| format!("{:.1}% cost", 100. * (total.priced_usd / estimate)));
            let share = share.or_else(|| {
                (!cost && token_total > 0).then(|| {
                    let share =
                        percentage(total.tokens().to_f64_lossy() / token_total.to_f64_lossy());
                    format!("{share} tokens")
                })
            });
            let other_amount = if cost {
                format!("{} tokens", format_tokens(total.tokens()))
            } else if partial {
                format!("≥{priced}")
            } else {
                priced
            };
            let metadata = |value| muted(value).text_size(px(11.)).line_height(px(15.));
            let partial = cost && partial;
            let amount_label = if partial {
                format!("{amount}, priced turns only")
            } else {
                amount.clone()
            };
            div()
                .flex()
                .flex_col()
                .pt_1()
                .border_t_1()
                .border_color(theme::longan_800())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(line_swatch(chart::provider_color(provider)))
                        .child(provider_mark(provider))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(muted(provider.label()).truncate()),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "usage-provider-cost-{}",
                                    provider.as_str()
                                )))
                                .role(Role::Label)
                                .aria_label(amount_label.clone())
                                .text_size(px(12.))
                                .font_features(theme::tabular_nums())
                                .flex_none()
                                .when(partial, |el| {
                                    el.tooltip(move |window, cx| {
                                        bruhs_ui::tooltip::Tooltip::new(amount_label.clone())
                                            .build(window, cx)
                                    })
                                })
                                .child(if partial {
                                    format!("≥{amount}")
                                } else {
                                    amount
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x_2()
                        .child(metadata(activity))
                        .children(share.map(metadata))
                        .child(metadata(other_amount)),
                )
        }))
}

impl UsageWindow {
    pub(super) fn render_history(
        &mut self,
        narrow: bool,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> Div {
        let cost = self.view == View::Cost;
        let content = div()
            .flex()
            .flex_col()
            .gap_5()
            .children(self.history.error.clone().map(muted));
        let Some(data) = &self.history.data else {
            return content;
        };
        let content = content.children(data.notices.iter().cloned().map(muted));
        if !data.has_source {
            return content;
        }
        let snapshot = &data.report;
        let coverage = report_total(snapshot);

        let hourly = data.last_24h_ending_at.is_some();
        let (timeline, period_label) = timeline(snapshot, self.period, data.last_24h_ending_at);
        let providers: Vec<_> = AgentProvider::ALL
            .into_iter()
            .filter(|provider| {
                timeline
                    .iter()
                    .any(|bucket| bucket.provider(*provider).is_some())
            })
            .collect();
        let mut total = PeriodTotal::default();
        for bucket in &timeline {
            if let Some(row) = bucket.total {
                total.add(row);
            }
        }
        let (value, amount) = if total.turns == 0 {
            (None, "—".into())
        } else if !cost {
            (
                Some(total.tokens().to_f64_lossy()),
                format_tokens(total.tokens()),
            )
        } else if snapshot.breakdown.cost_by_speed.is_empty() {
            (None, "Unpriced".into())
        } else {
            let estimate = snapshot.breakdown.cost_by_type.total();
            (Some(estimate), dollars(estimate))
        };
        let amount = self.history_total.render(
            "usage-history-total",
            value,
            amount,
            |value| {
                if cost {
                    dollars(value)
                } else {
                    format_tokens(value.round().to_u64_saturating())
                }
            },
            window,
            cx,
        );
        let mut summary = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(title(if cost {
                "Estimated API cost"
            } else {
                "Processed tokens"
            }))
            .child(figure(amount))
            .child(muted(activity_label(
                total.turns,
                snapshot
                    .breakdown
                    .sessions_by_provider
                    .values()
                    .copied()
                    .fold(0, u64::saturating_add),
                true,
            )))
            .child(muted(period_label));
        if cost && coverage.turns > 0 {
            summary = summary.child(muted(
                bruhs_models::logic::usage_dashboard::pricing_coverage(
                    coverage.turns,
                    coverage.unpriced_turns,
                ),
            ));
        }
        if let Some(time) = self.history.loaded_at.and_then(|time| {
            bruhs_models::logic::usage_dashboard::reading_age(
                time,
                bruhs_time::Timestamp::now().as_secs(),
            )
        }) {
            summary = summary.child(muted(format!("Latest history load {time}")));
        }
        let providers_summary = provider_summaries(
            &timeline,
            &providers,
            &snapshot.breakdown.sessions_by_provider,
            cost.then(|| snapshot.breakdown.cost_by_type.total()),
            total.tokens(),
        );
        let chart = chart::render(&timeline, &providers, cost, hourly, narrow);
        let overview = if narrow {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(summary)
                .child(chart)
                .child(providers_summary)
        } else {
            div()
                .flex()
                .gap_4()
                .child(
                    div()
                        .w(px(244.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(summary)
                        .child(providers_summary),
                )
                .child(chart)
        };
        let summary_tokens = report_total(snapshot);
        content
            .child(overview)
            .when(total.turns > 0, |el| {
                el.child(cost_totals(&total, &snapshot.breakdown))
            })
            .when(cost && total.turns > 0, |el| {
                el.child(cost_breakdowns(&snapshot.breakdown, narrow))
                    .when(!snapshot.breakdown.cli_costs.is_empty(), |el| {
                        el.child(cli_reported_costs(&snapshot.breakdown))
                    })
            })
            .when(!cost && total.turns > 0, |el| {
                el.child(token_breakdown(&summary_tokens))
            })
            .child(self.render_breakdown(snapshot, &timeline, &providers, cost, narrow, cx))
            .when(data.imported_records != 0, |el| {
                el.child(muted(format!(
                    "{} CLI history records are tracked separately.",
                    data.imported_records
                )))
            })
    }

    fn render_breakdown(
        &self,
        snapshot: &SharedUsageHistory,
        timeline: &[Bucket<'_>],
        providers: &[AgentProvider],
        cost: bool,
        narrow: bool,
        cx: &Context<'_, Self>,
    ) -> Div {
        let columns = self.breakdown;
        let section = div().flex().flex_col().gap_2().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(title("Breakdown"))
                .child({
                    const CHOICES: [Breakdown; 2] = [Breakdown::Model, Breakdown::Day];
                    let hourly = self.period == Period::Last24h;
                    let view = cx.entity().downgrade();
                    bruhs_ui::tabs::Tabs::new(
                        "usage-breakdown",
                        "Breakdown",
                        bruhs_ui::tabs::TabStyle::Segmented,
                        CHOICES
                            .iter()
                            .position(|choice| *choice == columns)
                            .unwrap_or(0),
                    )
                    .items(CHOICES.map(|choice| {
                        let label = choice.label(hourly);
                        bruhs_ui::tabs::TabItem::new(
                            SharedString::from(format!("usage-breakdown-{label}")),
                            label,
                        )
                        .debug_selector(format!("usage-breakdown-{label}"))
                        .child(label)
                    }))
                    .on_select(move |index, _, cx| {
                        if let Some(&choice) = CHOICES.get(index) {
                            view.update(cx, |view, cx| {
                                view.breakdown = choice;
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                }),
        );
        let models = columns == Breakdown::Model;
        if !models {
            return section.child(time_breakdown(
                timeline,
                providers,
                self.period == Period::Last24h,
                cost,
                narrow,
            ));
        }
        let rows = ranked_models(snapshot, self.view);
        let total = report_total(snapshot);
        let peak = rows.first().map(|row| row.total);
        if rows.is_empty() {
            return section.child(muted("No activity in this period."));
        }
        section
            .child(model_row(
                narrow,
                true,
                muted("#"),
                muted("Model"),
                muted("Cost"),
                muted("Share"),
                muted("Tokens"),
            ))
            .children(rows.into_iter().enumerate().map(|(index, entry)| {
                let bar = peak.and_then(|peak| share(entry.total, peak, self.view));
                let value = share(entry.total, &total, self.view);
                let key = entry.key();
                let can_price = self
                    .history
                    .data
                    .as_ref()
                    .is_some_and(|data| data.local_unpriced_models.contains(entry.model));
                let model = key.model.clone();
                let provider = key.provider;
                let provider_name = bruhs_models::agent::model_label(&model);
                let display = provider_name.clone();
                let details = on_press_view(
                    web_button(
                        SharedString::from(format!("usage-model-{}-{model}", provider.as_str())),
                        WebButtonVariant::Ghost,
                        WebButtonSize::Small,
                        ButtonState::Enabled,
                    )
                    .w_full()
                    .min_w_0()
                    .justify_start()
                    .px(px(6.))
                    .gap_2()
                    .aria_label(format!("View usage for {provider_name}"))
                    .child(provider_mark(provider))
                    .child(div().min_w_0().truncate().child(display)),
                    cx,
                    move |this, window, cx| this.open_model_detail(key.clone(), window, cx),
                );
                let name = div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(details)
                    .child(share_bar(bar, chart::provider_color(provider)));
                let cost_cell = if can_price && entry.total.priced_subtotal().is_none() {
                    Self::button(
                        SharedString::from(format!("usage-set-price-{model}")),
                        "Set price",
                        WebButtonVariant::Ghost,
                        false,
                        cx,
                        move |this, window, cx| {
                            this.open_model_prices(Some(model.clone()), window, cx)
                        },
                    )
                    .aria_label(format!("Set price for {}", entry.model))
                    .into_any_element()
                } else {
                    title(row_cost(entry.total)).into_any_element()
                };
                model_row(
                    narrow,
                    false,
                    muted((index + 1).to_string()),
                    name,
                    cost_cell,
                    muted(value.map_or_else(|| "—".into(), percentage)),
                    muted(format_tokens(processed(entry.total))),
                )
            }))
    }

    fn open_model_detail(
        &mut self,
        model: ModelKey,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_filter = None;
        self.detail_origin = window.focused(cx);
        self.detail = Some(model);
        self.detail_scroll.set_offset(Point::default());
        let focus = self.detail_focus.clone();
        cx.defer_in(window, move |_, window, cx| focus.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_model_detail(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.detail = None;
        let focus = self
            .detail_origin
            .take()
            .unwrap_or_else(|| self.usage_focus.clone());
        cx.defer_in(window, move |_, window, cx| focus.focus(window, cx));
        cx.notify();
    }

    pub(super) fn render_model_detail(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let key = self.detail.as_ref()?;
        let data = self.history.data.as_ref()?;
        let entry = ranked_models(&data.report, self.view)
            .into_iter()
            .find(|row| row.provider == key.provider && row.model == key.model)?;
        let name = bruhs_models::agent::model_label(entry.model);
        let can_price = data.local_unpriced_models.contains(entry.model);
        let has_cost = entry.total.priced_subtotal().is_some();
        let cost_share = share(entry.total, &report_total(&data.report), View::Cost)
            .map(|value| format!(" · {} of cost", percentage(value)))
            .unwrap_or_default();
        let model = key.model.clone();
        let values = [
            ("Estimated cost", Some(row_cost(entry.total))),
            (
                "Processed tokens",
                Some(format_tokens(processed(entry.total))),
            ),
            ("Per 1M tokens", cost_per_million(entry.total).map(dollars)),
            ("Cache hit", cache_hit(entry.total).map(percentage)),
        ];
        let (timeline, range) = timeline(&data.report, self.period, data.last_24h_ending_at);
        let detail = entry.detail.map(|detail| {
            let cost_source = UsageHistoryBreakdown {
                cost_by_type: detail.cost_by_type.clone(),
                cost_by_speed: detail.cost_by_speed.clone(),
                fast_pricing: detail.fast_pricing.clone(),
                ..UsageHistoryBreakdown::default()
            };
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(chart::render_model(
                    &timeline,
                    key.provider,
                    detail,
                    self.view == View::Cost && has_cost,
                ))
                .when(!detail.cost_by_speed.is_empty(), |el| {
                    el.child(cost_breakdowns(&cost_source, true))
                })
        });
        let close = cx.listener(|this, _, window, cx| this.close_model_detail(window, cx));
        Some(
            bruhs_ui::dialog::dialog_backdrop("usage-model-backdrop")
                .on_click(close)
                .child(
                    bruhs_ui::dialog::dialog_panel(
                        "usage-model-detail",
                        name.clone(),
                        Role::Dialog,
                        cx,
                    )
                    .debug_selector(|| "usage-model-detail".into())
                    .w(px(620.))
                    .max_h(window.viewport_size().height * 0.72)
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "tab" {
                            cx.stop_propagation();
                            window.prevent_default();
                            if can_price && this.detail_focus.is_focused(window) {
                                this.detail_price_focus.focus(window, cx);
                            } else {
                                this.detail_focus.focus(window, cx);
                            }
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_start()
                            .flex_none()
                            .gap_3()
                            .p_4()
                            .border_b_1()
                            .border_color(theme::longan_700())
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(provider_mark(key.provider))
                                            .child(title(name)),
                                    )
                                    .child(muted(format!(
                                        "{}{cost_share} · {range}",
                                        key.provider.label()
                                    ))),
                            )
                            .child(
                                Self::button(
                                    "usage-model-close",
                                    "Close",
                                    WebButtonVariant::Ghost,
                                    false,
                                    cx,
                                    |this, window, cx| this.close_model_detail(window, cx),
                                )
                                .track_focus(&self.detail_focus),
                            ),
                    )
                    .child(
                        div()
                            .id("usage-model-scroll")
                            .min_h_0()
                            .flex_1()
                            .overflow_y_scroll()
                            .track_scroll(&self.detail_scroll)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_4()
                                    .p_4()
                                    .child(div().flex().flex_wrap().gap_4().children(
                                        values.into_iter().filter_map(|(label, value)| {
                                            Some(
                                                div()
                                                    .min_w(px(105.))
                                                    .flex_1()
                                                    .child(muted(label))
                                                    .child(title(value?)),
                                            )
                                        }),
                                    ))
                                    .when(can_price, |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_3()
                                                .child(muted("Some usage is unpriced."))
                                                .child(
                                                    Self::button(
                                                        "usage-model-set-price",
                                                        "Set price",
                                                        WebButtonVariant::Outline,
                                                        false,
                                                        cx,
                                                        move |this, window, cx| {
                                                            this.detail = None;
                                                            this.detail_origin = None;
                                                            this.open_model_prices(
                                                                Some(model.clone()),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )
                                                    .track_focus(&self.detail_price_focus),
                                                ),
                                        )
                                    })
                                    .when(detail.is_none(), |el| {
                                        el.child(muted(
                                            "Model trends are unavailable for this report.",
                                        ))
                                    })
                                    .children(detail)
                                    .child(token_breakdown(entry.total)),
                            ),
                    ),
                )
                .into_any_element(),
        )
    }
}

fn cli_reported_costs(breakdown: &UsageHistoryBreakdown) -> impl IntoElement {
    div()
        .id("usage-cli-reported-cost")
        .debug_selector(|| "usage-cli-reported-cost".into())
        .flex()
        .flex_col()
        .gap_2()
        .border_t_1()
        .border_color(theme::longan_800())
        .pt_4()
        .child(title("CLI-reported cost"))
        .child(muted(
            "API-equivalent amounts. Subscription billing is separate.",
        ))
        .children(AgentProvider::ALL.into_iter().filter_map(|provider| {
            let cost = breakdown.cli_costs.get(provider.as_str())?;
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(provider_mark(provider))
                    .child(muted(provider.label()))
                    .child(meta_pill(format!(
                        "{} {}",
                        cost.runs,
                        if cost.runs == 1 { "run" } else { "runs" }
                    )))
                    .child(title(dollars(cost.usd)).font_features(theme::tabular_nums())),
            )
        }))
}

fn cost_totals(total: &PeriodTotal, breakdown: &UsageHistoryBreakdown) -> Div {
    let cached = total.cache_read.saturating_add(total.cache_write);
    let savings = &breakdown.cache_savings;
    let cache_estimate = if cached == 0 {
        dollars(0.)
    } else if savings.priced_tokens == 0 {
        "Unavailable".into()
    } else {
        dollars(savings.estimated_usd)
    };
    let partial = savings.priced_tokens > 0 && savings.priced_tokens < cached;
    div()
        .flex()
        .flex_col()
        .gap_2()
        .border_t_1()
        .border_color(theme::longan_800())
        .pt_4()
        .child(title("Totals"))
        .child(
            div().flex().flex_wrap().gap_4().children(
                [
                    ("Processed tokens", format_tokens(total.tokens())),
                    ("Cached input", format_tokens(cached)),
                    ("Uncached input", format_tokens(total.input)),
                    ("Output", format_tokens(total.output)),
                    ("Est. cache savings", cache_estimate),
                ]
                .map(|(label, value)| {
                    div()
                        .flex_1()
                        .min_w(px(116.))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(muted(label))
                        .child(title(value).font_features(theme::tabular_nums()))
                        .when(partial && label == "Est. cache savings", |el| {
                            el.child(muted("Priced cache tokens only"))
                        })
                }),
            ),
        )
}

fn cost_breakdowns(breakdown: &UsageHistoryBreakdown, narrow: bool) -> impl IntoElement {
    let fast = &breakdown.fast_pricing;
    let premium = (fast.tier_priced_turns > 0).then(|| {
        div()
            .id("usage-fast-premium")
            .debug_selector(|| "usage-fast-premium".into())
            .flex()
            .items_center()
            .gap_2()
            .child(muted("Est. fast premium"))
            .child(title(dollars(fast.premium_usd)).font_features(theme::tabular_nums()))
            .into_any_element()
    });
    let costs = &breakdown.cost_by_type;
    let speed = &breakdown.cost_by_speed;
    let by_type = [
        ("Input", costs.input, theme::blueberry_400()),
        ("Output", costs.output, theme::pandan_400()),
        ("Cache reads", costs.cache_read, theme::mangosteen_400()),
        ("Cache writes", costs.cache_write, theme::durian_400()),
    ];
    let by_speed = [
        (UsageSpeed::Standard, "Standard", theme::blueberry_400()),
        (UsageSpeed::Fast, "Fast", theme::pandan_400()),
        (UsageSpeed::Unknown, "Unknown", theme::rambutan_400()),
    ]
    .into_iter()
    .filter_map(|(key, label, color)| speed.get(&key).map(|&cost| (label, cost, color)));
    div()
        .id("usage-cost-breakdowns")
        .debug_selector(|| "usage-cost-breakdowns".into())
        .flex()
        .gap_5()
        .when(narrow, |el| el.flex_col())
        .border_t_1()
        .border_color(theme::longan_800())
        .pt_4()
        .child(usage_bar(
            "Cost by type",
            (!speed.is_empty()).then_some(by_type).into_iter().flatten(),
            None,
            dollars,
        ))
        .child(
            usage_bar("Cost by speed", by_speed, premium, dollars)
                .children(fast_pricing_details(breakdown)),
        )
}

fn fast_pricing_details(breakdown: &UsageHistoryBreakdown) -> Vec<Div> {
    let fast = &breakdown.fast_pricing;
    let mut details = Vec::new();
    if fast.standard_fallback_turns > 0 {
        details.push(muted(format!(
            "Standard rates used for {} fast {}",
            fast.standard_fallback_turns,
            if fast.standard_fallback_turns == 1 {
                "turn"
            } else {
                "turns"
            }
        )));
    }
    if fast.unpriced_turns > 0 {
        details.push(muted(format!(
            "{} fast {} unpriced",
            fast.unpriced_turns,
            if fast.unpriced_turns == 1 {
                "turn"
            } else {
                "turns"
            }
        )));
    }
    if fast.includes_legacy_report {
        details.push(muted("Some linked reports lack fast pricing details."));
    }
    details
}

fn token_breakdown(row: &UsageTotal) -> Div {
    usage_bar(
        "Tokens by type",
        [
            ("Input", row.input.to_f64_lossy(), theme::blueberry_400()),
            (
                "Cache read",
                row.cache_read.to_f64_lossy(),
                theme::mangosteen_400(),
            ),
            (
                "Cache write",
                row.cache_write.to_f64_lossy(),
                theme::durian_400(),
            ),
            ("Output", row.output.to_f64_lossy(), theme::pandan_400()),
        ],
        None,
        |value| format_tokens(value.to_u64_saturating()),
    )
}

fn usage_bar(
    label: &'static str,
    parts: impl IntoIterator<Item = (&'static str, f64, Hsla)>,
    header: Option<AnyElement>,
    format: fn(f64) -> String,
) -> Div {
    let parts: Vec<_> = parts
        .into_iter()
        .filter(|(_, value, _)| *value > 0. && value.is_finite())
        .collect();
    let total = parts.iter().map(|(_, value, _)| value).sum::<f64>();
    let legend = div()
        .flex()
        .flex_wrap()
        .gap_x_3()
        .gap_y_1()
        .children(parts.iter().map(|&(name, cost, color)| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(line_swatch(color))
                .child(muted(name))
                .child(div().text_size(px(12.)).child(format(cost)))
        }));
    div()
        .min_w_0()
        .flex_1()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(title(label))
                .children(header),
        )
        .when(parts.is_empty(), |el| {
            el.child(muted(if label == "Tokens by type" {
                "No tokens in this period."
            } else {
                "No priced usage in this period."
            }))
        })
        .when(!parts.is_empty(), |el| {
            el.child(
                div()
                    .h(px(6.))
                    .flex()
                    .overflow_hidden()
                    .rounded_full()
                    .bg(theme::fill())
                    .children(
                        parts
                            .into_iter()
                            .filter(|(_, cost, _)| *cost > 0. && total.is_finite())
                            .map(|(_, cost, color)| {
                                div()
                                    .h_full()
                                    .flex_none()
                                    .w(relative((cost / total).to_f32_lossy()))
                                    .bg(color)
                            }),
                    ),
            )
            .child(legend)
        })
}

fn provider_mark(provider: AgentProvider) -> Svg {
    svg()
        .path(crate::assets::provider_logo_path(provider))
        .size(px(12.))
        .flex_none()
        .text_color(theme::rambutan_200())
}

fn time_breakdown(
    timeline: &[Bucket<'_>],
    providers: &[AgentProvider],
    hourly: bool,
    cost: bool,
    narrow: bool,
) -> Div {
    if !timeline.iter().any(|bucket| bucket.total.is_some()) {
        return muted("No measured turns yet.");
    }
    let row = || {
        div()
            .flex()
            .items_center()
            .gap_2()
            .py_2()
            .border_b_1()
            .border_color(theme::longan_800())
    };
    let cell = |label: String| {
        div()
            .min_w_0()
            .flex_1()
            .text_right()
            .child(muted(label).truncate())
    };
    let date_cell = |label: String| {
        div()
            .w(px(if hourly { 118. } else { 82. }))
            .flex_none()
            .text_size(px(12.))
            .child(label)
    };
    let value = |total: &UsageTotal| {
        if cost {
            row_cost(total)
        } else {
            format_tokens(processed(total))
        }
    };
    let totals =
        |row: Div, total: String, secondary: String| row.child(cell(total)).child(cell(secondary));
    let table = div().flex().flex_col();
    let header = row()
        .text_color(theme::rambutan_400())
        .child(date_cell(if hourly { "Hour (UTC)" } else { "Day" }.into()))
        .when(!narrow, |el| {
            el.children(providers.iter().map(|&provider| {
                div()
                    .id(SharedString::from(format!(
                        "usage-day-provider-{}",
                        provider.as_str()
                    )))
                    .debug_selector(move || format!("usage-day-provider-{}", provider.as_str()))
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap_1()
                    .aria_label(provider.label())
                    .tooltip(move |window, cx| {
                        bruhs_ui::tooltip::Tooltip::new(provider.label()).build(window, cx)
                    })
                    .child(provider_mark(provider))
                    .child(muted(provider.label()).truncate())
            }))
        });
    table
        .child(totals(
            header,
            "Total".into(),
            if cost { "Tokens" } else { "Cost" }.into(),
        ))
        .children(timeline.iter().rev().filter_map(|bucket| {
            let total = bucket.total?;
            let date = bucket.label.clone();
            let primary = row().child(date_cell(date)).when(!narrow, |el| {
                el.children(providers.iter().map(|provider| {
                    cell(bucket.provider(*provider).map_or_else(|| "—".into(), value))
                }))
            });
            let primary = totals(
                primary,
                value(total),
                if cost {
                    format_tokens(processed(total))
                } else {
                    row_cost(total)
                },
            );
            Some(div().flex().flex_col().child(primary).when(narrow, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x_4()
                        .gap_y_1()
                        .py_2()
                        .children(providers.iter().filter_map(|&provider| {
                            let entry = bucket.provider(provider)?;
                            Some(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(provider_mark(provider))
                                    .child(muted(provider.label()))
                                    .child(muted(value(entry))),
                            )
                        })),
                )
            }))
        }))
}

/// A row of the models table. Theme `.table`: the header sits on a hairline
/// and takes no hover; body rows sit on the 5% panel line and hover with the
/// plain fill.
fn model_row(
    narrow: bool,
    header: bool,
    rank: impl IntoElement,
    model: impl IntoElement,
    cost: impl IntoElement,
    share: impl IntoElement,
    tokens: impl IntoElement,
) -> Div {
    let numeric = |width| {
        div()
            .w(px(width))
            .flex_none()
            .text_right()
            .min_w_0()
            .font_features(theme::tabular_nums())
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_2()
        .border_b_1()
        .map(|el| {
            if header {
                el.border_color(theme::hairline())
            } else {
                el.border_color(theme::ring_panel())
                    .hover(|el| el.bg(theme::fill_hover()))
            }
        })
        .child(div().w(px(26.)).flex_none().child(rank))
        .child(div().min_w_0().flex_1().child(model))
        .child(numeric(if narrow { 74. } else { 102. }).child(cost))
        .when(!narrow, |el| el.child(numeric(66.).child(share)))
        .child(numeric(if narrow { 62. } else { 90. }).child(tokens))
}

/// Theme `.meter`: a 6px `fill` track.
fn share_bar(value: Option<f64>, color: Hsla) -> Div {
    div()
        .mx(px(6.))
        .h(px(6.))
        .rounded_full()
        .overflow_hidden()
        .bg(theme::fill())
        .children(value.map(|value| {
            div()
                .h_full()
                .w(relative(value.clamp(0., 1.).to_f32_lossy()))
                .bg(color)
        }))
}
