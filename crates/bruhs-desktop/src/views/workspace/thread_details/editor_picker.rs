use super::*;
use bruhs_ui::dropdown::{Dropdown, DropdownGroup, DropdownOption};

impl Workspace {
    pub(super) fn refresh_thread_editors(&mut self, cx: &mut Context<'_, Self>) {
        if self.details.detecting_editors {
            return;
        }
        self.details.detecting_editors = true;
        let scan = cx.background_spawn(async { crate::editors::installed() });
        cx.spawn(async move |this, cx| {
            let installed = scan.await;
            let _ = this.update(cx, |this, cx| {
                this.details.detecting_editors = false;
                this.details.installed_editors = installed;
                if this.details.installed_editors.len() < 2 {
                    this.details.toggle_picker(DetailPicker::Editor, false);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::views::workspace) fn render_open_with(
        &self,
        editors: &[&'static bruhs_models::logic::editor::EditorDefinition],
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let rows = editors.iter().map(|editor| {
            let id = editor.id;
            let row = web_button(
                format!("open-with-{id}"),
                WebButtonVariant::Ghost,
                WebButtonSize::Small,
                ButtonState::Enabled,
            )
            .debug_selector(move || format!("open-with-{id}"))
            .aria_label(format!("Open with {}", editor.label))
            .w_full()
            .h(px(44.))
            .justify_start()
            .px_3()
            .gap_3()
            .child(editor_mark::editor_mark_sized(id, 26.))
            .child(editor.label);
            bruhs_ui::press::on_press_view(row, cx, move |this, window, cx| {
                if let Some(Overlay::OpenWith { path, line, .. }) = this.overlay.take() {
                    this.remember_editor(id, cx);
                    this.launch_editor(id, path, line, cx);
                    this.workspace_focus_handle.focus(window, cx);
                }
            })
        });
        let body = div().p_3().flex().flex_col().gap_1().children(rows);
        self.render_modal_shell_sized("Open with…", body, None, 360., window, cx)
    }

    pub(super) fn thread_editor_button(
        &self,
        path: &str,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let editors = &self.details.installed_editors;
        let selected = self
            .details
            .folder_opener
            .as_deref()
            .and_then(|id| editors.iter().find(|editor| editor.id == id))
            .or_else(|| {
                self.editor_id
                    .as_deref()
                    .and_then(|id| editors.iter().find(|editor| editor.id == id))
            });
        let remembered = selected.map(|editor| editor.id);
        let selected = selected.or_else(|| editors.first())?;
        let id = selected.id;
        let picker = (editors.len() > 1).then(|| {
            let (listbox, toggle) = self.detail_picker_state(DetailPicker::Editor, cx);
            let select_owner = cx.weak_entity();
            let checkout = path.to_owned();
            Dropdown::new(
                "detail-editor-picker",
                "Open with…",
                id,
                vec![DropdownGroup {
                    label: None,
                    mark: None,
                    options: editors
                        .iter()
                        .map(|editor| DropdownOption {
                            value: editor.id.into(),
                            label: editor.label.to_owned(),
                            description: None,
                        })
                        .collect(),
                }],
                listbox,
                toggle,
                Rc::new(move |id, _, cx| {
                    let _ = select_owner.update(cx, |this, cx| {
                        this.remember_editor(id, cx);
                        this.details.close();
                        this.launch_editor(id, checkout.clone().into(), None, cx);
                    });
                }),
            )
            .action_menu(
                assets::CHEVRON_DOWN_ICON_PATH,
                editor_mark::editor_mark,
                None,
            )
            .end_aligned_popover(px(CARD_WIDTH - 14.))
        });
        let checkout = path.to_owned();
        Some(split_button::split_button(
            "detail-open-editor",
            remembered.map_or_else(|| "Open…".into(), |_| format!("Open in {}", selected.label)),
            editor_mark::editor_mark(id),
            picker,
            cx,
            move |this, window, cx| {
                this.details.close();
                if let Some(id) = remembered {
                    this.launch_editor(id, checkout.clone().into(), None, cx);
                } else {
                    this.choose_editor_for_path(checkout.clone().into(), None, window, cx);
                }
                cx.notify();
            },
        ))
    }
}
