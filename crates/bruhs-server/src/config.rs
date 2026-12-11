//! Server configuration, read from the environment once at startup and
//! shared with handlers through the router state.

use std::sync::Arc;

use axum::extract::FromRef;
use bruhs_core::updates::UpdateChecker;
use bruhs_core::AppState;

use crate::local_access::Policy;

/// Port used when `BRUHS_SERVER_PORT` is unset.
pub const DEFAULT_PORT: u16 = 3001;

#[derive(Debug, Clone)]
pub struct Config {
    /// Loopback port to listen on (`BRUHS_SERVER_PORT`).
    pub port: u16,
    /// Which browser origins may call the API (loopback pages only), the
    /// Host it answers to, and this launch's owner token.
    pub access: Policy,
}

/// The settings as read from the environment, before validation.
#[derive(Debug, Default, Clone, Copy)]
pub struct Settings<'a> {
    pub port: Option<&'a str>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("BRUHS_SERVER_PORT must be a port number, got {value:?}")]
    Port {
        value: String,
        #[source]
        source: std::num::ParseIntError,
    },
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        // Unset (or not UTF-8) reads as "use the default".
        let port = std::env::var("BRUHS_SERVER_PORT").ok();
        Self::from_settings(Settings {
            port: port.as_deref(),
        })
    }

    pub fn from_settings(settings: Settings<'_>) -> Result<Self, ConfigError> {
        let port = match settings.port.map(str::trim).filter(|p| !p.is_empty()) {
            Some(value) => value.parse().map_err(|source| ConfigError::Port {
                value: value.to_string(),
                source,
            })?,
            None => DEFAULT_PORT,
        };
        // A fresh owner token every launch (BNLE-91); port 0 is pinned
        // once the server has bound one (`Policy::with_port`).
        Ok(Self {
            port,
            access: Policy::new(
                (port != 0).then_some(port),
                bruhs_core::owner_token::OwnerToken::generate(),
            ),
        })
    }
}

/// Router state: the app plus the configuration, each extractable on its
/// own (`State<Arc<AppState>>`, `State<Arc<Config>>`).
#[derive(Clone)]
pub struct ServerState {
    pub app: Arc<AppState>,
    pub config: Arc<Config>,
    pub updates: UpdateChecker,
}

impl FromRef<ServerState> for UpdateChecker {
    fn from_ref(state: &ServerState) -> Self {
        state.updates.clone()
    }
}

impl FromRef<ServerState> for Arc<AppState> {
    fn from_ref(state: &ServerState) -> Self {
        Arc::clone(&state.app)
    }
}

impl FromRef<ServerState> for Arc<Config> {
    fn from_ref(state: &ServerState) -> Self {
        Arc::clone(&state.config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_overrides() {
        let config = Config::from_settings(Settings::default()).unwrap();
        assert_eq!(config.port, DEFAULT_PORT);

        let config = Config::from_settings(Settings { port: Some("4100") }).unwrap();
        assert_eq!(config.port, 4100);
    }

    #[test]
    fn invalid_settings_are_errors() {
        for port in ["http", "70000", "-1"] {
            assert!(matches!(
                Config::from_settings(Settings { port: Some(port) }),
                Err(ConfigError::Port { .. })
            ));
        }
    }
}
