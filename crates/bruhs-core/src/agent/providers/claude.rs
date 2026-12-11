//! Claude Code's stream-json transport.
mod error;
mod query;
mod types;

#[cfg(all(test, unix))]
mod cli_contract;
#[cfg(all(test, unix))]
mod tool_free;

pub use error::Error;
pub use query::{query, PermissionResponder};
pub use types::{
    ImageInput, PermissionDecision, PermissionMode, QueryEvent, QueryOptions, Tools, UsageInfo,
};
