use super::*;
use bruhs_ui::zoom::px;

impl Workspace {
    /// The main column's unified 44px top bar: window drag area, sidebar
    /// toggle, and on the same row the active thread's breadcrumb and panel
    /// controls, or the page's title and actions.
    /// `sidebar_drawer`: the window is narrow enough that the sidebar opens
    /// as a drawer, so it is not docked beside this row.
    pub(super) fn render_workspace_navigation(
        &self,
        sidebar_drawer: bool,
        docked_sidebar_width: Pixels,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Stateful<Div> {
        let active_chat = (self.active_view == AppView::Chat)
            .then(|| self.active_thread().map(|thread| thread.chat.clone()))
            .flatten();
        let terminal_open = self.terminal_drawer_open;
        let chat_header = active_chat.map(|chat| {
            chat.update(cx, |chat, cx| {
                chat.header_in_workspace_bar = true;
                chat.terminal_drawer_open = terminal_open;
                chat.render_header(cx)
            })
        });
        let chat_header = chat_header
            .or_else(|| self.linked_project_thread_header(cx))
            .or_else(|| self.page_bar.borrow_mut().take());
        div()
            .id("workspace-navigation")
            .debug_selector(|| "desktop-workspace-navigation".to_string())
            .role(Role::Navigation)
            .aria_label("Workspace")
            .relative()
            .h(px(44.0))
            .flex_shrink_0()
            .px(px(12.0))
            .when(
                !cfg!(target_os = "macos") && (sidebar_drawer || !self.sidebar_visible),
                |el| el.pl(px(16.0)),
            )
            .when_some(Self::traffic_light_inset(window), |el, inset| {
                el.pl(px(12.0).max(inset - docked_sidebar_width))
            })
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .w_full()
                    .h(px(1.0))
                    .bg(theme::longan_800().opacity(0.5)),
            )
            .child(self.render_collapsed_sidebar_strip(cx))
            // Windows maps caption hitboxes to native window dragging, including
            // any buttons inside them. Give only the unused space that role.
            .when(chat_header.is_none(), |el| {
                el.child(
                    div()
                        .flex_1()
                        .h_full()
                        .window_control_area(WindowControlArea::Drag),
                )
            })
            .children(chat_header)
    }
}
