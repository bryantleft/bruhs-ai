//! Sidebars for Knowledge and Life: the choice each page made with tabs,
//! as the app's list. While the sidebar is hidden or a drawer, the pages
//! keep their tabs.

use super::inbox_sidebar_ui::app_sidebar_row;
use super::sidebar_ui::SIDEBAR_CONTROLS_X_PADDING_PX;
use super::*;
use bruhs_models::models::ui::KnowledgeKindFilter;
use bruhs_ui::press::on_press_view;

const LIBRARY_SIDEBAR_GAP_PX: f32 = 2.0;

/// The list's frame: a scrolling navigation column, as Tasks' is.
fn sidebar_list(id: &'static str, aria: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .role(Role::Navigation)
        .aria_label(aria)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(px(SIDEBAR_CONTROLS_X_PADDING_PX))
        .pb_2()
        .flex()
        .flex_col()
        .gap(px(LIBRARY_SIDEBAR_GAP_PX))
}

impl Workspace {
    /// Knowledge's kinds, each with how many records it holds.
    pub(super) fn render_knowledge_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let documents = self.knowledge_documents.len();
        let sources = self.source_clips.len();
        let rows = KnowledgeKindFilter::ALL.into_iter().map(|kind| {
            let (icon, count) = match kind {
                KnowledgeKindFilter::All => (bruhs_ui::icons::BOOK_OPEN, documents + sources),
                KnowledgeKindFilter::Documents => (bruhs_ui::icons::FILE_TEXT, documents),
                KnowledgeKindFilter::Sources => (bruhs_ui::icons::BOOKMARK, sources),
            };
            on_press_view(
                app_sidebar_row(
                    format!("desktop-knowledge-sidebar-{}", kind.label()),
                    icon,
                    SharedString::from(kind.label()),
                    Some(count).filter(|count| *count > 0),
                    self.library_pages.knowledge_kind == kind,
                    None,
                ),
                cx,
                move |this, _window, cx| {
                    this.library_pages.knowledge_kind = kind;
                    this.library_pages
                        .knowledge_scroll
                        .set_offset(gpui::Point::default());
                    cx.notify();
                },
            )
        });
        sidebar_list("desktop-knowledge-sidebar", "Knowledge")
            .children(rows)
            .into_any_element()
    }

    /// Life's two sections.
    pub(super) fn render_life_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let rows = [
            (
                DesktopLifeTab::Finance,
                "finance",
                "Finance",
                bruhs_ui::icons::TRENDING_UP,
            ),
            (
                DesktopLifeTab::Health,
                "health",
                "Health",
                bruhs_ui::icons::ACTIVITY,
            ),
        ]
        .into_iter()
        .map(|(section, key, label, icon)| {
            on_press_view(
                app_sidebar_row(
                    format!("desktop-life-sidebar-{key}"),
                    icon,
                    SharedString::from(label),
                    None,
                    self.life_tab == section,
                    None,
                ),
                cx,
                move |this, _window, cx| {
                    this.life_tab = section;
                    cx.notify();
                },
            )
        });
        sidebar_list("desktop-life-sidebar", "Life")
            .children(rows)
            .into_any_element()
    }
}
