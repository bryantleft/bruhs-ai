//! Model, permissions, sign-in, transcription and personality settings.

use bruhs_models::logic::compact::{autocompact_tokens, IdleCompact};
use bruhs_models::logic::keybindings::{stored_keybindings, Keybinding};
use bruhs_models::logic::run_place::{claude_effort, RememberedWorktree, WorkspaceChoice};
use bruhs_models::TranscriptionSettings;

use super::*;

/// Model id the next turn uses in the open thread.
#[derive(Copy, Clone)]
pub struct CurrentModel(pub ReadSignal<String>);
/// Saved default shown in Settings → Model.
#[derive(Copy, Clone)]
pub struct DefaultModel(pub RwSignal<String>);
/// The most recent composer pick, until the user changes the Settings default.
#[derive(Copy, Clone)]
pub struct LastComposerModel(pub RwSignal<Option<String>>);
/// Starting model for conversations with neither a pick nor a last turn.
#[derive(Copy, Clone)]
pub struct NewThreadModel(pub Signal<String>);
#[derive(Copy, Clone)]
pub struct SetCurrentModel(pub WriteSignal<String>);

#[derive(Copy, Clone)]
pub struct SidebarOpen(pub ReadSignal<bool>);
#[derive(Copy, Clone)]
pub struct SetSidebarOpen(pub WriteSignal<bool>);

#[derive(Copy, Clone)]
pub struct ModelSelectOpen(pub ReadSignal<bool>);
#[derive(Copy, Clone)]
pub struct SetModelSelectOpen(pub WriteSignal<bool>);

#[derive(Copy, Clone)]
pub struct PersonalitySettingsSignal(pub ReadSignal<PersonalitySettings>);
#[derive(Copy, Clone)]
pub struct SetPersonalitySettingsSignal(pub WriteSignal<PersonalitySettings>);

#[derive(Copy, Clone)]
pub struct PermissionModeSignal(pub ReadSignal<PermissionMode>);
#[derive(Copy, Clone)]
pub struct SetPermissionModeSignal(pub WriteSignal<PermissionMode>);

#[derive(Copy, Clone)]
pub struct WhisperModelSignal(pub ReadSignal<WhisperModel>);
#[derive(Copy, Clone)]
pub struct SetWhisperModelSignal(pub WriteSignal<WhisperModel>);

#[derive(Copy, Clone)]
pub struct LiveWhisperModelSignal(pub ReadSignal<WhisperModel>);
#[derive(Copy, Clone)]
pub struct SetLiveWhisperModelSignal(pub WriteSignal<WhisperModel>);

#[derive(Copy, Clone)]
pub struct TranscriptionSettingsSignal(pub RwSignal<TranscriptionSettings>);

#[derive(Copy, Clone)]
pub struct DiarizeSettingsSignal(pub ReadSignal<DiarizeSettings>);
#[derive(Copy, Clone)]
pub struct SetDiarizeSettingsSignal(pub WriteSignal<DiarizeSettings>);

/// Preferred editor id for ⌘O / "Open in editor" (`bruhs.editor`).
#[derive(Copy, Clone)]
pub struct EditorSignal(pub RwSignal<String>);

/// Where the next new thread runs (`bruhs.runChoice`).
#[derive(Copy, Clone)]
pub struct RunChoiceSignal(pub RwSignal<bruhs_models::logic::run_place::WorkspaceChoice>);

/// Native reasoning effort for the next turn (`bruhs.effort`). `None` keeps the CLI default.
#[derive(Copy, Clone)]
pub struct ClaudeEffortSignal(pub RwSignal<Option<String>>);

/// Stored follow-up is Steer (`bruhs.followUpBehavior`). Codex still queues.
#[derive(Copy, Clone)]
pub struct FollowUpSteerSignal(pub RwSignal<bool>);

/// Ask before a thread is deleted (`bruhs.confirmThreadDelete`, on unless
/// stored as `false`), as the desktop's Delete confirmation.
#[derive(Copy, Clone)]
pub struct ConfirmThreadDeleteSignal(pub RwSignal<bool>);

/// Ask before a thread is archived (`bruhs.confirmThreadArchive`, off
/// unless stored as `true`), as the desktop's Archive confirmation.
#[derive(Copy, Clone)]
pub struct ConfirmThreadArchiveSignal(pub RwSignal<bool>);

fn default_true() -> bool {
    true
}

fn default_color_scheme() -> String {
    "system".to_string()
}

fn default_density() -> String {
    "comfortable".to_string()
}

fn default_code_font_size() -> u8 {
    13
}

fn default_diff_layout() -> String {
    "unified".to_string()
}

/// Appearance preferences persisted under `bruhs.appearancePrefs` and reflected on `:root`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebAppearancePrefs {
    #[serde(default = "default_color_scheme")]
    pub color_scheme: String,
    #[serde(default = "default_density")]
    pub density: String,
    #[serde(default = "default_code_font_size")]
    pub code_font_size: u8,
    #[serde(default)]
    pub show_thinking_default: bool,
}

impl Default for WebAppearancePrefs {
    fn default() -> Self {
        Self {
            color_scheme: default_color_scheme(),
            density: default_density(),
            code_font_size: default_code_font_size(),
            show_thinking_default: false,
        }
    }
}

/// Chat & Diff display preferences persisted under `bruhs.chatDiffPrefs`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebChatDiffPrefs {
    #[serde(default = "default_diff_layout")]
    pub diff_layout: String,
    #[serde(default = "default_true")]
    pub diff_word_wrap: bool,
    #[serde(default = "default_true")]
    pub auto_scroll_timeline: bool,
}

impl Default for WebChatDiffPrefs {
    fn default() -> Self {
        Self {
            diff_layout: default_diff_layout(),
            diff_word_wrap: true,
            auto_scroll_timeline: true,
        }
    }
}

/// Live appearance preferences signal (`bruhs.appearancePrefs`).
#[derive(Copy, Clone)]
pub struct AppearancePrefsSignal(pub RwSignal<WebAppearancePrefs>);

/// Live chat & diff preferences signal (`bruhs.chatDiffPrefs`).
#[derive(Copy, Clone)]
pub struct ChatDiffPrefsSignal(pub RwSignal<WebChatDiffPrefs>);

/// Reflects [`WebAppearancePrefs`] onto `document.documentElement` so CSS custom
/// properties (`--size-control`, `--bruhs-code-font-size`, `color-scheme`) take effect immediately.
pub fn apply_appearance_attributes(prefs: &WebAppearancePrefs) {
    if let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = root.set_attribute("data-color-scheme", &prefs.color_scheme);
        let _ = root.set_attribute("data-density", &prefs.density);
        let _ = root.set_attribute("data-code-font-size", &prefs.code_font_size.to_string());
    }
}

/// What agents may do with other threads. Stored as `bruhs.threadAccess`.
#[derive(Copy, Clone)]
pub struct ThreadAccessSignal(pub RwSignal<bruhs_models::thread_link::ThreadAccess>);

/// Agent-to-agent messages allowed in a row. Stored as `bruhs.threadHops`.
#[derive(Copy, Clone)]
pub struct ThreadHopsSignal(pub RwSignal<u32>);

/// The user's roles and each project's overrides. Stored as `bruhs.roles`.
#[derive(Copy, Clone)]
pub struct RolesSignal(pub RwSignal<bruhs_models::roles::RoleBook>);

/// Models for meeting summaries and second opinions. Stored as
/// `bruhs.taskModels`.
#[derive(Copy, Clone)]
pub struct TaskModelsSignal(pub RwSignal<bruhs_models::roles::TaskModels>);

/// Where [`TaskModelsSignal`] is stored, for callers with no context.
pub const TASK_MODELS_PREF: &str = "bruhs.taskModels";

/// The stored task models, read fresh. For API calls made outside a
/// component, where there is no context to ask.
pub fn stored_task_models() -> bruhs_models::roles::TaskModels {
    load_json_pref::<bruhs_models::roles::TaskModels>(TASK_MODELS_PREF)
        .unwrap_or_default()
        .sanitized()
}

/// Claude `--autocompact` (`bruhs.claudeAutoCompact`). Empty omits the flag.
#[derive(Copy, Clone)]
pub struct ClaudeAutoCompactSignal(pub RwSignal<Option<String>>);

/// Idle compact mode (`bruhs.compactIdle`).
#[derive(Copy, Clone)]
pub struct CompactIdleSignal(pub RwSignal<IdleCompact>);

/// This message sends in full. The return chip sets it. Not persisted.
#[derive(Copy, Clone)]
pub struct CompactFullSignal(pub RwSignal<bool>);

/// Base branch for a new worktree. Empty means the current git branch.
#[derive(Copy, Clone)]
pub struct BaseBranchSignal(pub RwSignal<String>);

/// Last worktree this browser created (`bruhs.previousWorktree`).
#[derive(Copy, Clone)]
pub struct PreviousWorktreeSignal(
    pub RwSignal<Option<bruhs_models::logic::run_place::RememberedWorktree>>,
);

/// ⌘⇧G branch menu.
#[derive(Copy, Clone)]
pub struct BranchMenuOpen(pub RwSignal<bool>);

/// ⌘⇧X workspace menu.
#[derive(Copy, Clone)]
pub struct WorkspaceMenuOpen(pub RwSignal<bool>);

/// ⌘⇧E effort menu.
#[derive(Copy, Clone)]
pub struct EffortMenuOpen(pub RwSignal<bool>);

/// Shortcut rules (`bruhs.keybindings`). The command id is the stable name.
#[derive(Copy, Clone)]
pub struct KeybindingsSignal(pub RwSignal<Vec<Keybinding>>);

pub use bruhs_models::logic::editor::DEFAULT_EDITOR_ID;

/// Models each runtime's CLI listed for the signed-in account (Cursor), and
/// why a runtime could not list them. The model picker refreshes it on open.
#[derive(Copy, Clone)]
pub struct RuntimeModelsSignal(
    pub  RwSignal<
        Vec<(
            bruhs_models::agent::AgentProvider,
            bruhs_models::runtime_models::RuntimeModels,
        )>,
    >,
);

/// Model, permission mode, sign-in, editor, transcription and personality
/// settings; the persisted ones are saved to `localStorage` on change.
pub(super) fn provide() {
    let (model_select_open, set_model_select_open) = signal(false);
    let initial_model = load_pref("bruhs.model")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| bruhs_models::agent::DEFAULT_AGENT_MODEL.to_string());
    let last_composer_model =
        RwSignal::new(load_pref("bruhs.lastComposerModel").filter(|model| !model.is_empty()));
    let default_model = RwSignal::new(initial_model);
    let new_thread_model = Signal::derive(move || {
        last_composer_model
            .get()
            .unwrap_or_else(|| default_model.get())
    });
    let (current_model, set_current_model) = signal(new_thread_model.get_untracked());
    Effect::new(move |_| {
        save_pref("bruhs.model", &default_model.get());
    });
    Effect::new(move |_| {
        last_composer_model.with(|model| {
            save_pref(
                "bruhs.lastComposerModel",
                model.as_deref().unwrap_or_default(),
            );
        });
    });

    let initial_permission_mode = load_pref("bruhs.permissionMode")
        .map(|s| PermissionMode::parse_lossy(&s))
        .unwrap_or_default();
    let (permission_mode, set_permission_mode) = signal(initial_permission_mode);
    Effect::new(move |_| {
        save_pref("bruhs.permissionMode", permission_mode.get().as_str());
    });

    let editor_id = RwSignal::new(
        load_pref("bruhs.editor")
            .filter(|id| bruhs_models::logic::editor::editor_by_id(id).is_some())
            .unwrap_or_else(|| DEFAULT_EDITOR_ID.to_string()),
    );
    Effect::new(move |_| save_pref("bruhs.editor", &editor_id.get()));

    let initial_whisper_model: WhisperModel =
        load_json_pref("bruhs.whisper_model").unwrap_or_default();
    let (whisper_model, set_whisper_model) = signal(initial_whisper_model);
    Effect::new(move |_| {
        let current = whisper_model.get();
        save_json_pref("bruhs.whisper_model", &current);
    });

    let initial_live_model: WhisperModel =
        load_json_pref("bruhs.whisper_model_live").unwrap_or_default();
    let (live_whisper_model, set_live_whisper_model) = signal(initial_live_model);
    Effect::new(move |_| {
        let current = live_whisper_model.get();
        save_json_pref("bruhs.whisper_model_live", &current);
    });

    let transcription = RwSignal::new(
        load_json_pref::<TranscriptionSettings>("bruhs.transcription").unwrap_or_default(),
    );
    Effect::new(move |_| save_json_pref("bruhs.transcription", &transcription.get()));
    provide_context(TranscriptionSettingsSignal(transcription));

    let initial_personality: PersonalitySettings =
        load_json_pref("bruhs.personality").unwrap_or_default();
    let (personality_settings, set_personality_settings) = signal(initial_personality);
    Effect::new(move |_| {
        let current = personality_settings.get();
        save_json_pref("bruhs.personality", &current);
    });

    let initial_diarize: DiarizeSettings = load_json_pref("bruhs.diarize").unwrap_or_default();
    let (diarize_settings, set_diarize_settings) = signal(initial_diarize);
    Effect::new(move |_| {
        let current = diarize_settings.get();
        save_json_pref("bruhs.diarize", &current);
    });

    provide_context(ModelSelectOpen(model_select_open));
    provide_context(SetModelSelectOpen(set_model_select_open));
    provide_context(CurrentModel(current_model));
    provide_context(SetCurrentModel(set_current_model));
    provide_context(DefaultModel(default_model));
    provide_context(LastComposerModel(last_composer_model));
    provide_context(NewThreadModel(new_thread_model));
    provide_context(PermissionModeSignal(permission_mode));
    provide_context(SetPermissionModeSignal(set_permission_mode));
    provide_context(EditorSignal(editor_id));
    provide_context(crate::auth::CliAuthSignals::default());
    provide_context(RuntimeModelsSignal(RwSignal::new(Vec::new())));
    provide_context(WhisperModelSignal(whisper_model));
    provide_context(SetWhisperModelSignal(set_whisper_model));
    provide_context(LiveWhisperModelSignal(live_whisper_model));
    provide_context(SetLiveWhisperModelSignal(set_live_whisper_model));
    provide_context(DiarizeSettingsSignal(diarize_settings));
    provide_context(SetDiarizeSettingsSignal(set_diarize_settings));
    provide_context(PersonalitySettingsSignal(personality_settings));
    provide_context(SetPersonalitySettingsSignal(set_personality_settings));

    let run_choice = RwSignal::new(
        load_pref("bruhs.runChoice")
            .map(|value| WorkspaceChoice::parse(&value))
            .unwrap_or_default(),
    );
    Effect::new(move |_| save_pref("bruhs.runChoice", run_choice.get().as_str()));
    let claude_effort_pref = RwSignal::new(
        load_pref("bruhs.effort").and_then(|value| claude_effort(&value).map(str::to_string)),
    );
    Effect::new(move |_| {
        save_pref(
            "bruhs.effort",
            claude_effort_pref.get().as_deref().unwrap_or(""),
        );
    });
    let base_branch = RwSignal::new(String::new());
    let previous_worktree = RwSignal::new(
        load_pref("bruhs.previousWorktree")
            .filter(|value| !value.is_empty())
            .and_then(|value| serde_json::from_str::<RememberedWorktree>(&value).ok())
            .filter(|item| !item.path.is_empty()),
    );
    Effect::new(move |_| match previous_worktree.get() {
        Some(item) => {
            if let Ok(json) = serde_json::to_string(&item) {
                save_pref("bruhs.previousWorktree", &json);
            }
        }
        None => save_pref("bruhs.previousWorktree", ""),
    });

    provide_context(RunChoiceSignal(run_choice));
    provide_context(ClaudeEffortSignal(claude_effort_pref));
    let follow_up_steer =
        RwSignal::new(load_pref("bruhs.followUpBehavior").as_deref() == Some("steer"));
    Effect::new(move |_| {
        save_pref(
            "bruhs.followUpBehavior",
            if follow_up_steer.get() {
                "steer"
            } else {
                "queue"
            },
        );
    });
    let claude_autocompact = RwSignal::new(
        load_pref("bruhs.claudeAutoCompact")
            .and_then(|value| autocompact_tokens(&value).map(|tokens| tokens.to_string())),
    );
    Effect::new(move |_| {
        save_pref(
            "bruhs.claudeAutoCompact",
            claude_autocompact.get().as_deref().unwrap_or(""),
        );
    });
    let compact_idle = RwSignal::new(
        load_pref("bruhs.compactIdle")
            .map(|value| IdleCompact::parse(&value))
            .unwrap_or_default(),
    );
    Effect::new(move |_| save_pref("bruhs.compactIdle", compact_idle.get().as_str()));
    provide_context(FollowUpSteerSignal(follow_up_steer));
    let confirm_thread_delete =
        RwSignal::new(load_pref("bruhs.confirmThreadDelete").as_deref() != Some("false"));
    Effect::new(move |_| {
        save_pref(
            "bruhs.confirmThreadDelete",
            if confirm_thread_delete.get() {
                "true"
            } else {
                "false"
            },
        );
    });
    provide_context(ConfirmThreadDeleteSignal(confirm_thread_delete));
    let confirm_thread_archive =
        RwSignal::new(load_pref("bruhs.confirmThreadArchive").as_deref() == Some("true"));
    Effect::new(move |_| {
        save_pref(
            "bruhs.confirmThreadArchive",
            if confirm_thread_archive.get() {
                "true"
            } else {
                "false"
            },
        );
    });
    provide_context(ConfirmThreadArchiveSignal(confirm_thread_archive));
    let thread_access = RwSignal::new(
        load_pref("bruhs.threadAccess")
            .map(|value| bruhs_models::thread_link::ThreadAccess::parse(&value))
            .unwrap_or_default(),
    );
    Effect::new(move |_| save_pref("bruhs.threadAccess", thread_access.get().as_str()));
    let thread_hops = RwSignal::new(bruhs_models::thread_link::parse_hops(
        &load_pref("bruhs.threadHops").unwrap_or_default(),
    ));
    Effect::new(move |_| save_pref("bruhs.threadHops", &thread_hops.get().to_string()));
    provide_context(ThreadAccessSignal(thread_access));
    provide_context(ThreadHopsSignal(thread_hops));
    let roles = RwSignal::new(
        load_json_pref::<bruhs_models::roles::RoleBook>("bruhs.roles")
            .unwrap_or_default()
            .sanitized(),
    );
    Effect::new(move |_| roles.with(|book| save_json_pref("bruhs.roles", book)));
    let task_models = RwSignal::new(stored_task_models());
    Effect::new(move |_| task_models.with(|models| save_json_pref(TASK_MODELS_PREF, models)));
    provide_context(RolesSignal(roles));
    provide_context(TaskModelsSignal(task_models));
    provide_context(ClaudeAutoCompactSignal(claude_autocompact));
    provide_context(CompactIdleSignal(compact_idle));
    provide_context(CompactFullSignal(RwSignal::new(false)));
    provide_context(BaseBranchSignal(base_branch));
    provide_context(PreviousWorktreeSignal(previous_worktree));
    provide_context(BranchMenuOpen(RwSignal::new(false)));
    provide_context(WorkspaceMenuOpen(RwSignal::new(false)));
    provide_context(EffortMenuOpen(RwSignal::new(false)));

    let keybindings = RwSignal::new(stored_keybindings(load_json_pref("bruhs.keybindings")));
    Effect::new(move |_| {
        let rules = keybindings.get();
        save_json_pref("bruhs.keybindings", &rules);
    });
    provide_context(KeybindingsSignal(keybindings));

    let appearance_prefs = RwSignal::new(
        load_json_pref::<WebAppearancePrefs>("bruhs.appearancePrefs").unwrap_or_default(),
    );
    Effect::new(move |_| {
        appearance_prefs.with(|prefs| {
            save_json_pref("bruhs.appearancePrefs", prefs);
            apply_appearance_attributes(prefs);
        });
    });
    provide_context(AppearancePrefsSignal(appearance_prefs));

    let chat_diff_prefs = RwSignal::new(
        load_json_pref::<WebChatDiffPrefs>("bruhs.chatDiffPrefs").unwrap_or_default(),
    );
    Effect::new(move |_| {
        chat_diff_prefs.with(|prefs| save_json_pref("bruhs.chatDiffPrefs", prefs));
    });
    provide_context(ChatDiffPrefsSignal(chat_diff_prefs));
}
