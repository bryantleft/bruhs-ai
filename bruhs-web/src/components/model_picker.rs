//! Model picker popover anchored to the composer's model chip:
//! a search field, provider-grouped rows, ↑/↓ + Enter, and a one-line
//! auth status for the provider under the cursor.

use leptos::html::{Button, Div, Input};
use leptos::prelude::*;

use bruhs_models::agent::{custom_model_selection, provider_for_model_id, AgentProvider};
use bruhs_models::runtime_models::{
    cursor_effort_groups, highlighted_id, listed_models, listing_error_line, model_variant_label,
    order_cursor_efforts, reanchor_highlight, replace_listing, ModelChoice, RuntimeModels,
    DISCOVERABLE_PROVIDERS,
};

use crate::auth::CliAuthSignals;
use crate::components::composer::PlanToggle;
use crate::components::provider::{provider_label, ModelMark};
use crate::state::{
    ClaudeEffortSignal, ModelSelectOpen, PermissionModeSignal, RuntimeModelsSignal,
    SetModelSelectOpen, SetPermissionModeSignal,
};
use crate::ui::{Icon, Kbd};
use bruhs_models::logic::cli_login::{AuthStatus, CliSetup, CliSetupStep};
use bruhs_models::logic::run_place::CLAUDE_EFFORTS;
use bruhs_models::PermissionMode;

/// Models whose label, id or provider contains every word of `query`.
pub fn filter_models(models: &[ModelChoice], query: &str) -> Vec<ModelChoice> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    models
        .iter()
        .filter(|m| {
            let hay = format!(
                "{} {} {}",
                m.label.to_lowercase(),
                m.id.to_lowercase(),
                provider_label(m.provider).to_lowercase()
            );
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .cloned()
        .collect()
}

/// Group in first-seen provider order (Anthropic first in the default list).
pub fn group_models(models: &[ModelChoice]) -> Vec<(AgentProvider, Vec<ModelChoice>)> {
    let mut groups: Vec<(AgentProvider, Vec<ModelChoice>)> = Vec::new();
    for m in models {
        match groups.iter_mut().find(|(p, _)| *p == m.provider) {
            Some((_, list)) => list.push(m.clone()),
            None => groups.push((m.provider, vec![m.clone()])),
        }
    }
    groups
}

/// A typed provider/model choice, or the current model while searching,
/// unless it is already one of the `listed` rows.
pub fn custom_model_match(query: &str, current: &str, listed: &[ModelChoice]) -> Option<String> {
    let typed = custom_model_selection(query.trim());
    let candidate = typed.or_else(|| {
        let hay = current.to_lowercase();
        query
            .split_whitespace()
            .all(|word| hay.contains(&word.to_lowercase()))
            .then(|| current.parse().ok())
            .flatten()
    })?;
    (!listed.iter().any(|model| model.id == candidate.as_str())).then(|| candidate.into_inner())
}

/// Short auth line for a provider.
pub fn auth_line(provider: AgentProvider, status: &AuthStatus) -> String {
    if !status.authenticated {
        if let Some(setup) = CliSetup::for_provider(provider) {
            let step = CliSetupStep::after_check(
                status.cli_missing_for(provider),
                status.error.as_deref(),
                false,
            );
            if matches!(step, CliSetupStep::Install | CliSetupStep::CheckFailed) {
                return step.title(setup);
            }
        }
    }
    match provider {
        AgentProvider::Codex => {
            use bruhs_models::logic::cli_login::{CODEX_SIGNED_IN_LINE, CODEX_SIGNED_OUT_LINE};
            if status.authenticated {
                CODEX_SIGNED_IN_LINE.to_string()
            } else {
                CODEX_SIGNED_OUT_LINE.to_string()
            }
        }
        AgentProvider::Claude => {
            if status.authenticated {
                match &status.user {
                    Some(u) => format!("Claude Code signed in as {u}"),
                    None => "Claude Code signed in".to_string(),
                }
            } else {
                "Claude Code not signed in. Run `claude auth login`".to_string()
            }
        }
        AgentProvider::Cursor => "Uses `cursor-agent login`. App tools are unavailable.".into(),
        AgentProvider::Antigravity => {
            "Requires Full access and Antigravity CLI sign-in. App tools are unavailable.".into()
        }
        AgentProvider::Grok => "Uses Grok CLI login. App tools are unavailable.".into(),
        AgentProvider::OpenCode => "Configure providers and models in OpenCode.".into(),
        AgentProvider::Acp => {
            "Configure ACP agents in Workbench → Providers; sign in with the agent's own CLI."
                .into()
        }
    }
}

#[component]
pub fn ModelPicker(anchor: NodeRef<Button>) -> impl IntoView {
    let ModelSelectOpen(open) = expect_context::<ModelSelectOpen>();
    let SetModelSelectOpen(set_open) = expect_context::<SetModelSelectOpen>();
    let current_model = expect_context::<crate::state::CurrentModel>().0;
    let set_current_model = expect_context::<crate::state::SetCurrentModel>().0;
    let crate::state::LastComposerModel(last_model) =
        expect_context::<crate::state::LastComposerModel>();
    let crate::state::ActiveThreadId(active_thread) =
        expect_context::<crate::state::ActiveThreadId>();
    let crate::state::SetThreadsSignal(set_threads) =
        expect_context::<crate::state::SetThreadsSignal>();
    let catalog = expect_context::<crate::thread_catalog::ThreadCatalog>();
    let auth = expect_context::<CliAuthSignals>();
    let RuntimeModelsSignal(runtime_models) = expect_context::<RuntimeModelsSignal>();
    let ClaudeEffortSignal(effort) = expect_context::<ClaudeEffortSignal>();
    let PermissionModeSignal(access) = expect_context::<PermissionModeSignal>();
    let SetPermissionModeSignal(set_access) = expect_context::<SetPermissionModeSignal>();
    let plan_toggle = StoredValue::new(PlanToggle::new(access.get_untracked()));

    let (query, set_query) = signal(String::new());
    let (highlight, set_highlight) = signal(0usize);
    let input_ref = NodeRef::<Input>::new();
    let list_ref = NodeRef::<Div>::new();
    let menu_ref = NodeRef::<Div>::new();
    let menu_position = RwSignal::new(String::new());

    let threads = expect_context::<crate::state::ThreadsSignal>().0;
    let has_saved_model = Memo::new(move |_| {
        last_model.get().is_some()
            || active_thread.with(|active| {
                active.as_ref().is_some_and(|id| {
                    threads.with(|threads| {
                        threads
                            .iter()
                            .any(|thread| thread.id == *id && thread.selected_model().is_some())
                    })
                })
            })
    });
    let all = Memo::new(move |_| runtime_models.with(|listings| listed_models(listings)));
    let flat =
        Memo::new(move |_| all.with(|all| order_cursor_efforts(filter_models(all, &query.get()))));
    let groups = Memo::new(move |_| flat.with(|flat| group_models(flat)));
    let custom = Memo::new(move |_| {
        let current = if has_saved_model.get() {
            current_model.get()
        } else {
            String::new()
        };
        all.with(|all| custom_model_match(&query.get(), &current, all))
    });
    // The current model's row, or the custom row when it is not listed.
    let current_index = move || {
        let cur = current_model.get_untracked();
        let ordered = all.with_untracked(|all| order_cursor_efforts(all.clone()));
        {
            let all = &ordered;
            all.iter().position(|m| m.id == cur).unwrap_or_else(|| {
                if has_saved_model.get_untracked() && custom_model_match("", &cur, all).is_some() {
                    all.len()
                } else {
                    0
                }
            })
        }
    };

    let position_menu = move || {
        let Some(Some(menu)) = menu_ref.try_get_untracked() else {
            return;
        };
        let Some(anchor) = menu.parent_element() else {
            return;
        };
        let Some(window) = web_sys::window() else {
            return;
        };
        let (Some(width), Some(height)) = (
            window.inner_width().ok().and_then(|value| value.as_f64()),
            window.inner_height().ok().and_then(|value| value.as_f64()),
        ) else {
            return;
        };
        let canvas_top = document()
            .query_selector("nav[aria-label=\"Workspace mode\"]")
            .ok()
            .flatten()
            .map_or(0.0, |nav| nav.get_bounding_client_rect().bottom());
        let inset = 8.0;
        let top_bound = canvas_top + inset;
        let available = (height - top_bound - inset).max(0.0);
        let bounds = menu.get_bounding_client_rect();
        let anchor = anchor.get_bounding_client_rect();
        let menu_height = bounds.height().min(available);
        let left = (anchor.right() - bounds.width())
            .clamp(inset, (width - bounds.width() - inset).max(inset));
        let top = (anchor.top() - inset - menu_height)
            .clamp(top_bound, (height - menu_height - inset).max(top_bound));
        menu_position.set(format!(
            "left:{left}px;top:{top}px;max-height:{available}px;"
        ));
    };
    Effect::new(move |_| {
        if open.get() && menu_ref.get().is_some() {
            // Filtering and provider guidance change the popup's height.
            flat.track();
            custom.track();
            highlight.track();
            request_animation_frame(position_menu);
        }
    });
    let resize = window_event_listener(leptos::ev::resize, move |_| {
        if open.get_untracked() {
            position_menu();
        }
    });
    on_cleanup(move || resize.remove());

    Effect::new(move |_| {
        let index = highlight.get();
        if !open.get() {
            return;
        }
        if let Some(list) = list_ref.get() {
            request_animation_frame(move || {
                if let Ok(Some(row)) =
                    list.query_selector(&format!("[data-model-index=\"{index}\"]"))
                {
                    let options = web_sys::ScrollIntoViewOptions::new();
                    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    options.set_inline(web_sys::ScrollLogicalPosition::Nearest);
                    row.scroll_into_view_with_scroll_into_view_options(&options);
                }
            });
        }
    });

    // Opening resets the search and parks the cursor on the current model.
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        set_query.set(String::new());
        set_highlight.set(current_index());
        // Refresh the CLI catalogs on the server, regardless of sign-in status.
        for provider in [AgentProvider::Codex, AgentProvider::Claude]
            .into_iter()
            .chain(DISCOVERABLE_PROVIDERS)
        {
            leptos::task::spawn_local(async move {
                let route = format!(
                    "/api/agent/models/{}",
                    crate::api::segment(provider.as_str())
                );
                let listing = match crate::api::get_json::<RuntimeModels>(&route).await {
                    Ok(listing) => listing,
                    Err(error) => {
                        log::warn!("listing {provider} models: {error}");
                        return;
                    }
                };
                // The model under the highlight before the rows change. The
                // reply can outlive this picker (the composer remounts), so
                // its signals are read with the non-panicking forms.
                let before = flat
                    .try_with_untracked(|rows| {
                        let custom = custom.try_get_untracked().flatten();
                        let index = highlight.try_get_untracked()?;
                        let id = highlighted_id(rows, custom.as_deref(), index);
                        Some((index, id.map(str::to_owned)))
                    })
                    .flatten();
                let mut changed = false;
                runtime_models.maybe_update(|listings| {
                    changed = replace_listing(listings, provider, listing);
                    changed
                });
                let Some((index, previous)) = before.filter(|_| changed) else {
                    return;
                };
                // Arriving rows never move the highlight to another model.
                let (Some(rows), Some(custom)) =
                    (flat.try_get_untracked(), custom.try_get_untracked())
                else {
                    return;
                };
                let index =
                    reanchor_highlight(previous.as_deref(), &rows, custom.as_deref(), index);
                set_highlight.try_set(index);
            });
        }
        gloo_timers::callback::Timeout::new(0, move || {
            if let Some(Some(el)) = input_ref.try_get_untracked() {
                let _ = el.focus();
            }
        })
        .forget();
    });
    // Typing re-anchors the cursor to the first match (only on a real
    // change, so opening keeps the current model highlighted).
    Effect::new(move |prev: Option<String>| {
        let q = query.get();
        if prev.is_some_and(|p| p != q) {
            set_highlight.set(0);
        }
        q
    });

    // Keep the provider's saved session available until the next send
    // decides whether it can resume it.
    let choose = move |id: String| {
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
        if let Some(input) = input_ref.get_untracked() {
            let _ = input.focus();
        }
    };
    let dismiss = move || {
        set_open.set(false);
        if let Some(trigger) = anchor.get_untracked() {
            let _ = trigger.focus();
        }
    };
    let choose_index = move |index: usize| {
        if let Some(id) =
            flat.with_untracked(|models| models.get(index).map(|model| model.id.clone()))
        {
            choose(id);
        } else if index == flat.with_untracked(|models| models.len()) {
            if let Some(id) = custom.get_untracked() {
                choose(id);
            }
        }
    };
    let on_key = move |ev: leptos::ev::KeyboardEvent| {
        let n = flat.with_untracked(|f| f.len()) + usize::from(custom.get_untracked().is_some());
        // ⌘1–9 pick the Nth row.
        if (ev.meta_key() || ev.ctrl_key()) && !ev.shift_key() && !ev.alt_key() {
            if let Some(k) = ev
                .code()
                .strip_prefix("Digit")
                .and_then(|d| d.parse::<usize>().ok())
                .filter(|k| (1..=9).contains(k))
            {
                ev.prevent_default();
                choose_index(k - 1);
                return;
            }
        }
        match ev.key().as_str() {
            "ArrowDown" => {
                ev.prevent_default();
                set_highlight.update(|h| *h = (*h + 1).min(n.saturating_sub(1)));
            }
            "ArrowUp" => {
                ev.prevent_default();
                set_highlight.update(|h| *h = h.saturating_sub(1));
            }
            "Enter" => {
                ev.prevent_default();
                choose_index(highlight.get_untracked().min(n.saturating_sub(1)));
            }
            _ => {}
        }
    };
    let missing_providers = move || {
        if !query.get().trim().is_empty() {
            return Vec::new();
        }
        [AgentProvider::Codex, AgentProvider::Claude].into_iter().filter_map(|provider| {
            if all.with(|rows| rows.iter().any(|row| row.provider == provider)) {
                return None;
            }
            let setup = CliSetup::for_provider(provider)?;
            let missing = auth.for_provider(provider)?.with(|state| {
                state.status.as_ref().is_some_and(|status| status.cli_missing_for(provider))
            });
            Some(if missing {
                view! { <a href=setup.install_guide target="_blank" rel="noopener noreferrer"
                           class="block rounded-grape px-3 py-2 text-label-sm text-persimmon-400 hover:bg-white/5">
                    {format!("Install {}", provider.label())}
                </a> }.into_any()
            } else {
                view! { <p class="px-3 py-2 text-label-sm text-rambutan-400">
                    {format!("{} models unavailable", provider.label())}
                </p> }.into_any()
            })
        }).collect::<Vec<_>>()
    };
    let status_line = move || {
        let provider = flat
            .with(|f| f.get(highlight.get()).map(|m| m.provider))
            .or_else(|| custom.get().map(|id| provider_for_model_id(&id)))
            .unwrap_or_else(|| provider_for_model_id(&current_model.get()));
        runtime_models
            .with(|listings| listing_error_line(listings, provider))
            .unwrap_or_else(|| match auth.for_provider(provider) {
                Some(auth) => auth.with(|auth| {
                    auth.status.as_ref().map_or_else(
                        || {
                            if provider.is_external() {
                                auth_line(provider, &AuthStatus::default())
                            } else {
                                format!("Checking {} setup…", provider.label())
                            }
                        },
                        |status| auth_line(provider, status),
                    )
                }),
                None => auth_line(provider, &AuthStatus::default()),
            })
    };

    view! {
        {move || open.get().then(|| view! {
            <div class="fixed inset-0 z-40" aria-hidden="true" on:click=move |_| dismiss()></div>
            <div
                node_ref=menu_ref
                role="dialog"
                aria-label="Choose model"
                on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                    if ev.key() == "Escape" {
                        ev.prevent_default();
                        ev.stop_propagation();
                        dismiss();
                    }
                }
                style=move || menu_position.get()
                class="fixed z-50 flex w-[22rem] max-w-[calc(100vw-2rem)] flex-col overflow-hidden rounded-grape bg-longan-700 inset-ring inset-ring-white/15"
            >
                <label class="flex shrink-0 items-center gap-2 border-b border-white/10 px-3 py-2">
                    <Icon name="search" size=16 class="shrink-0 text-rambutan-400" />
                    <input
                        node_ref=input_ref
                        type="text"
                        placeholder="Search models or enter provider/model…"
                        aria-label="Search models"
                        class="min-w-0 flex-1 bg-transparent text-body-sm text-rambutan-100 placeholder:text-rambutan-500 focus:outline-none"
                        prop:value=move || query.get()
                        on:input=move |ev| set_query.set(event_target_value(&ev))
                        on:keydown=on_key
                    />
                    <Kbd class="text-rambutan-400">"esc"</Kbd>
                </label>
                <div node_ref=list_ref role="listbox" aria-label="Models" class="model-picker-options min-h-0 max-h-72 overflow-y-auto p-1">
                    {move || {
                        let gs = groups.get();
                        if gs.is_empty() && custom.get().is_none() {
                            return view! {
                                <p class="px-3 py-6 text-center text-label-sm text-rambutan-400">"No models match. Enter a model as cursor/model, antigravity/model, grok/model or opencode/provider/model."</p>
                            }.into_any();
                        }
                        let mut index = 0usize;
                        gs.into_iter().map(|(provider, models)| {
                            let header = provider_label(provider);
                            let offset = index;
                            index += models.len();
                            let rows = cursor_effort_groups(&models).into_iter().map(|group| {
                                let m = &models[group[0]];
                                if group.len() > 1 {
                                    let (name, _) = model_variant_label(&m.id, &m.label);
                                    let name = name.to_owned();
                                    let choices = group.into_iter().map(|member| {
                                        let variant = &models[member];
                                        let id = variant.id.clone();
                                        let selected_id = id.clone();
                                        let i = offset + member;
                                        let (_, effort) = model_variant_label(&id, &variant.label);
                                        let effort = effort.unwrap_or_default();
                                        view! {
                                            <button type="button" role="option"
                                                data-model-index=i title=id.clone() data-model-id=id.clone()
                                                aria-label=format!("{name}, {effort}")
                                                aria-selected=move || (highlight.get() == i).to_string()
                                                class=move || if current_model.get() == selected_id || highlight.get() == i {
                                                    "rounded bg-white/15 px-2 py-1 text-label-sm text-rambutan-100"
                                                } else {
                                                    "rounded bg-white/5 px-2 py-1 text-label-sm text-rambutan-300 hover:bg-white/10"
                                                }
                                                on:mouseenter=move |_| set_highlight.set(i)
                                                on:click=move |_| choose(id.clone())
                                            >{effort}</button>
                                        }
                                    }).collect_view();
                                    return view! {
                                        <div data-cursor-effort-group="" class="flex items-start gap-3 rounded-grape px-2 py-2">
                                            <ModelMark id=m.id.clone() label=m.label.clone() />
                                            <div class="min-w-0 flex-1">
                                                <div class="truncate text-label text-rambutan-100">{name}</div>
                                                <div class="mt-1 flex flex-wrap gap-1">{choices}</div>
                                            </div>
                                        </div>
                                    }.into_any();
                                }
                                let i = offset + group[0];
                                let id_choose = m.id.clone();
                                let id_selected = m.id.clone();
                                let is_selected = Signal::derive(move || current_model.get() == id_selected);
                                let is_hot = Signal::derive(move || highlight.get() == i);
                                let (label, effort) = model_variant_label(&m.id, &m.label);
                                let label = label.to_owned();
                                let id_text = m.id.clone();
                                view! {
                                    <button
                                        type="button"
                                        role="option"
                                        data-model-index=i
                                        aria-selected=move || is_hot.get().to_string()
                                        class=move || format!(
                                            "flex w-full items-center gap-3 rounded-grape px-2 py-2 text-left transition-colors {}",
                                            if is_hot.get() { "bg-white/[0.06]" } else { "" }
                                        )
                                        on:mouseenter=move |_| set_highlight.set(i)
                                        on:click=move |_| choose(id_choose.clone())
                                    >
                                        <ModelMark id=id_text.clone() label=m.label.clone() />
                                        <div class="min-w-0 flex-1">
                                            <div class="flex min-w-0 items-center gap-1.5">
                                                <span class="truncate text-label text-rambutan-100">{label}</span>
                                                {effort.map(|effort| view! {
                                                    <span class="shrink-0 rounded bg-white/5 px-1 text-label-sm text-rambutan-300">{effort}</span>
                                                })}
                                            </div>
                                            <div class="mt-0.5 flex items-center gap-1.5 text-label-sm text-rambutan-400">
                                                <span class="truncate">{id_text}</span>
                                            </div>
                                        </div>
                                        {(i < 9).then(|| view! {
                                            <Kbd class="text-rambutan-400">{format!("⌘{}", i + 1)}</Kbd>
                                        })}
                                        {move || is_selected.get().then(|| view! {
                                            <Icon name="check" size=16 class="shrink-0 text-rambutan-100" />
                                        })}
                                    </button>
                                }.into_any()
                            }).collect_view();
                            view! {
                                <div>
                                    <div class="px-2 pb-1 pt-2 text-label-sm uppercase tracking-widest text-rambutan-400">{header}</div>
                                    {rows}
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                    {missing_providers}
                    {move || custom.get().map(|id| {
                        let index = flat.with(|models| models.len());
                        let id_choose = id.clone();
                        let is_selected_id = id.clone();
                        view! {
                            <button
                                type="button"
                                role="option"
                                data-model-index=index
                                aria-selected=move || (highlight.get() == index).to_string()
                                class=move || format!("flex w-full items-center gap-3 rounded-grape px-2 py-2 text-left {}", if highlight.get() == index { "bg-white/[0.06]" } else { "" })
                                on:mouseenter=move |_| set_highlight.set(index)
                                on:click=move |_| choose(id_choose.clone())
                            >
                                <ModelMark id=id.clone() />
                                <div class="min-w-0 flex-1">
                                    <div class="truncate text-label text-rambutan-100">"Use "{id}</div>
                                    <div class="mt-0.5 text-label-sm text-rambutan-400">"Use the model configured with this provider."</div>
                                </div>
                                {move || (current_model.get() == is_selected_id).then(|| view! { <Icon name="check" size=16 class="shrink-0 text-rambutan-100" /> })}
                            </button>
                        }
                    })}
                </div>
                <div class="shrink-0 border-t border-white/10 px-3 py-2.5 flex flex-col gap-2.5 bg-longan-800/40">
                    {move || matches!(provider_for_model_id(&current_model.get()), AgentProvider::Claude | AgentProvider::Codex).then(|| view! {
                        <div class="flex flex-col gap-1">
                            <span class="text-[11px] font-medium text-rambutan-500">"Effort"</span>
                            <div role="radiogroup" aria-label="Effort" class="grid grid-cols-5 gap-1">
                                {std::iter::once(None).chain(CLAUDE_EFFORTS.into_iter().map(Some)).map(|level| {
                                    let label = level.unwrap_or("Default");
                                    view! {
                                        <button
                                            type="button"
                                            role="radio"
                                            data-effort-default=level.is_none().then_some("")
                                            aria-checked=move || (effort.get().as_deref() == level).to_string()
                                            class=move || format!(
                                                "bruhs-control inline-flex h-7 items-center justify-center rounded-seed px-1.5 text-[11px] font-medium transition-colors cursor-pointer {}",
                                                if effort.get().as_deref() == level {
                                                    "bg-longan-700 text-rambutan-100 inset-ring inset-ring-white/15"
                                                } else {
                                                    "text-rambutan-400 hover:bg-longan-800/70 hover:text-rambutan-200"
                                                }
                                            )
                                            on:click=move |_| effort.set(level.map(str::to_string))
                                        >
                                            {label}
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                    })}
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <div role="radiogroup" aria-label="Mode" class="inline-flex items-center rounded-seed bg-longan-900/70 p-0.5 inset-ring inset-ring-white/8">
                            {[false, true].into_iter().map(|plan| view! {
                                <button
                                    type="button"
                                    role="radio"
                                    aria-checked=move || ((access.get() == PermissionMode::Plan) == plan).to_string()
                                    class=move || format!(
                                        "bruhs-control inline-flex h-6 items-center justify-center rounded-[5px] px-2 text-[11px] font-medium transition-colors cursor-pointer {}",
                                        if (access.get() == PermissionMode::Plan) == plan {
                                            "bg-longan-700 text-rambutan-100"
                                        } else {
                                            "text-rambutan-400 hover:text-rambutan-200"
                                        }
                                    )
                                    on:click=move |_| {
                                        let current = access.get_untracked();
                                        if (current == PermissionMode::Plan) != plan {
                                            let next = plan_toggle.try_update_value(|toggle| toggle.toggle(current)).unwrap_or(current);
                                            set_access.set(next);
                                        }
                                    }
                                >
                                    {if plan { "Plan" } else { "Build" }}
                                </button>
                            }).collect_view()}
                        </div>
                        <div role="radiogroup" aria-label="Access mode" class="inline-flex items-center rounded-seed bg-longan-900/70 p-0.5 inset-ring inset-ring-white/8">
                            {[
                                (PermissionMode::Default, "Ask"),
                                (PermissionMode::AcceptEdits, "Edits"),
                                (PermissionMode::BypassPermissions, "Full"),
                            ].into_iter().map(|(mode, short)| view! {
                                <button
                                    type="button"
                                    role="radio"
                                    data-option-access=if mode == PermissionMode::Default { Some("") } else { None }
                                    aria-label=mode.label()
                                    aria-checked=move || (access.get() == mode).to_string()
                                    title=move || mode.description(Some(provider_for_model_id(&current_model.get())))
                                    class=move || {
                                        let selected = access.get() == mode;
                                        let tone = if selected && mode == PermissionMode::BypassPermissions {
                                            "bg-lychee-500/20 text-lychee-200"
                                        } else if selected {
                                            "bg-longan-700 text-rambutan-100"
                                        } else {
                                            "text-rambutan-400 hover:text-rambutan-200"
                                        };
                                        format!("bruhs-control inline-flex h-6 items-center justify-center rounded-[5px] px-2 text-[11px] font-medium transition-colors cursor-pointer {tone}")
                                    }
                                    on:click=move |_| {
                                        set_access.set(mode);
                                        plan_toggle.set_value(PlanToggle::new(mode));
                                    }
                                >
                                    {short}
                                </button>
                            }).collect_view()}
                        </div>
                    </div>
                </div>
                <div class="shrink-0 border-t border-white/10 px-3 py-2 text-label-sm text-rambutan-400" role="status">
                    {status_line}
                </div>
            </div>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, label: &str, provider: AgentProvider) -> ModelChoice {
        ModelChoice {
            id: id.into(),
            label: label.into(),
            provider,
        }
    }

    fn catalog() -> Vec<ModelChoice> {
        listed_models(&[])
    }

    #[test]
    fn filter_matches_label_id_and_provider_words() {
        let all = vec![
            m(
                "claude-sonnet-4-6",
                "Claude Sonnet 4.6",
                AgentProvider::Claude,
            ),
            m("gpt-5.5", "GPT-5.5", AgentProvider::Codex),
        ];
        assert_eq!(filter_models(&all, "sonnet").len(), 1);
        assert_eq!(filter_models(&all, "openai").len(), 1);
        assert_eq!(filter_models(&all, "gpt 5").len(), 1);
        assert_eq!(filter_models(&all, "").len(), 2);
        assert!(filter_models(&all, "gemini").is_empty());
    }

    #[test]
    fn groups_keep_first_seen_provider_order() {
        let all = [
            m("a", "A", AgentProvider::Claude),
            m("b", "B", AgentProvider::Codex),
            m("c", "C", AgentProvider::Claude),
        ];
        let g = group_models(&all);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].0, AgentProvider::Claude);
        assert_eq!(g[0].1.len(), 2);
    }

    #[test]
    fn auth_lines_name_the_fix() {
        let signed_out = AuthStatus::default();
        assert!(auth_line(AgentProvider::Codex, &signed_out).contains("codex login"));
        assert!(auth_line(AgentProvider::Claude, &signed_out).contains("claude auth login"));
        let signed_in = AuthStatus {
            authenticated: true,
            ..signed_out
        };
        assert_eq!(
            auth_line(AgentProvider::Codex, &signed_in),
            "Codex CLI signed in"
        );
    }

    #[test]
    fn custom_model_search_accepts_explicit_providers_and_retains_the_current_choice() {
        let all = catalog();
        assert_eq!(
            custom_model_match("grok/my-model", "claude-sonnet-4-6", &all),
            Some("grok/my-model".into())
        );
        assert_eq!(
            custom_model_match("", "opencode/local/my-model", &all),
            Some("opencode/local/my-model".into())
        );
        assert_eq!(
            custom_model_match("local", "opencode/local/my-model", &all),
            Some("opencode/local/my-model".into())
        );
        assert!(custom_model_match("unknown/my-model", "claude-sonnet-4-6", &all).is_none());
        assert!(custom_model_match("cursor/default", "claude-sonnet-4-6", &all).is_none());
    }

    #[test]
    fn listed_cursor_models_are_rows_not_custom_entries() {
        let listings = vec![(
            AgentProvider::Cursor,
            RuntimeModels {
                models: vec![m("cursor/gpt-5", "GPT-5", AgentProvider::Cursor)],
                error: None,
            },
        )];
        let all = listed_models(&listings);
        assert!(custom_model_match("", "cursor/gpt-5", &all).is_none());
        assert_eq!(
            custom_model_match("", "cursor/gpt-5", &catalog()),
            Some("cursor/gpt-5".into())
        );
        let cursor = filter_models(&all, "cursor");
        let ids: Vec<&str> = cursor.iter().map(|model| model.id.as_str()).collect();
        assert_eq!(ids, ["cursor/default", "cursor/gpt-5"]);
        assert_eq!(listing_error_line(&listings, AgentProvider::Cursor), None);
    }

    #[test]
    fn external_provider_auth_lines_do_not_claim_a_verified_login() {
        for provider in AgentProvider::ALL
            .iter()
            .copied()
            .filter(|provider| provider.is_external())
        {
            let line = auth_line(provider, &AuthStatus::default());
            assert!(!line.contains("signed in"));
            assert!(!line.is_empty());
        }
    }
}
