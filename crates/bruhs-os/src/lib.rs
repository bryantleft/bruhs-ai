//! What the native bruhs apps ask the OS about the user: where per-user
//! files go ([`dirs`]), where an executable is ([`which()`]), which
//! languages they prefer ([`locale`]), and self-removing temporary files and
//! folders ([`temp`]).
//!
//! Each module replaces a third-party crate with the same results
//! (`directories`, `which`, `sys-locale`, `tempfile`); `bench/dep-parity` and
//! `bench/native-parity` check them against those crates.

pub mod dirs;
pub mod locale;
pub mod temp;
pub mod which;

pub use dirs::{home_dir, BaseDirs, ProjectDirs, UserDirs};
pub use locale::preferred_languages;
pub use which::{which, WhichError};
