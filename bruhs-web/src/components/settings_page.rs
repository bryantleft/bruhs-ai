//! Settings: a section nav on the left,
//! titled cards of label + control rows on the right. The section
//! components in `SettingsSection` / `SettingsRow` are shared by the panels.

use bruhs_models::agent::{AgentProvider, MODEL_CATALOG};
use bruhs_models::apps::{APPS_DESCRIPTION, APPS_TITLE};
use bruhs_models::backup::{BACKUP_DESCRIPTION, BACKUP_TITLE};
use bruhs_models::logic::compact::IdleCompact;
use bruhs_models::logic::editor::EDITORS;
use bruhs_models::vault::{VAULT_DESCRIPTION, VAULT_TITLE};
use bruhs_models::workspace_trust::{SETTINGS_DESCRIPTION, SETTINGS_TITLE};
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::components::apps_settings::AppsSettings;
use crate::components::auto_record_settings::AutoRecordSettingsPanel;
use crate::components::backup_settings::BackupSettings;
use crate::components::diarize_settings::DiarizeSettingsPanel;
use crate::components::google_calendar_settings::GoogleCalendarSettings;
use crate::components::personality_settings::PersonalitySettings as PersonalitySettingsPanel;
use crate::components::provider::model_dropdown_option;
use crate::components::vault_settings::{CredentialSync, VaultSettings};
use crate::components::whisper_model_settings::WhisperModelSettings;
use crate::state::{
    AppView, ClaudeAutoCompactSignal, CompactIdleSignal, EditorSignal, KeybindingsSignal,
    PermissionMode, PermissionModeSignal, SetActiveView, SetPermissionModeSignal, SidebarChrome,
    ThreadAccessSignal, ThreadHopsSignal, TitleInstructionsSignal,
};
use crate::ui::BrailleBruh;
use crate::ui::{Breadcrumb, BreadcrumbSep, Dropdown, DropdownOption, Icon, Switch};

mod archived_threads;
mod environment_parity;
mod trusted_folders;
mod web_parity_sections;
mod workspace_parity_sections;
use bruhs_models::logic::sidebar::ARCHIVED_THREADS_TITLE;
use environment_parity::{load_labs_flags, DevicesSettings, EnvironmentsSettings, LabsSettings};
use trusted_folders::TrustedFolders;
use web_parity_sections::{AccessSettings, BrowserSettings, ProvidersAndVoiceSettings};
use workspace_parity_sections::{AppearanceSettings, ChatAndDiffsSettings, DiagnosticsSettings};

/// `(id, icon, label)` for the section nav, in page order.
pub const SECTIONS: [(&str, &str, &str); 24] = [
    ("general", "settings", "General"),
    ("appearance", "sun", "Appearance"),
    ("chat-diffs", "message-square", "Chat & Diffs"),
    ("updates", "download", "Updates"),
    ("beta", "activity", "Beta"),
    ("archived", "inbox", ARCHIVED_THREADS_TITLE),
    ("environments", "server", "Environments"),
    ("devices", "smartphone", "Devices"),
    ("access", "lock", "Access"),
    ("browser", "globe", "Browser"),
    ("providers-voice", "sliders", "Providers & Voice"),
    ("labs", "zap", "Labs"),
    ("vault", "shield", "Vault"),
    ("trusted-folders", "shield", SETTINGS_TITLE),
    ("apps", "globe", "Apps"),
    ("calendar", "calendar", "Calendar"),
    ("recording", "mic", "Recording"),
    ("transcription", "activity", "Transcription"),
    ("speakers", "users", "Speakers"),
    ("people", "book-open", "People"),
    ("backup", "archive", BACKUP_TITLE),
    ("keyboard", "keyboard", "Keybindings"),
    ("diagnostics", "activity", "Diagnostics"),
    ("about", "help-circle", "About"),
];

/// Optional category heading rendered above the first section in each Settings nav group,
/// mirroring `bruhs-desktop`'s `SettingsSection::group_heading`.
fn section_group_heading(id: &str) -> Option<&'static str> {
    match id {
        "general" => Some("Workspace"),
        "environments" => Some("Connections"),
        "vault" => Some("Security & Apps"),
        "recording" => Some("Meetings"),
        "backup" => Some("System"),
        _ => None,
    }
}

/// Owning nav group for any section id in [`SECTIONS`].
fn section_group_name(id: &str) -> &'static str {
    let mut group = "Workspace";
    for (section_id, _, _) in SECTIONS {
        if let Some(heading) = section_group_heading(section_id) {
            group = heading;
        }
        if section_id == id {
            return group;
        }
    }
    group
}

/// Case-insensitive section filter matching section label, id, or owning group name.
pub fn section_matches_query(id: &str, label: &str, query: &str) -> bool {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return true;
    }
    label.to_ascii_lowercase().contains(&needle)
        || id.to_ascii_lowercase().contains(&needle)
        || section_group_name(id)
            .to_ascii_lowercase()
            .contains(&needle)
}

/// Match visible setting captions as well as section names.
fn matching_setting(section_id: &str, query: &str) -> Option<web_sys::Element> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    let section = document().get_element_by_id(section_id)?;
    let titles = section
        .query_selector_all("[data-setting-title], h3, label, button[aria-label], input[aria-label], select[aria-label]")
        .ok()?;
    (0..titles.length())
        .filter_map(|index| titles.item(index)?.dyn_into::<web_sys::Element>().ok())
        .find(|title| {
            title.get_bounding_client_rect().height() > 0.0
                && title
                    .text_content()
                    .is_some_and(|text| text.trim().to_lowercase().contains(&query))
                || (title.get_bounding_client_rect().height() > 0.0
                    && title
                        .get_attribute("aria-label")
                        .is_some_and(|label| label.trim().to_lowercase().contains(&query)))
        })
}

fn settings_match(section_id: &str, label: &str, query: &str) -> bool {
    section_matches_query(section_id, label, query) || matching_setting(section_id, query).is_some()
}

/// Which section owns the viewport: the last one whose top is above the
/// fold line (`top` values are relative to the scroll container's top).
pub fn active_section(tops: &[(String, f64)], fold_px: f64) -> Option<String> {
    tops.iter()
        .rev()
        .find(|(_, top)| *top <= fold_px)
        .or_else(|| tops.first())
        .map(|(id, _)| id.clone())
}

/// A titled card of rows on the panel tone.
#[component]
pub fn SettingsSection(
    #[prop(into)] id: String,
    #[prop(into)] title: String,
    #[prop(optional, into)] description: String,
    children: Children,
) -> impl IntoView {
    view! {
        <section id=id data-settings-section="true" class="scroll-mt-4">
            <div class="mb-2 px-1">
                <h2 class="text-label text-rambutan-100">{title}</h2>
                {(!description.is_empty()).then(|| view! {
                    <p class="mt-0.5 text-label-sm text-rambutan-500">{description}</p>
                })}
            </div>
            <div class="divide-y divide-longan-800/70 rounded-lychee bg-longan-900 inset-ring inset-ring-white/5">
                {children()}
            </div>
        </section>
    }
}

/// One setting: title and description on the left, control on the right.
#[component]
pub fn SettingsRow(
    #[prop(into)] title: String,
    #[prop(optional, into)] description: String,
    /// Reactive description (status lines); rendered under `description`.
    #[prop(optional)]
    live_description: Option<Signal<String>>,
    #[prop(optional, into)] disabled: Signal<bool>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class=move || format!(
            "flex flex-col gap-3 px-4 py-3.5 transition-opacity sm:flex-row sm:items-center sm:justify-between {}",
            if disabled.get() { "opacity-60" } else { "" }
        )>
            <div class="min-w-0 sm:max-w-[60%]">
                <h3 data-setting-title="" tabindex="-1" class="text-label text-rambutan-100">{title}</h3>
                {(!description.is_empty()).then(|| view! {
                    <p class="mt-1 text-label-sm leading-relaxed text-rambutan-500">{description}</p>
                })}
                {live_description.map(|d| view! {
                    <Show when=move || !d.get().is_empty()>
                        <p class="mt-1 text-label-sm leading-relaxed text-rambutan-500">{move || d.get()}</p>
                    </Show>
                })}
            </div>
            <div class="flex shrink-0 items-center gap-2 sm:justify-end">{children()}</div>
        </div>
    }
}

/// Full-width content that belongs to the row above it (lists, sliders, forms).
#[component]
pub fn SettingsRowBody(children: Children) -> impl IntoView {
    view! { <div class="!border-t-0 px-4 pt-0.5 pb-4">{children()}</div> }
}

/// Width for row controls (dropdowns, steppers).
pub const ROW_CONTROL: &str = "w-full sm:w-64";

#[component]
fn GeneralSettings() -> impl IntoView {
    let crate::state::DefaultModel(default_model) = expect_context::<crate::state::DefaultModel>();
    let crate::state::LastComposerModel(last_composer_model) =
        expect_context::<crate::state::LastComposerModel>();
    let PermissionModeSignal(permission_mode) = expect_context::<PermissionModeSignal>();
    let SetPermissionModeSignal(set_permission_mode) = expect_context::<SetPermissionModeSignal>();
    let EditorSignal(editor_id) = expect_context::<EditorSignal>();
    let editor_options: Vec<DropdownOption> = EDITORS
        .iter()
        .map(|e| DropdownOption::new(e.id, e.label).in_group(e.family.label()))
        .collect();

    let native_models = expect_context::<SettingsNativeModels>().0;
    let model_options = Signal::derive(move || {
        let mut options = native_models
            .get()
            .into_iter()
            .map(|m| model_dropdown_option(m.id, m.label, m.provider))
            .collect::<Vec<_>>();
        options.extend(
            MODEL_CATALOG
                .iter()
                .map(|m| model_dropdown_option(m.id, m.label, m.provider)),
        );
        let current = default_model.get();
        if !options.iter().any(|option| option.value == current)
            && current.parse::<bruhs_models::agent::ModelId>().is_ok()
        {
            let provider = AgentProvider::for_model(&current);
            let label = bruhs_models::agent::model_label(&current);
            options.push(model_dropdown_option(current, label, provider));
        }
        options
    });
    let mode_options: Vec<DropdownOption> = [
        PermissionMode::Default,
        PermissionMode::AcceptEdits,
        PermissionMode::Plan,
        PermissionMode::BypassPermissions,
    ]
    .into_iter()
    .map(|m| DropdownOption::new(m.as_str(), m.label()).with_description(m.description(None)))
    .collect();

    view! {
        <SettingsRow
            title="Model"
            description="Default model for new threads."
        >
            <Dropdown
                options=model_options
                value=Signal::derive(move || default_model.get())
                on_change=Callback::new(move |model: String| {
                    batch(|| {
                        default_model.set(model);
                        last_composer_model.set(None);
                    });
                })
                label="Default model"
                class=ROW_CONTROL
                align_end=true
            />
        </SettingsRow>
        <SettingsRow
            title="Access mode"
            description="Default file and command permissions."
        >
            <Dropdown
                options=mode_options
                value=Signal::derive(move || permission_mode.get().as_str().to_string())
                on_change=Callback::new(move |v: String| set_permission_mode.set(PermissionMode::parse_lossy(&v)))
                label="Access mode"
                class=ROW_CONTROL
                align_end=true
            />
        </SettingsRow>
        <SettingsRow
            title="Editor"
            description="Used by ⌘O and Open buttons."
        >
            <Dropdown
                options=editor_options
                value=Signal::derive(move || editor_id.get())
                on_change=Callback::new(move |v: String| editor_id.set(v))
                label="Editor"
                class=ROW_CONTROL
                align_end=true
            />
        </SettingsRow>
        <ArchiveConfirmation />
        <DeleteConfirmation />
        <AutoCompactAfter />
        <CompactIdleThreads />
        <ThreadMessages />
        <crate::components::role_settings::RoleSettings />
        <crate::components::role_settings::TaskModelSettings />
        <TextGeneration />
    }
}

/// Ask before archiving a thread (desktop: Confirmations, Archive
/// confirmation). Off by default: an archived thread can be restored.
#[component]
fn ArchiveConfirmation() -> impl IntoView {
    let crate::state::ConfirmThreadArchiveSignal(confirm) =
        expect_context::<crate::state::ConfirmThreadArchiveSignal>();
    view! {
        <SettingsRow
            title="Archive confirmation"
            description="Ask before a thread moves to Archived threads."
        >
            <crate::ui::Switch
                checked=Signal::derive(move || confirm.get())
                on_change=Callback::new(move |value| confirm.set(value))
                label="Archive confirmation"
            />
        </SettingsRow>
    }
}

/// Ask before deleting a thread (desktop: Confirmations, Delete
/// confirmation).
#[component]
fn DeleteConfirmation() -> impl IntoView {
    let crate::state::ConfirmThreadDeleteSignal(confirm) =
        expect_context::<crate::state::ConfirmThreadDeleteSignal>();
    view! {
        <SettingsRow
            title="Delete confirmation"
            description="Ask before a thread and its chat history are deleted."
        >
            <crate::ui::Switch
                checked=Signal::derive(move || confirm.get())
                on_change=Callback::new(move |value| confirm.set(value))
                label="Delete confirmation"
            />
        </SettingsRow>
    }
}

/// Claude `--autocompact`. Empty leaves the CLI default. Codex ignores it.
#[component]
fn AutoCompactAfter() -> impl IntoView {
    let ClaudeAutoCompactSignal(tokens) = expect_context::<ClaudeAutoCompactSignal>();
    view! {
        <SettingsRow
            title="Automatically compact after"
            description="Claude token threshold (100k to 1M)."
        >
            <input
                type="text"
                inputmode="numeric"
                autocomplete="off"
                aria-label="Automatically compact after"
                class="h-8 w-full rounded-grape bg-white/5 px-3 text-body-sm text-rambutan-100 inset-ring inset-ring-white/10 placeholder:text-rambutan-500 transition-colors hover:bg-white/[0.07] focus-visible:outline-2 focus-visible:-outline-offset-1 focus-visible:outline-persimmon-400 sm:w-60"
                placeholder="Claude default"
                prop:value=move || tokens.get().unwrap_or_default()
                on:change=move |ev| {
                    let raw = event_target_value(&ev);
                    match bruhs_models::logic::compact::autocompact_tokens(&raw) {
                        Some(value) => tokens.set(Some(value.to_string())),
                        None if raw.trim().is_empty() => tokens.set(None),
                        None => {
                            let stored = tokens.get_untracked().unwrap_or_default();
                            if let Some(input) = ev
                                .target()
                                .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
                            {
                                input.set_value(&stored);
                            }
                        }
                    }
                }
            />
        </SettingsRow>
    }
}

/// Idle compact stays in General. bruhs has no Providers page.
#[component]
fn CompactIdleThreads() -> impl IntoView {
    let CompactIdleSignal(mode) = expect_context::<CompactIdleSignal>();
    view! {
        <SettingsRow
            title="Compact idle threads"
            description="Compact long Claude threads when idle."
        >
            <Dropdown
                options=vec![
                    DropdownOption::new("return", "When you return"),
                    DropdownOption::new("before", "Before the cache expires"),
                    DropdownOption::new("never", "Never"),
                ]
                value=Signal::derive(move || mode.get().as_str().to_string())
                on_change=Callback::new(move |value: String| mode.set(IdleCompact::parse(&value)))
                label="Compact idle threads"
                class=ROW_CONTROL
                align_end=true
            />
        </SettingsRow>
    }
}

/// Messages between threads: what agents may do, and how long a chain of
/// their messages may run before it hands back to the user.
#[component]
fn ThreadMessages() -> impl IntoView {
    let ThreadAccessSignal(access) = expect_context::<ThreadAccessSignal>();
    let ThreadHopsSignal(hops) = expect_context::<ThreadHopsSignal>();
    let hop_options = bruhs_models::thread_link::HOP_CHOICES
        .into_iter()
        .map(|count| DropdownOption::new(count.to_string(), format!("{count} messages")))
        .collect::<Vec<_>>();
    view! {
        <SettingsRow
            title="Messages between threads"
            description="Let agents list, read, or message other threads."
        >
            <Dropdown
                options=vec![
                    DropdownOption::new("message", "Read and message"),
                    DropdownOption::new("read", "Read only"),
                    DropdownOption::new("off", "Off"),
                ]
                value=Signal::derive(move || access.get().as_str().to_string())
                on_change=Callback::new(move |value: String| {
                    access.set(bruhs_models::thread_link::ThreadAccess::parse(&value));
                })
                label="Messages between threads"
                class=ROW_CONTROL
                align_end=true
            />
        </SettingsRow>
        <SettingsRow
            title="Agent message limit"
            description="Max consecutive agent-to-agent messages."
        >
            <Dropdown
                options=hop_options
                value=Signal::derive(move || hops.get().to_string())
                on_change=Callback::new(move |value: String| {
                    hops.set(bruhs_models::thread_link::parse_hops(&value));
                })
                label="Agent message limit"
                class=ROW_CONTROL
                align_end=true
            />
        </SettingsRow>
    }
}

/// Thread title instructions. `prefix:` and `max N` apply on this device.
/// Other lines are kept for the person who wrote them.
#[component]
fn TextGeneration() -> impl IntoView {
    let TitleInstructionsSignal(instructions) = expect_context::<TitleInstructionsSignal>();
    let threads = expect_context::<crate::state::ThreadsSignal>().0;
    let (project, set_project) = signal(String::new());
    let names = Signal::derive(move || {
        threads.with(|rows| {
            let mut names = rows
                .iter()
                .filter(|thread| !thread.project_name.is_empty())
                .map(|thread| thread.project_name.clone())
                .collect::<Vec<_>>();
            names.sort();
            names.dedup();
            names
        })
    });
    view! {
        <SettingsRow
            title="Thread title instructions"
            description="Prefix and length rules for new and regenerated titles."
        >
            <textarea
                aria-label="Thread title instructions"
                class="min-h-[96px] w-full rounded-grape bg-white/5 px-3 py-1.5 text-body-sm text-rambutan-100 inset-ring inset-ring-white/10 placeholder:text-rambutan-500 sm:w-72"
                placeholder="prefix: Bug\nmax 48"
                prop:value=move || instructions.with(|store| store.global.clone())
                on:input=move |ev| {
                    let value = event_target_value(&ev);
                    instructions.update(|store| store.global = value);
                }
            />
        </SettingsRow>
        <SettingsRow
            title="Project title instructions"
            description="Extra rules for one project."
        >
            <Dropdown
                options=Signal::derive(move || {
                    let mut options = vec![DropdownOption::new("", "Choose a project")];
                    options.extend(
                        names
                            .get()
                            .into_iter()
                            .map(|name| DropdownOption::new(name.clone(), name)),
                    );
                    options
                })
                value=Signal::derive(move || project.get())
                on_change=Callback::new(move |value: String| set_project.set(value))
                label="Project for title instructions"
                class=ROW_CONTROL
                align_end=true
            />
        </SettingsRow>
        <Show when=move || !project.get().is_empty()>
            <SettingsRowBody>
                <textarea
                    aria-label="Project thread title instructions"
                    class="min-h-[80px] w-full rounded-grape bg-white/5 px-3 py-1.5 text-body-sm text-rambutan-100 inset-ring inset-ring-white/10"
                    prop:value=move || {
                        let name = project.get();
                        instructions.with(|store| store.by_project.get(&name).cloned().unwrap_or_default())
                    }
                    on:input=move |ev| {
                        let value = event_target_value(&ev);
                        let name = project.get_untracked();
                        instructions.update(|store| {
                            if value.trim().is_empty() {
                                store.by_project.remove(&name);
                            } else {
                                store.by_project.insert(name, value);
                            }
                        });
                    }
                />
            </SettingsRowBody>
        </Show>
    }
}

#[component]
fn BetaSettings() -> impl IntoView {
    let SidebarChrome {
        working_section, ..
    } = expect_context::<SidebarChrome>();
    view! {
        <SettingsRow
            title="Working section"
            description="Group working threads in the sidebar."
        >
            <Switch
                checked=Signal::derive(move || working_section.get())
                on_change=Callback::new(move |next: bool| working_section.set(next))
                label="Working section"
            />
        </SettingsRow>
    }
}

fn listed_keybindings(
    rules: RwSignal<Vec<bruhs_models::logic::keybindings::Keybinding>>,
) -> Vec<(usize, bruhs_models::logic::keybindings::Keybinding)> {
    rules.get().into_iter().enumerate().collect()
}

#[component]
fn KeyboardSettings() -> impl IntoView {
    let KeybindingsSignal(rules) = expect_context::<KeybindingsSignal>();
    let defaults = StoredValue::new(bruhs_models::logic::keybindings::default_keybindings());
    let listed = move || listed_keybindings(rules);
    view! {
        <For
            each=listed
            key=|(index, rule)| (*index, rule.command.clone())
            children=move |(index, rule)| {
                let command = rule.command;
                let key_label = command.clone();
                let when_label = command.clone();
                let reset_command = command.clone();
                let command_attr = command.clone();
                view! {
                    <div class="flex items-center justify-between gap-3 px-4 py-2" data-keybinding-command=command_attr>
                        <span class="min-w-0 truncate text-label text-rambutan-200">{command}</span>
                        <span class="flex shrink-0 items-center gap-1">
                            <input
                                class="h-8 w-36 rounded-seed bg-longan-800 px-2 text-label-sm text-rambutan-100 outline-none inset-ring inset-ring-white/10 focus:outline focus:outline-2 focus:outline-persimmon-400"
                                aria-label=format!("Key for {key_label}")
                                spellcheck="false"
                                prop:value=move || {
                                    rules.with(|rows| {
                                        rows.get(index).map(|row| row.key.clone()).unwrap_or_default()
                                    })
                                }
                                on:change=move |event| {
                                    let value = event_target_value(&event);
                                    rules.update(|rows| {
                                        if let Some(row) = rows.get_mut(index) {
                                            row.key = value;
                                        }
                                    });
                                }
                            />
                            <input
                                class=move || {
                                    let broken = rules.with(|rows| {
                                        rows.get(index).and_then(|row| row.when.clone()).is_some_and(|when| {
                                            !when.is_empty()
                                                && !bruhs_models::logic::keybindings::when_syntax_ok(&when)
                                        })
                                    });
                                    if broken {
                                        "h-8 w-40 rounded-seed bg-longan-800 px-2 text-label-sm text-rambutan-100 outline outline-2 outline-persimmon-400"
                                    } else {
                                        "h-8 w-40 rounded-seed bg-longan-800 px-2 text-label-sm text-rambutan-100 outline-none inset-ring inset-ring-white/10 focus:outline focus:outline-2 focus:outline-persimmon-400"
                                    }
                                }
                                aria-label=format!("When for {when_label}")
                                placeholder="when"
                                spellcheck="false"
                                title="Optional when clause. Leave empty to always match."
                                prop:value=move || {
                                    rules.with(|rows| {
                                        rows.get(index)
                                            .and_then(|row| row.when.clone())
                                            .unwrap_or_default()
                                    })
                                }
                                on:change=move |event| {
                                    let value = event_target_value(&event);
                                    let when = if value.trim().is_empty() { None } else { Some(value) };
                                    rules.update(|rows| {
                                        if let Some(row) = rows.get_mut(index) {
                                            row.when = when;
                                        }
                                    });
                                }
                            />
                            <button
                                type="button"
                                class="inline-flex h-8 items-center rounded-seed px-2 text-label-sm text-rambutan-300 hover:bg-longan-800 hover:text-rambutan-100"
                                on:click=move |_| {
                                    let Some(original) = defaults.with_value(|defaults| {
                                        let nth = rules.with_untracked(|rows| {
                                            rows.iter()
                                                .take(index)
                                                .filter(|row| row.command == reset_command)
                                                .count()
                                        });
                                        defaults
                                            .iter()
                                            .filter(|row| row.command == reset_command)
                                            .nth(nth)
                                            .cloned()
                                    }) else {
                                        return;
                                    };
                                    rules.update(|rows| {
                                        if let Some(row) = rows.get_mut(index) {
                                            *row = original;
                                        }
                                    });
                                }
                            >
                                "Reset"
                            </button>
                        </span>
                    </div>
                }
            }
        />
    }
}

#[component]
fn AboutSettings() -> impl IntoView {
    // A packaged app reports its release version (from the bundle, the one
    // updates compare); a dev build has only the crate version.
    let updates = crate::updates::Updates::get();
    let version = move || {
        updates
            .report
            .get()
            .and_then(|report| report.installed_release().map(str::to_owned))
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned())
    };
    view! {
        <div data-testid="settings-about-version" class="flex items-center gap-4 px-4 py-3">
            <BrailleBruh size=96.0 />
            <div class="flex min-w-0 flex-col gap-1">
                <h3 class="text-label text-rambutan-100">"bruhs"</h3>
                <span class="text-code-sm text-rambutan-200">{version}</span>
            </div>
        </div>
        <SettingsRow
            title="MCP servers"
            description="Configured via Claude Code."
        >
            <span class="text-label-sm text-rambutan-500">"Managed by Claude Code"</span>
        </SettingsRow>
        <SettingsRow title="Design system">
            <a
                href="https://design.bruhs.dev"
                target="_blank"
                rel="noreferrer"
                class="inline-flex h-7 items-center gap-1.5 rounded-grape px-2.5 text-label-sm text-rambutan-200 inset-ring inset-ring-white/10 transition-colors hover:bg-longan-800 hover:text-rambutan-100"
            >
                "design.bruhs.dev"
                <Icon name="globe" size=12 class="text-rambutan-500" />
            </a>
        </SettingsRow>
    }
}

#[derive(Clone, Copy)]
pub(super) struct SettingsNativeModels(
    pub Signal<Vec<bruhs_models::delivery::writer_catalog::WriterCliModel>>,
);

#[component]
pub fn SettingsPage() -> impl IntoView {
    let catalog = LocalResource::new(|| crate::api::prompt_writer_models(None));
    provide_context(SettingsNativeModels(Signal::derive(move || {
        catalog.with(|result| {
            result
                .as_ref()
                .and_then(|result| result.as_ref().ok())
                .map(|catalog| catalog.models.clone())
                .unwrap_or_default()
        })
    })));
    let SetActiveView(set_active_view) = expect_context::<SetActiveView>();
    let (current, set_current) = signal(SECTIONS[0].0.to_string());
    let nav_query = RwSignal::new(String::new());
    let labs_flags = RwSignal::new(load_labs_flags());
    let content_ref = NodeRef::<Div>::new();
    // The Vault and Apps sections refresh each other (final review BC M4).
    CredentialSync::provide();

    let jump = move |id: &'static str| {
        set_current.set(id.to_string());
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            if let Some(el) = doc.get_element_by_id(id) {
                el.scroll_into_view();
            }
        }
    };
    let reveal_match = move |id: &'static str| {
        let query = nav_query.get_untracked();
        if let Some(title) = matching_setting(id, &query) {
            set_current.set(id.to_string());
            if let Some(element) = title.dyn_ref::<web_sys::HtmlElement>() {
                let _ = element.focus();
            }
            title.scroll_into_view();
        } else {
            jump(id);
        }
    };
    let reveal_first_match = move || {
        let query = nav_query.get_untracked();
        if let Some((id, _, _)) = SECTIONS
            .iter()
            .find(|(id, _, label)| settings_match(id, label, &query))
        {
            reveal_match(id);
        }
    };
    // The sidebar's update button opens Settings at Updates.
    let updates = crate::updates::Updates::get();
    Effect::new(move |_| {
        if updates.reveal_in_settings.get() {
            updates.reveal_in_settings.set(false);
            jump("updates");
        }
    });
    // Scroll spy: highlight the section under the fold line.
    let on_scroll = move |_| {
        let Some(Some(container)) = content_ref.try_get_untracked() else {
            return;
        };
        let container: web_sys::HtmlElement = (*container).clone();
        let base = container.get_bounding_client_rect().top();
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let tops: Vec<(String, f64)> = SECTIONS
            .iter()
            .filter_map(|(id, _, _)| {
                doc.get_element_by_id(id).map(|el| {
                    let el: web_sys::Element = el.unchecked_into();
                    (id.to_string(), el.get_bounding_client_rect().top() - base)
                })
            })
            .collect();
        let at_bottom = container.scroll_height() > container.client_height()
            && container
                .scroll_top()
                .saturating_add(container.client_height())
                >= container.scroll_height().saturating_sub(1);
        let section = if at_bottom {
            SECTIONS.last().map(|(id, _, _)| id.to_string())
        } else {
            active_section(&tops, 96.0)
        };
        if let Some(id) = section {
            if current.get_untracked() != id {
                set_current.set(id);
            }
        }
    };
    let current_label = move || {
        SECTIONS
            .iter()
            .find(|(id, _, _)| *id == current.get())
            .map_or("", |(_, _, label)| *label)
    };
    let move_section_focus = move |event: web_sys::KeyboardEvent, index: usize| {
        if event.default_prevented()
            || event.is_composing()
            || event.alt_key()
            || event.ctrl_key()
            || event.meta_key()
        {
            return;
        }
        let query = nav_query.get_untracked();
        let visible: Vec<usize> = SECTIONS
            .iter()
            .enumerate()
            .filter(|(_, (id, _, label))| settings_match(id, label, &query))
            .map(|(i, _)| i)
            .collect();
        let Some(pos) = visible.iter().position(|&i| i == index) else {
            return;
        };
        let last = visible.len().saturating_sub(1);
        let next_pos = match event.key().as_str() {
            "ArrowUp" => pos.saturating_sub(1),
            "ArrowDown" => (pos + 1).min(last),
            "Home" => 0,
            "End" => last,
            _ => return,
        };
        let next = visible[next_pos];
        if let Some(button) = document()
            .get_element_by_id(&format!("settings-nav-{}", SECTIONS[next].0))
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let scroll = web_sys::ScrollIntoViewOptions::new();
            scroll.set_block(web_sys::ScrollLogicalPosition::Nearest);
            button.scroll_into_view_with_scroll_into_view_options(&scroll);
            let focus = web_sys::FocusOptions::new();
            focus.set_prevent_scroll(true);
            let _ = button.focus_with_options(&focus);
            event.prevent_default();
            event.stop_propagation();
        }
    };

    view! {
        <section class="flex h-full min-h-0 flex-1 flex-col bg-longan-950">
            <header class="flex h-11 shrink-0 items-center gap-2 border-b border-longan-800/60 px-4">
                <Breadcrumb>
                    <h1 class="text-label text-rambutan-100">"Settings"</h1>
                    <BreadcrumbSep />
                    <span class="truncate text-label-sm text-rambutan-300">{current_label}</span>
                </Breadcrumb>
                <span class="flex-1"></span>
                <button
                    type="button"
                    aria-label="Back to chat"
                    title="Back to chat"
                    class="inline-flex size-7 items-center justify-center rounded-grape text-rambutan-400 transition-colors hover:bg-longan-800/60 hover:text-rambutan-100"
                    on:click=move |_| set_active_view.set(AppView::Chat)
                >
                    <Icon name="x" size=16 />
                </button>
            </header>
            <div class="flex flex-col gap-1 border-b border-longan-800/60 px-4 pb-2 md:hidden">
                <form class="flex gap-2" role="search" on:submit=move |event| { event.prevent_default(); reveal_first_match(); }>
                    <input type="search" aria-label="Search settings" placeholder="Search settings…"
                        class="bruhs-control min-h-control min-w-0 flex-1 rounded-grape bg-longan-900 px-2 text-label text-rambutan-100"
                        prop:value=move || nav_query.get() on:input=move |event| nav_query.set(event_target_value(&event)) />
                    <button type="submit" class="bruhs-control min-h-control rounded-grape bg-longan-800 px-2 text-label">"Go"</button>
                </form>
                <Show when=move || !nav_query.get().trim().is_empty() && !SECTIONS.iter().any(|(id, _, label)| settings_match(id, label, &nav_query.get()))>
                    <p role="status" class="text-label-sm text-rambutan-400">"No matching settings"</p>
                </Show>
            </div>
            <div class="flex items-center gap-2 border-b border-longan-800/60 bg-longan-950 px-4 py-2 md:hidden">
                <span class="shrink-0 text-[11px] font-medium uppercase tracking-wider text-rambutan-500">
                    "Section"
                </span>
                <div class="min-w-0 flex-1">
                    <Dropdown
                        options=Signal::derive(|| {
                            SECTIONS
                                .iter()
                                .map(|&(id, _, label)| {
                                    DropdownOption::new(
                                        id,
                                        format!("{} / {label}", section_group_name(id)),
                                    )
                                })
                                .collect::<Vec<_>>()
                        })
                        value=Signal::derive(move || current.get())
                        on_change=Callback::new(move |val: String| {
                            if let Some(&(id, _, _)) = SECTIONS.iter().find(|(id, _, _)| *id == val) {
                                jump(id);
                            }
                        })
                        label="Jump to settings section"
                        class="w-full"
                    />
                </div>
            </div>
            <div class="flex min-h-0 flex-1">
                <nav
                    aria-label="Settings sections"
                    tabindex="-1"
                    data-workspace-focus="settings-nav"
                    class="hidden w-[232px] shrink-0 flex-col gap-0.5 overflow-y-auto border-r border-longan-800/60 p-3 md:flex focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-persimmon-400"
                >
                    <div class="relative mb-2">
                        <span class="pointer-events-none absolute inset-y-0 left-2.5 flex items-center text-rambutan-500">
                            <Icon name="search" size=13 />
                        </span>
                        <input
                            id="settings-nav-filter"
                            type="text"
                            aria-label="Search settings"
                            placeholder="Search settings…"
                            class="h-8 w-full rounded-grape bg-longan-900 pl-7 pr-7 text-label-sm text-rambutan-100 placeholder:text-rambutan-500 inset-ring inset-ring-white/10 focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-persimmon-400"
                            prop:value=move || nav_query.get()
                            on:input=move |ev| nav_query.set(event_target_value(&ev))
                            on:keydown=move |ev: web_sys::KeyboardEvent| match ev.key().as_str() {
                                "Escape" => {
                                    if !nav_query.get_untracked().is_empty() {
                                        nav_query.set(String::new());
                                        ev.prevent_default();
                                        ev.stop_propagation();
                                    }
                                }
                                "Enter" => {
                                    let query = nav_query.get_untracked();
                                    if let Some((id, _, _)) = SECTIONS
                                        .iter()
                                        .find(|(id, _, label)| settings_match(id, label, &query))
                                    {
                                        reveal_match(id);
                                        ev.prevent_default();
                                    }
                                }
                                _ => {}
                            }
                        />
                        <Show when=move || !nav_query.get().is_empty()>
                            <button
                                type="button"
                                aria-label="Clear settings filter"
                                class="absolute inset-y-0 right-1.5 my-auto inline-flex size-5 items-center justify-center rounded-seed text-rambutan-500 hover:bg-longan-800 hover:text-rambutan-100 cursor-pointer"
                                on:click=move |_| nav_query.set(String::new())
                            >
                                <Icon name="x" size=12 />
                            </button>
                        </Show>
                    </div>
                    {move || {
                        let query = nav_query.get();
                        let mut seen_groups: Vec<&'static str> = Vec::new();
                        let mut rendered = Vec::new();
                        for (index, &(id, icon, label)) in SECTIONS.iter().enumerate() {
                            if !settings_match(id, label, &query) {
                                continue;
                            }
                            let group = section_group_name(id);
                            if !seen_groups.contains(&group) {
                                let heading_pad = if seen_groups.is_empty() {
                                    "pt-1"
                                } else {
                                    "pt-3.5"
                                };
                                seen_groups.push(group);
                                rendered.push(
                                    view! {
                                        <div class=format!("px-2 {heading_pad} pb-1 text-[10px] font-semibold uppercase tracking-wider text-rambutan-500 select-none")>
                                            {group}
                                        </div>
                                    }
                                    .into_any(),
                                );
                            }
                            let is_on = Signal::derive(move || current.get() == id);
                            rendered.push(
                                view! {
                                    <button
                                        id=format!("settings-nav-{id}")
                                        type="button"
                                        aria-current=move || if is_on.get() { "true" } else { "false" }
                                        class=move || format!(
                                            "flex min-h-8 items-center gap-2 rounded-grape px-2 py-1.5 text-left text-label transition-colors focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-persimmon-400 {}",
                                            if is_on.get() {
                                                "bg-longan-800/60 text-rambutan-100"
                                            } else {
                                                "text-rambutan-400 hover:bg-longan-800/40 hover:text-rambutan-100"
                                            }
                                        )
                                        on:click=move |_| reveal_match(id)
                                        on:keydown=move |event| move_section_focus(event, index)
                                    >
                                        <Icon name=icon size=16 class="shrink-0 text-rambutan-500" />
                                        <span class="truncate">{label}</span>
                                    </button>
                                }
                                .into_any(),
                            );
                        }
                        if rendered.is_empty() {
                            view! {
                                <p role="status" class="px-2 py-3 text-label-sm text-rambutan-500">
                                    "No matching settings"
                                </p>
                            }
                            .into_any()
                        } else {
                            rendered.into_any()
                        }
                    }}
                </nav>
                <div
                    node_ref=content_ref
                    role="region"
                    aria-label="Settings content"
                    tabindex="-1"
                    data-workspace-focus="settings"
                    class="min-h-0 flex-1 overflow-y-auto focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-persimmon-400"
                    on:scroll=on_scroll
                >
                    <div class="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-4 sm:px-5 sm:py-5 md:px-6">
                        <SettingsSection id="general" title="General">
                            <GeneralSettings />
                        </SettingsSection>
                        <AppearanceSettings />
                        <ChatAndDiffsSettings />
                        <SettingsSection id="updates" title="Updates">
                            <crate::components::updates::UpdatesSettings />
                        </SettingsSection>
                        <SettingsSection id="beta" title="Beta">
                            <BetaSettings />
                        </SettingsSection>
                        <SettingsSection id="archived" title=ARCHIVED_THREADS_TITLE>
                            <archived_threads::ArchivedThreads />
                        </SettingsSection>
                        <EnvironmentsSettings />
                        <DevicesSettings labs=labs_flags />
                        <AccessSettings labs=labs_flags />
                        <BrowserSettings />
                        <ProvidersAndVoiceSettings />
                        <LabsSettings labs=labs_flags />
                        <SettingsSection id="vault" title=VAULT_TITLE description=VAULT_DESCRIPTION>
                            <VaultSettings />
                        </SettingsSection>
                        <SettingsSection id="trusted-folders" title=SETTINGS_TITLE description=SETTINGS_DESCRIPTION>
                            <TrustedFolders />
                        </SettingsSection>
                        <SettingsSection id="apps" title=APPS_TITLE description=APPS_DESCRIPTION>
                            <AppsSettings />
                        </SettingsSection>
                        <SettingsSection id="calendar" title="Calendar">
                            <GoogleCalendarSettings />
                        </SettingsSection>
                        <SettingsSection id="recording" title="Recording">
                            <AutoRecordSettingsPanel />
                        </SettingsSection>
                        <SettingsSection id="transcription" title="Transcription">
                            <WhisperModelSettings />
                        </SettingsSection>
                        <SettingsSection id="speakers" title="Speakers">
                            <DiarizeSettingsPanel />
                        </SettingsSection>
                        <SettingsSection id="people" title="People">
                            <PersonalitySettingsPanel />
                        </SettingsSection>
                        <SettingsSection id="backup" title=BACKUP_TITLE description=BACKUP_DESCRIPTION>
                            <BackupSettings />
                        </SettingsSection>
                        <SettingsSection id="keyboard" title="Keybindings" description="Some keys are reserved by your browser.">
                            <KeyboardSettings />
                        </SettingsSection>
                        <DiagnosticsSettings />
                        <SettingsSection id="about" title="About">
                            <AboutSettings />
                        </SettingsSection>
                        <div class="h-24" aria-hidden="true"></div>
                    </div>
                </div>
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_section_is_last_above_fold() {
        let tops = vec![
            ("general".to_string(), -400.0),
            ("calendar".to_string(), -20.0),
            ("recording".to_string(), 300.0),
        ];
        assert_eq!(active_section(&tops, 96.0).as_deref(), Some("calendar"));
        let top = vec![("general".to_string(), 200.0)];
        assert_eq!(active_section(&top, 96.0).as_deref(), Some("general"));
        assert_eq!(active_section(&[], 96.0), None);
    }

    #[test]
    fn nav_and_shortcut_tables_are_well_formed() {
        assert_eq!(SECTIONS.len(), 24);
        assert_eq!(SECTIONS[1].0, "appearance");
        assert_eq!(SECTIONS[2].0, "chat-diffs");
        assert_eq!(SECTIONS[3].0, "updates");
        assert_eq!(SECTIONS[5], ("archived", "inbox", ARCHIVED_THREADS_TITLE));
        assert_eq!(section_group_name("archived"), "Workspace");
        assert_eq!(SECTIONS[6].0, "environments");
        assert_eq!(SECTIONS[7].0, "devices");
        assert_eq!(SECTIONS[8].0, "access");
        assert_eq!(SECTIONS[9].0, "browser");
        assert_eq!(SECTIONS[10].0, "providers-voice");
        assert_eq!(SECTIONS[11].0, "labs");
        assert_eq!(
            SECTIONS[12],
            ("vault", "shield", bruhs_models::vault::VAULT_TITLE)
        );
        assert_eq!(
            SECTIONS[14],
            ("apps", "globe", bruhs_models::apps::APPS_TITLE)
        );
        assert_eq!(SECTIONS[21].2, "Keybindings");
        assert_eq!(SECTIONS[22].0, "diagnostics");
        let rules = bruhs_models::logic::keybindings::default_keybindings();
        assert!(rules.iter().all(|rule| {
            !rule.command.is_empty()
                && (rule.key.is_empty()
                    && bruhs_models::logic::keybindings::UNBOUND_BY_DEFAULT
                        .contains(&rule.command.as_str())
                    || bruhs_models::logic::keybindings::parse_chord(&rule.key, true).is_some())
        }));
        assert!(rules
            .iter()
            .any(|rule| rule.command == "chat.new" && rule.key == "mod+shift+o"));
        assert!(rules
            .iter()
            .any(|rule| rule.command == "thread.pin" && rule.key == "mod+shift+p"));
    }

    #[test]
    fn settings_nav_filter_matches_label_id_and_group() {
        assert!(section_matches_query("access", "Access", ""));
        assert!(section_matches_query("access", "Access", "  acc  "));
        assert!(section_matches_query(
            "providers-voice",
            "Providers & Voice",
            "voice"
        ));
        assert!(section_matches_query("access", "Access", "connections"));
        assert!(section_matches_query("speakers", "Speakers", "meetings"));
        assert!(!section_matches_query("access", "Access", "meetings"));
    }
}
