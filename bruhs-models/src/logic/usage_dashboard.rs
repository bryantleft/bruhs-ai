//! Presentation arithmetic shared by the native and web Usage dashboards.
use crate::{
    agent::AgentProvider,
    agent_extensions::{SharedUsageHistory, UsageModelHistory, UsageTotal},
    num::ToFloatLossy as _,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    Cost,
    Tokens,
    #[default]
    Limits,
}

impl Metric {
    pub const ALL: [Self; 3] = [Self::Cost, Self::Tokens, Self::Limits];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cost => "Cost",
            Self::Tokens => "Tokens",
            Self::Limits => "Limits",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Breakdown {
    #[default]
    Model,
    Day,
}

impl Breakdown {
    pub fn label(self, hourly: bool) -> &'static str {
        match self {
            Self::Model => "Model",
            Self::Day if hourly => "Hour",
            Self::Day => "Day",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelKey {
    pub provider: AgentProvider,
    pub model: String,
}

pub struct ModelRow<'a> {
    pub provider: AgentProvider,
    pub model: &'a str,
    pub total: &'a UsageTotal,
    /// An older linked environment can supply totals without a model trend.
    pub detail: Option<&'a UsageModelHistory>,
}

impl ModelRow<'_> {
    pub fn key(&self) -> ModelKey {
        ModelKey {
            provider: self.provider,
            model: self.model.into(),
        }
    }
}

pub fn ranked_models(history: &SharedUsageHistory, metric: Metric) -> Vec<ModelRow<'_>> {
    let mut rows = Vec::new();
    for (model, total) in &history.by_model {
        let details: Vec<_> = AgentProvider::ALL
            .into_iter()
            .filter_map(|provider| {
                let detail = history
                    .breakdown
                    .model_details
                    .get(provider.as_str())?
                    .get(model)?;
                Some(ModelRow {
                    provider,
                    model,
                    total: &detail.total,
                    detail: Some(detail),
                })
            })
            .collect();
        let covered = details
            .iter()
            .map(|row| row.total.turns)
            .fold(0, u64::saturating_add);
        if !details.is_empty() && covered == total.turns {
            rows.extend(details);
        } else {
            // Keep older linked reports in the displayed totals.
            rows.push(ModelRow {
                provider: AgentProvider::for_model(model),
                model,
                total,
                detail: None,
            });
        }
    }
    rows.sort_by(|a, b| {
        let cost = || {
            b.total
                .priced_subtotal()
                .unwrap_or(-1.)
                .total_cmp(&a.total.priced_subtotal().unwrap_or(-1.))
        };
        let tokens = || processed(b.total).cmp(&processed(a.total));
        let ordering = if metric == Metric::Cost {
            cost().then_with(tokens)
        } else {
            tokens().then_with(cost)
        };
        ordering.then_with(|| a.model.cmp(b.model))
    });
    rows
}

pub fn processed(row: &UsageTotal) -> u64 {
    row.input
        .saturating_add(row.output)
        .saturating_add(row.cache_read)
        .saturating_add(row.cache_write)
}

pub fn cache_hit(row: &UsageTotal) -> Option<f64> {
    let input = row
        .input
        .saturating_add(row.cache_read)
        .saturating_add(row.cache_write);
    (input > 0).then(|| row.cache_read.to_f64_lossy() / input.to_f64_lossy())
}

pub fn cost_per_million(row: &UsageTotal) -> Option<f64> {
    (row.unpriced_turns == 0 && processed(row) != 0)
        .then(|| {
            row.priced_subtotal()
                .map(|usd| usd * 1_000_000. / processed(row).to_f64_lossy())
        })
        .flatten()
}

pub fn share(row: &UsageTotal, total: &UsageTotal, metric: Metric) -> Option<f64> {
    if metric == Metric::Cost {
        let denominator = total.priced_subtotal().filter(|cost| *cost > 0.)?;
        return Some(row.priced_subtotal()? / denominator);
    }
    let denominator = processed(total);
    (denominator != 0).then(|| processed(row).to_f64_lossy() / denominator.to_f64_lossy())
}

pub fn summary(history: &SharedUsageHistory) -> UsageTotal {
    rollup(history.by_model.values())
}

pub fn rollup<'a>(totals: impl IntoIterator<Item = &'a UsageTotal>) -> UsageTotal {
    let mut totals = totals.into_iter();
    let Some(first) = totals.next() else {
        return UsageTotal::default();
    };
    let mut total = first.clone();
    for value in totals {
        total.merge(value.clone());
    }
    total
}

pub fn dollars(value: f64) -> String {
    let (sign, value) = (if value < 0. { "-" } else { "" }, value.abs());
    if value > 0. && value < 0.01 {
        format!("{sign}${value:.4}")
    } else {
        format!("{sign}${value:.2}")
    }
}

pub fn row_cost(row: &UsageTotal) -> String {
    match row.priced_subtotal() {
        Some(cost) if row.unpriced_turns > 0 => format!("≥{}", dollars(cost)),
        Some(cost) => dollars(cost),
        None => "Unpriced".into(),
    }
}

pub fn percentage(share: f64) -> String {
    format!("{:.1}%", share * 100.)
}

/// Quote coverage alongside cost so partial estimates can be interpreted.
pub fn pricing_coverage(turns: u64, unpriced: u64) -> String {
    let priced = turns.saturating_sub(unpriced);
    format!("{priced} of {turns} turns priced")
}

pub fn reading_age(observed: i64, now: i64) -> Option<String> {
    use crate::time::{format_relative_ms, EpochMs, RelativeTimeStyle};
    if observed <= 0 {
        return None;
    }
    let observed = EpochMs::new(observed.checked_mul(1000)?).ok()?;
    let now = EpochMs::new(now.checked_mul(1000)?).ok()?;
    Some(format_relative_ms(observed, now, RelativeTimeStyle::Ago))
}
