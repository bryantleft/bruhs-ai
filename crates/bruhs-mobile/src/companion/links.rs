use super::render::{button, label};
use super::*;
use bruhs_models::logic::app_link::{PromptDestination, PromptLink};
pub(super) struct Linked {
    link: PromptLink,
    from_new_thread: bool,
    id: Option<Uuid>,
    pub(super) state: Option<MobileLinkStatus>,
}
impl Linked {
    pub(super) fn new(link: PromptLink) -> Self {
        Self {
            link,
            from_new_thread: false,
            id: None,
            state: None,
        }
    }
    pub(super) fn new_thread(link: PromptLink) -> Self {
        Self {
            from_new_thread: true,
            ..Self::new(link)
        }
    }
    pub(super) fn reset_host(&mut self) {
        self.id = None;
        self.state = None;
    }
    pub(super) fn new_thread_ready(&self) -> Option<String> {
        match &self.state {
            Some(MobileLinkStatus::Ready { thread_id, .. }) if self.from_new_thread => {
                Some(thread_id.clone())
            }
            _ => None,
        }
    }
    pub(super) fn poll_id(&self) -> Option<Uuid> {
        if matches!(self.state, Some(MobileLinkStatus::Preparing)) {
            self.id
        } else {
            None
        }
    }
    pub(super) fn receipt(&mut self, cmd: &MobileCommand, r: &MobileCommandReceipt) {
        match &cmd.action {
            MobileAction::OpenLinkedDraft { target } if target == &self.target() => {
                self.id = Some(cmd.id)
            }
            MobileAction::ContinueLinkedDraft { link_id, .. } if Some(*link_id) == self.id => {}
            _ => return,
        }
        self.state = Some(match &r.outcome {
            MobileCommandOutcome::Pending => return,
            MobileCommandOutcome::Accepted { .. } => MobileLinkStatus::Preparing,
            _ => MobileLinkStatus::Failed {
                message: delivery::delivery_status(r).to_owned(),
            },
        });
    }
    pub(super) fn target(&self) -> MobileLinkTarget {
        let mut target = MobileLinkTarget {
            repository: None,
            provider: None,
            model: None,
            pull_request: None,
        };
        match &self.link.destination {
            PromptDestination::New { repository, model } => {
                target.repository = repository.as_ref().map(|r| r.slug());
                if let Some(m) = model {
                    target.provider = m.provider.clone();
                    target.model = m.id.clone();
                }
            }
            PromptDestination::PullRequest(pr) => {
                target.pull_request = Some(format!("{}#{}", pr.repository.slug(), pr.number))
            }
            PromptDestination::Thread(_) => {}
        }
        target
    }
}
impl Companion {
    pub(super) fn link_page(&self, mut pane: Div, cx: &Context<'_, Self>) -> Div {
        let Some(link) = &self.linked else {
            return pane;
        };
        pane = pane.child(page_title(if link.from_new_thread {
            "New thread"
        } else {
            "Review linked draft"
        }));
        if let Some(p) = &link.link.prompt {
            pane = pane.child(label("linked-text", p.text.clone()));
            if p.removed_hidden_characters {
                pane = pane.child("Hidden characters were removed.");
            }
        }
        if let Some(h) = &self.selected {
            pane = pane.child(label("linked-host", h.origin.clone()));
        }
        let target = link.target();
        for value in [
            target.repository.as_ref(),
            target.pull_request.as_ref(),
            target.provider.as_ref(),
            target.model.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            pane = pane.child(value.clone());
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|h| h.authority != Authority::Desktop)
        {
            return pane
                .child(label(
                    "desktop-required",
                    "This draft needs a desktop connection.",
                ))
                .child(button("Choose computer", true, true, cx, |s, w, cx| {
                    s.select(None, w, cx)
                }));
        }
        let ready = match (&link.link.destination, &link.state) {
            (PromptDestination::Thread(id), _) => Some(id),
            (_, Some(MobileLinkStatus::Ready { thread_id, .. })) => Some(thread_id),
            _ => None,
        };
        if let Some(id) = ready {
            let id = id.clone();
            let prompt = link.link.prompt.as_ref().map(|p| p.text.clone());
            let occupied = self.drafts.get(&id).is_some_and(|d| !d.is_empty());
            let action = if link.from_new_thread {
                "Open thread"
            } else if occupied {
                "Append to saved draft"
            } else {
                "Open draft"
            };
            let expected_host = self.selected.as_ref().map(|h| h.id);
            return pane.child(button(action, true, self.online, cx, move |s, _, cx| {
                let Some(client) = s.client() else { return };
                let host = client.host().clone();
                if host.authority != Authority::Desktop
                    || Some(host.id) != expected_host
                    || !s.online
                {
                    return;
                }
                let id = id.clone();
                let prompt = prompt.clone();
                s.cancel();
                s.run(
                    cx,
                    async move { client.thread(&id, None).await },
                    move |s, snapshot, w, cx| {
                        let id = snapshot.thread.id.clone();
                        if let Some(text) = prompt {
                            let mut drafts = s.drafts.clone();
                            let entry = drafts.entry(id.clone()).or_default();
                            if !entry.is_empty() {
                                entry.push('\n');
                            }
                            entry.push_str(&text);
                            if let Err(e) = s.vault.save_drafts(&host, &drafts) {
                                s.status = Some((BannerTone::Error, e.message));
                                return;
                            }
                            s.drafts = drafts;
                        }
                        s.draft
                            .set_value(s.drafts.get(&id).cloned().unwrap_or_default(), w, cx);
                        s.thread = Some(snapshot);
                        s.linked = None;
                        s.status = None;
                    },
                );
            }));
        }
        let enabled = self.allowed(MobileScope::LinkedDrafts);
        match &link.state {
            None => pane.child(button(
                "Prepare on computer",
                true,
                enabled,
                cx,
                move |s, _, cx| {
                    s.send(
                        MobileAction::OpenLinkedDraft {
                            target: target.clone(),
                        },
                        cx,
                    )
                },
            )),
            Some(MobileLinkStatus::Preparing) => pane.child(super::render::feedback(
                "preparing",
                BannerTone::Info,
                "Preparing on the computer…",
            )),
            Some(MobileLinkStatus::Failed { message }) => pane.child(super::render::feedback(
                "link-error",
                BannerTone::Error,
                message.clone(),
            )),
            Some(MobileLinkStatus::Ready { .. }) => pane,
            Some(state) => {
                let Some(id) = link.id else { return pane };
                let (message, choice, title) = match state {
                    MobileLinkStatus::MissingRepository { repository, .. } => (
                        format!("{repository} is missing from the computer."),
                        MobileLinkChoice::Clone,
                        "Clone repository",
                    ),
                    MobileLinkStatus::Checkout { project, .. } => (
                        format!("Check out the pull request in {project}?"),
                        MobileLinkChoice::Checkout,
                        "Check out pull request",
                    ),
                    _ => return pane,
                };
                pane = pane.child(message);
                for (title, choice) in [
                    (title, choice),
                    ("Continue without project", MobileLinkChoice::WithoutProject),
                ] {
                    pane = pane.child(button(title, false, enabled, cx, move |s, _, cx| {
                        s.send(
                            MobileAction::ContinueLinkedDraft {
                                link_id: id,
                                choice,
                            },
                            cx,
                        )
                    }));
                }
                pane
            }
        }
    }
    pub(super) fn access_page(&self, mut pane: Div, cx: &Context<'_, Self>) -> Div {
        let Some(host) = self.selected.as_ref() else {
            return pane;
        };
        pane = pane
            .child(page_title("Connection details"))
            .child(label("host-origin", host.origin.clone()));
        if let Some(session) = &self.session {
            pane = pane.child(format!("Permissions: {:?}", session.device.scopes));
        }
        if host.authority == Authority::Desktop {
            pane = pane.child(button(
                "Revoke this pairing",
                false,
                self.online,
                cx,
                |s, _, cx| {
                    let Some(c) = s.client() else { return };
                    s.cancel();
                    s.run(cx, async move { c.disconnect().await }, |s, (), w, cx| {
                        s.forget(w, cx)
                    });
                },
            ));
        }
        pane.child(button(
            "Forget connection on this device",
            false,
            true,
            cx,
            Self::forget,
        ))
    }
    fn forget(&mut self, w: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(h) = &self.selected else { return };
        let result = self.vault.remove_host(h.id);
        self.select(None, w, cx);
        match self.vault.hosts() {
            Ok(hosts) => self.hosts = hosts,
            Err(e) => {
                self.hosts.clear();
                self.status = Some((BannerTone::Error, e.message));
            }
        }
        if let Err(e) = result {
            self.status = Some((BannerTone::Error, e.message));
        }
        cx.notify();
    }
}
