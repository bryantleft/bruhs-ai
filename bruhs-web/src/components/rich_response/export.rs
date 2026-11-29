use super::*;
use crate::ui::{Icon, Tooltip};

#[component]
pub fn ExportResponseTrigger(open: RwSignal<bool>) -> impl IntoView {
    view! {
        <Tooltip tip="Export reply">
            <button
                type="button"
                class=move || {
                    let active = if open.get() {
                        "bg-longan-800/70 text-rambutan-100"
                    } else {
                        "text-rambutan-500 hover:bg-longan-800/60 hover:text-rambutan-100"
                    };
                    format!(
                        "inline-flex size-6 shrink-0 items-center justify-center rounded-seed transition-colors cursor-pointer {active}"
                    )
                }
                aria-label="Export reply"
                title="Export reply"
                aria-expanded=move || open.get().to_string()
                on:click=move |ev: leptos::ev::MouseEvent| {
                    ev.stop_propagation();
                    open.update(|is_open| *is_open = !*is_open);
                }
            >
                <Icon name="download" size=15 />
            </button>
        </Tooltip>
    }
}

#[component]
pub fn ExportResponsePanel(
    open: RwSignal<bool>,
    markdown: Signal<String>,
    project_path: Signal<Option<String>>,
    scope: String,
) -> impl IntoView {
    let include_remote = RwSignal::new(false);
    let include_state = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let exported = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let scope = StoredValue::new(scope);
    view! {
        <Show when=move || open.get()>
            <div
                class="mt-1.5 flex w-full max-w-[360px] flex-col gap-2.5 rounded-grape bg-longan-900/95 p-3.5 text-label-sm text-rambutan-300 shadow-lg shadow-black/25 inset-ring inset-ring-longan-700/70"
                role="group"
                aria-label="Export reply"
                on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                    if ev.key() == "Escape" {
                        ev.stop_propagation();
                        open.set(false);
                    }
                }
            >
                <div class="flex items-center justify-between gap-2">
                    <div class="flex items-center gap-1.5">
                        <Icon name="download" size=13 class="shrink-0 text-persimmon-400" />
                        <span class="text-label font-medium text-rambutan-100">"Export reply"</span>
                        <span class="rounded-full bg-longan-800/80 px-1.5 py-0.5 text-[10px] font-medium uppercase tracking-wide text-rambutan-400 inset-ring inset-ring-longan-700/60">
                            "ZIP"
                        </span>
                    </div>
                    <button
                        type="button"
                        class="inline-flex size-6 items-center justify-center rounded-seed text-rambutan-500 transition-colors hover:bg-longan-800/60 hover:text-rambutan-100 cursor-pointer"
                        aria-label="Close export options"
                        title="Close"
                        on:click=move |_| open.set(false)
                    >
                        <Icon name="x" size=13 />
                    </button>
                </div>

                <div class="flex flex-col gap-1.5">
                    <label class="flex cursor-pointer items-start gap-2.5 rounded-seed bg-longan-950/50 px-2.5 py-2 inset-ring inset-ring-longan-800/80 transition-colors hover:bg-longan-800/40">
                        <input
                            type="checkbox"
                            class="mt-0.5 size-3.5 shrink-0 cursor-pointer accent-persimmon-500"
                            prop:checked=move || include_remote.get()
                            on:change=move |event| {
                                include_remote.set(event_target_checked(&event));
                                exported.set(false);
                            }
                        />
                        <span class="flex min-w-0 flex-col gap-0.5">
                            <span class="text-label-sm font-medium text-rambutan-200">"Include external media"</span>
                            <span class="text-[11px] leading-snug text-rambutan-500">
                                {move || if include_remote.get() {
                                    "Downloads linked remote media into the archive."
                                } else {
                                    "Keeps remote links; local media and widgets are included."
                                }}
                            </span>
                        </span>
                    </label>

                    <label class="flex cursor-pointer items-start gap-2.5 rounded-seed bg-longan-950/50 px-2.5 py-2 inset-ring inset-ring-longan-800/80 transition-colors hover:bg-longan-800/40">
                        <input
                            type="checkbox"
                            class="mt-0.5 size-3.5 shrink-0 cursor-pointer accent-persimmon-500"
                            prop:checked=move || include_state.get()
                            on:change=move |event| {
                                include_state.set(event_target_checked(&event));
                                exported.set(false);
                            }
                        />
                        <span class="flex min-w-0 flex-col gap-0.5">
                            <span class="text-label-sm font-medium text-rambutan-200">"Include saved widget values"</span>
                            <span class="text-[11px] leading-snug text-rambutan-500">
                                "Includes text and inputs entered in interactive widgets."
                            </span>
                        </span>
                    </label>
                </div>

                <div class="flex items-center justify-between gap-2 pt-0.5">
                    <div class="flex items-center gap-2">
                        <button
                            type="button"
                            disabled=move || busy.get()
                            class=button_class(ButtonVariant::Primary, ButtonSize::Small, "gap-1.5")
                            on:click=move |_| {
                                busy.set(true);
                                exported.set(false);
                                error.set(None);
                                let markdown = markdown.get_untracked();
                                let project = project_path.get_untracked();
                                let scope = scope.get_value();
                                let remote = include_remote.get_untracked();
                                let state = include_state.get_untracked();
                                leptos::task::spawn_local(async move {
                                    match client::export(&markdown, project.as_deref(), &scope, remote, state).await {
                                        Ok(()) => {
                                            let _ = exported.try_set(true);
                                        }
                                        Err(reason) => {
                                            let _ = error.try_set(Some(reason));
                                        }
                                    }
                                    let _ = busy.try_set(false);
                                });
                            }
                        >
                            <Icon name="download" size=12 />
                            <span>{move || if busy.get() { "Preparing bundle…" } else { "Download ZIP" }}</span>
                        </button>
                        <Show when=move || exported.get()>
                            <span class="inline-flex items-center gap-1 text-[11px] text-pandan-400" role="status">
                                <Icon name="check" size=12 />
                                "Downloaded"
                            </span>
                        </Show>
                    </div>
                    <button
                        type="button"
                        class=button_class(ButtonVariant::Ghost, ButtonSize::Small, "text-rambutan-400")
                        on:click=move |_| open.set(false)
                    >
                        "Close"
                    </button>
                </div>

                <Show when=move || error.get().is_some()>
                    <p class="rounded-seed bg-lychee-500/10 px-2.5 py-1.5 text-[11px] text-lychee-300 inset-ring inset-ring-lychee-500/20" role="status">
                        {move || error.get()}
                    </p>
                </Show>
            </div>
        </Show>
    }
}
