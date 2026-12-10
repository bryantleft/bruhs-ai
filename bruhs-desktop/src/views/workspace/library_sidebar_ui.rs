//! Sidebars for Knowledge, Life, Search, People, Agent workflows and Today:
//! the choice a page made with tabs, a filter, or a list of the page's
//! sections. While the sidebar is hidden or a drawer, the pages keep their
//! tabs.

use super::inbox_sidebar_ui::app_sidebar_row;
use super::sidebar_ui::SIDEBAR_CONTROLS_X_PADDING_PX;
use super::*;
use bruhs_models::models::ui::KnowledgeKindFilter;
use bruhs_ui::press::on_press_view;
use std::collections::HashMap;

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

/// The app a search hit belongs to: Search's sidebar narrows by these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchApp {
    Chat,
    Inbox,
    Tasks,
    Calendar,
    Meetings,
    Knowledge,
    People,
    Life,
}

impl SearchApp {
    pub(super) const ALL: [Self; 8] = [
        Self::Chat,
        Self::Inbox,
        Self::Tasks,
        Self::Calendar,
        Self::Meetings,
        Self::Knowledge,
        Self::People,
        Self::Life,
    ];

    pub(super) fn of(kind: bruhs_models::SearchKind) -> Self {
        use bruhs_models::SearchKind;
        match kind {
            SearchKind::Thread => Self::Chat,
            SearchKind::Conversation => Self::Inbox,
            SearchKind::Task | SearchKind::Project => Self::Tasks,
            SearchKind::Event | SearchKind::SchedulingLink => Self::Calendar,
            SearchKind::Meeting | SearchKind::MeetingNote | SearchKind::Transcript => {
                Self::Meetings
            }
            SearchKind::Document | SearchKind::Clip => Self::Knowledge,
            SearchKind::Person => Self::People,
            SearchKind::Finance | SearchKind::Health => Self::Life,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::Inbox => "Inbox",
            Self::Tasks => "Tasks",
            Self::Calendar => "Calendar",
            Self::Meetings => "Meetings",
            Self::Knowledge => "Knowledge",
            Self::People => "People",
            Self::Life => "Life",
        }
    }

    /// The app switcher's icon for the app.
    fn icon(self) -> &'static str {
        match self {
            Self::Chat => assets::MESSAGE_SQUARE_ICON_PATH,
            Self::Inbox => assets::INBOX_ICON_PATH,
            Self::Tasks => assets::LIST_CHECKS_ICON_PATH,
            Self::Calendar => assets::CALENDAR_ICON_PATH,
            Self::Meetings => assets::MIC_ICON_PATH,
            Self::Knowledge => assets::BOOK_OPEN_ICON_PATH,
            Self::People => assets::USERS_ICON_PATH,
            Self::Life => assets::LAYOUT_DASHBOARD_ICON_PATH,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Inbox => "inbox",
            Self::Tasks => "tasks",
            Self::Calendar => "calendar",
            Self::Meetings => "meetings",
            Self::Knowledge => "knowledge",
            Self::People => "people",
            Self::Life => "life",
        }
    }
}

impl Workspace {
    /// The Search page's hits: universal search, narrowed to the app chosen
    /// in the sidebar. The command bar's search is never narrowed.
    pub(super) fn search_page_hits(
        &self,
        query: &str,
        cx: &Context<'_, Self>,
    ) -> (usize, Vec<bruhs_models::SearchHit>) {
        let (indexed, mut hits) = self.universal_search(query, cx);
        if let Some(app) = self.search_app_filter {
            hits.retain(|hit| SearchApp::of(hit.document.kind) == app);
        }
        (indexed, hits)
    }

    /// Everything, then each app with how many hits the query found there.
    pub(super) fn render_search_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let query = self.search_query_input.read(cx).text().to_string();
        let hits = self.universal_search(&query, cx).1;
        let count = |app: Option<SearchApp>| {
            Some(
                hits.iter()
                    .filter(|hit| app.is_none_or(|app| SearchApp::of(hit.document.kind) == app))
                    .count(),
            )
            .filter(|count| *count > 0)
        };
        let row =
            |key: &'static str, icon: &'static str, label: &'static str, app: Option<SearchApp>| {
                on_press_view(
                    app_sidebar_row(
                        format!("desktop-search-sidebar-{key}"),
                        icon,
                        SharedString::from(label),
                        count(app),
                        self.search_app_filter == app,
                        None,
                    ),
                    cx,
                    move |this, _window, cx| {
                        this.search_app_filter = app;
                        this.search_selected = 0;
                        cx.notify();
                    },
                )
            };
        sidebar_list("desktop-search-sidebar", "Search")
            .child(row("all", bruhs_ui::icons::SEARCH, "Everything", None))
            .children(
                SearchApp::ALL
                    .into_iter()
                    .map(|app| row(app.key(), app.icon(), app.label(), Some(app))),
            )
            .into_any_element()
    }
}

/// Which people the People page lists, chosen in its sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PeopleFilter {
    #[default]
    All,
    Tracked,
    NotTracked,
    Voice,
}

impl PeopleFilter {
    const ALL: [Self; 4] = [Self::All, Self::Tracked, Self::NotTracked, Self::Voice];

    pub(super) fn keeps(self, person: &bruhs_models::PersonProfile) -> bool {
        match self {
            Self::All => true,
            Self::Tracked => person.tracked,
            Self::NotTracked => !person.tracked,
            Self::Voice => person.voice_embedding.is_some(),
        }
    }

    /// The words the person cards use for the same states.
    fn label(self) -> &'static str {
        match self {
            Self::All => "All people",
            Self::Tracked => "Tracked",
            Self::NotTracked => "Not tracked",
            Self::Voice => "Voice enrolled",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Tracked => "tracked",
            Self::NotTracked => "not-tracked",
            Self::Voice => "voice",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::All => assets::USERS_ICON_PATH,
            Self::Tracked => bruhs_ui::icons::EYE,
            Self::NotTracked => bruhs_ui::icons::IconName::EyeOff.path(),
            Self::Voice => assets::MIC_ICON_PATH,
        }
    }
}

impl Workspace {
    /// All people, then the ones tracked, not tracked and with a voice on
    /// file, each with how many there are.
    pub(super) fn render_people_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let hub = self.meetings_hub.read(cx);
        let rows = PeopleFilter::ALL.map(|filter| {
            let count = hub
                .people
                .iter()
                .filter(|person| filter.keeps(person))
                .count();
            on_press_view(
                app_sidebar_row(
                    format!("desktop-people-sidebar-{}", filter.key()),
                    filter.icon(),
                    SharedString::from(filter.label()),
                    Some(count).filter(|count| *count > 0),
                    self.people_filter == filter,
                    None,
                ),
                cx,
                move |this, _window, cx| {
                    this.people_filter = filter;
                    cx.notify();
                },
            )
        });
        sidebar_list("desktop-people-sidebar", "People")
            .children(rows)
            .into_any_element()
    }
}

/// Where each section of a long page sits, measured as it paints, so a
/// sidebar row can scroll to a card nested anywhere in the page's layout
/// (a scroll handle only reaches its direct children), and the sidebar can
/// mark the section in view.
///
/// Positions are from the top of the scrolled content, which scrolling
/// doesn't change, so the sidebar reads them right on the frame a scroll
/// re-renders it, before the page paints again.
#[derive(Clone, Default)]
pub(super) struct SectionAnchors {
    positions: Rc<RefCell<HashMap<&'static str, Pixels>>>,
    /// The section a row last scrolled to and the offset it set: it stays
    /// marked until the page moves, even when the page ends before that
    /// section can reach the top.
    jumped: Rc<Cell<Option<(&'static str, Pixels)>>>,
}

/// How far below the scroll's top edge a section lands.
const SECTION_JUMP_MARGIN_PX: f32 = 16.0;

impl SectionAnchors {
    /// `section`, measured under `key` inside `scroll`.
    pub(super) fn mark(
        &self,
        key: &'static str,
        scroll: &ScrollHandle,
        section: impl IntoElement,
    ) -> Div {
        div()
            .relative()
            .child(section)
            .child(self.anchor(key, scroll))
    }

    /// Measures its parent, which must be `relative`, under `key`: for a
    /// section that is itself a flex or grid item, where a wrapper would
    /// take its place in the layout.
    pub(super) fn anchor(&self, key: &'static str, scroll: &ScrollHandle) -> impl IntoElement {
        let positions = self.positions.clone();
        let scroll = scroll.clone();
        gpui::canvas(
            // The scroll container sets its bounds and offset before its
            // children prepaint.
            move |bounds, _window, _cx| {
                let content = bounds.top() - scroll.bounds().top() - scroll.offset().y;
                positions.borrow_mut().insert(key, content);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Scrolls `scroll` so the section under `key` sits at its top.
    pub(super) fn jump(&self, key: &'static str, scroll: &ScrollHandle) {
        let Some(content) = self.positions.borrow().get(key).copied() else {
            return;
        };
        let max = scroll.max_offset().y;
        let offset = scroll.offset();
        let target = (px(SECTION_JUMP_MARGIN_PX) - content)
            .min(gpui::px(0.0))
            .max(-max);
        scroll.set_offset(gpui::point(offset.x, target));
        self.jumped.set(Some((key, target)));
    }

    /// The section in view: the one a row just scrolled to, else the
    /// lowest of `keys` whose top has reached the top edge (the first when
    /// none has).
    pub(super) fn current(
        &self,
        keys: impl IntoIterator<Item = &'static str>,
        scroll: &ScrollHandle,
    ) -> Option<&'static str> {
        let offset = scroll.offset().y;
        if let Some((key, at)) = self.jumped.get() {
            if (at - offset).abs() < gpui::px(0.5) {
                return Some(key);
            }
            self.jumped.set(None);
        }
        let edge = -offset + px(SECTION_JUMP_MARGIN_PX) + gpui::px(1.0);
        let positions = self.positions.borrow();
        let mut first = None;
        let mut best: Option<(&'static str, Pixels)> = None;
        for key in keys {
            first = first.or(Some(key));
            let Some(&top) = positions.get(key) else {
                continue;
            };
            if top <= edge && best.is_none_or(|(_, best)| top > best) {
                best = Some((key, top));
            }
        }
        best.map(|(key, _)| key).or(first)
    }

    /// The section's top within the scrolled content.
    #[cfg(test)]
    pub(super) fn position(&self, key: &str) -> Option<Pixels> {
        self.positions.borrow().get(key).copied()
    }
}

/// Agent workflows' sections, in page order: (key, label, icon).
pub(super) const AUTOMATION_SECTIONS: [(&str, &str, &str); 7] = [
    ("mcp", "MCP connection", bruhs_ui::icons::PLUG),
    ("jobs", "Background jobs", bruhs_ui::icons::LAYERS),
    ("audit", "Audit timeline", bruhs_ui::icons::CLOCK),
    ("suggestions", "Local suggestions", assets::BRAIN_ICON_PATH),
    ("grants", "Capability grants", bruhs_ui::icons::KEY_ROUND),
    ("safety", "Safety contract", bruhs_ui::icons::SHIELD_CHECK),
    ("history", "Workflow history", bruhs_ui::icons::ROTATE_CCW),
];

impl Workspace {
    /// Agent workflows' sections; each scrolls the page to its card.
    pub(super) fn render_automations_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let current = self.automation_anchors.current(
            AUTOMATION_SECTIONS.map(|(key, _, _)| key),
            &self.automations_scroll,
        );
        let rows = AUTOMATION_SECTIONS.map(|(key, label, icon)| {
            on_press_view(
                app_sidebar_row(
                    format!("desktop-automations-sidebar-{key}"),
                    icon,
                    SharedString::from(label),
                    None,
                    current == Some(key),
                    None,
                ),
                cx,
                move |this, _window, cx| {
                    this.automation_anchors.jump(key, &this.automations_scroll);
                    cx.notify();
                },
            )
        });
        sidebar_list("desktop-automations-sidebar", "Agent workflows")
            .children(rows)
            .into_any_element()
    }
}

/// Today's sections, in page order: (title, icon). The title is also the
/// anchor's key.
const TODAY_SECTIONS: [(&str, &str); 6] = [
    ("Now & next", assets::CALENDAR_ICON_PATH),
    ("Focus queue", assets::LIST_CHECKS_ICON_PATH),
    ("Overdue", assets::ALERT_TRIANGLE_ICON_PATH),
    ("Waiting on", assets::CLOCK_ICON_PATH),
    ("Follow ups", bruhs_ui::icons::SEND),
    ("Decisions", assets::CHECK_ICON_PATH),
];

impl Workspace {
    /// Today's sections; each scrolls the page to its card.
    pub(super) fn render_today_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let current = self
            .today_anchors
            .current(TODAY_SECTIONS.map(|(title, _)| title), &self.today_scroll);
        let rows = TODAY_SECTIONS.map(|(title, icon)| {
            let key = title.to_lowercase().replace(" & ", "-").replace(' ', "-");
            on_press_view(
                app_sidebar_row(
                    format!("desktop-today-sidebar-{key}"),
                    icon,
                    SharedString::from(title),
                    None,
                    current == Some(title),
                    None,
                ),
                cx,
                move |this, _window, cx| {
                    this.today_anchors.jump(title, &this.today_scroll);
                    cx.notify();
                },
            )
        });
        sidebar_list("desktop-today-sidebar", "Today")
            .children(rows)
            .into_any_element()
    }
}
