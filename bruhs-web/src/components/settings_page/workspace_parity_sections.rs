//! Daily-driver Workspace Settings parity sections for `bruhs-web`:
//! - **Appearance**: color scheme, interface density, code font size, and thinking visibility.
//! - **Chat & Diffs**: follow-up steer/queue default, diff layout, word wrap, and auto-scroll.
//! - **Diagnostics**: live server reachability probe, client runtime badges, and copyable report.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

use super::{SettingsRow, SettingsRowBody, SettingsSection, ROW_CONTROL};
use crate::api;
use crate::ui::{
    Badge, BadgeTone, Button, ButtonSize, ButtonVariant, CopyButton, Dropdown, DropdownOption,
    Switch,
};

const APPEARANCE_PREFS_KEY: &str = "bruhs.appearancePrefs";
const CHAT_DIFF_PREFS_KEY: &str = "bruhs.chatDiffPrefs";

fn default_true() -> bool {
    true
}

fn default_color_scheme() -> String {
    "system".to_string()
}

fn default_density() -> String {
    "comfortable".to_string()
}

fn default_code_font_size() -> u8 {
    13
}

fn default_follow_up_mode() -> String {
    "steer".to_string()
}

fn default_diff_layout() -> String {
    "unified".to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebAppearancePrefs {
    #[serde(default = "default_color_scheme")]
    pub color_scheme: String,
    #[serde(default = "default_density")]
    pub density: String,
    #[serde(default = "default_code_font_size")]
    pub code_font_size: u8,
    #[serde(default = "default_true")]
    pub show_thinking_default: bool,
}

impl Default for WebAppearancePrefs {
    fn default() -> Self {
        Self {
            color_scheme: default_color_scheme(),
            density: default_density(),
            code_font_size: default_code_font_size(),
            show_thinking_default: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebChatDiffPrefs {
    #[serde(default = "default_follow_up_mode")]
    pub follow_up_mode: String,
    #[serde(default = "default_diff_layout")]
    pub diff_layout: String,
    #[serde(default = "default_true")]
    pub diff_word_wrap: bool,
    #[serde(default = "default_true")]
    pub auto_scroll_timeline: bool,
}

impl Default for WebChatDiffPrefs {
    fn default() -> Self {
        Self {
            follow_up_mode: default_follow_up_mode(),
            diff_layout: default_diff_layout(),
            diff_word_wrap: true,
            auto_scroll_timeline: true,
        }
    }
}

fn load_storage<T: Default + for<'de> Deserialize<'de>>(key: &str) -> T {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(key).ok().flatten())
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

fn update_stored<T: Clone + Serialize + Send + Sync + 'static>(
    signal: RwSignal<T>,
    key: &'static str,
    mutate: impl FnOnce(&mut T),
) {
    let mut next = signal.get_untracked();
    mutate(&mut next);
    save_storage(key, &next);
    signal.set(next);
}

fn apply_appearance_attributes(prefs: &WebAppearancePrefs) {
    if let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = root.set_attribute("data-color-scheme", &prefs.color_scheme);
        let _ = root.set_attribute("data-density", &prefs.density);
        let _ = root.set_attribute("data-code-font-size", &prefs.code_font_size.to_string());
    }
}

/// Appearance settings: color scheme, interface density, code font size, and thinking visibility.
#[component]
pub fn AppearanceSettings() -> impl IntoView {
    let prefs = RwSignal::new(load_storage::<WebAppearancePrefs>(APPEARANCE_PREFS_KEY));
    apply_appearance_attributes(&prefs.get_untracked());

    let scheme_options = vec![
        DropdownOption::new("system", "Match system"),
        DropdownOption::new("dark", "Dark"),
        DropdownOption::new("light", "Light"),
    ];
    let density_options = vec![
        DropdownOption::new("comfortable", "Comfortable"),
        DropdownOption::new("compact", "Compact"),
    ];
    let font_size_options = vec![
        DropdownOption::new("12", "12 px"),
        DropdownOption::new("13", "13 px (default)"),
        DropdownOption::new("14", "14 px"),
    ];

    view! {
        <SettingsSection
            id="appearance"
            title="Appearance"
            description="Customize color scheme, layout density, and code typography for this browser."
        >
            <SettingsRow
                title="Color scheme"
                description="Choose whether bruhs-web follows your OS theme or stays in dark or light mode."
            >
                <Dropdown
                    options=Signal::derive(move || scheme_options.clone())
                    value=Signal::derive(move || prefs.get().color_scheme)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, APPEARANCE_PREFS_KEY, |p| p.color_scheme = val);
                        apply_appearance_attributes(&prefs.get_untracked());
                    })
                    label="Color scheme"
                    class=ROW_CONTROL
                />
            </SettingsRow>

            <SettingsRow
                title="Interface density"
                description="Switch between relaxed spacing and a tighter layout for dense workspaces."
            >
                <Dropdown
                    options=Signal::derive(move || density_options.clone())
                    value=Signal::derive(move || prefs.get().density)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, APPEARANCE_PREFS_KEY, |p| p.density = val);
                        apply_appearance_attributes(&prefs.get_untracked());
                    })
                    label="Interface density"
                    class=ROW_CONTROL
                />
            </SettingsRow>

            <SettingsRow
                title="Code & diff font size"
                description="Adjust monospace text sizing in diffs, code blocks, and terminal output."
            >
                <Dropdown
                    options=Signal::derive(move || font_size_options.clone())
                    value=Signal::derive(move || prefs.get().code_font_size.to_string())
                    on_change=Callback::new(move |val: String| {
                        if let Ok(size) = val.parse::<u8>() {
                            update_stored(prefs, APPEARANCE_PREFS_KEY, |p| p.code_font_size = size);
                            apply_appearance_attributes(&prefs.get_untracked());
                        }
                    })
                    label="Code font size"
                    class=ROW_CONTROL
                />
            </SettingsRow>

            <SettingsRow
                title="Expand thinking blocks"
                description="Show model reasoning steps expanded by default in conversation timelines."
            >
                <Switch
                    checked=Signal::derive(move || prefs.get().show_thinking_default)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, APPEARANCE_PREFS_KEY, |p| p.show_thinking_default = val);
                    })
                    label="Expand thinking blocks"
                />
            </SettingsRow>
        </SettingsSection>
    }
}

/// Chat & Diffs settings: follow-up delivery mode, diff layout, word wrap, and auto-scroll.
#[component]
pub fn ChatAndDiffsSettings() -> impl IntoView {
    let prefs = RwSignal::new(load_storage::<WebChatDiffPrefs>(CHAT_DIFF_PREFS_KEY));

    let follow_up_options = vec![
        DropdownOption::new("steer", "Steer current turn"),
        DropdownOption::new("queue", "Queue after turn"),
    ];
    let diff_layout_options = vec![
        DropdownOption::new("unified", "Unified"),
        DropdownOption::new("split", "Side-by-side split"),
    ];

    view! {
        <SettingsSection
            id="chat-diffs"
            title="Chat & Diffs"
            description="Control how follow-up messages send while an agent is running and how code diffs render."
        >
            <SettingsRow
                title="Follow-up while running"
                description="Choose whether pressing Enter mid-turn steers the active run or queues a follow-up."
            >
                <Dropdown
                    options=Signal::derive(move || follow_up_options.clone())
                    value=Signal::derive(move || prefs.get().follow_up_mode)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, CHAT_DIFF_PREFS_KEY, |p| p.follow_up_mode = val);
                    })
                    label="Follow-up while running"
                    class=ROW_CONTROL
                />
            </SettingsRow>

            <SettingsRow
                title="Diff layout"
                description="Pick unified inline hunks or side-by-side columns when inspecting git changes."
            >
                <Dropdown
                    options=Signal::derive(move || diff_layout_options.clone())
                    value=Signal::derive(move || prefs.get().diff_layout)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, CHAT_DIFF_PREFS_KEY, |p| p.diff_layout = val);
                    })
                    label="Diff layout"
                    class=ROW_CONTROL
                />
            </SettingsRow>

            <SettingsRow
                title="Wrap long diff lines"
                description="Soft-wrap lines in code diffs instead of scrolling horizontally."
            >
                <Switch
                    checked=Signal::derive(move || prefs.get().diff_word_wrap)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, CHAT_DIFF_PREFS_KEY, |p| p.diff_word_wrap = val);
                    })
                    label="Wrap long diff lines"
                />
            </SettingsRow>

            <SettingsRow
                title="Auto-scroll active timeline"
                description="Follow streaming output automatically until you scroll upward."
            >
                <Switch
                    checked=Signal::derive(move || prefs.get().auto_scroll_timeline)
                    on_change=Callback::new(move |val| {
                        update_stored(prefs, CHAT_DIFF_PREFS_KEY, |p| p.auto_scroll_timeline = val);
                    })
                    label="Auto-scroll active timeline"
                />
            </SettingsRow>
        </SettingsSection>
    }
}

/// Diagnostics settings: live server reachability probe, client runtime details, and copyable report.
#[component]
pub fn DiagnosticsSettings() -> impl IntoView {
    let checking = RwSignal::new(false);
    let server_ok = RwSignal::new(None::<bool>);
    let detail = RwSignal::new(None::<String>);

    let origin = web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_else(|| "unknown".to_string());
    let origin_display = origin.clone();

    let run_check = move || {
        if checking.get_untracked() {
            return;
        }
        checking.set(true);
        detail.set(None);
        spawn_local(async move {
            match api::get_json::<serde_json::Value>("/api/health").await {
                Ok(_) => {
                    server_ok.set(Some(true));
                    detail.set(Some("API reachable and responding normally.".to_string()));
                }
                Err(e) => {
                    server_ok.set(Some(false));
                    detail.set(Some(format!("Health check failed: {e}")));
                }
            }
            checking.set(false);
        });
    };

    run_check();

    view! {
        <SettingsSection
            id="diagnostics"
            title="Diagnostics"
            description="Check live connectivity to bruhs-server and copy runtime details for troubleshooting."
        >
            <SettingsRow
                title="Server connection"
                description="Live probe against /api/health from this browser session."
            >
                <div class="flex flex-wrap items-center gap-2">
                    {move || match server_ok.get() {
                        Some(true) => view! { <Badge tone=BadgeTone::Success>"Connected"</Badge> }.into_any(),
                        Some(false) => view! { <Badge tone=BadgeTone::Warning>"Unreachable"</Badge> }.into_any(),
                        None => view! { <Badge tone=BadgeTone::Info>"Checking…"</Badge> }.into_any(),
                    }}
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Small
                        disabled=Signal::derive(move || checking.get())
                        on_click=Callback::new(move |_| run_check())
                    >
                        {move || if checking.get() { "Checking…" } else { "Run check" }}
                    </Button>
                </div>
            </SettingsRow>

            <SettingsRowBody>
                <div class="flex flex-col gap-3 rounded-grape bg-longan-950/50 p-3.5 inset-ring inset-ring-white/5">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <div class="flex flex-wrap items-center gap-1.5">
                            <Badge tone=BadgeTone::Neutral>"WebAssembly"</Badge>
                            <Badge tone=BadgeTone::Info>{format!("Origin: {origin_display}")}</Badge>
                            <Badge tone=BadgeTone::Neutral>"Endpoint: /api/health"</Badge>
                        </div>
                        {move || {
                            let status = match server_ok.get() {
                                Some(true) => "connected",
                                Some(false) => "unreachable",
                                None => "checking",
                            };
                            let report = format!(
                                "bruhs-web diagnostics\nstatus: {status}\norigin: {origin}\nendpoint: /api/health\n"
                            );
                            view! {
                                <CopyButton text=report label="Copy diagnostics" />
                            }
                        }}
                    </div>
                    <Show when=move || detail.get().is_some()>
                        <p class="text-label-sm text-rambutan-400">
                            {move || detail.get().unwrap_or_default()}
                        </p>
                    </Show>
                </div>
            </SettingsRowBody>
        </SettingsSection>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_and_chat_diff_defaults_round_trip() {
        let appearance = WebAppearancePrefs::default();
        assert_eq!(appearance.color_scheme, "system");
        assert_eq!(appearance.density, "comfortable");
        assert_eq!(appearance.code_font_size, 13);
        assert!(appearance.show_thinking_default);
        let appearance_back: WebAppearancePrefs =
            serde_json::from_str(&serde_json::to_string(&appearance).unwrap()).unwrap();
        assert_eq!(appearance_back, appearance);

        let chat_diffs = WebChatDiffPrefs::default();
        assert_eq!(chat_diffs.follow_up_mode, "steer");
        assert_eq!(chat_diffs.diff_layout, "unified");
        assert!(chat_diffs.diff_word_wrap);
        assert!(chat_diffs.auto_scroll_timeline);
        let chat_back: WebChatDiffPrefs =
            serde_json::from_str(&serde_json::to_string(&chat_diffs).unwrap()).unwrap();
        assert_eq!(chat_back, chat_diffs);
    }
}
