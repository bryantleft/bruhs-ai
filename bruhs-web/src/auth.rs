use bruhs_models::agent::AgentProvider;
use bruhs_models::logic::cli_login::{AuthStatus, CliSetup, CliSetupStep};
use futures_util::future::{select, Either};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::pin::pin;

use crate::api::ApiError;

const POLL_INTERVAL_MS: u32 = 2_000;
const POLL_ATTEMPTS: u32 = 30;

#[derive(Clone, Copy, Default)]
pub struct CliAuthSignals {
    claude: RwSignal<CliAuth>,
    codex: RwSignal<CliAuth>,
}

impl CliAuthSignals {
    pub fn for_provider(self, provider: AgentProvider) -> Option<RwSignal<CliAuth>> {
        match provider {
            AgentProvider::Claude => Some(self.claude),
            AgentProvider::Codex => Some(self.codex),
            _ => None,
        }
    }

    pub fn check(self, provider: AgentProvider) {
        let Some(auth) = self.for_provider(provider) else {
            return;
        };
        if auth.with_untracked(CliAuth::busy) {
            return;
        }
        auth.update(|auth| auth.activity = Activity::Checking);
        spawn_local(async move {
            let status = fetch_status(provider).await;
            auth.update(|auth| {
                if status.authenticated || status.cli_missing_for(provider) {
                    auth.sign_in_incomplete = false;
                }
                auth.status = Some(status);
                auth.activity = Activity::Idle;
            });
        });
    }

    pub fn sign_in(self, setup: CliSetup) {
        let Some(auth) = self.for_provider(setup.provider) else {
            return;
        };
        if !auth.with_untracked(|auth| {
            !auth.busy()
                && matches!(
                    auth.step(setup),
                    Some(CliSetupStep::SignIn | CliSetupStep::SignInIncomplete)
                )
        }) {
            return;
        }
        auth.update(|auth| auth.activity = Activity::SigningIn);
        spawn_local(async move {
            let status = sign_in_and_check(setup.provider).await;
            auth.update(|auth| {
                auth.sign_in_incomplete =
                    !status.authenticated && !status.cli_missing_for(setup.provider);
                auth.status = Some(status);
                auth.activity = Activity::Idle;
            });
        });
    }
}

#[derive(Default)]
pub struct CliAuth {
    pub status: Option<AuthStatus>,
    activity: Activity,
    sign_in_incomplete: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Activity {
    #[default]
    Idle,
    Checking,
    SigningIn,
}

impl CliAuth {
    fn busy(&self) -> bool {
        self.activity != Activity::Idle
    }

    pub fn checking(&self) -> bool {
        self.activity == Activity::Checking
    }

    pub fn step(&self, setup: CliSetup) -> Option<CliSetupStep> {
        let status = self.status.as_ref()?;
        if status.authenticated {
            return None;
        }
        if self.activity == Activity::SigningIn {
            return Some(CliSetupStep::SigningIn);
        }
        Some(CliSetupStep::after_check(
            status.cli_missing_for(setup.provider),
            status.error.as_deref(),
            self.sign_in_incomplete,
        ))
    }
}

async fn fetch_status(provider: AgentProvider) -> AuthStatus {
    let route = format!("/api/agent/auth/{}", provider.as_str());
    crate::api::get_json(&route).await.unwrap_or_else(|error| {
        log::warn!("fetch_auth_status({provider}): {error}");
        AuthStatus::unknown(match error {
            ApiError::Network(_) => "Couldn’t reach bruhs-server. Check that it’s running.".into(),
            error => error.to_string(),
        })
    })
}

async fn trigger_login(provider: AgentProvider) -> Result<(), ApiError> {
    let route = format!("/api/agent/login/{}", provider.as_str());
    crate::api::send(gloo_net::http::Method::POST, &route, None::<&()>)
        .await
        .map(drop)
}

async fn poll_until_signed_in(provider: AgentProvider) -> Option<AuthStatus> {
    for _ in 0..POLL_ATTEMPTS {
        gloo_timers::future::TimeoutFuture::new(POLL_INTERVAL_MS).await;
        let status = fetch_status(provider).await;
        if status.authenticated {
            return Some(status);
        }
    }
    None
}

async fn sign_in_and_check(provider: AgentProvider) -> AuthStatus {
    // A failed CLI exits early. A successful status check can also finish
    // the UI while the login request is still waiting for its process to exit.
    let result = match select(
        pin!(trigger_login(provider)),
        pin!(poll_until_signed_in(provider)),
    )
    .await
    {
        Either::Left((result, _)) => result,
        Either::Right((Some(status), _)) => return status,
        Either::Right((None, login)) => login.await,
    };
    if let Err(error) = result {
        log::warn!("{provider} sign-in: {error}");
    }
    fetch_status(provider).await
}
