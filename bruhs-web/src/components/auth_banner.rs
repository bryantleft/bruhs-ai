//! Setup for the selected model's CLI, directly above the composer.

use bruhs_models::agent::provider_for_model_id;
use bruhs_models::logic::cli_login::{CliSetup, CliSetupStep};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::auth::{CliAuth, CliAuthSignals};
use crate::components::terminal_panel::open_cli_setup_terminal;
use crate::state::{ActiveTerminalId, TerminalOpen, TerminalSessions};
use crate::ui::{
    button_class, write_clipboard, Button, ButtonSize, ButtonVariant, Icon, ResetTimer,
};

#[component]
pub fn AuthBanner() -> impl IntoView {
    let current_model = expect_context::<crate::state::CurrentModel>().0;
    let auth = expect_context::<CliAuthSignals>();
    let panel = Memo::new(move |_| {
        let setup = CliSetup::for_provider(provider_for_model_id(&current_model.get()))?;
        let status = auth.for_provider(setup.provider)?;
        status
            .with(|status| status.step(setup))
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
    let signing_in = step == CliSetupStep::SigningIn;
    let checking = move || status.with(CliAuth::checking);
    let warning = matches!(step, CliSetupStep::Install | CliSetupStep::CheckFailed);
    let problem =
        move || status.with(|auth| auth.status.as_ref().and_then(|status| status.error.clone()));

    view! {
        <div data-cli-setup=setup.provider.as_str() class="mx-auto mb-2 flex w-full max-w-3xl shrink-0 flex-wrap items-end gap-x-4 gap-y-2 rounded-grape bg-longan-800/75 px-3 py-2 inset-ring inset-ring-white/10">
            <div class="flex min-w-0 flex-1 basis-64 flex-col gap-2">
                <div class="flex min-w-0 items-start gap-2.5" role="status">
                    <Icon name="terminal" size=16 class=if warning { "mt-0.5 shrink-0 text-durian-300" } else { "mt-0.5 shrink-0 text-rambutan-400" } />
                    <div class="min-w-0">
                        <p class="text-label-md font-medium text-rambutan-100">{step.title(setup)}</p>
                        <p class="mt-0.5 text-label-sm text-rambutan-400">{step.detail("on the Bruhs server")}</p>
                        {(step == CliSetupStep::CheckFailed).then(|| view! {
                            <p class="mt-0.5 line-clamp-2 break-words text-label-sm text-durian-200" title=problem>{problem}</p>
                        })}
                    </div>
                </div>
                {step.command(setup).map(|command| view! { <SetupCommand command /> })}
            </div>
            <div class="flex max-w-full flex-wrap items-center gap-1.5">
                {(step == CliSetupStep::Install).then(|| view! { <OpenSetupTerminal setup /> })}
                {matches!(step, CliSetupStep::SignIn | CliSetupStep::SignInIncomplete).then(|| view! {
                    <Button
                        variant=ButtonVariant::Primary
                        size=ButtonSize::Small
                        disabled=Signal::derive(checking)
                        on_click=Callback::new(move |_| auth.sign_in(setup))
                    >{if step == CliSetupStep::SignIn { "Sign in" } else { "Try sign-in again" }}</Button>
                })}
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Small
                    disabled=Signal::derive(move || signing_in || checking())
                    on_click=Callback::new(move |_| auth.check(setup.provider))
                >{move || if checking() { "Checking…" } else { "Check again" }}</Button>
                {(step == CliSetupStep::Install).then(|| view! {
                    <a href=setup.install_guide target="_blank" rel="noopener noreferrer"
                        class=button_class(ButtonVariant::Ghost, ButtonSize::Small, "")>
                        "Install guide" <Icon name="external-link" size=12 />
                    </a>
                })}
            </div>
        </div>
    }
}

#[component]
fn OpenSetupTerminal(setup: CliSetup) -> impl IntoView {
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
                open_cli_setup_terminal(setup.provider, sessions, active, open).await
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
        >{move || if opening.get() { "Opening terminal…" } else { "Open terminal" }}</Button>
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
