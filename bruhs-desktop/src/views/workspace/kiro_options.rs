use super::*;
use crate::views::chat::kiro::KiroChoices;
use bruhs_core::agent_extensions::kiro::{effort_levels, Agents, Selection};

impl Workspace {
    fn kiro_model_options<'a>(&self, model: &'a str) -> Option<(&Agents, &'a str)> {
        let (id, model) = model.strip_prefix("acp/")?.split_once('/')?;
        Some((
            self.acp_models
                .iter()
                .find(|i| i.id == id)?
                .kiro_agents
                .as_ref()?,
            model,
        ))
    }
    fn kiro_defaults_for(&self, path: &str, model: &str, fallback: bool) -> Selection {
        if fallback {
            return self.fallback_kiro.selection(model);
        }
        let global = self.default_kiro.selection(model);
        let local = self
            .project_defaults
            .get(path)
            .map(|p| p.kiro.selection(model))
            .unwrap_or_default();
        Selection {
            agent: local.agent.or(global.agent),
            effort: local.effort.or(global.effort),
        }
    }
    pub(super) fn seed_model_options(&self, thread: &DesktopThread, cx: &mut Context<'_, Self>) {
        let path = if thread.project_name.is_empty() {
            ""
        } else {
            thread.chat.read(cx).settings_project_path()
        };
        let requested = &self.current_model;
        let model = thread.chat.read(cx).model_id.clone();
        let used_fallback = model != *requested && self.model_for_new_thread(requested) == model;
        let options = self.kiro_defaults_for(path, &model, used_fallback);
        let native = self.thread_options_for(path, &model);
        thread.chat.update(cx, |chat, cx| {
            chat.model_options = native;
            chat.replace_model_catalog(self.thread_catalog.clone(), cx);
        });
        if !options.is_empty() {
            thread.chat.update(cx, |chat, cx| {
                chat.kiro_choices.set(&model, true, options.agent);
                chat.kiro_choices.set(&model, false, options.effort);
                cx.notify()
            });
        }
    }
    pub(super) fn choose_kiro_default(
        &mut self,
        id: &str,
        value: &str,
        cx: &mut Context<'_, Self>,
    ) {
        let fallback = id.starts_with("settings-fallback-");
        let agent =
            value == "inherit-agent" || value == "agent-default" || value.starts_with("agent=");
        let scope = self.settings_project_scope.clone();
        let model = if fallback {
            let Some(m) = self.fallback_model.as_ref() else {
                return;
            };
            m
        } else {
            self.project_defaults
                .get(&scope)
                .and_then(|p| p.model.as_ref())
                .unwrap_or(&self.current_model)
        }
        .clone();
        let Some((agents, slug)) = self.kiro_model_options(&model) else {
            return;
        };
        let value = if matches!(value, "inherit-agent" | "inherit-effort" | "agent-default") {
            None
        } else if agent {
            let Some(choice) = value
                .strip_prefix("agent=")
                .and_then(|id| agents.choices.iter().find(|a| a.value == id))
            else {
                return;
            };
            Some(choice.value.clone())
        } else if effort_levels(slug).0.contains(&value) {
            Some(value.into())
        } else {
            return;
        };
        let store: &mut KiroChoices = if fallback {
            &mut self.fallback_kiro
        } else if scope.is_empty() {
            &mut self.default_kiro
        } else {
            &mut self.project_defaults.entry(scope.clone()).or_default().kiro
        };
        store.set(&model, agent, value);
        if self
            .project_defaults
            .get(&scope)
            .is_some_and(|p| p == &project_defaults::ProjectDefaults::default())
        {
            self.project_defaults.remove(&scope);
        }
        self.persist_and_notify(cx);
    }
}
