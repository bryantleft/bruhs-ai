//! Pure data types for bruhs-ai. No async, no I/O, no platform deps —
//! safe to compile to any Rust target including `wasm32-unknown-unknown`.
//!
//! Consumed by `bruhs-core` (server-side orchestration), `bruhs-web` (Leptos
//! WASM SPA), `bruhs-desktop` (GPUI native), and `bruhs-mcp` (MCP server).
//!
//! - [`api`]: request/response bodies and the agent stream protocol shared by
//!   the server, web and desktop.
//! - [`agent`]: permission modes, providers, roles and the model catalog;
//!   [`runtime_models`]: models a runtime lists for the account.
//! - [`ids`]: validated id newtypes; [`time`]: [`EpochMs`] and date helpers.
//! - [`num`]: named lossy numeric conversions (rounding, saturating).
//! - [`updates`]: provider CLI and app update reports and their rules.
//! - [`logic`]: pure logic the web and desktop both run (diffs, WAV, tool
//!   labels, git parsing, …).
//! - [`syntax`], [`tex_math`], [`diagram`]: zero-dependency syntax highlighting,
//!   TeX math → SVG, and 3-stage Mermaid diagram → SVG engines shared by
//!   desktop and web.
//! - Our own versions of small third-party crates, each checked against the
//!   original by `bench/dep-parity`:
//!   - [`semver`]: semantic versions (was `semver`).
//!   - [`ordered_map`]: an insertion-ordered map (was `indexmap`).
//!   - [`byte_buf`]: `Vec<u8>` as serde bytes (was `serde_bytes`).
//!   - [`mime`]: outgoing mail messages (was `mail-builder`).
//!   - [`qr`]: QR codes (was `qrcodegen`).
//!   - [`css_color`]: CSS color parsing (was `csscolorparser`).

pub mod agent;
pub mod agent_extensions;
pub mod api;
pub mod api_client;
pub mod apps;
pub mod backup;
pub mod base64;
pub mod byte_buf;
pub mod calendar;
pub mod capture_auth;
pub mod capture_recovery;
pub mod cloud_speech;
pub mod connections;
pub mod coordination;
pub mod crew;
pub mod css_color;
pub mod database;
pub mod delivery;
pub mod diagram;
pub mod dictation_runtime;
pub mod environment_parity;
pub mod ids;
pub mod imports;
pub mod local_tools;
pub mod logic;
pub mod mail;
pub mod meeting_suggestions;
pub mod mime;
pub mod mobile;
pub mod models;
pub mod num;
pub mod ordered_map;
pub mod qr;
pub mod reactive;
pub mod remote_hosts;
pub mod roles;
pub mod runtime_models;
pub mod secrets;
pub mod semver;
pub mod syntax;
pub mod telemetry;
pub mod tex_math;
pub mod thread_link;
pub mod time;
pub mod toml;
mod unknown_variant;
pub mod updates;
pub mod uuid;
pub mod vault;
pub mod voice_dictionary;
pub mod weekly_reports;
pub mod whiteboard;
pub mod workbench_handoff;
pub mod workspace_bridge;
pub mod workspace_trust;

pub use self::uuid::Uuid;
pub use agent::PermissionMode;
pub use capture_recovery::*;
pub use models::*;
pub use time::EpochMs;
pub use unknown_variant::UnknownVariant;
