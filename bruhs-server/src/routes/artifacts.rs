//! Publication is local filesystem work; only the UI reports actual previews.

use axum::{extract::Path, Json};
use bruhs_core::artifacts::{self, Artifact, ArtifactDiagnostics, ArtifactError, PreviewState};
use serde::Deserialize;

use crate::error::AppError;

pub async fn get_artifact(Path(id): Path<String>) -> Result<Json<Artifact>, AppError> {
    blocking(move || artifacts::load(&id)).await.map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewReport {
    state: PreviewState,
    #[serde(default)]
    errors: Vec<String>,
}

pub async fn post_diagnostics(
    Path(id): Path<String>,
    Json(report): Json<PreviewReport>,
) -> Result<Json<ArtifactDiagnostics>, AppError> {
    blocking(move || artifacts::record_diagnostics(&id, report.state, report.errors))
        .await
        .map(Json)
}

async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, ArtifactError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(operation)
        .await
        .map_err(|error| AppError::internal_in("Artifact operation failed", error))?
        .map_err(|error| match &error {
            ArtifactError::Invalid(message) => AppError::BadRequest(message.clone()),
            ArtifactError::Io(error) if error.kind() == std::io::ErrorKind::NotFound => {
                AppError::NotFound("This published artifact is no longer available.".into())
            }
            _ => AppError::internal_in("Artifact operation failed", error),
        })
}
