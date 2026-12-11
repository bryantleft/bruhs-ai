//! Saving and restoring the workspace: the debounced snapshot writer, atomic writes with one backup, and what a restart restores.

use super::*;
use bruhs_core::uploads::{is_desktop_question_upload, remove_desktop_question_upload};
pub(super) const DESKTOP_PERSIST_DEBOUNCE_MS: u64 = 150;

#[cfg(not(test))]
pub(super) fn desktop_state_path() -> Option<PathBuf> {
    crate::paths::desktop_state_file()
}

pub(super) fn load_desktop_state_from_path(
    path: &Path,
) -> Result<Option<PersistedWorkspaceState>, String> {
    read_desktop_state_with(path, |state, _| state)
}

pub(super) fn read_desktop_state_snapshot(
    path: &Path,
) -> Result<(Option<PersistedWorkspaceState>, DiskVersion), String> {
    read_desktop_state_with(path, |state, contents| {
        (state, DiskVersion::of_bytes(contents))
    })
    .map(|loaded| match loaded {
        Some((state, version)) => (Some(state), version),
        None => (None, DiskVersion::Missing),
    })
}

fn read_desktop_state_with<T>(
    path: &Path,
    finish: impl FnOnce(PersistedWorkspaceState, &[u8]) -> T,
) -> Result<Option<T>, String> {
    state_file::reject_non_file(path).map_err(|error| error.to_string())?;
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(format!(
                "Could not read saved desktop state at {}: {err}",
                path.display()
            ));
        }
    };

    decode_desktop_state(&contents)
        .map(|state| Some(finish(state, &contents)))
        .map_err(|err| {
            format!(
                "Saved desktop state at {} is invalid: {err}",
                path.display()
            )
        })
}

pub(super) fn decode_desktop_state(contents: &[u8]) -> serde_json::Result<PersistedWorkspaceState> {
    match std::str::from_utf8(contents) {
        Ok(text) => serde_json::from_str(text),
        // Keep serde's diagnostics and handling of unknown fields for invalid UTF-8.
        Err(_) => serde_json::from_slice(contents),
    }
}

#[cfg(not(test))]
pub(super) fn load_desktop_state() -> (Option<PersistedWorkspaceState>, Option<String>, DiskVersion)
{
    let Some(path) = desktop_state_path() else {
        return (None, None, DiskVersion::Untrusted);
    };
    load_desktop_state_with_backup(&path)
}

pub(super) fn load_desktop_state_with_backup(
    path: &Path,
) -> (Option<PersistedWorkspaceState>, Option<String>, DiskVersion) {
    match read_desktop_state_snapshot(path) {
        Ok((state, version)) => (state, None, version),
        Err(err) => {
            tracing::error!("{err}");
            let backup_path = desktop_state_backup_path(path);
            match load_desktop_state_from_path(&backup_path) {
                Ok(Some(state)) => {
                    let recovery = format!(
                        "{err} Recovered the previous state from {}.",
                        backup_path.display()
                    );
                    tracing::warn!("{recovery}");
                    (Some(state), Some(recovery), DiskVersion::Untrusted)
                }
                Ok(None) => (None, Some(err), DiskVersion::Untrusted),
                Err(backup_err) => {
                    tracing::error!("{backup_err}");
                    (
                        None,
                        Some(format!("{err} {backup_err}")),
                        DiskVersion::Untrusted,
                    )
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) fn load_desktop_state() -> (Option<PersistedWorkspaceState>, Option<String>, DiskVersion)
{
    (None, None, DiskVersion::Missing)
}

pub(super) fn atomic_state_temp_path(path: &Path, generation: u64) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("desktop-state.json");
    // A crash or another process may leave the same generation behind.
    // Never adopt, truncate, or remove a temp file we did not create.
    path.with_file_name(format!(
        ".{file_name}.{generation}.{}.tmp",
        bruhs_models::Uuid::new_v4()
    ))
}

pub(super) fn desktop_state_backup_path(path: &Path) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("desktop-state.json");
    path.with_file_name(format!("{file_name}.bak"))
}

pub(super) fn create_private_state_file(path: &Path) -> io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(test)]
pub(super) fn write_desktop_state_atomically(
    path: &Path,
    state: &PersistedWorkspaceState,
    generation: u64,
) -> io::Result<()> {
    let contents = serde_json::to_vec_pretty(state).map_err(io::Error::other)?;
    write_desktop_state_bytes(path, &contents, generation)
}

pub(super) fn write_desktop_state_bytes(
    path: &Path,
    contents: &[u8],
    generation: u64,
) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;

    let temp_path = atomic_state_temp_path(path, generation);
    let backup_path = desktop_state_backup_path(path);
    let backup_temp_path = atomic_state_temp_path(&backup_path, generation);
    let mut owns_temp = false;
    let mut owns_backup_temp = false;
    let write_result = (|| {
        if path.exists() {
            let mut backup = create_private_state_file(&backup_temp_path)?;
            owns_backup_temp = true;
            io::copy(&mut fs::File::open(path)?, &mut backup)?;
            backup.sync_all()?;
            fs::rename(&backup_temp_path, &backup_path)?;
            owns_backup_temp = false;
        }
        let mut file = create_private_state_file(&temp_path)?;
        owns_temp = true;
        file.write_all(contents)?;
        file.sync_all()?;
        fs::rename(&temp_path, path)?;
        owns_temp = false;
        #[cfg(unix)]
        {
            // The file contents and the directory entry have distinct durability.
            OpenOptions::new().read(true).open(parent)?.sync_all()?;
        }
        Ok(())
    })();

    if write_result.is_err() {
        if owns_temp {
            let _ = fs::remove_file(&temp_path);
        }
        if owns_backup_temp {
            let _ = fs::remove_file(&backup_temp_path);
        }
    }
    write_result
}

#[derive(Default)]
pub(super) struct QuestionFileHistory {
    referenced: BTreeSet<String>,
    retired: BTreeSet<String>,
}

impl QuestionFileHistory {
    fn from_snapshot(state: &PersistedWorkspaceState) -> Self {
        let referenced = state
            .threads
            .iter()
            .chain(state.archived_threads.iter().map(|record| &record.thread))
            .flat_map(|thread| &thread.messages)
            .chain(
                state
                    .interrupted_runs
                    .values()
                    .filter_map(|run| run.reply.as_ref()),
            )
            .flat_map(|message| &message.files)
            .filter(|file| is_desktop_question_upload(&file.path))
            .map(|file| file.path.clone())
            .collect();
        Self {
            referenced,
            retired: state.retired_question_files.clone(),
        }
    }

    fn prepare(&self, next: &mut Self) {
        next.retired.extend(self.retired.iter().cloned());
        next.retired
            .extend(self.referenced.difference(&next.referenced).cloned());
        next.retired.retain(|path| !next.referenced.contains(path));
    }

    fn retire_after_save(&self, next: &mut Self, live: &BTreeSet<String>) {
        next.retired.retain(|path| {
            // The previous primary is now the recovery backup.
            if self.referenced.contains(path) || live.contains(path) {
                return true;
            }
            match remove_desktop_question_upload(path) {
                Ok(()) => false,
                Err(error) => {
                    tracing::warn!(%error, "Could not reclaim a discarded answer file");
                    true
                }
            }
        });
    }
}

pub(super) fn save_desktop_state(
    path: Option<PathBuf>,
    mut state: PersistedWorkspaceState,
    coordinator: Arc<PersistenceCoordinator>,
    generation: u64,
) -> Result<(), SaveError> {
    // An obsolete request must not encode a history that cannot be installed.
    // Keep the locked recheck below: a generation can change during encoding.
    if coordinator.latest_generation.load(AtomicOrdering::Acquire) != generation {
        return Ok(());
    }
    let mut expected = coordinator
        .write_lock
        .lock()
        .map_err(|_| SaveError::from("Desktop state writer lock was poisoned."))?;
    if coordinator.latest_generation.load(AtomicOrdering::Acquire) != generation {
        return Ok(());
    }
    if *expected == DiskVersion::Untrusted {
        return Err(SaveError::Conflict);
    }
    let path = path.ok_or_else(|| SaveError::from("Desktop state path is unavailable."))?;
    let mut cached = coordinator
        .question_files
        .lock()
        .map_err(|_| SaveError::from("Desktop attachment writer lock was poisoned."))?;
    let previous = if let Some(previous) = cached.take() {
        previous
    } else if *expected == DiskVersion::Missing {
        QuestionFileHistory::default()
    } else {
        let (previous, version) = read_desktop_state_snapshot(&path).map_err(SaveError::Io)?;
        if version != *expected {
            return Err(SaveError::Conflict);
        }
        previous
            .as_ref()
            .map(QuestionFileHistory::from_snapshot)
            .unwrap_or_default()
    };
    let mut next = QuestionFileHistory::from_snapshot(&state);
    previous.prepare(&mut next);
    state.retired_question_files.clone_from(&next.retired);
    // Compact JSON reduces worker encoding and disk traffic.
    let contents = serde_json::to_vec(&state).map_err(io::Error::other)?;
    if coordinator.latest_generation.load(AtomicOrdering::Acquire) != generation {
        *cached = Some(previous);
        return Ok(());
    }
    let result = state_file::guarded_write(&path, &mut expected, &contents, |bytes| {
        write_desktop_state_bytes(&path, bytes, generation)?;
        previous.retire_after_save(&mut next, &state.live_question_files);
        let ack = bruhs_core::linked_projects::names::acknowledge(&path, |p| {
            state.project_list.saved_title(p).or_else(|| {
                let known = state
                    .recent_projects
                    .iter()
                    .chain(&state.active_project)
                    .any(|entry| entry.path == p)
                    || state.threads.iter().any(|thread| {
                        !thread.project_name.is_empty()
                            && thread
                                .project_settings_root
                                .as_ref()
                                .or(thread.project_path.as_ref())
                                .is_some_and(|root| root == p)
                    });
                known.then(|| state.project_list.title(p).map(str::to_owned))
            })
        });
        // The workspace is already durable. A later save can prune the journal.
        if let Err(err) = ack {
            tracing::warn!("Could not acknowledge saved checkout names: {err}");
        }
        Ok(())
    });
    drop(expected);
    if result.is_ok() {
        *cached = Some(next);
    }
    result
}

pub(super) fn parse_persisted_datetime(value: &str) -> Option<DateTime> {
    DateTime::parse(value, DESKTOP_DATETIME_FORMAT).ok()
}

/// A saved event in the zone `offset_at` describes. Files written since
/// CAL-13 carry UTC instants, like the web, so the event keeps its moment
/// when the machine zone changes. Older files carry only floating wall
/// times; those are read once in the current zone (a repeated fall-back
/// hour as its first occurrence) and saved as instants from then on.
pub(super) fn restore_calendar_event(
    event: PersistedCalendarEvent,
    offset_at: impl Fn(i64) -> i32 + Copy,
) -> Option<DesktopCalendarEvent> {
    let (start_ms, end_ms) = match (event.start_at_ms, event.end_at_ms) {
        (Some(start), Some(end)) => (start, end),
        _ => (
            instant_from_wall_clock(parse_persisted_datetime(&event.start_at)?, offset_at),
            instant_from_wall_clock(parse_persisted_datetime(&event.end_at)?, offset_at),
        ),
    };
    DesktopCalendarEvent {
        id: event.id,
        title: event.title,
        all_day: event.all_day,
        color: event.color,
        notes: event.notes,
        ..Default::default()
    }
    .with_instants_in(start_ms, end_ms, offset_at)
}

/// The saved form of a local event: its UTC instants plus the wall times
/// older builds read.
pub(super) fn persisted_calendar_event(
    event: &DesktopCalendarEvent,
    offset_at: impl Fn(i64) -> i32 + Copy,
) -> PersistedCalendarEvent {
    let (start_ms, end_ms) = event.instants_in(offset_at);
    PersistedCalendarEvent {
        id: event.id.clone(),
        title: event.title.clone(),
        start_at: event.start_at.format(DESKTOP_DATETIME_FORMAT).to_string(),
        end_at: event.end_at.format(DESKTOP_DATETIME_FORMAT).to_string(),
        all_day: event.all_day,
        color: event.color.clone(),
        notes: event.notes.clone(),
        start_at_ms: Some(start_ms),
        end_at_ms: Some(end_ms),
    }
}

pub(super) fn initial_permission_mode_from_persisted(
    persisted: Option<&PersistedWorkspaceState>,
) -> PermissionMode {
    persisted
        .and_then(|state| state.permission_mode)
        .or_else(|| {
            let state = persisted?;
            state
                .active_thread_id
                .as_deref()
                .and_then(|active_id| {
                    state
                        .threads
                        .iter()
                        .find(|thread| thread.id == active_id)
                        .map(|thread| thread.permission_mode)
                })
                .or_else(|| state.threads.first().map(|thread| thread.permission_mode))
        })
        .unwrap_or(PermissionMode::Default)
}

/// A saved thread reopens on its own model; one saved without a model
/// takes the current one.
#[cfg(test)]
pub(super) fn restored_thread_model_id(current_model: &str, persisted_model_id: &str) -> String {
    if persisted_model_id.trim().is_empty() {
        current_model.to_string()
    } else {
        persisted_model_id.to_string()
    }
}

/// The saved provider session and its owner. A session whose provider this
/// build cannot read is dropped: resuming it with the wrong CLI would fail.
#[cfg(test)]
pub(super) fn restored_session(
    persisted: &PersistedThread,
) -> (Option<String>, Option<bruhs_models::agent::AgentProvider>) {
    let provider = persisted
        .session_provider
        .as_deref()
        .and_then(|provider| provider.parse().ok());
    match (persisted.session_id.clone(), provider) {
        (Some(id), Some(provider)) if !id.is_empty() => (Some(id), Some(provider)),
        _ => (None, None),
    }
}

/// Restores a provider-owned session without duplicating its saved id.
pub(super) fn restored_owned_session(
    session_id: Option<String>,
    session_provider: Option<&str>,
) -> (Option<String>, Option<bruhs_models::agent::AgentProvider>) {
    let provider = session_provider.and_then(|provider| provider.parse().ok());
    match (session_id, provider) {
        (Some(id), Some(provider)) if !id.is_empty() => (Some(id), Some(provider)),
        _ => (None, None),
    }
}

pub(super) fn restored_thread_permission_mode(
    current_permission_mode: PermissionMode,
    _persisted_permission_mode: PermissionMode,
) -> PermissionMode {
    current_permission_mode
}

pub(super) fn initial_active_view_after_start(_persisted_active_view: Option<AppView>) -> AppView {
    AppView::Chat
}

pub(super) fn initial_sidebar_visible_after_start(
    _persisted_sidebar_visible: Option<bool>,
) -> bool {
    true
}

pub(super) fn initial_active_thread_id_after_start(
    _persisted_active_thread_id: Option<String>,
    thread_ids: &[String],
) -> Option<String> {
    thread_ids.first().cloned()
}

pub(super) fn initial_selected_project_after_start(
    _persisted_project_id: Option<String>,
) -> Option<String> {
    None
}

pub(super) fn initial_selected_work_item_after_start(
    _persisted_work_item_id: Option<String>,
) -> Option<String> {
    None
}

pub(super) fn initial_calendar_mode_after_start(
    _persisted_calendar_mode: Option<DesktopCalendarMode>,
) -> DesktopCalendarMode {
    DesktopCalendarMode::Month
}

pub(super) fn initial_calendar_anchor_after_start(
    _persisted_calendar_anchor: Option<&str>,
    today: Date,
) -> Date {
    today
}

pub(super) fn initial_selected_calendar_event_after_start(
    _persisted_event_id: Option<String>,
) -> Option<String> {
    None
}

impl Workspace {
    pub(super) fn retire_question_files<'a>(
        &mut self,
        files: impl IntoIterator<Item = &'a UploadedFile>,
    ) {
        self.retired_question_files.extend(
            files
                .into_iter()
                .filter(|file| is_desktop_question_upload(&file.path))
                .map(|file| file.path.clone()),
        );
    }

    pub(super) fn snapshot(&self, cx: &App) -> PersistedWorkspaceState {
        PersistedWorkspaceState {
            favorite_models: self.favorite_models.clone(),
            saved_prompts: self.saved_prompts.clone(),
            current_model: self.explicit_model.then(|| self.current_model.clone()),
            permission_mode: Some(self.permission_mode),
            sidebar_visible: Some(self.sidebar_visible),
            sidebar_project_filter: self.sidebar_project_filter.clone(),
            active_view: Some(self.active_view.clone()),
            // A smoke fixture thread is never written to disk.
            active_thread_id: if self.active_thread_id.is_some()
                && self.active_thread_id == self.smoke_thread_id
            {
                self.smoke_previous_active_id.clone()
            } else {
                self.active_thread_id.clone()
            },
            task_view_mode: Some(self.task_view_mode),
            selected_project_id: self.selected_project_id.clone(),
            selected_work_item_id: self.selected_work_item_id.clone(),
            calendar_mode: Some(self.calendar_mode),
            calendar_anchor: Some(self.calendar_anchor.format(DESKTOP_DATE_FORMAT).to_string()),
            calendar_rail_hidden: self.calendar_rail_hidden,
            selected_calendar_event_id: self.selected_calendar_event_id.clone(),
            threads: self
                .threads
                .iter()
                .filter(|thread| Some(&thread.id) != self.smoke_thread_id.as_ref())
                .map(|thread| thread.snapshot(cx))
                .collect(),
            retired_question_files: self.retired_question_files.clone(),
            live_question_files: self
                .threads
                .iter()
                .map(|thread| thread.chat.read(cx))
                .filter(|chat| chat.is_streaming)
                .flat_map(|chat| &chat.messages)
                .filter(|message| message.state.is_streaming())
                .flat_map(|message| &message.files)
                .filter(|file| is_desktop_question_upload(&file.path))
                .map(|file| file.path.clone())
                .collect(),
            projects: self
                .projects
                .iter()
                .map(|project| PersistedProject {
                    id: project.id.clone(),
                    name: project.name.clone(),
                })
                .collect(),
            work_items: self
                .work_items
                .iter()
                .map(|item| PersistedWorkItem {
                    id: item.id.clone(),
                    project_id: item.project_id.clone(),
                    title: item.title.clone(),
                    description: item.description.clone(),
                    status: item.status,
                    priority: item.priority,
                    due_date: item.due_date.clone(),
                    planning: item.planning.clone(),
                    source: item.source.clone(),
                    updated_at: item.updated_at,
                })
                .collect(),
            calendar_events: self
                .calendar_events
                .iter()
                .map(|event| persisted_calendar_event(event, local_offset_minutes_east))
                .collect(),
            day_plan_undo: self.day_plan_undo.clone(),
            captures: self.captures.clone(),
            knowledge_documents: self.knowledge_documents.clone(),
            source_clips: self.source_clips.clone(),
            inbox_conversations: self.inbox_conversations.clone(),
            meeting_notes: self.meeting_notes.clone(),
            meeting_folders: self.meeting_folders.clone(),
            relationships: self.relationships.clone(),
            people_cache: self.meetings_hub.read(cx).people_snapshot(),
            meeting_cache: self.meetings_hub.read(cx).meeting_cache(),
            meeting_actions: self.meetings_hub.read(cx).action_checkpoints(),
            google_events: self.meetings_hub.read(cx).google_events.clone(),
            scheduling_preferences: self.scheduling_preferences.clone(),
            life_context: self.life_context.clone(),
            automation_state: self.automation_state.clone(),
            browser_preferences: cx.try_global::<crate::views::browser_preferences::BrowserPreferences>().filter(|p| **p != Default::default()).cloned(),
            project_start_folder: self.project_start_folder(cx),
            clone_host_folders: self.clone_host_folders,
            idle_settle_days: Some(self.idle_settle_days),
            pull_preferences:self.pull_preferences,
            known_thread_pulls:self.known_thread_pulls.clone(),
            maintenance:(self.maintenance.prefs!=Default::default()).then(||self.maintenance.prefs.clone()),
            project_defaults: self.project_defaults.clone(),
            project_actions:self.project_actions.clone(),
            snooze_options:self.snooze_options.clone(),
            project_list:self.project_list.clone(),
            text_generation_model:self.text_generation_model.clone(),
            response_stream:(self.response_stream!=Default::default()).then_some(self.response_stream),
            fallback_model:self.fallback_model.clone(),
            default_options:self.default_options.clone(),fallback_options:self.fallback_options.clone(),
            default_kiro:self.default_kiro.clone(),fallback_kiro:self.fallback_kiro.clone(),
            provider_resets:self.provider_resets.clone(),
            quota_recoveries:self.quota_recoveries.clone(),
            interrupted_runs:self.interrupted_runs(cx),
            quota_prefs:(self.quota_prefs!=Default::default()).then_some(self.quota_prefs),
            active_project: self
                .active_project
                .as_ref()
                .map(|project| PersistedProjectLocation {
                    path: project.path.clone(),
                    name: project.name.clone(),
                }),
            recent_projects: self
                .recent_projects
                .iter()
                .map(|project| PersistedProjectLocation {
                    path: project.path.clone(),
                    name: project.name.clone(),
                })
                .collect(),
            sidebar_settled_open: Some(self.sidebar_settled_open),
            sidebar_working_open: Some(self.sidebar_working_open),
            sidebar_snoozed_open: Some(self.sidebar_snoozed_open),
            sidebar_working_section: Some(self.sidebar_working_section),
            labs_sidebar: self.labs_sidebar.clone(),
            labs_flags: self.labs_flags.clone(),
            access_preferences: self.access_preferences.clone(),
            environment_sharing: self.environment_sharing.clone(),
            device_preferences: self.device_preferences.clone(),
            archived_threads: self.archived_threads.iter().map(|thread| thread.snapshot(cx)).collect(),
            thread_notifications: (self.thread_notifications != Default::default()).then_some(self.thread_notifications),
            update_track: Some(self.updates.read(cx).track),
            title_instructions: Some(self.title_instructions.clone()),
            title_instructions_by_project: self.title_instructions_by_project.clone(),
            editor_id: self.editor_id.clone(),
            thread_folder_opener: self.details.folder_opener.clone(),
            thread_preferred_scripts: self.details.preferred_scripts.clone(),
            terminal_drawer_height: Some(self.terminal_drawer_height),
            right_panel_width: Some(self.right_panel_width),
            zoom: (!crate::zoom::is_default(self.zoom)).then_some(self.zoom),
            meeting_prefs: Some(self.meetings_hub.read(cx).prefs.clone()),
            run_choice: self.run_choice.map(|choice| choice.as_str()).unwrap_or_default().to_owned(),
            claude_effort: self.claude_effort.clone(),
            diff_preferences: Some(self.diff_panel.read(cx).prefs).filter(|p| *p != Default::default()),
            branch_naming:self.branch_naming.clone(),
            health_interval:self.health_interval,
            pending_scratch_cleanups: self.pending_scratch_cleanups.clone(),
            cleanup_keep_when: self.cleanup_keep_when,
            cleanup_deleted_worktrees:self.cleanup_deleted_worktrees,
            worktree_retention:self.worktree_retention,
            worktree_prefs: (self.worktree_prefs != Default::default()).then_some(self.worktree_prefs),
            dictation_prefs: (self.dictation_prefs != Default::default()).then(|| self.dictation_prefs.clone()),
            snapshots: (self.snapshots != Default::default()).then_some(self.snapshots),
            fonts:(self.fonts!=Default::default()).then(||self.fonts.clone()),
            thread_origins: self.thread_origins.clone(),
            title_requests: self.title_requests.clone(),
            desktop_task_cursors: self.desktop_task_cursors.clone(),
            desktop_task_links: self.desktop_task_links.clone(),
            task_thread_view: self.task_thread_view.as_ref().filter(|t| matches!(&self.active_view, AppView::Bruh { agent_id } if agent_id == &t.agent_id)).cloned(),
            hidden_inline_thread_details: self.details.hidden_inline.clone(),
            custom_themes: (!self.custom_themes.empty()).then(|| self.custom_themes.clone()),
            appearance: (self.appearance != Default::default()).then_some(self.appearance),
            chat_width: (self.chat_width != ChatWidth::default()).then_some(self.chat_width),
            screen_reader: (self.screen_reader != Default::default()).then_some(self.screen_reader),
            composer_rich_text: (!self.composer_rich_text).then_some(false),
            slash_skills:(!self.slash_skills).then_some(false),
            tool_visibility:self.tool_visibility,
            send_shortcut: (self.send_shortcut != SendShortcut::Enter).then(|| self.send_shortcut.id().to_owned()),
            follow_up: self.follow_up_steer.then(|| "steer".to_string()),
            claude_autocompact: self.claude_autocompact.clone(),
            compact_idle: (self.compact_idle != IdleCompact::Return)
                .then(|| self.compact_idle.as_str().to_string()),
            thread_hops: (self.thread_hops != bruhs_models::thread_link::MAX_HOPS)
                .then_some(self.thread_hops),
            roles: (!self.roles.is_empty()).then(|| self.roles.clone()),
            task_models: (!self.task_models.is_default()).then(|| self.task_models.clone()),
            meeting_suggestions: (!self.meeting_suggestions.prefs.is_default())
                .then(|| self.meeting_suggestions.prefs.clone()),
            previous_worktree: self.previous_worktree.clone(),
            keybindings: self.keybindings.clone(),
            keybinding_schema: 1,
            shortcut_links: self.linked_keybindings.saved(),
            project_links: self.linked_projects.saved(),
        }
    }

    /// What Copy recovery puts on the clipboard: this window's own records.
    /// Google's events stay out; the provider keeps them.
    pub(super) fn recovery_snapshot(&self, cx: &App) -> PersistedWorkspaceState {
        let mut state = self.snapshot(cx);
        state.google_events.clear();
        state
    }

    pub(super) fn persist(&mut self, cx: &mut Context<'_, Self>) {
        self.persist_inner(true, cx);
    }

    /// Saves view-only state (such as switching between the Inbox list and a
    /// conversation) without marking the Inbox directory stale.
    pub(super) fn persist_view(&mut self, cx: &mut Context<'_, Self>) {
        self.persist_inner(false, cx);
    }

    fn persist_inner(&mut self, inbox_changed: bool, cx: &mut Context<'_, Self>) {
        #[cfg(test)]
        {
            self.persist_requests += 1;
        }
        self.offer_focus_suggestion();
        // Optimistic edits must be searchable even when their save fails or
        // changes neither the collection length nor a coarse timestamp.
        self.universal_search_index.replace(None);
        if inbox_changed {
            // The directory is refreshed, not rebuilt: unchanged conversations
            // keep their search text (`InboxDirectory::refresh`).
            self.inbox_directory_stale.set(true);
        }
        self.knowledge.invalidate();
        #[cfg(not(test))]
        let path = desktop_state_path();
        #[cfg(test)]
        let path = match self.persistence_test_path.clone() {
            Some(path) => Some(path),
            // Most rendering tests do not need disk; durability tests opt in
            // per workspace, never through process-wide environment variables.
            None => return,
        };
        {
            if !self.save_status.begin() {
                return;
            }
            if !self.save_queue.request() {
                return;
            }
            cx.spawn(async move |workspace, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(
                        DESKTOP_PERSIST_DEBOUNCE_MS,
                    ))
                    .await;
                // Snapshot once per batch, not once per keystroke or fragment.
                let Ok((state, meeting_action_receipts, quota_receipts, coordinator, generation)) =
                    workspace.update(cx, |this, cx| {
                        this.save_queue.begin_write();
                        let generation = this
                            .persistence
                            .latest_generation
                            .fetch_add(1, AtomicOrdering::AcqRel)
                            + 1;
                        (
                            this.snapshot(cx),
                            this.meetings_hub.read(cx).action_save_receipts(),
                            this.quota_save_receipts(),
                            this.persistence.clone(),
                            generation,
                        )
                    })
                else {
                    return;
                };
                let schedule_runs = state.project_links.pending_runs.clone();
                let scratch = state.pending_scratch_cleanups.clone();
                let retired = state.retired_question_files.clone();
                let result = cx
                    .background_spawn(async move {
                        save_desktop_state(path, state, coordinator, generation)
                    })
                    .await;
                let _ = workspace.update(cx, |this, cx| {
                    let dirty = this.save_queue.finish();
                    this.save_status.finish(result);
                    let saved = this.save_status.is_saved();
                    this.linked_run_requests_saved(schedule_runs, saved, cx);
                    this.meetings_hub.update(cx, |hub, cx| {
                        if saved {
                            hub.meeting_actions_saved(meeting_action_receipts, cx);
                        } else {
                            hub.meeting_actions_save_failed(meeting_action_receipts, cx);
                        }
                    });
                    if saved {
                        this.retired_question_files
                            .retain(|path| !retired.contains(path));
                        this.dispatch_saved_scratch(scratch, cx);
                        this.dispatch_saved_quota(quota_receipts, cx);
                    }
                    if saved && dirty {
                        this.persist(cx);
                    }
                    this.finish_day_plan_save();
                    this.drive_background_automations(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Quitting must not drop a change still waiting for its batch or being
    /// written: one last snapshot is written within gpui's shutdown time,
    /// and an older write still on its way cannot land after it. With
    /// nothing waiting, nothing is written.
    pub(super) fn flush_on_quit(&mut self, cx: &mut Context<'_, Self>) -> Task<()> {
        // Unsaved reply text goes into this save as its conversation's draft.
        self.keep_inbox_reply(cx);
        #[cfg(not(test))]
        let path = desktop_state_path();
        #[cfg(test)]
        let path = self.persistence_test_path.clone();
        let waiting = !matches!(self.save_queue, save_queue::SaveQueue::Idle)
            || matches!(self.save_status, SaveStatus::Failed(_));
        if path.is_none() || !waiting || !self.save_status.begin() {
            return Task::ready(());
        }
        let generation = self
            .persistence
            .latest_generation
            .fetch_add(1, AtomicOrdering::AcqRel)
            + 1;
        let state = self.snapshot(cx);
        let coordinator = self.persistence.clone();
        cx.background_spawn(async move {
            if let Err(error) = save_desktop_state(path, state, coordinator, generation) {
                tracing::error!(
                    "The final workspace save did not complete before quitting: {error}"
                );
            }
        })
    }

    pub(super) fn persist_and_notify(&mut self, cx: &mut Context<'_, Self>) {
        self.persist(cx);
        cx.notify();
    }

    pub(super) fn persist_view_and_notify(&mut self, cx: &mut Context<'_, Self>) {
        self.persist_view(cx);
        cx.notify();
    }
}

/// The records a restart restores from the state file.
#[derive(Default)]
pub(super) struct RestoredRecords {
    pub(super) projects: Vec<DesktopProject>,
    pub(super) work_items: Vec<DesktopWorkItem>,
    pub(super) calendar_events: Vec<DesktopCalendarEvent>,
    pub(super) captures: Vec<CaptureRecord>,
    pub(super) knowledge_documents: Vec<KnowledgeDocument>,
    pub(super) source_clips: Vec<SourceClip>,
    pub(super) inbox_conversations: Vec<InboxConversation>,
    pub(super) meeting_notes: Vec<bruhs_models::MeetingNote>,
    pub(super) meeting_folders: Vec<bruhs_models::MeetingFolder>,
    pub(super) relationships: Vec<RelationshipProfile>,
    pub(super) scheduling_preferences: SchedulingPreferences,
    pub(super) life_context: LifeContext,
    pub(super) automation_state: AutomationState,
    pub(super) active_project: Option<DesktopProjectLocation>,
    pub(super) recent_projects: Vec<DesktopProjectLocation>,
}

impl RestoredRecords {
    /// Transfers loaded records into the workspace; saved preferences remain available.
    pub(super) fn take_from_persisted(persisted: Option<&mut PersistedWorkspaceState>) -> Self {
        let mut records = persisted
            .map(|state| Self {
                projects: std::mem::take(&mut state.projects)
                    .into_iter()
                    .map(|project| DesktopProject {
                        id: project.id,
                        name: project.name,
                    })
                    .collect(),
                work_items: std::mem::take(&mut state.work_items)
                    .into_iter()
                    .map(|item| DesktopWorkItem {
                        id: item.id,
                        project_id: item.project_id,
                        title: item.title,
                        description: item.description,
                        status: item.status,
                        priority: item.priority,
                        due_date: item.due_date,
                        planning: item.planning,
                        source: item.source,
                        updated_at: item.updated_at,
                    })
                    .collect(),
                calendar_events: std::mem::take(&mut state.calendar_events)
                    .into_iter()
                    .filter_map(|event| restore_calendar_event(event, local_offset_minutes_east))
                    .collect(),
                captures: std::mem::take(&mut state.captures),
                knowledge_documents: std::mem::take(&mut state.knowledge_documents),
                source_clips: std::mem::take(&mut state.source_clips),
                inbox_conversations: std::mem::take(&mut state.inbox_conversations),
                meeting_notes: std::mem::take(&mut state.meeting_notes),
                meeting_folders: std::mem::take(&mut state.meeting_folders),
                relationships: std::mem::take(&mut state.relationships),
                scheduling_preferences: std::mem::take(&mut state.scheduling_preferences),
                life_context: std::mem::take(&mut state.life_context),
                automation_state: std::mem::take(&mut state.automation_state),
                active_project: state
                    .active_project
                    .take()
                    .map(|project| DesktopProjectLocation {
                        path: project.path,
                        name: project.name,
                    }),
                recent_projects: std::mem::take(&mut state.recent_projects)
                    .into_iter()
                    .map(|project| DesktopProjectLocation {
                        path: project.path,
                        name: project.name,
                    })
                    .collect(),
            })
            .unwrap_or_default();
        // The web's Today and Agent workflows offer the same suggestion once
        // unfinished tasks are stored; `Workspace::persist` offers it when the
        // first one is added later.
        records.automation_state.offer_focus_suggestion(
            unfinished_task_count(&records.work_items),
            records.calendar_events.len(),
            EpochMs::now().as_millis(),
        );
        records
    }
}

/// Tasks that are neither done nor canceled, as the web's Today counts them.
pub(super) fn unfinished_task_count(work_items: &[DesktopWorkItem]) -> usize {
    work_items
        .iter()
        .filter(|item| !item.status.is_completed())
        .count()
}

impl Workspace {
    /// Contact captures become people in the hub.
    pub(super) fn restore_contact_people(
        captures: &[CaptureRecord],
        meetings_hub: &Entity<MeetingsHub>,
        cx: &mut Context<'_, Self>,
    ) {
        for record in captures
            .iter()
            .filter(|record| record.kind == CaptureKind::Contact)
        {
            let mut person = PersonProfile::new(&record.title);
            if let Some(id) = &record.target_id {
                person.id = id.clone();
            }
            person.created_at = record.created_at_ms;
            person.updated_at = record.updated_at_ms;
            meetings_hub.update(cx, |hub, cx| hub.capture_person(person, cx));
        }
    }
}
