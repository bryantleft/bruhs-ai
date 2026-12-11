use super::*;
use bruhs_ui::dropdown::{Dropdown, DropdownGroup, DropdownOption};

const MANAGE: &str = "manage";

fn mark(value: &str) -> AnyElement {
    let path = if value == MANAGE {
        assets::WRENCH_ICON_PATH
    } else {
        bruhs_ui::icons::IconName::Play.path()
    };
    svg()
        .path(path)
        .size(px(14.))
        .flex_none()
        .text_color(theme::rambutan_400())
        .into_any_element()
}

impl Workspace {
    pub(super) fn thread_script_button(
        &self,
        scope: &str,
        cwd: &str,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let actions: Vec<_> = self.actions_for_project(scope).collect();
        let primary = self
            .details
            .preferred_scripts
            .get(scope)
            .and_then(|id| actions.iter().copied().find(|action| &action.id == id))
            .or_else(|| {
                self.project_actions
                    .get(scope)
                    .and_then(|local| local.first())
            })
            .or_else(|| actions.first().copied());
        let scope = scope.to_owned();
        let Some(primary) = primary else {
            return self.detail_action(
                "detail-add-script",
                assets::PLUS_ICON_PATH,
                "Add project script",
                cx,
                move |this, window, cx| {
                    this.open_project_settings(scope.clone(), window, cx);
                    this.edit_project_action(None, window, cx);
                },
            );
        };
        let mut options: Vec<_> = actions
            .into_iter()
            .filter(|action| action.id != primary.id)
            .map(|action| DropdownOption {
                value: format!("run-{}", action.id).into(),
                label: format!("Run {}", action.name),
                description: None,
            })
            .collect();
        options.push(DropdownOption {
            value: MANAGE.into(),
            label: "Manage project scripts".into(),
            description: None,
        });
        let (listbox, toggle) = self.detail_picker_state(DetailPicker::Scripts, cx);
        let owner = cx.weak_entity();
        let checkout = cwd.to_owned();
        let picker = Dropdown::new(
            "detail-script-picker",
            "Project script options",
            "",
            vec![DropdownGroup {
                label: None,
                mark: None,
                options,
            }],
            listbox,
            toggle,
            Rc::new(move |command, window, cx| {
                let _ = owner.update(cx, |this, cx| {
                    this.details.close();
                    if command == MANAGE {
                        this.open_project_settings(scope.clone(), window, cx);
                    } else if let Some(id) = command.strip_prefix("run-") {
                        let action = this
                            .actions_for_project(&scope)
                            .find(|action| action.id == id)
                            .cloned();
                        if let Some(action) = action {
                            this.details
                                .preferred_scripts
                                .insert(scope.clone(), action.id.clone());
                            this.run_action_in(&action, checkout.clone(), window, cx);
                        }
                    }
                });
            }),
        )
        .action_menu(assets::CHEVRON_DOWN_ICON_PATH, mark, None)
        .end_aligned_popover(px(CARD_WIDTH - 14.));
        let primary = primary.clone();
        let checkout = cwd.to_owned();
        split_button::split_button(
            "detail-run-script",
            format!("Run {}", primary.name),
            mark("run"),
            Some(picker),
            cx,
            move |this, window, cx| this.run_action_in(&primary, checkout.clone(), window, cx),
        )
    }
}
