//! Codex's exec JSON transport and rollout usage reader.
mod error;
mod query;
mod rollout;
mod types;

#[cfg(all(test, unix))]
mod cli_contract;
#[cfg(all(test, unix))]
mod live_usage;

#[cfg(all(test, unix))]
use error::Error;
pub use query::query;
pub use types::{
    ApprovalPolicy, CodexAccess, ConfigOverride, QueryEvent, QueryOptions, SandboxMode, Session,
    UsageInfo,
};
