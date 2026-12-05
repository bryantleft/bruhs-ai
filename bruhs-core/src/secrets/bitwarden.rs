//! Read individual Bitwarden fields using the owner service’s unlocked CLI session.
use super::one_password::{is_program, run_cli, value, OnePasswordError, PASSED_ENV};
use bruhs_models::vault::{bitwarden_reference, SecretField, VaultAttention};
use std::{ffi::OsString, path::PathBuf, time::Duration};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum BitwardenError {
    #[error("Install the Bitwarden Password Manager CLI on this host.")]
    Missing,
    #[error("Unlock Bitwarden and make BW_SESSION available to this host’s Bruhs service.")]
    Locked,
    #[error("Could not read this Bitwarden field. Check the item ID and the unlocked session.")]
    Failed,
}

impl BitwardenError {
    pub(crate) fn attention(self) -> VaultAttention {
        match self {
            Self::Missing => VaultAttention::BitwardenMissing,
            Self::Locked => VaultAttention::BitwardenLocked,
            Self::Failed => VaultAttention::BitwardenReadFailed,
        }
    }
}

fn program() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("BRUHS_BW_PATH") {
        let path = PathBuf::from(path);
        return (path.is_absolute() && is_program(&path)).then_some(path);
    }
    std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .filter(|path| path.is_absolute())
        .map(|path| path.join(if cfg!(windows) { "bw.exe" } else { "bw" }))
        .chain([
            PathBuf::from("/opt/homebrew/bin/bw"),
            PathBuf::from("/usr/local/bin/bw"),
        ])
        .find(|path| is_program(path))
}

pub(super) async fn read(reference: &str) -> Result<Zeroizing<String>, BitwardenError> {
    let program = program().ok_or(BitwardenError::Missing)?;
    let session = std::env::var_os("BW_SESSION")
        .filter(|session| !session.is_empty())
        .ok_or(BitwardenError::Locked)?;
    read_from(program, session, reference).await
}

async fn read_from(
    program: PathBuf,
    session: OsString,
    reference: &str,
) -> Result<Zeroizing<String>, BitwardenError> {
    let (item, field) = bitwarden_reference(reference).map_err(|_| BitwardenError::Failed)?;
    let field = match field {
        SecretField::Username => "username",
        SecretField::Password => "password",
        SecretField::Totp => "totp",
    };
    let mut command = tokio::process::Command::new(program);
    command
        .args(["get", field, &item.to_string()])
        .env_clear()
        .envs(std::env::vars_os().filter(|(name, _)| {
            name.to_str().is_some_and(|name| {
                PASSED_ENV.contains(&name)
                    || matches!(
                        name,
                        "BITWARDENCLI_APPDATA_DIR" | "APPDATA" | "LOCALAPPDATA" | "USERPROFILE"
                    )
            })
        }))
        .env("BW_SESSION", session);
    let (success, output, _) =
        run_cli(command, Duration::from_secs(20))
            .await
            .map_err(|error| match error {
                OnePasswordError::Missing => BitwardenError::Missing,
                _ => BitwardenError::Failed,
            })?;
    if !success {
        return Err(BitwardenError::Failed);
    }
    value(output).map_err(|_| BitwardenError::Failed)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[tokio::test]
    async fn cli_reads_only_the_selected_field_and_receives_the_session_through_env() {
        let dir = bruhs_os::temp::tempdir().unwrap();
        let cli = dir.path().join("bw");
        fs::write(
            &cli,
            r#"#!/bin/sh
test "$#" -eq 3 || exit 1
test "$1" = get && test "$2" = password || exit 1
test "$3" = 7ac9cae8-5067-4faf-b6ab-acfd00e2c328 || exit 1
test "$BW_SESSION" = synthetic-session || exit 1
printf 'fixture-value\n'
"#,
        )
        .unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
        let result = read_from(
            cli,
            "synthetic-session".into(),
            "bw://7ac9cae8-5067-4faf-b6ab-acfd00e2c328/password",
        )
        .await
        .unwrap();
        assert_eq!(result.as_str(), "fixture-value");
    }
}
