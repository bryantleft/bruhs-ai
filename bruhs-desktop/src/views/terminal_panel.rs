//! Terminal tabs and their host. One entity per window: the workspace shows
//! it as the drawer under the chat (⌘J) or as the full Terminal view, so the
//! sessions are the same wherever you look at them.

use bruhs_ui::zoom::px;
use std::sync::Arc;

use bruhs_core::terminal::{TerminalInfo, TerminalManager, TerminalSpec};
use gpui::prelude::*;
use gpui::*;

use crate::views::terminal_view::{TerminalStatus, TerminalView};
use crate::{assets, theme};

/// Default drawer height; the user drags the split, the workspace persists it.
pub const TERMINAL_DRAWER_HEIGHT_PX: f32 = 300.0;
pub const TERMINAL_DRAWER_MIN_HEIGHT_PX: f32 = 120.0;
pub const TERMINAL_DRAWER_MAX_HEIGHT_PX: f32 = 800.0;

/// Keep a persisted or dragged height inside the drawer's range.
pub fn clamp_terminal_drawer_height(height: f32) -> f32 {
    if !height.is_finite() {
        return TERMINAL_DRAWER_HEIGHT_PX;
    }
    height.clamp(TERMINAL_DRAWER_MIN_HEIGHT_PX, TERMINAL_DRAWER_MAX_HEIGHT_PX)
}
const HEADER_HEIGHT_PX: f32 = 32.0;
const HEADER_TEXT_SIZE_PX: f32 = 12.0;
const TAB_HEIGHT_PX: f32 = theme::CONTROL_XS_PX;
const TAB_MAX_WIDTH_PX: f32 = 160.0;
const TAB_RADIUS_PX: f32 = 4.0;
/// The X inside a terminal tab.
const CLOSE_ICON_SIZE_PX: f32 = theme::ICON_PX;
const EMPTY_TEXT_SIZE_PX: f32 = 14.0;
const EMPTY_HINT_TEXT_SIZE_PX: f32 = 12.0;
const EMPTY_ROW_WIDTH_PX: f32 = 448.0;
const BORDER_OPACITY: f32 = 0.7;
const HOVER_BG_OPACITY: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalPanelMode {
    /// Under the chat transcript, fixed height.
    Drawer,
    Side,
    /// The Terminal view, full height.
    Page,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalPanelEvent {
    /// The drawer's × was clicked.
    HideDrawer,
    MoveDock,
    /// "Choose folder…": the workspace opens its project picker.
    ChooseFolder,
    /// The header's Cite button: the selected terminal text, for the composer.
    CiteExcerpt {
        label: String,
        excerpt: String,
    },
}

/// Which session becomes active after closing `closed`: the active one if
/// it survives, else the next tab, else the previous, else none.
pub fn next_active_after_close(
    ids: &[String],
    closed: &str,
    active: Option<&str>,
) -> Option<String> {
    if active.is_some_and(|a| a != closed) {
        return active.map(str::to_string);
    }
    let pos = ids.iter().position(|id| id == closed)?;
    ids.get(pos + 1)
        .or_else(|| pos.checked_sub(1).and_then(|p| ids.get(p)))
        .cloned()
}

pub(crate) struct ProjectCommand {
    pub name: String,
    pub command: String,
    /// Thread and configured preview URL for this script.
    pub preview: Option<(String, String)>,
    pub stop_on_settle_for: Option<String>,
}

pub struct TerminalPanelView {
    previews: std::collections::BTreeMap<String, (String, String, String)>,
    pending_stops: std::collections::BTreeMap<u64, String>,
    stop_owners: std::collections::BTreeMap<String, String>,
    mode: TerminalPanelMode,
    manager: TerminalManager,
    runtime: Arc<tokio::runtime::Runtime>,
    sessions: Vec<Entity<TerminalView>>,
    active: Option<String>,
    /// `(name, path)` of the active thread's project, offered first.
    context_project: Option<(String, String)>,
    error: Option<String>,
    missing_folder: Option<String>,
    pending_launches: usize,
    open_generation: u64,
}

struct PendingTerminal {
    info: TerminalInfo,
    manager: TerminalManager,
    adopted: bool,
}

impl Drop for PendingTerminal {
    fn drop(&mut self) {
        if !self.adopted {
            self.manager.close(&self.info.id);
        }
    }
}

impl EventEmitter<TerminalPanelEvent> for TerminalPanelView {}

impl TerminalPanelView {
    pub fn new(
        manager: TerminalManager,
        runtime: Arc<tokio::runtime::Runtime>,
        _cx: &mut Context<'_, Self>,
    ) -> Self {
        Self {
            mode: TerminalPanelMode::Drawer,
            manager,
            runtime,
            sessions: Vec::new(),
            active: None,
            context_project: None,
            error: None,
            missing_folder: None,
            pending_launches: 0,
            open_generation: 0,
            previews: Default::default(),
            pending_stops: Default::default(),
            stop_owners: Default::default(),
        }
    }

    /// Where the panel is being shown; no notify, the caller re-renders.
    pub fn set_mode(&mut self, mode: TerminalPanelMode) {
        self.mode = mode;
    }

    pub fn set_context(
        &mut self,
        context_project: Option<(String, String)>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.context_project != context_project {
            self.context_project = context_project;
            cx.notify();
        }
    }

    pub(crate) fn thread_server_previews(
        &self,
        thread: &str,
        cx: &App,
    ) -> Vec<(String, String, String)> {
        self.sessions
            .iter()
            .filter_map(|session| {
                let terminal = session.read(cx);
                let id = &terminal.info.id;
                let (owner, label, url) = self.previews.get(id)?;
                (owner == thread && terminal.status() == TerminalStatus::Live)
                    .then(|| (id.clone(), label.clone(), url.clone()))
            })
            .collect()
    }

    pub fn has_sessions(&self) -> bool {
        !self.sessions.is_empty()
    }

    /// Why the last spawn failed, if it did.
    #[cfg(any(test, debug_assertions))]
    pub fn last_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn session_ids(&self, cx: &App) -> Vec<String> {
        self.sessions
            .iter()
            .map(|s| s.read(cx).info.id.clone())
            .collect()
    }

    #[cfg(any(test, debug_assertions))]
    pub fn active_id(&self) -> Option<&str> {
        self.active.as_deref()
    }

    pub fn active_session(&self, cx: &App) -> Option<Entity<TerminalView>> {
        let active = self.active.as_deref()?;
        self.sessions
            .iter()
            .find(|s| s.read(cx).info.id == active)
            .cloned()
    }

    /// True when a session's grid has keyboard focus.
    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.sessions.iter().any(|s| s.read(cx).is_focused(window))
    }

    pub fn focus_active(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = self.active_session(cx) {
            let handle = view.focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    /// Spawn a shell in `cwd` (home when `None`) and make it the active tab.
    pub fn open(
        &mut self,
        cwd: Option<String>,
        project_name: Option<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_with_command(cwd, project_name, None, true, window, cx);
    }

    /// Open and focus a fresh terminal with an unsubmitted setup command.
    pub(crate) fn open_prefilled(
        &mut self,
        title: String,
        command: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let spec = TerminalSpec {
            title: Some(title),
            ..TerminalSpec::default()
        };
        self.open_session(
            move |manager| manager.create_prefilled(spec, &command),
            None,
            true,
            window,
            cx,
        );
    }

    /// Run a user-saved action in its own terminal so the output remains available.
    pub(crate) fn open_with_command(
        &mut self,
        cwd: Option<String>,
        project_name: Option<String>,
        action: Option<ProjectCommand>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let spec = TerminalSpec {
            cwd: cwd.map(std::path::PathBuf::from),
            project_name,
            title: action.as_ref().map(|a| a.name.clone()),
            ..TerminalSpec::default()
        };
        self.open_session(
            move |manager| manager.create(spec),
            action,
            focus,
            window,
            cx,
        );
    }

    #[cfg(unix)]
    pub(crate) fn open_ssh(
        &mut self,
        host: String,
        port: u16,
        checkout: String,
        title: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let spec = TerminalSpec {
            title: Some(title),
            ..TerminalSpec::default()
        };
        self.open_session(
            move |manager| manager.create_ssh(spec, &host, port, &checkout),
            None,
            true,
            window,
            cx,
        );
    }

    fn open_session(
        &mut self,
        create: impl FnOnce(
                &TerminalManager,
            ) -> Result<
                bruhs_core::terminal::TerminalInfo,
                bruhs_core::terminal::TerminalError,
            > + Send
            + 'static,
        action: Option<ProjectCommand>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.pending_launches += 1;
        self.error = None;
        self.missing_folder = None;
        self.open_generation = self.open_generation.wrapping_add(1);
        let generation = self.open_generation;
        let stop_with = action.as_ref().and_then(|a| a.stop_on_settle_for.clone());
        if let Some(owner) = &stop_with {
            self.pending_stops.insert(generation, owner.clone());
        }
        let manager = self.manager.clone();
        let created = cx.background_spawn(async move {
            create(&manager).map(|info| PendingTerminal {
                info,
                manager,
                adopted: false,
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = created.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.pending_launches -= 1;
                if stop_with.is_some() && this.pending_stops.remove(&generation).is_none() {
                    return;
                }
                match result {
                    Ok(mut pending) => {
                        let info = pending.info.clone();
                        let id = info.id.clone();
                        let manager = this.manager.clone();
                        let runtime = Arc::clone(&this.runtime);
                        let view = cx.new(|cx| TerminalView::new(info, manager, runtime, cx));
                        if this.open_generation == generation {
                            this.error = None;
                        }
                        if let Some(owner) = stop_with {
                            this.stop_owners.insert(id.clone(), owner);
                        }
                        if let Some(action) = action {
                            let command = action.command;
                            if let Err(error) =
                                this.manager.write(&id, format!("{command}\r").as_bytes())
                            {
                                this.error = Some(error.to_string());
                            } else if let Some((thread, url)) = action.preview {
                                this.previews.insert(id.clone(), (thread, action.name, url));
                            }
                        }
                        cx.observe(&view, |_, _, cx| cx.notify()).detach();
                        this.sessions.push(view.clone());
                        pending.adopted = true;
                        if (focus || this.active.is_none()) && this.open_generation == generation {
                            this.active = Some(id);
                            cx.defer_in(window, move |this, window, cx| {
                                if focus && this.open_generation == generation {
                                    let handle = view.focus_handle(cx);
                                    window.focus(&handle, cx);
                                }
                            });
                        }
                    }
                    Err(error) if this.open_generation == generation => {
                        this.missing_folder = match &error {
                            bruhs_core::terminal::TerminalError::MissingCwd(path) => {
                                Some(path.clone())
                            }
                            _ => None,
                        };
                        this.error = Some(error.to_string())
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A session with no PTY, for render tests.
    #[cfg(test)]
    pub fn push_detached(
        &mut self,
        info: bruhs_core::terminal::TerminalInfo,
        cx: &mut Context<'_, Self>,
    ) -> Entity<TerminalView> {
        let size = crate::views::terminal_view::TermSize { cols: 80, rows: 24 };
        let id = info.id.clone();
        let view = cx.new(|cx| TerminalView::detached(info, size, cx));
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        self.sessions.push(view.clone());
        self.active = Some(id);
        cx.notify();
        view
    }

    pub fn focus_or_start(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.has_sessions() {
            self.focus_active(window, cx);
        } else if self.pending_launches == 0 {
            self.open_default(window, cx);
        }
    }

    fn repeat_location(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(view) = self.active_session(cx) {
            let info = &view.read(cx).info;
            self.open(info.cwd.clone(), info.project_name.clone(), window, cx);
        } else {
            self.open_default(window, cx);
        }
    }

    /// Open the default session for the surrounding context (the thread's
    /// project, else home). No-op under test: a real shell would wake the
    /// gpui test scheduler from another thread.
    pub fn open_default(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if cfg!(test) {
            return;
        }
        let (name, path) = match self.context_project.clone() {
            Some((name, path)) => (Some(name), Some(path)),
            None => (None, None),
        };
        self.open(path, name, window, cx);
    }

    pub(crate) fn stop_thread_actions(&mut self, thread: &str, cx: &mut Context<'_, Self>) {
        self.pending_stops.retain(|_, owner| owner != thread);
        let ids: Vec<_> = self
            .stop_owners
            .iter()
            .filter(|(_, owner)| owner.as_str() == thread)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            let _ = self.manager.write(&id, &[3]);
            self.close(&id, cx);
        }
    }

    pub fn close(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        self.previews.remove(id);
        self.stop_owners.remove(id);
        let ids = self.session_ids(cx);
        if ids.iter().any(|existing| existing == id) {
            self.open_generation = self.open_generation.wrapping_add(1);
        }
        let next = next_active_after_close(&ids, id, self.active.as_deref());
        self.sessions.retain(|s| s.read(cx).info.id != id);
        self.manager.close(id);
        self.active = next;
        cx.notify();
    }

    pub fn select(&mut self, id: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.sessions.iter().any(|s| s.read(cx).info.id == id) {
            self.open_generation = self.open_generation.wrapping_add(1);
            self.active = Some(id.to_string());
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    fn render_tab(&self, view: &Entity<TerminalView>, cx: &Context<'_, Self>) -> AnyElement {
        let session = view.read(cx);
        let id = session.info.id.clone();
        let key = crate::views::workspace::element_key(&id);
        let title = session.title();
        let cwd_hint = session.info.cwd.clone().unwrap_or_else(|| "~".to_string());
        let active = self.active.as_deref() == Some(id.as_str());
        let select_id = id.clone();
        let close_id = id;
        div()
            .id(ElementId::Name(format!("terminal-tab-{key}").into()))
            .debug_selector(move || format!("desktop-terminal-tab-{key}"))
            .h(px(TAB_HEIGHT_PX))
            .max_w(px(TAB_MAX_WIDTH_PX))
            .pl_2()
            .pr_1()
            .rounded(px(TAB_RADIUS_PX))
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .text_size(px(HEADER_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(if active {
                theme::rambutan_100()
            } else {
                theme::rambutan_400()
            })
            .when(active, |el| el.bg(theme::longan_800()))
            .when(!active, |el| {
                el.hover(|el| {
                    el.bg(theme::longan_800().opacity(HOVER_BG_OPACITY))
                        .text_color(theme::rambutan_100())
                })
            })
            .tab_index(0)
            .role(Role::Tab)
            .aria_label(format!("Terminal {title} ({cwd_hint})"))
            .aria_selected(active)
            .border_1()
            .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, window, cx| {
                cx.stop_propagation();
                this.select(&select_id, window, cx);
            }))
            .child(div().truncate().child(title))
            .child(
                div()
                    .id(ElementId::Name(format!("terminal-tab-close-{key}").into()))
                    .debug_selector(move || format!("desktop-terminal-tab-close-{key}"))
                    .size(px(theme::CONTROL_XS_PX))
                    .rounded(px(3.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme::rambutan_500())
                    .hover(|el| el.text_color(theme::lychee_300()))
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label("Close terminal")
                    .border_1()
                    .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        cx.stop_propagation();
                        this.close(&close_id, cx);
                    }))
                    .child(
                        svg()
                            .path(assets::CLOSE_ICON_PATH)
                            .size(px(CLOSE_ICON_SIZE_PX))
                            .text_color(theme::rambutan_500()),
                    ),
            )
            .into_any_element()
    }

    fn header_action(
        &self,
        id: &'static str,
        label: &'static str,
        icon: &'static str,
        cx: &Context<'_, Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<'_, Self>) + 'static,
    ) -> AnyElement {
        let button = div()
            .id(id)
            .debug_selector(move || id.into())
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .cursor_pointer()
            .size(px(TAB_HEIGHT_PX))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(TAB_RADIUS_PX))
            .hover(|el| el.bg(theme::longan_800()))
            .focus_visible(|el| el.bg(theme::longan_800()))
            .tooltip(move |window, cx| bruhs_ui::tooltip::Tooltip::new(label).build(window, cx))
            .child(
                svg()
                    .path(icon)
                    .size(px(theme::ICON_PX))
                    .text_color(theme::rambutan_300()),
            );
        bruhs_ui::press::on_press_view(button, cx, run).into_any_element()
    }

    fn render_header(&self, cx: &Context<'_, Self>) -> AnyElement {
        let tabs: Vec<AnyElement> = self
            .sessions
            .iter()
            .map(|view| self.render_tab(view, cx))
            .collect();
        let status = self
            .active_session(cx)
            .map_or(TerminalStatus::Live, |v| v.read(cx).status());
        let ended = self
            .active_session(cx)
            .filter(|view| view.read(cx).status() == TerminalStatus::Ended);
        div()
            .h(px(HEADER_HEIGHT_PX))
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .text_size(px(HEADER_TEXT_SIZE_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .when(
                self.sessions.is_empty() && self.mode == TerminalPanelMode::Drawer,
                |el| el.child(div().text_color(theme::rambutan_300()).child("Terminal")),
            )
            .child(
                div()
                    .id("terminal-tabs")
                    .role(Role::TabList)
                    .aria_label("Terminals")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .overflow_x_scroll()
                    .children(tabs),
            )
            .when(!self.sessions.is_empty(), |el| {
                el.child(
                    div()
                        .id("terminal-cite")
                        .debug_selector(|| "desktop-terminal-cite".to_string())
                        .h(px(TAB_HEIGHT_PX))
                        .px(px(6.0))
                        .rounded(px(TAB_RADIUS_PX))
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .text_color(theme::rambutan_400())
                        .hover(|el| {
                            el.bg(theme::longan_800().opacity(HOVER_BG_OPACITY))
                                .text_color(theme::rambutan_100())
                        })
                        .tab_index(0)
                        .role(Role::Button)
                        .aria_label("Cite in composer")
                        .border_1()
                        .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _ev, _window, cx| {
                            cx.stop_propagation();
                            let Some(session) = this.active_session(cx) else {
                                return;
                            };
                            let excerpt = session.read(cx).selected_text();
                            let Some(excerpt) = excerpt else {
                                return;
                            };
                            let title = session.read(cx).title();
                            cx.emit(TerminalPanelEvent::CiteExcerpt {
                                label: format!("Terminal excerpt, {title}"),
                                excerpt,
                            });
                        }))
                        .child("Cite"),
                )
            })
            .when(!self.sessions.is_empty(), |el| {
                el.child(
                    div()
                        .debug_selector(|| "desktop-terminal-status".to_string())
                        .flex_shrink_0()
                        .text_color(if status == TerminalStatus::Live {
                            theme::pandan_400()
                        } else {
                            theme::rambutan_500()
                        })
                        .child(status.label()),
                )
            })
            .when_some(ended, |el, session| {
                let info = session.read(cx).info.clone();
                el.child(
                    crate::views::web_button::web_button(
                        "terminal-restart-here",
                        crate::views::web_button::WebButtonVariant::Ghost,
                        crate::views::web_button::WebButtonSize::Small,
                        crate::views::web_button::ButtonState::Enabled,
                    )
                    .child("New shell here")
                    .map(|button| {
                        bruhs_ui::press::on_press_view(button, cx, move |this, window, cx| {
                            this.open(info.cwd.clone(), info.project_name.clone(), window, cx);
                        })
                    }),
                )
            })
            .child(self.header_action(
                "desktop-terminal-new",
                "New terminal here",
                assets::PLUS_ICON_PATH,
                cx,
                |this, window, cx| this.repeat_location(window, cx),
            ))
            .when(!self.sessions.is_empty(), |el| {
                el.child(self.header_action(
                    "desktop-terminal-new-folder",
                    "New terminal in another folder…",
                    assets::FOLDER_PLUS_ICON_PATH,
                    cx,
                    |_, _, cx| cx.emit(TerminalPanelEvent::ChooseFolder),
                ))
            })
            .when(self.mode != TerminalPanelMode::Page, |el| {
                let side = self.mode == TerminalPanelMode::Side;
                el.child(self.header_action(
                    "desktop-terminal-move-dock",
                    if side {
                        "Move terminal to bottom"
                    } else {
                        "Move terminal to right panel"
                    },
                    if side {
                        assets::PANEL_BOTTOM_ICON_PATH
                    } else {
                        assets::PANEL_RIGHT_ICON_PATH
                    },
                    cx,
                    |_, _, cx| cx.emit(TerminalPanelEvent::MoveDock),
                ))
            })
            .when(self.mode == TerminalPanelMode::Drawer, |el| {
                el.child(self.header_action(
                    "desktop-terminal-close-drawer",
                    "Hide terminal (⌘J)",
                    assets::CLOSE_ICON_PATH,
                    cx,
                    |_, _, cx| cx.emit(TerminalPanelEvent::HideDrawer),
                ))
            })
            .into_any_element()
    }

    fn render_empty(&self, cx: &Context<'_, Self>) -> AnyElement {
        use crate::views::web_button::{web_button, ButtonState, WebButtonSize, WebButtonVariant};
        let missing = self.missing_folder.as_deref().map(std::path::Path::new);
        let busy = self.pending_launches > 0;
        let heading = if busy {
            "Starting shell…".to_owned()
        } else if let Some(path) = missing {
            path.file_name().map_or_else(
                || "Folder unavailable".into(),
                |name| format!("Can’t find {}", name.to_string_lossy()),
            )
        } else if self.error.is_some() {
            "Terminal could not start".into()
        } else {
            "Open a terminal".into()
        };
        let detail = missing
            .map(|path| {
                std::env::home_dir()
                    .and_then(|home| path.strip_prefix(home).ok())
                    .map_or_else(
                        || path.display().to_string(),
                        |tail| std::path::Path::new("~").join(tail).display().to_string(),
                    )
            })
            .or_else(|| self.error.clone());
        let button = |id, label: &'static str, variant| {
            web_button(id, variant, WebButtonSize::Small, ButtonState::Enabled)
                .debug_selector(move || String::from(id))
                .aria_label(label)
                .child(label)
        };
        div()
            .id("terminal-start")
            .debug_selector(|| "desktop-terminal-empty".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .child(
                div()
                    .w_full()
                    .max_w(px(EMPTY_ROW_WIDTH_PX))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(missing.is_some(), |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .size(px(32.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(theme::longan_800())
                                        .rounded(px(7.))
                                        .child(
                                            svg()
                                                .path(assets::TOOL_FOLDER_SEARCH_ICON_PATH)
                                                .size(px(18.))
                                                .text_color(theme::rambutan_300()),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_px()
                                    .child(
                                        div()
                                            .text_color(theme::rambutan_100())
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(EMPTY_TEXT_SIZE_PX))
                                            .child(heading),
                                    )
                                    .when_some(detail, |el, text| {
                                        el.child(
                                            div()
                                                .debug_selector(|| "desktop-terminal-error".into())
                                                .text_size(px(EMPTY_HINT_TEXT_SIZE_PX))
                                                .text_color(theme::rambutan_400())
                                                .child(text),
                                        )
                                    }),
                            ),
                    )
                    .when(!busy, |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .child(bruhs_ui::press::on_press_view(
                                    button(
                                        "desktop-terminal-empty-folder",
                                        "Choose folder…",
                                        WebButtonVariant::Primary,
                                    ),
                                    cx,
                                    |_, _, cx| cx.emit(TerminalPanelEvent::ChooseFolder),
                                ))
                                .child(bruhs_ui::press::on_press_view(
                                    button(
                                        "desktop-terminal-empty-home",
                                        "Open in Home",
                                        WebButtonVariant::Outline,
                                    ),
                                    cx,
                                    |this, window, cx| this.open(None, None, window, cx),
                                )),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for TerminalPanelView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let body: AnyElement = match self.active_session(cx) {
            Some(view) => div().flex_1().min_h_0().child(view).into_any_element(),
            None => self.render_empty(cx),
        };
        let drawer = self.mode == TerminalPanelMode::Drawer;
        let side = self.mode == TerminalPanelMode::Side;
        div()
            .id("terminal-panel")
            .debug_selector(move || {
                if drawer {
                    "desktop-terminal-drawer".to_string()
                } else if side {
                    "desktop-terminal-side".to_string()
                } else {
                    "desktop-terminal-page".to_string()
                }
            })
            .role(Role::Region)
            .aria_label("Terminal")
            .relative()
            .w_full()
            // The workspace sizes the drawer (a resizable split); the page
            // fills its column.
            .h_full()
            .min_h_0()
            .when(drawer, |el| {
                el.border_t_1()
                    .border_color(theme::longan_800().opacity(BORDER_OPACITY))
            })
            .when(!drawer, |el| el.flex_1())
            .bg(theme::longan_950())
            .flex()
            .flex_col()
            .child(self.render_header(cx))
            .when(!drawer, |el| {
                el.children(self.active_session(cx).map(|view| {
                    let path = view.read(cx).info.cwd.clone().unwrap_or_else(|| "~".into());
                    div()
                        .flex_shrink_0()
                        .min_w_0()
                        .truncate()
                        .border_b_1()
                        .border_color(theme::longan_800())
                        .px_3()
                        .py_1()
                        .text_size(px(12.0))
                        .text_color(theme::rambutan_400())
                        .child(path)
                }))
            })
            .when(self.active_session(cx).is_some(), |el| {
                el.when_some(self.error.clone(), |el, err| {
                    el.child(
                        div()
                            .px_2()
                            .text_size(px(12.))
                            .text_color(theme::lychee_300())
                            .child(err),
                    )
                })
            })
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::next_active_after_close;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[gpui::test]
    fn terminal_launch_errors_arrive_without_blocking_the_action(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        use std::sync::Arc;
        cx.update(bruhs_ui::init);
        let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let panel = cx.new(|cx| {
            super::TerminalPanelView::new(bruhs_core::terminal::TerminalManager::new(), runtime, cx)
        });
        let host = panel.clone();
        let (_, cx) = cx.add_window_view(|window, cx| bruhs_ui::Root::new(host, window, cx));
        let directory = bruhs_os::temp::tempdir().unwrap();
        let missing = directory
            .path()
            .join("missing")
            .to_string_lossy()
            .into_owned();
        panel.update_in(cx, |panel, window, cx| {
            panel.open(Some(missing), None, window, cx);
            assert!(panel.last_error().is_none(), "launch must run on a worker");
            assert!(!panel.has_sessions());
        });
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert!(panel
                .last_error()
                .is_some_and(|error| error.contains("directory")));
            assert!(!panel.has_sessions());
        });
    }

    #[gpui::test]
    fn pending_terminal_launch_cannot_override_later_selection_or_close(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::AppContext as _;
        use std::sync::Arc;
        cx.update(bruhs_ui::init);
        let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let panel = cx.new(|cx| {
            super::TerminalPanelView::new(bruhs_core::terminal::TerminalManager::new(), runtime, cx)
        });
        let host = panel.clone();
        let (_, cx) = cx.add_window_view(|window, cx| bruhs_ui::Root::new(host, window, cx));
        let directory = bruhs_os::temp::tempdir().unwrap();
        let missing = directory
            .path()
            .join("missing")
            .to_string_lossy()
            .into_owned();
        panel.update_in(cx, |panel, window, cx| {
            for id in ["a", "b"] {
                panel.push_detached(
                    bruhs_core::terminal::TerminalInfo {
                        id: id.into(),
                        cwd: None,
                        title: id.into(),
                        project_name: None,
                        cols: 80,
                        rows: 24,
                        created_at_ms: 0,
                    },
                    cx,
                );
            }
            panel.open(Some(missing.clone()), None, window, cx);
            panel.select("a", window, cx);
        });
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.active_id(), Some("a"));
            assert!(
                panel.last_error().is_none(),
                "a previous launch must not publish after selecting another tab"
            );
        });
        panel.update_in(cx, |panel, window, cx| {
            panel.open(Some(missing), None, window, cx);
            panel.close("a", cx);
        });
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.active_id(), Some("b"));
            assert!(
                panel.last_error().is_none(),
                "a previous launch must not publish after closing a tab"
            );
        });
    }

    #[test]
    fn next_active_prefers_survivor_then_right_then_left() {
        let all = ids(&["a", "b", "c"]);
        assert_eq!(
            next_active_after_close(&all, "b", Some("a")),
            Some("a".into())
        );
        assert_eq!(
            next_active_after_close(&all, "b", Some("b")),
            Some("c".into())
        );
        assert_eq!(
            next_active_after_close(&all, "c", Some("c")),
            Some("b".into())
        );
        assert_eq!(next_active_after_close(&ids(&["a"]), "a", Some("a")), None);
        assert_eq!(next_active_after_close(&all, "zzz", Some("zzz")), None);
    }

    #[test]
    fn drawer_height_clamps_like_web() {
        use super::clamp_terminal_drawer_height as clamp;
        assert_eq!(clamp(300.0), 300.0);
        assert_eq!(clamp(10.0), 120.0);
        assert_eq!(clamp(5000.0), 800.0);
        assert_eq!(clamp(f32::NAN), 300.0);
    }
}
