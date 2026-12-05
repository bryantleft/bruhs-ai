//! UI-only account connection controls. Responses never contain OAuth tokens.
use crate::error::AppError;
use axum::{
    extract::{Path, Query, State},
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

/// Every saved account of every provider, and an empty row for a provider
/// with none. Gmail and Outlook can list several accounts.
pub async fn list(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<ServiceConnection>>, AppError> {
    state
        .secrets()
        .connections()
        .list()
        .await
        .map(Json)
        .map_err(error)
}

#[derive(serde::Deserialize)]
pub struct ConnectionQuery {
    /// The cached mailbox whose account to return.
    mailbox_id: Option<String>,
}

/// The provider's first connected account, or with `?mailbox_id=` the
/// account that reads that mailbox (an empty row when none does).
pub async fn get(
    State(state): State<Arc<AppState>>,
    Path(provider): Path<ServiceProvider>,
    Query(query): Query<ConnectionQuery>,
) -> Result<Json<ServiceConnection>, AppError> {
    let connections = state.secrets().connections();
    match query.mailbox_id.as_deref() {
        Some(mailbox) => connections.connection_for_mailbox(provider, mailbox).await,
        None => connections.connection(provider).await,
    }
    .map(Json)
    .map_err(error)
}

#[cfg(test)]
mod tests {
    use bruhs_core::connections::Connections;
    use bruhs_models::connections::{ConnectionState, ServiceProvider};
    use std::sync::Arc;

    /// Serves the real router with `connections` and returns the desktop's
    /// own HTTP client for it.
    async fn serve(
        connections: Connections,
    ) -> (
        crate::desktop_server_client::ServerClient,
        tokio::task::JoinHandle<()>,
    ) {
        let state = Arc::new(
            bruhs_core::AppState::builder()
                .secret_store(bruhs_core::secrets::SecretStore::in_memory())
                .connections(connections)
                .build(),
        );
        let config =
            crate::config::Config::from_settings(crate::config::Settings { port: Some("0") })
                .unwrap();
        let app = crate::router(crate::config::ServerState {
            app: state,
            config: Arc::new(config),
            updates: bruhs_core::updates::UpdateChecker::new(bruhs_core::updates::BuildInfo::new(
                "", "", "unused",
            )),
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (
            crate::desktop_server_client::ServerClient::new(&base, &base).unwrap(),
            server,
        )
    }

    #[tokio::test]
    async fn lists_every_mail_account_and_finds_each_by_its_mailbox() {
        let provider = ServiceProvider::Gmail;
        let connections = Connections::test_connected(provider, "first-token").await;
        connections
            .test_add_account(
                provider,
                "second-token",
                "second-connection",
                "second-subject",
                "second@example.test",
            )
            .await;
        let (client, server) = serve(connections).await;

        let rows = client.connections().await.unwrap();
        let gmail: Vec<_> = rows.iter().filter(|row| row.provider == provider).collect();
        assert_eq!(gmail.len(), 2);
        assert!(gmail
            .iter()
            .all(|row| row.state == ConnectionState::Connected && row.mailbox_id.is_some()));
        assert!(rows
            .iter()
            .any(|row| row.provider == ServiceProvider::Outlook && row.id.is_none()));
        let public = serde_json::to_string(&rows).unwrap();
        assert!(!public.contains("first-token") && !public.contains("second-token"));

        let second = gmail
            .iter()
            .find(|row| row.id.as_deref() == Some("second-connection"))
            .unwrap();
        let found = client
            .mail_connection(provider, second.mailbox_id.as_deref())
            .await
            .unwrap();
        assert_eq!(found.id.as_deref(), Some("second-connection"));
        assert_eq!(found.account.as_deref(), Some("second@example.test"));
        // Without a mailbox: the provider's first connected account.
        let first = client.mail_connection(provider, None).await.unwrap();
        assert_eq!(first.id.as_deref(), Some("synthetic-connection"));
        // A mailbox no account reads: an empty row.
        let none = client
            .mail_connection(provider, Some("mailbox-v1-unknown"))
            .await
            .unwrap();
        assert_eq!(none.id, None);
        assert_eq!(none.state, ConnectionState::Disconnected);
        server.abort();
    }
}
