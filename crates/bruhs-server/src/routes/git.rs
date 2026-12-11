//! `POST /api/agent/git-branches`: a thin HTTP wrapper over
//! `bruhs_core::git` for the desktop's branch picker.

use axum::Json;
use bruhs_core::git;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::routes::paths::{HomePath, HomePathError};

#[derive(Deserialize)]
pub struct BranchesRequest {
    pub path: Option<String>,
}

#[derive(Serialize)]
pub struct BranchesResponse {
    pub branches: Vec<String>,
    pub current: Option<String>,
}

impl BranchesResponse {
    fn empty() -> Self {
        Self {
            branches: vec![],
            current: None,
        }
    }
}

/// POST /api/agent/git-branches — an empty list (200) when the path is
/// missing, does not exist, is not a repo, or git fails; 403 outside the
/// home directory.
pub async fn get_branches(
    Json(body): Json<BranchesRequest>,
) -> Result<Json<BranchesResponse>, AppError> {
    let resolved = match HomePath::required(body.path.as_deref()).await {
        Ok(path) => path,
        Err(HomePathError::Missing | HomePathError::Unresolvable(_)) => {
            return Ok(Json(BranchesResponse::empty()))
        }
        Err(error) => return Err(error.into()),
    };
    match git::branches(resolved.as_path()).await {
        Ok(b) => Ok(Json(BranchesResponse {
            branches: b.branches,
            current: b.current,
        })),
        Err(error) => {
            // Not a repository is the common case; the picker shows no branches.
            tracing::debug!("git branches unavailable: {error}");
            Ok(Json(BranchesResponse::empty()))
        }
    }
}
