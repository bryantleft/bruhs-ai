//! Environment maintenance policies and the desktop operations they control.
mod background;
mod captures;
pub(super) mod restart;
use super::*;
use crate::app_state::spawn_tokio;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct MaintenancePreferences {
    pub(super) continue_threads: bool,
    keep_awake: bool,
    fetch_seconds: u32,
    activity: background::Policy,
    pub(super) auto_pull: bool,
    pub retention_days: u16,
}
impl Default for MaintenancePreferences {
    fn default() -> Self {
        Self {
            continue_threads: true,
            keep_awake: false,
            fetch_seconds: 0,
            activity: Default::default(),
            auto_pull: false,
            retention_days: 0,
        }
    }
}
pub(super) struct Maintenance {
    pub prefs: MaintenancePreferences,
    polling: Option<Task<()>>,
    power: Option<background::Power>,
    power_timer: Option<Task<()>>,
    sleep: Option<Task<()>>,
    sleep_error: Option<String>,
    git_status: Option<String>,
    cleanup_schedule: Option<Task<()>>,
    cleanup_running: bool,
    cleanup_status: Option<String>,
    captures: captures::Retention,
}
impl Maintenance {
    pub(super) fn new(prefs: MaintenancePreferences) -> Self {
        Self {
            prefs,
            polling: None,
            power: None,
            power_timer: None,
            sleep: None,
            sleep_error: None,
            git_status: None,
            cleanup_schedule: None,
            cleanup_running: false,
            cleanup_status: None,
            captures: captures::Retention::default(),
        }
    }
}

/// Retention periods offered for logs and browser captures. A saved period
/// that is not one of these stays selectable as its own option.
const RETENTION_PRESETS: &[(&str, &str)] = &[
    ("0", "Off"),
    ("1", "1 day"),
    ("7", "7 days"),
    ("14", "14 days"),
    ("30", "30 days"),
    ("90", "90 days"),
];

fn retention_label(days: u16) -> String {
    match days {
        0 => "Off".into(),
        1 => "1 day".into(),
        days => format!("{days} days"),
    }
}

impl Workspace {
    pub(super) fn schedule_log_cleanup(&mut self, cx: &mut Context<'_, Self>) {
        self.maintenance.cleanup_schedule.take();
        if self.maintenance.prefs.retention_days == 0 {
            return;
        }
        self.maintenance.cleanup_schedule = Some(cx.spawn(async move |this, cx| loop {
            if this
                .update(cx, |this, cx| this.run_maintenance_cleanup(false, cx))
                .is_err()
            {
                break;
            }
            cx.background_executor()
                .timer(std::time::Duration::from_secs(86400))
                .await;
        }));
    }

    fn run_maintenance_cleanup(&mut self, manual: bool, cx: &mut Context<'_, Self>) {
        let days = self.maintenance.prefs.retention_days;
        let captures = manual && self.maintenance.captures.days.unwrap_or_default() > 0;
        if (days == 0 && !captures) || self.maintenance.cleanup_running {
            return;
        }
        self.maintenance.cleanup_running = true;
        let work = spawn_tokio(cx, async move {
            let mut results = Vec::new();
            if days != 0 {
                let result = tokio::task::spawn_blocking(move || {
                    let dir = crate::paths::log_dir()
                        .ok_or_else(|| std::io::Error::other("The log folder is unavailable."))?;
                    crate::logging::prune_rotated_log(&dir, days, std::time::SystemTime::now())
                })
                .await;
                results.push(match result {
                    Ok(Ok(true)) => "Deleted one expired desktop log.".into(),
                    Ok(Ok(false)) => "No rotated log met the retention period.".into(),
                    Ok(Err(e)) => format!("Could not clean up rotated logs. {e}"),
                    Err(e) => format!("The log check was interrupted. {e}"),
                });
            }
            if captures {
                results.push(
                    match crate::server_client::ServerClient::workbench_client()
                        .prune_browser_captures()
                        .await
                    {
                        Ok(0) => "No browser capture met the retention period.".into(),
                        Ok(1) => "Deleted one expired browser capture.".into(),
                        Ok(count) => format!("Deleted {count} expired browser captures."),
                        Err(e) => format!("Could not clean up browser captures. {e}"),
                    },
                );
            }
            results.join(" ")
        });
        cx.spawn(async move |this, cx| {
            let message = work.await;
            let _ = this.update(cx, |this, cx| {
                this.maintenance.cleanup_running = false;
                this.maintenance.cleanup_status = Some(message);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn update_sleep_prevention(&mut self, cx: &mut Context<'_, Self>) {
        let keep = self.maintenance.prefs.keep_awake
            && self.threads.iter().any(|t| t.chat.read(cx).is_streaming);
        if !keep {
            self.maintenance.sleep.take();
            self.maintenance.sleep_error = None;
        } else if self.maintenance.sleep.is_none() {
            let acquire = cx.prevent_idle_sleep("bruhs agent turn");
            self.maintenance.sleep = Some(cx.spawn(async move |this, cx| match acquire.await {
                Ok(_guard) => std::future::pending::<()>().await,
                Err(e) => {
                    let _ = this.update(cx, |this, cx| {
                        this.maintenance.sleep_error = Some(e.to_string());
                        cx.notify();
                    });
                }
            }));
        }
    }

    fn auto_pull_for(&self, path: &str) -> bool {
        self.project_defaults
            .get(path)
            .and_then(|p| p.auto_pull)
            .unwrap_or(self.maintenance.prefs.auto_pull)
    }

    pub(super) fn schedule_project_refresh(&mut self, cx: &mut Context<'_, Self>) {
        self.maintenance.polling.take();
        self.maintenance.git_status = None;
        let fetch = self.maintenance.prefs.fetch_seconds;
        let automatic = self.maintenance.prefs.auto_pull
            || self
                .project_defaults
                .values()
                .any(|p| p.auto_pull == Some(true));
        if fetch == 0 && !automatic {
            return;
        }
        let interval =
            std::time::Duration::from_secs(u64::from(if fetch == 0 { 300 } else { fetch.max(5) }));
        self.maintenance.polling = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(interval).await;
            let Ok(projects) = this.update(cx, |this, cx| {
                let mut projects = BTreeSet::new();
                if this.background_paused() {
                    return projects;
                }
                for thread in &this.threads {
                    let chat = thread.chat.read(cx);
                    if chat.project_scoped {
                        projects.insert(chat.settings_project_path().to_owned());
                    }
                }
                if let Some(project) = &this.active_project {
                    projects.insert(project.path.clone());
                }
                for project in &this.recent_projects {
                    projects.insert(project.path.clone());
                }
                projects
                    .retain(|path| !path.is_empty() && (fetch != 0 || this.auto_pull_for(path)));
                projects
            }) else {
                return;
            };
            for path in projects {
                let repo = std::path::PathBuf::from(&path);
                let Ok(load) = this.update(cx, |_, cx| {
                    spawn_tokio(cx, async move {
                        if !repo.join(".git").exists()
                            || !bruhs_core::workspace_trust::is_trusted(&repo)
                        {
                            return Ok(false);
                        }
                        bruhs_core::git::fetch_project_remote(&repo)
                            .await
                            .map(|()| true)
                    })
                }) else {
                    return;
                };
                let result = match load.await {
                    Ok(false) => continue,
                    Ok(true) => {
                        let Ok(pull) = this.update(cx, |this, cx| {
                            let idle = !this.threads.iter().any(|t| {
                                let chat = t.chat.read(cx);
                                chat.is_streaming && chat.project_path == path
                            });
                            (this.auto_pull_for(&path) && idle).then(|| {
                                let repo = std::path::PathBuf::from(&path);
                                spawn_tokio(cx, async move {
                                    bruhs_core::git::fast_forward_clean_default(&repo).await
                                })
                            })
                        }) else {
                            return;
                        };
                        match pull {
                            Some(update) => update.await,
                            None => Ok(false),
                        }
                    }
                    Err(e) => Err(e),
                };
                let Ok(()) = this.update(cx, |this, cx| {
                    this.maintenance.git_status = Some(match result {
                        Ok(true) => format!("Updated {path} to the remote default branch."),
                        Ok(false) => format!("Fetched remote status for {path}."),
                        Err(e) => format!("Could not refresh {path}. {e}"),
                    });
                    cx.notify();
                }) else {
                    return;
                };
            }
        }));
    }

    pub(super) fn render_source_control(&self, cx: &Context<'_, Self>) -> AnyElement {
        let id = if self.settings_project_scope.is_empty() {
            "settings-enable-auto-pull"
        } else {
            "settings-auto-pull"
        };
        let checkout = vec![
            self.defaults_scope_row(cx),
            self.scoped_switch_row(
                ScopedSwitch::AutoPull,
                id,
                "desktop-settings-row-auto-pull",
                "Keep checkout up to date",
                "Fast-forward clean default checkouts after fetching.",
                self.maintenance.prefs.auto_pull,
                cx,
            ),
        ];
        let (merging, template_row) = self.delivery_preference_rows(cx);
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.settings_card("", "", checkout))
            .child(self.settings_card("Merging", "", merging))
            .child(self.source_writer_card(template_row, cx))
            .into_any_element()
    }

    fn environment_maintenance_row(
        &self,
        selector: &'static str,
        label: &'static str,
        description: impl Into<SharedString>,
        read_only_value: impl Into<SharedString>,
        control: AnyElement,
    ) -> AnyElement {
        if self.settings_project_scope.is_empty() {
            self.settings_row(selector, label, description, control)
        } else {
            self.settings_row_opts(
                selector,
                label,
                description,
                Some("Select the environment to change this setting.".into()),
                true,
                div()
                    .text_size(px(13.))
                    .text_color(theme::rambutan_400())
                    .child(read_only_value.into())
                    .into_any_element(),
            )
        }
    }

    pub(in crate::views::workspace) fn set_maintenance_choice(
        &mut self,
        id: &str,
        value: &str,
        cx: &mut Context<'_, Self>,
    ) {
        match id {
            "settings-log-retention" => {
                let Ok(days) = value.parse::<u16>() else {
                    return;
                };
                self.maintenance.prefs.retention_days = days;
                self.schedule_log_cleanup(cx);
                self.persist_and_notify(cx);
            }
            "settings-capture-retention" => {
                if let Ok(days) = value.parse::<u16>() {
                    self.set_capture_days(days, cx);
                }
            }
            "settings-fetch-interval" => {
                let Ok(seconds) = value.parse::<u32>() else {
                    return;
                };
                if seconds != self.maintenance.prefs.fetch_seconds {
                    self.custom_background();
                    self.maintenance.prefs.fetch_seconds = seconds;
                    self.schedule_project_refresh(cx);
                    self.persist_and_notify(cx);
                }
            }
            _ => {}
        }
    }

    fn retention_options(&self, days: u16) -> Vec<DropdownOption> {
        let current = days.to_string();
        let mut options: Vec<DropdownOption> = RETENTION_PRESETS
            .iter()
            .map(|&(value, label)| DropdownOption {
                value: value.into(),
                label: self.ui_language().text(label).into(),
                description: None,
            })
            .collect();
        if !RETENTION_PRESETS.iter().any(|&(value, _)| value == current) {
            options.push(DropdownOption {
                value: current.into(),
                label: retention_label(days),
                description: None,
            });
        }
        options
    }

    fn log_retention_row(&self, cx: &Context<'_, Self>) -> AnyElement {
        let days = self.maintenance.prefs.retention_days;
        self.environment_maintenance_row(
            "desktop-settings-row-log-retention",
            "Delete old rotated logs",
            "Remove inactive desktop logs after the selected number of days.",
            retention_label(days),
            settings_ui::control_column(
                self.settings_options_dropdown(
                    "settings-log-retention",
                    "Delete old rotated logs",
                    &days.to_string(),
                    self.retention_options(days),
                    cx,
                )
                .into_any_element(),
            ),
        )
    }

    fn delete_now_row(&self, cx: &Context<'_, Self>) -> AnyElement {
        let nothing_to_delete = self.maintenance.prefs.retention_days == 0
            && self.maintenance.captures.days.unwrap_or_default() == 0;
        let description = match &self.maintenance.cleanup_status {
            Some(status) => status.clone(),
            None if nothing_to_delete => "Turn on a retention period to delete old files.".into(),
            None => "Delete browser captures and rotated logs older than their retention periods."
                .into(),
        };
        self.environment_maintenance_row(
            "desktop-settings-row-log-cleanup",
            "Delete now",
            description,
            "Environment only",
            on_press_view(
                web_button(
                    "settings-delete-expired-logs",
                    WebButtonVariant::Outline,
                    WebButtonSize::Default,
                    ButtonState::disabled_if(nothing_to_delete || self.maintenance.cleanup_running),
                )
                .aria_label("Delete expired captures and logs")
                .child("Delete now"),
                cx,
                |this, _, cx| this.run_maintenance_cleanup(true, cx),
            )
            .into_any_element(),
        )
    }

    fn keep_awake_row(&self, cx: &Context<'_, Self>) -> AnyElement {
        self.environment_maintenance_row(
            "desktop-settings-row-keep-awake",
            "Keep awake while agents work",
            self.maintenance
                .sleep_error
                .as_deref()
                .unwrap_or("Prevent idle sleep during active turns.")
                .to_owned(),
            if self.maintenance.prefs.keep_awake {
                "On"
            } else {
                "Off"
            },
            settings_ui::switch(
                "settings-keep-awake",
                self.maintenance.prefs.keep_awake,
                false,
                "Keep awake while agents work",
                cx,
                |this, _, cx| {
                    this.maintenance.prefs.keep_awake = !this.maintenance.prefs.keep_awake;
                    this.update_sleep_prevention(cx);
                    this.persist_and_notify(cx);
                },
            ),
        )
    }

    pub(super) fn render_maintenance(&self, cx: &Context<'_, Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(self.settings_card(
                "Agent work",
                "",
                vec![
                    self.defaults_scope_row(cx),
                    self.restart_setting(cx),
                    self.keep_awake_row(cx),
                ],
            ))
            .child(self.settings_card("Background activity", "", self.background_rows(cx)))
            .child(self.settings_card(
                "Cleanup",
                "",
                vec![
                    self.capture_retention_row(cx),
                    self.log_retention_row(cx),
                    self.delete_now_row(cx),
                ],
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[gpui::test]
    fn interval_choices_keep_unlisted_saved_values_and_fetch_makes_the_profile_custom(
        cx: &mut gpui::TestAppContext,
    ) {
        let (workspace, cx, _, _) = super::super::tests::thread_menu_workspace(cx);
        workspace.update_in(cx, |ws, _, cx| {
            ws.maintenance.prefs.activity.profile = super::background::Profile::Balanced;
            ws.set_maintenance_choice("settings-fetch-interval", "300", cx);
            assert_eq!(ws.maintenance.prefs.fetch_seconds, 300);
            assert_eq!(
                ws.maintenance.prefs.activity.profile,
                super::background::Profile::Custom
            );
            ws.set_maintenance_choice("settings-log-retention", "14", cx);
            assert_eq!(ws.maintenance.prefs.retention_days, 14);
            assert_eq!(ws.retention_options(30).len(), 6);
            let saved = ws.retention_options(45);
            assert!(saved
                .iter()
                .any(|o| o.value.as_ref() == "45" && o.label == "45 days"));
        });
    }

    #[gpui::test]
    fn sleep_prevention_tracks_overlapping_agent_turns_and_releases_on_disable(
        cx: &mut gpui::TestAppContext,
    ) {
        let (workspace, cx, _, _) = super::super::tests::thread_menu_workspace(cx);
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.maintenance.prefs.keep_awake = true;
            for thread in &workspace.threads {
                thread.chat.update(cx, |c, _| c.is_streaming = true);
            }
            workspace.update_sleep_prevention(cx);
        });
        cx.run_until_parked();
        assert_eq!(cx.active_idle_sleep_preventions(), 1);
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.threads[0]
                .chat
                .update(cx, |c, _| c.is_streaming = false);
            workspace.update_sleep_prevention(cx);
        });
        cx.run_until_parked();
        assert_eq!(cx.active_idle_sleep_preventions(), 1);
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.maintenance.prefs.keep_awake = false;
            workspace.update_sleep_prevention(cx);
        });
        cx.run_until_parked();
        assert_eq!(cx.active_idle_sleep_preventions(), 0);
    }
}
