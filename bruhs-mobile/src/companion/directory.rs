use super::render::{button, label};
use super::*;
use bruhs_models::logic::app_link::{PromptDestination, PromptLink, PromptRepository};
use std::collections::BTreeMap;

impl Companion {
    pub(super) fn directory(&self, mut pane: Div, cx: &Context<'_, Self>) -> Div {
        pane = pane
            .child(button("New thread", true, self.online, cx, |s, w, cx| {
                s.creating = true;
                s.status = None;
                s.repository.set_value("", w, cx);
                cx.notify();
            }))
            .child(self.search.element("Search threads or projects", false));
        if !self.threads.is_empty() {
            use bruhs_ui::tabs::{TabItem, TabStyle, Tabs};
            let view = cx.entity().downgrade();
            let tabs = Tabs::new(
                "thread-filters",
                "Thread filter",
                TabStyle::Segmented,
                usize::from(self.active_only),
            )
            .touch_targets()
            .fill()
            .items(
                ["All threads", "Active"]
                    .into_iter()
                    .map(|title| TabItem::new(title, title).child(title)),
            )
            .on_select(move |index, _, cx| {
                let _ = view.update(cx, |s, cx| {
                    s.active_only = index == 1;
                    s.thread_limit = PAGE_SIZE;
                    cx.notify();
                });
            });
            pane = pane.child(tabs);
        }
        let query = self.search.value(cx).trim().to_lowercase();
        let mut groups = BTreeMap::new();
        for t in &self.threads {
            if self.active_only && t.state == MobileThreadState::Idle && !t.needs_answer {
                continue;
            }
            let pinned = self.workspace.pinned.contains(&t.id);
            let state = Self::thread_state(t);
            if !query.split_whitespace().all(|word| {
                [
                    t.title.as_str(),
                    t.project.as_str(),
                    state,
                    if pinned { "pinned" } else { "" },
                ]
                .iter()
                .any(|part| part.to_lowercase().contains(word))
            }) {
                continue;
            }
            let group = if pinned {
                (0, "Pinned")
            } else if t.project.is_empty() {
                (2, "Without project")
            } else {
                (1, t.project.as_str())
            };
            groups.entry(group).or_insert_with(Vec::new).push(t);
        }
        let mut shown = 0;
        let total: usize = groups.values().map(Vec::len).sum();
        for ((order, group), mut rows) in groups {
            if shown >= self.thread_limit {
                break;
            }
            rows.sort_by_key(|t| (std::cmp::Reverse(t.updated_at_ms), &t.id));
            pane = pane.child(
                div()
                    .text_sm()
                    .text_color(theme::rambutan_400())
                    .child(label(
                        SharedString::from(format!("group-{order}-{group}")),
                        group.to_owned(),
                    )),
            );
            for t in rows.into_iter().take(self.thread_limit - shown) {
                pane = pane.child(self.thread_row(t, cx));
                shown += 1;
            }
        }
        if total > shown {
            pane = pane.child(button("More threads", false, true, cx, |s, _, cx| {
                s.thread_limit = s.thread_limit.saturating_add(PAGE_SIZE);
                cx.notify();
            }));
        } else if self.online && total == 0 {
            pane = pane.child(super::render::empty_state("empty-list").heading(
                if self.active_only && query.is_empty() {
                    "No active threads."
                } else if query.is_empty() {
                    "No threads yet."
                } else {
                    "No matching threads."
                },
            ));
        } else if self.catalog_at.is_none() && self.status.is_none() {
            pane = pane.child(super::render::feedback(
                "connecting",
                BannerTone::Info,
                "Connecting to your computer…",
            ));
        }
        self.outbox_list(pane, cx)
    }

    pub(super) fn creation_page(&self, mut pane: Div, cx: &Context<'_, Self>) -> Div {
        pane = pane
            .child(page_title("New thread"))
            .child(self.repository.element("GitHub repository", false));
        if self
            .session
            .as_ref()
            .is_some_and(|s| !s.device.scopes.contains(&MobileScope::LinkedDrafts))
        {
            pane = pane.child(label(
                "create-access",
                "Enable linked drafts for this phone in your computer’s pairing settings.",
            ));
        }
        pane.child(button(
            "Create thread",
            true,
            self.allowed(MobileScope::LinkedDrafts),
            cx,
            |s, _, cx| {
                let raw = s.repository.value(cx);
                let repository = if raw.trim().is_empty() {
                    None
                } else if let Some(repo) = PromptRepository::parse(&raw) {
                    Some(repo)
                } else {
                    s.status = Some((
                        BannerTone::Error,
                        "Enter a GitHub URL or owner/repository.".into(),
                    ));
                    cx.notify();
                    return;
                };
                let link = links::Linked::new_thread(PromptLink {
                    destination: PromptDestination::New {
                        repository,
                        model: None,
                    },
                    prompt: None,
                });
                let target = link.target();
                s.linked = Some(link);
                s.creating = false;
                s.catalog_at = None;
                s.status = None;
                s.send(MobileAction::OpenLinkedDraft { target }, cx);
            },
        ))
    }

    pub(super) fn edit_workspace(
        &mut self,
        edit: impl FnOnce(&mut ThreadWorkspace),
        cx: &mut Context<'_, Self>,
    ) {
        let Some(host) = &self.selected else { return };
        let mut next = self.workspace.clone();
        edit(&mut next);
        match self.vault.save_workspace(host, &next) {
            Ok(()) => self.workspace = next,
            Err(e) => self.status = Some((BannerTone::Error, e.message)),
        }
        cx.notify();
    }

    pub(super) fn pin_button(&self, id: &str, cx: &Context<'_, Self>) -> impl IntoElement {
        let pinned = self.workspace.pinned.contains(id);
        let id = id.to_owned();
        button(
            if pinned { "Unpin" } else { "Pin" },
            false,
            true,
            cx,
            move |s, _, cx| {
                s.edit_workspace(
                    |prefs| {
                        if pinned {
                            prefs.pinned.remove(&id);
                        } else {
                            prefs.pinned.insert(id.clone());
                        }
                    },
                    cx,
                );
            },
        )
    }
}
