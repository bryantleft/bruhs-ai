pub mod agent;
pub mod agent_auth;
pub mod agent_extensions;
pub mod api_client;
pub mod approve;
pub mod apps;
pub mod artifacts;
#[cfg(unix)]
pub mod backup;
// Backup runs on macOS and Linux (D27); elsewhere every route answers
// UNSUPPORTED_PLATFORM.
#[cfg(any(not(unix), test))]
pub mod backup_unsupported;
#[cfg(not(unix))]
pub use backup_unsupported as backup;
pub mod bruh_apps;
pub mod calendar_events_stream;
pub mod calendar_google;
pub mod capture_status;
pub mod cli;
pub mod computer;
pub mod connections;
pub mod coordination;
pub mod database;
pub mod delivery;
pub mod environment_parity;
pub mod events_stream;
pub mod fonts;
pub mod git;
pub mod health;
pub mod import;
pub mod local_focus;
pub mod local_tools;
pub mod mail;
pub mod meeting_suggestions;
pub mod meetings;
pub mod meetings_stream;
pub mod meetings_summary;
pub mod paths;
pub mod people;
pub mod reactive;
pub mod remote_hosts;
pub mod rich_response;
pub mod task_worktree;
pub mod uploads;
pub mod vault;
pub mod worktrees;
