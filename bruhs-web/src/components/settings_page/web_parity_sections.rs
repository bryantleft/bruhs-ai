//! Additional T3 Code parity Settings sections for `bruhs-web`:
//! - **Access**: live coordination access grants & guest-link issuance (gated by `Labs → Guest links`).
//! - **Browser**: appearance, floating preview, recording FPS, and search engine preferences.
//! - **Providers & Voice**: shared favorite models, named built-in provider presets, and cross-env voice destination.

use bruhs_models::time::EpochMs;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

use super::environment_parity::WebLabsFlags;
use super::{SettingsRow, SettingsRowBody, SettingsSection, ROW_CONTROL};
use crate::api::{self, WebAccessGrant};
use crate::ui::{
    Badge, BadgeTone, Button, ButtonSize, ButtonVariant, CopyButton, Dropdown, DropdownOption,
    Icon, Switch,
};

const BROWSER_PREFS_KEY: &str = "bruhs.browserPrefs";
const PROVIDER_VOICE_PREFS_KEY: &str = "bruhs.providerVoicePrefs";

fn default_true() -> bool {
    true
}

fn default_search_url() -> String {
    "https://duckduckgo.com/?q=%s".to_string()
}

fn default_fps() -> u8 {
    30
}

fn default_appearance() -> String {
    "system".to_string()
}

fn default_voice_env() -> String {
    "local".to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebBrowserPrefs {
    #[serde(default = "default_appearance")]
    pub appearance: String,
    #[serde(default = "default_true")]
    pub auto_show_floating_preview: bool,
    #[serde(default = "default_true")]
    pub record_browser_sessions: bool,
    #[serde(default = "default_fps")]
    pub recording_fps: u8,
    #[serde(default = "default_search_url")]
    pub search_url: String,
}

impl Default for WebBrowserPrefs {
    fn default() -> Self {
        Self {
            appearance: default_appearance(),
            auto_show_floating_preview: true,
            record_browser_sessions: true,
            recording_fps: default_fps(),
            search_url: default_search_url(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebProviderVoicePrefs {
    #[serde(default = "default_true")]
    pub share_favorite_models: bool,
    #[serde(default = "default_voice_env")]
    pub voice_environment: String,
    #[serde(default)]
    pub active_preset: String,
}

impl Default for WebProviderVoicePrefs {
    fn default() -> Self {
        Self {
            share_favorite_models: true,
            voice_environment: default_voice_env(),
            active_preset: "anthropic-direct".to_string(),
        }
    }
}

struct ProviderPreset {
    id: &'static str,
    name: &'static str,
    provider: &'static str,
    endpoint: &'static str,
}

const BUILTIN_PRESETS: [ProviderPreset; 4] = [
    ProviderPreset {
        id: "anthropic-direct",
        name: "Anthropic Direct",
        provider: "Claude",
        endpoint: "https://api.anthropic.com",
    },
    ProviderPreset {
        id: "openai-direct",
        name: "OpenAI Direct",
        provider: "Codex",
        endpoint: "https://api.openai.com/v1",
    },
    ProviderPreset {
        id: "openrouter",
        name: "OpenRouter",
        provider: "Multi-model",
        endpoint: "https://openrouter.ai/api/v1",
    },
    ProviderPreset {
        id: "ollama-local",
        name: "Local Ollama",
        provider: "Local",
        endpoint: "http://127.0.0.1:11434/v1",
    },
];

fn load_storage<T: for<'de> Deserialize<'de> + Default>(key: &str) -> T {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(key).ok().flatten())
        .and_then(|raw| serde_json::from_str::<T>(&raw).ok())
        .unwrap_or_default()
}

fn save_storage<T: Serialize>(key: &str, value: &T) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        if let Ok(json) = serde_json::to_string(value) {
            let _ = storage.set_item(key, &json);
        }
    }
}

fn update_stored<T: Serialize + Send + Sync + 'static>(
    signal: RwSignal<T>,
    key: &'static str,
    mutate: impl FnOnce(&mut T),
) {
    signal.update(|value| {
        mutate(value);
        save_storage(key, value);
    });
}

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

/// Browser settings: appearance, floating preview, session recording, and search engine.
#[component]
pub fn BrowserSettings() -> impl IntoView {
    let prefs = RwSignal::new(load_storage::<WebBrowserPrefs>(BROWSER_PREFS_KEY));

    let appearance_options = vec![
        DropdownOption::new("system", "Match system"),
        DropdownOption::new("dark", "Dark"),
        DropdownOption::new("light", "Light"),
    ];
    let fps_options = vec![
        DropdownOption::new("15", "15 fps"),
        DropdownOption::new("30", "30 fps"),
        DropdownOption::new("60", "60 fps"),
    ];

    view! {
        <SettingsSection
            id="browser"
            title="Browser"
            description="Preferences for the built-in preview browser, floating inspector, and session recordings."
        >
            <SettingsRow
                title="Preview color scheme"
                description="Choose the prefers-color-scheme value reported to pages opened in preview tabs."
            >
                <Dropdown
                    options=Signal::derive(move || appearance_options.clone())
                    value=Signal::derive(move || prefs.get().appearance)
                    on_change=Callback::new(move |val| update_stored(prefs, BROWSER_PREFS_KEY, |p| p.appearance = val))
                    label="Preview color scheme"
                    class=ROW_CONTROL
                />
            </SettingsRow>

            <SettingsRow
                title="Auto-show floating preview"
                description="Automatically bring up the floating preview pane when a dev server or preview URL starts."
            >
                <Switch
                    checked=Signal::derive(move || prefs.get().auto_show_floating_preview)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, BROWSER_PREFS_KEY, |p| p.auto_show_floating_preview = val);
                    })
                    label="Auto-show floating preview"
                />
            </SettingsRow>

            <SettingsRow
                title="Browser session recording"
                description="Allow capturing preview tab recordings for agent reviews and QA walkthroughs."
            >
                <div class="flex items-center gap-2.5">
                    <Dropdown
                        options=Signal::derive(move || fps_options.clone())
                        value=Signal::derive(move || prefs.get().recording_fps.to_string())
                        on_change=Callback::new(move |val: String| {
                            if let Ok(fps) = val.parse::<u8>() {
                                update_stored(prefs, BROWSER_PREFS_KEY, |p| p.recording_fps = fps);
                            }
                        })
                        label="Recording frame rate"
                        class="w-28"
                    />
                    <Switch
                        checked=Signal::derive(move || prefs.get().record_browser_sessions)
                        on_change=Callback::new(move |val| {
                            update_stored(prefs, BROWSER_PREFS_KEY, |p| p.record_browser_sessions = val);
                        })
                        label="Browser session recording"
                    />
                </div>
            </SettingsRow>

            <SettingsRow
                title="Default search engine"
                description="URL template with %s where address-bar searches are sent."
            >
                <input
                    type="url"
                    aria-label="Default search engine URL"
                    class="h-9 w-full rounded-grape bg-longan-950 px-3 text-body-sm text-rambutan-100 inset-ring inset-ring-white/10 focus-visible:outline-1 focus-visible:outline-persimmon-400 sm:w-64"
                    prop:value=move || prefs.get().search_url
                    on:input=move |ev| {
                        let val = event_target_value(&ev);
                        update_stored(prefs, BROWSER_PREFS_KEY, |p| p.search_url = val);
                    }
                />
            </SettingsRow>
        </SettingsSection>
    }
}

/// Providers & Voice settings: shared favorite models, named built-in presets, and voice destination.
#[component]
pub fn ProvidersAndVoiceSettings() -> impl IntoView {
    let prefs = RwSignal::new(load_storage::<WebProviderVoicePrefs>(
        PROVIDER_VOICE_PREFS_KEY,
    ));

    let voice_env_options = vec![
        DropdownOption::new("local", "This device (local)"),
        DropdownOption::new("linked-auto", "Linked host (automatic)"),
    ];

    view! {
        <SettingsSection
            id="providers-voice"
            title="Providers & Voice"
            description="Shared favorite models, named provider presets, and cross-environment voice transcription."
        >
            <SettingsRow
                title="Share favorite models"
                description="Sync pinned favorite models across paired environments so pickers stay consistent."
            >
                <Switch
                    checked=Signal::derive(move || prefs.get().share_favorite_models)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, PROVIDER_VOICE_PREFS_KEY, |p| p.share_favorite_models = val);
                    })
                    label="Share favorite models"
                />
            </SettingsRow>

            <SettingsRow
                title="Voice transcription host"
                description="Choose whether voice dictation runs locally or offloads to a paired environment."
            >
                <Dropdown
                    options=Signal::derive(move || voice_env_options.clone())
                    value=Signal::derive(move || prefs.get().voice_environment)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, PROVIDER_VOICE_PREFS_KEY, |p| p.voice_environment = val);
                    })
                    label="Voice transcription destination"
                    class=ROW_CONTROL
                />
            </SettingsRow>

            <SettingsRow
                title="Built-in provider presets"
                description="Quick-select named endpoint profiles for direct APIs, aggregators, or local inference."
            >
                <Badge tone=BadgeTone::Neutral>{format!("{} presets", BUILTIN_PRESETS.len())}</Badge>
            </SettingsRow>
            <SettingsRowBody>
                <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                    {BUILTIN_PRESETS.iter().map(|preset| {
                        let preset_id = preset.id;
                        let is_selected = Signal::derive(move || prefs.get().active_preset == preset_id);
                        view! {
                            <button
                                type="button"
                                aria-pressed=move || is_selected.get().to_string()
                                class=move || format!(
                                    "flex flex-col gap-1 rounded-grape px-3.5 py-2.5 text-left transition-colors cursor-pointer inset-ring {}",
                                    if is_selected.get() {
                                        "bg-longan-800/70 inset-ring-persimmon-400/50"
                                    } else {
                                        "bg-longan-950/50 inset-ring-white/5 hover:bg-longan-800/40"
                                    }
                                )
                                on:click=move |_| {
                                    update_stored(prefs, PROVIDER_VOICE_PREFS_KEY, |p| {
                                        p.active_preset = preset_id.to_string();
                                    });
                                }
                            >
                                <div class="flex items-center justify-between gap-2">
                                    <span class="text-label-sm font-medium text-rambutan-100">
                                        {preset.name}
                                    </span>
                                    <div class="flex items-center gap-1.5">
                                        <Badge tone=BadgeTone::Neutral>{preset.provider}</Badge>
                                        <Show when=move || is_selected.get()>
                                            <Badge tone=BadgeTone::Accent>"Active"</Badge>
                                        </Show>
                                    </div>
                                </div>
                                <span class="truncate font-mono text-[11px] text-rambutan-500">
                                    {preset.endpoint}
                                </span>
                            </button>
                        }
                    }).collect_view()}
                </div>
            </SettingsRowBody>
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

    #[test]
    fn browser_and_provider_voice_defaults_round_trip() {
        let browser = WebBrowserPrefs::default();
        assert_eq!(browser.appearance, "system");
        assert!(browser.auto_show_floating_preview);
        assert_eq!(browser.recording_fps, 30);
        let back: WebBrowserPrefs =
            serde_json::from_str(&serde_json::to_string(&browser).unwrap()).unwrap();
        assert_eq!(back, browser);

        let pv = WebProviderVoicePrefs::default();
        assert!(pv.share_favorite_models);
        assert_eq!(pv.voice_environment, "local");
        let pv_back: WebProviderVoicePrefs =
            serde_json::from_str(&serde_json::to_string(&pv).unwrap()).unwrap();
        assert_eq!(pv_back, pv);
    }
}
