use crate::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            color: None,
        }
    }
}

pub const PROJECT_ICON_PATH: &str = "/api/agent/project-icon";

#[derive(Serialize, Deserialize)]
pub struct ProjectIconRequest {
    pub path: String,
}

#[derive(Serialize, Deserialize)]
pub struct ProjectIconResponse {
    /// A small PNG data URL, or no image when the folder has no usable artwork.
    pub icon: Option<String>,
}
