//! Codex CLI sign-in, as on the web's auth banner: a status check when a
//! thread switches to a Codex model or the model picker opens, the banner
//! while signed out, and `codex login` while the status is polled.

use super::auth::{desktop_auth_status_after_check, CLAUDE_AUTH_STATUS_TIMEOUT};
use super::*;
use bruhs_models::logic::cli_login::{codex_login_status, CliLogin};

/// The `codex` program to run; tests install a fixture instead.
#[cfg(not(test))]
const CODEX_PROGRAM: &str = "codex";
const CODEX_STATUS_ARGS: &[&str] = &["login", "status"];
const CODEX_LOGIN_ARGS: &[&str] = &["login"];
pub(super) const CODEX_LOGIN_WAITING_MESSAGE: &str = super::auth::CLAUDE_LOGIN_WAITING_MESSAGE;

/// The desktop's status for what `codex login status` said.
fn desktop_codex_status(login: CliLogin) -> DesktopAuthStatus {
    match login {
        CliLogin::SignedIn { method } => DesktopAuthStatus::SignedIn(ClaudeAccount {
            auth_method: method,
            ..ClaudeAccount::default()
        }),
        CliLogin::SignedOut => DesktopAuthStatus::SignedOut(SignedOut::default()),
        CliLogin::Unknown(error) => DesktopAuthStatus::check_failed(error, false),
    }
}

fn codex_command_error(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        "Codex CLI not found. Install it first.".to_string()
    } else {
        error.to_string()
    }
}

pub(super) async fn fetch_codex_status_with(program: &str) -> DesktopAuthStatus {
    let output = bruhs_core::process::background_tokio_command(program)
        .args(CODEX_STATUS_ARGS)
        .kill_on_drop(true)
        .output();
    match timeout(CLAUDE_AUTH_STATUS_TIMEOUT, output).await {
        Ok(Ok(output)) => desktop_codex_status(codex_login_status(
            output.status.success(),
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        )),
        Ok(Err(error)) => DesktopAuthStatus::check_failed(
            codex_command_error(&error),
            error.kind() == std::io::ErrorKind::NotFound,
        ),
        Err(_) => DesktopAuthStatus::check_failed("`codex login status` timed out.".into(), false),
    }
}

async fn poll_codex_until_signed_in(
    program: &str,
    timing: LoginTiming,
) -> Option<DesktopAuthStatus> {
    for _ in 0..timing.poll_attempts {
        sleep(timing.poll_interval).await;
        let status = fetch_codex_status_with(program).await;
        if status.is_authenticated() {
            return Some(status);
        }
    }
    None
}

/// Run `codex login` while polling its status. A poll that finds the login
/// done ends the wait and kills the login process (`kill_on_drop`).
pub(super) async fn run_codex_login_with(program: &str, timing: LoginTiming) -> DesktopAuthStatus {
    let login = timeout(
        timing.login_timeout,
        bruhs_core::process::background_tokio_command(program)
            .args(CODEX_LOGIN_ARGS)
            .kill_on_drop(true)
            .output(),
    );
    tokio::pin!(login);
    let login_result = tokio::select! {
        result = &mut login => result,
        signed_in = poll_codex_until_signed_in(program, timing) => {
            if let Some(status) = signed_in {
                return status;
            }
            login.await
        }
    };
    let status = fetch_codex_status_with(program).await;
    let DesktopAuthStatus::SignedOut(mut signed_out) = status else {
        return status;
    };
    signed_out.message = Some(match login_result {
        Ok(Ok(output)) if output.status.success() => {
            "Still not authenticated. Run `codex login` in a terminal, then click Check again."
                .to_string()
        }
        Ok(Ok(output)) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if stderr.is_empty() {
                "Codex login failed. Run `codex login` in a terminal, then click Check again."
                    .to_string()
            } else {
                format!("Login failed: {stderr}")
            }
        }
        Ok(Err(error)) => format!("Login failed: {}", codex_command_error(&error)),
        Err(_) => "Codex login timed out. Run `codex login` in a terminal, then click Check again."
            .to_string(),
    });
    DesktopAuthStatus::SignedOut(signed_out)
}

/// The program to check with: `codex`, a fixture under test, or nothing
/// when a test installed none or a performance run blocks auth.
pub(super) fn codex_program(cx: &App, enabled: bool) -> Option<String> {
    if !enabled {
        return None;
    }
    #[cfg(feature = "native-performance")]
    if crate::native_performance::block_service(cx, crate::native_performance::Service::Auth) {
        return None;
    }
    #[cfg(not(test))]
    {
        let _ = cx;
        Some(CODEX_PROGRAM.to_string())
    }
    #[cfg(test)]
    {
        cx.try_global::<CodexProbe>()
            .and_then(|probe| probe.0.clone())
    }
}

/// Under test, the fixture that stands in for `codex`.
#[cfg(test)]
pub(crate) struct CodexProbe(pub(crate) Option<String>);

#[cfg(test)]
impl Global for CodexProbe {}

/// Chats restored with a Codex model at launch share one status check (web
/// checks Codex once at launch), so many Codex threads start one process.
#[derive(Default)]
struct InitialCodexChecks {
    pending: Option<Vec<WeakEntity<ChatView>>>,
}

impl Global for InitialCodexChecks {}

impl ChatView {
    /// A chat made with a Codex model learns the sign-in like the web does
    /// at launch, sharing the check with every other such chat.
    pub(super) fn start_initial_codex_auth_check(&mut self, cx: &mut Context<'_, Self>) {
        let Some(program) = codex_program(cx, self.provider_enabled_for_chat(AgentProvider::Codex))
        else {
            return;
        };
        let entity = cx.weak_entity();
        let pending = &mut cx.default_global::<InitialCodexChecks>().pending;
        if let Some(waiters) = pending {
            waiters.push(entity);
            return;
        }
        *pending = Some(vec![entity]);
        let runtime = Arc::clone(&cx.global::<DesktopState>().runtime);
        let (tx, mut rx) = unbounded_channel();
        runtime.spawn(async move {
            let _ = tx.send(fetch_codex_status_with(&program).await);
        });
        cx.spawn(async move |_, cx| {
            let status = rx.recv().await;
            cx.update(|cx| {
                let waiters = cx
                    .global_mut::<InitialCodexChecks>()
                    .pending
                    .take()
                    .unwrap_or_default();
                let Some(status) = status else {
                    return;
                };
                for entity in waiters {
                    entity
                        .update(cx, |view, cx| {
                            // A check the chat started since then is newer.
                            if view.codex_auth.is_none() && !view.codex_auth_checking {
                                view.codex_auth = Some(status.clone());
                                cx.notify();
                            }
                        })
                        .ok();
                }
            });
        })
        .detach();
    }

    pub(super) fn start_codex_auth_check(&mut self, cx: &mut Context<'_, Self>) {
        if self.codex_auth_checking
            || self
                .codex_auth
                .as_ref()
                .is_some_and(DesktopAuthStatus::login_in_flight)
        {
            return;
        }
        let Some(program) = codex_program(cx, self.provider_enabled_for_chat(AgentProvider::Codex))
        else {
            return;
        };
        self.codex_auth_checking = true;
        let previous_message = self
            .codex_auth
            .as_ref()
            .and_then(|status| status.message().map(str::to_string));
        let runtime = Arc::clone(&cx.global::<DesktopState>().runtime);
        let (tx, mut rx) = unbounded_channel();
        runtime.spawn(async move {
            let _ = tx.send(fetch_codex_status_with(&program).await);
        });
        cx.spawn(async move |entity, cx| {
            let status = rx.recv().await;
            entity
                .update(cx, |view, cx| {
                    view.codex_auth_checking = false;
                    if let Some(status) = status {
                        view.codex_auth =
                            Some(desktop_auth_status_after_check(status, previous_message));
                    }
                    cx.notify();
                })
                .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn start_codex_login(&mut self, cx: &mut Context<'_, Self>) {
        let Some(program) = codex_program(cx, self.provider_enabled_for_chat(AgentProvider::Codex))
        else {
            return;
        };
        // The login button only shows while signed out.
        let Some(DesktopAuthStatus::SignedOut(signed_out)) = &mut self.codex_auth else {
            return;
        };
        if self.codex_auth_checking || !signed_out.can_sign_in() {
            return;
        }
        signed_out.login_in_flight = true;
        signed_out.message = Some(CODEX_LOGIN_WAITING_MESSAGE.to_string());
        let runtime = Arc::clone(&cx.global::<DesktopState>().runtime);
        let (tx, mut rx) = unbounded_channel();
        runtime.spawn(async move {
            let _ = tx.send(run_codex_login_with(&program, LoginTiming::default()).await);
        });
        cx.spawn(async move |entity, cx| {
            if let Some(status) = rx.recv().await {
                entity
                    .update(cx, |view, cx| {
                        view.codex_auth = Some(status);
                        cx.notify();
                    })
                    .ok();
            }
        })
        .detach();
        cx.notify();
    }
}

impl ChatView {
    /// `BRUHS_DESKTOP_SMOKE_SCENE=codex-login`: the banner's Log in, for a
    /// real sign-in check in a debug build.
    #[cfg(debug_assertions)]
    pub(crate) fn smoke_start_codex_login(&mut self, cx: &mut Context<'_, Self>) {
        self.start_codex_login(cx);
    }

    /// What the Codex banner knows, for the same check.
    #[cfg(debug_assertions)]
    pub(crate) fn smoke_codex_auth(&self) -> String {
        format!("{:?}", self.codex_auth)
    }
}

#[cfg(all(test, unix))]
mod tests {
    // Named imports: `use super::*` here recurses through `#[gpui::test]`.
    use super::super::{ChatView, ChatViewEvent, DesktopAuthStatus};
    use super::{desktop_codex_status, CodexProbe, CODEX_LOGIN_WAITING_MESSAGE};
    use bruhs_models::agent::AgentProvider;
    use bruhs_models::logic::cli_login::{CliLogin, CliSetupStep};
    use gpui::{AppContext as _, Entity, TestAppContext};
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    /// A `codex` stand-in: signed out until `codex login` runs. Each status
    /// check adds a line to `calls`.
    fn fixture(dir: &std::path::Path) -> String {
        let state = dir.join("signed-in");
        let calls = dir.join("calls");
        let script = dir.join("codex");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\ncase \"$1 $2\" in\n'login status') echo . >> '{calls}'; if [ -f '{state}' ]; then echo 'Logged in using ChatGPT'; else echo 'Not logged in'; exit 1; fi ;;\n'login ') /usr/bin/touch '{state}' ;;\n*) exit 99 ;;\nesac\n",
                state = state.display(),
                calls = calls.display()
            ),
        )
        .expect("write the codex fixture");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .expect("make the codex fixture runnable");
        script.to_string_lossy().into_owned()
    }

    /// The fixture answers on the tokio runtime; wait for its delivery.
    fn wait_for(
        visual: &mut gpui::VisualTestContext,
        chat: &Entity<ChatView>,
        done: impl Fn(&ChatView) -> bool,
    ) {
        for _ in 0..500 {
            visual.run_until_parked();
            if chat.read_with(visual, |chat, _| done(chat)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the codex fixture did not answer");
    }

    #[gpui::test]
    fn codex_setup_guides_installation_then_sign_in(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = bruhs_os::temp::tempdir().expect("fixture dir");
        let program = dir.path().join("codex").to_string_lossy().into_owned();
        let (chat, visual) = super::super::behavior_tests::chat_window(cx);
        let terminal_request = std::rc::Rc::new(std::cell::Cell::new(None));
        let requested = terminal_request.clone();
        let _subscription = visual.update(|_, cx| {
            cx.set_global(CodexProbe(Some(program)));
            cx.subscribe(&chat, move |_, event, _| {
                if let ChatViewEvent::OpenCliSetupTerminal(provider, false) = event {
                    requested.set(Some(*provider));
                }
            })
        });
        visual.simulate_resize(gpui::size(gpui::px(640.0), gpui::px(480.0)));

        chat.update(visual, |chat, cx| chat.set_model("gpt-5.5", cx));
        wait_for(visual, &chat, |chat| chat.codex_auth.is_some());
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        chat.update_in(visual, |chat, window, cx| {
            chat.open_model_picker(window, cx)
        });
        visual.run_until_parked();
        assert!(visual.debug_bounds("desktop-model-picker").is_some());
        assert!(visual
            .debug_bounds("desktop-model-picker-provider-notice")
            .is_none());
        chat.update_in(visual, |chat, window, cx| {
            chat.close_model_picker(window, cx)
        });
        visual.run_until_parked();
        let panel = visual.debug_bounds("desktop-auth-banner").unwrap();
        let copy = visual.debug_bounds("desktop-cli-copy-codex").unwrap();
        let guide = visual.debug_bounds("desktop-cli-install-guide").unwrap();
        let terminal = visual.debug_bounds("desktop-cli-open-terminal").unwrap();
        assert!(visual.debug_bounds("desktop-cli-sign-in").is_none());
        for control in [copy, guide, terminal] {
            assert!(control.left() >= panel.left() && control.right() <= panel.right());
            assert!(control.top() >= panel.top() && control.bottom() <= panel.bottom());
        }
        visual.simulate_click(copy.center(), gpui::Modifiers::default());
        let copied = visual.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
        assert_eq!(copied.as_deref(), Some("npm install -g @openai/codex"));
        visual.simulate_click(terminal.center(), gpui::Modifiers::default());
        assert_eq!(terminal_request.get(), Some(AgentProvider::Codex));

        fixture(dir.path());
        let check = visual.debug_bounds("desktop-cli-check").unwrap();
        visual.simulate_click(check.center(), gpui::Modifiers::default());
        wait_for(
            visual,
            &chat,
            |chat| matches!(&chat.codex_auth, Some(DesktopAuthStatus::SignedOut(status)) if status.step() == CliSetupStep::SignIn),
        );
        chat.read_with(visual, |chat, _| {
            assert!(!chat.codex_auth.as_ref().unwrap().is_authenticated());
        });
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        assert!(visual.debug_bounds("desktop-auth-banner").is_some());
        assert!(visual.debug_bounds("desktop-cli-install-guide").is_none());
        assert!(visual.debug_bounds("desktop-cli-open-terminal").is_none());

        // Log in: the poll sees the fixture signed in and the banner goes.
        let sign_in = visual.debug_bounds("desktop-cli-sign-in").unwrap();
        visual.simulate_click(sign_in.center(), gpui::Modifiers::default());
        chat.read_with(visual, |chat, _| {
            assert_eq!(
                chat.codex_auth
                    .as_ref()
                    .and_then(DesktopAuthStatus::message),
                Some(CODEX_LOGIN_WAITING_MESSAGE)
            );
        });
        wait_for(visual, &chat, |chat| {
            chat.codex_auth
                .as_ref()
                .is_some_and(DesktopAuthStatus::is_authenticated)
        });
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        assert!(visual.debug_bounds("desktop-auth-banner").is_none());
    }

    /// The reported Windows bug looked like a dead button: Check again ran,
    /// found Codex missing again, and the banner stayed the same. Now the
    /// check stays visibly busy, then says it ran; the install step has no
    /// PATH advice, and Install watches for the CLI to appear.
    #[gpui::test]
    fn check_again_reports_back_and_install_watches_for_the_cli(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = bruhs_os::temp::tempdir().expect("fixture dir");
        let program = dir.path().join("codex").to_string_lossy().into_owned();
        let (chat, visual) = super::super::behavior_tests::chat_window(cx);
        visual.update(|_, cx| cx.set_global(CodexProbe(Some(program))));
        visual.simulate_resize(gpui::size(gpui::px(640.0), gpui::px(480.0)));
        chat.update(visual, |chat, cx| chat.set_model("gpt-5.5", cx));
        wait_for(visual, &chat, |chat| chat.codex_auth.is_some());
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        chat.read_with(visual, |chat, _| {
            assert_eq!(chat.cli_setup_note_text(), None);
        });
        assert!(visual.debug_bounds("desktop-cli-setup-note").is_none());

        let check = visual.debug_bounds("desktop-cli-check").unwrap();
        visual.simulate_click(check.center(), gpui::Modifiers::default());
        wait_for(visual, &chat, |chat| !chat.codex_auth_checking);
        // Still within the minimum busy time: no verdict yet.
        chat.read_with(visual, |chat, _| {
            assert_eq!(chat.cli_setup_note_text(), None);
        });
        visual.executor().advance_clock(Duration::from_millis(
            bruhs_models::logic::cli_login::CHECK_MIN_VISIBLE_MS + 50,
        ));
        visual.run_until_parked();
        chat.read_with(visual, |chat, _| {
            assert_eq!(
                chat.cli_setup_note_text(),
                Some("Checked again: still not installed.")
            );
        });
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        assert!(visual.debug_bounds("desktop-cli-setup-note").is_some());

        let install = visual.debug_bounds("desktop-cli-open-terminal").unwrap();
        visual.simulate_click(install.center(), gpui::Modifiers::default());
        chat.read_with(visual, |chat, _| {
            // The earlier verdict still holds until the next check.
            assert_eq!(
                chat.cli_setup_note_text(),
                Some("Checked again: still not installed.")
            );
        });

        // The CLI arrives; the watch's next check finds it without a click.
        fixture(dir.path());
        visual.executor().advance_clock(Duration::from_millis(
            bruhs_models::logic::cli_login::INSTALL_WATCH_INTERVAL_MS + 50,
        ));
        wait_for(
            visual,
            &chat,
            |chat| matches!(&chat.codex_auth, Some(DesktopAuthStatus::SignedOut(status)) if status.step() == CliSetupStep::SignIn),
        );
    }

    #[gpui::test]
    fn install_shows_that_the_banner_is_watching(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = bruhs_os::temp::tempdir().expect("fixture dir");
        let program = dir.path().join("codex").to_string_lossy().into_owned();
        let (chat, visual) = super::super::behavior_tests::chat_window(cx);
        visual.update(|_, cx| cx.set_global(CodexProbe(Some(program))));
        visual.simulate_resize(gpui::size(gpui::px(640.0), gpui::px(480.0)));
        chat.update(visual, |chat, cx| chat.set_model("gpt-5.5", cx));
        wait_for(visual, &chat, |chat| chat.codex_auth.is_some());
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        let install = visual.debug_bounds("desktop-cli-open-terminal").unwrap();
        visual.simulate_click(install.center(), gpui::Modifiers::default());
        chat.read_with(visual, |chat, _| {
            assert_eq!(
                chat.cli_setup_note_text(),
                Some("Watching for the install to finish…")
            );
        });
    }

    /// Like the web's launch check, chats made with a Codex model, as at a
    /// restore, learn the sign-in, and they share one `codex login status`.
    #[gpui::test]
    fn restored_codex_chats_share_one_sign_in_check(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = bruhs_os::temp::tempdir().expect("fixture dir");
        let program = fixture(dir.path());
        cx.update(|cx| {
            bruhs_ui::init(cx);
            bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
            crate::theme::apply_bruhs_theme(cx);
            cx.set_global(crate::app_state::DesktopState::new().expect("desktop state"));
            cx.set_global(CodexProbe(Some(program)));
        });
        let project = dir.path().to_string_lossy().into_owned();
        let made = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = made.clone();
        let (_root, visual) = cx.add_window_view(|window, cx| {
            let chats: Vec<Entity<ChatView>> = (0..2)
                .map(|_| {
                    cx.new(|cx| {
                        ChatView::new_with_model_and_project_path(
                            "gpt-5.5".into(),
                            project.clone(),
                            window,
                            cx,
                        )
                    })
                })
                .collect();
            let first = chats[0].clone();
            *capture.borrow_mut() = chats;
            bruhs_ui::Root::new(first, window, cx)
        });
        let chats = made.borrow().clone();
        for chat in &chats {
            wait_for(visual, chat, |chat| chat.codex_auth.is_some());
            chat.read_with(visual, |chat, _| {
                assert!(!chat.codex_auth.as_ref().unwrap().is_authenticated());
            });
        }
        let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap_or_default();
        assert_eq!(calls.lines().count(), 1, "both chats share one check");
    }

    #[gpui::test]
    fn missing_codex_banner_offers_switching_to_ready_provider(cx: &mut TestAppContext) {
        use bruhs_core::agent::health::{ProviderHealth, Status};
        cx.executor().allow_parking();
        let dir = bruhs_os::temp::tempdir().expect("fixture dir");
        let missing = dir.path().join("codex").to_string_lossy().into_owned();
        let (chat, visual) = super::super::behavior_tests::chat_window(cx);
        let switched = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
        let recorded = switched.clone();
        let _subscription = visual.update(|_, cx| {
            cx.set_global(CodexProbe(Some(missing)));
            cx.subscribe(&chat, move |_, event, _| {
                if let ChatViewEvent::SelectModel(model) = event {
                    *recorded.borrow_mut() = Some(model.clone());
                }
            })
        });
        visual.simulate_resize(gpui::size(gpui::px(640.0), gpui::px(480.0)));

        chat.update(visual, |chat, cx| {
            chat.set_model("gpt-5.5", cx);
            chat.set_provider_health(
                vec![
                    ProviderHealth::new(AgentProvider::Codex, Status::NotInstalled),
                    ProviderHealth::new(AgentProvider::Cursor, Status::SignedIn),
                ],
                Vec::new(),
                cx,
            );
        });
        wait_for(visual, &chat, |chat| chat.codex_auth.is_some());
        chat.read_with(visual, |chat, _| {
            let alt = chat
                .ready_switch_alternative()
                .expect("ready Cursor alternative");
            assert_eq!(alt.model_id, "cursor/default");
            assert_eq!(alt.button_label(), "Use Cursor");
        });

        // When Claude Code is signed in, it is preferred first and clicking it switches immediately.
        chat.update(visual, |chat, cx| {
            chat.apply_provider_auth_status(
                AgentProvider::Claude,
                DesktopAuthStatus::SignedIn(Default::default()),
                cx,
            );
        });
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        let panel = visual.debug_bounds("desktop-auth-banner").unwrap();
        let switch = visual.debug_bounds("desktop-cli-switch-provider").unwrap();
        assert!(switch.left() >= panel.left() && switch.right() <= panel.right());
        assert!(switch.top() >= panel.top() && switch.bottom() <= panel.bottom());

        visual.simulate_click(switch.center(), gpui::Modifiers::default());
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        assert_eq!(
            switched.borrow().as_deref(),
            Some(bruhs_models::agent::DEFAULT_AGENT_MODEL)
        );
        chat.read_with(visual, |chat, _| {
            assert_eq!(chat.model_id, bruhs_models::agent::DEFAULT_AGENT_MODEL);
        });
        assert!(visual.debug_bounds("desktop-auth-banner").is_none());
    }

    #[test]
    fn codex_status_maps_to_the_desktop_banner_state() {
        assert!(desktop_codex_status(CliLogin::SignedIn { method: None }).is_authenticated());
        let unknown = desktop_codex_status(CliLogin::Unknown("Codex reported: boom".into()));
        assert!(!unknown.is_authenticated());
        let DesktopAuthStatus::SignedOut(signed_out) = unknown else {
            unreachable!()
        };
        assert_eq!(signed_out.error.as_deref(), Some("Codex reported: boom"));
    }
}
