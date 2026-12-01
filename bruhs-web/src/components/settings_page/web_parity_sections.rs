//! Thread and project access grants.

use bruhs_models::time::EpochMs;
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::environment_parity::WebLabsFlags;
use super::{SettingsRow, SettingsRowBody, SettingsSection};
use crate::api::{self, WebAccessGrant};
use crate::ui::{
    Badge, BadgeTone, Button, ButtonSize, ButtonVariant, CopyButton, Dropdown, DropdownOption, Icon,
};

/// Access settings: active grants, guest-link issuance (gated by Labs → Guest links), and revocation.
#[component]
pub fn AccessSettings(labs: RwSignal<WebLabsFlags>) -> impl IntoView {
    let grants = RwSignal::new(Vec::<WebAccessGrant>::new());
    let lifetime = RwSignal::new("86400".to_string());
    let issuing = RwSignal::new(false);
    let issued_link = RwSignal::new(None::<String>);
    let status = RwSignal::new(None::<String>);

    let load_grants = move || {
        spawn_local(async move {
            if let Ok(list) = api::access_grants().await {
                grants.set(list);
            }
        });
    };

    Effect::new(move |_| {
        load_grants();
    });

    let issue_guest = move || {
        if !labs.get_untracked().guest_links {
            status.set(Some("Guest links are disabled in Labs.".to_string()));
            return;
        }
        let secs = lifetime.get_untracked().parse::<u32>().unwrap_or(86400);
        issuing.set(true);
        status.set(None);
        spawn_local(async move {
            match api::issue_guest_access(secs).await {
                Ok(issued) => {
                    let origin = web_sys::window()
                        .and_then(|w| w.location().origin().ok())
                        .unwrap_or_else(|| api::BASE_URL.to_string());
                    issued_link.set(Some(format!(
                        "{origin}/api/coordination/ui#guest={}",
                        issued.token
                    )));
                    grants.update(|list| list.insert(0, issued.grant));
                }
                Err(err) => {
                    status.set(Some(format!("Could not issue guest link ({err}).")));
                }
            }
            issuing.set(false);
        });
    };

    let revoke = move |id: String| {
        spawn_local(async move {
            if api::revoke_access_grant(&id).await.is_ok() {
                grants.update(|list| list.retain(|g| g.id != id));
            }
        });
    };

    view! {
        <SettingsSection
            id="access"
            title="Access"
            description="Issue scoped guest links and manage active access tokens for this host."
        >
            <SettingsRow
                title="Guest access links"
                description="Generate a time-limited, read-only link for reviewing projects and threads without sharing your owner token."
                live_description=Signal::derive(move || {
                    if !labs.get().guest_links {
                        "Enable Guest links in Labs to issue new guest tokens.".to_string()
                    } else {
                        String::new()
                    }
                })
            >
                <Show
                    when=move || labs.get().guest_links
                    fallback=|| view! { <Badge tone=BadgeTone::Neutral>"Disabled in Labs"</Badge> }
                >
                    <div class="flex flex-wrap items-center gap-2">
                        <Dropdown
                            options=Signal::derive(|| {
                                vec![
                                    DropdownOption::new("3600", "1 hour"),
                                    DropdownOption::new("86400", "24 hours"),
                                    DropdownOption::new("604800", "7 days"),
                                ]
                            })
                            value=Signal::derive(move || lifetime.get())
                            on_change=Callback::new(move |val| lifetime.set(val))
                            label="Guest link expiration"
                            class="w-32"
                        />
                        <Button
                            variant=ButtonVariant::Outline
                            size=ButtonSize::Small
                            disabled=Signal::derive(move || issuing.get())
                            on_click=Callback::new(move |_| issue_guest())
                        >
                            {move || if issuing.get() { "Creating…" } else { "Create guest link" }}
                        </Button>
                    </div>
                </Show>
            </SettingsRow>

            <Show when=move || issued_link.get().is_some() || status.get().is_some() || !grants.get().is_empty()>
                <SettingsRowBody>
                    <div class="flex flex-col gap-2.5">
                        {move || issued_link.get().map(|link| {
                            let copy_text = link.clone();
                            view! {
                                <div class="flex flex-col gap-2 rounded-grape bg-longan-950/60 p-3.5 inset-ring inset-ring-pandan-400/25">
                                    <div class="flex items-center justify-between gap-2">
                                        <div class="flex items-center gap-2">
                                            <Badge tone=BadgeTone::Success>"One-time link"</Badge>
                                            <span class="text-label-sm text-rambutan-300">
                                                "Copy now — this token is shown only once."
                                            </span>
                                        </div>
                                        <button
                                            type="button"
                                            aria-label="Dismiss issued link"
                                            class="inline-flex size-6 items-center justify-center rounded-seed text-rambutan-500 hover:bg-longan-800 hover:text-rambutan-100 cursor-pointer"
                                            on:click=move |_| issued_link.set(None)
                                        >
                                            <Icon name="x" size=14 />
                                        </button>
                                    </div>
                                    <div class="flex items-center gap-2">
                                        <code class="min-w-0 flex-1 truncate rounded-seed bg-longan-950 px-2.5 py-1.5 font-mono text-code-sm text-rambutan-200 inset-ring inset-ring-white/5">
                                            {link}
                                        </code>
                                        <CopyButton
                                            text=copy_text
                                            label="Copy guest link"
                                        />
                                    </div>
                                </div>
                            }
                        })}

                        <Show when=move || status.get().is_some()>
                            <p class="text-label-sm text-rambutan-300">
                                {move || status.get().unwrap_or_default()}
                            </p>
                        </Show>

                        {move || {
                            let list = grants.get();
                            let now = crate::state::now_epoch_ms();
                            list.into_iter().map(|grant| {
                                let grant_id = grant.id.clone();
                                let short_id = grant.id.chars().take(8).collect::<String>();
                                let scope_label = grant.scope_label();
                                let expired = grant.expires_at.millis_since(now) <= 0;
                                let expiry_label = format_expiry(grant.expires_at, now);
                                let expiry_tone = if expired {
                                    BadgeTone::Warning
                                } else {
                                    BadgeTone::Neutral
                                };
                                view! {
                                    <div class="flex flex-wrap items-center justify-between gap-2 rounded-grape bg-longan-950/50 px-3.5 py-2.5 inset-ring inset-ring-white/5">
                                        <div class="flex flex-wrap items-center gap-2 text-label-sm">
                                            <Badge tone=BadgeTone::Info>{scope_label}</Badge>
                                            <span class="font-mono text-rambutan-200">{short_id}</span>
                                            <Badge tone=expiry_tone>{expiry_label}</Badge>
                                            {grant.start_project_threads.then(|| view! {
                                                <Badge tone=BadgeTone::Neutral>"Threads"</Badge>
                                            })}
                                            {grant.provider_updates.then(|| view! {
                                                <Badge tone=BadgeTone::Neutral>"Updates"</Badge>
                                            })}
                                        </div>
                                        <Button
                                            variant=ButtonVariant::Ghost
                                            size=ButtonSize::Small
                                            on_click=Callback::new(move |_| revoke(grant_id.clone()))
                                        >
                                            "Revoke"
                                        </Button>
                                    </div>
                                }
                            }).collect_view()
                        }}
                    </div>
                </SettingsRowBody>
            </Show>
        </SettingsSection>
    }
}

fn format_expiry(expires_at: EpochMs, now: EpochMs) -> String {
    let remaining_secs = expires_at.millis_since(now) / 1000;
    if remaining_secs <= 0 {
        return "Expired".to_string();
    }
    if remaining_secs < 60 {
        return "Expires in <1m".to_string();
    }
    let minutes = remaining_secs / 60;
    if minutes < 60 {
        return format!("Expires in {minutes}m");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return format!("Expires in {hours}h");
    }
    let days = hours / 24;
    format!("Expires in {days}d")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_expiry_handles_future_and_past_grants() {
        let now = EpochMs::saturating_from_i64(1_700_000_000_000);
        assert_eq!(format_expiry(now, now), "Expired");
        assert_eq!(
            format_expiry(EpochMs::saturating_from_i64(now.as_millis() - 5_000), now),
            "Expired"
        );
        assert_eq!(
            format_expiry(EpochMs::saturating_from_i64(now.as_millis() + 30_000), now),
            "Expires in <1m"
        );
        assert_eq!(
            format_expiry(
                EpochMs::saturating_from_i64(now.as_millis() + 45 * 60_000),
                now
            ),
            "Expires in 45m"
        );
        assert_eq!(
            format_expiry(
                EpochMs::saturating_from_i64(now.as_millis() + 18 * 3_600_000),
                now
            ),
            "Expires in 18h"
        );
        assert_eq!(
            format_expiry(
                EpochMs::saturating_from_i64(now.as_millis() + 5 * 86_400_000),
                now
            ),
            "Expires in 5d"
        );
    }
}
