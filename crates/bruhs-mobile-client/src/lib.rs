//! Host protocol and delivery rules for the native companion.
pub mod delivery;
pub mod host;
pub mod recording;

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    Invalid,
    Network,
    Unauthorized,
    Forbidden,
    Storage,
    Conflict,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Uncertain,
    Rejected,
}
#[derive(Debug)]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
    pub delivery: Option<Delivery>,
}
impl Failure {
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            delivery: None,
        }
    }
    fn invalid(message: &str) -> Self {
        Self::new(FailureKind::Invalid, message)
    }
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Failure {}
pub type ClientResult<T> = Result<T, Failure>;
pub mod client;
pub mod transport;
pub mod vault;

pub mod tasks;
