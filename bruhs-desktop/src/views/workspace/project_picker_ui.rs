//! The project picker: browsing directories off the UI thread, recents, and opening a project session.

use super::palette_ui::{
    palette_footer, palette_footer_hint, palette_navigation_hints, text_matches_query,
    NEW_PROJECT_LABEL,
};
use super::*;
use bruhs_models::logic::project_picker::{self as path_picker, Completion};
use bruhs_ui::kbd::kbd;
use bruhs_ui::press::on_press_view;
use bruhs_ui::zoom::px;

const PROJECT_PICKER_LABEL_FONT_FAMILY: &str = "Monaspace Argon";
const PROJECT_PICKER_ROW_RADIUS_PX: f32 = 8.0;
const PROJECT_PICKER_ICON_SIZE_PX: f32 = theme::ICON_XS_PX;
const PROJECT_PICKER_LABEL_TEXT_SIZE_PX: f32 = 12.0;
const PROJECT_PICKER_SECTION_TEXT_SIZE_PX: f32 = 12.0;
const PROJECT_PICKER_RECENT_ROW_GAP_PX: f32 = 8.0;
const PROJECT_PICKER_RECENT_ROW_X_PADDING_PX: f32 = 8.0;
const PROJECT_PICKER_RECENT_ROW_Y_PADDING_PX: f32 = 6.0;
const PROJECT_PICKER_RECENT_ROW_HOVER_BG_OPACITY: f32 = 0.50;
const PROJECT_PICKER_LIST_ERROR: &str = "Could not list directory";
const PROJECT_PICKER_SEARCH_LABEL: &str = "Search projects";
pub(super) const MAX_RECENT_PROJECTS: usize = 5;
const WINDOWS_PATHS: bool = cfg!(windows);

pub(super) struct ProjectPickerSearch {
    pub(super) hero_anchor: Option<Bounds<Pixels>>,
    input: Entity<InputState>,
    selected: usize,
    scroll: ScrollHandle,
}

impl ProjectPickerSearch {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<'_, Workspace>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(PROJECT_PICKER_SEARCH_LABEL));
        subscriptions.push(cx.subscribe(
            &input,
            |workspace: &mut Workspace, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    workspace.project_picker_search.reset_selection();
                }
                cx.notify();
            },
        ));
        Self {
            input,
            hero_anchor: None,
            selected: 0,
            scroll: ScrollHandle::new(),
        }
    }

    fn reset_selection(&mut self) {
        self.selected = 0;
        self.scroll.set_offset(Point::default());
    }
}

#[derive(Clone, Copy)]
enum ProjectPickerSource {
    Add,
    Current,
    Local,
    Clone,
    General,
    Scratch,
}

impl ProjectPickerSource {
    fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Add => (
                "desktop-hero-add-project",
                "Add project",
                assets::FOLDER_PLUS_ICON_PATH,
            ),
            Self::Current => (
                "desktop-thread-current-project",
                "Current project",
                assets::FOLDER_ICON_PATH,
            ),
            Self::Local => (
                "desktop-project-local",
                "Local folder",
                assets::FOLDER_ICON_PATH,
            ),
            Self::Clone => (
                "project-clone-show",
                "Clone repository…",
                assets::GIT_BRANCH_ICON_PATH,
            ),
            Self::General => (
                "desktop-project-none",
                "No project",
                assets::MESSAGE_SQUARE_ICON_PATH,
            ),
            Self::Scratch => (
                "new-scratch-chat",
                "New scratch chat",
                assets::SQUARE_PEN_ICON_PATH,
            ),
        }
    }

    fn render(self) -> Stateful<Div> {
        let (id, label, icon) = self.presentation();
        projectless_option(id, label, icon)
    }
}

enum ProjectPickerChoice {
    Source(ProjectPickerSource),
    Group {
        key: String,
        label: String,
        count: usize,
        expanded: bool,
    },
    Checkout(project_grouping::Member),
}

impl ProjectPickerChoice {
    fn section(&self) -> &'static str {
        match self {
            Self::Source(_) => "Sources",
            Self::Group { .. } | Self::Checkout(_) => "Projects",
        }
    }
}

pub(super) fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

pub(super) fn path_display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map_or_else(|| path_to_string(path), str::to_string)
}

pub(super) fn home_dir_path() -> Option<PathBuf> {
    std::env::home_dir()
}

pub(super) fn project_picker_start_path() -> PathBuf {
    home_dir_path().unwrap_or_else(|| {
        std::env::current_dir()
            .ok()
            .unwrap_or_else(|| PathBuf::from("."))
    })
}

pub(super) fn read_project_directory(
    path: Option<&str>,
) -> Result<DesktopDirectoryListing, String> {
    let target = path
        .filter(|path| !path.is_empty())
        .map_or_else(project_picker_start_path, PathBuf::from);
    let resolved = fs::canonicalize(&target).map_err(|_| "Cannot read directory".to_string())?;

    let home = home_dir_path().and_then(|path| fs::canonicalize(path).ok());
    if let Some(home) = &home {
        if !resolved.starts_with(home) {
            return Err("Path must be within your home directory".to_string());
        }
    }

    let mut dirs = fs::read_dir(&resolved)
        .map_err(|_| "Cannot read directory".to_string())?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                return None;
            }
            let is_dir = entry.file_type().is_ok_and(|file_type| file_type.is_dir());
            is_dir.then(|| DesktopProjectLocation {
                path: path_to_string(&entry.path()),
                name,
            })
        })
        .collect::<Vec<_>>();
    dirs.sort_by(|a, b| a.name.cmp(&b.name));

    let parent = match &home {
        Some(home) if resolved == *home => None,
        _ => resolved.parent().map(path_to_string),
    };

    Ok(DesktopDirectoryListing {
        current: path_to_string(&resolved),
        name: path_display_name(&resolved),
        parent,
        dirs,
    })
}

pub(super) fn canonical_project_location(
    path: &str,
    fallback_name: &str,
) -> Result<DesktopProjectLocation, String> {
    if path.is_empty() {
        return Err("Path is required".to_string());
    }

    let resolved = fs::canonicalize(path).map_err(|_| "Cannot read directory".to_string())?;
    let meta = fs::metadata(&resolved).map_err(|_| "Cannot read directory".to_string())?;
    if !meta.is_dir() {
        return Err("Path is not a directory".to_string());
    }

    let home = home_dir_path().and_then(|path| fs::canonicalize(path).ok());
    if let Some(home) = &home {
        if !resolved.starts_with(home) {
            return Err("Path must be within your home directory".to_string());
        }
    }

    let name = path_display_name(&resolved);
    Ok(DesktopProjectLocation {
        path: path_to_string(&resolved),
        name: if name.is_empty() {
            fallback_name.to_string()
        } else {
            name
        },
    })
}

pub(super) fn push_recent_project(
    recent_projects: &mut Vec<DesktopProjectLocation>,
    project: DesktopProjectLocation,
) {
    recent_projects.retain(|existing| existing.path != project.path);
    recent_projects.insert(0, project);
    recent_projects.truncate(MAX_RECENT_PROJECTS);
}

pub(super) fn project_picker_directory_error_like_web(_error: &str) -> String {
    PROJECT_PICKER_LIST_ERROR.to_string()
}

fn projectless_option(id: &'static str, label: &'static str, icon: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .mx(px(16.0))
        .my(px(4.0))
        .px(px(8.0))
        .h(px(32.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(8.0))
        .text_size(px(12.0))
        .text_color(theme::rambutan_300())
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|el| el.border_color(theme::persimmon_400()))
        .hover(|el| el.bg(theme::longan_800().opacity(0.5)))
        .cursor_pointer()
        .child(
            svg()
                .path(icon)
                .size(px(PROJECT_PICKER_ICON_SIZE_PX))
                .flex_shrink_0()
                .text_color(theme::rambutan_500()),
        )
        .child(label)
}

impl Workspace {
    /// List `path` (home when `None`) in the project picker. The directory
    /// is read off the UI thread; a newer request replaces an older one.
    pub(super) fn load_project_directory(
        &mut self,
        path: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.project_picker_request_path.clone_from(&path);
        self.project_picker_loading = true;
        let read = cx.background_spawn(async move { read_project_directory(path.as_deref()) });
        self.project_picker_task = Some(cx.spawn(async move |this, cx| {
            let listing = read.await;
            // The workspace may have closed meanwhile; nothing to show then.
            let _closed = this.update(cx, |this, cx| {
                this.apply_project_directory(listing);
                cx.notify();
            });
        }));
    }

    pub(super) fn apply_project_directory(
        &mut self,
        listing: Result<DesktopDirectoryListing, String>,
    ) {
        self.project_picker_loading = false;
        self.project_picker_start_warning = None;
        match listing {
            Ok(listing) => {
                self.project_picker_scroll.set_offset(Point::default());
                self.project_picker_current_path = listing.current;
                self.project_picker_current_name = listing.name;
                self.project_picker_parent_path = listing.parent;
                self.project_picker_dirs = listing.dirs;
                self.project_picker_error = None;
            }
            Err(error) => {
                self.project_picker_error = Some(project_picker_directory_error_like_web(&error));
                self.project_picker_parent_path = None;
                self.project_picker_dirs.clear();
            }
        }
    }

    pub(super) fn resolve_picker_path(
        &self,
        input: &str,
        cx: &App,
    ) -> Result<String, &'static str> {
        let input = input.trim();
        let home = project_picker_start_path();
        let path = Path::new(input);
        let resolved = if input.is_empty() || input == "~" {
            home
        } else if let Some(relative) = input.strip_prefix("~/").or_else(|| {
            if WINDOWS_PATHS {
                input.strip_prefix("~\\")
            } else {
                None
            }
        }) {
            home.join(relative)
        } else if path.is_absolute() {
            path.to_path_buf()
        } else if path.starts_with(".") || path.starts_with("..") {
            PathBuf::from(
                self.active_project_path(cx)
                    .ok_or("Relative paths require a project.")?,
            )
            .join(path)
        } else {
            home.join(path)
        };
        Ok(path_to_string(&resolved.components().collect::<PathBuf>()))
    }

    pub(super) fn project_picker_path_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.project_picker_highlight = None;
        self.project_picker_scroll.set_offset(Point::default());
        self.project_picker_start_warning = None;
        let value = self.project_picker_path_input.read(cx).value();
        let (directory, _) = path_picker::split_path(&value, WINDOWS_PATHS);
        match self.resolve_picker_path(directory, cx) {
            Ok(path) => {
                if self.project_picker_request_path.as_deref() != Some(path.as_str())
                    || self.project_picker_error.is_some()
                {
                    self.project_picker_error = None;
                    self.load_project_directory(Some(path), cx);
                }
            }
            Err(error) => {
                self.project_picker_task = None;
                self.project_picker_request_path = None;
                self.project_picker_loading = false;
                self.project_picker_error = Some(error.into());
            }
        }
        cx.notify();
    }

    fn set_picker_path(&self, path: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        self.project_picker_path_input.update(cx, |field, cx| {
            field.set_value(path, window, cx);
        });
    }

    pub(super) fn browse_project_folder(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let path = if self
            .project_picker_path_input
            .read(cx)
            .value()
            .starts_with('~')
        {
            Path::new(path)
                .strip_prefix(project_picker_start_path())
                .map_or_else(
                    |_| path.to_owned(),
                    |relative| {
                        if relative.as_os_str().is_empty() {
                            "~".to_owned()
                        } else {
                            format!("~/{}", relative.to_string_lossy())
                        }
                    },
                )
        } else {
            path.to_owned()
        };
        self.set_picker_path(
            path_picker::directory_input(&path, WINDOWS_PATHS),
            window,
            cx,
        );
        self.project_picker_path_changed(cx);
        self.project_picker_path_input
            .update(cx, |field, cx| field.focus(window, cx));
    }

    fn project_picker_results<'a>(
        &'a self,
        cx: &App,
    ) -> impl Iterator<Item = &'a DesktopProjectLocation> {
        let value = self.project_picker_path_input.read(cx).value();
        let (_, prefix) = path_picker::split_path(&value, WINDOWS_PATHS);
        let prefix = prefix.to_owned();
        self.project_picker_dirs
            .iter()
            .filter(move |folder| path_picker::matches_folder(&folder.name, &prefix))
    }

    fn browse_highlighted_project_folder(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some(index) = self.project_picker_highlight else {
            return false;
        };
        let path = match &self.project_picker_parent_path {
            Some(parent) if index == 0 => Some(parent.clone()),
            parent => self
                .project_picker_results(cx)
                .nth(index - usize::from(parent.is_some()))
                .map(|folder| folder.path.clone()),
        };
        if let Some(path) = path {
            self.browse_project_folder(&path, window, cx);
            return true;
        }
        false
    }

    fn submit_project_folder(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let value = self.project_picker_path_input.read(cx).value();
        if value.trim().is_empty() || self.clone_editor.open {
            return;
        }
        match self.resolve_picker_path(&value, cx) {
            Ok(path) => self.open_project_folder(
                path,
                String::new(),
                self.project_picker_creates_folder(cx),
                window,
                cx,
            ),
            Err(error) => {
                self.project_picker_error = Some(error.into());
                cx.notify();
            }
        }
    }

    fn project_picker_creates_folder(&self, cx: &App) -> bool {
        !self.project_picker_for_terminal()
            && !self.clone_editor.open
            && !self.project_picker_loading
            && self.project_picker_error.is_none()
            && !self.project_picker_current_path.is_empty()
            && path_picker::needs_folder(
                &self.project_picker_path_input.read(cx).value(),
                WINDOWS_PATHS,
                self.project_picker_dirs
                    .iter()
                    .map(|folder| folder.name.as_str()),
            )
    }

    pub(super) fn project_picker_keystroke(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.project_picker_show_sources {
            self.project_picker_search_keystroke(keystroke, window, cx);
            return;
        }
        if self.project_picker_selecting
            || !self
                .project_picker_path_input
                .focus_handle(cx)
                .is_focused(window)
        {
            return;
        }
        let key = keystroke.key.as_str();
        let modifiers = keystroke.modifiers;
        let plain = modifiers == Modifiers::default();
        let direct_submit = key == "enter"
            && !modifiers.alt
            && !modifiers.shift
            && if cfg!(target_os = "macos") {
                modifiers.platform && !modifiers.control
            } else {
                modifiers.control && !modifiers.platform
            };
        if !(plain && matches!(key, "up" | "down" | "enter" | "tab" | "backspace") || direct_submit)
            || self.project_picker_path_input.update(cx, |field, cx| {
                field.marked_text_range(window, cx).is_some()
            })
        {
            return;
        }
        match key {
            "up" | "down" => {
                let count = if self.project_picker_loading || self.project_picker_error.is_some() {
                    0
                } else {
                    self.project_picker_results(cx).count()
                        + usize::from(self.project_picker_parent_path.is_some())
                };
                if count > 0 {
                    let index = match (key, self.project_picker_highlight) {
                        ("up", Some(0) | None) => count - 1,
                        ("up", Some(index)) => index - 1,
                        (_, Some(index)) => (index + 1) % count,
                        (_, None) => 0,
                    };
                    self.project_picker_highlight = Some(index);
                    self.project_picker_scroll.scroll_to_item(index + 1);
                    cx.notify();
                }
            }
            "enter" => {
                if direct_submit || !self.browse_highlighted_project_folder(window, cx) {
                    self.submit_project_folder(window, cx);
                }
            }
            "tab" => {
                if !self.browse_highlighted_project_folder(window, cx) {
                    if self.project_picker_loading {
                        window.prevent_default();
                        cx.stop_propagation();
                        return;
                    }
                    if self.project_picker_error.is_some() {
                        return;
                    }
                    let value = self.project_picker_path_input.read(cx).value();
                    let (directory, prefix) = path_picker::split_path(&value, WINDOWS_PATHS);
                    let completion = path_picker::complete(
                        prefix,
                        self.project_picker_results(cx).map(|f| f.name.as_str()),
                    );
                    let next = match completion {
                        Some(Completion::Folder(folder)) => path_picker::directory_input(
                            &format!("{directory}{folder}"),
                            WINDOWS_PATHS,
                        ),
                        Some(Completion::Prefix(prefix)) => format!("{directory}{prefix}"),
                        None => return,
                    };
                    self.set_picker_path(next, window, cx);
                    self.project_picker_path_changed(cx);
                }
            }
            "backspace"
                if self.project_picker_path_input.read(cx).is_empty()
                    && self.has_project_picker_sources() =>
            {
                self.show_project_picker_sources(window, cx)
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn project_picker_search_keystroke(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let key = keystroke.key.as_str();
        if !matches!(key, "up" | "down" | "enter")
            || keystroke.modifiers != Modifiers::default()
            || !self
                .project_picker_search
                .input
                .focus_handle(cx)
                .is_focused(window)
            || self.project_picker_search.input.read(cx).is_composing()
        {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        let choices = self.project_picker_choices(cx);
        let selected = self.project_picker_search.selected;
        if let Some(next) = Self::move_command_selected_index(selected, choices.len(), key) {
            if let Some(choice) = choices.get(next) {
                self.project_picker_search.selected = next;
                let headers = if self.project_picker_search.hero_anchor.is_some() {
                    0
                } else {
                    1 + usize::from(choices[0].section() != choice.section())
                };
                self.project_picker_search
                    .scroll
                    .scroll_to_item(next + headers);
                cx.notify();
            }
        } else if let Some(choice) =
            choices.get(Self::clamp_command_selected_index(selected, choices.len()))
        {
            self.choose_project_picker_option(choice, window, cx);
        }
    }

    fn has_project_picker_sources(&self) -> bool {
        !self.project_picker_for_terminal() && !self.clone_editor.open
    }

    fn show_project_picker_sources(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.project_picker_show_sources = true;
        self.project_picker_search
            .input
            .update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }

    fn pick_project_with_system_dialog(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.project_picker_native_task.is_some() || self.project_picker_selecting {
            return;
        }
        let request = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose project folder".into()),
        });
        self.project_picker_native_task = Some(cx.spawn_in(window, async move |this, cx| {
            let response = request.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.project_picker_native_task = None;
                match response {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            let path = path_to_string(path);
                            if this.clone_editor.open {
                                this.browse_project_folder(&path, window, cx);
                            } else {
                                this.select_project_location(path, String::new(), window, cx);
                            }
                        }
                    }
                    Ok(Ok(None)) => this
                        .project_picker_path_input
                        .update(cx, |field, cx| field.focus(window, cx)),
                    _ => {
                        this.project_picker_error = Some("Couldn't open the folder chooser.".into())
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn create_project_thread(
        &mut self,
        project: DesktopProjectLocation,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let scoped_access = self
            .project_defaults
            .get(&project.path)
            .is_some_and(|p| p.permissions.is_some());
        let (model, permissions) = self.new_thread_defaults(&project.path);
        let thread = Self::create_thread(
            project.name.clone(),
            project.path.clone(),
            model,
            permissions,
            window,
            cx,
        );
        self.seed_model_options(&thread, cx);
        self.stamp_chat_run_prefs(&thread.chat, cx);
        thread.chat.update(cx, |chat, cx| {
            chat.project_permission_override = scoped_access;
            chat.tasks_panel_visible = self.tasks_panel_visible;
            chat.diff_panel_visible = self.diff_panel_visible;
            cx.notify();
        });
        self.active_thread_id = Some(thread.id.clone());
        self.threads.push(thread);
        self.active_view = AppView::Chat;
        self.close_transient_surfaces();
        self.active_project = Some(project.clone());
        self.remember_project(project, cx);
        self.persist_and_notify(cx);
    }

    pub(super) fn apply_thread_project(
        &mut self,
        project: Option<DesktopProjectLocation>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.clone_editor.linked_prompt.is_some() {
            return;
        }
        let Some(TopLayer::ProjectPicker {
            for_terminal: false,
            thread: target,
            ..
        }) = self.top_layer
        else {
            return;
        };
        if let Err(error) = self.apply_chat_project(target, project, window, cx) {
            self.project_picker_error = Some(error.into());
            cx.notify();
        }
    }

    pub(super) fn apply_chat_project(
        &mut self,
        target: Option<EntityId>,
        project: Option<DesktopProjectLocation>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Result<(), &'static str> {
        if let Some(target) = target {
            let Some(thread) = self
                .threads
                .iter_mut()
                .find(|thread| thread.chat.entity_id() == target)
            else {
                return Err("This thread is no longer available. Choose another thread.");
            };
            let name = project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
            let path = project.as_ref().map_or_else(
                || path_to_string(&project_picker_start_path()),
                |p| p.path.clone(),
            );
            let changed = thread.project_name != name || thread.project_path != path;
            thread.chat.update(cx, |chat, cx| {
                chat.change_project(path.clone(), name.clone(), project.is_some(), cx)
            })?;
            thread.project_name = name;
            thread.project_path = path;
            if changed {
                thread.branch = None;
                self.base_branch.clear();
            }
            let chat = thread.chat.clone();
            self.active_thread_id = Some(thread.id.clone());
            self.active_view = AppView::Chat;
            self.stamp_chat_run_prefs(&chat, cx);
            self.close_transient_surfaces();
            if self.diff_panel_visible {
                self.sync_diff_panel_project(cx);
            }
            if self.files_panel_visible {
                self.load_files(cx);
            }
            self.refresh_branch_pull(cx);
        } else {
            match project.clone() {
                Some(project) => self.create_project_thread(project, window, cx),
                None => self.new_general_thread(window, cx),
            }
        }
        if let Some(project) = project {
            self.active_project = Some(project.clone());
            self.remember_project(project, cx);
        }
        self.persist_and_notify(cx);
        Ok(())
    }

    pub(super) fn select_project_location(
        &mut self,
        path: String,
        fallback_name: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_project_folder(path, fallback_name, false, window, cx);
    }

    fn open_project_folder(
        &mut self,
        path: String,
        fallback_name: String,
        create: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.project_picker_selecting {
            return;
        }
        self.project_picker_selecting = true;
        self.project_picker_loading = false;
        self.project_picker_error = None;
        let target = self.top_layer;
        let resolve = cx.background_spawn(async move {
            let path = if create {
                let home = home_dir_path().ok_or("Could not locate your home folder")?;
                bruhs_core::files::create_project_folder(Path::new(&path), &home)
                    .map(|path| path_to_string(&path))
                    .map_err(|error| error.to_string())?
            } else {
                path
            };
            canonical_project_location(&path, &fallback_name)
        });
        self.project_picker_task = Some(cx.spawn_in(window, async move |this, cx| {
            let location = resolve.await;
            // The workspace may have closed meanwhile; nothing to open then.
            let _closed = this.update_in(cx, |this, window, cx| {
                if !this.project_picker_visible() || this.top_layer != target {
                    return;
                }
                this.project_picker_selecting = false;
                match location {
                    Ok(project) if this.project_picker_for_terminal() => {
                        this.open_terminal_in_project(project, window, cx)
                    }
                    Ok(project) => this.apply_thread_project(Some(project), window, cx),
                    Err(error) => {
                        this.project_picker_error = Some(error);
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn project_start_folder(&self, cx: &App) -> Option<String> {
        let input = self.project_start_folder_input.read(cx).value();
        let value = input.trim();
        (!value.is_empty()).then(|| value.to_owned())
    }

    fn load_project_start_folder(
        &mut self,
        folder: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.project_picker_loading = true;
        let read = cx.background_spawn(async move {
            let home = project_picker_start_path();
            let path = match folder.trim() {
                "~" => home,
                value => home.join(value.strip_prefix("~/").unwrap_or(value)),
            };
            match read_project_directory(path.to_str()) {
                Ok(listing) => (Ok(listing), None),
                Err(error) => (
                    read_project_directory(None),
                    Some(format!(
                        "Couldn’t open {folder}. {error}. Showing your home folder."
                    )),
                ),
            }
        });
        self.project_picker_task = Some(cx.spawn_in(window, async move |this, cx| {
            let (listing, warning) = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_project_directory(listing);
                if this.project_picker_error.is_none() {
                    this.project_picker_request_path =
                        Some(this.project_picker_current_path.clone());
                    if warning.is_some() {
                        this.set_picker_path("~/", window, cx);
                    }
                    this.project_picker_start_warning = warning;
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn open_project_picker(
        &mut self,
        _: &OpenProjectPicker,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_project_picker_page(None, None, window, cx);
    }

    pub(super) fn open_hero_project_dropdown(
        &mut self,
        anchor: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_project_picker_page(None, Some(anchor), window, cx);
    }

    pub(super) fn open_palette_picker(
        &mut self,
        page: PalettePickerPage,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.command_bar_visible() {
            self.palette_mode = PaletteMode::Commands;
            self.reset_command_input(window, cx);
        }
        self.open_project_picker_page(Some(page), None, window, cx);
    }

    fn palette_picker_page(&self) -> Option<PalettePickerPage> {
        match self.top_layer {
            Some(TopLayer::ProjectPicker { palette_page, .. }) => palette_page,
            _ => None,
        }
    }

    fn open_project_picker_page(
        &mut self,
        palette_page: Option<PalettePickerPage>,
        hero_anchor: Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.overlay_open() {
            self.palette_return_focus = window
                .focused(cx)
                .map(|focus| (self.active_view.clone(), focus));
        }
        self.refresh_project_identities(cx);
        self.refresh_linked_projects(false, cx);
        self.project_picker_request_path = None;
        self.project_picker_highlight = None;
        self.project_picker_current_path.clear();
        self.project_picker_current_name.clear();
        self.project_picker_parent_path = None;
        self.project_picker_dirs.clear();
        self.project_picker_start_warning = None;
        let thread = if matches!(
            palette_page,
            Some(PalettePickerPage::Thread | PalettePickerPage::AddProject)
        ) {
            None
        } else {
            self.active_thread().map(|thread| thread.chat.entity_id())
        };
        self.project_picker_error = None;
        self.open_top_layer(TopLayer::ProjectPicker {
            for_terminal: false,
            thread,
            palette_page,
        });
        self.project_picker_search.reset_selection();
        self.project_picker_search
            .input
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.project_picker_search.hero_anchor = hero_anchor;
        if hero_anchor.is_some() {
            self.show_project_picker_sources(window, cx);
            return;
        }
        if let Some(folder) = self.project_start_folder(cx) {
            self.set_picker_path(
                path_picker::directory_input(&folder, WINDOWS_PATHS),
                window,
                cx,
            );
            self.load_project_start_folder(folder, window, cx);
        } else {
            self.set_picker_path("~/", window, cx);
            self.project_picker_path_changed(cx);
        }
        if palette_page.is_some() {
            self.show_project_picker_sources(window, cx);
        } else {
            self.project_picker_path_input
                .update(cx, |field, cx| field.focus(window, cx));
        }
        cx.notify();
    }

    fn project_picker_choices(&self, cx: &App) -> Vec<ProjectPickerChoice> {
        let query = self.project_picker_search.input.read(cx).value();
        let query = query.trim();
        let mut choices = Vec::new();
        if query.is_empty() {
            use ProjectPickerSource::{Clone, Current, General, Local, Scratch};
            let new_thread = self.palette_picker_page() == Some(PalettePickerPage::Thread);
            if new_thread
                && self
                    .active_thread()
                    .is_some_and(|thread| !thread.project_name.is_empty())
            {
                choices.push(ProjectPickerChoice::Source(Current));
            }
            let sources: &[ProjectPickerSource] = match self.palette_picker_page() {
                None if self.project_picker_search.hero_anchor.is_some() => {
                    &[ProjectPickerSource::Add]
                }
                Some(PalettePickerPage::AddProject) => &[Local, Clone],
                Some(PalettePickerPage::Thread) => &[General, Local, Clone, Scratch],
                _ => &[Local, Clone, General, Scratch],
            };
            choices.extend(sources.iter().copied().map(ProjectPickerChoice::Source));
        }
        for group in self.checkout_groups(true) {
            let mut members = group.members;
            if !query.is_empty() {
                // Show matches inside collapsed groups without changing their expansion.
                members.retain(|project| {
                    text_matches_query(
                        &format!(
                            "{} {} {} {}",
                            group.label, project.name, project.path, project.environment
                        ),
                        query,
                    )
                });
            } else if members.len() > 1 {
                let expanded = self.expanded_project_groups.contains(&group.key);
                choices.push(ProjectPickerChoice::Group {
                    key: group.key,
                    label: group.label,
                    count: members.len(),
                    expanded,
                });
                if !expanded {
                    continue;
                }
            }
            choices.extend(members.into_iter().map(ProjectPickerChoice::Checkout));
        }
        choices
    }

    fn choose_project_picker_option(
        &mut self,
        choice: &ProjectPickerChoice,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match choice {
            ProjectPickerChoice::Source(source) => match source {
                ProjectPickerSource::Add => {
                    self.open_project_picker(&OpenProjectPicker, window, cx)
                }
                ProjectPickerSource::Current => self.new_thread(&NewThread, window, cx),
                ProjectPickerSource::Local => {
                    self.project_picker_show_sources = false;
                    self.project_picker_path_input
                        .update(cx, |field, cx| field.focus(window, cx));
                    cx.notify();
                }
                ProjectPickerSource::Clone => self.open_project_clone_form(window, cx),
                ProjectPickerSource::General => self.apply_thread_project(None, window, cx),
                ProjectPickerSource::Scratch => self.new_scratch_thread(window, cx),
            },
            ProjectPickerChoice::Group { key, .. } => {
                if !self.expanded_project_groups.remove(key) {
                    self.expanded_project_groups.insert(key.clone());
                }
                cx.notify();
            }
            ProjectPickerChoice::Checkout(project) => {
                if project.host.is_some() {
                    self.select_linked_project(project, window, cx);
                } else {
                    self.select_project_location(
                        project.path.clone(),
                        project.name.clone(),
                        window,
                        cx,
                    );
                }
            }
        }
    }

    fn render_project_picker_choice(
        &self,
        choice: ProjectPickerChoice,
        highlighted: bool,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        let row = match &choice {
            ProjectPickerChoice::Source(source) => source.render(),
            ProjectPickerChoice::Group {
                key,
                label,
                count,
                expanded,
            } => {
                let group_id = element_key(key);
                div()
                    .id(("recent-group", group_id))
                    .debug_selector(move || format!("desktop-project-group-{group_id}"))
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_expanded(*expanded)
                    .aria_label(format!("{label}, {count} checkouts"))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .rounded(px(PROJECT_PICKER_ROW_RADIUS_PX))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .hover(|el| el.bg(theme::longan_800()))
                    .text_size(px(PROJECT_PICKER_SECTION_TEXT_SIZE_PX))
                    .text_color(theme::rambutan_300())
                    .child(
                        svg()
                            .path(assets::CHEVRON_DOWN_ICON_PATH)
                            .size(px(PROJECT_PICKER_ICON_SIZE_PX))
                            .when(!expanded, |el| {
                                el.with_transformation(Transformation::rotate(Radians(
                                    -std::f32::consts::FRAC_PI_2,
                                )))
                            }),
                    )
                    .child(div().min_w_0().flex_1().truncate().child(label.clone()))
                    .child(count.to_string())
            }
            ProjectPickerChoice::Checkout(project) => {
                self.render_project_picker_checkout(project, cx)
            }
        };
        on_press_view(
            row.when(highlighted, |el| {
                el.bg(theme::longan_700()).text_color(theme::rambutan_100())
            }),
            cx,
            move |this, window, cx| this.choose_project_picker_option(&choice, window, cx),
        )
    }

    fn render_project_picker_checkout(
        &self,
        project: &project_grouping::Member,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        let scope = project.scope();
        let debug_key = element_key(&scope);
        let can_start = self.can_start_linked_project(project);
        let display = if project.host.is_some() {
            let action = if can_start {
                "New thread"
            } else {
                "View in Settings"
            };
            format!("{action} — {} ({})", project.environment, project.path)
        } else {
            project.path.clone()
        };
        let display = if project.has_custom_name {
            format!("{}: {display}", project.name)
        } else {
            display
        };
        div()
            .id(("desktop-project-recent", debug_key))
            .debug_selector(move || format!("desktop-project-recent-{debug_key}"))
            .w_full()
            .flex()
            .items_center()
            .gap(px(PROJECT_PICKER_RECENT_ROW_GAP_PX))
            .rounded(px(PROJECT_PICKER_ROW_RADIUS_PX))
            .px(px(PROJECT_PICKER_RECENT_ROW_X_PADDING_PX))
            .py(px(PROJECT_PICKER_RECENT_ROW_Y_PADDING_PX))
            .font_family(
                crate::theme::FontFace::Interface.with_default(PROJECT_PICKER_LABEL_FONT_FAMILY),
            )
            .text_size(px(PROJECT_PICKER_LABEL_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_400())
            .tab_index(0)
            .role(Role::Button)
            .aria_label(if can_start {
                format!(
                    "Start a thread in {} on {}",
                    project.name, project.environment
                )
            } else if project.host.is_some() {
                format!("View checkout {display} in Settings")
            } else {
                format!("Open recent project {display}")
            })
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .hover(|el| {
                el.bg(theme::longan_800().opacity(PROJECT_PICKER_RECENT_ROW_HOVER_BG_OPACITY))
                    .text_color(theme::rambutan_200())
            })
            .child(self.project_icon(&scope, PROJECT_PICKER_ICON_SIZE_PX, cx))
            .child(div().min_w_0().flex_1().truncate().child(display))
    }

    fn render_project_picker_search(&self) -> Div {
        div()
            .debug_selector(|| "desktop-project-picker-search".into())
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::ring_card())
            .child(project_picker_icon(assets::TOOL_SEARCH_ICON_PATH))
            .child(
                div().flex_1().min_w_0().child(Styled::h(
                    Input::new(&self.project_picker_search.input)
                        .aria_label(PROJECT_PICKER_SEARCH_LABEL)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .cleanable(true)
                        .text_size(px(theme::APP_INPUT_TEXT_SIZE_PX))
                        .p_0(),
                    px(theme::CONTROL_XS_PX),
                )),
            )
    }

    fn render_project_picker_sources(&self, window: &Window, cx: &Context<'_, Self>) -> Div {
        let choices = self.project_picker_choices(cx);
        let empty = choices.is_empty();
        let selected =
            Self::clamp_command_selected_index(self.project_picker_search.selected, choices.len());
        let search_focused = self
            .project_picker_search
            .input
            .focus_handle(cx)
            .is_focused(window);
        let mut list = div()
            .id("desktop-project-sources")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.project_picker_search.scroll)
            .px_2()
            .py_1()
            .when(empty, |el| {
                el.child(
                    div()
                        .debug_selector(|| "desktop-project-picker-no-matches".into())
                        .px_2()
                        .py_4()
                        .text_size(px(12.))
                        .text_color(theme::rambutan_500())
                        .child("No matching projects"),
                )
            });
        let mut previous_section = None;
        for (index, choice) in choices.into_iter().enumerate() {
            let section = choice.section();
            if previous_section != Some(section) {
                list = list.child(project_picker_group(section));
                previous_section = Some(section);
            }
            list = list.child(self.render_project_picker_choice(
                choice,
                search_focused && selected == index,
                cx,
            ));
        }

        div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(self.render_project_picker_search())
            .when_some(self.project_picker_error.clone(), |el, error| {
                el.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_size(px(12.))
                        .text_color(theme::lychee_400())
                        .child(error),
                )
            })
            .child(list.vertical_scrollbar(&self.project_picker_search.scroll))
    }

    fn render_project_picker_path(&self, cx: &Context<'_, Self>) -> AnyElement {
        let new_thread = self.palette_picker_page() == Some(PalettePickerPage::Thread);
        let back = web_button(
            "desktop-project-picker-back",
            WebButtonVariant::Ghost,
            WebButtonSize::IconSmall,
            ButtonState::Enabled,
        )
        .debug_selector(|| "desktop-project-picker-back".into())
        .aria_label("Back to project sources")
        .child(project_picker_icon(assets::CHEVRON_LEFT_ICON_PATH));
        let add = web_button(
            "desktop-project-select-current",
            WebButtonVariant::Outline,
            WebButtonSize::Small,
            ButtonState::disabled_if(
                self.project_picker_path_input
                    .read(cx)
                    .value()
                    .trim()
                    .is_empty()
                    || self.project_picker_selecting,
            ),
        )
        .debug_selector(|| "desktop-project-select-current".into())
        .aria_label(if new_thread {
            "Start thread in folder"
        } else {
            "Select project folder"
        })
        .flex_shrink_0()
        .min_h(px(26.))
        .py(px(2.))
        .child(if self.project_picker_selecting {
            "Opening…"
        } else if self.project_picker_for_terminal() {
            "Open"
        } else if new_thread && self.project_picker_creates_folder(cx) {
            "Create & Start"
        } else if new_thread {
            "Start thread"
        } else if self.project_picker_creates_folder(cx) {
            "Create & Add"
        } else {
            "Add"
        })
        .child(kbd(match self.project_picker_highlight {
            Some(_) if cfg!(target_os = "macos") => "⌘ Enter",
            Some(_) => "Ctrl Enter",
            None => "Enter",
        }));
        div()
            .debug_selector(|| "desktop-project-picker-path".into())
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme::ring_card())
            .when(self.has_project_picker_sources(), |el| {
                el.child(on_press_view(back, cx, |this, window, cx| {
                    this.show_project_picker_sources(window, cx);
                }))
            })
            .when(!self.has_project_picker_sources(), |el| {
                el.child(project_picker_icon(assets::FOLDER_PLUS_ICON_PATH))
            })
            .child(
                div().flex_1().min_w_0().child(Styled::h(
                    Input::new(&self.project_picker_path_input)
                        .aria_label("Project folder path")
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .disabled(self.project_picker_selecting || self.clone_editor.is_running())
                        .font_family(theme::FontFace::Code)
                        .text_size(px(13.))
                        .p_0(),
                    px(22.),
                )),
            )
            .when(!self.clone_editor.open, |el| {
                el.child(on_press_view(add, cx, |this, window, cx| {
                    this.submit_project_folder(window, cx);
                }))
            })
            .into_any_element()
    }

    fn render_project_picker_directories(&self, cx: &Context<'_, Self>) -> AnyElement {
        let mut rows = Vec::new();
        let active = self.project_picker_highlight;
        if !self.project_picker_loading
            && !self.project_picker_selecting
            && self.project_picker_error.is_none()
        {
            if let Some(parent) = &self.project_picker_parent_path {
                let path = parent.clone();
                let row = project_picker_directory(
                    "desktop-project-parent",
                    "..",
                    assets::ARROW_UP_ICON_PATH,
                    active == Some(0),
                )
                .aria_label("Go to parent folder");
                rows.push(
                    on_press_view(row, cx, move |this, window, cx| {
                        this.browse_project_folder(&path, window, cx);
                    })
                    .into_any_element(),
                );
            }
            for folder in self.project_picker_results(cx) {
                let index = rows.len();
                let folder = folder.clone();
                let key = element_key(&folder.path);
                let keyboard_path = folder.path.clone();
                rows.push(
                    project_picker_directory(
                        format!("desktop-project-dir-{key}"),
                        folder.name.clone(),
                        assets::FOLDER_ICON_PATH,
                        active == Some(index),
                    )
                    .aria_label(format!("Open folder {}", folder.name))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if event.is_keyboard() {
                            return;
                        }
                        cx.stop_propagation();
                        if event.click_count() == 2 && !this.clone_editor.open {
                            this.select_project_location(
                                folder.path.clone(),
                                folder.name.clone(),
                                window,
                                cx,
                            );
                        } else {
                            this.browse_project_folder(&folder.path, window, cx);
                        }
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if is_web_button_activation_key(&event.keystroke.key) {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.browse_project_folder(&keyboard_path, window, cx);
                        }
                    }))
                    .into_any_element(),
                );
            }
        }
        let error = self.project_picker_error.clone();
        let empty = rows.is_empty();
        div()
            .id("desktop-project-directory-list")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.project_picker_scroll)
            .px_2()
            .py_1()
            .when(!empty, |el| {
                el.child(project_picker_group("Directories")).children(rows)
            })
            .when(empty, |el| {
                let status = error.clone().unwrap_or_else(|| {
                    if self.project_picker_loading {
                        "Loading folders…".into()
                    } else if self.project_picker_selecting {
                        "Opening folder…".into()
                    } else if self.project_picker_creates_folder(cx) {
                        "Enter creates this folder and adds it as a project.".into()
                    } else {
                        "No matching folders".into()
                    }
                });
                el.child(
                    div()
                        .px_2()
                        .py_4()
                        .text_size(px(12.))
                        .text_color(if error.is_some() {
                            theme::lychee_400()
                        } else {
                            theme::rambutan_500()
                        })
                        .child(status),
                )
            })
            .vertical_scrollbar(&self.project_picker_scroll)
            .into_any_element()
    }

    fn render_project_picker_footer(&self, cx: &Context<'_, Self>) -> AnyElement {
        let native_label = if cfg!(target_os = "macos") {
            "Open in Finder"
        } else {
            "Browse folders…"
        };
        let native = web_button(
            "desktop-project-picker-native",
            WebButtonVariant::Ghost,
            WebButtonSize::Small,
            ButtonState::disabled_if(
                self.project_picker_native_task.is_some()
                    || self.project_picker_selecting
                    || self.clone_editor.is_running(),
            ),
        )
        .debug_selector(|| "desktop-project-picker-native".into())
        .aria_label(native_label)
        .flex_shrink_0()
        .child(native_label);
        let close = div()
            .id("desktop-project-cancel")
            .debug_selector(|| "desktop-project-cancel".into())
            .role(Role::Button)
            .aria_label("Close project picker")
            .tab_index(0)
            .cursor_pointer()
            .rounded(px(2.))
            .hover(|el| el.text_color(theme::rambutan_200()))
            .focus_visible(|el| el.bg(theme::longan_700()).text_color(theme::rambutan_100()))
            .child(palette_footer_hint("esc", "close"));
        let dismiss = if self.has_palette_back() {
            self.palette_back_button("desktop-project-cancel", cx)
        } else {
            on_press_view(close, cx, |this, window, cx| {
                this.dismiss_palette_surface(window, cx)
            })
        };

        palette_footer(
            palette_navigation_hints(),
            div()
                .flex()
                .items_center()
                .gap_2()
                .when(!self.project_picker_show_sources, |el| {
                    el.child(on_press_view(native, cx, |this, window, cx| {
                        this.pick_project_with_system_dialog(window, cx);
                    }))
                })
                .child(dismiss),
        )
        .into_any_element()
    }

    fn render_hero_project_dropdown(
        &self,
        anchor: Bounds<Pixels>,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        use sidebar_ui::{
            project_dropdown_results, project_dropdown_row, project_dropdown_surface,
        };
        let choices = self.project_picker_choices(cx);
        let current = self.active_project_path(cx);
        let selected =
            Self::clamp_command_selected_index(self.project_picker_search.selected, choices.len());
        let list = project_dropdown_results(
            "hero-project-results",
            window,
            &self.project_picker_search.scroll,
        )
        .when(choices.is_empty(), |el| {
            el.child(div().px_2().py_2().child("No matching projects"))
        })
        .children(choices.into_iter().enumerate().map(|(index, choice)| {
            let (label, mark, checked) = match &choice {
                ProjectPickerChoice::Source(source) => {
                    let (_, label, icon) = source.presentation();
                    (
                        label.to_owned(),
                        project_picker_icon(icon).into_any_element(),
                        false,
                    )
                }
                ProjectPickerChoice::Group {
                    label, expanded, ..
                } => {
                    let icon = if *expanded {
                        assets::CHEVRON_DOWN_ICON_PATH
                    } else {
                        assets::CHEVRON_RIGHT_ICON_PATH
                    };
                    (
                        label.clone(),
                        project_picker_icon(icon).into_any_element(),
                        false,
                    )
                }
                ProjectPickerChoice::Checkout(project) => {
                    let label = if project.host.is_some() {
                        format!("{} · {}", project.name, project.environment)
                    } else {
                        project.name.clone()
                    };
                    let mark = self
                        .project_mark(&project.scope(), &project.name, cx)
                        .render(PROJECT_PICKER_ICON_SIZE_PX);
                    (
                        label,
                        mark,
                        project.host.is_none() && current.as_deref() == Some(&project.path),
                    )
                }
            };
            let row = project_dropdown_row(index, label.clone(), index == selected, false)
                .aria_selected(checked)
                .child(mark)
                .child(div().flex_1().min_w_0().truncate().child(label))
                .when(checked, |el| {
                    el.child(project_picker_icon(assets::CHECK_ICON_PATH))
                });
            let row = if let ProjectPickerChoice::Checkout(project) = &choice {
                let path = project.path.clone();
                row.tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
            } else {
                row
            };
            on_press_view(row, cx, move |this, window, cx| {
                this.choose_project_picker_option(&choice, window, cx)
            })
        }));
        let popup = project_dropdown_surface("desktop-hero-project-dropdown", window)
            .debug_selector(|| "desktop-hero-project-dropdown".into())
            .track_focus(&self.modal_start_focus_handle)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "escape" | "tab")
                    && !this.project_picker_search.input.read(cx).is_composing()
                {
                    this.close_overlays(&CloseOverlays, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .child(
                Input::new(&self.project_picker_search.input)
                    .aria_label(PROJECT_PICKER_SEARCH_LABEL),
            )
            .when_some(self.project_picker_error.clone(), |el, error| {
                el.child(
                    div()
                        .px_2()
                        .py_1()
                        .text_color(theme::lychee_400())
                        .child(error),
                )
            })
            .child(list);
        div()
            .absolute()
            .size_full()
            .child(
                div()
                    .id("hero-project-dropdown-backdrop")
                    .absolute()
                    .size_full()
                    .occlude()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_overlays(&CloseOverlays, window, cx)
                    })),
            )
            .child(
                anchored()
                    .attach(anchor, Anchor::BottomLeft)
                    .offset(point(px(0.), px(4.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(popup),
            )
            .into_any_element()
    }

    pub(super) fn render_project_picker(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        if let Some(anchor) = self.project_picker_search.hero_anchor {
            return self.render_hero_project_dropdown(anchor, window, cx);
        }
        let content = if self.project_picker_show_sources {
            self.render_project_picker_sources(window, cx)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .min_h_0()
                .child(self.render_project_picker_path(cx))
                .when(self.clone_editor.open, |el| {
                    el.child(self.clone_project_controls(cx))
                })
                .when_some(self.project_picker_start_warning.clone(), |el, warning| {
                    el.child(
                        div()
                            .px_3()
                            .py_1()
                            .text_size(px(12.))
                            .text_color(theme::rambutan_400())
                            .child(warning),
                    )
                })
                .child(self.render_project_picker_directories(cx))
                .into_any_element()
        };
        let title = match self.palette_picker_page() {
            Some(PalettePickerPage::Project) => NEW_PROJECT_LABEL,
            Some(PalettePickerPage::AddProject) => "Add project",
            Some(PalettePickerPage::Thread) => "New thread",
            None => "Choose project folder",
        };
        bruhs_ui::dialog::dialog_backdrop("desktop-project-picker-overlay")
            .debug_selector(|| "desktop-project-picker-overlay".to_owned())
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_transient_surfaces();
                cx.notify();
            }))
            .child(
                bruhs_ui::dialog::dialog_panel(
                    "desktop-project-picker-dialog",
                    title,
                    Role::Dialog,
                    cx,
                )
                .debug_selector(|| "desktop-project-picker-dialog".to_owned())
                .w(px(DESKTOP_DIALOG_LG_WIDTH_PX))
                .max_h(modal_ui::dialog_max_height(window).min(px(420.)))
                .track_focus(&self.modal_start_focus_handle)
                .on_action(cx.listener(|this, _: &bruhs_ui::root::Tab, window, cx| {
                    this.step_modal_focus(false, window, cx);
                }))
                .on_action(
                    cx.listener(|this, _: &bruhs_ui::root::TabPrev, window, cx| {
                        this.step_modal_focus(true, window, cx);
                    }),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if this.project_picker_show_sources
                        && event.keystroke.modifiers == Modifiers::default()
                        && matches!(key, "up" | "down")
                        && !this
                            .project_picker_search
                            .input
                            .focus_handle(cx)
                            .is_focused(window)
                    {
                        this.step_modal_focus(key == "up", window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                        return;
                    }
                    this.trap_modal_tab_focus(event, window, cx);
                }))
                .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                .when(self.palette_picker_page().is_some(), |el| {
                    el.child(
                        div()
                            .flex_shrink_0()
                            .px_4()
                            .py_3()
                            .border_b_1()
                            .border_color(theme::longan_800())
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(13.))
                            .child(title),
                    )
                })
                .child(content)
                .child(self.render_project_picker_footer(cx))
                .child(self.render_modal_focus_sentinel()),
            )
            .into_any_element()
    }
}

fn project_picker_icon(path: &'static str) -> Svg {
    svg()
        .path(path)
        .size(px(16.))
        .flex_shrink_0()
        .text_color(theme::rambutan_400())
}

fn project_picker_group(label: &'static str) -> Div {
    div()
        .px_2()
        .py_1()
        .text_size(px(11.))
        .text_color(theme::rambutan_500())
        .child(label)
}

fn project_picker_directory(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: &'static str,
    highlighted: bool,
) -> Stateful<Div> {
    bruhs_ui::card::menu_row(id, icon, label, ButtonState::Enabled)
        .h(px(32.))
        .when(highlighted, |el| {
            el.bg(theme::longan_700()).text_color(theme::rambutan_100())
        })
}
