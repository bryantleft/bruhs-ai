//! Making a backup over HTTP (D6, D7, D20, D23), for the desktop's
//! Settings, Backup section.
//!
//! - `GET /api/backup`: the [`BackupOverview`].
//! - `POST /api/backup` (a [`CreateBackup`], at most [`MAX_BODY_BYTES`]):
//!   starts the one job, writing to the path the desktop's save dialog
//!   chose, and answers it.
//! - `GET` and `DELETE /api/backup/jobs/{id}`: a job's state, and stopping
//!   it.
//! - The restore side lives in [`restore`].
//!
//! Every route sits behind the shared loopback guard and checks
//! [`Policy::owner_request`] before anything else: other loopback pages may
//! neither make a backup nor read what one holds. Ids are 32 lowercase hex
//! characters; anything else is 404. Bodies that aren't requests get
//! [`INVALID_REQUEST`], never serde's text, which can quote a password.
//! Every error is fixed copy, and no handler logs a body, a header value or
//! a path inside a backup folder.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use axum::{
    extract::{
        rejection::{JsonRejection, PathRejection},
        Path, State,
    },
    http::{HeaderMap, StatusCode},
    routing::get,
    Extension, Json, Router,
};
use bruhs_core::backup::{BackupError, BackupHost, CreateRequest, Roots};
use bruhs_core::local_tools::LocalToolsHost;
use bruhs_core::reactive::ReactiveRuntime;
use bruhs_core::secrets::SecretStore;
use bruhs_models::backup::{
    valid_id, BackupJob, BackupOverview, CreateBackup, BACKUP_BUSY, DESTINATION_EXISTS, GONE,
    INVALID_REQUEST, KEYCHAIN_SET_UNREADABLE, NOTHING_TO_PUT_BACK, OWNER_ONLY_BACKUP,
    RECORDING_FIRST, RESTORE_PENDING, SOURCE_MISSING, UNSUPPORTED_PLATFORM,
};
use zeroize::Zeroizing;

use crate::config::{Config, ServerState};
use crate::error::AppError;
use crate::local_access::Policy;

/// The largest `POST /api/backup` body: a password of at most 1 KiB, the
/// options and a destination path, well under the server's 1 MiB default.
pub const MAX_BODY_BYTES: usize = 64 << 10;
/// How long a start waits for its sweep before it serves anyway (final
/// review C-M4): a keychain that doesn't answer only holds up backups.
const SWEEP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

mod restore;
// Split so clippy's allow-unwrap-in-tests sees `cfg(test)`.
#[cfg(test)]
mod restore_tests;
#[cfg(test)]
pub(super) mod tests;

/// Every backup route (D20), each with its body limit: this side's and
/// the restore side's.
pub fn router() -> Router<ServerState> {
    Router::new()
        .route(
            "/api/backup",
            get(overview)
                .post(create)
                .layer(axum::extract::DefaultBodyLimit::max(MAX_BODY_BYTES)),
        )
        .route("/api/backup/jobs/{id}", get(job).delete(cancel_job))
        .merge(restore::router())
}

/// The one backup host this server runs, after its sweep (ruling B Task 10
/// concern 1): every manifest names the release `/api/health` reports.
pub async fn start(
    store: SecretStore,
    tools: Arc<LocalToolsHost>,
    reactive: ReactiveRuntime,
) -> io::Result<BackupHost> {
    let roots = Roots::from_env().ok_or_else(|| io::Error::other("no home folder"))?;
    let host = BackupHost::new(roots, store)
        .with_computers(tools)
        .with_reactive(reactive)
        .with_app_version(app_version().to_owned());
    Ok(sweep_at_start(host, BackupHost::sweep, SWEEP_WAIT).await)
}

/// Runs `sweep` off the async runtime (it may wait on the keychain) and
/// answers the host once it is done, or after `wait` (final review C-M4):
/// a sweep still running then goes on beside serving, holding the job
/// slot so no backup or restore starts until it ends. A sweep that panics
/// is logged and the server serves anyway: the next start sweeps again.
async fn sweep_at_start(
    host: BackupHost,
    sweep: impl FnOnce(&BackupHost) + Send + 'static,
    wait: std::time::Duration,
) -> BackupHost {
    // A fresh host runs no job, so this only fails if something else
    // took the slot; the sweep then runs without it.
    let hold = host.hold_jobs().ok();
    let sweeper = host.clone();
    let mut swept = tokio::task::spawn_blocking(move || {
        let _hold = hold;
        sweep(&sweeper);
    });
    let stopped = || {
        tracing::error!("The backup sweep stopped early; it runs again at the next start");
    };
    match tokio::time::timeout(wait, &mut swept).await {
        Ok(Ok(())) => {}
        Ok(Err(_)) => stopped(),
        Err(_) => {
            tracing::warn!("The backup sweep is still running; backups wait until it ends");
            tokio::spawn(async move {
                match swept.await {
                    Ok(()) => tracing::info!("The backup sweep ended"),
                    Err(_) => stopped(),
                }
            });
        }
    }
    host
}

/// The release this server reports at `/api/health`: its release
/// version, else its crate version.
fn app_version() -> &'static str {
    let release = env!("BRUHS_RELEASE_VERSION");
    if release.is_empty() {
        env!("CARGO_PKG_VERSION")
    } else {
        release
    }
}

/// Refuse any page but the owner's own app (D20, D21).
pub fn owner_only_backup(policy: &Policy, headers: &HeaderMap) -> Result<(), AppError> {
    if policy.owner_request(headers) {
        Ok(())
    } else {
        Err(AppError::Forbidden(OWNER_ONLY_BACKUP.into()))
    }
}

/// The owner copy and status for a backup error. Every message is the
/// core's fixed copy; an I/O error's source, which may name a path, is
/// dropped here and never logged (ruling F26).
pub fn backup_error(error: BackupError) -> AppError {
    match error {
        BackupError::Refused(UNSUPPORTED_PLATFORM) => {
            AppError::Unavailable(UNSUPPORTED_PLATFORM.into())
        }
        BackupError::Refused(
            message @ (RESTORE_PENDING | RECORDING_FIRST | DESTINATION_EXISTS | BACKUP_BUSY
            | NOTHING_TO_PUT_BACK),
        ) => AppError::Conflict(message.into()),
        BackupError::Refused(message @ (GONE | SOURCE_MISSING)) => {
            AppError::NotFound(message.into())
        }
        BackupError::Refused(message) | BackupError::Format(message) => {
            AppError::BadRequest(message.into())
        }
        BackupError::Busy(message) => AppError::Conflict(message.into()),
        BackupError::Space(message) => AppError::Unavailable(message),
        // Never passes on a retry: the set can only be deleted (B Task 8
        // R3-M2).
        BackupError::Keychain(KEYCHAIN_SET_UNREADABLE) => {
            AppError::Conflict(KEYCHAIN_SET_UNREADABLE.into())
        }
        BackupError::Keychain(message) => AppError::Unavailable(message.into()),
        error @ BackupError::Io(_) => AppError::internal_msg(error.message()),
    }
}

fn gone() -> AppError {
    AppError::NotFound(GONE.into())
}

/// The host `main` layers in; a router built without one has nothing to
/// back up.
fn host(host: Option<Extension<BackupHost>>) -> Result<BackupHost, AppError> {
    host.map(|Extension(host)| host)
        .ok_or_else(|| backup_error(BackupError::Io(io::Error::other("no backup host"))))
}

/// A path id of 32 lowercase hex characters, or 404.
fn checked_id(id: Result<Path<String>, PathRejection>) -> Result<String, AppError> {
    id.ok()
        .map(|Path(id)| id)
        .filter(|id| valid_id(id))
        .ok_or_else(gone)
}

/// `GET /api/backup`. Owner-only: sizes, the last backup and kept sets are
/// the owner's to see.
pub async fn overview(
    State(config): State<Arc<Config>>,
    backup: Option<Extension<BackupHost>>,
    headers: HeaderMap,
) -> Result<Json<BackupOverview>, AppError> {
    owner_only_backup(&config.access, &headers)?;
    Ok(Json(host(backup)?.overview().await))
}

/// Runs a host step that touches the disk off the async runtime.
async fn blocking<T: Send + 'static>(
    step: impl FnOnce() -> Result<T, BackupError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(step)
        .await
        .map_err(|_| backup_error(BackupError::Io(io::Error::other("the step stopped"))))?
        .map_err(backup_error)
}

/// `POST /api/backup`: starts making a backup and answers the job. The
/// password moves into a wiped buffer at once; the destination is checked
/// before the job starts.
pub async fn create(
    State(config): State<Arc<Config>>,
    backup: Option<Extension<BackupHost>>,
    headers: HeaderMap,
    body: Result<Json<CreateBackup>, JsonRejection>,
) -> Result<Json<BackupJob>, AppError> {
    owner_only_backup(&config.access, &headers)?;
    let backup = host(backup)?;
    let Ok(Json(CreateBackup {
        password,
        options,
        app,
        destination,
        overwrite,
    })) = body
    else {
        return Err(AppError::BadRequest(INVALID_REQUEST.into()));
    };
    let password = Zeroizing::new(password);
    let job = backup
        .start_create(CreateRequest {
            password,
            options,
            app,
            destination: PathBuf::from(destination),
            overwrite,
        })
        .await
        .map_err(backup_error)?;
    Ok(Json(job))
}

/// `GET /api/backup/jobs/{id}`: the job's state while it runs and after,
/// until the next job starts.
pub async fn job(
    State(config): State<Arc<Config>>,
    backup: Option<Extension<BackupHost>>,
    headers: HeaderMap,
    id: Result<Path<String>, PathRejection>,
) -> Result<Json<BackupJob>, AppError> {
    owner_only_backup(&config.access, &headers)?;
    let backup = host(backup)?;
    let id = checked_id(id)?;
    backup.job(&id).map(Json).ok_or_else(gone)
}

/// `DELETE /api/backup/jobs/{id}`: stops the job if it still runs; it
/// removes its partial file and ends `Failed`.
pub async fn cancel_job(
    State(config): State<Arc<Config>>,
    backup: Option<Extension<BackupHost>>,
    headers: HeaderMap,
    id: Result<Path<String>, PathRejection>,
) -> Result<StatusCode, AppError> {
    owner_only_backup(&config.access, &headers)?;
    let backup = host(backup)?;
    let id = checked_id(id)?;
    if backup.job(&id).is_none() {
        return Err(gone());
    }
    backup.cancel(&id);
    Ok(StatusCode::NO_CONTENT)
}
