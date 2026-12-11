use super::*;

pub(super) fn label(id: impl Into<ElementId>, text: impl Into<SharedString>) -> impl IntoElement {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(text.clone())
        .child(text)
}
pub(super) fn button(
    label: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
    cx: &Context<'_, Companion>,
    action: impl Fn(&mut Companion, &mut Window, &mut Context<'_, Companion>) + 'static,
) -> impl IntoElement {
    let label = label.into();
    keyed_button(label.clone(), label, primary, enabled, cx, action)
}

pub(super) fn keyed_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
    cx: &Context<'_, Companion>,
    action: impl Fn(&mut Companion, &mut Window, &mut Context<'_, Companion>) + 'static,
) -> impl IntoElement {
    let label = label.into();
    let control = web_button(
        id,
        if primary {
            WebButtonVariant::Primary
        } else {
            WebButtonVariant::Outline
        },
        WebButtonSize::Default,
        ButtonState::disabled_if(!enabled),
    )
    .aria_label(label.clone())
    .min_h(px(46.))
    .child(label);
    activate_control(control, enabled, cx, action)
}
fn activate_control(
    control: bruhs_ui::button::Control,
    enabled: bool,
    cx: &Context<'_, Companion>,
    action: impl Fn(&mut Companion, &mut Window, &mut Context<'_, Companion>) + 'static,
) -> bruhs_ui::button::Control {
    if enabled {
        let action = std::rc::Rc::new(action);
        let accessibility_action = action.clone();
        let view = cx.entity().downgrade();
        control
            .on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
                let _ = view.update(cx, |view, cx| accessibility_action(view, window, cx));
            })
            .activate(cx, move |view, window, cx| action(view, window, cx))
    } else {
        control
    }
}
impl Companion {
    fn show_connection_page(
        &mut self,
        page: ConnectionPage,
        w: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.cancel();
        self.connection_page = page;
        self.pairing = None;
        self.status.clear();
        self.address.set_value("", w, cx);
        self.address.set_placeholder(
            if page == ConnectionPage::Task {
                "https://computer.example"
            } else {
                "Paste pairing link"
            },
            w,
            cx,
        );
        self.token.set_value("", w, cx);
        cx.notify();
    }

    fn home(&self, cx: &Context<'_, Self>) -> Div {
        let idle = self.operation.is_none();
        let pane = div().flex().flex_col().gap_3();
        let back = |s: &mut Self, w: &mut Window, cx: &mut Context<'_, Self>| {
            let page = if s.pairing.is_none()
                && matches!(
                    s.connection_page,
                    ConnectionPage::Paste | ConnectionPage::Task
                ) {
                ConnectionPage::Pair
            } else {
                ConnectionPage::Home
            };
            s.show_connection_page(page, w, cx);
        };
        if let Some(p) = &self.pairing {
            return pane
                .child(page_title("Pair with this computer?"))
                .child(label("pair-origin", p.origin.clone()))
                .child(button("Pair", true, idle, cx, |s, _, cx| s.pair(cx)))
                .child(button("Back", false, idle, cx, back));
        }
        match self.connection_page {
            ConnectionPage::Task => {
                return pane
                    .child(page_title("Connect to a task host"))
                    .child(self.address.element("Task host address", false))
                    .child(self.token.element("Task host token", false))
                    .child(button("Connect to tasks", true, idle, cx, |s, _, cx| {
                        s.add_tasks(cx)
                    }))
                    .child(button("Back", false, idle, cx, back));
            }
            ConnectionPage::Paste => {
                return pane
                    .child(page_title("Paste pairing link"))
                    .child(self.address.element("Pairing link", false))
                    .child(button(
                        "Review pairing link",
                        true,
                        idle && !self.address.value(cx).trim().is_empty(),
                        cx,
                        Self::review,
                    ))
                    .child(button("Back", false, idle, cx, back));
            }
            ConnectionPage::Pair => {
                return pane.child(page_title("Pair your computer"))
                .child(label("pair-instructions", "On your computer, open Bruhs Settings → Sharing & access, start phone access, then choose Show pairing QR."))
                .child(button("Scan QR code", true, idle, cx, |s, _, cx| s.scan_code(cx)))
                .child(button("Paste a pairing link", false, idle, cx, |s,w,cx| s.show_connection_page(ConnectionPage::Paste,w,cx)))
                .child(button("Add task host", false, idle, cx, |s,w,cx| s.show_connection_page(ConnectionPage::Task,w,cx)))
                .child(button("Back", false, idle, cx, back));
            }
            ConnectionPage::Home => {}
        }
        let mut pane = if self.hosts.is_empty() {
            pane.child(page_title("Threads")).child(
                div()
                    .pt_8()
                    .pb_3()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .when_some(self.brand_mark.clone(), |el, mark| {
                        el.child(img(mark).size(px(56.)))
                    })
                    .child(
                        div()
                            .font_family(theme::FontFace::Heading)
                            .text_xl()
                            .child(label("empty-title", "No computer connected")),
                    )
                    .child(label(
                        "empty-description",
                        "Pair with Bruhs on your computer to see your threads here.",
                    )),
            )
        } else {
            pane.child(page_title("Connections"))
        };
        if self.linked.is_some() {
            pane = pane.child("Choose the computer for this linked draft.");
        }
        for h in &self.hosts {
            let host = h.clone();
            let kind = match host.authority {
                Authority::Desktop => "Desktop",
                Authority::Tasks => "Tasks",
            };
            pane = pane.child(keyed_button(
                SharedString::from(format!("host-{}", host.id)),
                format!("{kind} · {}", host.name),
                false,
                idle,
                cx,
                move |s, w, cx| s.select(Some(host.clone()), w, cx),
            ));
        }
        pane.child(button("Connect a computer", true, idle, cx, |s, w, cx| {
            s.show_connection_page(ConnectionPage::Pair, w, cx)
        }))
    }

    fn thread_row(&self, thread: &MobileThread, cx: &Context<'_, Self>) -> impl IntoElement {
        let state = match (&thread.state, thread.needs_answer) {
            (MobileThreadState::NeedsApproval, _) => "Needs approval",
            (_, true) => "Needs an answer",
            (MobileThreadState::Running, _) => "Working",
            (MobileThreadState::LaptopAction, _) => "Open on computer",
            (MobileThreadState::Idle, _) => "Idle",
        };
        let detail = if thread.project.is_empty() {
            state.to_owned()
        } else {
            format!("{} · {state}", thread.project)
        };
        let id = thread.id.clone();
        let control = web_button(
            SharedString::from(format!("thread-{id}")),
            WebButtonVariant::Outline,
            WebButtonSize::Default,
            ButtonState::Enabled,
        )
        .aria_label(format!("{}, {detail}", thread.title))
        .h_auto()
        .min_h(px(56.))
        .flex_col()
        .items_start()
        .gap_1()
        .py_2()
        .child(div().child(thread.title.clone()))
        .child(
            div()
                .text_sm()
                .text_color(theme::rambutan_400())
                .child(detail),
        );
        activate_control(control, true, cx, move |s, w, cx| {
            s.open_thread(id.clone(), w, cx)
        })
    }

    fn back(&mut self, w: &mut Window, cx: &mut Context<'_, Self>) {
        if self.expired {
            self.select(None, w, cx);
            return;
        }
        if self.access {
            self.access = false;
            cx.notify();
            return;
        }
        if self.linked.take().is_some() {
            cx.notify();
            return;
        }
        self.speech.cancel();
        self.cancel();
        self.status.clear();
        if self.text.take().is_none()
            && self.thread.take().is_none()
            && self.task_form.take().is_none()
            && self.task_id.take().is_none()
        {
            self.select(None, w, cx);
        } else {
            self.refresh(w, cx);
        }
        cx.notify();
    }
    pub(super) fn read_page(
        &mut self,
        source: Source,
        offset: usize,
        revision: Option<String>,
        previous: Vec<usize>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(thread) = self.thread.as_ref().map(|s| s.thread.id.clone()) else {
            return;
        };
        self.cancel();
        let Some(c) = self.client() else { return };
        let request = source.clone();
        self.run(
            cx,
            async move {
                let page = match &request {
                    Source::Diff => TextSource::Diff,
                    Source::Message(index, reference) => TextSource::Message {
                        index: *index,
                        reference,
                    },
                    Source::QuestionLink(id, review) => {
                        TextSource::QuestionLink { link: id, review }
                    }
                };
                c.text(&thread, offset, revision.as_deref(), page).await
            },
            move |s, page, _, _| {
                s.text = Some(Reader {
                    source,
                    page,
                    previous,
                })
            },
        );
    }
    fn composer(&self, cx: &Context<'_, Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_shrink_0()
            .px_5()
            .py_2()
            .child(self.draft.element("Prompt", false))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.dictate_button(cx))
                    .child(button(
                        "Send",
                        true,
                        self.allowed(MobileScope::Prompt)
                            && !self.draft.value(cx).trim().is_empty(),
                        cx,
                        |s, _, cx| {
                            if let Some(snap) = &s.thread {
                                s.send(
                                    MobileAction::Prompt {
                                        thread_id: snap.thread.id.clone(),
                                        text: s.draft.value(cx).trim().into(),
                                    },
                                    cx,
                                )
                            }
                        },
                    )),
            )
    }
    fn connected(&self, cx: &Context<'_, Self>) -> Div {
        let mut pane = div().flex().flex_col().gap_3();
        let list = !self.access
            && self.linked.is_none()
            && self.text.is_none()
            && self.thread.is_none()
            && self
                .selected
                .as_ref()
                .is_some_and(|h| h.authority == Authority::Desktop);
        if list {
            pane = pane.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(page_title("Threads"))
                    .child(button("Connections", false, true, cx, Self::back)),
            );
        } else if self.thread.is_none()
            || self.text.is_some()
            || self.access
            || self.linked.is_some()
        {
            pane = pane.child(button("Back", false, true, cx, Self::back));
        }
        if self.access {
            return self.access_page(pane, cx);
        }
        if self.linked.is_some() {
            return self.link_page(pane, cx);
        }
        if let Some(text) = &self.text {
            pane = pane.child(label("page-text", text.page.text.clone()));
            if let Some(next) = text.page.next_offset {
                let mut history = text.previous.clone();
                history.push(text.page.offset);
                let rev = text.page.revision.clone();
                let source = text.source.clone();
                pane = pane.child(button("Next page", false, true, cx, move |s, _, cx| {
                    s.read_page(source.clone(), next, Some(rev.clone()), history.clone(), cx)
                }));
            }
            let mut history = text.previous.clone();
            if let Some(offset) = history.pop() {
                let rev = text.page.revision.clone();
                let source = text.source.clone();
                pane = pane.child(button("Previous page", false, true, cx, move |s, _, cx| {
                    s.read_page(
                        source.clone(),
                        offset,
                        Some(rev.clone()),
                        history.clone(),
                        cx,
                    )
                }));
            }
            return pane;
        }
        if let Some(snapshot) = &self.thread {
            pane = pane.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(button("Back", false, true, cx, Self::back))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(96.))
                            .child(page_title(snapshot.thread.title.clone())),
                    )
                    .when(
                        self.session
                            .as_ref()
                            .is_some_and(|s| s.device.scopes.contains(&MobileScope::Diff)),
                        |header| {
                            header.child(button("View diff", false, true, cx, |s, _, cx| {
                                s.read_page(Source::Diff, 0, None, vec![], cx)
                            }))
                        },
                    ),
            );
            if let Some(before) = snapshot.next_before {
                let id = snapshot.thread.id.clone();
                pane = pane.child(button(
                    "Earlier messages",
                    false,
                    true,
                    cx,
                    move |s, _, cx| {
                        s.cancel();
                        let Some(c) = s.client() else { return };
                        let id = id.clone();
                        s.run(
                            cx,
                            async move { c.thread(&id, Some(before)).await },
                            |s, mut page, _, _| {
                                if let Some(current) = &mut s.thread {
                                    page.messages.retain(|m| {
                                        current.messages.first().is_none_or(|f| m.index < f.index)
                                    });
                                    page.messages.append(&mut current.messages);
                                    current.messages = page.messages;
                                    current.next_before = page.next_before;
                                }
                            },
                        );
                    },
                ));
            }
            for m in &snapshot.messages {
                pane = pane
                    .child(
                        div()
                            .text_color(theme::rambutan_500())
                            .child(m.role.clone()),
                    )
                    .child(label(("message", m.index), m.text.clone()));
                if m.byte_offset > 0 || m.full_bytes > m.text.len() {
                    let index = m.index;
                    let reference = m.reference.clone();
                    pane = pane.child(button(
                        format!("Full message {}", index + 1),
                        false,
                        true,
                        cx,
                        move |s, _, cx| {
                            s.read_page(
                                Source::Message(index, reference.clone()),
                                0,
                                None,
                                vec![],
                                cx,
                            )
                        },
                    ));
                }
            }
            if let (Some(q), Some(form)) = (&snapshot.question, &self.question) {
                pane = self.question_page(pane, snapshot, q, form, cx);
            }
            if let Some(p) = &snapshot.permission {
                pane = pane
                    .child(div().id("approval-heading").child(page_title("Approval")))
                    .child(label("approval-tool", p.tool.clone()))
                    .child(label("approval-input", p.input.clone()));
            }
        } else if self
            .selected
            .as_ref()
            .is_some_and(|h| h.authority == Authority::Tasks)
        {
            pane = self.task_page(pane, cx);
        } else {
            if self.online && self.threads.is_empty() {
                pane = pane.child(label(
                    "no-threads",
                    "No threads yet. Start a thread on your computer to see it here.",
                ));
            } else if !self.online && self.threads.is_empty() && self.status.is_empty() {
                pane = pane.child(label("reconnecting", "Connecting to your computer…"));
            }
            for t in &self.threads {
                pane = pane.child(self.thread_row(t, cx));
            }
            if let Some(offset) = self.next {
                pane = pane.child(button("More threads", false, true, cx, move |s, w, cx| {
                    s.cancel();
                    s.offset = offset;
                    s.refresh(w, cx);
                }));
            }
        }
        if self.thread.is_none() && self.task_id.is_none() {
            if self.offset > 0 {
                pane = pane.child(button("First page", false, true, cx, |s, w, cx| {
                    s.cancel();
                    s.offset = 0;
                    s.refresh(w, cx);
                }));
            }
            pane = pane.child(button("Connection details", false, true, cx, |s, _, cx| {
                s.access = true;
                cx.notify();
            }));
        }
        pane
    }
    fn approval_actions(
        &self,
        snapshot: &MobileThreadSnapshot,
        cx: &Context<'_, Self>,
    ) -> Option<Div> {
        let permission = snapshot.permission.as_ref()?;
        let mut row = div().flex().flex_wrap().gap_2();
        for (title, decision) in [
            ("Allow", MobileDecision::Allow),
            ("Deny", MobileDecision::Deny),
        ] {
            let enabled = self.allowed(MobileScope::Approve)
                && (decision == MobileDecision::Deny || permission.can_allow);
            let action = MobileAction::Permission {
                thread_id: snapshot.thread.id.clone(),
                turn_generation: permission.turn_generation,
                request_id: permission.request_id.clone(),
                review_hash: permission.review_hash.clone(),
                decision,
            };
            row = row.child(keyed_button(
                SharedString::from(format!(
                    "permission-{}-{}-{title}",
                    permission.request_id, permission.review_hash
                )),
                title,
                false,
                enabled,
                cx,
                move |s, _, cx| s.send(action.clone(), cx),
            ));
        }
        Some(
            div()
                .px_5()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(label(
                    "approval-action-tool",
                    format!("Approve {}?", permission.tool),
                ))
                .child(row),
        )
    }
    fn recovery_control(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if let (Some(cmd), Some(session)) = (&self.pending, &self.session) {
            match delivery::recover_delivery(Some(cmd), session) {
                recovery if recovery.permits_exact_retry() => {
                    let expected = cmd.id;
                    return Some(
                        button(
                            "Retry saved command",
                            false,
                            self.online && self.foreground,
                            cx,
                            move |s, _, cx| {
                                let (Some(current), Some(session)) = (&s.pending, &s.session)
                                else {
                                    return;
                                };
                                if current.id != expected
                                    || !s.online
                                    || !s.foreground
                                    || !delivery::recover_delivery(Some(current), session)
                                        .permits_exact_retry()
                                {
                                    return;
                                }
                                s.cancel();
                                if let Some(cmd) = &s.pending {
                                    s.post(cmd.clone(), cx)
                                }
                            },
                        )
                        .into_any_element(),
                    );
                }
                Recovery::Review => {
                    return Some(
                        label(
                            "delivery-review",
                            "Check delivery on the computer before sending another command.",
                        )
                        .into_any_element(),
                    );
                }
                _ => {}
            }
        }
        None
    }
}

impl Render for Companion {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        bruhs_ui::zoom::set_zoom(bruhs_device::text_scale(), cx);
        self.sync_question(window, cx);
        let insets = window.insets().effective();
        let pane = if self.selected.is_some() {
            self.connected(cx)
        } else {
            self.home(cx)
        };
        let thread_open =
            self.thread.is_some() && self.text.is_none() && self.linked.is_none() && !self.access;
        let mut detail = div().flex_1().min_w_0().h_full().flex().flex_col().child(
            div()
                .id("mobile-content")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(div().p_5().flex().flex_col().gap_3().child(pane).when(
                    !self.status.is_empty(),
                    |p| {
                        p.child(label("status", self.status.clone())).when(
                            cfg!(target_os = "ios") && self.status.contains("in Settings"),
                            |p| {
                                p.child(button("Open Settings", false, true, cx, |_, _, cx| {
                                    cx.open_url("app-settings:")
                                }))
                            },
                        )
                    },
                )),
        );
        if let Some(recovery) = self.recovery_control(cx) {
            detail = detail.child(div().flex_shrink_0().px_5().py_1().child(recovery));
        }
        if thread_open {
            if let Some(actions) = self
                .thread
                .as_ref()
                .and_then(|s| self.approval_actions(s, cx))
            {
                detail = detail.child(actions);
            }
            detail = detail.child(self.composer(cx));
        }
        let wide = bruhs_ui::zoom::css_px(window.viewport_size().width) >= 720.;
        let mut root = div()
            .size_full()
            .flex()
            .bg(theme::longan_950())
            .text_color(theme::rambutan_100())
            .font_family(theme::FontFace::Interface)
            .pt(insets.top)
            .pb(insets.bottom)
            .pl(insets.left)
            .pr(insets.right);
        if wide && thread_open && !self.threads.is_empty() {
            let mut list = div()
                .id("thread-sidebar")
                .w(px(252.))
                .h_full()
                .overflow_y_scroll()
                .p_4()
                .child(page_title("Threads"));
            for thread in &self.threads {
                let id = thread.id.clone();
                list = list.child(keyed_button(
                    SharedString::from(format!("sidebar-{id}")),
                    thread.title.clone(),
                    self.thread.as_ref().is_some_and(|s| s.thread.id == id),
                    true,
                    cx,
                    move |s, w, cx| s.open_thread(id.clone(), w, cx),
                ));
            }
            root = root.child(list);
        }
        root.child(detail)
    }
}
