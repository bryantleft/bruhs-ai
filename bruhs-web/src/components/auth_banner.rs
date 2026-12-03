//! Setup for the selected model's CLI, directly above the composer.

use bruhs_models::agent::provider_for_model_id;
use bruhs_models::logic::cli_login::{CliSetup, CliSetupStep};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::auth::{CliAuth, CliAuthSignals, SetupSelection};
use crate::components::terminal_panel::open_cli_setup_terminal;
use crate::state::{ActiveTerminalId, TerminalOpen, TerminalSessions};
use crate::ui::{
    button_class, write_clipboard, Button, ButtonSize, ButtonVariant, Icon, ResetTimer,
};

#[component]
pub fn AuthBanner(#[prop(into)] project_path: Signal<Option<String>>) -> impl IntoView {
    let current_model = expect_context::<crate::state::CurrentModel>().0;
    let auth = expect_context::<CliAuthSignals>();
    let selection = Memo::new(move |_| {
        let model = current_model.get();
        let provider = provider_for_model_id(&model);
        (
            provider,
            SetupSelection {
                model: (provider == bruhs_models::agent::AgentProvider::Acp).then_some(model),
                project: if provider.is_external() {
                    project_path.get()
                } else {
                    None
                },
            },
        )
    });
    Effect::new(move |_| {
        let (provider, model) = selection.get();
        if provider.is_external() {
            auth.check_selection(provider, model);
        }
    });
    let panel = Memo::new(move |_| {
        let (provider, model) = selection.get();
        let setup = CliSetup::for_provider(provider)?;
        let status = auth.for_provider(setup.provider)?;
        status
            .with(|status| {
                (status.selection == model)
                    .then(|| status.step(setup))
                    .flatten()
            })
            .map(|step| (setup, step))
    });
    move || {
        let (setup, step) = panel.get()?;
        let status = auth.for_provider(setup.provider)?;
        Some(view! { <SetupPanel setup step status auth /> })
    }
}

#[component]
fn SetupPanel(
    setup: CliSetup,
    step: CliSetupStep,
    status: RwSignal<CliAuth>,
    auth: CliAuthSignals,
) -> impl IntoView {
    let terminal_sign_in = step == CliSetupStep::TerminalSetup;
    let command = status.with_untracked(|auth| match &auth.status {
        Some(status) => step.command_for_status(setup, status),
        None => step.command(setup),
    });
    let signing_in = step == CliSetupStep::SigningIn;
    let checking = move || status.with(CliAuth::checking);
    let alternative = Memo::new(move |_| {
        (!signing_in)
            .then(|| auth.ready_alternative(setup.provider))
            .flatten()
    });
    let set_current_model = expect_context::<crate::state::SetCurrentModel>().0;
    let crate::state::LastComposerModel(last_model) =
        expect_context::<crate::state::LastComposerModel>();
    let crate::state::ActiveThreadId(active_thread) =
        expect_context::<crate::state::ActiveThreadId>();
    let crate::state::SetThreadsSignal(set_threads) =
        expect_context::<crate::state::SetThreadsSignal>();
    let catalog = expect_context::<crate::thread_catalog::ThreadCatalog>();
    let switch_model = move |id: String| {
        batch(|| {
            if let Some(thread_id) = active_thread.get_untracked() {
                set_threads.maybe_update(|rows| {
                    let Some(thread) = rows.iter_mut().find(|row| row.id == thread_id) else {
                        return false;
                    };
                    if thread.composer_model.as_deref() == Some(id.as_str()) {
                        return false;
                    }
                    let original = thread.clone();
                    thread.composer_model = Some(id.clone());
                    catalog.persist(Some(original), thread.clone());
                    true
                });
            }
            last_model.set(Some(id.clone()));
            set_current_model.set(id);
        });
    };
    let warning = matches!(
        step,
        CliSetupStep::Install | CliSetupStep::InstallGuide | CliSetupStep::CheckFailed
    );
    let problem =
        move || status.with(|auth| auth.status.as_ref().and_then(|status| status.error.clone()));

    view! {
        <div data-cli-setup=setup.provider.as_str() class="mx-auto mb-2 flex w-full max-w-3xl shrink-0 flex-col gap-2.5 rounded-grape bg-longan-800/75 p-3 inset-ring inset-ring-white/10">
            <div class="flex min-w-0 items-start gap-2.5" role="status">
                <div class=if warning {
                    "flex size-7 shrink-0 items-center justify-center rounded-seed bg-durian-300/12 text-durian-300"
                } else {
                    "flex size-7 shrink-0 items-center justify-center rounded-seed bg-rambutan-400/12 text-rambutan-400"
                }><Icon name="terminal" size=16 /></div>
                <div class="min-w-0">
                    <p class="text-label-md font-semibold text-rambutan-100">{step.title(setup)}</p>
                    <p class="mt-0.5 text-label-sm text-rambutan-400">{step.detail(setup, "on the Bruhs server")}</p>
                    {matches!(step, CliSetupStep::CheckFailed | CliSetupStep::ConfigureAcp | CliSetupStep::TerminalSetup).then(|| view! {
                        <p class="mt-0.5 line-clamp-2 break-words text-label-sm text-durian-200" title=problem>{problem}</p>
                    })}
                </div>
            </div>
            <div class="flex min-w-0 flex-wrap items-center gap-2">
                {command.map(|command| view! {
                    <div class="min-w-0 flex-1 basis-60"><SetupCommand command /></div>
                })}
                <div class="flex max-w-full flex-wrap items-center gap-1">
                    {matches!(step, CliSetupStep::Install | CliSetupStep::TerminalSetup).then(|| view! {
                        <OpenSetupTerminal setup sign_in=terminal_sign_in />
                    })}
                    {(step == CliSetupStep::ConfigureAcp).then(|| view! {
                        <a href=format!("{}/api/agent-extensions/ui#providers", crate::api::BASE_URL)
                            target="_blank" rel="noopener noreferrer"
                            class=button_class(ButtonVariant::Primary, ButtonSize::Small, "")>
                            "Configure agent"
                        </a>
                    })}
                    {matches!(step, CliSetupStep::SignIn | CliSetupStep::SignInIncomplete).then(|| view! {
                        <Button
                            variant=ButtonVariant::Primary
                            size=ButtonSize::Small
                            disabled=Signal::derive(checking)
                            on_click=Callback::new(move |_| auth.sign_in(setup))
                        >{if step == CliSetupStep::SignIn { "Sign in" } else { "Try sign-in again" }}</Button>
                    })}
                    <Button
                        variant=if step == CliSetupStep::CheckFailed { ButtonVariant::Primary } else { ButtonVariant::Ghost }
                        size=ButtonSize::Small
                        disabled=Signal::derive(move || signing_in || checking())
                        on_click=Callback::new(move |_| auth.check(setup.provider))
                    >{move || if checking() { "Checking…" } else { "Check again" }}</Button>
                    {move || alternative.get().map(|alt| {
                        let model_id = alt.model_id.clone();
                        let label = alt.button_label();
                        view! {
                            <button
                                type="button"
                                data-cli-switch=model_id.clone()
                                class=button_class(ButtonVariant::Ghost, ButtonSize::Small, "")
                                on:click=move |_| switch_model(model_id.clone())
                            >
                                {label}
                            </button>
                        }
                    })}
                    {matches!(step, CliSetupStep::Install | CliSetupStep::InstallGuide).then(|| view! {
                        <a href=setup.install_guide target="_blank" rel="noopener noreferrer"
                            class=button_class(if step == CliSetupStep::InstallGuide { ButtonVariant::Primary } else { ButtonVariant::Ghost }, ButtonSize::Small, "")>
                            "Install guide" <Icon name="external-link" size=12 />
                        </a>
                    })}
                </div>
            </div>
        </div>
    }
}

#[component]
fn OpenSetupTerminal(setup: CliSetup, sign_in: bool) -> impl IntoView {
    let sessions = expect_context::<TerminalSessions>();
    let active = expect_context::<ActiveTerminalId>();
    let open = expect_context::<TerminalOpen>();
    let opening = RwSignal::new(false);
    let failed = RwSignal::new(false);
    let launch = move |_| {
        if opening.get_untracked() {
            return;
        }
        opening.set(true);
        failed.set(false);
        spawn_local(async move {
            if let Err(error) =
                open_cli_setup_terminal(setup.provider, sign_in, sessions, active, open).await
            {
                log::warn!("open setup terminal: {error}");
                failed.try_set(true);
            }
            opening.try_set(false);
        });
    };
    view! {
        <Button
            variant=ButtonVariant::Primary
            size=ButtonSize::Small
            disabled=opening
            on_click=Callback::new(launch)
        >{move || if opening.get() {
            "Opening terminal…"
        } else if sign_in {
            "Open Terminal"
        } else {
            "Install"
        }}</Button>
        {move || failed.get().then(|| view! {
            <span role="status" class="basis-full text-label-sm text-durian-200">
                "Couldn’t open Terminal. Copy the command to run it manually."
            </span>
        })}
    }
}

#[component]
fn SetupCommand(command: String) -> impl IntoView {
    let command_to_copy = StoredValue::new(command.clone());
    let (copied, set_copied) = signal(None);
    let reset = ResetTimer::new();
    let copy = move |_| {
        let command = command_to_copy.get_value();
        spawn_local(async move {
            let ok = write_clipboard(&command).await.is_ok();
            set_copied.try_set(Some(ok));
            if ok {
                reset.after(1_500, move || {
                    set_copied.try_set(None);
                });
            } else {
                reset.cancel();
            }
        });
    };
    view! {
        <div class="flex min-w-0 items-center gap-1 rounded-grape bg-longan-950/50 pl-2 pr-0.5">
            <code class="min-w-0 flex-1 select-text break-words py-1 text-label-sm text-rambutan-200">{command}</code>
            <button type="button" aria-label="Copy command" title="Copy command"
                class=button_class(ButtonVariant::Ghost, ButtonSize::IconSmall, "shrink-0")
                on:click=copy>
                {move || if copied.get() == Some(true) {
                    view! { <Icon name="check" size=16 class="text-pandan-400" /> }
                } else {
                    view! { <Icon name="copy" size=16 /> }
                }}
            </button>
        </div>
        <span role="status" class=move || if copied.get() == Some(false) { "text-label-sm text-durian-200" } else { "sr-only" }>
            {move || match copied.get() {
                Some(true) => "Command copied.",
                Some(false) => "Couldn’t copy the command. Select it to copy manually.",
                None => "",
            }}
        </span>
    }
}
