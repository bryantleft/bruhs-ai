//! The same filtered reports feed the desktop and browser Usage views.
use std::{future::Future, io, path::Path};

use bruhs_models::{
    agent_extensions::{
        UsageDashboardReport, UsageDashboardRequest, UsageHistoryPeriod, UsageSnapshot,
        THIS_COMPUTER,
    },
    remote_hosts::RemoteHostSnapshot,
};

use super::{directory, read_snapshot, UsageHistoryRange};

pub fn snapshot_for_dashboard_at(
    root: &Path,
    period: UsageHistoryPeriod,
    include_private: bool,
) -> io::Result<UsageSnapshot> {
    let range = UsageHistoryRange::from_period(period).ok_or_else(|| {
        io::Error::other("Choose a current rolling 24-hour period or a range from 1 to 90 days.")
    })?;
    read_snapshot(root, Some(range), period.provider_mask(), include_private)
}

pub async fn local(request: &UsageDashboardRequest) -> Result<UsageDashboardReport, String> {
    let period = request.period;
    let mut result = UsageDashboardReport {
        last_24h_ending_at: period.last_24h_ending_at,
        ..UsageDashboardReport::default()
    };
    if !request
        .environments
        .as_ref()
        .is_none_or(|names| names.iter().any(|name| name == THIS_COMPUTER))
        || period.provider_mask() == 0
    {
        return Ok(result);
    }
    let snapshot =
        tokio::task::spawn_blocking(move || snapshot_for_dashboard_at(&directory()?, period, true))
            .await
            .map_err(io::Error::other)
            .and_then(|result| result)
            .map_err(|error| format!("{THIS_COMPUTER}: {error}"))?;
    result.has_source = true;
    result.imported_records = snapshot.imported.records;
    result.local_unpriced_models = snapshot
        .by_model
        .iter()
        .filter(|(_, usage)| usage.unpriced_turns > 0)
        .map(|(model, _)| model.clone())
        .collect();
    result.report = snapshot.into();
    Ok(result)
}

pub async fn linked(
    request: &UsageDashboardRequest,
    tunnels: impl Future<Output = Option<RemoteHostSnapshot>>,
) -> UsageDashboardReport {
    use crate::{delivery::writer::desktop_state_file, usage_hubs::linked::history_reports};

    let mut result = UsageDashboardReport {
        last_24h_ending_at: request.period.last_24h_ending_at,
        ..UsageDashboardReport::default()
    };
    let requested = request.environments.as_deref();
    match history_reports(desktop_state_file(), requested, request.period, tunnels).await {
        Ok(linked) => {
            result.environments = linked.environments;
            if request.period.provider_mask() != 0 {
                for name in requested
                    .into_iter()
                    .flatten()
                    .filter(|name| name.as_str() != THIS_COMPUTER)
                {
                    if !linked
                        .reports
                        .iter()
                        .any(|(environment, _)| environment == name)
                    {
                        result.notices.push(format!(
                            "{name}: Cost and token history isn’t shared with this computer."
                        ));
                    }
                }
            }
            for (name, report) in linked.reports {
                match report {
                    Ok(report) => {
                        result.has_source = true;
                        result.report.merge(report);
                    }
                    Err(error) => result.notices.push(format!("{name}: {error}")),
                }
            }
        }
        Err(_) => result
            .notices
            .push("Could not read linked environments for usage history.".into()),
    }
    result.environments.sort();
    result.environments.dedup();
    result.environments.retain(|name| name != THIS_COMPUTER);
    result.environments.insert(0, THIS_COMPUTER.into());
    result
}
