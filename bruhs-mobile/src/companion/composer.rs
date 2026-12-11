use super::render::{button, keyed_button, label};
use super::*;

impl Companion {
    pub(super) fn prompt_control(&self, cx: &Context<'_, Self>) -> impl IntoElement {
        let value = self.draft.value(cx);
        let text = value.trim();
        let id = self.thread.as_ref().map(|s| &s.thread.id);
        let sending = self.pending.as_ref().is_some_and(|cmd| {
            matches!(&cmd.action,
            MobileAction::Prompt { thread_id, text: sent } if Some(thread_id) == id && sent == text)
        });
        let queued = self
            .workspace
            .outbox
            .iter()
            .any(|q| Some(&q.thread_id) == id && q.text == text && q.issue.is_none());
        let can_send = self.allowed(MobileScope::Prompt)
            && self.workspace.outbox.iter().all(|q| q.issue.is_some());
        let enabled = self
            .prompt_access_until
            .is_some_and(|until| until > now_ms())
            && !sending
            && !queued
            && !text.is_empty()
            && self.foreground;
        button(
            if sending {
                "Sending"
            } else if queued {
                "Queued"
            } else if can_send {
                "Send"
            } else {
                "Queue reply"
            },
            true,
            enabled,
            cx,
            move |s, _, cx| {
                let Some(thread_id) = s.thread.as_ref().map(|t| t.thread.id.clone()) else {
                    return;
                };
                let text = s.draft.value(cx).trim().to_string();
                if text.is_empty() || text.len() > RESPONSE_BYTES || text.starts_with('/') {
                    s.status = Some((
                        BannerTone::Error,
                        "Send plain text up to 32 KiB. Use the computer for slash commands.".into(),
                    ));
                    cx.notify();
                    return;
                }
                if can_send {
                    s.send(MobileAction::Prompt { thread_id, text }, cx);
                } else {
                    s.edit_workspace(
                        |prefs| {
                            prefs.outbox.push(QueuedPrompt {
                                id: Uuid::new_v4(),
                                thread_id,
                                text,
                                issue: None,
                            })
                        },
                        cx,
                    );
                }
            },
        )
    }

    pub(super) fn deliver_queued(&mut self, cx: &mut Context<'_, Self>) {
        if !self.allowed(MobileScope::Prompt) {
            return;
        }
        if let Some(q) = self
            .workspace
            .outbox
            .iter()
            .find(|q| q.issue.is_none())
            .cloned()
        {
            self.send_with_id(
                q.id,
                MobileAction::Prompt {
                    thread_id: q.thread_id,
                    text: q.text,
                },
                cx,
            );
        }
    }

    pub(super) fn outbox_list(&self, mut pane: Div, cx: &Context<'_, Self>) -> Div {
        let open = self.thread.as_ref().map(|s| &s.thread.id);
        let mut header = false;
        for q in self
            .workspace
            .outbox
            .iter()
            .filter(|q| open.is_none_or(|id| id == &q.thread_id))
        {
            if !header {
                pane = pane.child(div().id("outbox-heading").child(page_title("Outbox")));
                header = true;
            }
            let id = q.id;
            let reserved = self.pending.as_ref().is_some_and(|c| c.id == id);
            let title = self
                .threads
                .iter()
                .find(|t| t.id == q.thread_id)
                .map_or(q.thread_id.as_str(), |t| &t.title);
            pane = pane
                .child(
                    div()
                        .id(SharedString::from(format!("queued-{id}")))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(label("thread-title", title.to_owned()))
                        .child(super::render::feedback(
                            "delivery-state",
                            if q.issue.is_some() {
                                BannerTone::Warning
                            } else {
                                BannerTone::Info
                            },
                            q.issue
                                .as_deref()
                                .unwrap_or(if reserved { "Sending" } else { "Queued" })
                                .to_owned(),
                        ))
                        .child(label("queued-text", q.text.clone())),
                )
                .child(keyed_button(
                    SharedString::from(format!("remove-{id}")),
                    "Remove from outbox",
                    false,
                    !reserved,
                    cx,
                    move |s, _, cx| {
                        if s.pending.as_ref().is_none_or(|c| c.id != id) {
                            s.edit_workspace(|prefs| prefs.outbox.retain(|q| q.id != id), cx);
                        }
                    },
                ));
        }
        pane
    }

    pub(super) fn append_context(
        &mut self,
        content: &str,
        w: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let mut draft = self.draft.value(cx).to_string();
        if !draft.is_empty() {
            draft.push_str("\n\n");
        }
        draft.push_str(content);
        if draft.len() > RESPONSE_BYTES {
            self.status = Some((
                BannerTone::Error,
                "This would exceed the 32 KiB prompt limit.".into(),
            ));
        } else {
            self.draft.set_value(draft, w, cx);
            self.save_draft(cx);
        }
        cx.notify();
    }

    pub(super) fn attach_text(&mut self, cx: &mut Context<'_, Self>) {
        let host = self.selected.clone();
        let thread = self.thread.as_ref().map(|s| s.thread.id.clone());
        cx.spawn(async move |view, cx| {
            let result = bruhs_device::pick_file(bruhs_device::Picker::Document).await;
            let _ = view.update_in(cx, |s, w, cx| {
                if !host
                    .as_ref()
                    .zip(s.selected.as_ref())
                    .is_some_and(|(a, b)| a.same_scope(b))
                    || thread.as_ref() != s.thread.as_ref().map(|t| &t.thread.id)
                {
                    return;
                }
                match result {
                    Ok(Some(file)) => match std::str::from_utf8(&file.bytes) {
                        Ok(body) if !body.contains('\0') && body.len() <= RESPONSE_BYTES => {
                            s.append_context(&format!("{}\n{}", file.name, body), w, cx)
                        }
                        _ => {
                            s.status = Some((
                                BannerTone::Error,
                                "Choose a UTF-8 text file up to 32 KiB.".into(),
                            ))
                        }
                    },
                    Ok(None) => {}
                    Err(e) => s.status = Some((BannerTone::Error, e.message)),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
