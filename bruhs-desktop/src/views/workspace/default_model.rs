//! Choose a model for each new thread from the last turn and available runtimes.
use super::*;
use crate::views::model_browser;
use bruhs_core::agent::health::Status;
use bruhs_core::agent_extensions::availability::ProviderAvailability;
impl Workspace {
    pub(super) fn toggle_favorite_model(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        let key = model_browser::favorite_key(id);
        if !self.favorite_models.remove(&key) {
            self.favorite_models.insert(key);
        }
        for thread in &self.threads {
            thread.chat.update(cx, |chat, cx| {
                chat.replace_picker_favorites(&self.favorite_models, cx);
            });
        }
        self.sync_linked_model_favorites(cx);
        self.persist_and_notify(cx);
    }

    fn model_health(&self, model: &str) -> Option<Status> {
        let provider = AgentProvider::for_model(model);
        let key = if provider == AgentProvider::Acp {
            let (instance, _) = model.strip_prefix("acp/")?.split_once('/')?;
            &model[.."acp/".len() + instance.len()]
        } else {
            provider.as_str()
        };
        self.health_result
            .as_ref()?
            .iter()
            .find(|row| row.id == key)
            .map(|row| row.status)
    }

    pub(super) fn enabled_new_thread_model<'a>(
        &'a self,
        requested: &'a str,
        automatic: bool,
        prefs: &ProviderAvailability,
        instances: impl Fn() -> &'a [crate::views::acp_models::Instance],
    ) -> Option<&'a str> {
        let enabled = |model: &str| {
            if let Some(selection) = model.strip_prefix("acp/") {
                return selection.split_once('/').is_some_and(|(id, _)| {
                    instances().iter().any(|i| i.id == id && i.enabled(prefs))
                });
            }
            prefs.enabled(AgentProvider::for_model(model))
        };
        let catalog = || {
            [requested, self.current_model.as_str()]
                .into_iter()
                .chain(
                    self.thread_catalog
                        .models
                        .iter()
                        .map(|model| model.id.as_str()),
                )
                .filter(|id| enabled(id))
        };
        let acp = || {
            instances()
                .iter()
                .filter(|i| i.enabled(prefs))
                .filter_map(|i| i.choices.first())
                .map(|m| m.id.as_str())
        };
        let chosen = if automatic && self.health_result.is_some() {
            let ready = |id: &&str| {
                matches!(
                    self.model_health(id),
                    Some(Status::SignedIn | Status::Ready | Status::Configured)
                )
            };
            let installed = |id: &&str| self.model_health(id) != Some(Status::NotInstalled);
            catalog()
                .find(ready)
                .or_else(|| acp().find(ready))
                .or_else(|| catalog().find(installed))
                .or_else(|| acp().find(installed))
        } else {
            catalog().next().or_else(|| acp().next())
        }?;
        let fallback = self.model_for_new_thread(chosen);
        Some(if enabled(fallback) { fallback } else { chosen })
    }

    pub(super) fn model_enabled(&self, id: &str) -> bool {
        self.provider_availability.as_ref().is_ok_and(|prefs| {
            if let Some(rest) = id.strip_prefix("acp/") {
                return rest.split_once('/').is_some_and(|(instance, _)| {
                    self.acp_models
                        .iter()
                        .any(|i| i.id == instance && i.enabled(prefs))
                });
            }
            prefs.enabled(AgentProvider::for_model(id))
        })
    }

    pub(super) fn choose_settings_model(
        &mut self,
        value: &str,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let value = value.to_owned();
        let model = match value.as_str() {
            "inherit" => None,
            id if self.model_enabled(id)
                && (model_info(id).is_some()
                    || bruhs_models::agent::custom_model_selection(id).is_some()) =>
            {
                Some(value)
            }
            _ => return,
        };
        self.set_settings_open_dropdown(None);
        if self.settings_project_scope.is_empty() {
            match model {
                Some(id) => self.set_default_model(id, cx),
                None => self.save_default_model(None, cx),
            }
        } else {
            let scope = &self.settings_project_scope;
            let prefs = self.project_defaults.entry(scope.clone()).or_default();
            if prefs.model != model {
                prefs.model_options = Default::default();
            }
            prefs.model = model;
            if *prefs == Default::default() {
                self.project_defaults.remove(scope);
            }
            self.persist_and_notify(cx);
        }
    }
}
