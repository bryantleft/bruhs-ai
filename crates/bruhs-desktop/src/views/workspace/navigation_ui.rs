use super::*;
use bruhs_ui::zoom::px;

/// How far the sidebar toggle's glyph sits inside its ghost button.
pub(super) const PAGE_BAR_END_INSET_PX: f32 = (SIDEBAR_TRIGGER_PX - theme::ICON_PX) / 2.0;

/// Below this page width a page's top bar drops its secondary controls
/// and shows its actions as icons.
const PAGE_BAR_WORDS_WIDTH_PX: f32 = 760.0;
/// Below this the back button and the Folder menu are icons too.
const PAGE_BAR_ICONS_WIDTH_PX: f32 = 480.0;

/// How much of a page's top bar has room for words. The bar
/// always sits in the window's top bar: a wrapped second row misplaces
/// its trailing group in gpui, so it narrows instead.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum PageBarDensity {
    Icons,
    Compact,
    Full,
}

impl Workspace {
    pub(super) fn page_bar_density(&self) -> PageBarDensity {
        let width = self.page_width_css.get();
        if width < PAGE_BAR_ICONS_WIDTH_PX {
            PageBarDensity::Icons
        } else if width < PAGE_BAR_WORDS_WIDTH_PX {
            PageBarDensity::Compact
        } else {
            PageBarDensity::Full
        }
    }

    /// A top-bar button: words when there is room, else its icon with the
    /// words as tooltip and label.
    pub(super) fn page_bar_button(
        id: &'static str,
        variant: WebButtonVariant,
        icon: &'static str,
        text: &'static str,
        aria: &'static str,
        words: bool,
    ) -> bruhs_ui::press::Control {
        web_button(
            id,
            variant,
            if words {
                WebButtonSize::Small
            } else {
                WebButtonSize::IconSmall
            },
            ButtonState::Enabled,
        )
        .debug_selector(move || id.to_string())
        .aria_label(aria)
        .when(!words, |el| {
            el.tooltip(move |window, cx| bruhs_ui::tooltip::Tooltip::new(aria).build(window, cx))
        })
        .child(
            svg()
                .path(icon)
                .size(px(theme::ICON_XS_PX))
                .text_color(theme::rambutan_400()),
        )
        .when(words, |el| el.child(text))
    }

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
        let crumb_words = self.page_bar_density() > PageBarDensity::Icons;
        let chat_header = active_chat.map(|chat| {
            chat.update(cx, |chat, cx| {
                chat.header_in_workspace_bar = true;
                chat.header_crumb_words = crumb_words;
                chat.terminal_drawer_open = terminal_open;
                chat.render_header(cx)
            })
        });
        let chat_header =
            chat_header.or_else(|| self.linked_project_thread_header(crumb_words, cx));
        // A page's actions end in a filled button, whose edge shows, where
        // a thread's end in ghost icons. Inset it as far as the sidebar
        // toggle's glyph sits inside its ghost button, so both ends match.
        let page_bar = chat_header
            .is_none()
            .then(|| self.page_bar.borrow_mut().take())
            .flatten();
        let page_end_inset = page_bar.is_some().then_some(PAGE_BAR_END_INSET_PX);
        let chat_header = chat_header.or(page_bar);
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
            .when_some(page_end_inset, |el, inset| el.pr(px(12.0 + inset)))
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

#[cfg(test)]
mod tests {
    use super::super::performance_tests::fixture;
    use bruhs_models::AppView;

    #[gpui::test]
    fn a_page_bar_ends_as_far_in_as_it_starts(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.activate_sidebar_view(AppView::Calendar, window, cx);
        });
        cx.run_until_parked();
        let bar = cx
            .debug_bounds("desktop-workspace-navigation")
            .expect("the top bar");
        let toggle = cx
            .debug_bounds("desktop-sidebar-toggle")
            .expect("the sidebar toggle");
        let plan = cx
            .debug_bounds("desktop-calendar-new-event")
            .expect("New event, the bar's last control");
        // The toggle's glyph is centered in its ghost button.
        let glyph_left =
            toggle.left() + (toggle.size.width - gpui::px(crate::theme::ICON_PX)) / 2.0;
        let start = glyph_left - bar.left();
        assert_eq!(
            bar.right() - plan.right(),
            start,
            "bar {bar:?}, plan {plan:?}"
        );
    }
}
