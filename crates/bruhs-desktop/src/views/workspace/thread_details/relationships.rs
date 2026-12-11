use super::*;

impl Workspace {
    pub(super) fn thread_relationship_rows(
        &self,
        thread: &DesktopThread,
        prefs: Preferences,
        cx: &Context<'_, Self>,
    ) -> (Vec<AnyElement>, Vec<AnyElement>) {
        let mut lineage = Vec::new();
        let mut side_chats = Vec::new();
        if !prefs.lineage && !prefs.side_chats {
            return (lineage, side_chats);
        }
        if prefs.lineage {
            let parent = thread
                .chat
                .read(cx)
                .fork
                .as_ref()
                .map(|fork| fork.parent.as_str())
                .or_else(|| self.thread_origins.get(&thread.id).map(Origin::parent));
            if let Some(parent) = parent.and_then(|id| self.threads.iter().find(|t| t.id == id)) {
                let id = parent.id.clone();
                lineage.push(self.detail_action(
                    "detail-parent",
                    assets::MESSAGE_SQUARE_ICON_PATH,
                    format!("Parent: {}", parent.chat.read(cx).thread_title),
                    cx,
                    move |this, _, cx| this.select_thread_by_id(&id, cx),
                ));
            }
        }
        for child in &self.threads {
            let view = child.chat.read(cx);
            let origin = self
                .thread_origins
                .get(&child.id)
                .filter(|o| o.parent() == thread.id);
            let (rows, label) = match origin {
                Some(Origin::SideChat(_)) if prefs.side_chats => {
                    (&mut side_chats, view.thread_title.clone())
                }
                Some(Origin::Handoff(_)) if prefs.lineage => {
                    (&mut lineage, format!("Handoff: {}", view.thread_title))
                }
                None if prefs.lineage
                    && view.fork.as_ref().is_some_and(|f| f.parent == thread.id) =>
                {
                    (&mut lineage, format!("Fork: {}", view.thread_title))
                }
                _ => continue,
            };
            let id = child.id.clone();
            rows.push(self.detail_action(
                format!("detail-child-{id}"),
                assets::MESSAGE_SQUARE_ICON_PATH,
                label,
                cx,
                move |this, _, cx| this.select_thread_by_id(&id, cx),
            ));
        }
        if !lineage.is_empty() {
            lineage.insert(0, relationship_heading("Lineage").into_any_element());
        }
        if side_chats.is_empty() && prefs.side_chats {
            side_chats.push(self.detail_action(
                "detail-new-side-chat",
                assets::PLUS_ICON_PATH,
                "New side chat",
                cx,
                |this, w, cx| this.new_side_chat(w, cx),
            ));
        } else if !side_chats.is_empty() {
            let add = web_button(
                "detail-new-side-chat",
                WebButtonVariant::Ghost,
                WebButtonSize::IconSmall,
                ButtonState::Enabled,
            )
            .debug_selector(|| "detail-new-side-chat".into())
            .aria_label("New side chat")
            .tooltip(|window, cx| Tooltip::new("New side chat").build(window, cx))
            .child(svg().path(assets::PLUS_ICON_PATH).size(px(14.)));
            let add = on_press_view(add, cx, |this, w, cx| this.new_side_chat(w, cx));
            side_chats.insert(
                0,
                relationship_heading("Side chats")
                    .child(add)
                    .into_any_element(),
            );
        }
        (lineage, side_chats)
    }
}

fn relationship_heading(label: &'static str) -> Div {
    div()
        .h(px(28.))
        .pl_2()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .id(label)
                .debug_selector(move || label.into())
                .role(Role::Heading)
                .text_size(px(11.5))
                .text_color(theme::rambutan_400())
                .child(label),
        )
}
