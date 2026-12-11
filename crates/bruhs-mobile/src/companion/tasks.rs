use super::render::{button, keyed_button, label};
use super::*;
use bruhs_mobile_client::{vault::UncertainTask, Delivery};
use bruhs_models::agent::PermissionMode;
use bruhs_models::coordination::{
    CoordinationCommand as Command, Isolation, NewTask, Relationship, TaskState,
};

pub(super) enum TaskAction {
    Command(Box<Command>),
    Proposal(String),
}
pub(super) struct TaskForm {
    base: TextField,
    isolated: bool,
    permission: PermissionMode,
    title: TextField,
    path: TextField,
    model: TextField,
    prompt: TextField,
}
impl TaskAction {
    fn command(cmd: Command) -> Self {
        Self::Command(Box::new(cmd))
    }
}
impl TaskForm {
    pub(super) fn new(w: &mut Window, cx: &mut App) -> Self {
        let mut field = |hint: &str, multi| {
            let field = TextField::new(multi, w, cx);
            field.set_placeholder(hint.to_owned(), w, cx);
            field
        };
        let base = field("Worktree base branch", false);
        let form = Self {
            base,
            isolated: true,
            permission: PermissionMode::Default,
            title: field("Title", false),
            path: field("Project path on host", false),
            model: field("Model", false),
            prompt: field("Task instructions", true),
        };
        form.base.set_value("main", w, cx);
        form
    }
}
impl Companion {
    pub(super) fn task_page(&self, mut pane: Div, cx: &Context<'_, Self>) -> Div {
        let Some(tasks) = &self.tasks else {
            return pane.child(page_title("Tasks"));
        };
        let enabled = self.online && self.task_pending.is_none() && self.foreground;
        if let Some(pending) = &self.task_pending {
            let marker = pending.id;
            pane = pane
                .child(super::render::feedback(
                    "task-delivery",
                    BannerTone::Warning,
                    format!(
                        "{} may have reached the host. Review its current state before continuing.",
                        pending.description
                    ),
                ))
                .child(button(
                    "I checked the host",
                    false,
                    self.online && self.foreground && self.task_checked,
                    cx,
                    move |s, _, cx| {
                        if !s.foreground
                            || !s.online
                            || !s.task_checked
                            || s.task_pending.as_ref().map(|p| p.id) != Some(marker)
                        {
                            return;
                        }
                        if let Some(h) = &s.selected {
                            match s.vault.save_task_pending(h, None) {
                                Ok(()) => {
                                    s.task_pending = None;
                                    s.task_checked = false;
                                }
                                Err(e) => s.status = Some((BannerTone::Error, e.message)),
                            }
                        }
                        cx.notify();
                    },
                ));
        }
        if let Some(form) = &self.task_form {
            pane = pane
                .child(page_title("New task"))
                .child(form.title.element("Title", false))
                .child(form.path.element("Project path on host", false))
                .child(form.model.element("Model", false))
                .child(form.prompt.element("Task instructions", false));
            let mut permissions = div()
                .id("permission-modes")
                .role(Role::RadioGroup)
                .aria_label("Permission mode")
                .flex()
                .flex_col()
                .gap_1();
            for (name, mode) in [
                ("Plan", PermissionMode::Plan),
                ("Ask first", PermissionMode::Default),
                ("Accept edits", PermissionMode::AcceptEdits),
                ("Full access", PermissionMode::BypassPermissions),
            ] {
                permissions = permissions.child(super::render::choice(
                    name,
                    name,
                    ChoiceKind::Radio,
                    mode == form.permission,
                    enabled,
                    cx,
                    move |s, _, cx| {
                        if let Some(f) = &mut s.task_form {
                            f.permission = mode;
                        }
                        cx.notify();
                    },
                ));
            }
            pane = pane.child(permissions);
            let mut locations = div()
                .id("task-locations")
                .role(Role::RadioGroup)
                .aria_label("Task folder")
                .flex()
                .flex_col()
                .gap_1();
            for (name, isolated) in [("New worktree", true), ("Current folder", false)] {
                locations = locations.child(super::render::choice(
                    name,
                    name,
                    ChoiceKind::Radio,
                    isolated == form.isolated,
                    enabled,
                    cx,
                    move |s, _, cx| {
                        if let Some(f) = &mut s.task_form {
                            f.isolated = isolated;
                        }
                        cx.notify();
                    },
                ));
            }
            pane = pane.child(locations);
            if form.isolated {
                pane = pane.child(form.base.element("Worktree base branch", false));
            } else {
                pane=pane.child(label("shared-folder","Edits share this folder with other work. Finish other writers before using it."));
            }
            return pane.child(button(
                "Start on host",
                true,
                enabled && tasks.can_control,
                cx,
                |s, _, cx| {
                    let Some(form) = &s.task_form else { return };
                    let value = |field: &TextField| field.value(cx).trim().to_owned();
                    if form.isolated && value(&form.base).is_empty() {
                        s.status = Some((
                            BannerTone::Error,
                            "Enter a base branch for the new worktree.".into(),
                        ));
                        cx.notify();
                        return;
                    }
                    let task = NewTask {
                        title: value(&form.title),
                        project_path: value(&form.path),
                        model: value(&form.model),
                        prompt: value(&form.prompt),
                        effort: None,
                        execution_timeout_seconds: None,
                        permission_mode: form.permission,
                        isolation: if form.isolated {
                            Isolation::Worktree {
                                base_branch: value(&form.base),
                            }
                        } else {
                            Isolation::Shared
                        },
                        spec_id: None,
                    };
                    if [&task.title, &task.project_path, &task.model, &task.prompt]
                        .iter()
                        .any(|v| v.is_empty())
                    {
                        s.status = Some((
                            BannerTone::Error,
                            "Enter a title, host path, model and instructions.".into(),
                        ));
                        cx.notify();
                        return;
                    }
                    s.task_action(
                        TaskAction::command(Command::Create {
                            task,
                            parent_id: None,
                        }),
                        "Create task",
                        cx,
                    );
                },
            ));
        }
        let task = self
            .task_id
            .as_ref()
            .and_then(|id| tasks.tasks.iter().find(|t| &t.id == id));
        let Some(task) = task else {
            pane = pane.child(page_title("Tasks"));
            if tasks.can_control {
                pane = pane.child(button("New task", true, enabled, cx, |s, w, cx| {
                    let form = TaskForm::new(w, cx);
                    let first = s.tasks.as_ref().and_then(|snapshot| snapshot.tasks.first());
                    form.model.set_value(
                        first
                            .map_or("codex/default", |task| task.model.as_str())
                            .to_owned(),
                        w,
                        cx,
                    );
                    if let Some(first) = first {
                        form.path.set_value(first.project_path.clone(), w, cx);
                    }
                    s.task_form = Some(form);
                    cx.notify();
                }));
            }
            for t in &tasks.tasks {
                let id = t.id.clone();
                pane = pane.child(keyed_button(
                    SharedString::from(format!("task-{id}")),
                    t.title.clone(),
                    false,
                    true,
                    cx,
                    move |s, w, cx| {
                        s.draft.set_value(
                            s.drafts.get(id.as_str()).cloned().unwrap_or_default(),
                            w,
                            cx,
                        );
                        s.task_id = Some(id.clone());
                        cx.notify();
                    },
                ));
            }
            if tasks.tasks.is_empty() {
                pane = pane.child(super::render::empty_state("empty-tasks").heading("No tasks"));
            }
            return pane;
        };
        pane = pane
            .child(page_title(task.title.clone()))
            .child(format!("{:?}", task.state));
        for (i, m) in task.messages.iter().enumerate() {
            pane = pane
                .child(label(("task-role", i), m.role.clone()))
                .child(label(("task-message", i), m.text.clone()));
        }
        if !task.live_output.is_empty() {
            pane = pane.child(label("live-output", task.live_output.clone()));
        }
        if let Some(err) = &task.error {
            pane = pane.child(super::render::feedback(
                "task-error",
                BannerTone::Error,
                err.clone(),
            ));
        }
        let id = task.id.clone();
        let owner = tasks.can_control;
        pane = pane
            .child(
                self.draft
                    .element(if owner { "Message" } else { "Proposal" }, false),
            )
            .child(button(
                if owner {
                    "Send message"
                } else {
                    "Submit proposal"
                },
                true,
                enabled,
                cx,
                move |s, _, cx| {
                    let prompt = s.draft.value(cx).trim().to_owned();
                    if prompt.is_empty() {
                        return;
                    }
                    if owner {
                        s.task_action(
                            TaskAction::command(Command::Send {
                                id: id.clone(),
                                prompt,
                            }),
                            "Send message",
                            cx,
                        );
                    } else {
                        s.task_action(TaskAction::Proposal(prompt), "Guest proposal", cx);
                    }
                },
            ));
        if !owner {
            return pane;
        }
        for (position, approval) in task.approvals.iter().enumerate() {
            pane = pane
                .child(label(
                    SharedString::from(format!("tool-{}", approval.id)),
                    approval.tool.clone(),
                ))
                .child(label(
                    SharedString::from(format!("input-{}", approval.id)),
                    approval.input.to_string(),
                ));
            for allow in [true, false] {
                let id = task.id.clone();
                let request = approval.id.clone();
                let label = if allow { "Approve" } else { "Deny" };
                pane = pane.child(keyed_button(
                    SharedString::from(format!("decision-{id}-{request}-{allow}")),
                    if task.approvals.len() == 1 {
                        format!("{label} {}", approval.tool)
                    } else {
                        format!("{label} {} (request {})", approval.tool, position + 1)
                    },
                    false,
                    enabled,
                    cx,
                    move |s, _, cx| {
                        s.task_action(
                            TaskAction::command(Command::Approval {
                                id: id.clone(),
                                request_id: request.clone(),
                                allow,
                            }),
                            label,
                            cx,
                        )
                    },
                ));
            }
        }
        let active = task.state.active() || task.state == TaskState::Ready;
        let mut controls = vec![];
        if active {
            controls.push((
                "Stop task and children",
                Command::Cancel {
                    id: task.id.clone(),
                },
            ));
        } else {
            controls.push((
                "Resume at reported reset",
                Command::ScheduleReset {
                    id: task.id.clone(),
                },
            ));
            if task.parent_id.is_some() {
                controls.push((
                    "Bring back answer",
                    Command::BringBack {
                        id: task.id.clone(),
                    },
                ));
            }
        }
        for (label, action) in controls {
            pane = pane.child(button(label, false, enabled, cx, move |s, _, cx| {
                s.task_action(TaskAction::command(action.clone()), label, cx)
            }));
        }
        for (label, kind) in [
            ("Ask side question", Relationship::SideChat),
            ("Verify work", Relationship::Verify),
        ] {
            let id = task.id.clone();
            let model = task.model.clone();
            pane = pane.child(button(label, false, enabled, cx, move |s, _, cx| {
                let prompt = if kind == Relationship::Verify {
                    "Verify the work and report findings.".into()
                } else {
                    s.draft.value(cx).trim().to_owned()
                };
                if prompt.is_empty() {
                    s.status = Some((BannerTone::Error, "Enter the side question first.".into()));
                    cx.notify();
                    return;
                }
                s.task_action(
                    TaskAction::command(Command::Fork {
                        id: id.clone(),
                        title: label.into(),
                        prompt,
                        relationship: kind,
                        model: model.clone(),
                        effort: None,
                        isolation: Isolation::Shared,
                    }),
                    label,
                    cx,
                )
            }));
        }
        pane
    }
    fn task_action(
        &mut self,
        action: TaskAction,
        description: &'static str,
        cx: &mut Context<'_, Self>,
    ) {
        let owner = self.tasks.as_ref().is_some_and(|t| t.can_control);
        if !self.online
            || self.task_pending.is_some()
            || !self.foreground
            || owner != matches!(action, TaskAction::Command(_))
        {
            return;
        }
        let Some(client) = self.client() else { return };
        let h = client.host().clone();
        let pending = UncertainTask {
            id: Uuid::new_v4(),
            description: description.into(),
            at: u64::try_from(now_ms()).unwrap_or_default(),
        };
        if let Err(e) = self.vault.save_task_pending(&h, Some(&pending)) {
            self.status = Some((BannerTone::Error, e.message));
            cx.notify();
            return;
        }
        self.cancel();
        self.task_pending = Some(pending);
        self.task_checked = false;
        let sent = match &action {
            TaskAction::Proposal(prompt) => Some(prompt.clone()),
            TaskAction::Command(command) => match command.as_ref() {
                Command::Send { prompt, .. } => Some(prompt.clone()),
                _ => None,
            },
        };
        self.run(
            cx,
            async move {
                let result = match action {
                    TaskAction::Command(cmd) => client.task_command(&cmd).await.map(Some),
                    TaskAction::Proposal(text) => client.proposal(&text).await.map(|_| None),
                };
                Ok(result)
            },
            move |s, result, w, cx| {
                if result.is_ok()
                    || result
                        .as_ref()
                        .is_err_and(|e| e.delivery == Some(Delivery::Rejected))
                {
                    if let Err(e) = s.vault.save_task_pending(&h, None) {
                        s.status = Some((BannerTone::Error, e.message));
                        return;
                    }
                    s.task_pending = None;
                }
                match result {
                    Ok(snapshot) => {
                        if let Some(snapshot) = snapshot {
                            s.tasks = Some(snapshot)
                        }
                        if sent
                            .as_ref()
                            .is_some_and(|text| text == s.draft.value(cx).trim())
                        {
                            s.draft.set_value("", w, cx);
                            s.save_draft(cx);
                        }
                        s.task_form = None;
                        s.status = Some((
                            BannerTone::Success,
                            format!("{description} accepted by the host."),
                        ));
                    }
                    Err(e) => {
                        s.request_failed(e, w, cx);
                    }
                }
            },
        );
    }
}
