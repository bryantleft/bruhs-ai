use leptos::prelude::*;
use std::collections::{HashMap, HashSet};
use wasm_bindgen::JsCast;

use crate::state::{ActiveProject, RecentProjectsSignal, Thread};
use crate::ui::Icon;
use bruhs_models::logic::menu::menu_step;

const STORAGE_KEY: &str = "bruhs:sidebar.project-filter";
const LIST_ID: &str = "sidebar-project-filter-options";

#[derive(Clone, PartialEq, Eq)]
enum Row {
    Add,
    All,
    Project { path: String, name: String },
}

impl Row {
    fn label(&self) -> &str {
        match self {
            Self::Add => "Add project",
            Self::All => "All projects",
            Self::Project { name, .. } => name,
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            Self::Add => "folder-plus",
            Self::All | Self::Project { .. } => "folder",
        }
    }
}

/// Rows and filter badges share one icon request per project, including misses.
#[derive(Clone, Copy)]
pub(super) struct ProjectIcons(StoredValue<HashMap<String, ArcRwSignal<Option<String>>>>);

impl ProjectIcons {
    pub fn new(projects: Memo<Vec<ActiveProject>>) -> Self {
        let icons = Self(StoredValue::new(HashMap::new()));
        Effect::new(move |_| {
            projects.with(|list| {
                let paths = list
                    .iter()
                    .map(|project| project.path.as_str())
                    .collect::<HashSet<_>>();
                icons
                    .0
                    .update_value(|icons| icons.retain(|path, _| paths.contains(path.as_str())));
            });
        });
        icons
    }

    fn image(self, path: &str) -> Option<ArcRwSignal<Option<String>>> {
        if path.is_empty() {
            return None;
        }
        self.0.try_update_value(|cache| {
            cache
                .entry(path.to_owned())
                .or_insert_with_key(|path| {
                    let icon = ArcRwSignal::new(None);
                    let result = icon.clone();
                    let path = path.clone();
                    leptos::task::spawn_local(async move {
                        if let Ok(Some(src)) = crate::api::project_icon(path).await {
                            result.set(Some(src));
                        }
                    });
                    icon
                })
                .clone()
        })
    }

    pub fn mark(self, path: &str, name: &str) -> impl IntoView + use<> {
        let initials = bruhs_models::logic::text::project_initials(path, name);
        let image = self.image(path);
        view! {
            <span aria-hidden="true" class="relative inline-flex size-4 shrink-0 items-center justify-center overflow-hidden rounded-grape bg-longan-700 text-[9px] font-semibold text-rambutan-100">
                {move || image.as_ref().and_then(|image| image.get()).map_or_else(
                    || initials.clone().into_any(),
                    |src| {
                        let image = image.clone();
                        view! { <img alt="" class="size-full object-contain" src=src on:error=move |_| {
                            if let Some(image) = &image { image.set(None); }
                        } /> }.into_any()
                    }
                )}
            </span>
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub(super) fn saved_scope() -> Vec<String> {
    storage()
        .and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub(super) fn catalog(threads: ReadSignal<Vec<Thread>>) -> Memo<Vec<ActiveProject>> {
    let RecentProjectsSignal(recents) = expect_context::<RecentProjectsSignal>();
    Memo::new(move |_| {
        let mut projects = recents.get();
        let mut paths: HashSet<_> = projects
            .iter()
            .map(|project| project.path.clone())
            .collect();
        threads.with(|threads| {
            for thread in threads {
                if let Some(path) = thread.settings_folder() {
                    if paths.insert(path.to_owned()) {
                        let name = if thread.project_name.is_empty() {
                            path.rsplit(['/', '\\'])
                                .find(|part| !part.is_empty())
                                .unwrap_or(path)
                                .to_owned()
                        } else {
                            thread.project_name.clone()
                        };
                        projects.push(ActiveProject {
                            path: path.to_owned(),
                            name,
                        });
                    }
                }
            }
        });
        projects
    })
}

#[component]
pub(super) fn ProjectFilter(
    projects: Memo<Vec<ActiveProject>>,
    icons: ProjectIcons,
    scoped: Memo<Vec<ActiveProject>>,
    scope: RwSignal<Vec<String>>,
    on_add: Callback<()>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let highlighted = RwSignal::new(Some(0));
    let trigger = NodeRef::<leptos::html::Button>::new();
    let search = NodeRef::<leptos::html::Input>::new();
    let panel = NodeRef::<leptos::html::Div>::new();
    let rows = Memo::new(move |_| {
        let q = query.with(|q| q.trim().to_lowercase());
        [Row::Add, Row::All]
            .into_iter()
            .chain(projects.get().into_iter().map(|p| Row::Project {
                path: p.path,
                name: p.name,
            }))
            .filter(|row| {
                q.is_empty()
                    || matches!(row, Row::Project { name, .. } if name.to_lowercase().contains(&q))
            })
            .collect::<Vec<_>>()
    });
    let trigger_label = move || {
        scoped.with(|projects| {
            let names = projects
                .iter()
                .map(|project| project.name.as_str())
                .collect::<Vec<_>>();
            if names.is_empty() {
                "Filter threads by project".to_owned()
            } else {
                format!("Filter threads by project: {}", names.join(", "))
            }
        })
    };
    let close = move |restore_focus| {
        open.set(false);
        if restore_focus {
            if let Some(button) = trigger.get_untracked() {
                let _ = button.focus();
            }
        }
    };
    let choose = move |row: Row, extend: bool| {
        let next_is_all = matches!(row, Row::All);
        let next = match row {
            Row::Add => {
                close(false);
                on_add.run(());
                return;
            }
            Row::All => Vec::new(),
            Row::Project { path, .. } if extend => {
                let mut selected: Vec<_> = scoped
                    .get_untracked()
                    .into_iter()
                    .map(|project| project.path)
                    .collect();
                if selected.contains(&path) {
                    selected.retain(|key| key != &path);
                } else {
                    selected.push(path);
                }
                selected
            }
            Row::Project { path, .. } => vec![path],
        };
        if let Some(storage) = storage() {
            if let Ok(json) = serde_json::to_string(&next) {
                let _ = storage.set_item(STORAGE_KEY, &json);
            }
        }
        scope.set(next);
        if !extend || next_is_all {
            close(true);
        }
    };
    Effect::new(move |_| {
        if open.get() {
            if let Some(input) = search.get() {
                let _ = input.focus();
            }
        }
    });

    view! {
        <div class="shrink-0"
            on:focusout=move |event: web_sys::FocusEvent| {
                if !open.get_untracked() { return; }
                if let Some(target) = event.related_target().and_then(|target| target.dyn_into::<web_sys::Node>().ok()) {
                    if panel.get_untracked().is_some_and(|panel| panel.contains(Some(&target)))
                        || trigger.get_untracked().is_some_and(|button| button.contains(Some(&target)))
                    { return; }
                }
                close(false);
            }
        >
            <button type="button" node_ref=trigger
                aria-label=trigger_label title=trigger_label aria-expanded=move || open.get().to_string()
                aria-haspopup="listbox"
                class="bruhs-control inline-flex size-control items-center justify-center rounded-grape text-rambutan-400 hover:bg-longan-800/50 aria-pressed:bg-blueberry-500/20 aria-pressed:text-rambutan-100"
                aria-pressed=move || (!scoped.with(Vec::is_empty)).to_string()
                on:click=move |_| {
                    if open.get_untracked() { close(true); }
                    else {
                        query.set(String::new());
                        highlighted.set(Some(0));
                        open.set(true);
                    }
                }
            >
                {move || {
                    let selected = scoped.get();
                    if selected.is_empty() {
                        view! { <Icon name="folder" size=16 /> }.into_any()
                    } else {
                        view! {
                            <span class="flex -space-x-1">
                                {selected.iter().take(2).map(|project| icons.mark(&project.path, &project.name)).collect_view()}
                            </span>
                        }.into_any()
                    }
                }}
            </button>
            <Show when=move || open.get()>
                <div node_ref=panel class="absolute left-2 top-full z-40 flex w-[min(16.5rem,calc(100vw-1rem))] flex-col rounded-grape border border-longan-700 bg-longan-900 p-1.5 text-rambutan-100">
                    <label class="flex shrink-0 items-center gap-2 border-b border-longan-700 px-2">
                        <Icon name="search" size=16 class="text-rambutan-500" />
                        <input node_ref=search role="combobox" aria-label="Search projects" aria-expanded="true"
                            aria-controls=LIST_ID aria-autocomplete="list"
                            aria-activedescendant=move || highlighted.get().filter(|&index| index < rows.with(Vec::len)).map(|index| format!("sidebar-project-filter-row-{index}"))
                            placeholder="Search projects…"
                            class="h-9 min-w-0 flex-1 bg-transparent text-body-sm outline-none placeholder:text-rambutan-500"
                            prop:value=move || query.get()
                            on:input=move |event| {
                                query.set(event_target_value(&event));
                                highlighted.set(Some(0));
                                if let Some(list) = document().get_element_by_id(LIST_ID) {
                                    list.set_scroll_top(0);
                                }
                            }
                            on:keydown=move |event: web_sys::KeyboardEvent| {
                                if event.is_composing() || event.ctrl_key() || event.meta_key() || event.alt_key() { return; }
                                let key = event.key();
                                match key.as_str() {
                                    "Escape" => close(true),
                                    "Enter" => {
                                        if let Some(row) = rows.with_untracked(|rows| highlighted.get_untracked().and_then(|index| rows.get(index)).cloned()) {
                                            choose(row, event.shift_key());
                                        }
                                    }
                                    "ArrowUp" | "ArrowDown" | "Home" | "End" => {
                                        let next = menu_step(highlighted.get_untracked(), rows.with_untracked(Vec::len), &key);
                                        highlighted.set(next);
                                        if let Some(row) = next.and_then(|index| document().get_element_by_id(&format!("sidebar-project-filter-row-{index}"))) {
                                            row.scroll_into_view_with_bool(false);
                                        }
                                    }
                                    _ => return,
                                }
                                event.prevent_default();
                                event.stop_propagation();
                            }
                        />
                    </label>
                    <div id=LIST_ID role="listbox" aria-label="Projects" aria-multiselectable="true"
                        class="mt-1 max-h-[min(17.5rem,55dvh)] overflow-y-auto">
                        {move || {
                            let selected = scoped.get();
                            let rows = rows.get();
                            if rows.is_empty() {
                                return view! { <p role="status" class="px-2 py-2 text-body-sm text-rambutan-400">"No matching projects"</p> }.into_any();
                            }
                            rows.into_iter().enumerate().map(|(index, row)| {
                                let is_selected = match &row {
                                    Row::Add => false,
                                    Row::All => selected.is_empty(),
                                    Row::Project { path, .. } => selected.iter().any(|project| &project.path == path),
                                };
                                let label = row.label().to_owned();
                                let mark = match &row {
                                    Row::Project { name, path } => icons.mark(path, name).into_any(),
                                    _ => view! { <Icon name=row.icon() size=16 class="shrink-0 text-rambutan-400" /> }.into_any(),
                                };
                                view! {
                                    <button type="button" tabindex="-1" role="option" aria-selected=is_selected.to_string()
                                        id=format!("sidebar-project-filter-row-{index}")
                                        class="flex min-h-control w-full items-center gap-2 rounded-grape px-2 text-left text-body-sm hover:bg-longan-800"
                                        class:bg-longan-800=move || highlighted.get() == Some(index)
                                        on:mousemove=move |_| { if highlighted.get_untracked() != Some(index) { highlighted.set(Some(index)); } }
                                        on:mousedown=move |event| event.prevent_default()
                                        on:click=move |event| choose(row.clone(), event.shift_key())
                                    >
                                        {mark}
                                        <span class="min-w-0 flex-1 truncate">{label}</span>
                                        {is_selected.then(|| view! { <Icon name="check" size=16 class="shrink-0 text-blueberry-400" /> })}
                                    </button>
                                }
                            }).collect_view().into_any()
                        }}
                    </div>
                </div>
            </Show>
        </div>
    }
}
