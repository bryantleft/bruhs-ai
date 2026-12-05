use std::sync::Arc;

use bruhs_models::agent::AgentProvider;
use bruhs_models::agent_extensions::{quota_countdown, QuotaWindow, UsageLimitAccount};
use bruhs_models::logic::menu::{menu_origin, MenuRect};
use bruhs_models::num::ToFloatLossy;
use leptos::html::{Button as ButtonElement, Div};
use leptos::portal::Portal;
use leptos::prelude::*;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};

use crate::components::provider::provider_logo_src;
use crate::ui::{button_class, BrandMark, Button, ButtonSize, ButtonVariant, Icon};

use super::now_unix_secs;

pub(super) type RedeemCredit = Callback<(bruhs_models::Uuid, Callback<Result<(), String>>)>;

#[component]
pub(super) fn QuotaLimit(
    #[prop(optional)] quota: Option<QuotaWindow>,
    #[prop(optional)] account: Option<Arc<UsageLimitAccount>>,
    #[prop(optional)] redeem: Option<RedeemCredit>,
    #[prop(optional, into)] busy: Signal<bool>,
) -> impl IntoView {
    let anchor = NodeRef::<ButtonElement>::new();
    let open = RwSignal::new(false);
    let close = Callback::new(move |restore_focus: bool| {
        open.set(false);
        if restore_focus {
            if let Some(button) = anchor.get_untracked() {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = button.focus_with_options(&options);
            }
        }
    });
    let trigger = quota.as_ref().map(|window| {
        let now = now_unix_secs();
        let used = window.used_percent.clamp(0., 100.);
        let (fill, text) = if used >= 85.0 {
            ("bg-lychee-400", "text-lychee-300")
        } else if used >= 65.0 {
            ("bg-persimmon-400", "text-persimmon-300")
        } else {
            ("bg-pandan-400", "text-pandan-300")
        };
        let reset = window.resets_at.map(|at| {
            if at <= now {
                "Resets soon".to_owned()
            } else {
                format!("Resets {}", quota_countdown(at, now))
            }
        });
        view! {
            <span class="flex w-full flex-col gap-1.5">
                <span class="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5">
                    <span class="min-w-0 break-words">{window.name.clone()}</span>
                    <span class="ml-auto flex items-center gap-2">
                        {reset.map(|label| view! { <span class="text-rambutan-400">{label}</span> })}
                        <span class=format!("font-medium tabular-nums {text}")>{format!("{used:.0}% used")}</span>
                        <Icon name="chevron-right" size=12 class="text-rambutan-400" />
                    </span>
                </span>
                <span aria-hidden="true" class="block h-1.5 w-full overflow-hidden rounded-orb bg-longan-800">
                    <span class=format!("block h-full rounded-orb {fill}") style:width=format!("{used:.1}%")></span>
                </span>
            </span>
        }
    });
    view! {
        <button
            node_ref=anchor
            type="button"
            data-testid="usage-quota-limit"
            disabled=move || busy.get()
            aria-haspopup="dialog"
            aria-expanded=move || if open.get() { "true" } else { "false" }
            class=button_class(ButtonVariant::Ghost, ButtonSize::Small, "w-full justify-start text-left")
            class=("bg-longan-800", move || open.get())
            on:click=move |_| {
                if !busy.get_untracked() {
                    open.update(|value| *value = !*value);
                }
            }
        >
            {trigger.map_or_else(|| "Reset credits".into_any(), IntoAny::into_any)}
        </button>
        <Show when=move || open.get()>
            {
                let quota = quota.clone();
                let account = account.clone();
                view! {
                    <Portal>
                        <LimitPopover anchor=anchor quota=quota.clone() account=account.clone() redeem=redeem busy=busy close=close />
                    </Portal>
                }
            }
        </Show>
    }
}

#[component]
fn LimitPopover(
    anchor: NodeRef<ButtonElement>,
    quota: Option<QuotaWindow>,
    account: Option<Arc<UsageLimitAccount>>,
    redeem: Option<RedeemCredit>,
    busy: Signal<bool>,
    close: Callback<bool>,
) -> impl IntoView {
    let now = now_unix_secs();
    let panel = NodeRef::<Div>::new();
    let position = RwSignal::new(None::<(f64, f64)>);
    let confirming = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let place = move || {
        let (Some(anchor), Some(panel), Some(window)) = (
            anchor.try_get_untracked().flatten(),
            panel.try_get_untracked().flatten(),
            web_sys::window(),
        ) else {
            return;
        };
        let dimension =
            |value: Result<JsValue, JsValue>| value.ok().and_then(|value| value.as_f64());
        let Some(viewport) = dimension(window.inner_width()).zip(dimension(window.inner_height()))
        else {
            return;
        };
        let trigger = anchor.get_bounding_client_rect();
        let bounds = panel.get_bounding_client_rect();
        let origin = menu_origin(
            MenuRect {
                left: trigger.left(),
                top: trigger.top(),
                width: trigger.width(),
                height: trigger.height(),
            },
            (bounds.width(), bounds.height()),
            viewport,
        );
        if position.get_untracked() != Some(origin) {
            position.set(Some(origin));
        }
    };
    Effect::new(move |_| {
        if panel.get().is_some() {
            confirming.track();
            error.track();
            request_animation_frame(place);
        }
    });
    panel.on_load(move |panel| {
        request_animation_frame(move || {
            place();
            queue_microtask(move || {
                let _ = panel.focus();
            });
        });
    });
    let dismiss = move |restore_focus| {
        if !busy.get_untracked() {
            close.run(restore_focus);
        }
    };
    let resize = window_event_listener(leptos::ev::resize, move |_| place());
    let scroll = Closure::<dyn FnMut()>::new(place);
    let window = window();
    let _ = window.add_event_listener_with_callback_and_bool(
        "scroll",
        scroll.as_ref().unchecked_ref(),
        true,
    );
    let scroll = StoredValue::new_local((window, scroll));
    let outside = window_event_listener(leptos::ev::pointerdown, move |event| {
        let target = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Node>().ok());
        let inside = panel
            .get_untracked()
            .is_some_and(|panel| panel.contains(target.as_ref()))
            || anchor
                .get_untracked()
                .is_some_and(|anchor| anchor.contains(target.as_ref()));
        if !inside {
            dismiss(false);
        }
    });
    on_cleanup(move || {
        resize.remove();
        outside.remove();
        scroll.try_with_value(|(window, scroll)| {
            let _ = window.remove_event_listener_with_callback_and_bool(
                "scroll",
                scroll.as_ref().unchecked_ref(),
                true,
            );
        });
    });

    let provider_name = account
        .as_ref()
        .map(|account| account.provider.as_str())
        .or_else(|| quota.as_ref().map(|window| window.provider.as_str()))
        .unwrap_or("Provider");
    let provider = provider_name
        .to_ascii_lowercase()
        .parse::<AgentProvider>()
        .ok();
    let heading = match provider {
        Some(provider) => provider.label(),
        None => provider_name,
    }
    .to_owned();
    let dialog_label = format!("{heading} limit details");
    let account_name = account
        .as_ref()
        .map(|account| account.email.as_ref().unwrap_or(&account.label).clone());
    let window_name = quota.as_ref().map(|window| window.name.clone());
    let identity = [account_name, window_name]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let metadata = account
        .as_ref()
        .map(|account| {
            [
                ("Plan", account.plan.clone()),
                ("Signed in", account.sign_in_locations()),
                ("Workspace", account.workspace.clone()),
            ]
        })
        .into_iter()
        .flatten()
        .filter_map(|(label, value)| value.map(|value| (label, value)))
        .collect::<Vec<_>>();
    let stats = quota.as_ref().map(|window| {
        let used = window.used_percent.clamp(0., 100.);
        let reset = window.resets_at.map(|at| reset_time(at, now));
        let pace = window
            .even_pace_remaining(now)
            .map(|fraction| format!("{:.0}% left by now", fraction * 100.));
        let restores = window.resets_at.filter(|_| used > 0.).map(|_| {
            if used < 1. {
                "<1% of this limit".into()
            } else {
                format!("+{used:.0}% of this limit")
            }
        });
        [
            ("Left", Some(format!("{:.0}%", 100. - used))),
            ("Resets", reset),
            ("Even pace", pace),
            ("Restores", restores),
        ]
        .into_iter()
        .filter_map(|(label, value)| value.map(|value| (label, value)))
        .collect::<Vec<_>>()
    });
    let summary = account
        .as_ref()
        .and_then(|account| account.reset_credit_summary(now));
    let choice = account
        .as_ref()
        .and_then(|account| account.reset.as_ref())
        .filter(|choice| choice.expires > now)
        .cloned()
        .zip(redeem);
    let can_redeem = choice.is_some();
    let completed = Callback::new(move |result| match result {
        Ok(()) => close.run(true),
        Err(message) => error.set(Some(message)),
    });
    let set_confirmation = move |value| {
        error.set(None);
        confirming.set(value);
        if let Some(panel) = panel.get_untracked() {
            let _ = panel.focus();
        }
    };

    view! {
        <div
            node_ref=panel
            data-testid="usage-limit-details"
            role="dialog"
            aria-label=dialog_label
            tabindex="-1"
            class="fixed z-[70] flex w-[328px] max-w-[calc(100vw-16px)] max-h-[calc(100dvh-16px)] flex-col gap-2.5 overflow-y-auto rounded-[10px] bg-longan-900 p-3 text-label-sm text-rambutan-100 inset-ring inset-ring-white/15 outline-none"
            style=move || position.get().map_or_else(|| "visibility:hidden".into(), |(left, top)| format!("left:{left}px;top:{top}px"))
            on:keydown=move |event| {
                if event.key() == "Escape" {
                    event.prevent_default();
                    event.stop_propagation();
                    dismiss(true);
                }
            }
        >
            <div class="flex items-start justify-between gap-2">
                <div class="flex min-w-0 flex-col gap-1">
                    <h3 class="flex items-center gap-2 text-label font-semibold">
                        {provider.map(|provider| view! { <BrandMark src=provider_logo_src(provider) /> })}
                        {heading}
                    </h3>
                    {(!identity.is_empty()).then(|| view! { <p class="break-words text-rambutan-400">{identity}</p> })}
                </div>
                <button
                    type="button"
                    aria-label="Close limit details"
                    class=button_class(ButtonVariant::Ghost, ButtonSize::IconSmall, "shrink-0 text-rambutan-400")
                    disabled=move || busy.get()
                    on:click=move |_| dismiss(true)
                >
                    <Icon name="x" />
                </button>
            </div>
            {(!metadata.is_empty()).then(|| detail_rows(metadata))}
            {stats.map(detail_rows)}
            {summary.map(|summary| view! {
                <div class="flex flex-col gap-2 border-t border-rambutan-100/10 pt-2">
                    <Show
                        when=move || confirming.get()
                        fallback=move || {
                            let summary = summary.clone();
                            view! {
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <p class="text-rambutan-400">{summary}</p>
                                    {can_redeem.then(|| view! {
                                        <Button variant=ButtonVariant::Outline size=ButtonSize::Small disabled=busy on_click=Callback::new(move |_| set_confirmation(true))>
                                            "Use reset"
                                        </Button>
                                    })}
                                </div>
                            }
                        }
                    >
                        {choice.clone().map(|(choice, redeem)| {
                            let (handle, expires) = (choice.handle, choice.expires);
                            view! {
                                <p class="text-rambutan-300">{format!("Use one credit from {} to reset this account’s limits?", choice.hub)}</p>
                                {move || error.get().map(|message| view! { <p role="alert" class="text-lychee-300">{message}</p> })}
                                <div class="flex flex-wrap justify-end gap-2">
                                    <Button variant=ButtonVariant::Ghost size=ButtonSize::Small disabled=busy on_click=Callback::new(move |_| set_confirmation(false))>
                                        "Cancel"
                                    </Button>
                                    <Button size=ButtonSize::Small disabled=busy on_click=Callback::new(move |_| {
                                        if expires <= now_unix_secs() {
                                            error.set(Some("This reset credit has expired.".into()));
                                        } else {
                                            error.set(None);
                                            redeem.run((handle, completed));
                                        }
                                    })>
                                        {move || if busy.get() { "Using credit…" } else { "Use credit" }}
                                    </Button>
                                </div>
                            }
                        })}
                    </Show>
                </div>
            })}
        </div>
    }
}

fn detail_rows(rows: Vec<(&'static str, String)>) -> impl IntoView {
    view! {
        <dl class="grid grid-cols-[76px_minmax(0,1fr)] gap-x-2 gap-y-1 border-t border-rambutan-100/10 pt-2">
            {rows.into_iter().map(|(label, value)| view! {
                <dt class="text-rambutan-400">{label}</dt>
                <dd class="break-words tabular-nums">{value}</dd>
            }).collect_view()}
        </dl>
    }
}

fn reset_time(at: i64, now: i64) -> String {
    let countdown = quota_countdown(at, now);
    let date = js_sys::Date::new(&JsValue::from_f64(at.to_f64_lossy() * 1000.));
    if !date.get_time().is_finite() {
        return countdown;
    }
    let locale = web_sys::window()
        .and_then(|window| window.navigator().language())
        .unwrap_or_else(|| "en-US".into());
    let options = js_sys::Object::new();
    for (key, value) in [
        ("month", "numeric"),
        ("day", "numeric"),
        ("hour", "numeric"),
        ("minute", "2-digit"),
    ] {
        let _ = js_sys::Reflect::set(&options, &key.into(), &value.into());
    }
    let label = date.to_locale_string(&locale, &options);
    format!("{label} · {countdown}")
}
