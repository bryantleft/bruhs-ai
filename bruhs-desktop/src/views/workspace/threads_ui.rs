//! Chat threads: creating and restoring them, their chat events, selection, pin / settle, and sidebar order.

use super::*;
use crate::views::sidebar_order::SidebarOrder;
use bruhs_models::logic::sidebar::{drag_effect, place_id, ranks_for, DragEffect, FoldOpen};
use std::collections::HashMap;
pub(super) const THREAD_TITLE_GENERAL: &str = "New thread";

pub(super) fn thread_selection_after_delete(
    current_active_thread_id: Option<String>,
    deleted_thread_id: &str,
) -> Option<String> {
    if current_active_thread_id.as_deref() == Some(deleted_thread_id) {
        None
    } else {
        current_active_thread_id
    }
}

/// Index of the thread `delta` steps from `active` in `order`, wrapping at
/// both ends; with no active thread, ↓ starts at the top and ↑ at the bottom.
pub(super) fn step_thread_index(
    order: &[&str],
    active: Option<&str>,
    delta: isize,
) -> Option<usize> {
    if order.is_empty() {
        return None;
    }
    let len = order.len();
    let current = active.and_then(|id| order.iter().position(|t| *t == id));
    Some(match current {
        // `(i + delta).rem_euclid(len)` in unsigned arithmetic.
        Some(i) => {
            let step = delta.unsigned_abs() % len;
            if delta >= 0 {
                (i + step) % len
            } else {
                (i + len - step) % len
            }
        }
        None if delta >= 0 => 0,
        None => len - 1,
    })
}

/// Reference copied by ⌘⇧C. Nothing handles the scheme yet; it names the
/// thread unambiguously for notes and hand-offs.
pub(super) fn thread_link(thread_id: &str) -> String {
    format!("bruhs://thread/{thread_id}")
}

impl Workspace {
    pub(super) fn create_thread(
        project_name: String,
        project_path: String,
        model_id: String,
        permission_mode: PermissionMode,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> DesktopThread {
        Self::create_thread_with_title(
            project_name,
            project_path,
            model_id,
            permission_mode,
            THREAD_TITLE_GENERAL,
            window,
            cx,
        )
    }

    pub(super) fn create_thread_with_title(
        project_name: String,
        project_path: String,
        model_id: String,
        permission_mode: PermissionMode,
        thread_title: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> DesktopThread {
        let id = bruhs_models::Uuid::new_v4().to_string();
        let chat_id = id.clone();
        let project_scoped = !project_name.is_empty();
        let chat_project_path = project_path.clone();
        let chat_project_name = project_name.clone();
        let card_model_id = model_id.clone();
        let chat = cx.new(|cx| {
            let mut view = ChatView::new_with_model_and_project_path(
                model_id,
                chat_project_path.clone(),
                window,
                cx,
            );
            view.start_thread(chat_id, thread_title, cx);
            view.header_in_workspace_bar = true;
            view.permission_mode = permission_mode;
            view.set_project_context(chat_project_path, chat_project_name, project_scoped, cx);
            view
        });
        let _chat_observer = Self::observe_thread_chat(&chat, cx);
        let _chat_event_subscription = Self::subscribe_thread_chat_events(&chat, window, cx);

        DesktopThread {
            id,
            project_name,
            project_path,
            updated_at_ms: EpochMs::now(),
            pinned: false,
            settled: false,
            settled_at_ms: None,
            idle_settle_resumed_at: None,
            pin_rank: None,
            active_rank: None,
            snoozed_until_ms: None,
            branch: None,
            model_id: card_model_id,
            chat,
            _chat_observer,
            _chat_event_subscription,
        }
    }

    pub(super) fn create_thread_from_persisted(
        persisted: PersistedThread,
        current_model: &str,
        current_permission_mode: PermissionMode,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> DesktopThread {
        let id = persisted.id;
        let chat_id = id.clone();
        let title = persisted.title;
        let model_id = if persisted.model_id.trim().is_empty() {
            current_model.to_string()
        } else {
            persisted.model_id
        };
        let project_path = persisted
            .project_path
            .filter(|path| !path.is_empty())
            .unwrap_or_else(current_dir_string);
        let permission_mode =
            if persisted.project_permission_override && !persisted.project_name.is_empty() {
                persisted.permission_mode
            } else {
                restored_thread_permission_mode(current_permission_mode, persisted.permission_mode)
            };
        let (session_id, session_provider) =
            restored_owned_session(persisted.session_id, persisted.session_provider.as_deref());
        let messages = persisted
            .messages
            .into_iter()
            .map(PersistedMessage::into_message)
            .collect::<Vec<_>>();

        let card_model_id = model_id.clone();
        let chat = cx.new(|cx| {
            let mut view = ChatView::new_with_model_and_project_path(
                model_id,
                project_path.clone(),
                window,
                cx,
            );
            view.start_thread(chat_id, title, cx);
            view.header_in_workspace_bar = true;
            view.model_options = persisted.model_options;
            view.kiro_choices = persisted.kiro_choices;
            view.fresh_session = persisted.fresh_session;
            view.project_permission_override =
                persisted.project_permission_override && !persisted.project_name.is_empty();
            (view.session_id, view.session_provider) = (session_id, session_provider);
            view.import_context = persisted.import_context;
            view.import_key = persisted.import_key;
            view.fork = persisted.fork;
            view.goal = persisted.goal;
            view.worktree_path = persisted.worktree_path;
            view.project_settings_root = persisted.project_settings_root;
            view.effort = persisted.effort;
            view.run_locked = persisted.run_locked;
            view.draft_placement = persisted.draft_placement;
            view.role = persisted.role;
            view.instructions_stamp = persisted.instructions_stamp;
            view.set_project_context(
                project_path.clone(),
                persisted.project_name.clone(),
                !persisted.project_name.is_empty(),
                cx,
            );
            view.permission_mode = permission_mode;
            view.messages = messages;
            view.is_streaming = false;
            view.restore_prompt_queue(
                persisted
                    .prompt_queue
                    .into_iter()
                    .filter(|prompt| prompt.thread_id == id)
                    .collect(),
            );
            view.scroll_messages_to_bottom();
            view
        });
        let _chat_observer = Self::observe_thread_chat(&chat, cx);
        let _chat_event_subscription = Self::subscribe_thread_chat_events(&chat, window, cx);

        DesktopThread {
            id,
            project_name: persisted.project_name,
            project_path,
            // Records from before this field count as fresh so nothing jumps
            // into Settled on the first launch after the upgrade.
            updated_at_ms: if persisted.updated_at_ms > EpochMs::UNIX_EPOCH {
                persisted.updated_at_ms
            } else {
                EpochMs::now()
            },
            pinned: persisted.pinned,
            settled: persisted.settled,
            settled_at_ms: persisted.settled_at_ms,
            idle_settle_resumed_at: persisted.idle_settle_resumed_at,
            pin_rank: persisted.pin_rank,
            active_rank: persisted.active_rank,
            snoozed_until_ms: persisted.snoozed_until_ms,
            branch: persisted.branch,
            model_id: card_model_id,
            chat,
            _chat_observer,
            _chat_event_subscription,
        }
    }

    /// Redraw the sidebar when a chat changes (its streaming / approval
    /// dots), even for a chat that is not on screen. Saving is driven by the
    /// chat's typed events instead: a bare notify fires on every spinner
    /// frame and streaming delta, none of which changes what is saved.
    pub(super) fn observe_thread_chat(
        chat: &Entity<ChatView>,
        cx: &mut Context<'_, Self>,
    ) -> Subscription {
        cx.observe(chat, |_this, _chat, cx| cx.notify())
    }

    pub(super) fn subscribe_thread_chat_events(
        chat: &Entity<ChatView>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Subscription {
        cx.subscribe_in(
            chat,
            window,
            |this: &mut Self, chat, event: &ChatViewEvent, window, cx| match event {
                ChatViewEvent::OpenSettings => {
                    this.open_settings(&OpenSettings, window, cx);
                }
                ChatViewEvent::RunningTasksChanged => {
                    cx.notify();
                }
                ChatViewEvent::TitleRenamed => {
                    if let Some(id) = &chat.read(cx).thread_id {
                        this.title_requests.remove(id);
                    }
                    this.persist_and_notify(cx);
                }
                ChatViewEvent::ThreadOptionsChanged => this.persist_and_notify(cx),
                ChatViewEvent::QuestionFilesRemoved(files) => {
                    this.retire_question_files(files.iter())
                }
                ChatViewEvent::MessagesChanged => {
                    // A queued message another thread waits on may be gone.
                    this.settle_thread_waits(chat, cx);
                    this.persist_and_notify(cx);
                }
                ChatViewEvent::CheckpointInterruptedRun => {
                    if this.continue_threads(chat.read(cx).settings_project_path()) {
                        this.persist(cx);
                    }
                }
                ChatViewEvent::UsageLimitReached {
                    reset_ms,
                    generation,
                } => {
                    chat.update(cx, |view, cx| {
                        view.reported_limit = Some((*generation, *reset_ms));
                        cx.notify();
                    });
                    this.handle_quota_limit(chat, *reset_ms, *generation, cx);
                }
                ChatViewEvent::Notice(message) => {
                    let message = message.clone();
                    this.meetings_hub
                        .update(cx, |hub, cx| hub.show_notice(message, true, cx));
                }
                ChatViewEvent::RoleCommand(argument) => {
                    this.apply_role_command(chat, argument, cx);
                }
                ChatViewEvent::TurnStarted { model_id, branch } => {
                    if this.current_model != *model_id {
                        this.default_options = Default::default();
                        this.current_model.clone_from(model_id);
                    }
                    this.explicit_model = true;
                    this.register_project_message(chat, cx);
                    let view = chat.read(cx);
                    let fork_seed = view
                        .fork
                        .as_ref()
                        .is_some_and(|fork| view.thread_title == fork.placeholder());
                    if (view.thread_title == THREAD_TITLE_GENERAL || fork_seed)
                        && view
                            .messages
                            .iter()
                            .filter(|m| m.role == MessageRole::User)
                            .take(2)
                            .count()
                            == 1
                    {
                        if let Some(id) = view.thread_id.clone() {
                            this.generate_thread_title(&id, false, cx);
                        }
                    }
                    this.update_sleep_prevention(cx);
                    let chat_id = chat.entity_id();
                    if let Some(thread) = this
                        .threads
                        .iter_mut()
                        .find(|thread| thread.chat.entity_id() == chat_id)
                    {
                        this.foreign_runs.remove(&thread.id);
                        this.quota_timers.remove(&thread.id);
                        this.quota_recoveries.remove(&thread.id);
                        this.quota_dispatching.remove(&thread.id);
                        thread.model_id = model_id.clone();
                        thread.branch = branch.clone();
                        thread.updated_at_ms = EpochMs::now();
                        // A user turn ends a snooze and a manual settle.
                        // The saved active rank stays.
                        thread.settled = false;
                        thread.snoozed_until_ms = None;
                        let id = thread.id.clone();
                        this.unread_thread_ids.remove(&id);
                    }
                    let refresh = this
                        .active_thread()
                        .is_some_and(|thread| thread.chat.entity_id() == chat.entity_id());
                    if refresh {
                        this.refresh_branch_pull(cx);
                    }
                    this.persist_and_notify(cx);
                }
                ChatViewEvent::ThreadAttention(reason) => {
                    this.notify_thread(chat, reason, window, cx)
                }
                ChatViewEvent::TurnFinished => {
                    this.update_sleep_prevention(cx);
                    let reason =
                        chat.read(cx)
                            .messages
                            .last()
                            .and_then(|message| match message.state {
                                TurnState::Finished => Some("Thread completed"),
                                TurnState::Failed { .. } => Some("Thread failed"),
                                _ => None,
                            });
                    if let Some(reason) = reason {
                        this.notify_thread(chat, reason, window, cx);
                    }
                    let chat_id = chat.entity_id();
                    let active = this.active_thread_id.clone();
                    if let Some(thread) = this
                        .threads
                        .iter_mut()
                        .find(|thread| thread.chat.entity_id() == chat_id)
                    {
                        thread.updated_at_ms = EpochMs::now();
                        if active.as_deref() != Some(thread.id.as_str()) {
                            let id = thread.id.clone();
                            this.unread_thread_ids.insert(id);
                        }
                    }
                    if this.diff_panel_visible {
                        this.sync_diff_panel_project(cx);
                    }
                    let chat_is_active = this
                        .active_thread()
                        .is_some_and(|thread| thread.chat.entity_id() == chat.entity_id());
                    if chat_is_active {
                        this.refresh_pull_or_changes(
                            chat.read(cx).messages.len().checked_sub(1),
                            cx,
                        );
                    }
                    this.settle_thread_waits(chat, cx);
                    this.persist_and_notify(cx);
                }
                ChatViewEvent::SetPermissionMode(mode) => {
                    this.set_permission_mode(*mode, cx);
                }
                ChatViewEvent::TogglePanel => {
                    this.toggle_panel(&TogglePanel, window, cx);
                }
                ChatViewEvent::ToggleTerminal => {
                    this.toggle_terminal(&ToggleTerminal, window, cx);
                }
                ChatViewEvent::OpenDiff { message_index } => {
                    this.open_diff_for_turn(*message_index, cx);
                }
                ChatViewEvent::OpenProjectPicker => {
                    this.open_project_picker(&OpenProjectPicker, window, cx);
                }
                ChatViewEvent::OpenHeroProjectDropdown(bounds) => {
                    if this
                        .active_thread()
                        .is_some_and(|thread| thread.chat == *chat)
                    {
                        this.open_hero_project_dropdown(*bounds, window, cx);
                    }
                }
                ChatViewEvent::ClearProject => {
                    if this
                        .active_thread()
                        .is_some_and(|thread| thread.chat == *chat)
                    {
                        match this.apply_chat_project(Some(chat.entity_id()), None, window, cx) {
                            Ok(()) => chat.update(cx, |chat, cx| chat.focus_composer(window, cx)),
                            Err(error) => this.meetings_hub.update(cx, |hub, cx| {
                                hub.show_notice(error, true, cx);
                            }),
                        }
                    }
                }
                ChatViewEvent::OpenCliSetupTerminal(provider, sign_in) => {
                    this.open_cli_setup_terminal(*provider, *sign_in, window, cx);
                }
                ChatViewEvent::OpenAcpSetup => {
                    this.open_settings(&OpenSettings, window, cx);
                    this.set_settings_section(SettingsSection::Updates, cx);
                }
                ChatViewEvent::Handoff { brief } => {
                    this.open_handoff(chat, brief.clone(), window, cx);
                }
                ChatViewEvent::ForkFromReply { index } => {
                    this.fork_from_reply(chat, *index, window, cx)
                }
                ChatViewEvent::OpenForkSource => {
                    if let Some(id) = chat.read(cx).fork.as_ref().map(|fork| fork.parent.clone()) {
                        this.select_thread_by_id(&id, cx);
                    }
                }
                ChatViewEvent::ThreadRequest(request) => {
                    this.answer_thread_request(chat, request, window, cx);
                }
                ChatViewEvent::ToggleThreadDetails => this.toggle_thread_details(window, cx),
                ChatViewEvent::ToggleTasks => {
                    this.set_tasks_panel_visible(
                        tasks_panel_visibility_after_toggle(this.tasks_panel_visible),
                        cx,
                    );
                }
                ChatViewEvent::ModelOptionsChanged => this.persist_and_notify(cx),
                ChatViewEvent::SavePrompt(entry) => {
                    this.saved_prompts.insert(0, entry.clone());
                    this.sync_saved_prompts(cx);
                }
                ChatViewEvent::DeleteSavedPrompt(id) => {
                    this.saved_prompts.retain(|entry| entry.id != *id);
                    this.sync_saved_prompts(cx);
                }
                ChatViewEvent::ToggleFavoriteModel(id) => this.toggle_favorite_model(id, cx),
                ChatViewEvent::SelectModel(model_id) => {
                    this.set_current_model(model_id.clone(), cx);
                }
                ChatViewEvent::RunPrefs {
                    effort,
                    base_branch,
                    composer,
                } => {
                    this.claude_effort = effort.clone();
                    this.base_branch = base_branch.clone();
                    this.follow_up_steer = composer.follow_up_steer;
                    this.claude_autocompact = composer.autocompact.clone();
                    this.compact_idle = composer.compact_idle;
                    this.task_models = composer.task_models.clone();
                    this.stamp_run_prefs_on_threads(cx);
                    this.persist_and_notify(cx);
                }
                ChatViewEvent::NextThreadPlacement(choice) => {
                    let view = chat.read(cx);
                    let scope = if view.project_scoped {
                        view.settings_project_path()
                    } else {
                        ""
                    }
                    .to_owned();
                    this.set_default_placement(&scope, Some(*choice), cx);
                }
                ChatViewEvent::DraftPlacementChanged => this.persist_and_notify(cx),
                ChatViewEvent::RememberWorktree(previous) => {
                    this.previous_worktree = Some(previous.clone());
                    this.stamp_run_prefs_on_threads(cx);
                    this.persist_and_notify(cx);
                }
                ChatViewEvent::WorktreeReady => {
                    if let Some(id) = chat.read(cx).thread_id.clone() {
                        this.launch_thread_hooks(&id, false, cx);
                    }
                }
                ChatViewEvent::ThreadPlaced {
                    project_path,
                    branch,
                } => {
                    let chat_id = chat.entity_id();
                    if let Some(thread) = this
                        .threads
                        .iter_mut()
                        .find(|thread| thread.chat.entity_id() == chat_id)
                    {
                        thread.project_path = project_path.clone();
                        if branch.is_some() {
                            thread.branch = branch.clone();
                        }
                    }
                    let refresh = this
                        .active_thread()
                        .is_some_and(|thread| thread.chat.entity_id() == chat.entity_id());
                    if refresh {
                        this.refresh_branch_pull(cx);
                    }
                    this.persist_and_notify(cx);
                }
                ChatViewEvent::OpenWhiteboard { source } => {
                    let project = this
                        .whiteboard_request_project(chat, cx)
                        .unwrap_or_else(|| this.whiteboard_project(cx));
                    let thread_id = this
                        .threads
                        .iter()
                        .find(|t| t.chat.entity_id() == chat.entity_id())
                        .map(|t| t.id.clone());
                    let library = this.whiteboard_library(project, window, cx);
                    library.update(cx, |library, cx| {
                        library.open_mermaid(source, thread_id, cx)
                    });
                    this.whiteboard_panel = Some(library);
                    this.activate_sidebar_view(AppView::Whiteboards { board_id: None }, window, cx);
                }
                ChatViewEvent::OpenFile {
                    path,
                    label,
                    project,
                    source,
                } => {
                    this.open_attached_file(
                        path.clone(),
                        label.clone(),
                        project.clone(),
                        *source,
                        cx,
                    );
                }
                ChatViewEvent::RevertFiles { index } => {
                    this.revert_thread_files(chat.clone(), *index, cx);
                }
            },
        )
    }

    fn sync_saved_prompts(&mut self, cx: &mut Context<'_, Self>) {
        for thread in &self.threads {
            thread.chat.update(cx, |chat, cx| {
                chat.stash.clone_from(&self.saved_prompts);
                cx.notify();
            });
        }
        self.persist_and_notify(cx);
    }

    /// Copy the shared run prefs onto one chat so its composer can draw them.
    pub(super) fn stamp_chat_run_prefs(&self, chat: &Entity<ChatView>, cx: &mut Context<'_, Self>) {
        let view = chat.read(cx);
        let choice = view
            .project_scoped
            .then(|| self.project_defaults.get(view.settings_project_path()))
            .flatten()
            .and_then(|prefs| prefs.placement)
            .or(self.run_choice);
        let effort = self.claude_effort.clone();
        let previous = self.previous_worktree.clone();
        let base = self.base_branch.clone();
        let composer = ComposerPrefs {
            follow_up_steer: self.follow_up_steer,
            autocompact: self.claude_autocompact.clone(),
            compact_idle: self.compact_idle,
            task_models: self.task_models.clone(),
        };
        // The thread's role as it runs in its project today: a role edited
        // or deleted in Settings takes effect on the thread's next turn.
        let role = {
            let view = chat.read(cx);
            view.role
                .as_deref()
                .and_then(|id| self.roles.resolve(id, &view.project_name))
        };
        let provider_health = self.health_result.clone().unwrap_or_default();
        let ready_acp = self.ready_acp_alternatives();
        chat.update(cx, |chat, cx| {
            chat.favorite_models.clone_from(&self.favorite_models);
            chat.stash.clone_from(&self.saved_prompts);
            chat.provider_health = provider_health;
            chat.ready_acp_alternatives = ready_acp;
            chat.role_profile = role;
            chat.dictation_prefs.clone_from(&self.dictation_prefs);
            chat.text_generation_model =
                self.effective_text_model(Some(chat.settings_project_path()), &chat.model_id);
            chat.worktree_prefs = self.worktree_prefs;
            chat.setup_actions = if chat.project_scoped {
                self.setup_steps(chat.settings_project_path())
            } else {
                Vec::new()
            };
            chat.branch_naming = self.effective_branch_naming(chat.settings_project_path());
            chat.effort_label = self.appearance.effort_label;
            if chat.project_scoped {
                if let Some(prefs) = self.project_defaults.get(chat.settings_project_path()) {
                    if let Some(mode) = prefs.submodules {
                        chat.worktree_prefs.submodules = mode;
                    }
                    if let Some(remote) = prefs.start_from_remote {
                        chat.worktree_prefs.start_from_remote = remote;
                    }
                }
            }
            chat.wait_on_quota = self.should_wait_on_quota(chat.settings_project_path());
            chat.set_response_stream(
                self.project_defaults
                    .get(chat.settings_project_path())
                    .and_then(|p| p.response_stream)
                    .unwrap_or(self.response_stream),
            );
            chat.set_chat_width(self.chat_width);
            chat.set_render_math(self.appearance.render_math);
            if chat.input_state.read(cx).markdown_enabled() != self.composer_rich_text {
                chat.input_state.update(cx, |field, cx| {
                    field.set_markdown_enabled(self.composer_rich_text, cx)
                });
            }
            chat.send_shortcut = self.send_shortcut;
            chat.tool_visibility = self.tool_visibility;
            if chat.slash_skills != self.slash_skills {
                chat.slash_skills = self.slash_skills;
                chat.refresh_mention_hints(cx);
            }
            chat.set_announcements(self.screen_reader.announcements);
            let choice = chat.resolve_draft_placement(choice, cx);
            chat.apply_run_prefs(choice, effort, previous, base, composer, cx);
        });
    }

    pub(super) fn stamp_run_prefs_on_threads(&self, cx: &mut Context<'_, Self>) {
        let chats: Vec<_> = self
            .threads
            .iter()
            .map(|thread| thread.chat.clone())
            .collect();
        for chat in chats {
            self.stamp_chat_run_prefs(&chat, cx);
        }
    }

    pub(super) fn sync_thread_catalog(&self, cx: &mut App) {
        let Some(catalog) = cx.try_global::<crate::app_state::ThreadCatalog>() else {
            let threads = self
                .threads
                .iter()
                .map(|thread| (thread.id.clone(), thread.chat.read(cx).thread_title.clone()))
                .collect();
            cx.set_global(crate::app_state::ThreadCatalog { threads });
            return;
        };
        let unchanged_prefix = self
            .threads
            .iter()
            .zip(&catalog.threads)
            .take_while(|(thread, (id, title))| {
                id == &thread.id && title == &thread.chat.read(cx).thread_title
            })
            .count();
        if unchanged_prefix == self.threads.len() && catalog.threads.len() == self.threads.len() {
            return;
        }
        cx.update_global::<crate::app_state::ThreadCatalog, _>(|catalog, cx| {
            catalog.threads.truncate(self.threads.len());
            for (index, thread) in self.threads.iter().enumerate().skip(unchanged_prefix) {
                let title = &thread.chat.read(cx).thread_title;
                if let Some((saved_id, saved_title)) = catalog.threads.get_mut(index) {
                    if saved_id != &thread.id {
                        saved_id.clone_from(&thread.id);
                    }
                    if saved_title != title {
                        saved_title.clone_from(title);
                    }
                } else {
                    catalog.threads.push((thread.id.clone(), title.clone()));
                }
            }
        });
    }

    pub(super) fn active_thread(&self) -> Option<&DesktopThread> {
        let active_id = self.active_thread_id.as_deref()?;
        self.threads
            .iter()
            .find(|thread| thread.id.as_str() == active_id)
    }

    pub(super) fn new_thread_in_project(
        &mut self,
        project_name: String,
        project_path: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let thread = self.build_project_thread(project_name, project_path, window, cx);
        self.active_thread_id = Some(thread.id.clone());
        self.threads.push(thread);
        self.active_view = AppView::Chat;
        self.close_transient_surfaces();
        self.persist_and_notify(cx);
    }

    pub(super) fn build_project_thread(
        &self,
        project_name: String,
        project_path: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> DesktopThread {
        let scoped_access = self
            .project_defaults
            .get(&project_path)
            .is_some_and(|p| p.permissions.is_some());
        let (model, permissions) = self.new_thread_defaults(&project_path);
        let thread = Self::create_thread_with_title(
            project_name,
            project_path,
            model,
            permissions,
            THREAD_TITLE_GENERAL,
            window,
            cx,
        );
        self.seed_model_options(&thread, cx);
        self.stamp_chat_run_prefs(&thread.chat, cx);
        thread.chat.update(cx, |chat, cx| {
            chat.project_permission_override = scoped_access;
            chat.tasks_panel_visible = self.tasks_panel_visible;
            chat.diff_panel_visible = self.diff_panel_visible;
            cx.notify();
        });
        thread
    }

    /// A `/handoff` finished in `source`: open a fresh thread in the same
    /// project with `brief` as its draft (web: `handoff_place`).
    pub(super) fn open_handoff(
        &mut self,
        source: &Entity<ChatView>,
        brief: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        // Never pull the user away from the thread they moved to; the brief
        // stays as the source thread's last reply.
        let active = self.active_thread().map(|thread| thread.chat.entity_id());
        if active != Some(source.entity_id()) {
            source.update(cx, |_, cx| {
                cx.emit(ChatViewEvent::Notice(
                    "The handoff brief is the last reply in its thread; copy it into a new thread."
                        .to_string(),
                ));
            });
            return;
        }
        let parent = self.active_thread_id.clone();
        let project = self
            .threads
            .iter()
            .find(|thread| thread.chat.entity_id() == source.entity_id())
            .map(|thread| (thread.project_name.clone(), thread.project_path.clone()));
        match project.filter(|(name, _)| !name.is_empty()) {
            Some((name, path)) => self.new_thread_in_project(name, path, window, cx),
            None => self.new_general_thread(window, cx),
        }
        if let (Some(parent), Some(child)) = (parent, self.active_thread_id.clone()) {
            self.thread_origins
                .insert(child, thread_details::Origin::Handoff(parent));
            self.persist_and_notify(cx);
        }
        if let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) {
            chat.update(cx, |chat, cx| {
                chat.seed_composer(brief);
                cx.emit(ChatViewEvent::Notice(
                    "Handoff ready: review the brief, then send.".to_string(),
                ));
                cx.notify();
            });
        }
    }

    /// Web "Chat with this meeting": the server binds a thread to the meeting;
    /// the desktop opens a fresh local thread named after it.
    pub(super) fn open_meeting_chat_thread(
        &mut self,
        meeting_title: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.new_general_thread(window, cx);
        if let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) {
            chat.update(cx, |chat, cx| {
                chat.thread_title = meeting_title;
                cx.notify();
            });
            self.persist_and_notify(cx);
        }
    }

    /// Thread ids in sidebar order for the current tab. Closed shelves are skipped.
    pub(super) fn sidebar_thread_ids(&self, cx: &App) -> Vec<String> {
        let shelves = self.sidebar_shelves(cx);
        if !self.sidebar_query(cx).trim().is_empty() {
            return shelves
                .active
                .iter()
                .map(|thread| thread.id.clone())
                .collect();
        }
        fn ids_of<'a>(threads: &[&'a DesktopThread]) -> Vec<&'a str> {
            threads.iter().map(|thread| thread.id.as_str()).collect()
        }
        let order = SidebarOrder {
            pinned: ids_of(&shelves.pinned),
            active: ids_of(&shelves.active),
            working: ids_of(&shelves.working),
            snoozed: ids_of(&shelves.snoozed),
            settled: ids_of(&shelves.settled),
        };
        order
            .flattened(FoldOpen {
                working: self.sidebar_working_open,
                snoozed: self.sidebar_snoozed_open,
                settled: self.sidebar_settled_open,
            })
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    pub(super) fn step_thread(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        let ids = self.sidebar_thread_ids(cx);
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        if let Some(index) = step_thread_index(&refs, self.active_thread_id.as_deref(), delta) {
            let id = ids[index].clone();
            self.select_thread_by_id(&id, cx);
        }
    }

    pub(super) fn jump_thread(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let ids = self.sidebar_thread_ids(cx);
        if let Some(id) = ids.get(index).cloned() {
            self.select_thread_by_id(&id, cx);
        }
    }

    pub(super) fn prev_thread(
        &mut self,
        _: &PrevThread,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.step_thread(-1, cx);
    }

    pub(super) fn next_thread(
        &mut self,
        _: &NextThread,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.step_thread(1, cx);
    }

    pub(super) fn jump_thread_action(
        &mut self,
        action: &JumpThread,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.jump_thread(action.0, cx);
    }

    /// ⌘N / ⌘⇧O / ⌘⇧N: a new thread in the project you
    /// are in; from a general chat, a general chat.
    pub(super) fn new_thread(
        &mut self,
        _: &NewThread,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self
            .active_thread()
            .is_some_and(|thread| thread.chat.read(cx).scratch_folder().is_some())
        {
            self.new_scratch_thread(window, cx);
            return;
        }
        let current = self
            .active_thread()
            .filter(|thread| !thread.project_name.is_empty())
            .map(|thread| (thread.project_name.clone(), thread.project_path.clone()));
        match current {
            Some((name, path)) => self.new_thread_in_project(name, path, window, cx),
            None => self.new_general_thread(window, cx),
        }
    }

    /// The sidebar's "New chat": a general (project-less) thread.
    pub(super) fn new_general_thread(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.new_projectless_thread(false, window, cx);
    }

    pub(super) fn new_scratch_thread(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.new_projectless_thread(true, window, cx);
    }

    fn new_projectless_thread(
        &mut self,
        scratch: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let mut thread = Self::create_thread(
            String::new(),
            path_to_string(&project_picker_start_path()),
            self.available_new_thread_model("", &self.current_model),
            self.permission_mode,
            window,
            cx,
        );
        if scratch {
            let path = match bruhs_core::worktrees::scratch::create(&thread.id) {
                Ok(dir) => path_to_string(&dir),
                Err(error) => {
                    let message = format!("Could not create the scratch folder. {error}");
                    if self.project_picker_visible() {
                        self.project_picker_error = Some(message);
                    } else {
                        self.meetings_hub
                            .update(cx, |hub, cx| hub.show_notice(message, true, cx));
                    }
                    cx.notify();
                    return;
                }
            };
            thread.project_path = path.clone();
            thread.chat.update(cx, |chat, cx| {
                chat.set_project_context(path.clone(), String::new(), false, cx);
                chat.worktree_path = Some(path);
                chat.run_locked = true;
            });
        }
        self.seed_model_options(&thread, cx);
        self.stamp_chat_run_prefs(&thread.chat, cx);
        thread.chat.update(cx, |chat, cx| {
            chat.tasks_panel_visible = self.tasks_panel_visible;
            chat.diff_panel_visible = self.diff_panel_visible;
            cx.notify();
        });
        self.active_thread_id = Some(thread.id.clone());
        self.threads.push(thread);
        self.active_view = AppView::Chat;
        self.close_transient_surfaces();
        self.persist_and_notify(cx);
    }

    pub(super) fn select_thread_by_id(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        self.thread_menu_id = None;
        self.open_shelf_for_thread(id, cx);
        if let Some(thread) = self.threads.iter().find(|thread| thread.id == id) {
            self.active_thread_id = Some(id.to_string());
            self.active_view = AppView::Chat;
            self.compact_sidebar_open = false;
            self.unread_thread_ids.remove(id);
            thread.chat.update(cx, |chat, cx| {
                chat.tasks_panel_visible = self.tasks_panel_visible;
                chat.diff_panel_visible = self.diff_panel_visible;
                cx.notify();
            });
            if self.diff_panel_visible {
                self.sync_diff_panel_project(cx);
            }
            if self.files_panel_visible {
                self.load_files(cx);
            }
            self.refresh_branch_pull(cx);
            self.close_transient_surfaces();
            self.persist_and_notify(cx);
        }
    }

    pub(super) fn request_thread_delete(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(thread) = self.threads.iter().find(|t| t.id == id) else {
            return;
        };
        let title = thread.chat.read(cx).thread_title.clone();
        if let Some(tasks) = self.desktop_task_links.get(id) {
            if let Ok(thread_id) = bruhs_models::ids::ThreadId::try_from(id) {
                self.task_thread_deletion(
                    &crate::views::reactive_automations::TaskThreadDeletion::Requested {
                        thread_id,
                        title,
                        tasks: tasks.clone(),
                    },
                    window,
                    cx,
                );
                return;
            }
        }
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            &bruhs_models::logic::sidebar::thread_delete_question(&title),
            Some(bruhs_models::logic::sidebar::THREAD_DELETE_DETAIL),
            &[
                gpui::PromptButton::Cancel("Cancel".into()),
                gpui::PromptButton::Other("Delete".into()),
            ],
            cx,
        );
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(1) {
                let _ = this.update(cx, |this, cx| this.delete_thread_by_id(&id, cx));
            }
        })
        .detach();
    }

    pub(super) fn delete_thread_by_id(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        let checkout = self
            .threads
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| self.deleted_checkout(t, cx));
        self.forget_thread(id, cx);
        self.persist_and_notify(cx);
        if let Some(checkout) = checkout {
            self.cleanup_deleted_checkout(checkout, cx);
        }
    }

    pub(super) fn forget_thread(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        if let Some(chat) = self
            .threads
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.chat.clone())
        {
            self.retire_question_files(chat.read(cx).messages.iter().flat_map(|m| &m.files));
        }
        self.title_requests.remove(id);
        self.end_thread_waits_on(id, cx);
        self.cancel_quota_recovery(id);
        self.threads.retain(|thread| thread.id != id);
        self.desktop_task_links.remove(id);
        self.desktop_task_cursors
            .retain(|key, _| key.rsplit_once('/').is_none_or(|(_, thread)| thread != id));
        self.details.hidden_inline.remove(id);
        self.thread_origins
            .retain(|child, origin| child != id && origin.parent() != id);
        self.known_thread_pulls.remove(id);
        self.pull_check_times.remove(id);
        self.update_sleep_prevention(cx);
        self.unread_thread_ids.remove(id);
        self.active_thread_id = thread_selection_after_delete(self.active_thread_id.clone(), id);
    }

    /// Flip `pinned` on thread `id`; returns the new state. Unpinning can be undone.
    pub(super) fn toggle_pinned_by_id(
        &mut self,
        id: &str,
        cx: &mut Context<'_, Self>,
    ) -> Option<bool> {
        let previous = self.shelf_snapshot(id)?;
        let restoring = self.thread_section(id, cx) == Some(SidebarSection::Settled);
        let thread = self.threads.iter_mut().find(|thread| thread.id == id)?;
        if restoring && !thread.pinned {
            set_thread_settled(thread, false);
        }
        set_thread_pinned(thread, !thread.pinned);
        let pinned = thread.pinned;
        if !pinned {
            self.push_sidebar_undo("Thread unpinned", SidebarUndoRestore::Shelf(previous), cx);
        }
        self.persist_and_notify(cx);
        Some(pinned)
    }

    pub(super) fn sidebar_drag_effect(
        &self,
        id: &str,
        section: SidebarSection,
        index: usize,
        cx: &App,
    ) -> DragEffect {
        if self.labs_sidebar.enabled || !self.sidebar_query(cx).trim().is_empty() {
            return DragEffect::None;
        }
        let Some(thread) = self.threads.iter().find(|thread| thread.id == id) else {
            return DragEffect::None;
        };
        if section == SidebarSection::Settled && thread.chat.read(cx).is_working() {
            return DragEffect::None;
        }
        drag_effect(
            self.section_for_thread(thread, cx),
            section,
            index,
            self.sidebar_working_section,
        )
    }

    pub(super) fn commit_sidebar_drag(
        &mut self,
        id: &str,
        section: SidebarSection,
        index: usize,
        cx: &mut Context<'_, Self>,
    ) {
        let effect = self.sidebar_drag_effect(id, section, index, cx);
        let (pinned, index) = match effect {
            DragEffect::None => return,
            DragEffect::Settle => {
                self.sidebar_viewport
                    .borrow_mut()
                    .retain_arrangement_scroll();
                self.toggle_settled_by_id(id, cx);
                return;
            }
            DragEffect::PinAt(index) | DragEffect::ReorderPinned(index) => (true, index),
            DragEffect::UnpinAt(index)
            | DragEffect::UnsettleAt(index)
            | DragEffect::WakeAt(index)
            | DragEffect::ReorderActive(index) => (false, index),
        };
        let shelves = self.sidebar_shelves(cx);
        let destination = if pinned {
            shelves.pinned
        } else {
            shelves.active
        };
        let previous_order: Vec<_> = destination
            .iter()
            .map(|thread| thread.id.as_str())
            .collect();
        let order = place_id(&previous_order, id, index);
        if order.iter().map(String::as_str).eq(previous_order) {
            return;
        }
        self.sidebar_viewport
            .borrow_mut()
            .retain_arrangement_scroll();
        let undo = if matches!(effect, DragEffect::UnpinAt(_)) {
            self.shelf_snapshot(id)
        } else {
            None
        };
        let restoring = matches!(
            self.thread_section(id, cx),
            Some(SidebarSection::Settled | SidebarSection::Snoozed)
        );
        let ranks: HashMap<_, _> = ranks_for(&order).into_iter().collect();
        for thread in &mut self.threads {
            let Some(rank) = ranks.get(&thread.id).copied() else {
                continue;
            };
            if thread.id == id {
                match effect {
                    DragEffect::PinAt(_) => {
                        if restoring {
                            set_thread_settled(thread, false);
                        }
                        set_thread_pinned(thread, true);
                    }
                    DragEffect::UnpinAt(_) => set_thread_pinned(thread, false),
                    DragEffect::WakeAt(_) | DragEffect::UnsettleAt(_) => {
                        thread.snoozed_until_ms = None;
                        set_thread_settled(thread, false);
                    }
                    _ => {}
                }
            }
            if pinned {
                thread.pin_rank = Some(rank);
            } else {
                thread.active_rank = Some(rank);
            }
        }
        if matches!(effect, DragEffect::WakeAt(_) | DragEffect::PinAt(_)) {
            self.cancel_quota_recovery(id);
        }
        if let Some(previous) = undo {
            self.push_sidebar_undo("Thread unpinned", SidebarUndoRestore::Shelf(previous), cx);
        }
        self.persist_and_notify(cx);
    }

    /// Flip the manual `settled` flag on thread `id`; settling also marks it
    /// read. Returns the new state. Settling can be undone.
    pub(super) fn toggle_settled_by_id(
        &mut self,
        id: &str,
        cx: &mut Context<'_, Self>,
    ) -> Option<bool> {
        let previous = self.shelf_snapshot(id)?;
        let was_settled = self.thread_section(id, cx) == Some(SidebarSection::Settled);
        let thread = self.threads.iter_mut().find(|thread| thread.id == id)?;
        set_thread_settled(thread, !was_settled);
        let settled = thread.settled;
        if settled {
            self.cancel_quota_recovery(id);
            self.unread_thread_ids.remove(id);
            self.push_sidebar_undo("Thread settled", SidebarUndoRestore::Shelf(previous), cx);
            self.launch_thread_hooks(id, true, cx);
        }
        self.persist_and_notify(cx);
        Some(settled)
    }

    pub(super) fn snooze_thread_by_id(
        &mut self,
        id: &str,
        until_ms: i64,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(previous) = self.shelf_snapshot(id) else {
            return;
        };
        self.cancel_quota_recovery(id);
        if let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == id) {
            thread.snoozed_until_ms = Some(until_ms);
        }
        self.thread_menu_id = None;
        self.push_sidebar_undo("Thread snoozed", SidebarUndoRestore::Shelf(previous), cx);
        self.persist_and_notify(cx);
    }

    pub(super) fn wake_thread_by_id(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        self.cancel_quota_recovery(id);
        if let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == id) {
            thread.snoozed_until_ms = None;
            set_thread_settled(thread, false);
        }
        self.thread_menu_id = None;
        self.persist_and_notify(cx);
    }

    /// Regenerate a title from the completed conversation using the saved title preferences.
    pub(super) fn regenerate_title_by_id(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        if self.title_requests.contains_key(id) {
            return;
        }
        self.generate_thread_title(id, true, cx);
        self.thread_menu_id = None;
        self.persist_and_notify(cx);
    }

    /// Workbench Verification's "Use draft", as on the web: the dictation
    /// goes after the active thread's composer text, and Chat opens.
    pub(super) fn receive_dictation_draft(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) else {
            return;
        };
        chat.update(cx, |chat, cx| {
            let current = chat.input_state.read(cx).value().to_string();
            let draft =
                bruhs_models::logic::workbench_draft::append_dictation_draft(&current, text);
            chat.set_composer_draft(draft, window, cx);
        });
        self.active_view = AppView::Chat;
        self.close_transient_surfaces();
        self.persist_and_notify(cx);
    }

    pub(super) fn discard_active_draft(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(id) = self.active_thread_id.clone() else {
            return;
        };
        let Some(thread) = self.threads.iter().find(|thread| thread.id == id) else {
            return;
        };
        let chat = thread.chat.clone();
        let text = chat.read(cx).input_state.read(cx).value().to_string();
        if text.is_empty() {
            return;
        }
        chat.update(cx, |chat, cx| {
            chat.set_composer_draft(String::new(), window, cx)
        });
        self.thread_menu_id = None;
        self.push_sidebar_undo(
            "Draft discarded",
            SidebarUndoRestore::Draft {
                thread_id: id,
                text,
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn undo_sidebar(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(entry) = self.sidebar_undo.take() else {
            return;
        };
        match entry.restore {
            SidebarUndoRestore::Draft { thread_id, text } => {
                if let Some(thread) = self.threads.iter().find(|thread| thread.id == thread_id) {
                    let chat = thread.chat.clone();
                    chat.update(cx, |chat, cx| chat.set_composer_draft(text, window, cx));
                }
            }
            SidebarUndoRestore::Shelf(previous) => {
                if let Some(thread) = self
                    .threads
                    .iter_mut()
                    .find(|thread| thread.id == previous.id)
                {
                    thread.pinned = previous.pinned;
                    thread.settled = previous.settled;
                    thread.settled_at_ms = previous.settled_at_ms;
                    thread.idle_settle_resumed_at = previous.idle_settle_resumed_at;
                    thread.pin_rank = previous.pin_rank;
                    thread.active_rank = previous.active_rank;
                    thread.snoozed_until_ms = previous.snoozed_until_ms;
                }
                self.persist_and_notify(cx);
                return;
            }
        }
        cx.notify();
    }

    pub(super) fn toggle_pin_active(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.active_thread_id.clone() {
            self.toggle_pinned_by_id(&id, cx);
        }
    }

    pub(super) fn toggle_settle_active(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.active_thread_id.clone() {
            self.toggle_settled_by_id(&id, cx);
        }
    }

    /// ⌘⇧C: a `bruhs://thread/<id>` reference on the clipboard.
    pub(super) fn copy_active_thread_link(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.active_thread_id.as_deref() {
            cx.write_to_clipboard(ClipboardItem::new_string(thread_link(id)));
        }
    }

    /// Copy the pull request the right panel is showing. Unbound until the
    /// user picks a key. `link` copies the http(s) URL; otherwise `#N`.
    pub(super) fn copy_open_pull(&mut self, link: bool, cx: &mut Context<'_, Self>) {
        let shown = self
            .pull_panel_visible
            .then(|| self.displayed_pull().cloned())
            .flatten();
        let result = match shown.as_ref() {
            Some(pull) => bruhs_models::logic::branch_pull::pull_copy_text(
                true,
                Some(pull.number),
                Some(pull.url.as_str()),
                link,
            ),
            None => bruhs_models::logic::branch_pull::pull_copy_text(false, None, None, link),
        };
        match result {
            Ok(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Err(message) => {
                let message = message.to_string();
                self.meetings_hub
                    .update(cx, |hub, cx| hub.show_notice(message, true, cx));
            }
        }
    }

    pub(super) fn copy_pull_link(
        &mut self,
        _: &CopyPullLink,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.copy_open_pull(true, cx);
    }

    pub(super) fn copy_pull_number(
        &mut self,
        _: &CopyPullNumber,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.copy_open_pull(false, cx);
    }

    /// Restore the worktree checkpoint for the user message at `index`, then
    /// rewind the conversation. A checkout thread only rewinds the conversation.
    pub(super) fn revert_thread_files(
        &mut self,
        chat: Entity<ChatView>,
        index: usize,
        cx: &mut Context<'_, Self>,
    ) {
        let chat_id = chat.entity_id();
        let (worktree, checkpoint, streaming) = {
            let view = chat.read(cx);
            let checkpoint = view
                .messages
                .get(index)
                .and_then(|message| message.checkpoint.clone());
            (view.worktree_path.clone(), checkpoint, view.is_streaming)
        };
        if streaming {
            return;
        }
        let Some(worktree) = worktree.filter(|path| !path.trim().is_empty()) else {
            chat.update(cx, |view, cx| {
                view.confirm_rewind(index, cx);
            });
            return;
        };
        let others: Vec<String> = self
            .threads
            .iter()
            .filter(|thread| thread.chat.entity_id() != chat_id)
            .filter_map(|thread| thread.chat.read(cx).worktree_path.clone())
            .collect();
        if let Some(reason) = bruhs_models::logic::rewind::file_revert_block(
            &worktree,
            checkpoint.as_deref(),
            others.iter().map(String::as_str),
        ) {
            let reason = reason.to_string();
            self.meetings_hub
                .update(cx, |hub, cx| hub.show_notice(reason, true, cx));
            return;
        }
        let Some(tree) = checkpoint.filter(|tree| !tree.is_empty()) else {
            return;
        };
        let dir = match bruhs_core::git::ensure_bruhs_worktree(Path::new(&worktree)) {
            Ok(dir) => dir,
            Err(error) => {
                let message = error.to_string();
                self.meetings_hub
                    .update(cx, |hub, cx| hub.show_notice(message, true, cx));
                return;
            }
        };
        let restore = crate::app_state::spawn_tokio(cx, async move {
            bruhs_core::git::restore_worktree(&dir, &tree).await
        });
        cx.spawn(async move |this, cx| {
            let result = restore.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => {
                    let still_running = chat.update(cx, |view, cx| {
                        if view.is_streaming {
                            return true;
                        }
                        view.confirm_rewind(index, cx);
                        false
                    });
                    if still_running {
                        this.meetings_hub.update(cx, |hub, cx| {
                            hub.show_notice("The turn is still running.", true, cx);
                        });
                    }
                }
                Err(error) => {
                    this.meetings_hub.update(cx, |hub, cx| {
                        hub.show_notice(error.to_string(), true, cx);
                    });
                }
            });
        })
        .detach();
    }

    pub(super) fn pin_thread(
        &mut self,
        _: &PinThread,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.toggle_pin_active(cx);
    }

    pub(super) fn settle_thread(
        &mut self,
        _: &SettleThread,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.toggle_settle_active(cx);
    }

    pub(super) fn copy_thread_link(
        &mut self,
        _: &CopyThreadLink,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.copy_active_thread_link(cx);
    }

    pub(super) fn toggle_shelf(&mut self, section: SidebarSection, cx: &mut Context<'_, Self>) {
        match section {
            SidebarSection::Working => self.sidebar_working_open = !self.sidebar_working_open,
            SidebarSection::Snoozed => self.sidebar_snoozed_open = !self.sidebar_snoozed_open,
            SidebarSection::Settled => self.sidebar_settled_open = !self.sidebar_settled_open,
            SidebarSection::Pinned | SidebarSection::Active => return,
        }
        self.persist_and_notify(cx);
    }

    /// Shelves for the current search (titles and project names). A search
    /// is one list.
    pub(super) fn sidebar_shelves(&self, cx: &App) -> SidebarShelves<'_> {
        let query = self.sidebar_query(cx);
        let searching = !query.trim().is_empty();
        let scope = self.scoped_sidebar_groups();
        self.sidebar_buckets(
            |thread| {
                let path = thread.chat.read(cx).settings_project_path();
                (scope.is_empty()
                    || (!path.is_empty()
                        && scope
                            .iter()
                            .any(|group| group.key == self.project_group_key(path))))
                    && sidebar_ui::thread_matches(
                        self.project_list
                            .title(path)
                            .unwrap_or(&thread.project_name),
                        &thread.chat.read(cx).thread_title,
                        &query,
                    )
            },
            searching,
            cx,
        )
    }

    /// Sidebar buckets for the threads matching `filter`.
    pub(super) fn sidebar_buckets<'a>(
        &'a self,
        filter: impl Fn(&DesktopThread) -> bool,
        searching: bool,
        cx: &App,
    ) -> SidebarShelves<'a> {
        let candidates: Vec<&DesktopThread> = self
            .threads
            .iter()
            .filter(|thread| filter(thread))
            .collect();
        if searching {
            let mut active = candidates;
            active.sort_by_key(|thread| std::cmp::Reverse(thread.updated_at_ms));
            return SidebarShelves {
                pinned: Vec::new(),
                active,
                working: Vec::new(),
                snoozed: Vec::new(),
                settled: Vec::new(),
            };
        }
        let metas: Vec<ThreadMeta<'_>> = candidates
            .iter()
            .map(|thread| ThreadMeta {
                id: thread.id.as_str(),
                updated_at_ms: thread.updated_at_ms,
                idle_settle_after_ms: self.thread_settle_delay(thread, cx),
                pinned: thread.pinned,
                settled: thread.settled,
                pin_rank: thread.pin_rank,
                active_rank: thread.active_rank,
                snoozed_until_ms: thread.snoozed_until_ms,
            })
            .collect();
        let by_id = candidates
            .iter()
            .map(|thread| (thread.id.as_str(), *thread))
            .collect::<std::collections::HashMap<_, _>>();
        let working = |id: &str| {
            by_id
                .get(id)
                .is_some_and(|thread| thread.chat.read(cx).is_working())
        };
        let needs_you = |id: &str| {
            by_id.get(id).is_some_and(|thread| {
                let chat = thread.chat.read(cx);
                chat.is_streaming && chat.has_pending_permission()
            })
        };
        let unread = |id: &str| self.unread_thread_ids.contains(id);
        let order = sidebar_order(
            &metas,
            EpochMs::now(),
            self.active_thread_id.as_deref(),
            &working,
            &needs_you,
            &unread,
            self.sidebar_working_section && !self.labs_sidebar.enabled,
        );
        let lookup = |ids: &[&str]| ids.iter().filter_map(|id| by_id.get(id).copied()).collect();
        SidebarShelves {
            pinned: lookup(&order.pinned),
            active: lookup(&order.active),
            working: lookup(&order.working),
            snoozed: lookup(&order.snoozed),
            settled: lookup(&order.settled),
        }
    }

    fn open_shelf_for_thread(&mut self, id: &str, cx: &App) {
        let Some(section) = self.thread_section(id, cx) else {
            return;
        };
        match section {
            SidebarSection::Working => self.sidebar_working_open = true,
            SidebarSection::Snoozed => self.sidebar_snoozed_open = true,
            SidebarSection::Settled => self.sidebar_settled_open = true,
            SidebarSection::Active if self.labs_sidebar.enabled => {
                if let Some(thread) = self.threads.iter().find(|t| t.id == id) {
                    let group = self.project_group_key(labs::folder(thread, cx));
                    self.labs_sidebar.collapsed.remove(&group);
                }
            }
            SidebarSection::Pinned | SidebarSection::Active => {}
        }
    }

    pub(super) fn thread_section(&self, id: &str, cx: &App) -> Option<SidebarSection> {
        let thread = self.threads.iter().find(|thread| thread.id == id)?;
        Some(self.section_for_thread(thread, cx))
    }

    pub(super) fn section_for_thread(&self, thread: &DesktopThread, cx: &App) -> SidebarSection {
        let id = thread.id.as_str();
        let chat = thread.chat.read(cx);
        let facts = bruhs_models::logic::sidebar::SidebarFacts {
            id: thread.id.as_str(),
            updated_at_ms: thread.updated_at_ms.as_millis(),
            idle_settle_after_ms: self.thread_settle_delay(thread, cx),
            pinned: thread.pinned,
            settled: thread.settled,
            pin_rank: thread.pin_rank,
            active_rank: thread.active_rank,
            snoozed_until_ms: thread.snoozed_until_ms,
            working: chat.is_working(),
            needs_you: chat.is_streaming && chat.has_pending_permission(),
            active: self.active_thread_id.as_deref() == Some(id),
            unread: self.unread_thread_ids.contains(id),
        };
        bruhs_models::logic::sidebar::section(
            &facts,
            EpochMs::now().as_millis(),
            self.sidebar_working_section && !self.labs_sidebar.enabled,
        )
    }

    fn shelf_snapshot(&self, id: &str) -> Option<ShelfSnapshot> {
        let thread = self.threads.iter().find(|thread| thread.id == id)?;
        Some(ShelfSnapshot {
            id: thread.id.clone(),
            pinned: thread.pinned,
            settled: thread.settled,
            settled_at_ms: thread.settled_at_ms,
            idle_settle_resumed_at: thread.idle_settle_resumed_at,
            pin_rank: thread.pin_rank,
            active_rank: thread.active_rank,
            snoozed_until_ms: thread.snoozed_until_ms,
        })
    }

    fn push_sidebar_undo(
        &mut self,
        message: &str,
        restore: SidebarUndoRestore,
        cx: &mut Context<'_, Self>,
    ) {
        self.sidebar_undo_generation = self.sidebar_undo_generation.wrapping_add(1);
        let generation = self.sidebar_undo_generation;
        self.sidebar_undo = Some(SidebarUndo {
            message: message.to_string(),
            restore,
        });
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(5_000))
                .await;
            let _ = this.update(cx, |workspace, cx| {
                if workspace.sidebar_undo_generation == generation {
                    workspace.sidebar_undo = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

fn set_thread_pinned(thread: &mut DesktopThread, pinned: bool) {
    thread.pinned = pinned;
    if pinned {
        thread.pin_rank = None;
        thread.settled = false;
        thread.snoozed_until_ms = None;
    } else {
        thread.pin_rank = None;
    }
}

fn set_thread_settled(thread: &mut DesktopThread, settled: bool) {
    thread.settled_at_ms = settled.then(EpochMs::now);
    if settled {
        thread.settled = true;
        thread.idle_settle_resumed_at = None;
        thread.pinned = false;
        thread.pin_rank = None;
        thread.active_rank = None;
        thread.snoozed_until_ms = None;
    } else {
        thread.settled = false;
        thread.idle_settle_resumed_at = Some(thread.updated_at_ms);
        thread.active_rank = None;
    }
}

pub(super) fn title_instructions_text(
    global: &str,
    by_project: &BTreeMap<String, String>,
    project: &str,
) -> String {
    let project_text = by_project
        .get(project)
        .map(|text| text.trim())
        .filter(|text| !text.is_empty());
    match (global.trim().is_empty(), project_text) {
        (true, None) => String::new(),
        (false, None) => global.to_string(),
        (true, Some(project_text)) => project_text.to_string(),
        (false, Some(project_text)) => format!("{}\n{project_text}", global.trim()),
    }
}

pub(super) fn titled_like_web(current: &str, prompt: Option<&str>, instructions: &str) -> String {
    let from_prompt = prompt.and_then(|prompt| {
        let first = prompt.trim().lines().next().unwrap_or("").trim();
        if first.is_empty() {
            return None;
        }
        let mut titled: String = first.chars().take(48).collect();
        if first.chars().count() > 48 {
            titled.push('…');
        }
        Some(titled)
    });
    let base = from_prompt.unwrap_or_else(|| {
        let trimmed = current.split_whitespace().collect::<Vec<_>>().join(" ");
        if trimmed.is_empty() {
            "New thread".to_string()
        } else {
            trimmed
        }
    });
    bruhs_models::logic::sidebar::apply_title_instructions(&base, instructions)
}

pub(super) fn utc_offset_minutes_east() -> i32 {
    bruhs_time::Zoned::now().offset().seconds() / 60
}

pub(super) struct SidebarShelves<'a> {
    pub pinned: Vec<&'a DesktopThread>,
    pub active: Vec<&'a DesktopThread>,
    pub working: Vec<&'a DesktopThread>,
    pub snoozed: Vec<&'a DesktopThread>,
    pub settled: Vec<&'a DesktopThread>,
}

impl Workspace {
    /// The saved threads (or one new general thread) and the one to show first.
    pub(super) fn restore_threads(
        persisted: Option<&mut PersistedWorkspaceState>,
        current_model: &str,
        permission_mode: PermissionMode,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> (Vec<DesktopThread>, Option<String>) {
        let saved_active_thread_id = persisted
            .as_deref()
            .and_then(|state| state.active_thread_id.clone());
        let mut threads = persisted
            .map(|state| {
                std::mem::take(&mut state.threads)
                    .into_iter()
                    .map(|thread| {
                        Self::create_thread_from_persisted(
                            thread,
                            current_model,
                            permission_mode,
                            window,
                            cx,
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if threads.is_empty() {
            threads.push(Self::create_thread(
                String::new(),
                current_dir_string(),
                current_model.to_string(),
                permission_mode,
                window,
                cx,
            ));
        }
        let thread_ids = threads
            .iter()
            .map(|thread| thread.id.clone())
            .collect::<Vec<_>>();
        let active_thread_id =
            initial_active_thread_id_after_start(saved_active_thread_id, &thread_ids);

        (threads, active_thread_id)
    }
}

#[cfg(test)]
mod dictation_draft_tests {
    use super::super::performance_tests::fixture;
    use super::super::AppView;
    use bruhs_models::logic::workbench_draft::DICTATION_DRAFT_MESSAGE;

    /// PM-33: like the web, Workbench Verification's "Use draft" puts the
    /// dictation after the active thread's composer text and opens Chat. A
    /// page that is not bruhs-server's own cannot.
    #[gpui::test]
    fn a_workbench_draft_fills_the_composer_like_web(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        workspace.update(cx, |workspace, cx| {
            workspace.active_view = AppView::Workbench;
            cx.notify();
        });
        cx.run_until_parked();
        let panel = workspace
            .read_with(cx, |workspace, _| workspace.workbench_panel.clone())
            .expect("the Workbench view makes its panel");
        let base = panel.read_with(cx, |panel, _| panel.server_base().to_string());
        // PM-49: like the web, the embedded page has no URL row.
        let url_row = panel.read_with(cx, |panel, cx| panel.url_row_shown(cx));
        assert_eq!(url_row, !cfg!(target_os = "macos"));
        let body = serde_json::json!({ "type": DICTATION_DRAFT_MESSAGE, "text": "Dictated words" })
            .to_string();
        workspace.update_in(cx, |workspace, window, cx| {
            let chat = workspace.active_thread().expect("a thread").chat.clone();
            chat.update(cx, |chat, cx| {
                chat.set_composer_draft("Context".into(), window, cx)
            });
        });

        // Another site the web view was sent to is ignored.
        panel.update(cx, |panel, cx| {
            panel.receive_page_message("https://example.com/api/workbench/ui", &body, cx)
        });
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, _| {
            assert_eq!(workspace.active_view, AppView::Workbench);
        });

        panel.update(cx, |panel, cx| {
            panel.receive_page_message(&format!("{base}/api/workbench/ui#verification"), &body, cx)
        });
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert_eq!(workspace.active_view, AppView::Chat);
            let chat = workspace.active_thread().expect("a thread").chat.read(cx);
            assert_eq!(
                chat.input_state.read(cx).value().as_str(),
                "Context\nDictated words"
            );
        });
    }
}
