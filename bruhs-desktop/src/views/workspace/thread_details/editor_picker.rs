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
            .or_else(|| editors.iter().find(|editor| editor.id == self.editor_id))
            .or_else(|| editors.first())?;
        let id = selected.id;
        let picker = (editors.len() > 1).then(|| {
            let (listbox, toggle) = self.detail_picker_state(DetailPicker::Editor, cx);
            let select_owner = cx.weak_entity();
            let checkout = path.to_owned();
            Dropdown::new(
                "detail-editor-picker",
                "Choose where to open this checkout",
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
                        this.details.folder_opener = Some(id.to_owned());
                        this.details.close();
                        this.open_path_with_editor(id, &checkout, None, cx);
                        this.persist_and_notify(cx);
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
            format!("Open in {}", selected.label),
            editor_mark::editor_mark(id),
            picker,
            cx,
            move |this, _, cx| {
                this.details.close();
                this.open_path_with_editor(id, &checkout, None, cx);
                cx.notify();
            },
        ))
    }
}
