use super::*;
use bruhs_ui::dropdown::{Dropdown, DropdownTriggerVariant};

impl Workspace {
    pub(super) fn thread_version_control_rows(
        &self,
        thread: &DesktopThread,
        prefs: Preferences,
        rows: &mut Vec<AnyElement>,
        cx: &Context<'_, Self>,
    ) {
        let chat = thread.chat.read(cx);
        let branch = chat.branch_chip_label().or_else(|| thread.branch.clone());
        if let Some(branch) = &branch {
            // For an unstarted "Previous worktree" thread, the chosen worktree fixes the branch.
            let switchable =
                chat.thread_has_place() || chat.run_choice != WorkspaceChoice::PreviousWorktree;
            if prefs.git_actions && switchable {
                rows.push(self.detail_branch_picker(&thread.chat, branch, cx));
            } else if prefs.branch {
                rows.push(detail_meta(
                    "detail-branch",
                    assets::GIT_BRANCH_ICON_PATH,
                    branch.clone(),
                ));
            }
        }
        if prefs.branch {
            if let Some(pull) = self.displayed_pull() {
                rows.push(self.detail_action(
                    "detail-pull",
                    bruhs_ui::icons::GIT_PULL_REQUEST,
                    format!("#{} {}", pull.number, pull.title),
                    cx,
                    |this, _, cx| this.show_pull_surface(cx),
                ));
            }
        }
        if prefs.changes && (branch.is_some() || chat.git_dirty_count > 0) {
            let count = chat.git_dirty_count;
            let suffix = if count == 1 { "file" } else { "files" };
            let button = bruhs_ui::card::menu_row(
                "detail-changes",
                assets::FILE_DIFF_ICON_PATH,
                "Changes",
                ButtonState::Enabled,
            )
            .aria_label(format!("{count} changed {suffix}"))
            .child(div().flex_1())
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(theme::rambutan_400())
                    .child(format!("{count} {suffix}")),
            );
            rows.push(
                on_press_view(button, cx, |this, _, cx| {
                    this.details.close();
                    this.set_diff_panel_visible(true, cx);
                })
                .into_any_element(),
            );
        }
    }

    fn detail_branch_picker(
        &self,
        chat: &Entity<ChatView>,
        branch: &str,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let open = self.details.picker == Some(DetailPicker::Branch) && !self.overlay_open();
        let toggle_chat = chat.clone();
        let select_chat = chat.clone();
        let toggle_owner = cx.weak_entity();
        let select_owner = cx.weak_entity();
        let options = chat
            .read(cx)
            .git_branches
            .iter()
            .map(|name| DropdownOption {
                value: name.clone().into(),
                label: name.clone(),
                description: None,
            })
            .collect();
        Dropdown::new(
            "detail-branch",
            "Choose branch",
            branch,
            vec![DropdownGroup {
                label: None,
                mark: None,
                options,
            }],
            if open {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            Rc::new(move |_, cx| {
                let _ = toggle_owner.update(cx, |this, cx| {
                    this.details.toggle_picker(DetailPicker::Branch, !open);
                    if !open {
                        toggle_chat.update(cx, |chat, cx| chat.refresh_git_branches(cx));
                    }
                    cx.notify();
                });
            }),
            Rc::new(move |name, _, cx| {
                let _ = select_owner.update(cx, |this, cx| {
                    this.details.toggle_picker(DetailPicker::Branch, false);
                    select_chat.update(cx, |chat, cx| chat.checkout_branch(name, cx));
                    cx.notify();
                });
            }),
        )
        .leading_icon(assets::GIT_BRANCH_ICON_PATH)
        .trigger_variant(DropdownTriggerVariant::Toolbar)
        .into_any_element()
    }
}
