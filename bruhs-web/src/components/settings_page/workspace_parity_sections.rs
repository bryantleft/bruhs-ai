//! Daily-driver Workspace Settings parity sections for `bruhs-web`:
//! - **Appearance**: live color scheme, interface density, code font size, and thinking visibility.
//! - **Chat & Diffs**: live follow-up steer/queue mode (`FollowUpSteerSignal`), diff layout, word wrap, and auto-scroll.
//! - **Diagnostics**: live server reachability probe, client runtime badges, and copyable report.

use leptos::prelude::*;
use leptos::task::spawn_local;

use super::{SettingsRow, SettingsRowBody, SettingsSection, ROW_CONTROL};
use crate::api;
use crate::state::{
    apply_appearance_attributes, AppearancePrefsSignal, ChatDiffPrefsSignal, FollowUpSteerSignal,
    WebAppearancePrefs, WebChatDiffPrefs,
};
use crate::ui::{
    Badge, BadgeTone, Button, ButtonSize, ButtonVariant, CopyButton, Dropdown, DropdownOption,
    Switch,
};

/// Appearance settings: color scheme, interface density, code font size, and thinking visibility.
#[component]
pub fn AppearanceSettings() -> impl IntoView {
    let prefs = use_context::<AppearancePrefsSignal>()
        .map_or_else(|| RwSignal::new(WebAppearancePrefs::default()), |s| s.0);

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
                        prefs.update(|p| {
                            p.color_scheme = val;
                            apply_appearance_attributes(p);
                        });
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
                        prefs.update(|p| {
                            p.density = val;
                            apply_appearance_attributes(p);
                        });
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
                            prefs.update(|p| {
                                p.code_font_size = size;
                                apply_appearance_attributes(p);
                            });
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
                        prefs.update(|p| p.show_thinking_default = val);
                    })
                    label="Expand thinking blocks"
                />
            </SettingsRow>
        </SettingsSection>
    }
}

/// Chat & Diffs settings: live follow-up delivery mode, diff layout, word wrap, and auto-scroll.
#[component]
pub fn ChatAndDiffsSettings() -> impl IntoView {
    let steer = use_context::<FollowUpSteerSignal>().map_or_else(|| RwSignal::new(true), |s| s.0);
    let prefs = use_context::<ChatDiffPrefsSignal>()
        .map_or_else(|| RwSignal::new(WebChatDiffPrefs::default()), |s| s.0);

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
                    value=Signal::derive(move || {
                        if steer.get() {
                            "steer".to_string()
                        } else {
                            "queue".to_string()
                        }
                    })
                    on_change=Callback::new(move |val: String| steer.set(val == "steer"))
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
                        prefs.update(|p| p.diff_layout = val);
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
                        prefs.update(|p| p.diff_word_wrap = val);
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
                        prefs.update(|p| p.auto_scroll_timeline = val);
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
        assert!(!appearance.show_thinking_default);
        let appearance_back: WebAppearancePrefs =
            serde_json::from_str(&serde_json::to_string(&appearance).unwrap()).unwrap();
        assert_eq!(appearance_back, appearance);

        let chat_diffs = WebChatDiffPrefs::default();
        assert_eq!(chat_diffs.diff_layout, "unified");
        assert!(chat_diffs.diff_word_wrap);
        assert!(chat_diffs.auto_scroll_timeline);
        let chat_back: WebChatDiffPrefs =
            serde_json::from_str(&serde_json::to_string(&chat_diffs).unwrap()).unwrap();
        assert_eq!(chat_back, chat_diffs);
    }
}
