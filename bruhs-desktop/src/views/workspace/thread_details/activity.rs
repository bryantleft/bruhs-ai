use super::*;
use bruhs_models::num::ToFloatLossy as _;

impl Workspace {
    fn detail_tasks_row(&self, running_tasks: usize, cx: &Context<'_, Self>) -> AnyElement {
        self.detail_action(
            "detail-tasks",
            assets::LIST_CHECKS_ICON_PATH,
            if running_tasks > 0 {
                format!("Tasks ({running_tasks} running)")
            } else {
                "Tasks".to_owned()
            },
            cx,
            |this, _, cx| {
                this.set_tasks_panel_visible(
                    tasks_panel_visibility_after_toggle(this.tasks_panel_visible),
                    cx,
                );
            },
        )
    }

    pub(super) fn thread_active_rows(
        &self,
        thread: &DesktopThread,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let prefs = self.appearance.thread_details;
        let running_tasks = thread.chat.read(cx).running_tasks_count;
        let mut rows = Vec::new();
        if running_tasks > 0 {
            rows.push(self.detail_tasks_row(running_tasks, cx));
        }
        if prefs.servers {
            for (id, name, url) in self
                .terminal_panel
                .read(cx)
                .thread_server_previews(&thread.id, cx)
            {
                rows.push(self.detail_action(
                    format!("detail-server-{id}"),
                    assets::TOOL_GLOBE_ICON_PATH,
                    format!("Preview: {name}"),
                    cx,
                    move |this, w, cx| this.show_action_preview(&url, w, cx),
                ));
            }
        }
        if prefs.automations {
            for (id, title) in self
                .reactive_automations
                .read(cx)
                .tasks_for_thread(&thread.id)
            {
                rows.push(self.detail_action(
                    format!("detail-automation-{id}"),
                    assets::CLOCK_ICON_PATH,
                    title,
                    cx,
                    move |this, w, cx| {
                        this.open_settings(&OpenSettings, w, cx);
                        this.set_settings_section(SettingsSection::ScheduledTasks, cx);
                        this.reactive_automations
                            .update(cx, |p, cx| p.open_task_by_id(&id, w, cx));
                    },
                ));
            }
        }
        rows
    }

    pub(super) fn thread_activity_rows(
        &self,
        thread: &DesktopThread,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let chat = thread.chat.read(cx);
        let prefs = self.appearance.thread_details;
        let provider = prefs
            .usage
            .then(|| AgentProvider::for_model(&chat.model_id))
            .filter(|provider| {
                matches!(
                    provider,
                    AgentProvider::Codex
                        | AgentProvider::Claude
                        | AgentProvider::OpenCode
                        | AgentProvider::Cursor
                        | AgentProvider::Grok
                        | AgentProvider::Antigravity
                )
            });
        let limit = chat.reported_limit.filter(|(generation, reset)| {
            prefs.usage
                && chat.is_quota_turn(*generation)
                && reset.is_none_or(|ms| ms > EpochMs::now().as_millis())
        });
        let context = prefs
            .context
            .then(|| chat.latest_context_reading())
            .flatten();
        if chat.running_tasks_count > 0
            && !prefs.resources
            && provider.is_none()
            && limit.is_none()
            && context.is_none()
        {
            return Vec::new();
        }
        let expanded = self.details.activity_expanded;
        let disclosure = web_button(
            "detail-activity",
            WebButtonVariant::Ghost,
            WebButtonSize::Small,
            ButtonState::Enabled,
        )
        .aria_label("Activity")
        .aria_expanded(expanded)
        .debug_selector(|| "detail-activity".into())
        .w_full()
        .h(px(28.))
        .justify_between()
        .text_xs()
        .text_color(theme::rambutan_400())
        .child("Activity")
        .child(
            svg()
                .path(if expanded {
                    assets::CHEVRON_DOWN_ICON_PATH
                } else {
                    assets::CHEVRON_RIGHT_ICON_PATH
                })
                .size(px(14.)),
        );
        let mut rows = vec![on_press_view(disclosure, cx, |this, _, cx| {
            this.details.activity_expanded = !this.details.activity_expanded;
            cx.notify();
        })
        .into_any_element()];
        if !expanded {
            return rows;
        }
        if chat.running_tasks_count == 0 {
            rows.push(self.detail_tasks_row(0, cx));
        }
        if prefs.resources {
            let id = thread.id.clone();
            let cwd = chat.worktree_path.as_ref().unwrap_or(&chat.project_path);
            let path = (chat.project_scoped && !cwd.is_empty()).then(|| cwd.clone());
            let matching = self
                .details
                .measurement
                .as_ref()
                .filter(|(key, folder, _)| key == &id && folder == &path);
            if let Some((_, _, text)) = matching {
                rows.push(detail_sample("detail-resource-sample", text.clone()));
            }
            let button = bruhs_ui::card::menu_row(
                "measure-thread-usage",
                assets::ACTIVITY_ICON_PATH,
                "Measure resource usage",
                ButtonState::disabled_if(self.details.measuring),
            );
            rows.push(
                on_press_view(button, cx, move |this, _, cx| {
                    this.measure_thread_usage(id.clone(), path.clone(), cx);
                })
                .into_any_element(),
            );
        }
        if let Some(provider) = provider {
            rows.push(usage::ThreadUsage(provider).into_any_element());
        }
        if let Some((_, reset)) = limit {
            let text = reset
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map_or_else(
                    || "Usage limit reached".into(),
                    |t| {
                        let local = t.with_timezone(&chrono::Local);
                        format!(
                            "Usage limit resets {}",
                            local.format(crate::clock_format::pattern())
                        )
                    },
                );
            rows.push(detail_meta(
                "detail-turn-limit",
                assets::CIRCLE_ALERT_ICON_PATH,
                text,
            ));
        }
        if let Some(reading) = context {
            rows.push(detail_meta(
                "detail-context",
                bruhs_ui::icons::GAUGE,
                format!(
                    "Context: {:.0}% ({} / {} tokens)",
                    reading.percent(),
                    reading.used,
                    reading.window
                ),
            ));
        }
        rows
    }

    fn measure_thread_usage(
        &mut self,
        id: String,
        path: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.details.measuring {
            return;
        }
        self.details.measuring = true;
        self.details.measurement = Some((id.clone(), path.clone(), "Measuring…".into()));
        let app = cx.global::<DesktopState>().app.clone();
        let folder = path.clone();
        let thread = bruhs_models::ids::ThreadId::try_from(id.as_str()).ok();
        let request = cx.background_spawn(async move {
            let process = thread
                .as_ref()
                .and_then(|thread| app.thread_process(thread));
            let usage = process.and_then(|(_, pid)| diagnostics::process_snapshot(pid));
            let mut text = match (process, usage) {
                (None, _) => "No active local CLI".to_owned(),
                (Some(_), Some(usage))
                    if thread
                        .as_ref()
                        .and_then(|thread| app.thread_process(thread))
                        == process =>
                {
                    usage
                }
                _ => "CLI sample unavailable".to_owned(),
            };
            if let Some(folder) = folder {
                // du reports allocated storage and accounts for hard links and sparse files.
                let kib = std::process::Command::new("/usr/bin/du")
                    .args(["-sk", "."])
                    .current_dir(folder)
                    .output()
                    .ok()
                    .filter(|r| r.status.success())
                    .and_then(|r| String::from_utf8(r.stdout).ok())
                    .and_then(|s| s.split_whitespace().next()?.parse::<u64>().ok());
                text.push_str(&kib.map_or_else(
                    || "\nCheckout size unavailable".to_owned(),
                    |n| {
                        if n < 1024 {
                            format!("\nCheckout size: {n} KiB")
                        } else {
                            format!("\nCheckout size: {:.1} MiB", n.to_f64_lossy() / 1024.)
                        }
                    },
                ));
            }
            text
        });
        cx.spawn(async move |this, cx| {
            let text = request.await;
            let _ = this.update(cx, |this, cx| {
                this.details.measurement = Some((id, path, format!("Last measurement\n{text}")));
                this.details.measuring = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn detail_sample(id: &'static str, text: String) -> AnyElement {
    div()
        .debug_selector(move || id.into())
        .mx_1()
        .my_1()
        .px_2()
        .py_1p5()
        .rounded(px(6.))
        .bg(theme::longan_950().opacity(0.65))
        .border_1()
        .border_color(theme::longan_800().opacity(0.7))
        .font_family(theme::CODE_FONT_FAMILY)
        .text_size(px(11.5))
        .text_color(theme::rambutan_300())
        .child(text)
        .into_any_element()
}
