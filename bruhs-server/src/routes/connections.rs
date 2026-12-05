//! UI-only account connection controls. Responses never contain OAuth tokens.
use crate::error::AppError;
use axum::{
    extract::{Path, State},
    Json,
};
use bruhs_core::{connections::ConnectionError, AppState};
use bruhs_models::connections::*;
use std::sync::Arc;

fn error(error: ConnectionError) -> AppError {
    match error {
        ConnectionError::Cancelled => AppError::NotFound(error.to_string()),
        ConnectionError::Storage | ConnectionError::Network => {
            AppError::Unavailable(error.to_string())
        }
        _ => AppError::BadRequest(error.to_string()),
    }
}

pub async fn get(
    State(state): State<Arc<AppState>>,
    Path(provider): Path<ServiceProvider>,
) -> Result<Json<ServiceConnection>, AppError> {
    state
        .secrets()
        .connections()
        .connection(provider)
        .await
        .map(Json)
        .map_err(error)
}
