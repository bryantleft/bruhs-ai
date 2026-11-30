//! Thread header: `project / title` breadcrumb with inline rename, plus the
//! top-right thread details popover, terminal drawer toggle, and right-panel
//! toggle.

use leptos::html::Input;
use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

use bruhs_models::logic::run_place::WorkspaceChoice;
use bruhs_models::logic::text::resolve_rename;

use crate::api::{checkout_git_branch, git_status, list_git_branches};
use crate::components::terminal_panel::open_terminal_session;
use crate::state::{
    ActiveProjectSignal, ActiveTerminalId, BaseBranchSignal, BranchMenuOpen, GitStatusSignal,
    IsStreaming, PanelSurface, PreviousWorktreeSignal, RightPanelSignal, RunChoiceSignal,
    SetProjectPickerOpen, TerminalOpen, TerminalSessions, WorkspaceMenuOpen,
};
use crate::ui::Icon;

#[component]
pub fn ChatHeader(thread_id: String) -> impl IntoView {
    let catalog = expect_context::<crate::thread_catalog::ThreadCatalog>();
    let threads = expect_context::<crate::state::ThreadsSignal>().0;
    let set_threads = expect_context::<crate::state::SetThreadsSignal>().0;
    let tasks = expect_context::<crate::state::BackgroundTasksSignal>().0;
    let RightPanelSignal(panel) = expect_context::<RightPanelSignal>();
    let TerminalOpen(terminal_open) = expect_context::<TerminalOpen>();
    let TerminalSessions(terminal_sessions) = expect_context::<TerminalSessions>();
    let ActiveTerminalId(active_terminal_id) = expect_context::<ActiveTerminalId>();
    let ActiveProjectSignal(active_project) = expect_context::<ActiveProjectSignal>();

    let id = StoredValue::new(thread_id);
    let thread = Signal::derive(move || {
        id.with_value(|id| threads.with(|ts| ts.iter().find(|t| &t.id == id).cloned()))
    });
    let title = Signal::derive(move || thread.get().map(|t| t.title).unwrap_or_default());
    let project = Signal::derive(move || {
        thread
            .get()
            .map(|t| t.project_name)
            .filter(|p| !p.is_empty())
    });
    let project_path = Signal::derive(move || {
        thread
            .get()
            .and_then(|t| t.worktree_path.or(t.project_path))
    });
    let started = Signal::derive(move || {
        thread
            .get()
            .is_some_and(|t| t.run_locked || t.worktree_path.is_some())
    });
    // The thread's role, by its current name. A deleted role shows nothing.
    let roles = expect_context::<crate::state::RolesSignal>().0;
    let role = Signal::derive(move || {
        let id = thread.get()?.role?;
        roles.with(|book| book.find(&id).map(|role| role.name.clone()))
    });
    let running = Signal::derive(move || {
        tasks.with(|ts| {
            ts.iter()
                .filter(|t| t.status == bruhs_models::api::TaskStatus::Running)
                .count()
        })
    });

    // Inline rename
    let renaming = RwSignal::new(false);
    let draft = RwSignal::new(String::new());
    let input_ref = NodeRef::<Input>::new();
    let start_rename = move || {
        draft.set(title.get_untracked());
        renaming.set(true);
    };
    Effect::new(move |_| {
        if renaming.get() {
            if let Some(el) = input_ref.get() {
                let _ = el.focus();
                el.select();
            }
        }
    });
    let commit = move || {
        if !renaming.get_untracked() {
            return;
        }
        renaming.set(false);
        let original = title.get_untracked();
        if let Some(new_title) = resolve_rename(&draft.get_untracked(), &original) {
            let tid = id.get_value();
            set_threads.update(move |ts| {
                if let Some(t) = ts.iter_mut().find(|t| t.id == tid) {
                    let original = t.clone();
                    t.title = new_title;
                    catalog.persist(Some(original), t.clone());
                }
            });
        }
    };
    let cancel = move || renaming.set(false);

    let choose_project = move || {
        expect_context::<SetProjectPickerOpen>().0.set(true);
    };

    let toggle_terminal = move |_| {
        let opening = !terminal_open.get_untracked();
        if opening && terminal_sessions.with_untracked(|sessions| sessions.is_empty()) {
            let place = thread
                .get_untracked()
                .and_then(|t| {
                    t.worktree_path
                        .or(t.project_path)
                        .map(|path| (t.project_name, path))
                })
                .or_else(|| active_project.get_untracked().map(|p| (p.name, p.path)));
            let (name, path) = match place {
                Some((name, path)) => (Some(name), Some(path)),
                None => (None, None),
            };
            open_terminal_session(terminal_sessions, active_terminal_id, path, name);
        }
        terminal_open.update(|open| *open = !*open);
    };

    view! {
        <div data-chat-header="" class="group/header flex h-full min-w-0 flex-1 items-center gap-2">
            <nav aria-label="Thread breadcrumb" class="min-w-0 flex-1">
                <ol class="m-0 flex min-w-0 list-none items-center gap-1.5 p-0 text-label">
                    <li class="flex shrink-0 items-center">
                        <button type="button" title=move || project.get().unwrap_or_else(|| "Choose project folder".into()) aria-label="Choose project folder"
                            class="bruhs-control inline-flex size-control-sm max-w-40 items-center justify-center gap-1.5 rounded-seed px-1.5 text-rambutan-400 transition-colors hover:bg-longan-800/40 hover:text-rambutan-100 sm:h-control-sm sm:w-auto sm:justify-start"
                            on:click=move |_| choose_project()>
                            <Icon name="folder" size=15 class="shrink-0" />
                            <span class="hidden truncate sm:inline">{move || project.get().unwrap_or_else(|| "Add project".into())}</span>
                        </button>
                    </li>
                    <li aria-hidden="true" class="flex shrink-0 items-center text-rambutan-600">"/"</li>
                    <li aria-current="page" class="flex min-w-0 flex-1 items-center gap-1 text-rambutan-100">
                        <Show
                            when=move || renaming.get()
                            fallback=move || view! {
                                <h1
                                    class="min-w-0 cursor-text truncate text-label font-medium"
                                    title="Double click to rename"
                                    on:dblclick=move |_| start_rename()
                                >
                                    {move || bruhs_models::logic::text::plain_title(&title.get()).into_owned()}
                                </h1>
                                {move || role.get().map(|name| {
                                    let hint = format!("Role: {name}. /role changes it.");
                                    view! {
                                        <span
                                            data-thread-role=""
                                            title=hint
                                            class="ml-1 max-w-[8rem] shrink-0 truncate rounded-seed bg-longan-800/60 px-1.5 text-label-sm text-rambutan-300"
                                        >
                                            {name}
                                        </span>
                                    }
                                })}
                                <button
                                    type="button"
                                    aria-label="Rename thread"
                                    title="Rename thread"
                                    class="ml-1 inline-flex size-control-xs shrink-0 items-center justify-center rounded-seed text-rambutan-500 opacity-0 transition-colors hover:bg-longan-800/50 hover:text-rambutan-100 group-hover/header:opacity-100 focus-visible:opacity-100"
                                    on:click=move |_| start_rename()
                                >
                                    <Icon name="pen-line" size=15 />
                                </button>
                            }
                        >
                            <input
                                node_ref=input_ref
                                type="text"
                                aria-label="Thread title"
                                class="min-w-0 flex-1 rounded-seed bg-transparent px-1 text-label text-rambutan-100 inset-ring inset-ring-persimmon-400/40 focus:outline-none"
                                prop:value=move || draft.get()
                                on:input=move |ev| draft.set(event_target_value(&ev))
                                on:keydown=move |ev| {
                                    match ev.key().as_str() {
                                        "Enter" => { ev.prevent_default(); commit(); }
                                        "Escape" => { ev.prevent_default(); cancel(); }
                                        _ => {}
                                    }
                                }
                                on:blur=move |_| commit()
                            />
                        </Show>
                    </li>
                </ol>
            </nav>
            <div class="flex shrink-0 items-center gap-1">
                <ThreadDetailsPopover
                    project=project
                    project_path=project_path
                    started=started
                    running=running
                />
                <button
                    type="button"
                    data-terminal-toggle=""
                    aria-label="Toggle terminal (⌘J)"
                    title="Toggle terminal (⌘J)"
                    aria-pressed=move || terminal_open.get().to_string()
                    class=move || {
                        let base = "bruhs-control inline-flex size-control-sm items-center justify-center rounded-grape transition-colors cursor-pointer";
                        if terminal_open.get() {
                            format!("{base} bg-longan-800/60 text-rambutan-100")
                        } else {
                            format!("{base} text-rambutan-400 hover:bg-longan-800/50 hover:text-rambutan-100")
                        }
                    }
                    on:click=toggle_terminal
                >
                    <Icon name="panel-bottom" size=16 />
                </button>
                <button
                    type="button"
                    data-right-panel-toggle=""
                    aria-label="Toggle right panel (⌘⌥B)"
                    title="Toggle right panel (⌘⌥B)"
                    aria-pressed=move || panel.get().open.to_string()
                    class=move || {
                        let base = "bruhs-control inline-flex size-control-sm items-center justify-center rounded-grape transition-colors cursor-pointer";
                        if panel.get().open {
                            format!("{base} bg-longan-800/60 text-rambutan-100")
                        } else {
                            format!("{base} text-rambutan-400 hover:bg-longan-800/50 hover:text-rambutan-100")
                        }
                    }
                    on:click=move |_| panel.update(|p| p.toggle())
                >
                    <Icon name="panel-right" size=16 />
                </button>
            </div>
        </div>
    }
}

#[component]
fn ThreadDetailsPopover(
    project: Signal<Option<String>>,
    project_path: Signal<Option<String>>,
    started: Signal<bool>,
    running: Signal<usize>,
) -> impl IntoView {
    let SetProjectPickerOpen(set_project_picker_open) = expect_context::<SetProjectPickerOpen>();
    let RightPanelSignal(panel) = expect_context::<RightPanelSignal>();
    let GitStatusSignal(git) = expect_context::<GitStatusSignal>();
    let IsStreaming(is_streaming) = expect_context::<IsStreaming>();
    let BranchMenuOpen(branch_open) = expect_context::<BranchMenuOpen>();
    let WorkspaceMenuOpen(workspace_open) = expect_context::<WorkspaceMenuOpen>();
    let RunChoiceSignal(run_choice) = expect_context::<RunChoiceSignal>();
    let BaseBranchSignal(base_branch) = expect_context::<BaseBranchSignal>();
    let PreviousWorktreeSignal(previous_worktree) = expect_context::<PreviousWorktreeSignal>();

    let details_open = RwSignal::new(false);
    let branches = RwSignal::new(Vec::<String>::new());
    let current = RwSignal::new(Option::<String>::None);

    let close_all = move || {
        details_open.set(false);
        branch_open.set(false);
        workspace_open.set(false);
    };

    // Keep keyboard shortcuts (⌘⇧G for branches, ⌘⇧X for workspace) opening
    // the thread details popover directly to that section.
    Effect::new(move |_| {
        if branch_open.get() {
            workspace_open.set(false);
            details_open.set(true);
        }
    });
    Effect::new(move |_| {
        if workspace_open.get() {
            branch_open.set(false);
            details_open.set(true);
        }
    });

    // Escape closes the popover while open.
    let esc_listener = StoredValue::new_local(None::<Closure<dyn Fn(web_sys::Event)>>);
    Effect::new(move |_| {
        if details_open.get() {
            if esc_listener.with_value(|l| l.is_some()) {
                return;
            }
            let closure = Closure::<dyn Fn(web_sys::Event)>::new(move |raw: web_sys::Event| {
                if let Ok(ev) = raw.dyn_into::<web_sys::KeyboardEvent>() {
                    if ev.key() == "Escape" {
                        let _ = details_open.try_set(false);
                        let _ = branch_open.try_set(false);
                        let _ = workspace_open.try_set(false);
                    }
                }
            });
            if let Some(window) = web_sys::window() {
                let _ = window
                    .add_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref());
            }
            esc_listener.set_value(Some(closure));
        } else if let Some(closure) = esc_listener.try_update_value(|l| l.take()).flatten() {
            if let Some(window) = web_sys::window() {
                let _ = window.remove_event_listener_with_callback(
                    "keydown",
                    closure.as_ref().unchecked_ref(),
                );
            }
        }
    });

    let refresh = move || {
        let Some(path) = project_path.get_untracked() else {
            branches.set(Vec::new());
            current.set(None);
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            let resp = list_git_branches(&path).await.unwrap_or_else(|error| {
                log::debug!("thread details: no branches for {path}: {error}");
                Default::default()
            });
            let _ = branches.try_set(resp.branches);
            let _ = current.try_set(resp.current);
            match git_status(&path).await {
                Ok(status) => git.set(status),
                Err(error) => log::debug!("thread details: git status failed for {path}: {error}"),
            }
        });
    };

    Effect::new(move |_| {
        project_path.track();
        refresh();
    });
    Effect::new(move |prev: Option<bool>| {
        let streaming = is_streaming.get();
        if prev == Some(true) && !streaming {
            refresh();
        }
        streaming
    });

    let pick_branch = move |branch: String| {
        branch_open.set(false);
        let choice = run_choice.get_untracked();
        if !started.get_untracked() && choice == WorkspaceChoice::NewWorktree {
            base_branch.set(branch);
            return;
        }
        if !started.get_untracked() && choice == WorkspaceChoice::PreviousWorktree {
            return;
        }
        let Some(path) = project_path.get_untracked() else {
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            match checkout_git_branch(&path, &branch).await {
                Ok(()) => refresh(),
                Err(e) => log::warn!("checkout failed: {e}"),
            }
        });
    };

    let branch_label = Signal::derive(move || {
        if !started.get() && run_choice.get() == WorkspaceChoice::NewWorktree {
            let base = base_branch.get();
            if !base.is_empty() {
                return Some(base);
            }
        }
        if !started.get() && run_choice.get() == WorkspaceChoice::PreviousWorktree {
            if let Some(item) = previous_worktree.get() {
                return Some(item.branch);
            }
        }
        current.get()
    });
    let branch_title = Signal::derive(move || {
        if !started.get() && run_choice.get() == WorkspaceChoice::NewWorktree {
            "Base branch (⌘⇧G)".to_string()
        } else if !started.get() && run_choice.get() == WorkspaceChoice::PreviousWorktree {
            "Previous worktree (⌘⇧G)".to_string()
        } else {
            "Switch branch (⌘⇧G)".to_string()
        }
    });
    let workspace_title = Signal::derive(move || {
        if started.get() {
            "Workspace for the next thread (⌘⇧X)".to_string()
        } else {
            "Where this thread runs (⌘⇧X)".to_string()
        }
    });
    let dirty_count = Signal::derive(move || git.with(|g| g.dirty.len()));

    let row_class = "flex min-h-control w-full items-center gap-2.5 rounded-seed px-2.5 py-1.5 text-left text-label-sm text-rambutan-200 transition-colors hover:bg-longan-800/60 hover:text-rambutan-100 cursor-pointer";

    view! {
        <div
            class="relative inline-flex"
            data-git-branch=move || current.get().unwrap_or_default()
        >
            <button
                type="button"
                data-thread-details-toggle=""
                aria-label="Thread details"
                title="Thread details"
                aria-haspopup="dialog"
                aria-expanded=move || details_open.get().to_string()
                class=move || {
                    let base = "bruhs-control inline-flex size-control-sm items-center justify-center rounded-grape transition-colors cursor-pointer";
                    if details_open.get() {
                        format!("{base} bg-longan-800/60 text-rambutan-100")
                    } else {
                        format!("{base} text-rambutan-400 hover:bg-longan-800/50 hover:text-rambutan-100")
                    }
                }
                on:click=move |_| {
                    if details_open.get_untracked() {
                        close_all();
                    } else {
                        details_open.set(true);
                    }
                }
            >
                <Icon name="square-menu" size=16 />
            </button>

            <Show when=move || details_open.get() fallback=|| ()>
                <div
                    class="fixed inset-0 z-40 cursor-default"
                    aria-hidden="true"
                    on:click=move |_| close_all()
                />
                <div
                    role="dialog"
                    aria-label="Thread details"
                    data-thread-details-popover=""
                    class="absolute right-0 top-full z-50 mt-2 w-[280px] max-w-[calc(100vw-1.5rem)] rounded-lychee bg-longan-900/95 p-1.5 shadow-xl shadow-black/40 inset-ring inset-ring-white/10"
                >
                    // Top group: project & workspace checkout mode
                    <div class="flex flex-col gap-0.5">
                        <button
                            type="button"
                            class=row_class
                            title="Change project folder"
                            on:click=move |_| {
                                close_all();
                                set_project_picker_open.set(true);
                            }
                        >
                            <Icon name="folder" size=14 class="shrink-0 text-rambutan-400" />
                            <span class="min-w-0 flex-1 truncate font-medium text-rambutan-100">
                                {move || project.get().unwrap_or_else(|| "Add project".into())}
                            </span>
                            <Icon name="folder-open" size=14 class="shrink-0 text-rambutan-500" />
                        </button>

                        {move || project.get().is_some().then(|| view! {
                            <div class="flex flex-col">
                                <button
                                    type="button"
                                    class=row_class
                                    data-run-choice=move || run_choice.get().as_str()
                                    aria-expanded=move || workspace_open.get().to_string()
                                    title=move || workspace_title.get()
                                    on:click=move |_| {
                                        branch_open.set(false);
                                        workspace_open.update(|open| *open = !*open);
                                    }
                                >
                                    <Icon name="layers" size=14 class="shrink-0 text-rambutan-400" />
                                    <span class="min-w-0 flex-1 truncate">
                                        {move || run_choice.get().label()}
                                    </span>
                                    <span class=move || {
                                        if workspace_open.get() {
                                            "inline-flex shrink-0 text-rambutan-500 transition-transform rotate-180"
                                        } else {
                                            "inline-flex shrink-0 text-rambutan-500 transition-transform"
                                        }
                                    }>
                                        <Icon name="chevron-down" size=13 />
                                    </span>
                                </button>
                                <Show when=move || workspace_open.get() fallback=|| ()>
                                    <div class="mt-0.5 mb-1 flex flex-col gap-0.5 rounded-seed bg-longan-950/60 p-1 inset-ring inset-ring-white/5">
                                        {move || {
                                            let mut choices = vec![
                                                WorkspaceChoice::Checkout,
                                                WorkspaceChoice::NewWorktree,
                                            ];
                                            if previous_worktree.get().is_some() {
                                                choices.push(WorkspaceChoice::PreviousWorktree);
                                            }
                                            choices.into_iter().map(|choice| {
                                                let detail = (choice == WorkspaceChoice::PreviousWorktree)
                                                    .then(|| previous_worktree.get().map(|item| item.label))
                                                    .flatten();
                                                let selected = Signal::derive(move || run_choice.get() == choice);
                                                view! {
                                                    <button
                                                        type="button"
                                                        data-workspace-option=choice.as_str()
                                                        class=move || {
                                                            let base = "flex w-full items-center gap-2 rounded-seed px-2 py-1.5 text-left text-label-sm transition-colors cursor-pointer";
                                                            if selected.get() {
                                                                format!("{base} bg-longan-800/70 text-rambutan-100")
                                                            } else {
                                                                format!("{base} text-rambutan-300 hover:bg-longan-800/50 hover:text-rambutan-100")
                                                            }
                                                        }
                                                        on:click=move |_| {
                                                            run_choice.set(choice);
                                                            workspace_open.set(false);
                                                        }
                                                    >
                                                        <span class="flex min-w-0 flex-1 flex-col">
                                                            <span class="truncate">{choice.label()}</span>
                                                            {detail.map(|text| view! {
                                                                <span class="truncate text-[11px] text-rambutan-500">{text}</span>
                                                            })}
                                                        </span>
                                                        {move || selected.get().then(|| view! {
                                                            <Icon name="check" size=13 class="shrink-0 text-persimmon-400" />
                                                        })}
                                                    </button>
                                                }
                                            }).collect_view()
                                        }}
                                    </div>
                                </Show>
                            </div>
                        })}
                    </div>

                    <div role="separator" class="my-1.5 h-px bg-white/10" />

                    // Bottom group: branch, changes, tasks
                    <div class="flex flex-col gap-0.5">
                        {move || branch_label.get().map(|branch| {
                            let b = branch.clone();
                            view! {
                                <div class="flex flex-col">
                                    <button
                                        type="button"
                                        class=row_class
                                        data-branch-chip=""
                                        data-base-branch=move || base_branch.get()
                                        aria-expanded=move || branch_open.get().to_string()
                                        title=move || branch_title.get()
                                        on:click=move |_| {
                                            workspace_open.set(false);
                                            branch_open.update(|v| *v = !*v);
                                        }
                                    >
                                        <Icon name="git-branch" size=14 class="shrink-0 text-rambutan-400" />
                                        <span class="min-w-0 flex-1 truncate">{b}</span>
                                        <span class=move || {
                                            if branch_open.get() {
                                                "inline-flex shrink-0 text-rambutan-500 transition-transform rotate-180"
                                            } else {
                                                "inline-flex shrink-0 text-rambutan-500 transition-transform"
                                            }
                                        }>
                                            <Icon name="chevron-down" size=13 />
                                        </span>
                                    </button>
                                    <Show when=move || branch_open.get() fallback=|| ()>
                                        <div class="mt-0.5 mb-1 flex max-h-48 flex-col gap-0.5 overflow-y-auto rounded-seed bg-longan-950/60 p-1 inset-ring inset-ring-white/5">
                                            <For
                                                each=move || branches.get()
                                                key=|b| b.clone()
                                                children=move |b| {
                                                    let b_sel = b.clone();
                                                    let b_pick = b.clone();
                                                    let selected = Signal::derive(move || {
                                                        if !started.get() && run_choice.get() == WorkspaceChoice::NewWorktree {
                                                            let base = base_branch.get();
                                                            if !base.is_empty() {
                                                                return base == b_sel;
                                                            }
                                                        }
                                                        current.get().as_deref() == Some(b_sel.as_str())
                                                    });
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class=move || {
                                                                let base = "flex w-full items-center gap-2 rounded-seed px-2 py-1.5 text-left text-label-sm transition-colors cursor-pointer";
                                                                if selected.get() {
                                                                    format!("{base} bg-longan-800/70 text-rambutan-100")
                                                                } else {
                                                                    format!("{base} text-rambutan-300 hover:bg-longan-800/50 hover:text-rambutan-100")
                                                                }
                                                            }
                                                            on:click=move |_| pick_branch(b_pick.clone())
                                                        >
                                                            <Icon name="git-branch" size=12 class="shrink-0 text-rambutan-500" />
                                                            <span class="min-w-0 flex-1 truncate">{b.clone()}</span>
                                                            {move || selected.get().then(|| view! {
                                                                <Icon name="check" size=13 class="shrink-0 text-persimmon-400" />
                                                            })}
                                                        </button>
                                                    }
                                                }
                                            />
                                        </div>
                                    </Show>
                                </div>
                            }
                        })}

                        <button
                            type="button"
                            class=row_class
                            title="Diff (⌘D)"
                            on:click=move |_| {
                                close_all();
                                panel.update(|p| p.toggle_surface(PanelSurface::Diff));
                            }
                        >
                            <Icon name="file-diff" size=14 class="shrink-0 text-rambutan-400" />
                            <span class="min-w-0 flex-1 truncate">"Changes"</span>
                            {move || {
                                let count = dirty_count.get();
                                if count > 0 {
                                    let unit = if count == 1 { "file" } else { "files" };
                                    view! {
                                        <span class="rounded-seed bg-durian-400/15 px-1.5 py-0.5 text-[11px] tabular-nums text-durian-300">
                                            {count}" "{unit}
                                        </span>
                                    }.into_any()
                                } else {
                                    view! {
                                        <span class="text-[11px] text-rambutan-500">"Clean"</span>
                                    }.into_any()
                                }
                            }}
                        </button>

                        <button
                            type="button"
                            class=row_class
                            title="Tasks (⌘⇧T)"
                            on:click=move |_| {
                                close_all();
                                panel.update(|p| p.toggle_surface(PanelSurface::Tasks));
                            }
                        >
                            <Icon name="activity" size=14 class="shrink-0 text-rambutan-400" />
                            <span class="min-w-0 flex-1 truncate">"Tasks"</span>
                            {move || (running.get() > 0).then(|| view! {
                                <span class="rounded-seed bg-pandan-400/20 px-1.5 py-0.5 text-[11px] tabular-nums text-pandan-300">
                                    {running.get()}
                                </span>
                            })}
                        </button>
                    </div>
                </div>
            </Show>
        </div>
    }
}
