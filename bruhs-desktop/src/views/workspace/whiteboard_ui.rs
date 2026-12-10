use super::navigation_ui::PageBarDensity;
use super::*;
use crate::views::whiteboard::catalog::{WhiteboardEvent, WhiteboardLibrary};
use bruhs_models::whiteboard::BoardLink;
use bruhs_ui::zoom::px;
impl Workspace {
    pub(super) fn whiteboard_request_project(
        &self,
        chat: &Entity<ChatView>,
        cx: &App,
    ) -> Option<String> {
        let thread = self
            .threads
            .iter()
            .find(|thread| thread.chat.entity_id() == chat.entity_id())?;
        let chat = chat.read(cx);
        if !chat.project_scoped && thread.project_name.is_empty() {
            return None;
        }
        chat.worktree_path
            .clone()
            .filter(|path| !path.is_empty())
            .or_else(|| (!chat.project_path.is_empty()).then(|| chat.project_path.clone()))
    }
    pub(super) fn whiteboard_project(&self, cx: &App) -> String {
        self.active_thread()
            .and_then(|thread| self.whiteboard_request_project(&thread.chat, cx))
            .or_else(|| self.recent_projects.first().map(|p| p.path.clone()))
            .unwrap_or_default()
    }

    pub(super) fn whiteboard_library(
        &mut self,
        project: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<WhiteboardLibrary> {
        if let Some(panel) = self.whiteboard_panels.get(&project) {
            return panel.clone();
        }
        let panel = cx.new(|cx| {
            let mut library = WhiteboardLibrary::new(project.clone(), None, window, cx);
            library.host_header();
            library
        });
        // The top bar shows the open board's title: redraw it when that or
        // the open board changes, not on every edit.
        self._subscriptions
            .push(cx.observe(&panel, |this, panel, cx| {
                let bar = {
                    let library = panel.read(cx);
                    (library.bar_title(cx), library.has_board())
                };
                if this.whiteboard_bar.as_ref() != Some(&bar) {
                    this.whiteboard_bar = Some(bar);
                    cx.notify();
                }
            }));
        self._subscriptions.push(cx.subscribe_in(
            &panel,
            window,
            |this, panel, event, window, cx| match event {
                WhiteboardEvent::OpenLink(link, project) => match link {
                    BoardLink::Thread { id } => {
                        this.select_thread_by_id(id, cx);
                        this.activate_sidebar_view(AppView::Chat, window, cx);
                    }
                    BoardLink::File {
                        path,
                        start_line,
                        end_line,
                    } => this.open_attached_file(
                        path.clone(),
                        format!("{path}:{start_line}–{end_line}"),
                        Some(project.clone()),
                        true,
                        cx,
                    ),
                    BoardLink::Task { id } => {
                        this.selected_work_item_id = Some(id.clone());
                        this.activate_sidebar_view(AppView::Tasks, window, cx);
                    }
                    BoardLink::Meeting { id } => this.activate_sidebar_view(
                        AppView::MeetingDetail {
                            meeting_id: id.clone(),
                        },
                        window,
                        cx,
                    ),
                    BoardLink::Person { id } => {
                        this.expanded_person_id = Some(id.clone());
                        this.activate_sidebar_view(AppView::People, window, cx);
                    }
                    BoardLink::Document { id } => this.activate_sidebar_view(
                        AppView::DocumentDetail {
                            document_id: id.clone(),
                        },
                        window,
                        cx,
                    ),
                    BoardLink::PullRequest { url } => cx.open_url(url),
                },
                WhiteboardEvent::UseProject(path) => {
                    this.use_whiteboard_folder(panel.clone(), path.clone(), window, cx)
                }
            },
        ));
        self.whiteboard_panels.insert(project, panel.clone());
        panel
    }
    /// Makes the folder chosen on Whiteboards the current project, so its
    /// boards show; an unusable folder is reported on the page.
    fn use_whiteboard_folder(
        &mut self,
        panel: Entity<WhiteboardLibrary>,
        path: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let path = path_to_string(&path);
        let resolve =
            cx.background_spawn(
                async move { project_picker_ui::canonical_project_location(&path, "") },
            );
        cx.spawn_in(window, async move |this, cx| {
            let location = resolve.await;
            let _ = this.update(cx, |this, cx| match location {
                Ok(project) => {
                    this.active_project = Some(project.clone());
                    this.remember_project(project, cx);
                    this.persist_and_notify(cx);
                }
                Err(error) => panel.update(cx, |library, cx| library.show_error(error, cx)),
            });
        })
        .detach();
    }
    pub(super) fn show_whiteboard(
        &mut self,
        create: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let project = self.whiteboard_project(cx);
        let panel = self.whiteboard_library(project, window, cx);
        if create {
            panel.update(cx, |panel, cx| panel.new_board(window, cx));
        }
        self.whiteboard_panel = Some(panel);
        self.activate_sidebar_view(AppView::Whiteboards { board_id: None }, window, cx);
    }

    /// The Whiteboards row in the window's top bar: the open board's title
    /// (or the library's) with its project folder, then the actions, which
    /// drop their words as the bar narrows so the row never wraps.
    pub(super) fn render_whiteboards_bar(&self, cx: &Context<'_, Self>) -> Div {
        let Some(panel) = self.whiteboard_panel.clone() else {
            return crate::views::page_header::page_header("Whiteboards", None);
        };
        let (title, folder, has_board, has_project) = {
            let library = panel.read(cx);
            let folder = std::path::Path::new(library.project())
                .file_name()
                .map(|name| SharedString::from(name.to_string_lossy().into_owned()));
            (
                library.bar_title(cx),
                folder,
                library.has_board(),
                !library.project().is_empty(),
            )
        };
        let density = self.page_bar_density();
        let full = density == PageBarDensity::Full;
        let library = |el: bruhs_ui::press::Control,
                       act: fn(
            &mut WhiteboardLibrary,
            &mut Window,
            &mut Context<'_, WhiteboardLibrary>,
        )| {
            let panel = panel.clone();
            on_press_view(el, cx, move |_this: &mut Self, window, cx| {
                panel.update(cx, |library, cx| act(library, window, cx));
            })
        };
        crate::views::page_header::page_header(title, folder).child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .when(has_board, |row| {
                    row.child(library(
                        Self::page_bar_button(
                            "desktop-whiteboard-all",
                            WebButtonVariant::Outline,
                            bruhs_ui::icons::ARROW_LEFT,
                            "All boards",
                            "All boards",
                            full,
                        ),
                        |library, _, cx| library.show_all(cx),
                    ))
                    .child(library(
                        Self::page_bar_button(
                            "desktop-whiteboard-file",
                            WebButtonVariant::Outline,
                            bruhs_ui::icons::FILE,
                            "File",
                            "Board file",
                            full,
                        ),
                        WhiteboardLibrary::show_files,
                    ))
                })
                // Boards need a folder; the page offers to choose one.
                .when(has_project, |row| {
                    row.child(library(
                        Self::page_bar_button(
                            "desktop-whiteboard-commands",
                            WebButtonVariant::Outline,
                            bruhs_ui::icons::COMMAND,
                            "Commands",
                            "Commands (⌘K)",
                            full,
                        )
                        .when(full, |el| {
                            el.gap(px(6.0)).child(bruhs_ui::kbd::shortcut("⌘K"))
                        }),
                        WhiteboardLibrary::show_commands,
                    ))
                    .child(library(
                        Self::page_bar_button(
                            "desktop-whiteboard-import",
                            WebButtonVariant::Outline,
                            bruhs_ui::icons::DOWNLOAD,
                            "Import",
                            "Import a board",
                            full,
                        ),
                        WhiteboardLibrary::import,
                    ))
                    .child(library(
                        Self::page_bar_button(
                            "desktop-whiteboard-new",
                            WebButtonVariant::Primary,
                            bruhs_ui::icons::PLUS,
                            "New board",
                            "New board",
                            density > PageBarDensity::Icons,
                        ),
                        WhiteboardLibrary::new_board,
                    ))
                }),
        )
    }
}
