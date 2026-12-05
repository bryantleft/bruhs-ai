//! What the native bruhs apps ask the OS about the user: where per-user
//! files go ([`dirs`]), where an executable is ([`which()`]) and which
//! languages they prefer ([`locale`]).
//!
//! Each module replaces a third-party crate with the same results
//! (`directories`, `which`, `sys-locale`); `bench/dep-parity` checks them
//! against those crates.

pub mod dirs;
pub mod locale;
pub mod which;

pub use dirs::{home_dir, BaseDirs, ProjectDirs, UserDirs};
pub use locale::preferred_languages;
pub use which::{which, WhichError};
