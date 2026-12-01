use std::{sync::Arc, time::Duration};

use bruhs_models::agent_extensions::{
    UsageDashboardReport, UsageDashboardRequest, UsageHistoryPeriod, ALL_USAGE_PROVIDERS,
};
use leptos::{prelude::*, task::spawn_local};

use super::{now_unix_secs, UsageLive};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HistoryFilters {
    pub(super) days: u16,
    pub(super) providers: u8,
    pub(super) environments: Option<Vec<String>>,
}

impl Default for HistoryFilters {
    fn default() -> Self {
        Self {
            days: 30,
            providers: ALL_USAGE_PROVIDERS,
            environments: None,
        }
    }
}

impl HistoryFilters {
    fn request(&self) -> UsageDashboardRequest {
        UsageDashboardRequest {
            period: UsageHistoryPeriod {
                days: (self.days != 1).then_some(self.days),
                last_24h_ending_at: (self.days == 1).then(|| now_unix_secs() + 1),
                provider: None,
                providers: (self.providers != ALL_USAGE_PROVIDERS).then_some(self.providers),
            },
            environments: self.environments.clone(),
        }
    }
}

#[derive(Clone, Default)]
struct Reports {
    local: Option<Arc<UsageDashboardReport>>,
    linked: Option<Arc<UsageDashboardReport>>,
    local_error: Option<String>,
    linked_error: Option<String>,
    loaded_at: Option<i64>,
}

impl Reports {
    fn combined(&self) -> UsageDashboardReport {
        let mut result = self.local.as_deref().cloned().unwrap_or_default();
        if let Some(linked) = &self.linked {
            result.merge((**linked).clone());
        }
        result.notices.extend(self.local_error.clone());
        result.notices.extend(self.linked_error.clone());
        result
    }
}

#[derive(Clone, Default)]
pub(super) struct DashboardCache {
    filters: HistoryFilters,
    reports: Reports,
}

#[derive(Clone, Copy)]
pub(super) struct HistoryState {
    pub(super) filters: RwSignal<HistoryFilters>,
    reports: RwSignal<Reports>,
    live: UsageLive,
    generation: RwSignal<u64>,
    current: StoredValue<HistoryFilters>,
    attempted: RwSignal<Option<String>>,
    seen: StoredValue<Option<String>>,
    local_pending: RwSignal<bool>,
    linked_pending: RwSignal<bool>,
    refreshing: RwSignal<bool>,
}

impl HistoryState {
    pub(super) fn loaded_at(self) -> Option<i64> {
        self.reports.with(|reports| reports.loaded_at)
    }

    pub(super) fn install(live: UsageLive, active: Signal<bool>, visible: RwSignal<bool>) -> Self {
        let cached = live.dashboard.get_value();
        let history = Self {
            filters: RwSignal::new(cached.filters.clone()),
            reports: RwSignal::new(cached.reports),
            live,
            generation: RwSignal::new(0),
            current: StoredValue::new(cached.filters),
            attempted: RwSignal::new(None),
            seen: StoredValue::new(None),
            local_pending: RwSignal::new(false),
            linked_pending: RwSignal::new(false),
            refreshing: RwSignal::new(false),
        };

        Effect::new(move |_| {
            let filters = history.filters.get();
            if !active.get() {
                return;
            }
            history.reload(filters);
        });

        Effect::new(move |_| {
            let Some(revision) = live.revision.get() else {
                return;
            };
            if active.get()
                && visible.get()
                && !history.local_pending.get()
                && history.attempted.get().as_ref() != Some(&revision)
            {
                history.load(false);
            }
        });

        let reconciliation = set_interval_with_handle(
            move || {
                if active.get_untracked() && visible.get_untracked() {
                    if !history.linked_pending.get_untracked() {
                        history.load(true);
                    }
                    // Rolling windows also change when older receipts age out.
                    if history.filters.with_untracked(|filters| filters.days == 1)
                        && !history.local_pending.get_untracked()
                    {
                        history.load(false);
                    }
                }
            },
            Duration::from_secs(30),
        )
        .ok();
        on_cleanup(move || {
            if let Some(reconciliation) = reconciliation {
                reconciliation.clear();
            }
        });
        history
    }

    pub(super) fn report(self) -> UsageDashboardReport {
        self.reports.with(Reports::combined)
    }

    pub(super) fn environments(self) -> Vec<String> {
        self.reports.with(|reports| {
            reports.linked.as_ref().map_or_else(
                || vec![bruhs_models::agent_extensions::THIS_COMPUTER.into()],
                |linked| linked.environments.clone(),
            )
        })
    }

    pub(super) fn refreshing(self) -> bool {
        self.refreshing.get()
    }

    pub(super) fn refresh(self) {
        self.reload(self.filters.get_untracked());
    }

    pub(super) fn retry_failed(self, revision: &str) {
        if !self.local_pending.get_untracked()
            && self
                .seen
                .with_value(|seen| seen.as_deref() != Some(revision))
            && self
                .attempted
                .with_untracked(|previous| previous.as_deref() == Some(revision))
        {
            self.attempted.set(None);
        }
    }

    fn reload(self, filters: HistoryFilters) {
        self.generation
            .update(|value| *value = value.wrapping_add(1));
        if self.current.with_value(|key| key != &filters) {
            // Keep environment choices while the new filtered results arrive.
            self.reports.update(|reports| {
                let environment_choices = reports
                    .linked
                    .as_ref()
                    .map(|report| report.environments.clone());
                *reports = Reports::default();
                if let Some(environments) = environment_choices {
                    reports.linked = Some(Arc::new(UsageDashboardReport {
                        environments,
                        ..UsageDashboardReport::default()
                    }));
                }
            });
            self.current.set_value(filters);
        }
        self.refreshing.set(true);
        self.load(false);
        self.load(true);
    }

    fn load(self, linked: bool) {
        let request = self.current.with_value(HistoryFilters::request);
        let generation = self.generation.get_untracked();
        let revision = self.live.revision.get_untracked();
        let pending = if linked {
            self.linked_pending
        } else {
            self.local_pending
        };
        pending.set(true);
        if !linked {
            self.attempted.set(revision.clone());
        }
        spawn_local(async move {
            let result = crate::api::usage_dashboard_history(&request, linked).await;
            if self.generation.try_get_untracked() != Some(generation) {
                return;
            }
            self.reports.update(|reports| {
                let (stored, error) = if linked {
                    (&mut reports.linked, &mut reports.linked_error)
                } else {
                    (&mut reports.local, &mut reports.local_error)
                };
                match result {
                    Ok(report) => {
                        *stored = Some(Arc::new(report));
                        *error = None;
                        reports.loaded_at = Some(now_unix_secs());
                        if !linked {
                            self.seen.set_value(revision);
                        }
                    }
                    Err(failure) => *error = Some(failure.to_string()),
                }
            });
            self.live.dashboard.set_value(DashboardCache {
                filters: self.current.get_value(),
                reports: self.reports.get_untracked(),
            });
            pending.set(false);
            if !self.local_pending.get_untracked() && !self.linked_pending.get_untracked() {
                self.refreshing.set(false);
            }
        });
    }
}
