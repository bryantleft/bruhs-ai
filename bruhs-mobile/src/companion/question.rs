use super::render::{button, keyed_button};
use super::*;

pub(super) struct QuestionForm {
    thread: String,
    request: String,
    hash: String,
    generation: u64,
    fields: Vec<TextField>,
    choices: Vec<Vec<usize>>,
    files: Vec<Vec<Staged>>,
}
impl Companion {
    pub(super) fn sync_question(&mut self, w: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((id, q)) = self
            .thread
            .as_ref()
            .and_then(|s| Some((&s.thread.id, s.question.as_ref()?)))
        else {
            self.question = None;
            return;
        };
        if self.question.as_ref().is_some_and(|f| {
            &f.thread == id
                && f.request == q.request_id
                && f.hash == q.review_hash
                && f.generation == q.turn_generation
        }) {
            return;
        }
        self.question = Some(QuestionForm {
            thread: id.clone(),
            request: q.request_id.clone(),
            hash: q.review_hash.clone(),
            generation: q.turn_generation,
            fields: q
                .questions
                .iter()
                .map(|_| TextField::new(true, w, cx))
                .collect(),
            choices: vec![vec![]; q.questions.len()],
            files: (0..q.questions.len()).map(|_| vec![]).collect(),
        });
    }
    pub(super) fn question_page(
        &self,
        mut pane: Div,
        snapshot: &MobileThreadSnapshot,
        q: &MobileQuestion,
        form: &QuestionForm,
        cx: &Context<'_, Self>,
    ) -> Div {
        let enabled = self.allowed(MobileScope::Prompt) && !q.responding;
        if let Some(error) = &q.error {
            pane = pane.child(super::render::feedback(
                "question-error",
                BannerTone::Error,
                error.clone(),
            ));
        }
        if q.responding {
            pane = pane.child(super::render::feedback(
                "question-responding",
                BannerTone::Info,
                "The computer is processing the answer.",
            ));
        }
        for (index, question) in q.questions.iter().enumerate() {
            pane = pane
                .child(
                    div()
                        .id(("question-heading", index))
                        .child(page_title(question.header.clone())),
                )
                .child(super::render::label(
                    ("question", index),
                    question.question.clone(),
                ));
            let multi = question.multi_select;
            let mut options = div()
                .id(("question-options", index))
                .flex()
                .flex_col()
                .gap_1()
                .role(if multi { Role::Group } else { Role::RadioGroup })
                .aria_label(question.question.clone());
            for (choice, option) in question.options.iter().enumerate() {
                let selected = form.choices[index].contains(&choice);
                options = options.child(super::render::choice(
                    SharedString::from(format!("option-{}-{index}-{choice}", form.request)),
                    option.label.clone(),
                    if multi {
                        ChoiceKind::Checkbox
                    } else {
                        ChoiceKind::Radio
                    },
                    selected,
                    enabled,
                    cx,
                    move |s, checked, cx| {
                        if let Some(f) = &mut s.question {
                            let choices = &mut f.choices[index];
                            if !multi {
                                choices.clear();
                            }
                            choices.retain(|&c| c != choice);
                            if checked {
                                choices.push(choice);
                                choices.sort_unstable();
                            }
                            bruhs_device::selection_feedback();
                            cx.notify();
                        }
                    },
                ));
                if !option.description.is_empty() {
                    options = options.child(super::render::label(
                        SharedString::from(format!("description-{index}-{choice}")),
                        option.description.clone(),
                    ));
                }
                if let Some(preview) = &option.preview {
                    options = options.child(super::render::label(
                        SharedString::from(format!("preview-{index}-{choice}")),
                        preview.clone(),
                    ));
                }
            }
            pane = pane.child(options);
            if question.allow_custom {
                pane = pane.child(form.fields[index].element("Your answer", !enabled));
            }
            if q.can_attach {
                for (label, kind) in [
                    ("Attach file", bruhs_device::Picker::Document),
                    ("Attach photo", bruhs_device::Picker::Photo),
                ] {
                    pane = pane.child(button(
                        format!("{label} for question {}", index + 1),
                        false,
                        enabled,
                        cx,
                        move |s, _, cx| s.pick_answer_file(index, kind, cx),
                    ));
                }
                for file in &form.files[index] {
                    let id = file.id;
                    let state = if file.ready { "" } else { " (unconfirmed)" };
                    pane = pane.child(keyed_button(
                        SharedString::from(format!("remove-{id}")),
                        format!("Remove {}{state}", file.name),
                        false,
                        enabled,
                        cx,
                        move |s, _, cx| s.transfer(index, id, None, cx),
                    ));
                }
            }
            if let Some(markdown) = q.markdown.get(index) {
                for (doc_index, doc) in markdown
                    .question
                    .iter()
                    .chain(markdown.previews.iter().flatten())
                    .enumerate()
                {
                    let mut links = Vec::new();
                    collect_links(doc, &mut links);
                    for (link_index, (label, target)) in links.into_iter().enumerate() {
                        let key = SharedString::from(format!(
                            "link-{}-{index}-{doc_index}-{link_index}",
                            q.request_id
                        ));
                        let review = q.clone();
                        match target {
                            MobileMarkdownLink::Project { id } => {
                                pane = pane.child(keyed_button(
                                    key,
                                    label,
                                    false,
                                    self.online,
                                    cx,
                                    move |s, _, cx| {
                                        s.read_page(
                                            Source::QuestionLink(id.clone(), review.clone()),
                                            0,
                                            None,
                                            vec![],
                                            cx,
                                        )
                                    },
                                ))
                            }
                            MobileMarkdownLink::Web { url }
                                if url.starts_with("https://") || url.starts_with("http://") =>
                            {
                                pane = pane.child(keyed_button(
                                    key,
                                    label,
                                    false,
                                    true,
                                    cx,
                                    move |_, _, cx| cx.open_url(&url),
                                ))
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        for (label, skip) in [("Submit answers", false), ("Skip question", true)] {
            let id = snapshot.thread.id.clone();
            let review = q.clone();
            pane = pane.child(button(label, !skip, enabled, cx, move |s, _, cx| {
                let Some(f) = &s.question else { return };
                let reply = if skip {
                    MobileQuestionReply::Skip
                } else {
                    let answers: Vec<_> = f
                        .fields
                        .iter()
                        .zip(&f.choices)
                        .enumerate()
                        .map(|(index, (field, choices))| MobileQuestionAnswer {
                            selected: choices.clone(),
                            text: field.value(cx).trim().into(),
                            attachments: f.files[index]
                                .iter()
                                .filter(|file| file.ready)
                                .map(|file| file.id)
                                .collect(),
                        })
                        .collect();
                    if f.files.iter().flatten().any(|file| !file.ready)
                        || answers.is_empty()
                        || answers.iter().any(|a| {
                            a.selected.is_empty() && a.text.is_empty() && a.attachments.is_empty()
                        })
                    {
                        s.status = Some((
                            BannerTone::Error,
                            "Answer each question before submitting.".into(),
                        ));
                        cx.notify();
                        return;
                    }
                    MobileQuestionReply::Answer { answers }
                };
                s.send(
                    MobileAction::AnswerQuestion {
                        thread_id: id.clone(),
                        request_id: review.request_id.clone(),
                        review_hash: review.review_hash.clone(),
                        turn_generation: review.turn_generation,
                        reply,
                    },
                    cx,
                );
            }));
        }
        pane
    }
}
fn collect_links(nodes: &MobileMarkdown, links: &mut Vec<(String, MobileMarkdownLink)>) {
    for node in nodes {
        if let MobileMarkdownNode::Element {
            children, target, ..
        } = node
        {
            if let Some(target) = target {
                let label: String = children
                    .iter()
                    .filter_map(|n| match n {
                        MobileMarkdownNode::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .collect();
                links.push((
                    if label.is_empty() {
                        "Open link".into()
                    } else {
                        label
                    },
                    target.clone(),
                ));
            } else {
                collect_links(children, links);
            }
        }
    }
}

struct Staged {
    id: Uuid,
    name: String,
    ready: bool,
}
impl Companion {
    fn pick_answer_file(
        &mut self,
        index: usize,
        kind: bruhs_device::Picker,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(q) = self.question.as_ref() else {
            return;
        };
        let (thread, request, generation, hash) = (
            q.thread.clone(),
            q.request.clone(),
            q.generation,
            q.hash.clone(),
        );
        let scope = self.selected.clone();
        cx.spawn(async move |view, cx| {
            let file = bruhs_device::pick_file(kind).await;
            let _ = view.update(cx, |s, cx| {
                if !scope
                    .as_ref()
                    .zip(s.selected.as_ref())
                    .is_some_and(|(a, b)| a.same_scope(b))
                    || !s.question.as_ref().is_some_and(|q| {
                        q.thread == thread
                            && q.request == request
                            && q.generation == generation
                            && q.hash == hash
                    })
                {
                    return;
                }
                match file {
                    Ok(Some(file)) => s.transfer(index, Uuid::new_v4(), Some(file), cx),
                    Ok(None) => {}
                    Err(e) => s.status = Some((BannerTone::Error, e.message)),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn transfer(
        &mut self,
        index: usize,
        id: Uuid,
        file: Option<bruhs_device::PickedFile>,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.allowed(MobileScope::Prompt) {
            return;
        }
        let Some((thread, q)) = self
            .thread
            .as_ref()
            .and_then(|s| Some((s.thread.id.clone(), s.question.clone()?)))
        else {
            return;
        };
        if !q.can_attach || q.responding || index >= q.questions.len() {
            return;
        }
        let Some(client) = self.client() else { return };
        let upload = file.is_some();
        if let Some(file) = file.as_ref() {
            let Some(files) = self.question.as_mut().and_then(|q| q.files.get_mut(index)) else {
                return;
            };
            if files.len() >= 100 {
                self.status = Some((
                    BannerTone::Error,
                    "An answer supports up to 100 attachments.".into(),
                ));
                cx.notify();
                return;
            }
            files.push(Staged {
                id,
                name: file.name.clone(),
                ready: false,
            });
        } else if let Some(staged) = self
            .question
            .as_mut()
            .and_then(|q| q.files.get_mut(index))
            .and_then(|files| files.iter_mut().find(|f| f.id == id))
        {
            staged.ready = false;
        } else {
            return;
        }
        self.cancel();
        self.run(
            cx,
            async move {
                let data = file.map(|file| (file.name, file.bytes));
                client.question_file(&thread, &q, index, id, data).await
            },
            move |s, (), _, _| {
                if let Some(files) = s.question.as_mut().and_then(|q| q.files.get_mut(index)) {
                    if upload {
                        if let Some(file) = files.iter_mut().find(|f| f.id == id) {
                            file.ready = true;
                        }
                    } else {
                        files.retain(|f| f.id != id);
                    }
                }
            },
        );
    }
}
