use std::{sync::Arc, time::Duration};

use bruhs_models::{
    agent_extensions::UsageSnapshot,
    api::{live_events, USAGE_REVISION_PATH},
    logic::usage_dashboard::Metric,
};
use leptos::prelude::*;
use wasm_bindgen::JsCast as _;

use crate::{api, live_events::LiveEvents};

use super::history_state::DashboardCache;

/// Retain the last good snapshot while the dashboard is closed.
#[derive(Clone, Copy)]
pub(crate) struct UsageLive {
    pub(super) revision: RwSignal<Option<String>>,
    pub(super) cached: StoredValue<Option<Arc<UsageSnapshot>>>,
    pub(super) dashboard: StoredValue<DashboardCache>,
    pub(super) view: StoredValue<Metric>,
    streaming: RwSignal<bool>,
}

impl UsageLive {
    pub(crate) fn install(events: &mut LiveEvents) {
        let live = Self {
            revision: RwSignal::new(None),
            cached: StoredValue::new(None),
            dashboard: StoredValue::new(DashboardCache::default()),
            view: StoredValue::new(Metric::Limits),
            streaming: RwSignal::new(false),
        };
        provide_context(live);
        events.on(live_events::USAGE, move |data| {
            if let Ok(revision) = serde_json::from_str::<String>(&data) {
                live.publish_revision(revision);
                live.streaming.set(true);
            }
        });
        events.on_lost(move || live.streaming.set(false));
    }

    fn publish_revision(self, revision: String) {
        if self
            .revision
            .with_untracked(|old| old.as_ref() != Some(&revision))
        {
            self.revision.set(Some(revision));
        }
    }

    /// While the dashboard is open, reconcile on focus and use metadata probes
    /// during stream outages. A probe that races an SSE frame cannot roll it back.
    pub(super) fn follow_page(
        self,
        visible: RwSignal<bool>,
        retry_failed: impl Fn(&str) + Copy + Send + Sync + 'static,
    ) {
        let probing = RwSignal::new(false);
        let reconcile = move || {
            let showing = !document().hidden();
            visible.set(showing);
            if !showing || probing.get_untracked() {
                return;
            }
            probing.set(true);
            let requested_at = self.revision.get_untracked();
            leptos::task::spawn_local(async move {
                let result = api::get_json::<String>(USAGE_REVISION_PATH).await;
                if probing.try_set(false).is_some() {
                    return;
                }
                if let Ok(revision) = result {
                    if self.revision.get_untracked() == requested_at {
                        retry_failed(&revision);
                        self.publish_revision(revision);
                    }
                }
            });
        };
        let timer = set_interval_with_handle(
            move || {
                if !self.streaming.get_untracked() {
                    reconcile();
                }
            },
            Duration::from_secs(15),
        )
        .ok();
        let focus = window_event_listener(leptos::ev::focus, move |_| reconcile());
        let changed = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
            reconcile();
        });
        let callback = changed.as_ref().unchecked_ref();
        let _ = document().add_event_listener_with_callback("visibilitychange", callback);
        let listener = StoredValue::new_local(changed);
        on_cleanup(move || {
            if let Some(timer) = timer {
                timer.clear();
            }
            focus.remove();
            listener.try_with_value(|changed| {
                let _ = document().remove_event_listener_with_callback(
                    "visibilitychange",
                    changed.as_ref().unchecked_ref(),
                );
            });
        });
    }
}
