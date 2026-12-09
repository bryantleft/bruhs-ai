//! The ⌘K command bar: actions, thread and record search, local servers, and running a pick.

use super::*;
use bruhs_models::logic::palette;
use bruhs_models::logic::preview;
use bruhs_ui::press::on_press_view;
use bruhs_ui::zoom::px;

pub(super) const COMMAND_ACTIONS: &[CommandAction] = palette::PALETTE_ACTIONS;

impl PaletteItem {
    pub(super) fn group(&self) -> &'static str {
        match self {
            Self::Action(action) => action.group,
            Self::LinkedProject(_) | Self::Project { .. } => "Projects",
            Self::Thread { .. } | Self::LinkedThread { .. } => "Threads",
            Self::Server { .. } => preview::LOCAL_SERVERS_GROUP,
            Self::Record(_) => "Records",
        }
    }

    pub(super) fn label(&self) -> String {
        match self {
            Self::Action(action) => action.label.to_string(),
            Self::LinkedProject(p) => p.name.clone(),
            Self::Project { name, .. } => name.clone(),
            Self::Thread { title, .. } | Self::LinkedThread { title, .. } => title.clone(),
            Self::Server { port, .. } => preview::local_server_label(*port),
            Self::Record(hit) => format!("{}: {}", hit.document.kind.label(), hit.document.title),
        }
    }

    pub(super) fn hint(&self) -> String {
        match self {
            Self::Action(action) => action.hint.to_string(),
            Self::LinkedProject(p) => format!("{}: {}", p.environment, p.path),
            Self::Project { path, .. } => path.clone(),
            Self::Thread { hint, .. } | Self::LinkedThread { hint, .. } => hint.clone(),
            Self::Server { command, .. } => command.clone(),
            Self::Record(hit) => hit.document.subtitle.clone(),
        }
    }

    pub(super) fn selector(&self) -> String {
        match self {
            Self::Action(action) => format!("desktop-command-action-{}", action.id),
            Self::LinkedProject(p) => {
                format!("desktop-command-linked-project-{}", element_key(&p.scope()))
            }
            Self::Project { path, .. } => format!("desktop-command-project-{}", element_key(path)),
            Self::Thread { id, .. } => format!("desktop-command-thread-{}", element_key(id)),
            Self::LinkedThread { host, id, .. } => format!(
                "desktop-command-linked-thread-{host}-{}",
                element_key(id.as_str())
            ),
            Self::Server { port, .. } => format!("desktop-command-server-{port}"),
            Self::Record(hit) => format!(
                "desktop-command-record-{}-{}",
                element_key(hit.document.kind.label()),
                element_key(&hit.document.id)
            ),
        }
    }
}

pub(super) const PALETTE_THREAD_LIMIT_MIXED: usize = 6;
pub(super) const PALETTE_RECORD_LIMIT: usize = 20;
pub(super) use bruhs_models::logic::palette::{text_matches_query, thread_link_id};
pub(super) const COMMAND_BAR_INPUT_PLACEHOLDER: &str = "What do you need?";
pub(super) const COMMAND_BAR_BODY_FONT_FAMILY: &str = "Monaspace Neon";
pub(super) const COMMAND_BAR_LABEL_FONT_FAMILY: &str = "Monaspace Argon";
pub(super) const COMMAND_BAR_INPUT_TEXT_SIZE_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
pub(super) const COMMAND_BAR_INPUT_X_PADDING_PX: f32 = 16.0;
pub(super) const COMMAND_BAR_INPUT_Y_PADDING_PX: f32 = 12.0;
/// The web input's line box: its text at the page's 1.5 line height.
pub(super) const COMMAND_BAR_INPUT_LINE_HEIGHT_PX: f32 = COMMAND_BAR_INPUT_TEXT_SIZE_PX * 1.5;
#[cfg(test)]
pub(super) const COMMAND_BAR_OVERLAY_OPACITY: f32 = bruhs_ui::dialog::DIALOG_OVERLAY_OPACITY;
pub(super) const COMMAND_BAR_LIST_MAX_HEIGHT_PX: f32 = 576.0;
pub(super) const COMMAND_BAR_LIST_X_PADDING_PX: f32 = 8.0;
pub(super) const COMMAND_BAR_LIST_Y_PADDING_PX: f32 = 8.0;
pub(super) const COMMAND_BAR_EMPTY_X_PADDING_PX: f32 = 16.0;
pub(super) const COMMAND_BAR_EMPTY_Y_PADDING_PX: f32 = 32.0;
pub(super) const COMMAND_BAR_ACTION_RADIUS_PX: f32 = 8.0;
pub(super) const COMMAND_BAR_ACTION_TEXT_SIZE_PX: f32 = 12.0;
pub(super) const COMMAND_BAR_ACTION_X_PADDING_PX: f32 = 12.0;
pub(super) const COMMAND_BAR_ACTION_Y_PADDING_PX: f32 = 8.0;
pub(super) const COMMAND_BAR_GROUP_TEXT_SIZE_PX: f32 = 12.0;
pub(super) const COMMAND_BAR_GROUP_X_PADDING_PX: f32 = 12.0;
pub(super) const COMMAND_BAR_GROUP_BOTTOM_PADDING_PX: f32 = 4.0;
/// `.palette-heading`'s top padding (`--spacing(3)`); the first heading
/// takes the bottom's 4px (`:first-child`).
pub(super) const COMMAND_BAR_GROUP_TOP_PADDING_PX: f32 = 12.0;
pub(super) const COMMAND_BAR_FOOTER_TEXT_SIZE_PX: f32 = 12.0;
pub(super) const COMMAND_BAR_FOOTER_X_PADDING_PX: f32 = 16.0;
pub(super) const COMMAND_BAR_FOOTER_Y_PADDING_PX: f32 = 8.0;
pub(super) const COMMAND_BAR_FOOTER_HINT_GAP_PX: f32 = 4.0;
pub(super) const NEW_PROJECT_LABEL: &str = "New project";

pub(super) fn palette_footer(leading: impl IntoElement, trailing: impl IntoElement) -> Div {
    div()
        .debug_selector(|| "desktop-palette-footer".into())
        .flex_shrink_0()
        .px(px(COMMAND_BAR_FOOTER_X_PADDING_PX))
        .py(px(COMMAND_BAR_FOOTER_Y_PADDING_PX))
        .border_t_1()
        // Theme `hairline`: longan-800 vanished on the longan-800 panel.
        .border_color(theme::hairline())
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .font_family(crate::theme::FontFace::Interface.with_default(COMMAND_BAR_BODY_FONT_FAMILY))
        .text_size(px(COMMAND_BAR_FOOTER_TEXT_SIZE_PX))
        .text_color(theme::rambutan_500())
        .child(leading)
        .child(trailing)
}

pub(super) fn palette_footer_hint(key: &'static str, label: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(COMMAND_BAR_FOOTER_HINT_GAP_PX))
        .child(bruhs_ui::kbd::shortcut(key))
        .child(label)
}

pub(super) fn palette_navigation_hints() -> Div {
    div()
        .flex()
        .gap(px(COMMAND_BAR_FOOTER_HINT_GAP_PX))
        .child(palette_footer_hint("↑↓", "navigate"))
        .child(palette_footer_hint("↵", "select"))
}

impl Workspace {
    pub(super) fn has_palette_back(&self) -> bool {
        match self.top_layer {
            Some(TopLayer::ProjectPicker { palette_page, .. }) => palette_page.is_some(),
            Some(TopLayer::CommandBar) => {
                matches!(self.palette_back, Some(PaletteBack::Servers { .. }))
            }
            Some(layer) => {
                matches!(self.palette_back, Some(PaletteBack::Dialog(child)) if child == layer)
            }
            None => false,
        }
    }

    pub(super) fn return_to_palette(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.has_palette_back() {
            return false;
        }
        let back = self.palette_back.take();
        self.open_top_layer(TopLayer::CommandBar);
        self.palette_mode = PaletteMode::Commands;
        if let Some(PaletteBack::Servers {
            query,
            selected_index,
            scroll,
        }) = back
        {
            self.command_input
                .update(cx, |input, cx| input.set_value(query, window, cx));
            self.command_selected_index = selected_index;
            self.command_scroll.set_offset(scroll);
        }
        self.focus_command_input(window, cx);
        cx.notify();
        true
    }

    pub(super) fn dismiss_palette_surface(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.return_to_palette(window, cx) {
            self.close_transient_surfaces();
            cx.notify();
        }
    }

    pub(super) fn palette_back_button(
        &self,
        id: &'static str,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        let button = div()
            .id(id)
            .debug_selector(move || id.into())
            .role(Role::Button)
            .aria_label("Back to command palette")
            .track_focus(&self.palette_back_focus)
            .tab_index(0)
            .cursor_pointer()
            .rounded(px(2.))
            .hover(|el| el.text_color(theme::rambutan_200()))
            .focus_visible(|el| el.bg(theme::longan_700()).text_color(theme::rambutan_100()))
            .child(palette_footer_hint("esc", "back"));
        on_press_view(button, cx, |this, window, cx| {
            this.return_to_palette(window, cx);
        })
    }

    pub(super) fn reset_and_focus_command_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.modal_start_focus_handle.contains_focused(window, cx) {
            self.palette_return_focus = window
                .focused(cx)
                .map(|focus| (self.active_view.clone(), focus));
        }
        self.reset_command_input(window, cx);
        self.focus_command_input(window, cx);
    }

    pub(super) fn reset_command_input(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.command_selected_index = 0;
        self.command_scroll.set_offset(Point::default());
        self.command_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
    }

    pub(super) fn focus_command_input(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let input = self.command_input.clone();
        cx.defer_in(window, move |this, window, cx| {
            if this.command_bar_visible() {
                input.update(cx, |input, cx| input.focus(window, cx));
            }
        });
    }

    pub(super) fn command_query(&self, cx: &App) -> String {
        self.command_input.read(cx).text().to_lowercase()
    }

    pub(super) fn command_action_matches_query(action: &CommandAction, query: &str) -> bool {
        palette::action_matches_query(action, query)
            || (action.id == "open-project" && "new project".contains(query))
    }

    pub(super) fn clamp_command_selected_index(index: usize, count: usize) -> usize {
        palette::clamp_selected_index(index, count)
    }

    pub(super) fn move_command_selected_index(
        index: usize,
        count: usize,
        key: &str,
    ) -> Option<usize> {
        palette::move_selected_index(index, count, key)
    }

    pub(super) fn filtered_command_actions(&self, cx: &App) -> Vec<&'static CommandAction> {
        let query = self.command_query(cx);
        let mut actions: Vec<_> = COMMAND_ACTIONS
            .iter()
            .filter(|action| {
                if !matches!(
                    action.id,
                    "copy-prompt-link" | "copy-prompt-link-with-context"
                ) {
                    return true;
                }
                self.active_view == AppView::Chat
                    && self.active_thread().is_some_and(|thread| {
                        let chat = thread.chat.read(cx);
                        !chat.prompt_link_text(cx).trim().is_empty()
                            && (action.id == "copy-prompt-link"
                                || chat.project_scoped
                                    && self
                                        .project_prompt_repository(chat.settings_project_path())
                                        .is_some())
                    })
            })
            .filter(|action| Self::command_action_matches_query(action, &query))
            .collect();
        // Rendering groups rows; keyboard indices must use that same order.
        palette::group_actions_in_catalog_order(&mut actions);
        actions
    }

    pub(super) fn execute_first_command(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let items = self.filtered_palette_items(cx);
        let selected_index =
            Self::clamp_command_selected_index(self.command_selected_index, items.len());
        if let Some(item) = items.get(selected_index).cloned() {
            self.execute_palette_item(item, window, cx);
        }
    }

    pub(super) fn move_command_selection(&mut self, key: &str, cx: &mut Context<'_, Self>) -> bool {
        if Self::move_command_selected_index(0, 0, key).is_none() {
            return false;
        }
        let items = self.filtered_palette_items(cx);
        let count = items.len();
        let Some(next_index) =
            Self::move_command_selected_index(self.command_selected_index, count, key)
        else {
            return false;
        };

        if self.command_selected_index != next_index {
            self.command_selected_index = next_index;
            let mut previous = None;
            let headers = items
                .iter()
                .take(next_index + 1)
                .filter(|item| {
                    let group = item.group();
                    let changed = previous != Some(group);
                    previous = Some(group);
                    changed
                })
                .count();
            self.command_scroll.scroll_to_item(next_index + headers);
            cx.notify();
        }
        true
    }

    pub(super) fn execute_command_action(
        &mut self,
        action_id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match action_id {
            "nav-today" => self.activate_sidebar_view(AppView::Today, window, cx),
            "nav-inbox" => self.open_inbox_view(window, cx),
            "nav-knowledge" => self.open_knowledge_view(window, cx),
            "nav-chat" => self.open_chat_view(&OpenChatView, window, cx),
            "nav-tasks" => self.open_tasks_view(&OpenTasksView, window, cx),
            "nav-calendar" => self.open_calendar_view(&OpenCalendarView, window, cx),
            "nav-life" => self.activate_sidebar_view(AppView::Life, window, cx),
            "nav-automations" => self.activate_sidebar_view(AppView::Automations, window, cx),
            "nav-workbench" => self.activate_sidebar_view(AppView::Workbench, window, cx),
            "open-usage" => {
                self.top_layer = None;
                self.open_usage_dashboard(window, cx);
            }
            "nav-whiteboards" => self.show_whiteboard(false, window, cx),
            "new-whiteboard" => self.show_whiteboard(true, window, cx),
            "nav-terminal" => self.open_terminal_view(&OpenTerminalView, window, cx),
            "open-project" => self.open_palette_picker(PalettePickerPage::Project, window, cx),
            "new-thread" => self.open_palette_picker(PalettePickerPage::Thread, window, cx),
            "import-thread" => {
                let from_palette = self.command_bar_visible();
                self.open_import_thread(&ImportThread, window, cx);
                self.palette_back =
                    from_palette.then_some(PaletteBack::Dialog(TopLayer::ImportThread));
            }
            "move-in" => {
                let from_palette = self.command_bar_visible();
                self.open_move_in(
                    move_in_ui::MoveInStart {
                        tab: move_in_ui::MoveInTab::OpenClaw,
                        text: None,
                        from: None,
                    },
                    window,
                    cx,
                );
                self.palette_back = from_palette.then_some(PaletteBack::Dialog(TopLayer::MoveIn));
            }
            "open-terminal" => self.open_terminal(&OpenTerminal, window, cx),
            "toggle-terminal" => self.toggle_terminal(&ToggleTerminal, window, cx),
            "new-terminal" => self.open_new_terminal(window, cx),
            "local-servers" => self.open_local_servers(&OpenLocalServers, window, cx),
            "nav-meetings" => self.open_meetings_list(cx),
            "nav-people" => self.activate_sidebar_view(AppView::People, window, cx),
            "nav-search" => self.activate_sidebar_view(AppView::Search, window, cx),
            "new-task" => self.open_task_create(window, cx),
            "plan-day" => {
                self.active_view = AppView::Today;
                self.draft_desktop_day_plan(cx);
            }
            "smart-scheduling" => {
                self.active_view = AppView::Calendar;
                self.scheduling_visible = true;
                self.close_transient_surfaces();
                self.persist_and_notify(cx);
            }
            "new-document" => self.new_knowledge_document(window, cx),
            "new-web-clip" => self.start_source_clip(window, cx),
            "import-conversation" => self.start_inbox_import(window, cx),
            "capture" => self.open_capture_dialog(&OpenCapture, window, cx),
            "new-meeting-note" => {
                self.close_transient_surfaces();
                self.active_view = AppView::Meetings;
                self.begin_note_edit(None, window, cx);
            }
            "toggle-sidebar" => {
                self.close_transient_surfaces();
                self.toggle_sidebar_for_window(window, cx);
            }
            "settings" => self.open_settings(&OpenSettings, window, cx),
            "report-bug" => {
                self.dismiss_palette_surface(window, cx);
                self.open_bug_report(cx);
            }
            "workspace.focusNext" | "workspace.focusPrevious" => {
                self.top_layer = None;
                if let Some((view, focus)) = self.palette_return_focus.take() {
                    if view == self.active_view {
                        focus.focus(window, cx);
                    }
                }
                self.step_workspace_focus(action_id == "workspace.focusPrevious", window, cx);
                cx.notify();
            }
            "toggle-diff" => self.toggle_diff(&ToggleDiff, window, cx),
            "toggle-preview" => self.toggle_preview(&TogglePreview, window, cx),
            "toggle-files" => self.toggle_files(cx),
            "model-picker" => {
                self.close_transient_surfaces();
                self.toggle_model_picker(&ToggleModelPicker, window, cx);
            }
            "toggle-panel" => self.toggle_panel(&TogglePanel, window, cx),
            "toggle-tasks" => self.toggle_tasks(&ToggleTasks, window, cx),
            "stash-prompt" => {
                if let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) {
                    chat.update(cx, |chat, cx| chat.stash_current_draft(window, cx));
                }
            }
            "open-in-editor" => {
                self.open_project_in_editor_action(&OpenProjectInEditor, window, cx);
            }
            "pin-thread" => self.toggle_pin_active(cx),
            "settle-thread" => self.toggle_settle_active(cx),
            "copy-thread-link" => self.copy_active_thread_link(cx),
            "copy-prompt-link" => self.copy_active_prompt_link(false, window, cx),
            "copy-prompt-link-with-context" => self.copy_active_prompt_link(true, window, cx),
            "copy-resume-command" => {
                self.close_transient_surfaces();
                self.copy_resume_command(cx);
            }
            "copy-thread-markdown" => {
                self.close_transient_surfaces();
                self.copy_thread_markdown(cx);
            }
            "continue-in-workbench" => {
                self.close_transient_surfaces();
                self.continue_in_workbench(cx);
            }
            "copy-pull-link" => self.copy_open_pull(true, cx),
            "copy-pull-number" => self.copy_open_pull(false, cx),
            _ => {}
        }
    }

    pub(super) fn focus_command_bar(
        &mut self,
        _: &FocusCommandBar,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.return_to_palette(window, cx) {
            return;
        }
        // Web ⌘K: toggles the bar alone; a form dialog under it stays open.
        let should_open = !self.command_bar_visible();
        if should_open {
            self.refresh_project_identities(cx);
            self.refresh_linked_projects(false, cx);
            self.open_top_layer(TopLayer::CommandBar);
        } else {
            self.leave_import_dialog();
            self.top_layer = None;
        }
        self.palette_mode = PaletteMode::Commands;
        if should_open {
            self.meetings_hub
                .update(cx, |hub, cx| hub.ensure_search_cache(cx));
            self.reset_and_focus_command_input(window, cx);
        }
        cx.notify();
    }

    pub(super) fn open_palette_in_mode(
        &mut self,
        mode: PaletteMode,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(mode, PaletteMode::Commands) {
            self.refresh_project_identities(cx);
            self.refresh_linked_projects(false, cx);
        }
        self.palette_mode = mode;
        self.open_top_layer(TopLayer::CommandBar);
        self.reset_and_focus_command_input(window, cx);
        cx.notify();
    }

    /// ⌘⇧J: palette listing localhost listeners; picking one opens it.
    pub(super) fn open_local_servers(
        &mut self,
        _: &OpenLocalServers,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.command_bar_visible() || self.palette_mode != PaletteMode::Servers {
            let back = self.command_bar_visible().then(|| PaletteBack::Servers {
                query: self.command_input.read(cx).value(),
                selected_index: self.command_selected_index,
                scroll: self.command_scroll.offset(),
            });
            self.open_palette_in_mode(PaletteMode::Servers, window, cx);
            self.palette_back = back;
        }
        self.refresh_local_servers(cx);
    }

    /// ⌘⇧F: open universal local search.
    pub(super) fn search_threads(
        &mut self,
        _: &SearchThreads,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.activate_sidebar_view(AppView::Search, window, cx);
    }

    #[cfg(test)]
    pub(super) fn refresh_local_servers(&mut self, cx: &mut Context<'_, Self>) {
        self.local_servers_loading = false;
        cx.notify();
    }

    #[cfg(not(test))]
    pub(super) fn refresh_local_servers(&mut self, cx: &mut Context<'_, Self>) {
        self.local_servers_generation += 1;
        let generation = self.local_servers_generation;
        self.local_servers_loading = true;
        let runtime = Arc::clone(&cx.global::<DesktopState>().runtime);
        let (tx, rx) = async_channel::bounded::<Vec<LocalServer>>(1);
        runtime.spawn(async move {
            let servers = bruhs_core::preview::scan_local_servers(&[]).await;
            let _ = tx.send(servers).await;
        });
        cx.spawn(async move |this, cx| {
            let Ok(servers) = rx.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.local_servers_generation != generation {
                    return;
                }
                this.local_servers = servers;
                this.local_servers_loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn thread_palette_item(&self, thread: &DesktopThread, cx: &App) -> PaletteItem {
        let chat = thread.chat.read(cx);
        let place = if thread.project_name.is_empty() {
            "Chat".to_string()
        } else {
            self.project_list
                .title(chat.settings_project_path())
                .unwrap_or(&thread.project_name)
                .to_owned()
        };
        PaletteItem::Thread {
            id: thread.id.clone(),
            title: chat.thread_title.clone(),
            hint: format!(
                "{place}, {}",
                relative_age(thread.updated_at_ms, EpochMs::now())
            ),
        }
    }

    pub(super) fn matching_thread_items(&self, query: &str, cx: &App) -> Vec<PaletteItem> {
        use bruhs_models::workspace_bridge::LowercaseQuery;

        let terms: Vec<_> = query.split_whitespace().map(LowercaseQuery::new).collect();
        let mut matchers: Vec<_> = terms.iter().map(LowercaseQuery::matcher).collect();
        let mut matches = |text: &str| matchers.iter_mut().all(|term| term.matches(text));
        let mut threads: Vec<(usize, &DesktopThread)> = self
            .threads
            .iter()
            .enumerate()
            .filter(|(_, thread)| {
                if terms.is_empty() {
                    return true;
                }
                let chat = thread.chat.read(cx);
                matches(&chat.thread_title)
                    || matches(
                        self.project_list
                            .title(chat.settings_project_path())
                            .unwrap_or(&thread.project_name),
                    )
                    || chat
                        .messages
                        .iter()
                        .any(|message| matches(&message.content))
            })
            .collect();
        // Mixed results only show six threads. Rank that prefix before copying
        // titles/ids and formatting ages; source position preserves stable ties.
        let rank = |(left_index, left): &(usize, &DesktopThread),
                    (right_index, right): &(usize, &DesktopThread)| {
            right
                .updated_at_ms
                .cmp(&left.updated_at_ms)
                .then_with(|| left_index.cmp(right_index))
        };
        if threads.len() > PALETTE_THREAD_LIMIT_MIXED {
            threads.select_nth_unstable_by(PALETTE_THREAD_LIMIT_MIXED, rank);
            threads.truncate(PALETTE_THREAD_LIMIT_MIXED);
        }
        threads.sort_unstable_by(rank);
        threads
            .into_iter()
            .map(|(_, thread)| self.thread_palette_item(thread, cx))
            .collect()
    }

    pub(super) fn matching_server_items(&self, query: &str) -> Vec<PaletteItem> {
        self.local_servers
            .iter()
            .filter(|server| preview::local_server_matches(server.port, &server.command, query))
            .map(|server| PaletteItem::Server {
                port: server.port,
                command: server.command.clone(),
            })
            .collect()
    }

    pub(super) fn filtered_palette_items(&self, cx: &Context<'_, Self>) -> Vec<PaletteItem> {
        let query = self.command_query(cx);
        if let Some(id) = thread_link_id(&query) {
            return self
                .threads
                .iter()
                .filter(|thread| thread.id == id)
                .map(|thread| self.thread_palette_item(thread, cx))
                .collect();
        }
        match self.palette_mode {
            PaletteMode::Commands => {
                let mut items: Vec<PaletteItem> = self
                    .filtered_command_actions(cx)
                    .into_iter()
                    .map(PaletteItem::Action)
                    .collect();
                if !query.is_empty() {
                    for group in self.grouped_projects() {
                        let grouped = group.members.len() > 1;
                        let mut matches = group.members.iter().filter(|p| {
                            text_matches_query(
                                &format!(
                                    "project {} {} {} {}",
                                    p.name, p.path, group.label, p.environment
                                ),
                                &query,
                            )
                        });
                        if let Some(first) = matches.next() {
                            let target = self
                                .active_project
                                .as_ref()
                                .and_then(|active| {
                                    std::iter::once(first)
                                        .chain(matches)
                                        .find(|p| p.host.is_none() && p.path == active.path)
                                })
                                .unwrap_or(first);
                            let name = if grouped {
                                group.label
                            } else {
                                target.name.clone()
                            };
                            items.push(if target.host.is_some() {
                                PaletteItem::LinkedProject(project_grouping::Member {
                                    name,
                                    ..target.clone()
                                })
                            } else {
                                PaletteItem::Project {
                                    path: target.path.clone(),
                                    name,
                                }
                            });
                        }
                    }
                    items.extend(self.matching_thread_items(&query, cx));
                    items.extend(
                        self.linked_conversations()
                            .filter_map(|(host, name, thread)| {
                                (query.is_empty()
                                    || text_matches_query(&thread.title, &query)
                                    || text_matches_query(&name, &query)
                                    || text_matches_query(&thread.checkout.path, &query))
                                .then(|| PaletteItem::LinkedThread {
                                    host,
                                    id: thread.id.clone(),
                                    title: thread.title.clone(),
                                    hint: format!("{name}: {}", thread.checkout.path),
                                })
                            })
                            .take(PALETTE_THREAD_LIMIT_MIXED),
                    );
                    let thread_ids: HashSet<_> = items
                        .iter()
                        .filter_map(|item| match item {
                            PaletteItem::Thread { id, .. } => Some(id.as_str()),
                            _ => None,
                        })
                        .collect();
                    let records: Vec<_> = self
                        .universal_search(&query, cx)
                        .1
                        .into_iter()
                        .filter(|hit| {
                            hit.document.kind != bruhs_models::SearchKind::Thread
                                || !thread_ids.contains(hit.document.id.as_str())
                        })
                        .take(PALETTE_RECORD_LIMIT)
                        .map(PaletteItem::Record)
                        .collect();
                    items.extend(records);
                    items.extend(self.matching_server_items(&query));
                }
                items
            }
            PaletteMode::Servers => self.matching_server_items(&query),
        }
    }

    pub(super) fn execute_palette_item(
        &mut self,
        item: PaletteItem,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match item {
            PaletteItem::Action(action) => self.execute_command_action(action.id, window, cx),
            PaletteItem::LinkedProject(p) => self.select_linked_project(&p, window, cx),
            PaletteItem::Project { path, name } => {
                self.open_palette_project(path, name, window, cx)
            }
            PaletteItem::LinkedThread { host, id, .. } => {
                self.activate_sidebar_view(
                    AppView::LinkedProjectThread { host, thread: id },
                    window,
                    cx,
                );
            }
            PaletteItem::Thread { id, .. } => {
                self.close_transient_surfaces();
                self.select_thread_by_id(&id, cx);
            }
            PaletteItem::Server { port, .. } => {
                spawn_detached(browser_open_command(&preview::local_server_url(port)));
                self.close_transient_surfaces();
                cx.notify();
            }
            PaletteItem::Record(hit) => {
                self.close_transient_surfaces();
                self.open_universal_search_hit(hit, window, cx);
            }
        }
    }

    pub(super) fn render_palette_mode_chip(&self) -> Option<AnyElement> {
        let (label, hint) = match self.palette_mode {
            PaletteMode::Commands => return None,
            PaletteMode::Servers => (
                preview::LOCAL_SERVERS_GROUP,
                if self.local_servers_loading {
                    preview::LOCAL_SERVERS_SCANNING_HINT
                } else {
                    preview::LOCAL_SERVERS_OPEN_HINT
                },
            ),
        };
        Some(
            div()
                .debug_selector(|| "desktop-command-mode".to_string())
                .px(px(
                    COMMAND_BAR_LIST_X_PADDING_PX + COMMAND_BAR_ACTION_X_PADDING_PX
                ))
                .pt(px(COMMAND_BAR_LIST_Y_PADDING_PX))
                .flex()
                .items_center()
                .gap_2()
                .font_family(
                    crate::theme::FontFace::Interface.with_default(COMMAND_BAR_BODY_FONT_FAMILY),
                )
                .text_size(px(COMMAND_BAR_GROUP_TEXT_SIZE_PX))
                .text_color(theme::rambutan_500())
                .child(
                    div()
                        .rounded(px(COMMAND_BAR_ACTION_RADIUS_PX))
                        .bg(theme::longan_700())
                        .px_2()
                        .py_0p5()
                        .text_color(theme::rambutan_200())
                        .child(label),
                )
                .child(bruhs_ui::kbd::shortcut_hint(hint))
                .into_any_element(),
        )
    }

    pub(super) fn render_command_action_list(&self, cx: &Context<'_, Self>) -> AnyElement {
        let items = self.filtered_palette_items(cx);
        if items.is_empty() {
            let label = match self.palette_mode {
                PaletteMode::Commands => "nothing found",
                PaletteMode::Servers if self.local_servers_loading => {
                    preview::LOCAL_SERVERS_SCANNING
                }
                PaletteMode::Servers => preview::LOCAL_SERVERS_NONE,
            };
            return div()
                .debug_selector(|| "desktop-command-empty".to_string())
                .px(px(COMMAND_BAR_EMPTY_X_PADDING_PX))
                .py(px(COMMAND_BAR_EMPTY_Y_PADDING_PX))
                .text_center()
                .font_family(
                    crate::theme::FontFace::Interface.with_default(COMMAND_BAR_LABEL_FONT_FAMILY),
                )
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(COMMAND_BAR_ACTION_TEXT_SIZE_PX))
                .font_family(theme::UI_SMALL_FONT_FAMILY)
                .text_color(theme::rambutan_500())
                .child(label)
                .into_any_element();
        }

        let selected_index =
            Self::clamp_command_selected_index(self.command_selected_index, items.len());
        let mut elements = Vec::new();
        let mut previous_group = None;
        for (index, item) in items.into_iter().enumerate() {
            let group = item.group();
            if previous_group != Some(group) {
                // The theme's `.palette-heading`: 12px over each group,
                // 4px over the first.
                elements.push(
                    self.command_group_label(group)
                        .pt(px(if previous_group.is_some() {
                            COMMAND_BAR_GROUP_TOP_PADDING_PX
                        } else {
                            COMMAND_BAR_GROUP_BOTTOM_PADDING_PX
                        }))
                        .into_any_element(),
                );
                previous_group = Some(group);
            }
            elements.push(self.render_palette_item(item, index, index == selected_index, cx));
        }

        div()
            .id("desktop-command-menu")
            .debug_selector(|| "desktop-command-menu".to_string())
            .role(Role::Menu)
            .aria_label("Commands")
            .px(px(COMMAND_BAR_LIST_X_PADDING_PX))
            .py(px(COMMAND_BAR_LIST_Y_PADDING_PX))
            .max_h(px(COMMAND_BAR_LIST_MAX_HEIGHT_PX))
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.command_scroll)
            .children(elements)
            .vertical_scrollbar(&self.command_scroll)
            .into_any_element()
    }

    pub(super) fn render_palette_item(
        &self,
        item: PaletteItem,
        index: usize,
        is_selected: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        if let PaletteItem::Action(action) = item {
            return self.render_command_action(action, index, is_selected, cx);
        }
        let selector = item.selector();
        let debug_selector = selector.clone();
        let label = item.label();
        let hint = item.hint();
        let item_for_click = item;
        div()
            .id(ElementId::Name(selector.into()))
            .debug_selector(move || debug_selector)
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .rounded(px(COMMAND_BAR_ACTION_RADIUS_PX))
            .px(px(COMMAND_BAR_ACTION_X_PADDING_PX))
            .py(px(COMMAND_BAR_ACTION_Y_PADDING_PX))
            .font_family(
                crate::theme::FontFace::Interface.with_default(COMMAND_BAR_LABEL_FONT_FAMILY),
            )
            .text_size(px(COMMAND_BAR_ACTION_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_200())
            .tab_index(0)
            .role(Role::MenuItem)
            .aria_label(label.clone())
            .aria_selected(is_selected)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            // Theme `.palette`: the arrow-key row is the choice and takes the
            // selection tint, kept under the pointer; other rows hover with
            // the plain fill.
            .when(is_selected, |el| {
                el.bg(theme::selection()).text_color(theme::rambutan_100())
            })
            .when(!is_selected, |el| {
                el.hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
            })
            .on_hover(cx.listener(move |this, hovered, _window, cx| {
                if *hovered && this.command_selected_index != index {
                    this.command_selected_index = index;
                    cx.notify();
                }
            }))
            .map(|el| {
                on_press_view(el, cx, move |this, window, cx| {
                    this.execute_palette_item(item_for_click.clone(), window, cx);
                })
            })
            .child(div().min_w_0().truncate().child(label))
            .child(
                div()
                    .min_w_0()
                    .max_w(relative(0.4))
                    .truncate()
                    .text_size(px(COMMAND_BAR_ACTION_TEXT_SIZE_PX))
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_color(theme::rambutan_500())
                    .child(hint),
            )
            .into_any_element()
    }

    pub(super) fn render_command_action(
        &self,
        action: &'static CommandAction,
        action_index: usize,
        is_selected: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let action_id = action.id;
        let label = if action_id == "open-project" {
            NEW_PROJECT_LABEL
        } else {
            action.label
        };
        div()
            .id(("desktop-command-action", element_key(action.id)))
            .debug_selector(move || format!("desktop-command-action-{action_id}"))
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .rounded(px(COMMAND_BAR_ACTION_RADIUS_PX))
            .px(px(COMMAND_BAR_ACTION_X_PADDING_PX))
            .py(px(COMMAND_BAR_ACTION_Y_PADDING_PX))
            .font_family(
                crate::theme::FontFace::Interface.with_default(COMMAND_BAR_LABEL_FONT_FAMILY),
            )
            .text_size(px(COMMAND_BAR_ACTION_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_200())
            .tab_index(0)
            .role(Role::MenuItem)
            .aria_label(label)
            .aria_selected(is_selected)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            // Theme `.palette`: the arrow-key row is the choice and takes the
            // selection tint, kept under the pointer; other rows hover with
            // the plain fill.
            .when(is_selected, |el| {
                el.bg(theme::selection()).text_color(theme::rambutan_100())
            })
            .when(!is_selected, |el| {
                el.hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
            })
            .on_hover(cx.listener(move |this, hovered, _window, cx| {
                if *hovered && this.command_selected_index != action_index {
                    this.command_selected_index = action_index;
                    cx.notify();
                }
            }))
            .map(|el| {
                on_press_view(el, cx, move |this, window, cx| {
                    this.execute_command_action(action_id, window, cx);
                })
            })
            .child(div().child(label))
            .child(
                div()
                    .text_size(px(COMMAND_BAR_ACTION_TEXT_SIZE_PX))
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_color(theme::rambutan_500())
                    .map(|el| {
                        if action.hint.starts_with(bruhs_ui::kbd::MODIFIERS) {
                            el.child(bruhs_ui::kbd::shortcut(action.hint))
                        } else {
                            el.child(action.hint)
                        }
                    }),
            )
            .into_any_element()
    }

    pub(super) fn render_command_bar(&self, window: &Window, cx: &Context<'_, Self>) -> AnyElement {
        bruhs_ui::dialog::dialog_backdrop("desktop-command-bar-overlay")
            .debug_selector(|| "desktop-command-bar-overlay".to_string())
            .on_click(cx.listener(|this, _ev, window, cx| this.dismiss_palette_surface(window, cx)))
            .child(
                bruhs_ui::dialog::dialog_panel(
                    "desktop-command-bar",
                    "Command palette",
                    Role::Dialog,
                    cx,
                )
                .debug_selector(|| "desktop-command-bar".to_string())
                .w(px(DESKTOP_DIALOG_LG_WIDTH_PX))
                .max_h(modal_ui::dialog_max_height(window))
                .track_focus(&self.modal_start_focus_handle)
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if key == "enter" && this.palette_back_focus.is_focused(window) {
                        return;
                    }
                    if event.keystroke.modifiers == Modifiers::default()
                        && (matches!(key, "escape" | "enter")
                            || Self::move_command_selected_index(0, 0, key).is_some())
                    {
                        let composing = this.command_input.update(cx, |input, cx| {
                            input.marked_text_range(window, cx).is_some()
                        });
                        if composing {
                            if key == "enter" {
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                            return;
                        }
                        if key == "enter" {
                            // Consume activation before a command changes focus;
                            // otherwise Enter can be delivered as text to its editor.
                            window.prevent_default();
                            cx.stop_propagation();
                            this.execute_first_command(window, cx);
                            return;
                        }
                        if key == "escape" {
                            this.dismiss_palette_surface(window, cx);
                        } else {
                            this.move_command_selection(key, cx);
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.trap_modal_tab_focus(event, window, cx);
                }))
                .on_click(cx.listener(|_this, _ev, _window, cx| {
                    cx.stop_propagation();
                }))
                .child(
                    div()
                        .debug_selector(|| "desktop-command-bar-input".to_string())
                        .flex_shrink_0()
                        .px(px(COMMAND_BAR_INPUT_X_PADDING_PX))
                        .py(px(COMMAND_BAR_INPUT_Y_PADDING_PX))
                        .border_b_1()
                        .border_color(theme::hairline())
                        .child({
                            let input = Input::new(&self.command_input)
                                .aria_label("Command search")
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .cleanable(false)
                                .font_family(
                                    crate::theme::FontFace::Interface
                                        .with_default(COMMAND_BAR_BODY_FONT_FAMILY),
                                )
                                .text_size(px(COMMAND_BAR_INPUT_TEXT_SIZE_PX))
                                // Web `px-4 py-3` belong to the wrapper:
                                // the field is only its line of text.
                                .p_0()
                                .line_height(px(COMMAND_BAR_INPUT_LINE_HEIGHT_PX));
                            // `Input::h` sizes only multi-line fields.
                            Styled::h(input, px(COMMAND_BAR_INPUT_LINE_HEIGHT_PX))
                        }),
                )
                .children(self.render_palette_mode_chip())
                .child(self.render_command_action_list(cx))
                .child(palette_footer(
                    palette_navigation_hints(),
                    if self.has_palette_back() {
                        self.palette_back_button("desktop-local-servers-back", cx)
                            .into_any_element()
                    } else {
                        palette_footer_hint("esc", "close").into_any_element()
                    },
                ))
                .child(self.render_modal_focus_sentinel()),
            )
            .into_any_element()
    }

    pub(super) fn command_group_label(&self, label: &'static str) -> Div {
        div()
            .px(px(COMMAND_BAR_GROUP_X_PADDING_PX))
            .pb(px(COMMAND_BAR_GROUP_BOTTOM_PADDING_PX))
            // Argon, as `.palette-heading`; its tracked cut at 12px.
            .font_family(crate::theme::FontFace::Small)
            .text_size(px(COMMAND_BAR_GROUP_TEXT_SIZE_PX))
            .line_height(relative(1.5))
            .font_weight(FontWeight::MEDIUM)
            // `.palette-heading` is `--role-text-tertiary`.
            .text_color(theme::rambutan_500())
            .child(label)
    }
}

impl Workspace {
    /// The command bar input: typing re-filters from the top; Enter runs the first match.
    pub(super) fn new_command_input(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Entity<InputState> {
        let command_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(COMMAND_BAR_INPUT_PLACEHOLDER));
        subscriptions.push(cx.subscribe_in(
            &command_input,
            window,
            |this: &mut Self, _input, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    this.command_selected_index = 0;
                    this.command_scroll.set_offset(Point::default());
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, .. }
                    if !*secondary && this.command_bar_visible() =>
                {
                    let composing = this.command_input.update(cx, |input, cx| {
                        input.marked_text_range(window, cx).is_some()
                    });
                    if !composing {
                        this.execute_first_command(window, cx);
                    }
                }
                _ => {}
            },
        ));
        command_input
    }
}
