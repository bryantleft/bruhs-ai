//! Sidebar scope is independent of the active thread and its working directory.

use super::*;
use std::cell::Cell;

use super::super::project_grouping::Group;
use bruhs_models::AppView;

pub(in crate::views::workspace) fn project_dropdown_surface(
    id: &'static str,
    window: &Window,
) -> Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .w(px(264.0))
        .max_w((window.viewport_size().width - px(16.0)).max(px(0.0)))
        .p(px(6.0))
        .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
        .bg(theme::longan_900())
        .border_1()
        .border_color(theme::ring_modal())
}

pub(in crate::views::workspace) fn project_dropdown_results(
    id: &'static str,
    window: &Window,
    scroll: &ScrollHandle,
) -> Stateful<Div> {
    div()
        .id(id)
        .mt_1()
        .role(Role::ListBox)
        .aria_label("Projects")
        .max_h(px(280.0).min(window.viewport_size().height / 2.0))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .vertical_scrollbar(scroll)
}

pub(in crate::views::workspace) fn project_dropdown_row(
    index: usize,
    name: String,
    highlighted: bool,
    chosen: bool,
) -> Stateful<Div> {
    div()
        .id(("project-dropdown-row", index))
        .role(Role::ListBoxOption)
        .aria_label(name)
        .flex()
        .items_center()
        .gap_2()
        .h(px(32.0))
        .px_2()
        .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
        .cursor_pointer()
        // The choice takes the selection tint and keeps it under the pointer.
        .map(|el| {
            if chosen {
                el.bg(theme::selection())
            } else {
                el.when(highlighted, |el| el.bg(theme::longan_800()))
                    .hover(|el| el.bg(theme::longan_800()))
            }
        })
}

pub(in crate::views::workspace) struct ProjectFilterMenu {
    input: Entity<InputState>,
    highlighted: usize,
    scroll: ScrollHandle,
    trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    _subscription: Subscription,
}

enum Row {
    Add,
    All,
    Project(Group),
}

impl Row {
    fn label(&self) -> &str {
        match self {
            Self::Add => "Add project",
            Self::All => "All projects",
            Self::Project(group) => &group.label,
        }
    }
}

impl Workspace {
    pub(in crate::views::workspace) fn scoped_sidebar_groups(&self) -> Vec<Group> {
        if self.sidebar_project_filter.is_empty() {
            return Vec::new();
        }
        self.checkout_groups(true)
            .into_iter()
            .filter(|group| self.sidebar_project_filter.contains(&group.key))
            .collect()
    }

    fn sidebar_project_filter_rows(&self, query: &str) -> Vec<Row> {
        let query = query.trim().to_lowercase();
        [Row::Add, Row::All]
            .into_iter()
            .filter(|_| query.is_empty())
            .chain(
                self.checkout_groups(true)
                    .into_iter()
                    .filter(|group| group.label.to_lowercase().contains(&query))
                    .map(Row::Project),
            )
            .collect()
    }

    fn toggle_sidebar_project_filter(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.sidebar_project_menu.is_some() {
            self.dismiss_sidebar_project_filter(true, window, cx);
            return;
        }
        self.thread_menu_id = None;
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search projects…"));
        let subscription = cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                if let Some(menu) = &mut this.sidebar_project_menu {
                    menu.highlighted = 0;
                    menu.scroll.set_offset(Point::default());
                }
                cx.notify();
            }
        });
        self.sidebar_project_menu = Some(ProjectFilterMenu {
            input: input.clone(),
            highlighted: 0,
            scroll: ScrollHandle::new(),
            trigger_bounds: Rc::default(),
            _subscription: subscription,
        });
        cx.defer_in(window, move |_, window, cx| {
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        cx.notify();
    }

    pub(in crate::views::workspace) fn dismiss_sidebar_project_filter(
        &mut self,
        restore_focus: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.sidebar_project_menu = None;
        if restore_focus {
            self.sidebar_project_filter_focus.focus(window, cx);
        }
        cx.notify();
    }

    fn choose_sidebar_project_filter(
        &mut self,
        row: &Row,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match row {
            Row::Add => {
                self.open_palette_picker(PalettePickerPage::AddProject, window, cx);
                return;
            }
            Row::All => self.sidebar_project_filter.clear(),
            Row::Project(group) if extend => {
                let mut keys = self
                    .scoped_sidebar_groups()
                    .into_iter()
                    .map(|group| group.key)
                    .collect::<Vec<_>>();
                if keys.contains(&group.key) {
                    keys.retain(|key| key != &group.key);
                } else {
                    keys.push(group.key.clone());
                }
                self.sidebar_project_filter = keys;
                self.persist_and_notify(cx);
                return;
            }
            Row::Project(group) => self.sidebar_project_filter = vec![group.key.clone()],
        }
        self.dismiss_sidebar_project_filter(true, window, cx);
        self.persist_and_notify(cx);
    }

    fn sidebar_project_filter_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(menu) = self.sidebar_project_menu.as_ref() else {
            return;
        };
        if event.keystroke.modifiers.control
            || event.keystroke.modifiers.platform
            || event.keystroke.modifiers.alt
            || menu.input.read(cx).is_composing()
        {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss_sidebar_project_filter(true, window, cx),
            "enter" => {
                let query = menu.input.read(cx).value();
                if let Some(row) = self
                    .sidebar_project_filter_rows(&query)
                    .into_iter()
                    .nth(menu.highlighted)
                {
                    self.choose_sidebar_project_filter(
                        &row,
                        event.keystroke.modifiers.shift,
                        window,
                        cx,
                    );
                }
            }
            "up" | "down" | "home" | "end" => {
                let query = menu.input.read(cx).value();
                let count = self.sidebar_project_filter_rows(&query).len();
                if let Some(menu) = self.sidebar_project_menu.as_mut() {
                    menu.highlighted =
                        menu_step(Some(menu.highlighted), count, event.keystroke.key.as_str())
                            .unwrap_or(0);
                    if count > 0 {
                        menu.scroll.scroll_to_item(menu.highlighted);
                    }
                }
                cx.notify();
            }
            "tab" => {
                self.dismiss_sidebar_project_filter(true, window, cx);
                return;
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn start_sidebar_project_thread(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if window.modifiers().shift {
            self.new_thread(&super::super::NewThread, window, cx);
            return;
        }
        let groups = self.scoped_sidebar_groups();
        if let [group] = groups.as_slice() {
            let active = match &self.active_view {
                AppView::LinkedProjectThread { host, thread } => self
                    .linked_conversations()
                    .find(|(environment, _, candidate)| {
                        environment == host && &candidate.id == thread
                    })
                    .map(|(_, _, thread)| (Some(*host), thread.checkout.path.as_str())),
                _ => self
                    .active_thread()
                    .map(|thread| (None, thread.chat.read(cx).settings_project_path())),
            };
            let member = group
                .members
                .iter()
                .find(|member| Some((member.host, member.path.as_str())) == active)
                .or_else(|| group.members.first());
            if let Some(member) = member {
                if member.host.is_some() {
                    self.select_linked_project(member, window, cx);
                } else {
                    self.new_thread_in_project(
                        member.name.clone(),
                        member.path.clone(),
                        window,
                        cx,
                    );
                }
                return;
            }
        }
        self.open_palette_picker(PalettePickerPage::Thread, window, cx);
    }

    pub(super) fn render_sidebar_project_filter(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> Div {
        let scoped = self.scoped_sidebar_groups();
        let label = if scoped.is_empty() {
            SIDEBAR_NEW_PROJECT_LABEL.to_owned()
        } else {
            format!(
                "Filter threads by project: {}",
                scoped
                    .iter()
                    .map(|group| group.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let mark = if scoped.is_empty() {
            icon(
                assets::FOLDER_ICON_PATH,
                SIDEBAR_ICON_PX,
                theme::rambutan_400(),
            )
            .into_any_element()
        } else {
            let size = if scoped.len() == 1 {
                SIDEBAR_ICON_PX
            } else {
                12.0
            };
            div()
                .flex()
                .items_center()
                .children(scoped.iter().take(2).filter_map(|group| {
                    group.members.first().map(|member| {
                        self.project_mark(&member.scope(), &group.label, cx)
                            .render(size)
                    })
                }))
                .into_any_element()
        };
        let trigger = self
            .sidebar_icon_button(
                "desktop-sidebar-new-project",
                label.clone(),
                mark,
                Self::toggle_sidebar_project_filter,
                cx,
            )
            .track_focus(&self.sidebar_project_filter_focus)
            .aria_expanded(self.sidebar_project_menu.is_some())
            .when(!scoped.is_empty(), |el| el.bg(theme::selection()))
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx));
        let Some(menu) = &self.sidebar_project_menu else {
            return div().child(trigger);
        };
        let bounds = menu.trigger_bounds.clone();
        let query = menu.input.read(cx).value();
        let rows = self.sidebar_project_filter_rows(&query);
        let empty = rows.is_empty();
        let highlighted = menu.highlighted;
        let scroll = &menu.scroll;
        let popup = project_dropdown_surface("sidebar-project-filter-menu", window)
            .debug_selector(|| "desktop-sidebar-project-filter-menu".into())
            .capture_key_down(cx.listener(Self::sidebar_project_filter_key))
            .on_mouse_down_out(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if !bounds
                        .get()
                        .is_some_and(|rect| rect.contains(&event.position))
                    {
                        this.dismiss_sidebar_project_filter(false, window, cx);
                    }
                }),
            )
            .child(Input::new(&menu.input).aria_label("Search projects"))
            .child(
                project_dropdown_results("sidebar-project-filter-results", window, scroll)
                    .when(empty, |el| {
                        el.child(div().px_2().py_2().child("No matching projects"))
                    })
                    .children(rows.into_iter().enumerate().map(|(index, row)| {
                        let name = row.label().to_owned();
                        let selected = match &row {
                            Row::Add => false,
                            Row::All => scoped.is_empty(),
                            Row::Project(group) => {
                                scoped.iter().any(|chosen| chosen.key == group.key)
                            }
                        };
                        let mark = match &row {
                            Row::Project(group) => group
                                .members
                                .first()
                                .map(|member| self.project_mark(&member.scope(), &group.label, cx)),
                            _ => None,
                        };
                        let icon_path = if matches!(row, Row::Add) {
                            assets::FOLDER_PLUS_ICON_PATH
                        } else {
                            assets::FOLDER_ICON_PATH
                        };
                        project_dropdown_row(index, name.clone(), index == highlighted, selected)
                            .debug_selector(move || {
                                format!("desktop-sidebar-project-filter-row-{index}")
                            })
                            .aria_selected(selected)
                            .child(mark.map_or_else(
                                || {
                                    icon(icon_path, SIDEBAR_ICON_PX, theme::rambutan_400())
                                        .into_any_element()
                                },
                                |mark| mark.render(SIDEBAR_ICON_PX),
                            ))
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .when(selected, |el| {
                                el.child(icon(
                                    assets::CHECK_ICON_PATH,
                                    SIDEBAR_ICON_PX,
                                    theme::rambutan_100(),
                                ))
                            })
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                window.prevent_default();
                                this.choose_sidebar_project_filter(
                                    &row,
                                    event.modifiers().shift,
                                    window,
                                    cx,
                                );
                            }))
                    })),
            );
        let trigger_bounds = menu.trigger_bounds.clone();
        div()
            .relative()
            .on_children_prepainted(move |children, _, _| {
                trigger_bounds.set(children.first().copied())
            })
            .child(trigger)
            .child(
                div()
                    .absolute()
                    .top(relative(1.0))
                    .right_0()
                    .mt(px(4.0))
                    .child(
                        deferred(anchored().snap_to_window_with_margin(px(8.0)).child(popup))
                            .with_priority(2),
                    ),
            )
    }
}
