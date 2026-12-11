//! Workspace controls, repository state, and related conversations for the active thread.
mod activity;
mod editor_mark;
mod editor_picker;
mod relationships;
mod scripts;
mod split_button;
pub(super) mod usage;
mod version_control;
use super::*;

const CARD_WIDTH: f32 = 280.;
const CARD_RIGHT_INSET: f32 = 16.;
const INLINE_GAP: f32 = 16.;
const INLINE_MIN_HEIGHT: f32 = 228.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    environment: bool,
    resources: bool,
    open_in: bool,
    scripts: bool,
    branch: bool,
    git_actions: bool,
    changes: bool,
    servers: bool,
    automations: bool,
    lineage: bool,
    side_chats: bool,
    usage: bool,
    context: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            environment: true,
            resources: true,
            open_in: true,
            scripts: true,
            branch: true,
            git_actions: true,
            changes: true,
            servers: true,
            automations: true,
            lineage: true,
            side_chats: true,
            usage: false,
            context: false,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailPicker {
    Editor,
    Scripts,
    Branch,
}

pub(super) struct DetailsUi {
    measurement: Option<(String, Option<String>, String)>,
    measuring: bool,
    activity_expanded: bool,
    pub(super) installed_editors: Vec<&'static bruhs_models::logic::editor::EditorDefinition>,
    pub(super) folder_opener: Option<String>,
    pub(super) preferred_scripts: BTreeMap<String, String>,
    detecting_editors: bool,
    picker: Option<DetailPicker>,
    open_thread: Option<String>,
    pub(super) inline: bool,
    pub(super) hidden_inline: std::collections::BTreeSet<String>,
    pub(super) card: FocusHandle,
}
impl DetailsUi {
    #[cfg(test)]
    pub(super) fn last_measurement(&self) -> Option<&(String, Option<String>, String)> {
        self.measurement.as_ref()
    }

    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            measuring: false,
            activity_expanded: false,
            installed_editors: Vec::new(),
            folder_opener: None,
            preferred_scripts: BTreeMap::new(),
            detecting_editors: false,
            picker: None,
            measurement: None,
            open_thread: None,
            inline: false,
            hidden_inline: Default::default(),
            card: cx.focus_handle(),
        }
    }
    pub(super) fn close(&mut self) {
        self.open_thread = None;
        self.picker = None;
    }
    fn toggle_picker(&mut self, picker: DetailPicker, open: bool) {
        if open {
            self.picker = Some(picker);
        } else if self.picker == Some(picker) {
            self.picker = None;
        }
    }
    pub(super) fn is_open(&self, id: &str) -> bool {
        if self.inline {
            !self.hidden_inline.contains(id)
        } else {
            self.open_thread.as_deref() == Some(id)
        }
    }
    pub(super) fn open_for_active_thread(&self, id: Option<&str>) -> bool {
        id.is_some_and(|id| self.is_open(id))
    }
}

impl Workspace {
    pub(super) fn dismiss_thread_details(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if self.details.open_thread.is_none() {
            return false;
        }
        self.details.close();
        if let Some(t) = self.active_thread() {
            t.chat.read(cx).details_trigger.clone().focus(window, cx);
        }
        cx.notify();
        true
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "snake_case")]
pub(super) enum Origin {
    Handoff(String),
    SideChat(String),
}
impl Origin {
    pub(super) fn parent(&self) -> &str {
        match self {
            Self::Handoff(id) | Self::SideChat(id) => id,
        }
    }
}

impl Workspace {
    pub(super) fn thread_details_visible(&self, id: &str) -> bool {
        self.details.is_open(id)
            && (self.details.inline
                || !self.overlay_open()
                || matches!(self.overlay, Some(Overlay::UpdateConfirm { .. })))
    }

    pub(super) fn conversation_with_details(
        &self,
        thread: &DesktopThread,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let workspace = cx.weak_entity();
        let inline = self.details.inline;
        let open = self.thread_details_visible(&thread.id);
        let chat_width = self.chat_width.limit();
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .relative()
            .flex()
            .flex_col()
            .child(
                canvas(
                    move |bounds, _, cx| {
                        // The centered conversation keeps its width. An inline card
                        // needs room in the space already available to its right.
                        let fits = chat_width.is_some_and(|chat_width| {
                            let gutter =
                                (bruhs_ui::zoom::css_px(bounds.size.width) - chat_width) / 2.;
                            gutter >= CARD_WIDTH + CARD_RIGHT_INSET + INLINE_GAP
                                && bruhs_ui::zoom::css_px(bounds.size.height) >= INLINE_MIN_HEIGHT
                        });
                        if fits != inline {
                            cx.defer(move |cx| {
                                let _ = workspace.update(cx, |ws, cx| {
                                    if ws.details.inline != fits {
                                        ws.details.inline = fits;
                                        ws.details.close();
                                        if fits {
                                            ws.refresh_thread_editors(cx);
                                        }
                                        if fits && ws.appearance.thread_details.automations {
                                            ws.reactive_automations
                                                .update(cx, |panel, cx| panel.refresh_snapshot(cx));
                                        }
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                div()
                    .min_w_0()
                    .min_h_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(thread.chat.clone()),
            )
            .when(open, |main| {
                main.child(self.thread_details_card(thread, window, cx))
            })
            .into_any_element()
    }

    pub(super) fn toggle_thread_details(&mut self, win: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(thread) = self.active_thread() else {
            return;
        };
        let id = thread.id.clone();
        if self.details.inline {
            if self.details.hidden_inline.remove(&id) {
                self.refresh_thread_editors(cx);
                self.details.card.focus(win, cx);
            } else {
                self.details.hidden_inline.insert(id);
                self.details.picker = None;
            }
            self.persist_and_notify(cx);
            return;
        }
        if self.details.is_open(&id) {
            self.dismiss_thread_details(win, cx);
            return;
        }
        self.details.open_thread = Some(id);
        self.refresh_thread_editors(cx);
        self.details.card.focus(win, cx);
        if self.appearance.thread_details.automations {
            self.reactive_automations
                .update(cx, |panel, cx| panel.refresh_snapshot(cx));
        }
        cx.notify();
    }

    fn new_side_chat(&mut self, win: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(thread) = self.active_thread() else {
            return;
        };
        let parent = thread.id.clone();
        let view = thread.chat.read(cx);
        let context = view
            .conversation_context(&view.messages)
            .or_else(|| view.import_context.clone());
        let project = view.project_scoped.then(|| {
            (
                thread.project_name.clone(),
                view.settings_project_path().to_owned(),
            )
        });
        let worktree = view.worktree_path.clone();
        let branch = thread.branch.clone();
        self.details.close();
        if let Some((name, path)) = project {
            self.new_thread_in_project(name, path, win, cx);
        } else {
            self.new_general_thread(win, cx);
        }
        if let Some(thread) = self.active_thread() {
            let child = thread.id.clone();
            thread.chat.update(cx, |chat, cx| {
                chat.import_context = context;
                chat.lock_place(worktree, branch, cx);
                cx.notify();
            });
            self.thread_origins.insert(child, Origin::SideChat(parent));
            self.persist_and_notify(cx);
        }
    }

    fn detail_action(
        &self,
        id: impl Into<SharedString>,
        icon: &'static str,
        label: impl Into<SharedString>,
        cx: &Context<'_, Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<'_, Self>) + 'static,
    ) -> AnyElement {
        let button = bruhs_ui::card::menu_row(id, icon, label, ButtonState::Enabled);
        on_press_view(button, cx, move |this, win, cx| {
            this.details.close();
            action(this, win, cx);
            cx.notify();
        })
        .into_any_element()
    }

    pub(super) fn thread_details_card(
        &self,
        thread: &DesktopThread,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let prefs = self.appearance.thread_details;
        let chat = thread.chat.read(cx);
        let mut env_rows = Vec::new();
        let mut code_rows = Vec::new();
        let active_rows = self.thread_active_rows(thread, cx);
        let activity_rows = self.thread_activity_rows(thread, cx);
        let cwd = chat.worktree_path.as_ref().unwrap_or(&chat.project_path);
        let scoped = chat.project_scoped && !cwd.is_empty();
        if prefs.environment {
            if scoped {
                let worktree = chat.worktree_path.as_deref();
                let name = worktree
                    .and_then(|path| Path::new(path).file_name()?.to_str())
                    .unwrap_or(&thread.project_name);
                let kind = if worktree.is_some() {
                    "Worktree"
                } else {
                    "Local checkout"
                };
                let button = bruhs_ui::card::menu_row(
                    "detail-environment",
                    assets::FOLDER_ICON_PATH,
                    name.to_owned(),
                    ButtonState::Enabled,
                )
                .aria_label(format!("{name}, {kind}"))
                .child(
                    div()
                        .ml_auto()
                        .flex_shrink_0()
                        .text_size(px(11.))
                        .text_color(theme::rambutan_400())
                        .child(kind),
                );
                let entity = thread.chat.clone();
                env_rows.push(
                    on_press_view(button, cx, move |this, window, cx| {
                        this.details.close();
                        entity.update(cx, |chat, cx| chat.toggle_workspace_menu(window, cx));
                        cx.notify();
                    })
                    .into_any_element(),
                );
            } else {
                env_rows.push(detail_meta(
                    "detail-environment",
                    assets::TOOL_TERMINAL_ICON_PATH,
                    "Local environment".into(),
                ));
            }
        }
        if scoped && prefs.open_in {
            if let Some(opener) = self.thread_editor_button(cwd, cx) {
                env_rows.push(opener);
            }
        }
        if scoped && prefs.scripts {
            env_rows.push(self.thread_script_button(chat.settings_project_path(), cwd, cx));
        }
        if scoped {
            self.thread_version_control_rows(thread, prefs, &mut code_rows, cx);
        }
        let (lineage_rows, side_chat_rows) = self.thread_relationship_rows(thread, prefs, cx);
        let mut rows = Vec::new();
        for group in [
            env_rows,
            code_rows,
            active_rows,
            lineage_rows,
            side_chat_rows,
            activity_rows,
        ] {
            if group.is_empty() {
                continue;
            }
            if !rows.is_empty() {
                rows.push(
                    div()
                        .my_1()
                        .border_t_1()
                        .border_color(theme::longan_800().opacity(0.6))
                        .into_any_element(),
                );
            }
            rows.extend(group);
        }
        div()
            .absolute()
            .top(px(52.))
            .right(px(CARD_RIGHT_INSET))
            .w(px(CARD_WIDTH))
            .max_w_full()
            .child(
                bruhs_ui::card::popover_card("thread-details-card")
                    .debug_selector(|| "thread-details-card".into())
                    .track_focus(&self.details.card)
                    .role(if self.details.inline {
                        Role::Group
                    } else {
                        Role::Dialog
                    })
                    .aria_label("Thread details")
                    .when(self.details.inline, |el| {
                        el.border_color(theme::longan_800().opacity(0.9))
                    })
                    .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        if this.details.inline
                            || this.overlay_open()
                            || this.details.picker.is_some()
                        {
                            return;
                        }
                        // The update confirmation opens on mouse-up.
                        if this
                            .modal_focus
                            .update_sidebar_bounds
                            .get()
                            .is_some_and(|bounds| bounds.contains(&event.position))
                        {
                            return;
                        }
                        if let Some(t) = this.active_thread() {
                            if t.chat
                                .read(cx)
                                .details_trigger_bounds
                                .get()
                                .contains(&event.position)
                            {
                                return;
                            }
                        }
                        this.details.close();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("thread-details-items")
                            .overflow_y_scroll()
                            .max_h((window.viewport_size().height - px(142.)).max(px(70.)))
                            .p(px(6.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .children(rows),
                    ),
            )
            .into_any_element()
    }
}

fn detail_meta(id: &'static str, icon: &'static str, text: String) -> AnyElement {
    div()
        .debug_selector(move || id.into())
        .h(px(28.))
        .px_2()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(12.5))
        .text_color(theme::rambutan_400())
        .child(
            svg()
                .path(icon)
                .size(px(14.))
                .flex_shrink_0()
                .text_color(theme::rambutan_500()),
        )
        .child(div().min_w_0().truncate().child(text))
        .into_any_element()
}
