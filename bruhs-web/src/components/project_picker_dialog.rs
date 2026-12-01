//! Choose the current thread’s optional project folder, or a terminal folder.

use bruhs_models::logic::project_picker::{self as path_picker, Completion};
use leptos::prelude::*;
use leptos::task::spawn_local;
use web_sys::KeyboardEvent;

use crate::api::{create_project_folder, list_dir, DirEntry};
use crate::components::terminal_panel::open_terminal_session;
use crate::state::{
    ActiveProject, ActiveProjectSignal, ActiveTerminalId, ActiveView, AppView, ProjectPickerMode,
    ProjectPickerModeSignal, ProjectPickerOpen, RecentProjectsSignal, SetActiveProjectSignal,
    SetProjectPickerOpen, SetRecentProjectsSignal, TerminalOpen, TerminalSessions,
};
use crate::ui::{Dialog, Icon, Kbd};

const MAX_RECENT: usize = 5;

/// Add a project to the recent-projects list, de-duplicating by path and
/// capping at `MAX_RECENT`. Most recent is at the front.
fn push_recent(list: Vec<ActiveProject>, project: &ActiveProject) -> Vec<ActiveProject> {
    let mut next: Vec<ActiveProject> = std::iter::once(project.clone())
        .chain(list.into_iter().filter(|p| p.path != project.path))
        .collect();
    next.truncate(MAX_RECENT);
    next
}

/// Apply the same project change from the picker or the empty-chat heading.
pub(super) fn thread_project_action(
) -> impl Fn(Option<String>, Option<ActiveProject>) -> Result<(), &'static str> + Copy {
    let catalog = expect_context::<crate::thread_catalog::ThreadCatalog>();
    let ActiveView(active_view) = expect_context::<ActiveView>();
    let crate::state::SetActiveView(set_view) = expect_context();
    let crate::state::SetActiveThreadId(set_active) = expect_context();
    let crate::state::SetMessagesSignal(set_messages) = expect_context();
    let crate::state::RunChoiceSignal(choice) = expect_context();
    let crate::state::BaseBranchSignal(base) = expect_context();
    let crate::state::PreviousWorktreeSignal(previous) = expect_context();
    let set_threads = expect_context::<crate::state::SetThreadsSignal>().0;
    let active = expect_context::<crate::state::ActiveThreadId>().0;
    let messages = expect_context::<crate::state::MessagesSignal>().0;
    let tasks = expect_context::<crate::state::BackgroundTasksSignal>().0;
    let turns = expect_context::<crate::state::Turns>();
    let history = expect_context::<crate::thread_history::ThreadHistory>();
    move |target: Option<String>, project: Option<ActiveProject>| {
        let name = project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
        let path = project.as_ref().map(|p| p.path.clone());
        let mut project_changed = target.is_none();
        if let Some(id) = target {
            if active.get_untracked().as_deref() != Some(id.as_str()) {
                return Err("The active thread changed. Close the picker and try again.");
            }
            if turns.is_busy_untracked(&id)
                || tasks.with_untracked(|tasks| {
                    tasks.iter().any(|task| {
                        task.thread_id.as_str() == id
                            && task.status == bruhs_models::api::TaskStatus::Running
                    })
                })
            {
                return Err("Wait for this thread to finish before changing its project.");
            }
            if history.blocked(&id) {
                return Err("Load the saved conversation before changing its project.");
            }
            let mut changed = false;
            set_threads.update(|rows| {
                if let Some(thread) = rows.iter_mut().find(|thread| thread.id == id) {
                    let original = thread.clone();
                    let context = messages.with_untracked(|messages| {
                        bruhs_models::logic::portable::thread_context(
                            &thread.title,
                            &crate::components::import_thread_dialog::portable_messages(messages),
                        )
                    });
                    thread.set_project(name, path, context);
                    if *thread != original {
                        project_changed = true;
                        catalog.persist(Some(original), thread.clone());
                    }
                    changed = true;
                }
            });
            if !changed {
                return Err(
                    "This thread is no longer available. Close the picker and choose a thread.",
                );
            }
        } else {
            crate::state::create_thread(catalog, set_threads, set_active, set_messages, name, path);
        }
        if project_changed {
            choice.set(bruhs_models::logic::run_place::WorkspaceChoice::Checkout);
            base.set(String::new());
            previous.set(None);
        }
        if active_view.get_untracked() != AppView::Chat {
            set_view.set(AppView::Chat);
        }
        Ok(())
    }
}

#[component]
pub fn ProjectPickerDialog() -> impl IntoView {
    let ProjectPickerOpen(open) = expect_context::<ProjectPickerOpen>();
    let SetProjectPickerOpen(set_open) = expect_context::<SetProjectPickerOpen>();
    let SetActiveProjectSignal(set_active_project) = expect_context::<SetActiveProjectSignal>();
    let RecentProjectsSignal(recent_projects) = expect_context::<RecentProjectsSignal>();
    let SetRecentProjectsSignal(set_recent_projects) = expect_context::<SetRecentProjectsSignal>();
    let ProjectPickerModeSignal(picker_mode) = expect_context::<ProjectPickerModeSignal>();
    let links = expect_context::<crate::prompt_links::PromptLinks>();
    let cloning_mode = move || picker_mode.get() == ProjectPickerMode::PromptClone;
    let cloning = move || cloning_mode() && links.operation_running();
    let TerminalSessions(terminal_sessions) = expect_context::<TerminalSessions>();
    let ActiveTerminalId(active_terminal_id) = expect_context::<ActiveTerminalId>();
    let TerminalOpen(terminal_open) = expect_context::<TerminalOpen>();
    let ActiveView(active_view) = expect_context::<ActiveView>();
    let active = expect_context::<crate::state::ActiveThreadId>().0;
    let apply_project = thread_project_action();
    let target = StoredValue::new(None::<String>);

    let ActiveProjectSignal(active_project) = expect_context::<ActiveProjectSignal>();
    let path = RwSignal::new("~/".to_owned());
    let home = RwSignal::new(String::new());
    let requested_directory = RwSignal::new(None::<String>);
    let parent = RwSignal::new(None::<String>);
    let dirs = RwSignal::new(Vec::<DirEntry>::new());
    let error = RwSignal::new(None::<String>);
    let loading = RwSignal::new(false);
    let submitting = RwSignal::new(false);
    let sources = RwSignal::new(false);
    let highlight = RwSignal::new(None::<usize>);
    let generation = RwSignal::new(0_u64);
    let field = NodeRef::<leptos::html::Input>::new();
    let host_windows = move || home.with_untracked(|path| is_windows_path(path));
    let mac_shortcuts = super::shell::host_mod_is_command();

    let load_dir = move |directory: Option<String>| {
        let request = generation.get_untracked().wrapping_add(1);
        generation.set(request);
        requested_directory.set(directory.clone());
        loading.set(true);
        error.set(None);
        spawn_local(async move {
            let listing = list_dir(directory.as_deref()).await;
            if generation.get_untracked() != request {
                return;
            }
            match listing {
                Ok(listing) => {
                    if directory.is_none() {
                        home.set(listing.current.clone());
                        requested_directory.set(Some(listing.current.clone()));
                    }
                    parent.set(
                        listing
                            .parent
                            .filter(|_| listing.current != home.get_untracked()),
                    );
                    dirs.set(listing.dirs);
                }
                Err(err) => {
                    parent.set(None);
                    dirs.set(Vec::new());
                    error.set(Some(format!("Could not list directory: {err}")));
                }
            }
            loading.set(false);
        });
    };

    Effect::new(move |_| {
        if open.get() {
            target.set_value(match picker_mode.get_untracked() {
                ProjectPickerMode::NewThread => None,
                _ => active.get_untracked(),
            });
            path.set("~/".to_owned());
            sources.set(false);
            submitting.set(false);
            highlight.set(None);
            load_dir(None);
        } else {
            generation.update(|generation| *generation = generation.wrapping_add(1));
            picker_mode.set(ProjectPickerMode::Thread);
        }
    });
    Effect::new(move |_| {
        if open.get() && cloning_mode() && links.clone_repository_label().is_none() {
            set_open.set(false);
            picker_mode.set(ProjectPickerMode::Thread);
        }
    });
    Effect::new(move |_| {
        if let Some(field) = field.get() {
            let _ = field.focus();
        }
    });

    let close = move || {
        if !untrack(cloning) {
            generation.update(|generation| *generation = generation.wrapping_add(1));
            set_open.set(false);
            picker_mode.set(ProjectPickerMode::Thread);
        }
    };

    let apply_thread_project = move |project| match apply_project(target.get_value(), project) {
        Ok(()) => true,
        Err(message) => {
            error.set(Some(message.into()));
            false
        }
    };

    let select_project = move |project: ActiveProject| {
        if picker_mode.get_untracked() == ProjectPickerMode::PromptClone {
            links.clone_here(
                project.path,
                Callback::new(move |cloned: ActiveProject| {
                    set_recent_projects.set(push_recent(recent_projects.get_untracked(), &cloned));
                    set_open.set(false);
                    picker_mode.set(ProjectPickerMode::Thread);
                }),
            );
            return;
        }
        if picker_mode.get_untracked() == ProjectPickerMode::NewTerminal {
            open_terminal_session(
                terminal_sessions,
                active_terminal_id,
                Some(project.path.clone()),
                Some(project.name.clone()),
            );
            if active_view.get_untracked() != AppView::Terminal {
                terminal_open.set(true);
            }
        } else if !apply_thread_project(Some(project.clone())) {
            return;
        }
        set_recent_projects.set(push_recent(recent_projects.get_untracked(), &project));
        set_active_project.set(Some(project));
        close();
    };

    let resolve_path = move |input: &str| {
        resolve_folder_input(
            input,
            &home.get_untracked(),
            active_project
                .get_untracked()
                .as_ref()
                .map(|project| project.path.as_str()),
        )
    };

    let update_path = move |value: String| {
        let (directory, _) = path_picker::split_path(&value, host_windows());
        match resolve_path(directory) {
            Ok(directory) => {
                if requested_directory.get_untracked().as_deref() != Some(directory.as_str())
                    || error.with_untracked(Option::is_some)
                {
                    load_dir(Some(directory));
                }
            }
            Err(message) => {
                if !home.with_untracked(String::is_empty) {
                    generation.update(|generation| *generation = generation.wrapping_add(1));
                    loading.set(false);
                    error.set(Some(message.into()));
                }
            }
        }
        path.set(value);
        highlight.set(None);
        if let Some(list) = document().get_element_by_id("project-directory-list") {
            list.set_scroll_top(0);
        }
    };

    let browse = move |folder: &str| {
        let home = home.get_untracked();
        let typed = path.get_untracked();
        let home_prefix = path_picker::directory_input(&home, host_windows());
        let folder = if typed.starts_with('~') && folder == home {
            "~".to_owned()
        } else if typed.starts_with('~') {
            folder
                .strip_prefix(&home_prefix)
                .map_or_else(|| folder.to_owned(), |relative| format!("~/{relative}"))
        } else {
            folder.to_owned()
        };
        update_path(path_picker::directory_input(&folder, host_windows()));
        if let Some(field) = field.get_untracked() {
            let _ = field.focus();
        }
    };

    let creates_folder = move || {
        matches!(
            picker_mode.get(),
            ProjectPickerMode::Thread | ProjectPickerMode::NewThread
        ) && !loading.get()
            && !home.with(String::is_empty)
            && !error.with(Option::is_some)
            && path.with(|path| {
                dirs.with(|dirs| {
                    path_picker::needs_folder(
                        path,
                        host_windows(),
                        dirs.iter().map(|folder| folder.name.as_str()),
                    )
                })
            })
    };

    let submit = move || {
        let input = path.get_untracked();
        if input.trim().is_empty() || submitting.get_untracked() || untrack(cloning) {
            return;
        }
        let directory = match resolve_path(&input) {
            Ok(directory) => directory,
            Err(message) => {
                error.set(Some(message.into()));
                return;
            }
        };
        let create = untrack(creates_folder);
        let request = generation.get_untracked().wrapping_add(1);
        generation.set(request);
        error.set(None);
        submitting.set(true);
        spawn_local(async move {
            let selected = if create {
                create_project_folder(&directory).await
            } else {
                list_dir(Some(&directory)).await.map(|listing| DirEntry {
                    path: listing.current,
                    name: listing.name,
                })
            };
            if generation.get_untracked() != request || !open.get_untracked() {
                return;
            }
            submitting.set(false);
            loading.set(false);
            match selected {
                Ok(folder) => select_project(ActiveProject {
                    path: folder.path,
                    name: folder.name,
                }),
                Err(err) => error.set(Some(format!("Could not open folder: {err}"))),
            }
        });
    };

    let rows = Signal::derive(move || {
        let mut rows = Vec::new();
        if loading.get() || error.with(Option::is_some) {
            return rows;
        }
        if let Some(path) = parent.get() {
            rows.push(DirEntry {
                name: "..".into(),
                path,
            });
        }
        let input = path.get();
        let (_, prefix) = path_picker::split_path(&input, host_windows());
        rows.extend(
            dirs.get()
                .into_iter()
                .filter(|entry| path_picker::matches_folder(&entry.name, prefix)),
        );
        rows
    });

    let on_path_key = move |event: KeyboardEvent| {
        if event.is_composing()
            || event.key_code() == 229
            || submitting.get_untracked()
            || untrack(cloning)
        {
            return;
        }
        let key = event.key();
        let plain =
            !event.alt_key() && !event.ctrl_key() && !event.meta_key() && !event.shift_key();
        let direct = !event.alt_key()
            && !event.shift_key()
            && if mac_shortcuts {
                event.meta_key() && !event.ctrl_key()
            } else {
                event.ctrl_key() && !event.meta_key()
            };
        if !plain && !(key == "Enter" && direct) {
            return;
        }
        let entries = rows.get_untracked();
        let selected = highlight
            .get_untracked()
            .and_then(|index| entries.get(index));
        match key.as_str() {
            "ArrowUp" | "ArrowDown" => {
                if !entries.is_empty() {
                    let index = match (key.as_str(), highlight.get_untracked()) {
                        ("ArrowUp", Some(0) | None) => entries.len() - 1,
                        ("ArrowUp", Some(index)) => index - 1,
                        (_, Some(index)) => (index + 1) % entries.len(),
                        (_, None) => 0,
                    };
                    highlight.set(Some(index));
                    let options = web_sys::ScrollIntoViewOptions::new();
                    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    if let Some(element) =
                        document().get_element_by_id(&format!("project-folder-{index}"))
                    {
                        element.scroll_into_view_with_scroll_into_view_options(&options);
                    }
                }
            }
            "Enter" => {
                if let Some(entry) = selected.filter(|_| !direct) {
                    browse(&entry.path);
                } else {
                    submit();
                }
            }
            "Tab" => {
                if let Some(entry) = selected {
                    browse(&entry.path);
                } else {
                    let input = path.get_untracked();
                    let (directory, prefix) = path_picker::split_path(&input, host_windows());
                    match path_picker::complete(
                        prefix,
                        entries
                            .iter()
                            .filter(|entry| entry.name != "..")
                            .map(|entry| entry.name.as_str()),
                    ) {
                        Some(Completion::Folder(name)) => {
                            update_path(path_picker::directory_input(
                                &format!("{directory}{name}"),
                                host_windows(),
                            ))
                        }
                        Some(Completion::Prefix(name)) => update_path(format!("{directory}{name}")),
                        None if loading.get_untracked() => {}
                        None => return,
                    }
                }
            }
            "Backspace"
                if path.with_untracked(String::is_empty)
                    && matches!(
                        picker_mode.get_untracked(),
                        ProjectPickerMode::Thread | ProjectPickerMode::NewThread
                    ) =>
            {
                sources.set(true)
            }
            _ => return,
        }
        event.prevent_default();
        event.stop_propagation();
    };

    let row_class = "flex min-h-8 w-full items-center gap-2 rounded-grape px-2 text-left text-label-sm text-rambutan-300 hover:bg-longan-700 hover:text-rambutan-100 focus-visible:outline focus-visible:outline-persimmon-400";
    let thread_mode = move || {
        matches!(
            picker_mode.get(),
            ProjectPickerMode::Thread | ProjectPickerMode::NewThread
        )
    };
    view! {
        <Dialog open=open on_close=Callback::new(move |_: ()| close()) max_width="max-w-xl" label="Choose project folder">
            <div class="flex max-h-[min(420px,calc(100dvh-4rem))] min-h-0 flex-col">
                <Show when=move || sources.get() fallback=move || view! {
                    <div class="flex shrink-0 items-center gap-2 border-b border-longan-700 px-3 py-2">
                        <Show when=thread_mode fallback=|| view! { <Icon name="folder" size=16 class="text-rambutan-400" /> }>
                            <button type="button" aria-label="Back to project sources"
                                class="inline-flex size-7 shrink-0 items-center justify-center rounded-grape text-rambutan-400 hover:bg-longan-700"
                                on:click=move |_| sources.set(true)>
                                <Icon name="chevron-left" size=16 />
                            </button>
                        </Show>
                        <input node_ref=field data-autofocus="" type="text" role="combobox" aria-label="Project folder path"
                            aria-autocomplete="list" aria-controls="project-directory-list" aria-expanded="true"
                            aria-activedescendant=move || highlight.get().map(|index| format!("project-folder-{index}"))
                            class="min-w-0 flex-1 bg-transparent text-code-sm text-rambutan-100 outline-none placeholder:text-rambutan-500"
                            spellcheck="false" autocomplete="off" placeholder="Enter a project folder path"
                            prop:value=move || path.get()
                            disabled=move || submitting.get() || cloning() || (loading.get() && home.with(String::is_empty))
                            on:input=move |event| update_path(event_target_value(&event))
                            on:keydown=on_path_key
                        />
                        <button type="button"
                            class="inline-flex min-h-7 shrink-0 items-center gap-1.5 rounded-grape px-2 text-label-sm text-rambutan-100 inset-ring inset-ring-white/15 hover:bg-longan-700 disabled:opacity-50"
                            disabled=move || path.with(|value| value.trim().is_empty()) || submitting.get() || cloning()
                            on:click=move |_| submit()>
                            {move || if cloning() {
                                "Cloning…"
                            } else if cloning_mode() {
                                "Clone"
                            } else if picker_mode.get() == ProjectPickerMode::NewTerminal {
                                "Open"
                            } else if creates_folder() {
                                "Create & Add"
                            } else {
                                "Add"
                            }}
                            <Kbd>{move || match highlight.get() {
                                Some(_) if mac_shortcuts => "⌘ Enter",
                                Some(_) => "Ctrl Enter",
                                None => "Enter",
                            }}</Kbd>
                        </button>
                    </div>
                    <Show when=cloning_mode>
                        <div class="shrink-0 border-b border-longan-700 px-3 py-2 text-label-sm text-rambutan-400">
                            {move || links.clone_repository_label().map(|repository| format!("Clone {repository}"))}
                            {move || links.clone_error().map(|message| view! { <p role="alert" class="text-lychee-400">{message}</p> })}
                        </div>
                    </Show>
                    <div id="project-directory-list" role="listbox" aria-label="Directories" class="min-h-0 overflow-y-auto px-2 py-1">
                        {move || if let Some(message) = error.get() {
                            view! { <p role="alert" class="px-2 py-4 text-label-sm text-lychee-400">{message}</p> }.into_any()
                        } else if loading.get() {
                            view! { <p role="status" class="px-2 py-4 text-label-sm text-rambutan-500">"Loading folders…"</p> }.into_any()
                        } else {
                            let entries = rows.get();
                            if entries.is_empty() {
                                return view! {
                                    <p class="px-2 py-4 text-label-sm text-rambutan-500">
                                        {if creates_folder() { "Enter creates this folder and adds it as a project." } else { "No matching folders" }}
                                    </p>
                                }.into_any();
                            }
                            let folders = entries.into_iter().enumerate().map(|(index, entry)| {
                                let upward = entry.name == "..";
                                let label = if upward { "Go to parent folder".to_owned() } else { format!("Open folder {}", entry.name) };
                                let dest = entry.path.clone();
                                view! {
                                    <button id=format!("project-folder-{index}") type="button" role="option"
                                        aria-selected=move || highlight.get() == Some(index)
                                        aria-label=label
                                        class=move || if highlight.get() == Some(index) { format!("{row_class} bg-longan-700") } else { row_class.to_owned() }
                                        disabled=move || submitting.get() || cloning()
                                        on:click=move |_| browse(&dest)>
                                        <Icon name=if upward { "arrow-up" } else { "folder" } size=14 class="shrink-0 text-rambutan-500" />
                                        <span class="truncate">{entry.name}</span>
                                    </button>
                                }
                            }).collect_view();
                            view! {
                                <div class="px-2 py-1 text-label text-rambutan-500">"Directories"</div>
                                {folders}
                            }.into_any()
                        }}
                    </div>
                }>
                    <div class="min-h-0 overflow-y-auto px-2 py-1">
                        <div class="px-2 py-1 text-label text-rambutan-500">"Sources"</div>
                        <button type="button" class=row_class on:click=move |_| sources.set(false)>
                            <Icon name="folder" size=14 />
                            "Local folder"
                        </button>
                        <button type="button" class=row_class on:click=move |_| {
                            if apply_thread_project(None) { close(); }
                        }>
                            <Icon name="message-square" size=14 />
                            "No project"
                        </button>
                        {move || error.get().map(|message| view! { <p role="alert" class="px-2 py-1 text-lychee-400">{message}</p> })}
                        {move || {
                            let recent = recent_projects.get();
                            if recent.is_empty() {
                                return ().into_any();
                            }
                            let recent = recent.into_iter().map(|project| {
                                let display = project.path.clone();
                                view! {
                                    <button type="button" class=row_class on:click=move |_| select_project(project.clone())>
                                        <Icon name="folder" size=14 class="shrink-0" />
                                        <span class="truncate">{display}</span>
                                    </button>
                                }
                            }).collect_view();
                            view! {
                                <div class="px-2 py-1 text-label text-rambutan-500">"Projects"</div>
                                {recent}
                            }.into_any()
                        }}
                    </div>
                </Show>
                <div class="flex shrink-0 flex-wrap items-center gap-2 border-t border-longan-700 px-3 py-1.5 text-label text-rambutan-500">
                    <Show when=move || !sources.get()>
                        <span class="inline-flex items-center gap-1"><Kbd>"↑"</Kbd><Kbd>"↓"</Kbd>"Navigate"</span>
                        <Show when=move || highlight.with(Option::is_some)>
                            <span class="inline-flex items-center gap-1"><Kbd>"Enter"</Kbd>"Select"</span>
                        </Show>
                        <Show when=thread_mode>
                            <span class="inline-flex items-center gap-1"><Kbd>"Backspace"</Kbd>"Back"</span>
                        </Show>
                    </Show>
                    <button type="button" aria-label="Cancel" class="inline-flex items-center gap-1 rounded-seed px-1 py-0.5 hover:text-rambutan-100"
                        disabled=cloning on:click=move |_| close()>
                        <Kbd>"Esc"</Kbd>"Close"
                    </button>
                </div>
            </div>
        </Dialog>
    }
}

fn is_windows_path(path: &str) -> bool {
    path.as_bytes().get(1) == Some(&b':') || path.starts_with(r"\\")
}

fn resolve_folder_input(
    input: &str,
    home: &str,
    project: Option<&str>,
) -> Result<String, &'static str> {
    let input = input.trim();
    let windows = is_windows_path(home) || is_windows_path(input);
    if input.starts_with('/') || is_windows_path(input) {
        return Ok(input.to_owned());
    }
    if (input.is_empty() || input == "~") && !home.is_empty() {
        return Ok(home.to_owned());
    }
    let (base, suffix) = if let Some(suffix) = input.strip_prefix("~/").or_else(|| {
        if windows {
            input.strip_prefix(r"~\")
        } else {
            None
        }
    }) {
        (home, suffix)
    } else if matches!(input, "." | "..")
        || input.starts_with("./")
        || input.starts_with("../")
        || (windows && (input.starts_with(r".\") || input.starts_with(r"..\")))
    {
        (project.ok_or("Relative paths require a project.")?, input)
    } else {
        (home, input)
    };
    if base.is_empty() {
        return Err("The starting folder is unavailable.");
    }
    if suffix.is_empty() {
        return Ok(base.to_owned());
    }
    Ok(format!(
        "{}{suffix}",
        path_picker::directory_input(base, windows)
    ))
}
