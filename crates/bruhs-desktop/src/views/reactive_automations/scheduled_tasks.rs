//! Scheduled prompts are backed by the same saved sources and subscriptions as Automations.
use super::*;
mod task_rows;
use bruhs_ui::{
    scroll::ScrollableElement,
    zoom::{css_px, px},
};

#[derive(IntoElement)]
pub(crate) struct ScheduledTaskSettings {
    pub panel: Entity<ReactiveAutomations>,
    pub project: String,
    pub initial_project: String,
    pub initial_model: String,
    pub card_width: f32,
}

impl RenderOnce for ScheduledTaskSettings {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.panel.update(cx, |panel, cx| {
            panel.last_scheduled_render = Some(Instant::now());
            if !panel.loaded {
                panel.refresh_snapshot(cx);
            }
            if let Some(id) = &panel.task_dialog.menu_task {
                let available = panel.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot
                        .subscriptions
                        .iter()
                        .find(|s| &s.id == id)
                        .and_then(|sub| AutomationSetup::from_subscription(snapshot, sub))
                        .is_some_and(|setup| {
                            scheduled(&setup.source.kind)
                                && (self.project.is_empty()
                                    || setup.agent.project_path == self.project)
                        })
                });
                if !available {
                    panel.task_dialog.menu_task = None;
                }
            }
            if panel.task_dialog.restore_focus && !panel.scheduled_editor_open() {
                panel.task_dialog.restore_focus = false;
                panel.task_dialog.return_focus.focus(window, cx);
            }
            panel.render_scheduled_tasks(
                &self.project,
                self.initial_project,
                self.initial_model,
                self.card_width,
                cx,
            )
        })
    }
}

#[derive(IntoElement)]
pub(crate) struct ScheduledTaskDialog {
    pub host_field: Div,
    pub panel: Entity<ReactiveAutomations>,
    pub projects: Vec<bruhs_ui::dropdown::DropdownOption>,
    pub project_models: HashMap<String, String>,
    pub default_model: String,
    pub favorites: crate::views::model_browser::Favorites,
    pub toggle_favorite: task_choices::ToggleFavorite,
}

struct DeleteConfirmation {
    title: String,
    cancel: FocusHandle,
    origin: Option<FocusHandle>,
    accepted: tokio::sync::oneshot::Sender<()>,
}

pub(super) struct TaskDialogState {
    delete: Option<DeleteConfirmation>,
    start: FocusHandle,
    end: FocusHandle,
    return_focus: FocusHandle,
    origin: Option<String>,
    pub(super) scroll: ScrollHandle,
    pub(super) focus_on_open: bool,
    restore_focus: bool,
    pub(super) history: Option<super::task_deliveries::DeliveryHistory>,
    menu_task: Option<String>,
    menu_items: [FocusHandle; 3],
}

impl TaskDialogState {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            start: cx.focus_handle(),
            end: cx.focus_handle(),
            return_focus: cx.focus_handle().tab_stop(true),
            origin: None,
            scroll: ScrollHandle::new(),
            focus_on_open: false,
            restore_focus: false,
            delete: None,
            history: None,
            menu_task: None,
            menu_items: std::array::from_fn(|_| cx.focus_handle()),
        }
    }
}

impl RenderOnce for ScheduledTaskDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.panel.update(cx, |panel, cx| {
            let deleting = panel.task_dialog.delete.is_some();
            let editing = !deleting && panel.task_dialog.history.is_none();
            if editing { panel.refresh_task_models(false, cx); }
            let (title, description, form, footer) =
                if let Some(prompt) = &panel.task_dialog.delete {
                    if panel.task_dialog.focus_on_open {
                        panel.task_dialog.focus_on_open = false;
                        prompt.cancel.focus(window, cx);
                    }
                    let footer = task_footer()
                        .child(control_as("schedule-delete-cancel", "Cancel", false, false)
                            .debug_selector(|| "schedule-delete-cancel".into())
                            .track_focus(&prompt.cancel)
                            .on_activate(cx, |panel, w, cx| panel.answer_schedule_delete(false, w, cx)))
                        .child(styled_control("schedule-delete-confirm", "Confirm", false, WebButtonVariant::Destructive)
                            .debug_selector(|| "schedule-delete-confirm".into())
                            .on_activate(cx, |panel, w, cx| panel.answer_schedule_delete(true, w, cx)));
                    (
                        prompt.title.clone(),
                        "This permanently removes the schedule. The agent and its past runs stay available.",
                        div().into_any_element(),
                        footer,
                    )
                } else if let Some(history) = &panel.task_dialog.history {
                    if panel.task_dialog.focus_on_open {
                        panel.task_dialog.focus_on_open = false;
                        history.initial_focus.focus(window, cx);
                    }
                    panel.render_task_deliveries(history, cx)
                } else {
                    let Some(Editor::Automation(editor)) = &panel.editor else {
                        return div().into_any_element();
                    };
                    let title = editor.task_title();
                    if panel.task_dialog.focus_on_open {
                        panel.task_dialog.focus_on_open = false;
                        editor.first_task_field(cx).focus(window, cx);
                    }
                    let choices = if editor.locked_agent().is_some() {
                        let model=editor.picker.displayed_thread().and_then(|choice| choice.desktop_model.as_deref().or(choice.agent_model.as_deref()).or_else(||
                            panel.snapshot.as_ref()?.agents.iter().find(|a| a.id == choice.agent_id).map(|a| a.model.as_str())));
                        editor.shared_task_choices(model)
                    } else {
                        panel.render_task_choices(
                            editor,
                            self.projects,
                            self.project_models,
                            self.default_model,
                            self.favorites,
                            self.toggle_favorite,
                            cx,
                        )
                    };
                    let form = panel.render_automation_form(editor, Some((self.host_field, choices.0, choices.1)), cx);
                    let footer = task_footer()
                        .child(
                            ghost_control("scheduled-task-cancel", "Cancel", panel.busy)
                                .on_activate(cx, |this, window, cx| this.dismiss_scheduled_task(window, cx)),
                        )
                        .child(
                            control_as(
                                "scheduled-task-save",
                                editor.task_save_label(),
                                panel.busy || editor.host_request.is_some(),
                                true,
                            )
                            .on_activate(cx, |this, _, cx| this.review_automation(cx)),
                        );
                    (
                        title.to_string(),
                        "Run a prompt on a schedule or when a webhook arrives.",
                        form.into_any_element(),
                        footer,
                    )
                };
            let viewport = window.viewport_size();
            let max_height = px((css_px(viewport.height) - 80.).clamp(1., 720.));
            let max_width = if deleting { 512. } else if editing { 680. } else { 672. };
            let dialog = div()
                .id("scheduled-task-dialog")
                .debug_selector(|| "scheduled-task-dialog".into())
                .role(if deleting { Role::AlertDialog } else { Role::Dialog })
                .aria_label(title.clone())
                .track_focus(&panel.task_dialog.start)
                .tab_group()
                .on_action(
                    cx.listener(|this, _: &bruhs_ui::actions::CloseOverlays, window, cx| {
                        cx.stop_propagation();
                        this.close_scheduled_overlay(window, cx);
                    }),
                )
                .on_click(|_, _, cx| cx.stop_propagation())
                .flex()
                .flex_col()
                .overflow_hidden()
                .w(px((css_px(viewport.width) - 32.).clamp(1., max_width)))
                .max_h(max_height)
                .when(editing, |el| el.h(max_height))
                .rounded(px(14.))
                .border_1()
                .border_color(theme::ring_modal())
                .bg(theme::longan_950())
                .text_color(theme::rambutan_100())
                .font_family(theme::UI_FONT_FAMILY)
                .child(
                    div()
                        .flex_shrink_0()
                        .px_4()
                        .py_3()
                        .when(deleting, |el| el.p_6())
                        .when(!deleting, |el| el.border_b_1())
                        .border_color(theme::ring_modal())
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .min_w_0()
                                .child(
                                    heading(title)
                                        .text_size(px(17.))
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(muted(description)),
                        )
                        .when(!deleting, |el| el.child(
                            web_button(
                                "scheduled-task-close",
                                WebButtonVariant::Ghost,
                                WebButtonSize::IconSmall,
                                ButtonState::disabled_if(panel.busy),
                            )
                            .aria_label("Close dialog")
                            .debug_selector(|| "scheduled-task-close".into())
                            .child(
                                svg()
                                    .path(crate::assets::CLOSE_ICON_PATH)
                                    .size(px(theme::ICON_PX))
                                    .text_color(theme::rambutan_400()),
                            )
                            .on_activate(cx, |this, window, cx| this.dismiss_scheduled_task(window, cx)),
                        )),
                )
                .when(!deleting, |el| el.child(
                    div()
                        .id("scheduled-task-dialog-scroll")
                        .debug_selector(|| "scheduled-task-dialog-scroll".into())
                        .when(editing, |el| el.flex_1())
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&panel.task_dialog.scroll)
                        .child(div().p_4().child(form))
                        .vertical_scrollbar(&panel.task_dialog.scroll),
                ))
                .when_some(
                    panel
                        .error
                        .as_ref()
                        .or(panel.load_error.as_ref())
                        .filter(|_| editing),
                    |el, error| {
                        el.child(
                            muted(error.clone())
                                .id("task-save-error")
                                .debug_selector(|| "task-save-error".into())
                                .role(Role::Alert)
                                .aria_label(error.clone())
                                .px_4()
                                .py_2()
                                .text_color(theme::lychee_300()),
                        )
                    },
                )
                .child(footer)
                .child(div().size(px(0.)).track_focus(&panel.task_dialog.end));
            div()
                .id("scheduled-task-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::longan_950().opacity(0.68))
                .on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    if this.task_dialog.delete.is_some() {
                        this.answer_schedule_delete(false, window, cx);
                    } else {
                        this.dismiss_scheduled_task(window, cx);
                    }
                }))
                .child(dialog)
                .into_any_element()
        })
    }
}

pub(super) fn task_footer() -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .justify_end()
        .gap_2()
        .px_4()
        .py_3()
        .border_t_1()
        .border_color(theme::ring_modal())
}

fn scheduled(kind: &SourceKind) -> bool {
    kind.is_scheduled_task()
}

fn shared_agent(snapshot: &ReactiveSnapshot, task: &bruhs_models::reactive::Subscription) -> bool {
    snapshot
        .subscriptions
        .iter()
        .any(|other| other.agent_id == task.agent_id && other.id != task.id)
}

fn schedule_summary(kind: &SourceKind) -> String {
    let SourceKind::Schedule { every_ms } = kind else {
        return setup::source_summary(kind, None);
    };
    for (unit, label) in [(86_400_000, "day"), (3_600_000, "hour"), (60_000, "minute")] {
        if every_ms.is_multiple_of(unit) {
            let count = every_ms / unit;
            return if count == 1 {
                format!("Every {label}")
            } else {
                format!("Every {count} {label}s")
            };
        }
    }
    setup::source_summary(kind, None)
}

fn relative_next_run(due: bruhs_models::EpochMs, now: bruhs_models::EpochMs) -> String {
    let remaining = due.as_millis() - now.as_millis();
    if remaining <= 0 {
        return bruhs_models::time::format_relative_ms(
            due,
            now,
            bruhs_models::time::RelativeTimeStyle::Ago,
        );
    }
    let minutes = remaining.cast_unsigned().div_ceil(60_000);
    match minutes {
        1 => "in under a minute".into(),
        2..60 => format!("in {minutes}m"),
        _ => {
            let hours = (minutes + 30) / 60;
            if hours < 24 {
                format!("in {hours}h")
            } else {
                format!("in {}d", (hours + 12) / 24)
            }
        }
    }
}

fn schedule_timing(setup: &AutomationSetup, snapshot: &ReactiveSnapshot) -> Stateful<Div> {
    let deadlines = snapshot.next_run_by_source.as_ref();
    let due = deadlines
        .and_then(|times| times.get(&setup.source.id))
        .copied();
    task_timing_label(
        &setup.subscription.id,
        &setup.source.kind,
        setup.enabled(),
        due,
        deadlines.is_some(),
    )
}

fn task_timing_label(
    id: &str,
    kind: &SourceKind,
    enabled: bool,
    due: Option<bruhs_models::EpochMs>,
    known: bool,
) -> Stateful<Div> {
    let (label, exact) = if !enabled {
        ("Paused".into(), None)
    } else if *kind == SourceKind::Webhook {
        ("Listening".into(), None)
    } else if let Some(due) = due {
        (
            format!(
                "Next run {}",
                relative_next_run(due, bruhs_models::EpochMs::now())
            ),
            Some(local_time(due)),
        )
    } else if known {
        ("Not scheduled".into(), None)
    } else {
        // Older hosts do not report deadlines.
        ("Enabled".into(), None)
    };
    let kind_label = schedule_summary(kind);
    let summary = format!("{kind_label}, {label}");
    div()
        .id(SharedString::from(format!("task-timing-{id}")))
        .role(Role::Label)
        .aria_label(summary)
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .px(px(6.))
                .py(px(1.5))
                .rounded(px(4.))
                .bg(theme::longan_800())
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(theme::rambutan_300())
                .child(kind_label),
        )
        .child(muted(label))
        .when_some(exact, |line, time| {
            line.aria_description(time.clone())
                .tooltip(move |window, cx| {
                    bruhs_ui::tooltip::Tooltip::new(time.clone()).build(window, cx)
                })
        })
}

pub(crate) fn linked_scheduled_row(
    id: String,
    task: &ScheduledTaskSummary,
    controls: Div,
    thread_link: Option<AnyElement>,
) -> AnyElement {
    let timing = task_timing_label(&id, &task.schedule, task.enabled, task.next_run_at, true);
    div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .role(Role::Group)
        .aria_label(format!("Scheduled task {}", task.title))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_4()
        .py_3()
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(heading(task.title.clone()))
                .when(!task.project_path.is_empty(), |info| {
                    info.child(muted(task.project_path.clone()))
                })
                .child(timing)
                .children(thread_link),
        )
        .child(controls)
        .into_any_element()
}

pub(super) struct LinkedEdit {
    pub(super) host: crate::views::workspace::TaskEditorHost,
    revision: Option<String>,
    locked: bool,
    previous: Option<LinkedTaskSave>,
}

impl ReactiveAutomations {
    pub(crate) fn linked_editor(
        host: crate::views::workspace::TaskEditorHost,
        task: Option<LinkedTaskDefinition>,
        path: Option<&str>,
        model: &str,
        w: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let shares_conversations = host.shares_conversations();
        let session = LinkedEdit {
            host,
            revision: task.as_ref().map(|t| t.revision.clone()),
            locked: task.as_ref().is_some_and(|t| t.agent_locked),
            previous: None,
        };
        let mut panel = Self::with_linked_task(Some(session), false, cx);
        let mut snapshot = ReactiveSnapshot::default();
        if shares_conversations {
            let mut selected = std::collections::BTreeMap::new();
            if let Some((task, choice)) = task
                .as_ref()
                .and_then(|t| Some((t, t.conversation.as_ref()?)))
            {
                let id = task.setup.subscription.id.clone();
                snapshot
                    .task_threads
                    .insert(id.clone(), choice.thread_id.clone());
                if task.conversation_chosen {
                    selected.insert(id, choice.clone());
                }
            }
            snapshot.selected_task_threads = Some(selected);
        }
        let original = task.as_ref().and_then(|t| t.conversation.clone());
        let setup = task.map(|t| t.setup);
        if let Some(s) = &setup {
            snapshot.agents.push(s.agent.clone());
            snapshot.sources.push(s.source.clone());
            snapshot.subscriptions.push(s.subscription.clone());
        }
        panel.snapshot = Some(snapshot);
        panel.loaded = true;
        let new = setup.is_none();
        panel.edit_scheduled_task(setup, w, cx);
        if let (Some(choice), Some(Editor::Automation(e))) = (original, &mut panel.editor) {
            e.picker.original_thread = Some(choice);
        }
        if let (true, Some(Editor::Automation(e))) = (new, &panel.editor) {
            e.set_project_path(path.unwrap_or_default(), w, cx);
            e.set_task_model(model, w, cx);
        }
        panel
    }

    pub(crate) fn new_task_focus(&self) -> FocusHandle {
        self.task_dialog.return_focus.clone()
    }

    pub(crate) fn switched_task_panel(
        host: Option<crate::views::workspace::TaskEditorHost>,
        local: &Entity<Self>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let session = host.map(|host| LinkedEdit {
            host,
            revision: None,
            locked: false,
            previous: None,
        });
        let mut panel = Self::with_linked_task(session, false, cx);
        if let Some(session) = &panel.linked_task {
            let snapshot = ReactiveSnapshot {
                selected_task_threads: session.host.shares_conversations().then(Default::default),
                ..Default::default()
            };
            panel.snapshot = Some(snapshot);
        } else {
            panel.snapshot = local.read(cx).snapshot.clone();
            if panel.snapshot.is_none() {
                panel.refresh_snapshot(cx);
            }
        }
        panel
    }

    pub(crate) fn task_host_menu(&self) -> Option<(bool, bool)> {
        let Some(Editor::Automation(e)) = &self.editor else {
            return None;
        };
        (e.scheduled_form && e.is_new && !self.busy)
            .then_some((e.host_menu_open, e.host_request.is_some()))
    }

    pub(crate) fn toggle_task_hosts(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(Editor::Automation(e)) = &mut self.editor {
            e.host_menu_open = !e.host_menu_open;
            e.picker.open = None;
            e.checkout.close();
            e.task_thread_open = false;
            e.open_filter = None;
            e.security.encoding_open = false;
            cx.notify();
        }
    }

    pub(crate) fn select_task_host(
        &mut self,
        request: Option<bruhs_models::Uuid>,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(Editor::Automation(e)) = &mut self.editor {
            e.host_menu_open = false;
            e.host_request = request;
            self.error = None;
            cx.notify();
        }
    }

    pub(crate) fn awaits_task_host(&self, request: bruhs_models::Uuid) -> bool {
        matches!(&self.editor, Some(Editor::Automation(e)) if e.host_request == Some(request))
    }

    pub(crate) fn task_host_failed(&mut self, message: String, cx: &mut Context<'_, Self>) {
        self.select_task_host(None, cx);
        self.error = Some(message);
    }

    pub(crate) fn receive_task_draft(
        &mut self,
        origin: &Entity<Self>,
        project: &str,
        model: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let draft = origin.update(cx, |panel, cx| {
            panel.task_dialog.restore_focus = false;
            cx.notify();
            panel.editor.take()
        });
        let Some(Editor::Automation(mut draft)) = draft else {
            return;
        };
        let had_thread = draft.picker.displayed_thread().is_some();
        draft.checkout.change_host(had_thread, window, cx);
        draft.picker = task_choices::TaskPickerState::new(true, window, cx);
        draft.host_menu_open = false;
        draft.host_request = None;
        draft.set_project_path(project, window, cx);
        draft.set_task_model(model, window, cx);
        self.editor = Some(Editor::Automation(draft));
        self.task_dialog.focus_on_open = false;
        cx.notify();
    }

    pub(super) fn save_linked_task(
        &mut self,
        setup: AutomationSetup,
        enabled: bool,
        signing_secret: Option<WebhookSigningSecret>,
        destination: Option<TaskDestinationEdit>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.busy {
            return;
        }
        let Some(session) = &mut self.linked_task else {
            return;
        };
        let request_id = session
            .previous
            .as_ref()
            .filter(|e| {
                e.setup == setup
                    && e.enabled == enabled
                    && e.signing_secret == signing_secret
                    && e.destination == destination
            })
            .map_or_else(bruhs_models::Uuid::new_v4, |e| e.request_id);
        let edit = LinkedTaskSave {
            request_id,
            expected: session.revision.clone(),
            destination,
            setup,
            enabled,
            signing_secret,
        };
        session.previous = Some(edit.clone());
        let host = session.host.clone();
        self.busy = true;
        let operation = spawn_tokio(cx, async move { host.save(&edit).await });
        self.request = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(()) => {
                        this.editor = None;
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn tasks_for_thread(&self, thread: &str) -> Vec<(String, String)> {
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };
        let ids: std::collections::BTreeSet<_> = snapshot
            .runs
            .iter()
            .filter(|run| run.thread_id.as_str() == thread)
            .filter_map(|run| run.subscription_id.as_deref())
            .collect();
        snapshot
            .subscriptions
            .iter()
            .filter(|sub| {
                ids.contains(sub.id.as_str())
                    || snapshot
                        .task_threads
                        .get(&sub.id)
                        .is_some_and(|id| id.as_str() == thread)
            })
            .filter_map(|sub| AutomationSetup::from_subscription(snapshot, sub))
            .filter(|setup| scheduled(&setup.source.kind))
            .map(|setup| (setup.subscription.id.clone(), setup.title().to_owned()))
            .collect()
    }

    pub(crate) fn open_task_by_id(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let task = self.snapshot.as_ref().and_then(|snapshot| {
            let sub = snapshot.subscriptions.iter().find(|sub| sub.id == id)?;
            AutomationSetup::from_subscription(snapshot, sub)
        });
        if let Some(task) = task {
            self.edit_scheduled_task(Some(task), window, cx);
        }
    }

    pub(crate) fn automation_project_paths(&self) -> impl Iterator<Item = &str> {
        self.snapshot
            .iter()
            .flat_map(|snapshot| snapshot.agents.iter())
            .map(|agent| agent.project_path.as_str())
            .filter(|path| !path.is_empty())
    }

    pub(crate) fn scheduled_focus_bounds(&self) -> (FocusHandle, FocusHandle) {
        (self.task_dialog.start.clone(), self.task_dialog.end.clone())
    }

    pub(crate) fn scheduled_editor_open(&self) -> bool {
        self.task_dialog.delete.is_some()
            || self.task_dialog.history.is_some()
            || matches!(&self.editor, Some(Editor::Automation(editor)) if editor.scheduled_form)
    }

    pub(crate) fn close_scheduled_overlay(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(Editor::Automation(e)) = &mut self.editor {
            if e.host_menu_open {
                e.host_menu_open = false;
                cx.notify();
                return;
            }
        }
        if self.task_dialog.delete.is_some() {
            self.answer_schedule_delete(false, window, cx);
        } else if !self.escape_schedule_picker(window, cx) {
            self.dismiss_scheduled_task(window, cx);
        }
    }

    pub(crate) fn dismiss_scheduled_task(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(history) = self.task_dialog.history.take() {
            if let Some(focus) = history.return_focus {
                focus.focus(window, cx);
            }
            cx.notify();
        } else if self.scheduled_editor_open() && !self.busy {
            self.editor = None;
            self.error = None;
            cx.notify();
        }
    }

    pub(super) fn edit_scheduled_task(
        &mut self,
        setup: Option<AutomationSetup>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.busy || self.snapshot.is_none() {
            return;
        }
        let origin = setup.as_ref().map(|s| s.subscription.id.clone());
        let chosen = origin
            .as_ref()
            .and_then(|id| {
                self.snapshot
                    .as_ref()?
                    .selected_task_threads
                    .as_ref()?
                    .get(id)
            })
            .cloned();
        let original = setup
            .as_ref()
            .filter(|_| {
                self.snapshot
                    .as_ref()
                    .is_some_and(|s| s.selected_task_threads.is_some())
            })
            .and_then(|s| {
                Some(TaskThreadChoice {
                    agent_model: None,
                    desktop_model: None,
                    thread_id: self
                        .snapshot
                        .as_ref()?
                        .task_threads
                        .get(&s.subscription.id)?
                        .clone(),
                    title: s.title().to_owned(),
                    agent_id: s.agent.id.clone(),
                    checkout: s.subscription.task_checkout.clone(),
                })
            });
        let webhook_task = setup
            .as_ref()
            .filter(|setup| setup.source.kind == SourceKind::Webhook)
            .filter(|_| {
                self.snapshot
                    .as_ref()
                    .is_some_and(|s| s.can_address_task_webhooks)
            })
            .map(|setup| setup.subscription.id.clone());
        let new = setup.is_none();
        if let Some(setup) = setup {
            if !scheduled(&setup.source.kind) {
                return;
            }
            if self.linked_task.as_ref().is_some_and(|t| t.locked)
                || chosen.is_some()
                || self
                    .snapshot
                    .as_ref()
                    .is_some_and(|snapshot| shared_agent(snapshot, &setup.subscription))
            {
                let agent = setup.agent.id.clone();
                self.open_routine(Some(setup), &agent, window, cx);
            } else {
                self.open_automation(Some(setup), window, cx);
            }
        } else {
            self.open_automation(None, window, cx);
        }
        if let Some(Editor::Automation(editor)) = &mut self.editor {
            self.task_dialog.menu_task = None;
            self.task_dialog.origin = origin;
            editor.webhook_url = webhook_task.map(|task| {
                cx.new(|cx| {
                    task_webhook_url::TaskWebhookUrl::new(self.client.clone(), task, window, cx)
                })
            });
            self.task_dialog.scroll = ScrollHandle::new();
            self.task_dialog.restore_focus = true;
            self.task_dialog.focus_on_open = true;
            editor.picker.original_thread = chosen.clone().or(original);
            editor.picker.chosen_thread = chosen;
            editor.prepare_task_schedule(window, cx);
            if new {
                editor.subscription_mut().subscription.task_conversation =
                    TaskConversation::NewThread;
                editor.checkout.select("worktree");
            }
        }
        cx.notify();
    }

    pub(super) fn render_task_conversation(
        &self,
        editor: &setup::AutomationEditor,
        cx: &Context<'_, Self>,
    ) -> Div {
        use bruhs_ui::dropdown::{dropdown, DropdownGroup, DropdownOption, Listbox};
        let toggle = cx.weak_entity();
        let select = toggle.clone();
        let options = TaskConversation::ALL
            .into_iter()
            .map(|mode| DropdownOption {
                value: mode.key().into(),
                label: mode.label().into(),
                description: None,
            })
            .collect();
        let picker = dropdown(
            "schedule-conversation",
            "Task thread",
            editor.task_conversation().key(),
            vec![DropdownGroup {
                label: None,
                mark: None,
                options,
            }],
            if editor.task_thread_open {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            Rc::new(move |_, cx| {
                let _ = toggle.update(cx, |this, cx| {
                    if let Some(Editor::Automation(e)) = &mut this.editor {
                        e.task_thread_open = !e.task_thread_open;
                        e.picker.open = None;
                        e.open_filter = None;
                        e.security.encoding_open = false;
                        e.checkout.close();
                    }
                    cx.notify();
                });
            }),
            Rc::new(move |value, _, cx| {
                let Some(mode) = TaskConversation::ALL
                    .into_iter()
                    .find(|mode| mode.key() == value)
                else {
                    return;
                };
                let _ = select.update(cx, |this, cx| {
                    if let Some(Editor::Automation(e)) = &mut this.editor {
                        e.subscription_mut().subscription.task_conversation = mode;
                        e.task_thread_open = false;
                        if !mode.has_destination() {
                            e.picker.clear_thread();
                        }
                    }
                    cx.notify();
                });
            }),
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(muted("Destination"))
            .child(picker)
            .when(
                editor.task_conversation().has_destination()
                    && self
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.selected_task_threads.is_some()),
                |el| el.child(self.task_thread_picker(editor, cx)),
            )
            .child(muted(match editor.task_conversation() {
                TaskConversation::NewThread => {
                    "Each run starts a new thread with the selected workspace and model."
                }
                TaskConversation::Continue if editor.picker.displayed_thread().is_some() => {
                    "Each run continues this conversation in its workspace with its current model."
                }
                TaskConversation::Continue => {
                    "The first run starts a thread. Later runs continue its conversation."
                }
                TaskConversation::FreshSession => {
                    "Runs post to the same thread. Each starts a fresh provider session."
                }
                TaskConversation::Agent => "Runs use this agent’s own conversation.",
            }))
            .when(
                editor.task_conversation().has_destination()
                    && self
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.can_delete_task_threads),
                |el| el.child(muted("Deleting the thread also deletes this task.")),
            )
    }

    pub(crate) fn open_schedule_delete_confirmation(
        &mut self,
        title: String,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> tokio::sync::oneshot::Receiver<()> {
        let (accepted, answer) = tokio::sync::oneshot::channel();
        self.task_dialog.delete = Some(DeleteConfirmation {
            title,
            cancel: cx.focus_handle(),
            origin: window.focused(cx),
            accepted,
        });
        self.task_dialog.focus_on_open = true;
        cx.notify();
        answer
    }

    pub(crate) fn cancel_schedule_delete(&mut self) {
        // Leaving Settings drops the pending answer without performing the command.
        self.task_dialog.delete.take();
    }

    fn answer_schedule_delete(
        &mut self,
        confirm: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(prompt) = self.task_dialog.delete.take() {
            if let Some(origin) = prompt.origin {
                origin.focus(window, cx);
            }
            if confirm {
                let _ = prompt.accepted.send(());
            }
            cx.notify();
        }
    }

    fn confirm_delete_scheduled_task(
        &mut self,
        id: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let answer =
            self.open_schedule_delete_confirmation(format!("Delete “{name}”?"), window, cx);
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            if answer.await.is_ok() {
                let _ = this.update(cx, |this, cx| {
                    this.send_all(
                        vec![apply(ReactiveChange::DeleteSubscription { id })],
                        Scope::General,
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    fn render_scheduled_tasks(
        &self,
        project: &str,
        initial_project: String,
        initial_model: String,
        card_width: f32,
        cx: &Context<'_, Self>,
    ) -> Div {
        use crate::views::workspace::{
            SETTINGS_ROW_TITLE_TEXT_SIZE_PX as TITLE_PX, SETTINGS_ROW_X_PADDING_PX as INSET_PX,
        };
        // Stack task controls when the usable row width is below the inline breakpoint.
        let stacked = card_width - 2.0 * INSET_PX - 2.0 < theme::SETTINGS_INLINE_CONTENT_WIDTH_PX;
        // The settings rows' inset, so text lines up with the cards around it.
        let mut body = div().flex().flex_col().gap_3().px(px(INSET_PX)).py_3();
        if let Some(error) = self.error.as_ref().or(self.load_error.as_ref()) {
            body = body.child(
                muted(error.clone())
                    .id("scheduled-task-error")
                    .role(Role::Alert)
                    .text_color(theme::lychee_300()),
            );
        }
        let Some(snapshot) = &self.snapshot else {
            return body
                .child(muted(if self.reading {
                    "Loading scheduled tasks…"
                } else {
                    "Connect the local automation server to view scheduled tasks."
                }))
                .child(
                    ghost_control(
                        "scheduled-tasks-retry",
                        "Refresh",
                        self.reading || self.busy,
                    )
                    .on_activate(cx, |this, _, cx| this.refresh_snapshot(cx)),
                );
        };
        let tasks: Vec<_> = snapshot
            .subscriptions
            .iter()
            .filter_map(|sub| {
                let setup = AutomationSetup::from_subscription(snapshot, sub)?;
                (scheduled(&setup.source.kind)
                    && (project.is_empty() || setup.agent.project_path == project))
                    .then_some((sub, setup))
            })
            .collect();
        let new_task = control_as("settings-new-scheduled-task", "New task", self.busy, true)
            .flex_none()
            .when(
                self.task_dialog
                    .origin
                    .as_ref()
                    .is_none_or(|id| !tasks.iter().any(|(sub, _)| &sub.id == id)),
                |button| button.track_focus(&self.task_dialog.return_focus),
            )
            .on_activate(cx, move |this, window, cx| {
                this.edit_scheduled_task(None, window, cx);
                if let Some(Editor::Automation(editor)) = &this.editor {
                    editor.set_project_path(&initial_project, window, cx);
                    editor.set_task_model(&initial_model, window, cx);
                }
            });
        if tasks.is_empty() {
            let title = if project.is_empty() {
                "No scheduled tasks"
            } else {
                "No scheduled tasks in this project"
            };
            return body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .debug_selector(|| "scheduled-tasks-empty".into())
                                    .text_size(px(TITLE_PX))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::rambutan_100())
                                    .child(title),
                            )
                            .child(muted(
                                "Set a time for an agent to run a prompt automatically.",
                            )),
                    )
                    .child(new_task),
            );
        }
        body = body.child(div().flex().justify_end().child(new_task));
        for (sub, setup) in tasks {
            let title_id = format!("scheduled-task-name-{}", sub.id);
            let mut info = div()
                .min_w_0()
                .when(stacked, |info| info.w_full())
                .when(!stacked, |info| info.flex_1())
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    heading(setup.title().to_owned())
                        .id(SharedString::from(title_id.clone()))
                        .debug_selector(move || title_id)
                        .role(Role::Heading)
                        .aria_level(3)
                        .aria_label(setup.title().to_owned()),
                )
                .child(
                    muted(if let Some(prompt) = &sub.webhook_prompt {
                        prompt.clone()
                    } else if shared_agent(snapshot, sub)
                        || snapshot
                            .selected_task_threads
                            .as_ref()
                            .is_some_and(|all| all.contains_key(&sub.id))
                    {
                        sub.instructions.clone()
                    } else {
                        setup.agent.instructions.clone()
                    })
                    .line_clamp(2),
                )
                .child(schedule_timing(&setup, snapshot));
            if let Some(run) = snapshot
                .runs
                .iter()
                .find(|run| run.subscription_id.as_ref() == Some(&sub.id))
            {
                info = info.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(muted("Last run"))
                        .child(
                            div()
                                .px(px(6.))
                                .py(px(1.5))
                                .rounded(px(4.))
                                .bg(theme::longan_800())
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .text_color(theme::rambutan_200())
                                .child(run_label(run.status)),
                        ),
                );
            }
            if let Some(thread_id) = snapshot.task_threads.get(&sub.id) {
                let selected = snapshot
                    .selected_task_threads
                    .as_ref()
                    .and_then(|all| all.get(&sub.id));
                let live_title = selected
                    .filter(|c| c.desktop_model.is_some())
                    .and_then(|c| {
                        cx.try_global::<crate::app_state::ThreadCatalog>()?
                            .threads
                            .iter()
                            .find(|(id, _)| id == c.thread_id.as_str())
                            .map(|(_, title)| title.as_str())
                    });
                let title = live_title
                    .or_else(|| selected.map(|c| c.title.as_str()))
                    .unwrap_or_else(|| setup.title())
                    .to_owned();
                let label = if selected.is_some() {
                    title.clone()
                } else {
                    "Open thread".into()
                };
                let location = TaskThreadLocation {
                    task_id: sub.id.clone(),
                    agent_id: sub.agent_id.clone(),
                    thread_id: thread_id.clone(),
                    title,
                };
                let selector = format!("task-open-thread-{}", sub.id);
                info = info.child(bruhs_ui::press::on_press_view(
                    div()
                        .id(SharedString::from(selector.clone()))
                        .debug_selector(move || selector)
                        .role(Role::Link)
                        .tab_index(0)
                        .aria_label(format!("Open thread {}", location.title))
                        .cursor_pointer()
                        .underline()
                        .text_size(px(12.))
                        .text_color(theme::rambutan_300())
                        .hover(|e| e.text_color(theme::rambutan_100()))
                        .focus_visible(|e| e.text_color(theme::persimmon_300()))
                        .child(label),
                    cx,
                    move |_, _, cx| cx.emit(location.clone()),
                ));
            }
            if setup.source.kind == SourceKind::Webhook {
                if let Some(delivery) = snapshot
                    .events
                    .iter()
                    .filter(|event| event.source_id == sub.source_id)
                    .max_by_key(|event| event.created_at)
                {
                    if delivery.filtered_subscriptions.contains(&sub.id) {
                        info = info.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .px(px(6.))
                                        .py(px(1.5))
                                        .rounded(px(4.))
                                        .bg(theme::persimmon_500().opacity(0.16))
                                        .text_size(px(11.))
                                        .line_height(px(14.))
                                        .text_color(theme::persimmon_300())
                                        .child("Last delivery filtered"),
                                )
                                .child(muted(local_time(delivery.created_at))),
                        );
                    }
                }
            }
            let row = div()
                .id(SharedString::from(format!("scheduled-task-{}", sub.id)))
                .role(Role::Group)
                .aria_label(format!("Scheduled task {}", setup.title()))
                .flex()
                .when(stacked, |row| row.flex_col().items_start().gap_3())
                .when(!stacked, |row| row.items_center().justify_between().gap_8())
                .min_w_0()
                .py_3()
                .border_b_1()
                .border_color(theme::ring_modal())
                .child(info)
                .child(self.scheduled_row_actions(setup, cx));
            body = body.child(row);
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::relative_next_run;
    use ::core::prelude::v1::test;

    #[test]
    fn next_run_rounds_up_to_the_due_minute_then_to_hours_and_days() {
        use bruhs_models::EpochMs;
        let now = EpochMs::new(86_400_000).unwrap();
        for (offset, expected) in [
            (-60_000, "1m ago"),
            (0, "just now"),
            (1, "in under a minute"),
            (60_000, "in under a minute"),
            (60_001, "in 2m"),
            (59 * 60_000, "in 59m"),
            (60 * 60_000, "in 1h"),
            (90 * 60_000, "in 2h"),
            (24 * 3_600_000, "in 1d"),
        ] {
            let due = EpochMs::new(now.as_millis() + offset).unwrap();
            assert_eq!(relative_next_run(due, now), expected);
        }
    }
}
