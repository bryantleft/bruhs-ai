//! Attachment checks for agent turns and the browser-capture retention
//! routes (`/api/maintenance/browser-captures`).

use axum::Json;
use bruhs_core::require_uploaded;
use bruhs_models::logic::attachments::UploadedFile;

use crate::error::AppError;

/// Reject a turn that names a path this app did not write.
pub async fn reject_foreign_uploads(files: &[UploadedFile]) -> Result<(), AppError> {
    if files.is_empty() {
        return Ok(());
    }
    let files = files.to_vec();
    tokio::task::spawn_blocking(move || require_uploaded(&files))
        .await
        .map_err(|error| AppError::internal_in("attachment validation failed", error))?
        .map_err(|message| AppError::BadRequest(message.to_string()))
}

async fn capture_store<T: Send + 'static>(
    operation: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Result<Json<T>, AppError> {
    let result = tokio::task::spawn_blocking(operation)
        .await
        .map_err(AppError::internal)?;
    result.map(Json).map_err(|err| match err.kind() {
        std::io::ErrorKind::InvalidInput => AppError::BadRequest(err.to_string()),
        _ => AppError::internal_in("browser capture retention", err),
    })
}
pub async fn capture_retention() -> Result<Json<u16>, AppError> {
    capture_store(bruhs_core::uploads::browser_captures::days).await
}
pub async fn set_capture_retention(Json(days): Json<u16>) -> Result<Json<u16>, AppError> {
    capture_store(move || bruhs_core::uploads::browser_captures::set_days(days)).await
}
pub async fn prune_captures() -> Result<Json<usize>, AppError> {
    capture_store(bruhs_core::uploads::browser_captures::prune).await
}

pub fn schedule_capture_cleanup() {
    tokio::spawn(async {
        let mut timer = tokio::time::interval(std::time::Duration::from_secs(24 * 60 * 60));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            timer.tick().await;
            if let Err(error) = prune_captures().await {
                tracing::warn!(%error, "Browser capture cleanup could not finish");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn uploaded_files_pass_and_foreign_paths_stay_rejected() {
        let file = tokio::task::spawn_blocking(|| {
            bruhs_core::write_upload("performance.txt", b"hello from an attachment")
        })
        .await
        .unwrap()
        .unwrap();
        reject_foreign_uploads(std::slice::from_ref(&file))
            .await
            .unwrap();
        tokio::fs::remove_file(&file.path).await.unwrap();

        let foreign = UploadedFile {
            name: "foreign.txt".into(),
            path: "/not/an/upload".into(),
        };
        assert!(matches!(
            reject_foreign_uploads(&[foreign]).await,
            Err(AppError::BadRequest(_))
        ));
        reject_foreign_uploads(&[]).await.unwrap();
    }
}
