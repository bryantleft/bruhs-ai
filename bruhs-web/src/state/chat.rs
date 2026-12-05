//! Threads, messages and the running turn.

use bruhs_models::{
    agent::AgentProvider,
    logic::{
        attachments::UploadedFile,
        user_question::{questions, QuestionAnswer},
    },
};

use super::*;

/// Every context is a newtype, so two signals of the same shape cannot
/// collide in the Leptos context type-map and every lookup names what it
/// wants.
#[derive(Copy, Clone)]
pub struct ThreadsSignal(pub ReadSignal<Vec<Thread>>);
#[derive(Copy, Clone)]
pub struct SetThreadsSignal(pub WriteSignal<Vec<Thread>>);
/// Archived threads, newest archive first (Settings → Archived threads).
#[derive(Copy, Clone)]
pub struct ArchivedThreadsSignal(pub RwSignal<Vec<Thread>>);

/// Id of the thread on screen.
#[derive(Copy, Clone)]
pub struct ActiveThreadId(pub ReadSignal<Option<String>>);
#[derive(Copy, Clone)]
pub struct SetActiveThreadId(pub ActiveThreadWriter);

/// The visible transcript (the active thread's settled messages).
#[derive(Copy, Clone)]
pub struct MessagesSignal(pub ReadSignal<Vec<AgentMessage>>);
#[derive(Copy, Clone)]
pub struct SetMessagesSignal(pub WriteSignal<Vec<AgentMessage>>);

/// A turn is running in the thread on screen. Other threads may be running
/// too; ask [`Turns`] about those.
#[derive(Copy, Clone)]
pub struct IsStreaming(pub ReadSignal<bool>);

/// Last successful live reply on screen. Stopped and failed turns never
/// authorize a next-prompt prediction; this is not restored from history.
#[derive(Copy, Clone)]
pub struct PromptSuggestionTurn(pub RwSignal<Option<(String, String)>>);

/// Background shells the agent started (`/api/tasks/stream`).
#[derive(Copy, Clone)]
pub struct BackgroundTasksSignal(pub ReadSignal<Vec<BackgroundTask>>);
#[derive(Copy, Clone)]
pub struct SetBackgroundTasksSignal(pub WriteSignal<Vec<BackgroundTask>>);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    pub title: String,
    /// Project display name; empty string == general (project-less) thread.
    pub project_name: String,
    /// Last activity. Older records stored it as a string: a numeric one
    /// (`"1700000000000"`) keeps its value, anything else (`"now"`) reads as
    /// the epoch, i.e. "unknown", and sorts last.
    #[serde(deserialize_with = "bruhs_models::time::deserialize_legacy")]
    pub updated_at: EpochMs,
    /// Per-thread working directory for the agent. `None` for general threads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_path: Option<String>,
    /// Original project folder when the agent's working directory moves to a worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_settings_root: Option<String>,
    /// Provider session id captured from the stream, sent back as `resume`
    /// so later turns keep the conversation context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Provider that opened the saved session, even if a later turn failed to start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_provider: Option<AgentProvider>,
    /// The next turn starts a new provider session. A rewind sets this so
    /// the removed turns are not resumed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fresh_session: bool,
    /// Branch the project was on when the last turn started (sidebar).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Model id of the last turn, for the sidebar's provider mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Explicit choice for the next turn, independent of the saved session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer_model: Option<String>,
    /// Pinned threads stay at the top of the sidebar (⌘⇧P).
    #[serde(default)]
    pub pinned: bool,
    /// Manually settled (⌘⇧S): folds under "Settled" until new activity.
    #[serde(default)]
    pub settled: bool,
    /// Spot in the pinned list. Missing means "not dragged", which sorts
    /// above arranged pins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_rank: Option<i64>,
    /// Spot in the active list. Missing sorts above arranged threads.
    /// Settling clears it so the thread returns to the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_rank: Option<i64>,
    /// Hidden until this local instant. A thread that needs an answer
    /// comes back early without clearing the instant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snoozed_until_ms: Option<i64>,
    /// Local goal for this thread. It stays until `/goal clear`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<bruhs_models::logic::commands::ThreadGoal>,
    /// Worktree this thread runs in, once one was created or reused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_path: Option<String>,
    /// Canonical URL of the pull request this worktree was opened to review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_pull: Option<String>,
    /// Native reasoning effort stamped on the last turn. `None` keeps the CLI default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The thread has a place and keeps running there. A failed worktree
    /// create leaves this false so the next send can try again.
    #[serde(default, skip_serializing_if = "is_false")]
    pub run_locked: bool,
    /// Id of the thread's role, when an agent started it with one. Its
    /// effort, access and instructions come from the role each turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Stamp of the role instructions its session started with
    /// (`roles::instructions_stamp`). A session keeps those, so when they
    /// differ from the thread's now, its next turn starts a new session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions_stamp: Option<String>,
    /// The earlier conversation of a thread imported without a session
    /// (a Cursor chat). Sent with each turn until the thread has a
    /// session, then dropped; see `portable::with_import_context`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_context: Option<String>,
    /// `imports::import_key(source, id)` of the export chat this thread
    /// came from, so the Export file tab doesn't offer it again (D8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_key: Option<String>,
    /// When the thread was archived. An archived thread keeps its record,
    /// messages and draft but leaves the sidebar and the agents' thread
    /// list; it lives in [`ArchivedThreadsSignal`] until restored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<EpochMs>,
}

impl Thread {
    /// A fresh thread with no session, last active at `now`.
    pub fn new(
        title: String,
        project_name: String,
        project_path: Option<String>,
        now: EpochMs,
    ) -> Self {
        Self {
            id: bruhs_models::Uuid::new_v4().to_string(),
            title,
            project_name,
            updated_at: now,
            project_path,
            project_settings_root: None,
            session_id: None,
            session_provider: None,
            fresh_session: false,
            branch: None,
            model: None,
            composer_model: None,
            pinned: false,
            settled: false,
            pin_rank: None,
            active_rank: None,
            snoozed_until_ms: None,
            goal: None,
            worktree_path: None,
            linked_pull: None,
            effort: None,
            run_locked: false,
            role: None,
            instructions_stamp: None,
            import_context: None,
            import_key: None,
            archived_at: None,
        }
    }

    pub fn selected_model(&self) -> Option<&str> {
        self.composer_model
            .as_deref()
            .filter(|model| !model.is_empty())
            .or_else(|| self.model.as_deref().filter(|model| !model.is_empty()))
    }

    pub fn saved_session_provider(&self) -> Option<AgentProvider> {
        self.session_id.as_deref().filter(|id| !id.is_empty())?;
        self.session_provider.or_else(|| {
            self.model
                .as_deref()
                .filter(|model| !model.is_empty())
                .map(AgentProvider::for_model)
        })
    }

    pub fn restart_session(&mut self) {
        self.session_id = None;
        self.session_provider = None;
        self.fresh_session = true;
    }

    pub fn settings_folder(&self) -> Option<&str> {
        self.project_settings_root
            .as_deref()
            .filter(|path| !path.is_empty())
            .or(self.project_path.as_deref().filter(|path| !path.is_empty()))
    }

    pub fn use_worktree(&mut self, path: String) {
        if self.project_settings_root.is_none() {
            self.project_settings_root = self.project_path.clone();
        }
        self.worktree_path = Some(path.clone());
        self.project_path = Some(path);
    }

    pub fn new_in_same_project(&self) -> Thread {
        let mut thread = Thread::new(
            "New thread".into(),
            self.project_name.clone(),
            self.project_path.clone(),
            now_epoch_ms(),
        );
        thread.project_settings_root = self.project_settings_root.clone();
        thread
    }

    /// Moving a conversation to another folder starts a session carrying its history.
    pub fn set_project(&mut self, name: String, path: Option<String>, context: Option<String>) {
        if self.project_name == name && self.project_path == path {
            return;
        }
        self.project_name = name;
        self.project_path = path;
        self.project_settings_root = None;
        self.restart_session();
        self.branch = None;
        self.worktree_path = None;
        self.linked_pull = None;
        self.run_locked = false;
        self.instructions_stamp = None;
        self.import_context = context.or_else(|| self.import_context.take());
    }

    /// True while the thread still carries a placeholder title, so the first
    /// prompt can name it.
    pub fn is_default_title(&self) -> bool {
        matches!(
            self.title.as_str(),
            "New thread" | "New session" | "New chat" | ""
        )
    }

    /// When the thread was last active, if known (legacy rows are not).
    pub fn last_active(&self) -> Option<EpochMs> {
        (self.updated_at != EpochMs::UNIX_EPOCH).then_some(self.updated_at)
    }
}

/// The browser clock as an [`EpochMs`]. `Date.now()` is always a finite,
/// in-range number; the epoch stands in if a broken host says otherwise.
pub fn now_epoch_ms() -> EpochMs {
    EpochMs::from_f64_floor(js_sys::Date::now()).unwrap_or(EpochMs::UNIX_EPOCH)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCallInfo {
    pub id: String,
    pub tool: String,
    pub input: serde_json::Value,
    pub output: Option<String>,
    pub is_error: bool,
    #[serde(default)]
    pub started_at_ms: Option<f64>,
    #[serde(default)]
    pub ended_at_ms: Option<f64>,
}

/// One ordered piece of an assistant message, in arrival order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum MessagePart {
    Text(String),
    Thinking(String),
    ToolCall(ToolCallInfo),
}

/// Billed tokens of the turn, plus how full the context window is after it.
/// See [`bruhs_models::api::UsageInfo`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageInfo {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_creation_tokens: u64,
    /// `None` on rows saved before the window was reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
}

impl UsageInfo {
    /// Tokens in the context window after this turn.
    pub fn window(&self) -> u64 {
        bruhs_models::logic::compact::window_tokens(
            self.context_tokens,
            self.input_tokens,
            self.cache_read_tokens,
            self.cache_creation_tokens,
        )
    }
}

/// Where a message is in its life.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MessageStatus {
    /// The assistant is still producing it.
    Streaming,
    /// Nothing more will arrive. `at_ms` is when it finished; `None` for
    /// records that never said (older rows, an answer cut off by a reload).
    Finished { at_ms: Option<f64> },
    /// The user stopped the turn before it finished, at `at_ms`. A turn
    /// that failed reads as failed instead, as on desktop. Rows saved before
    /// stops were recorded read as finished.
    Stopped { at_ms: Option<f64> },
}

impl MessageStatus {
    pub fn is_streaming(self) -> bool {
        matches!(self, Self::Streaming)
    }

    pub fn is_stopped(self) -> bool {
        matches!(self, Self::Stopped { .. })
    }

    /// When the message finished or was stopped, if it has and the time is
    /// known.
    pub fn finished_at_ms(self) -> Option<f64> {
        match self {
            Self::Streaming => None,
            Self::Finished { at_ms } | Self::Stopped { at_ms } => at_ms,
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// One chat message. `parts` is the only copy of its content; the flat
/// `content` / `thinking` / `tool_calls` fields of legacy structured records
/// and recovery exports are derived from it (see [`MessageRecord`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "MessageRecord", into = "MessageRecord")]
pub struct AgentMessage {
    pub id: String,
    pub role: Role,
    pub status: MessageStatus,
    pub usage: Option<UsageInfo>,
    /// Unix epoch milliseconds when this message started. For user messages
    /// this is send time; for assistant messages, the moment the placeholder
    /// was inserted / streaming began.
    pub started_at_ms: Option<f64>,
    /// Model id responsible for this assistant message, captured at submit.
    pub model: Option<String>,
    /// Ordered content, in arrival order.
    pub parts: Vec<MessagePart>,
    /// Terminal error for this turn (stream error or provider `is_error`).
    pub error: Option<String>,
    /// Files sent with this message. Empty for older records.
    pub files: Vec<UploadedFile>,
    /// Git tree of this thread's worktree at send time. Absent for a
    /// checkout thread, an old message, or a snapshot that failed.
    pub checkpoint: Option<String>,
}

/// The legacy structured shape of an [`AgentMessage`], unchanged from before the
/// message had a status and a single copy of its content: `is_streaming` +
/// `completed_at_ms`, and flat `content` / `thinking` / `tool_calls` next to
/// `parts`. Recovery and the structured fallback retain that compatibility.
/// Versioned JSON storage envelopes write ordered parts once instead.
/// Loading accepts records without `parts` (the oldest ones), whose parts
/// are rebuilt in the order the old renderer showed them: thinking, text,
/// tools.
#[derive(Serialize, Deserialize)]
struct MessageRecord {
    id: String,
    /// Read leniently: an unknown role is shown as the assistant's.
    role: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    tool_calls: Vec<ToolCallInfo>,
    #[serde(default)]
    is_streaming: bool,
    #[serde(default)]
    thinking: String,
    #[serde(default)]
    usage: Option<UsageInfo>,
    #[serde(default)]
    started_at_ms: Option<f64>,
    #[serde(default)]
    completed_at_ms: Option<f64>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    parts: Vec<MessagePart>,
    #[serde(default)]
    error: Option<String>,
    /// The user stopped this turn. Absent on rows saved before stops were
    /// recorded, which read as finished.
    #[serde(default, skip_serializing_if = "is_false")]
    stopped: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<UploadedFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checkpoint: Option<String>,
}

impl From<MessageRecord> for AgentMessage {
    fn from(record: MessageRecord) -> Self {
        let parts = if record.parts.is_empty() {
            let mut parts = Vec::new();
            if !record.thinking.is_empty() {
                parts.push(MessagePart::Thinking(record.thinking));
            }
            if !record.content.is_empty() {
                parts.push(MessagePart::Text(record.content));
            }
            parts.extend(record.tool_calls.into_iter().map(MessagePart::ToolCall));
            parts
        } else {
            record.parts
        };
        Self {
            id: record.id,
            role: Role::parse_lossy(&record.role),
            // A record saved mid-stream says so even if it also has a time,
            // and an error outranks a stop (never written together).
            status: if record.is_streaming {
                MessageStatus::Streaming
            } else if record.stopped && record.error.is_none() {
                MessageStatus::Stopped {
                    at_ms: record.completed_at_ms,
                }
            } else {
                MessageStatus::Finished {
                    at_ms: record.completed_at_ms,
                }
            },
            usage: record.usage,
            started_at_ms: record.started_at_ms,
            model: record.model,
            parts,
            error: record.error,
            files: record.files,
            checkpoint: record.checkpoint.filter(|tree| !tree.is_empty()),
        }
    }
}

impl From<AgentMessage> for MessageRecord {
    fn from(message: AgentMessage) -> Self {
        let content = message.text();
        let thinking = message.thinking();
        let tool_calls = message.tool_calls_iter().cloned().collect();
        Self {
            id: message.id,
            role: message.role.as_str().to_string(),
            content,
            tool_calls,
            is_streaming: message.status.is_streaming(),
            thinking,
            usage: message.usage,
            started_at_ms: message.started_at_ms,
            completed_at_ms: message.status.finished_at_ms(),
            model: message.model,
            parts: message.parts,
            stopped: message.status.is_stopped(),
            error: message.error,
            files: message.files,
            checkpoint: message.checkpoint.filter(|tree| !tree.is_empty()),
        }
    }
}

impl AgentMessage {
    pub fn user(text: String, now_ms: f64) -> Self {
        Self {
            id: bruhs_models::Uuid::new_v4().to_string(),
            role: Role::User,
            status: MessageStatus::Finished {
                at_ms: Some(now_ms),
            },
            usage: None,
            started_at_ms: Some(now_ms),
            model: None,
            parts: vec![MessagePart::Text(text)],
            error: None,
            files: Vec::new(),
            checkpoint: None,
        }
    }

    pub fn user_with_files(text: String, now_ms: f64, files: Vec<UploadedFile>) -> Self {
        let mut message = Self::user(text, now_ms);
        message.files = files;
        message
    }

    pub fn assistant_placeholder(model: String, now_ms: f64) -> Self {
        Self {
            id: bruhs_models::Uuid::new_v4().to_string(),
            role: Role::Assistant,
            status: MessageStatus::Streaming,
            usage: None,
            started_at_ms: Some(now_ms),
            model: Some(model),
            parts: vec![],
            error: None,
            files: Vec::new(),
            checkpoint: None,
        }
    }

    /// A finished assistant message that is just `text` (local notes such as
    /// `/help`).
    pub fn assistant_note(id: String, text: String, now_ms: f64) -> Self {
        Self {
            id,
            role: Role::Assistant,
            status: MessageStatus::Finished {
                at_ms: Some(now_ms),
            },
            usage: None,
            started_at_ms: Some(now_ms),
            model: None,
            parts: vec![MessagePart::Text(text)],
            error: None,
            files: Vec::new(),
            checkpoint: None,
        }
    }

    pub fn is_streaming(&self) -> bool {
        self.status.is_streaming()
    }

    /// End this reply's turn at `now_ms`: `stopped` when the user stopped it,
    /// `error` when it failed. An error the reply already holds stays, and a
    /// failed turn reads as failed, not stopped, as on desktop.
    pub fn finish(&mut self, now_ms: f64, stopped: bool, error: Option<String>) {
        if self.error.is_none() {
            self.error = error;
        }
        let at_ms = Some(now_ms);
        self.status = if stopped && self.error.is_none() {
            MessageStatus::Stopped { at_ms }
        } else {
            MessageStatus::Finished { at_ms }
        };
    }

    /// The user stopped this turn, and it did not fail.
    pub fn was_stopped(&self) -> bool {
        self.status.is_stopped() && self.error.is_none()
    }

    pub(crate) fn is_legacy_error_text(&self, text: &str) -> bool {
        self.role != Role::User
            && bruhs_models::logic::text::is_legacy_agent_error_text(text, self.error.as_deref())
    }

    /// All text parts concatenated.
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| match p {
                MessagePart::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    /// All thinking parts concatenated.
    pub fn thinking(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| match p {
                MessagePart::Thinking(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    pub fn tool_calls_iter(&self) -> impl Iterator<Item = &ToolCallInfo> {
        self.parts.iter().filter_map(|p| match p {
            MessagePart::ToolCall(c) => Some(c),
            _ => None,
        })
    }
}

/// A background shell the agent started, as `/api/tasks/stream` reports it.
pub use bruhs_models::api::BackgroundTask;

#[derive(Debug, Clone, Default)]
pub struct QuestionDraft {
    pub answers: Vec<QuestionAnswer>,
    pub position: usize,
    pub collapsed_question: Option<usize>,
    pub uploads: Vec<QuestionFileOffer>,
}

#[derive(Clone, Debug)]
pub struct QuestionFileOffer {
    pub upload: bruhs_models::api::QuestionUpload,
    pub size: u64,
    pub phase: crate::components::file_attachments::OfferPhase,
    pub bytes: Option<std::sync::Arc<[u8]>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PermissionRequest {
    pub id: String,
    pub tool: String,
    pub input: serde_json::Value,
    #[serde(default)]
    pub can_answer: bool,
    #[serde(default)]
    pub can_attach: bool,
    #[serde(skip)]
    pub question_draft: Option<ArcRwSignal<QuestionDraft>>,
    /// The thread whose turn asks. Empty until the turn that received the
    /// request stamps it.
    #[serde(default)]
    pub thread_id: String,
}

/// Permission requests running turns are waiting on, oldest first, at most
/// one per id. A provider can ask for several at once, and several threads
/// can run at once; each request is answered and cleared by its own id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PendingPermissions(Vec<PermissionRequest>);

impl PendingPermissions {
    /// Add `request`, or replace the one with the same id in place.
    pub fn insert(&mut self, mut request: PermissionRequest) {
        let existing = self.0.iter_mut().find(|prior| prior.id == request.id);
        if request.can_answer {
            request.question_draft = existing
                .as_deref()
                .filter(|prior| {
                    prior.thread_id == request.thread_id && prior.input == request.input
                })
                .and_then(|prior| prior.question_draft.clone())
                .or_else(|| {
                    questions(&request.input).map(|questions| {
                        ArcRwSignal::new(QuestionDraft {
                            answers: vec![QuestionAnswer::default(); questions.len()],
                            ..QuestionDraft::default()
                        })
                    })
                });
        }
        match existing {
            Some(slot) => *slot = request,
            None => self.0.push(request),
        }
    }

    /// Remove the request `id`; `false` if there was none.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|r| r.id != id);
        self.0.len() != before
    }

    /// The request `thread_id` should ask about now (its oldest).
    pub fn first_for(&self, thread_id: &str) -> Option<&PermissionRequest> {
        self.0.iter().find(|r| r.thread_id == thread_id)
    }

    /// Whether a turn of `thread_id` is waiting on the user.
    pub fn has_for(&self, thread_id: &str) -> bool {
        self.first_for(thread_id).is_some()
    }

    /// The threads waiting on the user, in the order they first asked.
    pub fn threads(&self) -> Vec<String> {
        let mut threads: Vec<String> = Vec::new();
        for request in &self.0 {
            if !threads.contains(&request.thread_id) {
                threads.push(request.thread_id.clone());
            }
        }
        threads
    }

    /// Drop the requests of `thread_id`: its turn ended.
    pub fn clear_thread(&mut self, thread_id: &str) {
        self.0.retain(|r| r.thread_id != thread_id);
    }
}

/// App-wide [`PendingPermissions`].
#[derive(Copy, Clone)]
pub struct PendingPermissionsSignal(pub RwSignal<PendingPermissions>);

/// Request metadata only. Private input stays in its mounted form, never app state.
#[derive(Copy, Clone)]
pub struct PendingSecretsSignal(pub RwSignal<Vec<bruhs_models::secrets::SecretRequest>>);

/// Threads whose last turn finished while another thread was active.
#[derive(Copy, Clone)]
pub struct UnreadThreads(pub RwSignal<HashSet<String>>);

/// One-line notice shown near the composer (e.g. "A turn is already
/// running in another thread"). Cleared by the next successful submit.
/// [`ThreadNotice::flash`] shows a confirmation for a moment; any newer
/// notice cancels that flash's reset, so it is never wiped early.
#[derive(Copy, Clone)]
pub struct ThreadNotice {
    text: RwSignal<Option<String>>,
    reset: crate::ui::ResetTimer,
}

impl ThreadNotice {
    /// How long a flashed confirmation stays.
    pub const FLASH_MS: u32 = 2_000;

    pub fn new() -> Self {
        Self {
            text: RwSignal::new(None),
            reset: crate::ui::ResetTimer::new(),
        }
    }

    /// The notice showing now (tracked).
    pub fn get(self) -> Option<String> {
        self.text.get()
    }

    /// Show `notice` until something replaces it (`None` clears it).
    pub fn set(self, notice: Option<String>) {
        self.reset.cancel();
        self.text.try_set(notice);
    }

    /// Show `notice` for [`Self::FLASH_MS`].
    pub fn flash(self, notice: impl Into<String>) {
        self.text.try_set(Some(notice.into()));
        let text = self.text;
        self.reset.after(Self::FLASH_MS, move || {
            text.try_set(None);
        });
    }
}

impl Default for ThreadNotice {
    fn default() -> Self {
        Self::new()
    }
}

/// Prompts waiting for their thread's running turn to finish.
#[derive(Copy, Clone)]
pub struct PromptQueueSignal(pub RwSignal<crate::queue::PromptQueue>);

/// Threads whose queued messages stay put: after Interrupt there, or a
/// reload, until Resume or a new send in that thread. Each thread is held on
/// its own, so pausing one leaves the others draining.
#[derive(Copy, Clone)]
pub struct QueueHolds(RwSignal<std::collections::BTreeSet<String>>);

impl QueueHolds {
    fn new(held: impl IntoIterator<Item = String>) -> Self {
        Self(RwSignal::new(held.into_iter().collect()))
    }

    /// Pause `thread_id`'s queue.
    pub fn hold(self, thread_id: &str) {
        if !self.is_held_untracked(thread_id) {
            self.0.update(|held| {
                held.insert(thread_id.to_string());
            });
        }
    }

    /// Let `thread_id`'s queue drain again.
    pub fn resume(self, thread_id: &str) {
        if self.is_held_untracked(thread_id) {
            self.0.update(|held| {
                held.remove(thread_id);
            });
        }
    }

    /// Whether `thread_id`'s queue is paused. Tracks every hold.
    pub fn is_held(self, thread_id: &str) -> bool {
        self.0.with(|held| held.contains(thread_id))
    }

    pub fn is_held_untracked(self, thread_id: &str) -> bool {
        self.0.with_untracked(|held| held.contains(thread_id))
    }
}

/// The composer draft. Shared so ⌘S (stash) and the palette can reach it.
#[derive(Copy, Clone)]
pub struct ComposerDraft(pub RwSignal<String>);

/// Inline context chips for [`ComposerDraft`]. Labels live in the draft.
#[derive(Copy, Clone)]
pub struct ComposerChips(pub RwSignal<Vec<bruhs_models::logic::context_chip::ContextChip>>);

/// Set while a chip insert replaces the draft, so the composer does not
/// retarget those chips a second time.
#[derive(Copy, Clone)]
pub struct ChipRetargetGuard(pub StoredValue<bool>);

/// Stashed prompts (⌘S), persisted as `bruhs.promptStash`.
#[derive(Copy, Clone)]
pub struct PromptStashSignal(pub RwSignal<crate::stash::PromptStash>);

/// Open state of the composer's stash menu.
#[derive(Copy, Clone)]
pub struct StashMenuOpen(pub RwSignal<bool>);

/// Make `id` the active thread and load its transcript: from its running
/// turn when it has one, otherwise from IndexedDB.
pub fn activate_thread(
    history: crate::thread_history::ThreadHistory,
    active: ReadSignal<Option<String>>,
    id: String,
    set_active: ActiveThreadWriter,
    set_messages: WriteSignal<Vec<AgentMessage>>,
    turns: Turns,
    unread: RwSignal<HashSet<String>>,
) {
    set_active.set(Some(id.clone()));
    unread.update(|s| {
        s.remove(&id);
    });
    history.load(id, active, set_messages, turns);
}

/// Start a thread in the current conversation's optional project.
pub fn new_thread_in_context() {
    let threads = expect_context::<ThreadsSignal>().0;
    let active = expect_context::<ActiveThreadId>().0;
    let thread = active
        .get_untracked()
        .and_then(|id| {
            threads.with_untracked(|rows| {
                rows.iter()
                    .find(|thread| thread.id == id)
                    .map(Thread::new_in_same_project)
            })
        })
        .unwrap_or_else(|| Thread::new("New thread".into(), String::new(), None, now_epoch_ms()));
    insert_thread(
        expect_context(),
        expect_context::<SetThreadsSignal>().0,
        expect_context::<SetActiveThreadId>().0,
        expect_context::<SetMessagesSignal>().0,
        thread,
    );
}

/// Toggle a thread's pin and persist it. Returns the new state.
pub fn toggle_pinned(
    catalog: crate::thread_catalog::ThreadCatalog,
    set_threads: WriteSignal<Vec<Thread>>,
    id: &str,
) -> Option<bool> {
    let mut now = None;
    set_threads.update(|ts| {
        if let Some(t) = ts.iter_mut().find(|t| t.id == id) {
            let original = t.clone();
            super::set_pinned(t, !t.pinned);
            now = Some(t.pinned);
            catalog.persist(Some(original), t.clone());
        }
    });
    now
}

/// Toggle a thread's manual "settled" state; settling also clears unread.
/// Returns the new state.
pub fn toggle_settled(
    catalog: crate::thread_catalog::ThreadCatalog,
    set_threads: WriteSignal<Vec<Thread>>,
    unread: RwSignal<std::collections::HashSet<String>>,
    id: &str,
) -> Option<bool> {
    let mut now = None;
    set_threads.update(|ts| {
        if let Some(t) = ts.iter_mut().find(|t| t.id == id) {
            let original = t.clone();
            super::set_settled(t, !t.settled);
            now = Some(t.settled);
            catalog.persist(Some(original), t.clone());
        }
    });
    if now == Some(true) {
        unread.update(|s| {
            s.remove(id);
        });
    }
    now
}

/// Global thread-title instructions plus an optional line per project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleInstructions {
    #[serde(default)]
    pub global: String,
    #[serde(default)]
    pub by_project: BTreeMap<String, String>,
    #[serde(default)]
    pub by_folder: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleProject {
    pub name: String,
    pub path: Option<String>,
}

impl TitleProject {
    pub fn from_thread(thread: &Thread) -> Option<Self> {
        let path = thread.settings_folder();
        (path.is_some() || !thread.project_name.is_empty()).then(|| Self {
            name: thread.project_name.clone(),
            path: path.map(str::to_owned),
        })
    }

    pub fn key(&self) -> &str {
        self.path.as_deref().unwrap_or(&self.name)
    }
}

impl TitleInstructions {
    pub fn project_text(&self, path: Option<&str>, name: &str) -> &str {
        path.and_then(|path| self.by_folder.get(path))
            .or_else(|| self.by_project.get(name))
            .map(String::as_str)
            .unwrap_or_default()
    }

    pub fn set_project_text(&mut self, project: &TitleProject, text: String) {
        if let Some(path) = &project.path {
            // An explicit empty override suppresses previously saved name-based rules.
            if text.is_empty() && !self.by_project.contains_key(&project.name) {
                self.by_folder.remove(path);
            } else {
                self.by_folder.insert(path.clone(), text);
            }
        } else if text.trim().is_empty() {
            self.by_project.remove(&project.name);
        } else {
            self.by_project.insert(project.name.clone(), text);
        }
    }

    pub fn for_thread(&self, thread: &Thread) -> String {
        let project = self.project_text(thread.settings_folder(), &thread.project_name);
        [self.global.trim(), project.trim()]
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Copy, Clone)]
pub struct TitleInstructionsSignal(pub RwSignal<TitleInstructions>);

/// Folds and the Working-section switch. One copy for the sidebar, the
/// shell's keyboard order, and Settings.
#[derive(Copy, Clone)]
pub struct SidebarChrome {
    pub working_open: RwSignal<bool>,
    pub snoozed_open: RwSignal<bool>,
    pub settled_open: RwSignal<bool>,
    /// On unless the device has saved `"0"`.
    pub working_section: RwSignal<bool>,
}

/// Something the five-second Undo notification can put back.
#[derive(Clone, Debug)]
pub struct UndoEntry {
    pub message: String,
    pub restore: UndoRestore,
}

#[derive(Clone, Debug)]
pub enum UndoRestore {
    Thread(Box<Thread>),
    Draft {
        text: String,
        chips: Vec<bruhs_models::logic::context_chip::ContextChip>,
    },
}

/// In-memory undo. A newer action replaces the previous one.
#[derive(Copy, Clone)]
pub struct SidebarUndo {
    entry: RwSignal<Option<(u32, UndoEntry)>>,
    generation: RwSignal<u32>,
    reset: crate::ui::ResetTimer,
}

impl SidebarUndo {
    pub fn new() -> Self {
        Self {
            entry: RwSignal::new(None),
            generation: RwSignal::new(0),
            reset: crate::ui::ResetTimer::new(),
        }
    }

    pub fn current(self) -> Option<UndoEntry> {
        self.entry.get().map(|(_, entry)| entry)
    }

    pub fn push(self, entry: UndoEntry) {
        let generation = self.generation.get_untracked().wrapping_add(1);
        self.generation.set(generation);
        self.entry.set(Some((generation, entry)));
        let stored = self.entry;
        let delay = u32::try_from(bruhs_models::logic::sidebar::UNDO_MS).unwrap_or(5_000);
        self.reset.after(delay, move || {
            stored.update(|current| {
                if current.as_ref().is_some_and(|(id, _)| *id == generation) {
                    *current = None;
                }
            });
        });
    }

    pub fn take(self) -> Option<UndoEntry> {
        self.reset.cancel();
        self.entry
            .try_update(|current| current.take().map(|(_, entry)| entry))
            .flatten()
    }
}

impl Default for SidebarUndo {
    fn default() -> Self {
        Self::new()
    }
}

/// First line of the prompt, capped at 48 characters, for auto-naming a
/// thread that still has its placeholder title.
pub fn auto_title(prompt: &str) -> String {
    // A message from another thread's agent is named after what it says.
    let prompt = bruhs_models::thread_link::delivery_body(prompt);
    let first = prompt.trim().lines().next().unwrap_or("").trim();
    crate::format::truncate_chars(first, 48)
}

/// Create a thread, make it active with an empty transcript, and persist it.
/// Returns the new id. `project_name` empty == general thread.
pub fn create_thread(
    catalog: crate::thread_catalog::ThreadCatalog,
    set_threads: WriteSignal<Vec<Thread>>,
    set_active: ActiveThreadWriter,
    set_messages: WriteSignal<Vec<AgentMessage>>,
    project_name: String,
    project_path: Option<String>,
) -> String {
    let thread = Thread::new(
        "New thread".to_string(),
        project_name,
        project_path,
        now_epoch_ms(),
    );
    insert_thread(catalog, set_threads, set_active, set_messages, thread)
}

pub(crate) fn insert_thread(
    catalog: crate::thread_catalog::ThreadCatalog,
    set_threads: WriteSignal<Vec<Thread>>,
    set_active: ActiveThreadWriter,
    set_messages: WriteSignal<Vec<AgentMessage>>,
    thread: Thread,
) -> String {
    let id = thread.id.clone();
    set_threads.update(|ts| ts.insert(0, thread.clone()));
    set_active.set(Some(id.clone()));
    set_messages.set(vec![]);
    catalog.persist(None, thread);
    id
}

/// Threads, the visible transcript, the running turn and the composer's
/// shared state (draft, queue, stash).
pub(super) fn provide() {
    let (threads, set_threads) = signal(Vec::<Thread>::new());
    let (active_thread_id, set_active_thread_id) = signal(Option::<String>::None);
    let (messages, set_messages) = signal(Vec::<AgentMessage>::new());
    let (is_streaming, set_is_streaming) = signal(false);
    let (tasks, set_tasks) = signal(Vec::<BackgroundTask>::new());

    // A saved choice follows its thread. Only threads without a choice or a
    // previous turn follow the starting model.
    let crate::state::SetCurrentModel(set_current_model) =
        expect_context::<crate::state::SetCurrentModel>();
    let crate::state::NewThreadModel(new_thread_model) =
        expect_context::<crate::state::NewThreadModel>();
    let active_model = Memo::new(move |_| {
        let id = active_thread_id.get()?;
        threads.with(|ts| {
            ts.iter()
                .find(|t| t.id == id)?
                .selected_model()
                .map(str::to_owned)
        })
    });
    Effect::new(move |_| {
        let model = active_model.get().unwrap_or_else(|| new_thread_model.get());
        set_current_model.set(model);
    });

    // Kept as its own signal for the many readers that only care about the
    // thread on screen. `Turns` is the truth; this follows it.
    let turns = Turns::new();
    Effect::new(move |_| {
        let here = active_thread_id.with(|id| id.as_deref().is_some_and(|id| turns.is_running(id)));
        if is_streaming.get_untracked() != here {
            set_is_streaming.set(here);
        }
    });
    // Queued prompts survive a reload; they are sent when their thread is idle.
    let prompt_queue = RwSignal::new(
        load_json_pref::<crate::queue::PromptQueue>("bruhs.promptQueue").unwrap_or_default(),
    );
    Effect::new(move |_| prompt_queue.with(|q| save_json_pref("bruhs.promptQueue", q)));
    // A reload is a restart: each thread's queued rows wait for Resume or
    // the next send there.
    provide_context(QueueHolds::new(prompt_queue.with_untracked(|queue| {
        queue
            .thread_ids()
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
    })));
    let prompt_stash = RwSignal::new(
        load_json_pref::<crate::stash::PromptStash>("bruhs.promptStash").unwrap_or_default(),
    );
    Effect::new(move |_| prompt_stash.with(|s| save_json_pref("bruhs.promptStash", s)));

    provide_context(ThreadsSignal(threads));
    provide_context(ArchivedThreadsSignal(RwSignal::new(Vec::new())));
    provide_context(SetThreadsSignal(set_threads));
    provide_context(ActiveThreadId(active_thread_id));
    provide_context(SetActiveThreadId(ActiveThreadWriter {
        active: active_thread_id,
        set_active: set_active_thread_id,
        drafts: Drafts::provide(active_thread_id),
    }));
    provide_context(MessagesSignal(messages));
    provide_context(SetMessagesSignal(set_messages));
    provide_context(IsStreaming(is_streaming));
    provide_context(PromptSuggestionTurn(RwSignal::new(None)));
    provide_context(turns);
    provide_context(BackgroundTasksSignal(tasks));
    provide_context(SetBackgroundTasksSignal(set_tasks));
    provide_context(PendingPermissionsSignal(RwSignal::new(
        PendingPermissions::default(),
    )));
    provide_context(PendingSecretsSignal(RwSignal::new(Vec::new())));
    provide_context(UnreadThreads(RwSignal::new(HashSet::<String>::new())));
    provide_context(ThreadNotice::new());
    provide_context(PromptQueueSignal(prompt_queue));
    provide_context(PromptStashSignal(prompt_stash));
    provide_context(StashMenuOpen(RwSignal::new(false)));

    let working_section =
        RwSignal::new(load_pref("bruhs.sidebarWorkingSection").as_deref() != Some("0"));
    let working_open = RwSignal::new(load_pref("bruhs.sidebarWorkingOpen").as_deref() == Some("1"));
    let snoozed_open = RwSignal::new(load_pref("bruhs.sidebarSnoozedOpen").as_deref() == Some("1"));
    let settled_open = RwSignal::new(load_pref("bruhs.sidebarSettledOpen").as_deref() == Some("1"));
    Effect::new(move |_| {
        save_pref(
            "bruhs.sidebarWorkingSection",
            if working_section.get() { "1" } else { "0" },
        );
    });
    Effect::new(move |_| {
        save_pref(
            "bruhs.sidebarWorkingOpen",
            if working_open.get() { "1" } else { "0" },
        );
    });
    Effect::new(move |_| {
        save_pref(
            "bruhs.sidebarSnoozedOpen",
            if snoozed_open.get() { "1" } else { "0" },
        );
    });
    Effect::new(move |_| {
        save_pref(
            "bruhs.sidebarSettledOpen",
            if settled_open.get() { "1" } else { "0" },
        );
    });
    provide_context(SidebarChrome {
        working_open,
        snoozed_open,
        settled_open,
        working_section,
    });
    let title_instructions = RwSignal::new(
        load_json_pref::<TitleInstructions>("bruhs.threadTitleInstructions").unwrap_or_default(),
    );
    Effect::new(move |_| {
        title_instructions.with(|value| save_json_pref("bruhs.threadTitleInstructions", value));
    });
    provide_context(TitleInstructionsSignal(title_instructions));
    provide_context(SidebarUndo::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_model_pick_keeps_the_model_and_session_from_the_last_turn() {
        let raw = serde_json::json!({
            "id": "t1",
            "title": "Existing conversation",
            "project_name": "",
            "updated_at": 1_700_000_000_000_i64,
            "session_id": "claude-session",
            "model": "claude-sonnet-4-6",
        });
        let mut thread: Thread = serde_json::from_value(raw).unwrap();
        assert_eq!(thread.selected_model(), Some("claude-sonnet-4-6"));
        thread.composer_model = Some("gpt-5.5".into());
        let saved = serde_json::to_value(thread).unwrap();
        let mut reopened: Thread = serde_json::from_value(saved).unwrap();
        assert_eq!(reopened.selected_model(), Some("gpt-5.5"));
        assert_eq!(reopened.model.as_deref(), Some("claude-sonnet-4-6"));
        assert_eq!(reopened.session_id.as_deref(), Some("claude-session"));
        reopened.session_provider = reopened.saved_session_provider();
        reopened.model = Some("gpt-5.5".into());
        assert_eq!(
            reopened.saved_session_provider(),
            Some(AgentProvider::Claude)
        );
    }

    #[test]
    fn thread_records_without_a_key_still_read() {
        let before = serde_json::json!({
            "id": "t1",
            "title": "Old chat",
            "project_name": "",
            "updated_at": 1_700_000_000_000_i64,
            "import_context": "# Old chat",
        });
        let thread: Thread = serde_json::from_value(before).unwrap();
        assert_eq!(thread.import_key, None);
        assert_eq!(thread.import_context.as_deref(), Some("# Old chat"));
        let json = serde_json::to_value(&thread).unwrap();
        assert!(json.get("import_key").is_none(), "{json}");
        let mut keyed = thread;
        keyed.import_key = Some("chatgpt:abc".into());
        let json = serde_json::to_value(&keyed).unwrap();
        assert_eq!(json["import_key"], "chatgpt:abc");
        assert_eq!(serde_json::from_value::<Thread>(json).unwrap(), keyed);
        let fresh = Thread::new("New".into(), String::new(), None, EpochMs::UNIX_EPOCH);
        assert_eq!(fresh.import_key, None);
    }

    #[test]
    fn changing_project_retains_thread_identity_and_carries_history() {
        let mut thread = Thread::new(
            "Design discussion".into(),
            String::new(),
            None,
            EpochMs::UNIX_EPOCH,
        );
        let id = thread.id.clone();
        thread.session_id = Some("previous-session".into());
        thread.branch = Some("old-branch".into());
        thread.project_path = Some("/old".into());
        thread.use_worktree("/old/worktree".into());
        let saved = serde_json::to_string(&thread).unwrap();
        let restored: Thread = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.settings_folder(), Some("/old"));
        thread.run_locked = true;
        thread.set_project(
            "Project".into(),
            Some("/project".into()),
            Some("Earlier discussion".into()),
        );
        assert_eq!(thread.id, id);
        assert_eq!(thread.settings_folder(), Some("/project"));
        assert_eq!(thread.title, "Design discussion");
        assert!(thread.session_id.is_none() && thread.fresh_session);
        assert!(thread.branch.is_none() && thread.worktree_path.is_none() && !thread.run_locked);
        assert_eq!(thread.import_context.as_deref(), Some("Earlier discussion"));

        thread.session_id = Some("current-session".into());
        thread.set_project(
            "Project".into(),
            Some("/project".into()),
            Some("Replacement".into()),
        );
        assert_eq!(thread.session_id.as_deref(), Some("current-session"));
        thread.set_project(String::new(), None, None);
        assert!(thread.project_name.is_empty() && thread.project_path.is_none());
        assert_eq!(thread.import_context.as_deref(), Some("Earlier discussion"));
    }

    #[test]
    fn each_threads_queue_is_held_on_its_own() {
        let owner = Owner::new();
        let holds = owner.with(|| QueueHolds::new(["a".to_string()]));
        assert!(holds.is_held_untracked("a") && !holds.is_held_untracked("b"));
        // Pausing one thread leaves the others draining.
        holds.hold("b");
        holds.resume("a");
        assert!(!holds.is_held_untracked("a") && holds.is_held_untracked("b"));
        // Holding or resuming twice changes nothing.
        holds.hold("b");
        holds.resume("a");
        holds.resume("b");
        assert!(!holds.is_held_untracked("a") && !holds.is_held_untracked("b"));
    }

    fn request(id: &str, tool: &str) -> PermissionRequest {
        request_in("t1", id, tool)
    }

    fn request_in(thread: &str, id: &str, tool: &str) -> PermissionRequest {
        PermissionRequest {
            id: id.into(),
            tool: tool.into(),
            input: serde_json::Value::Null,
            can_answer: false,
            can_attach: false,
            question_draft: None,
            thread_id: thread.into(),
        }
    }

    /// Several requests can be outstanding; answering or withdrawing one
    /// leaves the others, oldest first.
    #[test]
    fn pending_permissions_are_keyed_by_id_in_arrival_order() {
        let mut pending = PendingPermissions::default();
        pending.insert(request("a", "Bash"));
        pending.insert(request("b", "Edit"));
        pending.insert(request("a", "Write"));
        assert_eq!(pending.0.len(), 2);
        assert_eq!(
            pending.first_for("t1").map(|r| r.tool.as_str()),
            Some("Write")
        );
        assert!(!pending.remove("missing"));
        assert!(pending.remove("a"));
        assert_eq!(pending.first_for("t1").map(|r| r.id.as_str()), Some("b"));
        pending.clear_thread("t1");
        assert!(pending.threads().is_empty());
    }

    /// Threads run side by side, so each sees and clears only its own.
    #[test]
    fn pending_permissions_belong_to_the_thread_that_asked() {
        let mut pending = PendingPermissions::default();
        pending.insert(request_in("t1", "a", "Bash"));
        pending.insert(request_in("t2", "b", "Edit"));
        pending.insert(request_in("t1", "c", "Write"));
        assert_eq!(pending.first_for("t2").map(|r| r.id.as_str()), Some("b"));
        assert_eq!(pending.first_for("t1").map(|r| r.id.as_str()), Some("a"));
        assert!(pending.has_for("t2") && !pending.has_for("t3"));
        assert_eq!(pending.threads(), ["t1", "t2"]);
        pending.clear_thread("t1");
        assert!(!pending.has_for("t1") && pending.has_for("t2"));
        // A record saved before requests named their thread still loads.
        let legacy: PermissionRequest =
            serde_json::from_str(r#"{"id":"x","tool":"Bash","input":null}"#).unwrap();
        assert_eq!(legacy.thread_id, "");
    }

    /// The oldest IndexedDB rows have no `parts`; they load with parts in
    /// the order the old renderer showed (thinking, text, tools).
    #[test]
    fn legacy_record_gains_ordered_parts() {
        let m: AgentMessage = serde_json::from_value(serde_json::json!({
            "id": "1",
            "role": "assistant",
            "content": "hello",
            "tool_calls": [{
                "id": "t1", "tool": "Read", "input": {"file_path": "a.rs"},
                "output": "x", "is_error": false
            }],
            "is_streaming": false,
            "thinking": "hmm"
        }))
        .unwrap();
        assert_eq!(m.role, Role::Assistant);
        assert_eq!(m.status, MessageStatus::Finished { at_ms: None });
        assert_eq!(m.parts.len(), 3);
        assert!(matches!(m.parts[0], MessagePart::Thinking(ref t) if t == "hmm"));
        assert!(matches!(m.parts[1], MessagePart::Text(ref t) if t == "hello"));
        assert!(matches!(m.parts[2], MessagePart::ToolCall(ref c) if c.id == "t1"));
    }

    /// A message saved mid-stream loads as streaming; a finished one keeps
    /// its time; an unknown role reads as the assistant's.
    #[test]
    fn legacy_status_fields_load_as_a_status() {
        let load = |v: serde_json::Value| serde_json::from_value::<AgentMessage>(v).unwrap();
        let streaming = load(serde_json::json!({
            "id": "a", "role": "assistant", "content": "", "tool_calls": [],
            "is_streaming": true, "completed_at_ms": null
        }));
        assert_eq!(streaming.status, MessageStatus::Streaming);
        let done = load(serde_json::json!({
            "id": "b", "role": "user", "content": "hi", "tool_calls": [],
            "is_streaming": false, "started_at_ms": 1.0, "completed_at_ms": 2.0,
            "parts": [{"kind": "text", "value": "hi"}]
        }));
        assert_eq!(done.role, Role::User);
        assert_eq!(done.status, MessageStatus::Finished { at_ms: Some(2.0) });
        assert_eq!(done.text(), "hi");
        let odd = load(serde_json::json!({"id": "c", "role": "system"}));
        assert_eq!(odd.role, Role::Assistant);
    }

    /// Stopping records the stop with its time; a failure outranks it, and
    /// an error the reply already holds stays.
    #[test]
    fn finishing_a_turn_records_a_stop_unless_it_failed() {
        let reply = || AgentMessage::assistant_placeholder("model".into(), 1.0);
        let mut stopped = reply();
        stopped.finish(5.0, true, None);
        assert_eq!(stopped.status, MessageStatus::Stopped { at_ms: Some(5.0) });
        assert!(stopped.was_stopped() && !stopped.is_streaming());
        assert_eq!(stopped.status.finished_at_ms(), Some(5.0));

        let mut done = reply();
        done.finish(5.0, false, None);
        assert_eq!(done.status, MessageStatus::Finished { at_ms: Some(5.0) });
        assert!(!done.was_stopped());

        let mut failed = reply();
        failed.finish(5.0, false, Some("boom".into()));
        assert_eq!(failed.error.as_deref(), Some("boom"));
        assert!(!failed.was_stopped());

        // The provider failed the turn before the user stopped it.
        let mut errored = reply();
        errored.error = Some("provider error".into());
        errored.finish(5.0, true, Some("ignored".into()));
        assert_eq!(errored.error.as_deref(), Some("provider error"));
        assert_eq!(errored.status, MessageStatus::Finished { at_ms: Some(5.0) });
        assert!(!errored.was_stopped());
    }

    /// The record shape writes `stopped` only for a stopped turn, reads it
    /// back, and reads rows without it (or with an error too) as finished.
    #[test]
    fn stopped_turns_keep_their_stop_in_the_record_shape() {
        let mut m = AgentMessage::assistant_placeholder("model".into(), 1.0);
        m.parts.push(MessagePart::Text("partial".into()));
        m.finish(3.0, true, None);
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["stopped"], true);
        assert_eq!(json["is_streaming"], false);
        assert_eq!(json["completed_at_ms"], 3.0);
        assert_eq!(serde_json::from_value::<AgentMessage>(json).unwrap(), m);

        let mut done = AgentMessage::assistant_placeholder("model".into(), 1.0);
        done.finish(3.0, false, None);
        assert!(serde_json::to_value(&done)
            .unwrap()
            .get("stopped")
            .is_none());

        let load = |v: serde_json::Value| serde_json::from_value::<AgentMessage>(v).unwrap();
        let both = load(serde_json::json!({
            "id": "a", "role": "assistant", "stopped": true, "error": "boom",
            "completed_at_ms": 2.0
        }));
        assert_eq!(both.status, MessageStatus::Finished { at_ms: Some(2.0) });
        assert_eq!(both.error.as_deref(), Some("boom"));
        let still_streaming = load(serde_json::json!({
            "id": "b", "role": "assistant", "stopped": true, "is_streaming": true
        }));
        assert_eq!(still_streaming.status, MessageStatus::Streaming);
    }

    /// Saving still writes the flat fields and the streaming flag older
    /// builds read, derived from the parts and the status, and reloading
    /// gives the same message back.
    #[test]
    fn saved_messages_keep_the_old_record_shape() {
        let mut m = AgentMessage::assistant_placeholder("claude-sonnet-4-6".into(), 1.0);
        m.parts = vec![
            MessagePart::Thinking("a".into()),
            MessagePart::Text("x".into()),
            MessagePart::ToolCall(ToolCallInfo {
                id: "t".into(),
                tool: "Bash".into(),
                input: serde_json::Value::Null,
                output: Some("ok".into()),
                is_error: false,
                started_at_ms: None,
                ended_at_ms: None,
            }),
            MessagePart::Thinking("b".into()),
            MessagePart::Text("y".into()),
        ];
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["role"], "assistant");
        assert_eq!(json["content"], "xy");
        assert_eq!(json["thinking"], "ab");
        assert_eq!(json["tool_calls"][0]["id"], "t");
        assert_eq!(json["is_streaming"], true);
        assert_eq!(json["completed_at_ms"], serde_json::Value::Null);
        assert_eq!(serde_json::from_value::<AgentMessage>(json).unwrap(), m);

        m.status = MessageStatus::Finished { at_ms: Some(9.0) };
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["is_streaming"], false);
        assert_eq!(json["completed_at_ms"], 9.0);
        assert_eq!(serde_json::from_value::<AgentMessage>(json).unwrap(), m);
    }

    #[test]
    fn text_and_thinking_concatenate_their_parts() {
        let mut m = AgentMessage::assistant_placeholder("claude-sonnet-4-6".into(), 0.0);
        m.parts.push(MessagePart::Text("a".into()));
        m.parts.push(MessagePart::ToolCall(ToolCallInfo {
            id: "t".into(),
            tool: "Bash".into(),
            input: serde_json::Value::Null,
            output: None,
            is_error: false,
            started_at_ms: None,
            ended_at_ms: None,
        }));
        m.parts.push(MessagePart::Text("b".into()));
        assert_eq!(m.text(), "ab");
        assert_eq!(m.thinking(), "");
        assert_eq!(m.tool_calls_iter().count(), 1);
    }

    /// Thread rows written before `updated_at` was a number: numeric strings
    /// keep their value, `"now"` reads as unknown, numbers read as is.
    #[test]
    fn legacy_thread_json_loads() {
        let t: Thread = serde_json::from_str(
            r#"{"id":"x","title":"New thread","project_name":"","updated_at":"now"}"#,
        )
        .unwrap();
        assert_eq!(t.project_path, None);
        assert_eq!(t.session_id, None);
        assert!(t.is_default_title());
        assert_eq!(t.updated_at, EpochMs::UNIX_EPOCH);
        assert_eq!(t.last_active(), None);

        let t: Thread = serde_json::from_str(
            r#"{"id":"x","title":"t","project_name":"p","updated_at":"1700000000123"}"#,
        )
        .unwrap();
        assert_eq!(t.updated_at.as_millis(), 1_700_000_000_123);
        let t: Thread = serde_json::from_str(
            r#"{"id":"x","title":"t","project_name":"p","updated_at":"1700000000123.4"}"#,
        )
        .unwrap();
        assert_eq!(t.updated_at.as_millis(), 1_700_000_000_123);

        // New rows store a number and read back unchanged.
        let json = serde_json::to_value(&t).unwrap();
        assert_eq!(json["updated_at"], 1_700_000_000_123_i64);
        assert_eq!(serde_json::from_value::<Thread>(json).unwrap(), t);
    }

    #[test]
    fn auto_title_trims_and_caps() {
        assert_eq!(
            auto_title("  Fix the login bug\nplease  "),
            "Fix the login bug"
        );
        let long = "x".repeat(80);
        assert_eq!(auto_title(&long).chars().count(), 49); // 48 + ellipsis
    }

    #[test]
    fn message_part_round_trips_through_json() {
        let part = MessagePart::Text("hi".into());
        let json = serde_json::to_string(&part).unwrap();
        assert_eq!(json, r#"{"kind":"text","value":"hi"}"#);
        let back: MessagePart = serde_json::from_str(&json).unwrap();
        assert_eq!(back, part);
    }
}
