//! The mobile projection accepts older task hosts which omit worktree,
//! accounting and board fields. The host must explicitly declare its role.
use bruhs_models::{
    coordination::{PendingApproval, TaskMessage, TaskState},
    ids::ThreadId,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct TaskSnapshot {
    pub can_control: bool,
    pub tasks: Vec<Task>,
}
#[derive(Debug, Deserialize)]
pub struct Task {
    pub id: ThreadId,
    pub parent_id: Option<ThreadId>,
    pub title: String,
    pub project_path: String,
    pub working_path: String,
    pub model: String,
    pub permission_mode: String,
    pub state: TaskState,
    pub messages: Vec<TaskMessage>,
    pub live_output: String,
    pub error: Option<String>,
    pub approvals: Vec<PendingApproval>,
}
