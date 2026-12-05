//! Claude CLI sign-in: status checks, the login flow with polling, and the banner.

use super::*;
use bruhs_models::logic::cli_login::{
    CliSetup, CliSetupStep, SetupNote, SwitchAlternative, CHECK_MIN_VISIBLE_MS,
    INSTALL_WATCH_CHECKS, INSTALL_WATCH_INTERVAL_MS,
};
use bruhs_ui::press::on_press_view;
use std::borrow::Cow;
pub(super) const CLAUDE_LOGIN_WAITING_MESSAGE: &str =
    "Complete sign-in in the browser opened by the CLI.";
pub(super) const CLAUDE_AUTH_STATUS_ARGS: &[&str] = &["auth", "status"];
pub(super) const CLAUDE_AUTH_POLL_INTERVAL_MS: u64 = 2_000;
pub(super) const CLAUDE_AUTH_POLL_ATTEMPTS: usize = 30;

/// What the setup banner says about its own checks, as on the web.
#[derive(Default)]
pub(super) struct CliSetupFeedback {
    /// The user's Check again, until it has run and shown for long enough.
    rechecking: Option<AgentProvider>,
    recheck_generation: u64,
    /// A Check again that finished on this step.
    unchanged: Option<(AgentProvider, CliSetupStep)>,
    /// Install opened Terminal; the banner checks again until the step changes.
    watching: Option<AgentProvider>,
    watch_generation: u64,
}

impl Default for DesktopAuthStatus {
    fn default() -> Self {
        Self::SignedOut(SignedOut::default())
    }
}

impl DesktopAuthStatus {
    pub(super) fn check_failed(error: String, cli_missing: bool) -> Self {
        Self::SignedOut(SignedOut {
            error: Some(error),
            cli_missing,
            ..SignedOut::default()
        })
    }

    pub(crate) fn is_authenticated(&self) -> bool {
        matches!(self, Self::SignedIn(_))
    }

    #[cfg(any(test, all(feature = "native-performance", target_os = "macos")))]
    pub(super) fn user(&self) -> Option<&str> {
        match self {
            Self::SignedIn(account) => account.user.as_deref(),
            Self::SignedOut(_) => None,
        }
    }

    pub(crate) fn message(&self) -> Option<&str> {
        match self {
            Self::SignedIn(_) => None,
            Self::SignedOut(signed_out) => signed_out.message.as_deref(),
        }
    }

    pub(super) fn login_in_flight(&self) -> bool {
        matches!(
            self,
            Self::SignedOut(SignedOut {
                login_in_flight: true,
                ..
            })
        )
    }
}

impl SignedOut {
    pub(super) fn step(&self) -> CliSetupStep {
        if self.login_in_flight {
            CliSetupStep::SigningIn
        } else {
            CliSetupStep::after_check(
                self.cli_missing,
                self.error.as_deref(),
                self.message.is_some(),
            )
        }
    }

    pub(super) fn can_sign_in(&self) -> bool {
        matches!(
            self.step(),
            CliSetupStep::SignIn | CliSetupStep::SignInIncomplete
        )
    }
}

#[cfg(test)]
pub(super) fn auth_banner_visible_like_web(model_id: &str, authenticated: bool) -> bool {
    AgentProvider::for_model(model_id) == AgentProvider::Claude && !authenticated
}

/// The `claude` program to run (tests point this at a fixture script).
pub(super) const CLAUDE_PROGRAM: &str = "claude";
/// `claude auth status` normally answers at once; a hung one is abandoned.
pub(super) const CLAUDE_AUTH_STATUS_TIMEOUT: Duration = Duration::from_secs(15);
/// How long the interactive `claude auth login` may run.
pub(super) const CLAUDE_LOGIN_TIMEOUT: Duration = Duration::from_secs(60);

impl Default for LoginTiming {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_millis(CLAUDE_AUTH_POLL_INTERVAL_MS),
            poll_attempts: CLAUDE_AUTH_POLL_ATTEMPTS,
            login_timeout: CLAUDE_LOGIN_TIMEOUT,
        }
    }
}

pub(super) async fn fetch_auth_status_with(program: &str) -> DesktopAuthStatus {
    let output = bruhs_core::process::background_tokio_command(program)
        .args(CLAUDE_AUTH_STATUS_ARGS)
        .kill_on_drop(true)
        .output();
    match timeout(CLAUDE_AUTH_STATUS_TIMEOUT, output).await {
        Ok(Ok(output)) => {
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            parse_desktop_auth_status(&stdout, &stderr, None)
        }
        Ok(Err(error)) => DesktopAuthStatus::check_failed(
            normalize_claude_command_error(&error),
            error.kind() == std::io::ErrorKind::NotFound,
        ),
        Err(_) => parse_desktop_auth_status("", "", Some("`claude auth status` timed out.")),
    }
}

/// A fresh check keeps the login guidance still on screen while it says
/// signed out.
pub(super) fn desktop_auth_status_after_check(
    mut status: DesktopAuthStatus,
    previous_message: Option<String>,
) -> DesktopAuthStatus {
    if let DesktopAuthStatus::SignedOut(signed_out) = &mut status {
        if signed_out.error.is_none() && signed_out.message.is_none() {
            signed_out.message = previous_message;
        }
    }
    status
}

pub(super) async fn poll_auth_until_authenticated(
    program: &str,
    timing: LoginTiming,
) -> Option<DesktopAuthStatus> {
    for _ in 0..timing.poll_attempts {
        sleep(timing.poll_interval).await;
        let status = fetch_auth_status_with(program).await;
        if status.is_authenticated() {
            return Some(status);
        }
    }
    None
}

pub(super) async fn run_claude_login_and_fetch_status() -> DesktopAuthStatus {
    run_login_and_fetch_status_with(CLAUDE_PROGRAM, LoginTiming::default()).await
}

/// Run `<program> auth login` while polling the auth status. A successful
/// poll ends the wait at once and kills the login process (it is
/// `kill_on_drop`), so a login finished in the browser does not leave the
/// CLI waiting.
pub(super) async fn run_login_and_fetch_status_with(
    program: &str,
    timing: LoginTiming,
) -> DesktopAuthStatus {
    let login = timeout(
        timing.login_timeout,
        bruhs_core::process::background_tokio_command(program)
            .args(["auth", "login"])
            .kill_on_drop(true)
            .output(),
    );
    tokio::pin!(login);
    let login_result = tokio::select! {
        result = &mut login => result,
        authed = poll_auth_until_authenticated(program, timing) => {
            if let Some(status) = authed {
                return status;
            }
            // Polling gave up first; the login's own outcome explains why.
            login.await
        }
    };

    let status = fetch_auth_status_with(program).await;
    let DesktopAuthStatus::SignedOut(mut signed_out) = status else {
        return status;
    };
    signed_out.message = Some(match login_result {
        Ok(Ok(output)) if output.status.success() => {
            "Still not authenticated. Run `claude auth login` in a terminal, then click Check again."
                .to_string()
        }
        Ok(Ok(output)) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if stderr.is_empty() {
                "Claude login failed. Run `claude auth login` in a terminal, then click Check again."
                    .to_string()
            } else {
                format!("Login failed: {stderr}")
            }
        }
        Ok(Err(error)) => format!("Login failed: {}", normalize_claude_command_error(&error)),
        Err(_) => {
            "Claude login timed out. Run `claude auth login` in a terminal, then click Check again."
                .to_string()
        }
    });
    DesktopAuthStatus::SignedOut(signed_out)
}

pub(super) fn parse_desktop_auth_status(
    stdout: &str,
    stderr: &str,
    command_error: Option<&str>,
) -> DesktopAuthStatus {
    if let Some(error) = command_error {
        return DesktopAuthStatus::SignedOut(SignedOut {
            error: Some(error.to_string()),
            ..SignedOut::default()
        });
    }

    if let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout.trim()) {
        let explicit = ["authenticated", "loggedIn"]
            .iter()
            .find_map(|key| value[key].as_bool());
        let authenticated = explicit.unwrap_or_else(|| match value["status"].as_str() {
            Some("authenticated" | "active") => true,
            Some("unauthenticated" | "signed_out" | "inactive") => false,
            _ => ["account", "email", "user"].iter().any(|key| {
                let field = &value[key];
                field.as_str().is_some_and(|text| !text.trim().is_empty())
                    || field.as_object().is_some_and(|account| !account.is_empty())
            }),
        });

        if !authenticated {
            return DesktopAuthStatus::default();
        }
        return DesktopAuthStatus::SignedIn(ClaudeAccount {
            user: value
                .get("user")
                .or_else(|| value.get("email"))
                .or_else(|| value.get("account"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
            subscription_type: value
                .get("subscription_type")
                .or_else(|| value.get("subscriptionType"))
                .or_else(|| value.get("plan"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
            auth_method: value
                .get("auth_method")
                .or_else(|| value.get("authMethod"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
        });
    }

    let combined = format!("{stdout}\n{stderr}");
    let lower = combined.to_lowercase();
    let is_unauth = lower.contains("not logged in")
        || lower.contains("unauthenticated")
        || lower.contains("login required");
    if !is_unauth {
        return DesktopAuthStatus::SignedIn(ClaudeAccount::default());
    }
    DesktopAuthStatus::SignedOut(SignedOut {
        error: (!stderr.trim().is_empty()).then(|| stderr.trim().to_string()),
        ..SignedOut::default()
    })
}

pub(super) fn normalize_claude_command_error(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        "Claude Code CLI not found. Install it first.".to_string()
    } else {
        error.to_string()
    }
}

#[derive(Default)]
struct InitialAuthChecks {
    // Keep the flight open until foreground delivery, including synchronous restore.
    pending: Option<Vec<WeakEntity<ChatView>>>,
}

impl Global for InitialAuthChecks {}

pub(super) fn auth_check_program(cx: &App, enabled: bool) -> Option<Cow<'static, str>> {
    if !enabled {
        return None;
    }
    #[cfg(feature = "native-performance")]
    if let Some(program) = crate::native_performance::auth_fixture_program(cx) {
        return Some(Cow::Owned(program));
    }
    #[cfg(feature = "native-performance")]
    if crate::native_performance::block_service(cx, crate::native_performance::Service::Auth) {
        return None;
    }
    #[cfg(not(test))]
    {
        let _ = cx;
        Some(Cow::Borrowed(CLAUDE_PROGRAM))
    }
    #[cfg(all(test, unix))]
    {
        probe_tests::program(cx).map(Cow::Owned)
    }
    #[cfg(all(test, not(unix)))]
    {
        let _ = cx;
        None
    }
}

fn spawn_auth_check(program: Cow<'static, str>, cx: &App) -> UnboundedReceiver<DesktopAuthStatus> {
    #[cfg(feature = "native-performance")]
    crate::native_performance::auth_probe_started(cx);
    let runtime = Arc::clone(&cx.global::<DesktopState>().runtime);
    let (tx, rx) = unbounded_channel();
    #[cfg(all(test, unix))]
    let completed = probe_tests::completion(cx);
    runtime.spawn(async move {
        let _ = tx.send(fetch_auth_status_with(&program).await);
        #[cfg(all(test, unix))]
        if let Some(completed) = completed {
            let _ = completed.send(());
        }
    });
    rx
}

impl ChatView {
    #[cfg(all(test, unix))]
    pub(crate) fn install_auth_probe_for_test(
        cx: &mut App,
        program: String,
    ) -> std::sync::mpsc::Receiver<()> {
        probe_tests::install(cx, program)
    }

    #[cfg(all(test, unix))]
    pub(crate) fn clear_auth_probe_for_test(cx: &mut App) {
        probe_tests::clear(cx);
    }

    pub(super) fn start_initial_claude_auth_check(&mut self, cx: &mut Context<'_, Self>) {
        let Some(program) =
            auth_check_program(cx, self.provider_enabled_for_chat(AgentProvider::Claude))
        else {
            cx.notify();
            return;
        };
        #[cfg(all(test, unix))]
        if probe_tests::use_original_checks(cx) {
            self.start_auth_check_with(program, cx);
            return;
        }
        #[cfg(feature = "native-performance")]
        if crate::native_performance::auth_fixture_original(cx) {
            self.start_auth_check_with(program, cx);
            return;
        }

        self.initial_auth_pending = true;
        let entity = cx.weak_entity();
        let pending = &mut cx.default_global::<InitialAuthChecks>().pending;
        if let Some(waiters) = pending {
            waiters.push(entity);
            cx.notify();
            return;
        }
        *pending = Some(vec![entity]);
        let mut rx = spawn_auth_check(program, cx);
        // Delivery belongs to the app: closing the first chat must not strand others.
        cx.spawn(async move |_, cx| {
            let status = rx.recv().await.unwrap_or_else(|| {
                parse_desktop_auth_status(
                    "",
                    "",
                    Some("Claude auth status check stopped. Check again to retry."),
                )
            });
            cx.update(|cx| {
                let waiters = cx
                    .global_mut::<InitialAuthChecks>()
                    .pending
                    .take()
                    .expect("An initial auth completion must own the pending flight");
                for entity in waiters {
                    entity
                        .update(cx, |view, cx| {
                            if !view.initial_auth_pending {
                                return;
                            }
                            view.initial_auth_pending = false;
                            let previous = view.auth_status.message().map(str::to_string);
                            view.auth_status =
                                desktop_auth_status_after_check(status.clone(), previous);
                            cx.notify();
                            #[cfg(feature = "native-performance")]
                            crate::native_performance::auth_status_delivered(cx);
                        })
                        .ok();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn start_claude_auth_check(&mut self, cx: &mut Context<'_, Self>) {
        self.initial_auth_pending = false;
        if let Some(program) =
            auth_check_program(cx, self.provider_enabled_for_chat(AgentProvider::Claude))
        {
            self.start_auth_check_with(program, cx);
        } else {
            cx.notify();
        }
    }

    fn start_auth_check_with(&mut self, program: Cow<'static, str>, cx: &mut Context<'_, Self>) {
        if self.claude_auth_checking || self.auth_status.login_in_flight() {
            return;
        }
        self.claude_auth_checking = true;
        let previous_message = self.auth_status.message().map(str::to_string);
        let mut rx = spawn_auth_check(program, cx);
        cx.spawn(async move |entity, cx| {
            let status = rx.recv().await;
            entity
                .update(cx, |view, cx| {
                    view.claude_auth_checking = false;
                    if let Some(status) = status {
                        view.auth_status =
                            desktop_auth_status_after_check(status, previous_message);
                        #[cfg(feature = "native-performance")]
                        crate::native_performance::auth_status_delivered(cx);
                    }
                    cx.notify();
                })
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn prepare_claude_login(&mut self) -> bool {
        // The login button only shows while signed out.
        let DesktopAuthStatus::SignedOut(signed_out) = &mut self.auth_status else {
            return false;
        };
        if self.claude_auth_checking || !signed_out.can_sign_in() {
            return false;
        }
        self.initial_auth_pending = false;
        signed_out.login_in_flight = true;
        signed_out.message = Some(CLAUDE_LOGIN_WAITING_MESSAGE.to_string());
        true
    }

    #[cfg(all(feature = "native-performance", target_os = "macos"))]
    pub(crate) fn native_fixture_auth_user(&self) -> Option<&str> {
        if self.initial_auth_pending {
            return None;
        }
        self.auth_status.user()
    }

    pub(super) fn start_claude_login(&mut self, cx: &mut Context<'_, Self>) {
        if !self.prepare_claude_login() {
            return;
        }
        let runtime = Arc::clone(&cx.global::<DesktopState>().runtime);
        let (tx, mut rx) = unbounded_channel();
        runtime.spawn(async move {
            let _ = tx.send(run_claude_login_and_fetch_status().await);
        });
        cx.spawn(async move |entity, cx| {
            if let Some(status) = rx.recv().await {
                entity
                    .update(cx, |view, cx| {
                        view.auth_status = status;
                        cx.notify();
                    })
                    .ok();
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn reset_external_setup(&mut self) {
        self.external_setup = None;
        self.external_setup_checking = false;
        self.external_setup_generation = self.external_setup_generation.wrapping_add(1);
    }

    pub(super) fn start_external_setup_check(&mut self, cx: &mut Context<'_, Self>) {
        let provider = AgentProvider::for_model(&self.model_id);
        if cfg!(test) || !provider.is_external() || self.external_setup_checking {
            return;
        }
        self.external_setup_checking = true;
        self.external_setup_generation = self.external_setup_generation.wrapping_add(1);
        let generation = self.external_setup_generation;
        let model = self.model_id.clone();
        let project = PathBuf::from(self.settings_project_path());
        let probe = spawn_tokio(cx, async move {
            bruhs_core::agent::health::external_setup_status(provider, Some(&model), &project).await
        });
        cx.spawn(async move |entity, cx| {
            let status = probe.await;
            let _ = entity.update(cx, |view, cx| {
                if view.external_setup_generation == generation {
                    view.external_setup = Some(status);
                    view.external_setup_checking = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The selected model's CLI setup step, with the check's error, while
    /// the banner shows.
    fn cli_setup_state(&self) -> Option<(CliSetup, CliSetupStep, Option<&String>)> {
        let setup = CliSetup::for_provider(AgentProvider::for_model(&self.model_id))?;
        if setup.provider.is_external() {
            let status = self.external_setup.as_ref()?;
            let step = CliSetupStep::for_status(setup, status, false)?;
            return Some((setup, step, status.error.as_ref()));
        }
        let status = match setup.provider {
            AgentProvider::Claude if !self.initial_auth_pending => &self.auth_status,
            AgentProvider::Codex => self.codex_auth.as_ref()?,
            _ => return None,
        };
        let DesktopAuthStatus::SignedOut(signed_out) = status else {
            return None;
        };
        Some((setup, signed_out.step(), signed_out.error.as_ref()))
    }

    fn cli_checking(&self, provider: AgentProvider) -> bool {
        match provider {
            AgentProvider::Claude => self.claude_auth_checking,
            AgentProvider::Codex => self.codex_auth_checking,
            _ => self.external_setup_checking,
        }
    }

    fn cli_step_for(&self, provider: AgentProvider) -> Option<CliSetupStep> {
        self.cli_setup_state()
            .filter(|(setup, ..)| setup.provider == provider)
            .map(|(_, step, _)| step)
    }

    /// Setup for the selected model's CLI, anchored directly above the composer.
    pub(super) fn render_auth_banner(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let (setup, step, error) = self.cli_setup_state()?;
        Some(self.render_cli_setup(setup, step, error, cx))
    }

    /// Check again: busy for at least [`CHECK_MIN_VISIBLE_MS`], then say so
    /// when the step did not change, so a click never looks ignored.
    fn recheck_cli_setup(&mut self, provider: AgentProvider, cx: &mut Context<'_, Self>) {
        let Some(before) = self.cli_step_for(provider) else {
            return;
        };
        let feedback = &mut self.cli_setup_feedback;
        feedback.unchanged = None;
        feedback.rechecking = Some(provider);
        feedback.recheck_generation = feedback.recheck_generation.wrapping_add(1);
        let generation = feedback.recheck_generation;
        // A check already running (Install's watch) answers this click too.
        self.start_cli_auth_check(provider, cx);
        cx.spawn(async move |entity, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(CHECK_MIN_VISIBLE_MS))
                .await;
            loop {
                let done = entity.update(cx, |view, cx| {
                    if view.cli_setup_feedback.recheck_generation != generation {
                        return true;
                    }
                    if view.cli_checking(provider) {
                        return false;
                    }
                    view.cli_setup_feedback.rechecking = None;
                    if view.cli_step_for(provider) == Some(before) {
                        view.cli_setup_feedback.unchanged = Some((provider, before));
                    }
                    cx.notify();
                    true
                });
                if done.unwrap_or(true) {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
            }
        })
        .detach();
        cx.notify();
    }

    /// After Install opens Terminal, check again until the CLI shows up, the
    /// step changes, or the chat moves to another provider.
    fn watch_cli_install(&mut self, provider: AgentProvider, cx: &mut Context<'_, Self>) {
        let feedback = &mut self.cli_setup_feedback;
        if feedback.watching == Some(provider) {
            return;
        }
        feedback.watching = Some(provider);
        feedback.watch_generation = feedback.watch_generation.wrapping_add(1);
        let generation = feedback.watch_generation;
        cx.spawn(async move |entity, cx| {
            for _ in 0..INSTALL_WATCH_CHECKS {
                cx.background_executor()
                    .timer(Duration::from_millis(INSTALL_WATCH_INTERVAL_MS))
                    .await;
                let keep = entity.update(cx, |view, cx| {
                    if view.cli_setup_feedback.watch_generation != generation {
                        return false;
                    }
                    if view.cli_step_for(provider) != Some(CliSetupStep::Install) {
                        view.cli_setup_feedback.watching = None;
                        cx.notify();
                        return false;
                    }
                    if !view.cli_checking(provider) {
                        view.start_cli_auth_check(provider, cx);
                    }
                    true
                });
                if !keep.unwrap_or(false) {
                    return;
                }
            }
            let _ = entity.update(cx, |view, cx| {
                if view.cli_setup_feedback.watch_generation == generation {
                    view.cli_setup_feedback.watching = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The note under the banner's title, for tests.
    #[cfg(test)]
    pub(super) fn cli_setup_note_text(&self) -> Option<&'static str> {
        let (setup, step, _) = self.cli_setup_state()?;
        self.cli_setup_note(setup.provider, step)
            .map(|note| step.note(note))
    }

    fn cli_setup_note(&self, provider: AgentProvider, step: CliSetupStep) -> Option<SetupNote> {
        let feedback = &self.cli_setup_feedback;
        if feedback.rechecking == Some(provider) {
            None
        } else if feedback.unchanged == Some((provider, step)) {
            Some(SetupNote::Unchanged)
        } else if feedback.watching == Some(provider) && step == CliSetupStep::Install {
            Some(SetupNote::Watching)
        } else {
            None
        }
    }

    pub(crate) fn set_provider_health(
        &mut self,
        health: Vec<bruhs_core::agent::health::ProviderHealth>,
        ready_acp: Vec<SwitchAlternative>,
        cx: &mut Context<'_, Self>,
    ) {
        self.provider_health = health;
        self.ready_acp_alternatives = ready_acp;
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn is_codex_authenticated(&self) -> bool {
        self.codex_auth
            .as_ref()
            .is_some_and(DesktopAuthStatus::is_authenticated)
    }

    pub(crate) fn apply_provider_auth_status(
        &mut self,
        provider: AgentProvider,
        status: DesktopAuthStatus,
        cx: &mut Context<'_, Self>,
    ) {
        match provider {
            AgentProvider::Claude => {
                self.initial_auth_pending = false;
                self.claude_auth_checking = false;
                self.auth_status = status;
                cx.notify();
            }
            AgentProvider::Codex => {
                self.codex_auth_checking = false;
                self.codex_auth = Some(status);
                cx.notify();
            }
            _ => {}
        }
    }

    pub(super) fn ready_switch_alternative(&self) -> Option<SwitchAlternative> {
        let current = AgentProvider::for_model(&self.model_id);
        for candidate in [
            AgentProvider::Claude,
            AgentProvider::Codex,
            AgentProvider::Cursor,
            AgentProvider::Antigravity,
            AgentProvider::Grok,
            AgentProvider::OpenCode,
        ] {
            if candidate == current || !self.provider_enabled_for_chat(candidate) {
                continue;
            }
            let ready = match candidate {
                AgentProvider::Claude => {
                    self.auth_status.is_authenticated()
                        || self
                            .provider_health
                            .iter()
                            .any(|row| row.provider == AgentProvider::Claude && row.is_ready())
                }
                AgentProvider::Codex => {
                    self.codex_auth
                        .as_ref()
                        .is_some_and(DesktopAuthStatus::is_authenticated)
                        || self
                            .provider_health
                            .iter()
                            .any(|row| row.provider == AgentProvider::Codex && row.is_ready())
                }
                provider => self
                    .provider_health
                    .iter()
                    .any(|row| row.provider == provider && row.is_ready()),
            };
            if ready {
                if let Some(model_id) = candidate.default_model() {
                    return Some(SwitchAlternative::new(model_id, candidate.label()));
                }
            }
        }
        let current_acp = self
            .model_id
            .strip_prefix("acp/")
            .and_then(|rest| rest.split_once('/'))
            .map(|(id, _)| id);
        self.ready_acp_alternatives
            .iter()
            .find(|alt| {
                let alt_acp = alt
                    .model_id
                    .strip_prefix("acp/")
                    .and_then(|rest| rest.split_once('/'))
                    .map(|(id, _)| id);
                alt_acp != current_acp
            })
            .cloned()
    }

    fn switch_to_ready_model(&mut self, model_id: String, cx: &mut Context<'_, Self>) {
        self.set_model(model_id.clone(), cx);
        cx.emit(ChatViewEvent::SelectModel(model_id));
    }

    fn start_cli_login(&mut self, provider: AgentProvider, cx: &mut Context<'_, Self>) {
        match provider {
            AgentProvider::Codex => self.start_codex_login(cx),
            AgentProvider::Claude => self.start_claude_login(cx),
            _ => {}
        }
    }

    fn start_cli_auth_check(&mut self, provider: AgentProvider, cx: &mut Context<'_, Self>) {
        match provider {
            AgentProvider::Codex => self.start_codex_auth_check(cx),
            AgentProvider::Claude => self.start_claude_auth_check(cx),
            _ => self.start_external_setup_check(cx),
        }
    }

    fn render_cli_setup(
        &self,
        setup: CliSetup,
        step: CliSetupStep,
        error: Option<&String>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let provider = setup.provider;
        let title = step.title(setup);
        let detail = step.detail(setup, "on this computer");
        let note = self
            .cli_setup_note(provider, step)
            .map(|note| step.note(note));
        let checking = self.cli_checking(provider);
        let rechecking = self.cli_setup_feedback.rechecking == Some(provider);
        let status_label = [Some(title.as_str()), detail.as_deref(), note]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let shows_problem = error.is_some()
            && matches!(
                step,
                CliSetupStep::CheckFailed
                    | CliSetupStep::ConfigureAcp
                    | CliSetupStep::TerminalSetup
            );
        let single_line = detail.is_none() && note.is_none() && !shows_problem;
        let command = if step == CliSetupStep::TerminalSetup {
            self.external_setup
                .as_ref()
                .and_then(|status| status.terminal_setup.clone())
        } else {
            step.command(setup)
        };
        let alternative = (step != CliSetupStep::SigningIn)
            .then(|| self.ready_switch_alternative())
            .flatten();
        let icon_color = if matches!(
            step,
            CliSetupStep::Install | CliSetupStep::InstallGuide | CliSetupStep::CheckFailed
        ) {
            theme::durian_300()
        } else {
            theme::rambutan_400()
        };
        div()
            .id("desktop-auth-banner")
            .debug_selector(|| "desktop-auth-banner".into())
            .w_full()
            .mb_2()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2p5()
            .p_3()
            .rounded(px(bruhs_ui::banner::BANNER_RADIUS_PX))
            .border_1()
            .border_color(theme::ring_card())
            .bg(theme::longan_800().opacity(0.75))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2p5()
                    .child(
                        div()
                            .id("desktop-cli-setup-status")
                            .role(Role::Status)
                            .aria_label(status_label)
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .when(single_line, |el| el.items_center())
                            .when(!single_line, |el| el.items_start())
                            .gap_2p5()
                            .child(
                                div()
                                    .size(px(28.))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.))
                                    .bg(icon_color.opacity(0.12))
                                    .child(
                                        svg()
                                            .path(crate::assets::provider_logo_path(provider))
                                            .size(px(theme::ICON_PX))
                                            .text_color(icon_color),
                                    ),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::rambutan_100())
                                            .child(title),
                                    )
                                    .when_some(detail, |el, detail| {
                                        el.child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(theme::rambutan_400())
                                                .child(detail),
                                        )
                                    })
                                    .when_some(
                                        error.filter(|_| {
                                            matches!(
                                                step,
                                                CliSetupStep::CheckFailed
                                                    | CliSetupStep::ConfigureAcp
                                                    | CliSetupStep::TerminalSetup
                                            )
                                        }),
                                        |el, problem| {
                                            el.child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(theme::durian_200())
                                                    .line_clamp(2)
                                                    .child(problem.clone()),
                                            )
                                        },
                                    )
                                    .when_some(note, |el, note| {
                                        el.child(
                                            div()
                                                .id("desktop-cli-setup-note")
                                                .debug_selector(|| "desktop-cli-setup-note".into())
                                                .text_size(px(12.0))
                                                .text_color(theme::rambutan_300())
                                                .child(note),
                                        )
                                    }),
                            ),
                    )
                    .when(step == CliSetupStep::Install, |el| {
                        el.child(
                            setup_button(
                                "desktop-cli-install-guide",
                                "Install guide",
                                WebButtonVariant::Ghost,
                                false,
                                cx,
                                move |_, _, cx| cx.open_url(setup.install_guide),
                            )
                            .flex_shrink_0()
                            .text_color(theme::rambutan_400())
                            .child(
                                svg()
                                    .path(bruhs_ui::icons::EXTERNAL_LINK)
                                    .size(px(theme::ICON_XS_PX))
                                    .text_color(theme::rambutan_400()),
                            ),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .when_some(command, |row, command| {
                        row.child(
                            div()
                                .min_w_0()
                                .flex_grow(1.)
                                .flex_basis(px(240.))
                                .child(self.render_setup_command(provider, command, cx)),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .max_w_full()
                            .gap_1()
                            .when(
                                matches!(step, CliSetupStep::Install | CliSetupStep::TerminalSetup),
                                |el| {
                                    el.child(setup_button(
                                        "desktop-cli-open-terminal",
                                        if step == CliSetupStep::Install {
                                            "Install"
                                        } else {
                                            "Open Terminal"
                                        },
                                        WebButtonVariant::Primary,
                                        false,
                                        cx,
                                        move |this, _, cx| {
                                            let sign_in = step == CliSetupStep::TerminalSetup;
                                            cx.emit(ChatViewEvent::OpenCliSetupTerminal(
                                                provider, sign_in,
                                            ));
                                            if !sign_in {
                                                this.watch_cli_install(provider, cx);
                                            }
                                        },
                                    ))
                                },
                            )
                            .when(step == CliSetupStep::ConfigureAcp, |el| {
                                el.child(setup_button(
                                    "desktop-acp-configure",
                                    "Configure agent",
                                    WebButtonVariant::Primary,
                                    false,
                                    cx,
                                    |_, _, cx| cx.emit(ChatViewEvent::OpenAcpSetup),
                                ))
                            })
                            .when(
                                matches!(
                                    step,
                                    CliSetupStep::SignIn | CliSetupStep::SignInIncomplete
                                ),
                                |el| {
                                    let label = if step == CliSetupStep::SignIn {
                                        "Sign in"
                                    } else {
                                        "Try sign-in again"
                                    };
                                    el.child(setup_button(
                                        "desktop-cli-sign-in",
                                        label,
                                        WebButtonVariant::Primary,
                                        checking,
                                        cx,
                                        move |this, _, cx| this.start_cli_login(provider, cx),
                                    ))
                                },
                            )
                            .child({
                                let variant = if step == CliSetupStep::CheckFailed {
                                    WebButtonVariant::Primary
                                } else {
                                    WebButtonVariant::Ghost
                                };
                                setup_button_with_icon(
                                    "desktop-cli-check",
                                    Some(bruhs_ui::icons::refresh_icon(
                                        px(theme::ICON_XS_PX),
                                        theme::rambutan_300(),
                                        rechecking,
                                        cx,
                                    )),
                                    if rechecking {
                                        "Checking…"
                                    } else {
                                        "Check again"
                                    },
                                    variant,
                                    rechecking || step == CliSetupStep::SigningIn,
                                    cx,
                                    move |this, _, cx| this.recheck_cli_setup(provider, cx),
                                )
                            })
                            .when_some(alternative, |el, alt| {
                                let model_id = alt.model_id.clone();
                                el.child(setup_button(
                                    "desktop-cli-switch-provider",
                                    alt.button_label(),
                                    WebButtonVariant::Ghost,
                                    false,
                                    cx,
                                    move |this, _, cx| {
                                        this.switch_to_ready_model(model_id.clone(), cx)
                                    },
                                ))
                            })
                            .when(step == CliSetupStep::InstallGuide, |el| {
                                el.child(
                                    setup_button(
                                        "desktop-cli-install-guide",
                                        "Install guide",
                                        WebButtonVariant::Primary,
                                        false,
                                        cx,
                                        move |_, _, cx| cx.open_url(setup.install_guide),
                                    )
                                    .child(
                                        svg()
                                            .path(bruhs_ui::icons::EXTERNAL_LINK)
                                            .size(px(theme::ICON_XS_PX)),
                                    ),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_setup_command(
        &self,
        provider: AgentProvider,
        command: String,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement {
        let copy = self.render_copy_button(
            format!("desktop-cli-copy-{}", provider.as_str()).into(),
            "Copy command",
            command.clone(),
            bruhs_ui::icons::COPY,
            cx,
        );
        div()
            .flex()
            .min_w_0()
            .items_center()
            .rounded(px(bruhs_ui::banner::BANNER_RADIUS_PX))
            .bg(theme::longan_950().opacity(0.50))
            .pl_2()
            .pr_0p5()
            .gap_1()
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .py_1()
                    .text_size(px(12.0))
                    .text_color(theme::rambutan_200())
                    .child(command),
            )
            .child(copy.size(px(theme::CONTROL_SM_PX)).flex_shrink_0())
    }

    pub(super) fn is_claude_model(&self) -> bool {
        AgentProvider::for_model(&self.model_id) == AgentProvider::Claude
    }
}

fn setup_button(
    id: &'static str,
    label: impl Into<SharedString>,
    variant: WebButtonVariant,
    disabled: bool,
    cx: &Context<'_, ChatView>,
    press: impl Fn(&mut ChatView, &mut Window, &mut Context<'_, ChatView>) + 'static,
) -> Stateful<Div> {
    setup_button_with_icon(id, None, label, variant, disabled, cx, press)
}

fn setup_button_with_icon(
    id: &'static str,
    icon: Option<AnyElement>,
    label: impl Into<SharedString>,
    variant: WebButtonVariant,
    disabled: bool,
    cx: &Context<'_, ChatView>,
    press: impl Fn(&mut ChatView, &mut Window, &mut Context<'_, ChatView>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    web_button(
        id,
        variant,
        WebButtonSize::Small,
        ButtonState::disabled_if(disabled),
    )
    .debug_selector(move || id.into())
    .aria_label(label.clone())
    .role(Role::Button)
    .children(icon)
    .child(label)
    .when(!disabled, |el| {
        on_press_view(
            el.tab_index(0)
                .focus_visible(|el| el.border_color(theme::persimmon_400())),
            cx,
            press,
        )
    })
}

#[cfg(all(test, unix))]
mod probe_tests;
