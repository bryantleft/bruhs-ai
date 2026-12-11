use super::*;
use axum::{
    extract::{RawQuery, State},
    http::HeaderMap,
    response::{Html, IntoResponse},
    routing::get,
    Router,
};
use tokio::{net::TcpListener, sync::oneshot};

/// Which account a login writes.
#[derive(Clone)]
enum Target {
    /// Add an account: whichever account the browser signs in to. The same
    /// account already saved is updated in place.
    Add,
    /// Sign in again to the account saved in this slot.
    Slot(storage::Slot),
}

struct Login {
    manager: Connections,
    config: oauth::Config,
    target: Target,
    id: String,
    state: String,
    redirect: String,
    verifier: Zeroizing<String>,
    expected: Option<String>,
    expected_account: Option<String>,
    used: Mutex<bool>,
    cancel: watch::Receiver<bool>,
    done: Mutex<Option<oneshot::Sender<()>>>,
}

impl Connections {
    /// Starts a browser login. Gmail and Outlook add an account: the browser
    /// offers an account chooser and whichever account signs in is saved
    /// beside the others (the same account already saved is updated in
    /// place). Other providers keep one account, so this signs it in again.
    pub async fn start(
        &self,
        provider: ServiceProvider,
    ) -> Result<ConnectionStart, ConnectionError> {
        self.start_scoped(provider, None).await
    }

    /// Signs in again to the account whose connection generation is `id`,
    /// keeping today's checks: the same stable identity and registration.
    pub async fn reconnect(
        &self,
        provider: ServiceProvider,
        id: &str,
    ) -> Result<ConnectionStart, ConnectionError> {
        let slot = self
            .slot_of(provider, id)
            .await?
            .ok_or(ConnectionError::Cancelled)?;
        self.begin(provider, Target::Slot(slot), None).await
    }

    pub(crate) async fn start_scoped(
        &self,
        provider: ServiceProvider,
        turn: Option<watch::Receiver<bool>>,
    ) -> Result<ConnectionStart, ConnectionError> {
        let target = if provider.multi_account() {
            Target::Add
        } else {
            Target::Slot(storage::Slot::Legacy)
        };
        self.begin(provider, target, turn).await
    }

    async fn begin(
        &self,
        provider: ServiceProvider,
        target: Target,
        turn: Option<watch::Receiver<bool>>,
    ) -> Result<ConnectionStart, ConnectionError> {
        let config = self
            .0
            .configs
            .get(&provider)
            .ok_or(ConnectionError::NotConfigured)?
            .clone();
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|_| ConnectionError::Listener)?;
        let redirect = format!(
            "http://127.0.0.1:{}/",
            listener
                .local_addr()
                .map_err(|_| ConnectionError::Listener)?
                .port()
        );
        let id = bruhs_models::Uuid::new_v4().to_string();
        let state = format!(
            "{}{}",
            bruhs_models::Uuid::new_v4().simple(),
            bruhs_models::Uuid::new_v4().simple()
        );
        let (verifier, _) = crate::google_calendar::pkce::generate_verifier_and_challenge();
        let saved = match &target {
            Target::Add => None,
            Target::Slot(slot) => self.0.store.metadata(provider, slot).await?,
        };
        if saved
            .as_ref()
            .is_some_and(|m| m.state != ConnectionState::Disconnected && m.account_id.is_none())
        {
            return Err(ConnectionError::IdentityUnavailable);
        }
        let expected_account = saved
            .as_ref()
            .filter(|m| m.state != ConnectionState::Disconnected)
            .and_then(|m| m.account_id.clone());
        if saved.as_ref().is_some_and(|m| {
            m.state != ConnectionState::Disconnected && m.registration != config.registration()
        }) {
            return Err(ConnectionError::RegistrationChanged);
        }
        let mut auth_url = config.auth_url(&redirect, &state, &verifier)?;
        // Google only returns a refresh token on renewed consent after a grant was used before.
        // The first connection reuses SSO; explicit reconnect after a lost/expired grant renews consent.
        if matches!(provider, ServiceProvider::Google | ServiceProvider::Gmail)
            && saved.as_ref().is_some_and(|m| {
                matches!(
                    m.state,
                    ConnectionState::Disconnected
                        | ConnectionState::NeedsSignIn
                        | ConnectionState::Unavailable
                ) || (!m.refresh_available
                    && m.expires_at_ms
                        .is_some_and(|expiry| expiry <= bruhs_time::Timestamp::now().as_millis()))
            })
        {
            let mut url =
                url::Url::parse(&auth_url).map_err(|_| ConnectionError::InvalidResponse)?;
            url.query_pairs_mut().append_pair("prompt", "consent");
            auth_url = url.into();
        }
        if matches!(target, Target::Add) {
            // Offer the account chooser so a further account can be added.
            // Google returns a refresh token for a grant used before only on
            // renewed consent; an account added before may be coming back.
            let renew = matches!(provider, ServiceProvider::Google | ServiceProvider::Gmail)
                && !self.0.store.slots(provider).await?.is_empty();
            let mut url =
                url::Url::parse(&auth_url).map_err(|_| ConnectionError::InvalidResponse)?;
            url.query_pairs_mut().append_pair(
                "prompt",
                if renew {
                    "select_account consent"
                } else {
                    "select_account"
                },
            );
            auth_url = url.into();
        }
        if let Some(account) = saved
            .as_ref()
            .map(|m| m.account.as_str())
            .filter(|account| !account.is_empty())
        {
            let mut url =
                url::Url::parse(&auth_url).map_err(|_| ConnectionError::InvalidResponse)?;
            url.query_pairs_mut().append_pair(
                if provider == ServiceProvider::Github {
                    "login"
                } else {
                    "login_hint"
                },
                account,
            );
            auth_url = url.into();
        }
        let expected = saved.map(|m| m.id);
        let (cancel, cancelled) = watch::channel(false);
        {
            let mut attempts = self
                .0
                .attempts
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // One attempt per provider; completed attempts are reclaimed on the next Connect.
            attempts.retain(|_, attempt| {
                if attempt.provider == provider {
                    attempt.cancel.send_replace(true);
                    false
                } else {
                    true
                }
            });
            attempts.insert(
                id.clone(),
                Attempt {
                    provider,
                    status: ConnectionAttempt {
                        id: id.clone(),
                        state: AttemptState::Pending,
                        message: None,
                    },
                    cancel,
                },
            );
        }
        let (done, finished) = oneshot::channel();
        let login = Arc::new(Login {
            manager: self.clone(),
            config,
            target,
            id: id.clone(),
            state,
            redirect,
            verifier: Zeroizing::new(verifier),
            expected,
            expected_account,
            used: Mutex::new(false),
            cancel: cancelled.clone(),
            done: Mutex::new(Some(done)),
        });
        let router = Router::new()
            .route("/", get(callback))
            .layer(axum::middleware::map_response(
                |mut response: axum::response::Response| async move {
                    let headers = response.headers_mut();
                    headers.insert(
                        axum::http::header::CACHE_CONTROL,
                        axum::http::HeaderValue::from_static("no-store"),
                    );
                    headers.insert(
                        axum::http::header::REFERRER_POLICY,
                        axum::http::HeaderValue::from_static("no-referrer"),
                    );
                    headers.insert(
                        axum::http::header::X_FRAME_OPTIONS,
                        axum::http::HeaderValue::from_static("DENY"),
                    );
                    response
                },
            ))
            .with_state(login.clone());
        tokio::spawn(async move {
            let shutdown_login = login.clone();
            let shutdown = async move {
                let mut cancelled = cancelled;
                let turn_cancelled = async move {
                    if let Some(mut turn) = turn {
                        if !*turn.borrow() {
                            let _ = turn.changed().await;
                        }
                    } else {
                        std::future::pending::<()>().await;
                    }
                };
                // Matches the existing Calendar pending-login interaction window.
                tokio::select! {
                    _ = finished => return,
                    _ = cancelled.changed() => {},
                    _ = turn_cancelled => {},
                    _ = tokio::time::sleep(std::time::Duration::from_secs(5 * 60)) => {},
                }
                shutdown_login.manager.cancel(&shutdown_login.id);
            };
            if axum::serve(listener, router)
                .with_graceful_shutdown(shutdown)
                .await
                .is_err()
            {
                login.complete(Err(ConnectionError::Listener));
            }
        });
        Ok(ConnectionStart { id, auth_url })
    }
}

impl Login {
    fn complete(&self, result: Result<(), ConnectionError>) {
        if let Some(attempt) = self
            .manager
            .0
            .attempts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&self.id)
        {
            if attempt.status.state == AttemptState::Pending {
                match result {
                    Ok(()) => attempt.status.state = AttemptState::Connected,
                    Err(error) => {
                        attempt.status.state = AttemptState::Failed;
                        attempt.status.message = Some(error.to_string());
                    }
                }
            }
        }
        if let Some(done) = self
            .done
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = done.send(());
        }
    }

    async fn exchange(&self, code: &str) -> Result<(), ConnectionError> {
        match &self.target {
            Target::Slot(slot) => self.exchange_into(slot.clone(), code).await,
            Target::Add => self.exchange_add(code).await,
        }
    }

    async fn exchange_into(&self, slot: storage::Slot, code: &str) -> Result<(), ConnectionError> {
        let lease = self
            .manager
            .0
            .store
            .lease(self.config.provider, slot)
            .await?;
        if *self.cancel.borrow() {
            return Err(ConnectionError::Cancelled);
        }
        let current = lease.metadata().await?;
        if current.as_ref().map(|p| &p.id) != self.expected.as_ref() {
            return Err(ConnectionError::Cancelled);
        }
        let had_account = current
            .as_ref()
            .is_some_and(|m| m.state != ConnectionState::Disconnected);
        let previous = lease.read().await?;
        let tokens = oauth::exchange(
            &self.config,
            code,
            &self.redirect,
            &self.verifier,
            previous.as_ref(),
        )
        .await?;
        if self
            .expected_account
            .as_ref()
            .is_some_and(|expected| expected != &tokens.account_id)
        {
            return Err(ConnectionError::AccountMismatch);
        }
        self.commit(lease, had_account, previous, &tokens).await
    }

    /// Adds whichever account signed in, or updates its saved slot in place.
    async fn exchange_add(&self, code: &str) -> Result<(), ConnectionError> {
        if *self.cancel.borrow() {
            return Err(ConnectionError::Cancelled);
        }
        let mut tokens =
            oauth::exchange(&self.config, code, &self.redirect, &self.verifier, None).await?;
        let provider = self.config.provider;
        let slot = self.manager.slot_for(provider, &tokens).await?;
        let lease = self.manager.0.store.lease(provider, slot).await?;
        // Another login or host may have used this slot meanwhile.
        let current = lease
            .metadata()
            .await?
            .filter(|m| m.state != ConnectionState::Disconnected);
        if current
            .as_ref()
            .is_some_and(|m| m.account_id.as_deref() != Some(tokens.account_id.as_str()))
        {
            return Err(ConnectionError::Cancelled);
        }
        let previous = if current.is_some() {
            lease.read().await?
        } else {
            None
        };
        // Keep the saved refresh token when the provider sends none.
        if let Some(previous) = previous
            .as_ref()
            .filter(|p| p.registration == tokens.registration && p.account_id == tokens.account_id)
        {
            if tokens.refresh_token.is_none() {
                tokens.refresh_token.clone_from(&previous.refresh_token);
            }
        }
        self.commit(lease, current.is_some(), previous, &tokens)
            .await
    }

    async fn commit(
        &self,
        lease: storage::Lease,
        had_account: bool,
        previous: Option<Tokens>,
        tokens: &Tokens,
    ) -> Result<(), ConnectionError> {
        if *self.cancel.borrow() {
            return Err(ConnectionError::Cancelled);
        }
        lease.write(tokens).await?;
        if *self.cancel.borrow() {
            rollback_cancelled_commit(&lease, had_account, previous).await?;
            return Err(ConnectionError::Cancelled);
        }
        drop(lease);
        Ok(())
    }
}

pub(super) async fn rollback_cancelled_commit(
    lease: &storage::Lease,
    had_account: bool,
    previous: Option<Tokens>,
) -> Result<(), ConnectionError> {
    if let Some(previous) = previous {
        lease.write(&previous).await?;
    } else if had_account {
        // Keep an existing account whose saved sign-in was already gone
        // in NeedsSignIn rather than tombstoning it, while dropping the
        // just-written tokens.
        lease.revoked().await?;
    } else {
        lease.clear().await?;
    }
    Ok(())
}

impl Connections {
    /// The slot a newly signed-in account goes to: its own saved slot when
    /// it is already connected, else the free legacy slot, else a slot named
    /// by its stable subject.
    async fn slot_for(
        &self,
        provider: ServiceProvider,
        tokens: &Tokens,
    ) -> Result<storage::Slot, ConnectionError> {
        let saved = self.0.store.saved(provider).await?;
        let live = |m: &storage::Metadata| m.state != ConnectionState::Disconnected;
        if let Some((slot, metadata)) = saved
            .iter()
            .find(|(_, m)| live(m) && m.account_id.as_deref() == Some(tokens.account_id.as_str()))
        {
            if metadata.registration != tokens.registration {
                return Err(ConnectionError::RegistrationChanged);
            }
            return Ok(slot.clone());
        }
        // A saved account without a stable identity can't be told apart.
        if saved.iter().any(|(_, m)| {
            live(m) && m.account_id.is_none() && m.account.eq_ignore_ascii_case(&tokens.account)
        }) {
            return Err(ConnectionError::IdentityUnavailable);
        }
        let legacy_free = saved
            .iter()
            .find(|(slot, _)| *slot == storage::Slot::Legacy)
            .is_none_or(|(_, m)| !live(m));
        Ok(if legacy_free {
            storage::Slot::Legacy
        } else {
            storage::Slot::for_subject(&tokens.account_id)
        })
    }
}

async fn callback(
    State(login): State<Arc<Login>>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> impl IntoResponse {
    let expected_host = login
        .redirect
        .strip_prefix("http://")
        .and_then(|s| s.split('/').next());
    let valid_host = headers.get("host").and_then(|h| h.to_str().ok()) == expected_host;
    let pairs: Vec<_> =
        url::form_urlencoded::parse(query.as_deref().unwrap_or_default().as_bytes()).collect();
    let values = |name: &str| {
        pairs
            .iter()
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.as_ref())
            .collect::<Vec<_>>()
    };
    let state = values("state");
    if !valid_host || state.len() != 1 || state[0] != login.state || *login.cancel.borrow() {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Html(page(
                "This sign-in request is invalid or expired. Return to Bruhs and connect again.",
            )),
        );
    }
    {
        let mut used = login.used.lock().unwrap_or_else(PoisonError::into_inner);
        if *used {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Html(page("This sign-in request has already been used.")),
            );
        }
        *used = true;
    }
    let codes = values("code");
    let succeeded = if codes.len() == 1 && values("error").is_empty() {
        let login = login.clone();
        let code = Zeroizing::new(codes[0].to_owned());
        // Losing the callback socket must not interrupt keychain commit or cancellation cleanup.
        tokio::spawn(async move {
            let result = login.exchange(&code).await;
            let succeeded = result.is_ok();
            login.complete(result);
            succeeded
        })
        .await
        .unwrap_or(false)
    } else {
        login.complete(Err(ConnectionError::SignIn));
        false
    };
    let message = if succeeded {
        "Account connected. You can close this tab and return to Bruhs. Agent operations still need approval."
    } else {
        "The account could not be connected. Return to Bruhs for details and try again."
    };
    (axum::http::StatusCode::OK, Html(page(message)))
}

fn page(message: &str) -> String {
    format!("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"referrer\" content=\"no-referrer\"><title>Connect account - Bruhs</title></head><body><h1>Bruhs</h1><p>{message}</p></body></html>")
}
