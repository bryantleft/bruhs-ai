//! The thread sidebar:
//! brand header, one control row (search, filter projects, new
//! thread), three-line thread cards (project · title · branch + provider)
//! with the Settled fold, and the footer view switcher, in bruhs tokens.

use crate::views::theme_regions::ThemeRegion as _;
use bruhs_ui::input::{Input, InputEvent, InputState};
use bruhs_ui::scroll::ScrollableElement;
use bruhs_ui::zoom::px;
use bruhs_ui::ActiveTheme;
use gpui::prelude::*;
use gpui::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

mod card_hover;
mod drag;
mod menu_popover;
mod project_filter;
pub(super) use project_filter::{
    project_dropdown_results, project_dropdown_row, project_dropdown_surface, ProjectFilterMenu,
};
mod viewport;
pub(super) use drag::SidebarDrag;
pub(super) use viewport::SidebarViewport;

pub(super) struct SidebarRename {
    id: String,
    input: Entity<InputState>,
    return_focus: FocusHandle,
    _subscription: Subscription,
}

use super::project_art::ProjectMark;
use super::{
    element_key, is_web_button_activation_key, keybindings_ui, provider_mark, redraw_on_edit,
    threads_ui, DesktopThread, FocusCommandBar, KeyDownEvent, OpenSettings, PalettePickerPage,
    SidebarSection, Workspace, WORKSPACE_SIDEBAR_BORDER_OPACITY,
};
use crate::views::sidebar_order::relative_age;
use crate::{assets, theme};
use bruhs_models::logic::menu::menu_step;
use bruhs_models::logic::sidebar::{
    is_thread_delete_key, is_thread_menu_key, snooze_presets, SnoozeWhen, ThreadMenuEntry,
    ThreadMenuFacts,
};
use bruhs_models::num::ToIntSaturating;
use bruhs_models::{AppView, EpochMs};
use bruhs_ui::press::on_press_view;
use bruhs_ui::tooltip::Tooltip;

/// Shared app drawer width.
pub const SIDEBAR_WIDTH_PX: f32 = 248.0;
/// Web `@keyframes bruhs-status-pulse`: two seconds, full opacity to 40%,
/// 0.45 from 50% to 90%, then back.
const STATUS_PULSE_PERIOD_MS: u64 = 2000;
const STATUS_PULSE_DIM_OPACITY: f32 = 0.45;

/// The Working mark's opacity `progress` (0..1) through one pulse.
fn status_pulse_opacity(progress: f32) -> f32 {
    let fade = |from: f32, to: f32, at: f32| from + (to - from) * at.clamp(0.0, 1.0);
    match progress {
        p if p < 0.4 => 1.0,
        p if p < 0.5 => fade(1.0, STATUS_PULSE_DIM_OPACITY, (p - 0.4) / 0.1),
        p if p < 0.9 => STATUS_PULSE_DIM_OPACITY,
        p => fade(STATUS_PULSE_DIM_OPACITY, 1.0, (p - 0.9) / 0.1),
    }
}
const SIDEBAR_HEADER_GAP_PX: f32 = 8.0;
const SIDEBAR_BRAND_ROW_HEIGHT_PX: f32 = theme::APP_HEADER_HEIGHT_PX;
const SIDEBAR_BRAND_LOGO_PX: f32 = 20.0;

#[derive(IntoElement)]
pub(super) struct BrandLogo(pub(super) Pixels);

impl RenderOnce for BrandLogo {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let image = match brand_logo_image(self.0, window.scale_factor(), cx) {
            Some(image) => img(image),
            None => img(assets::BRAND_LOGO_PATH),
        };
        image.size(self.0).flex_shrink_0()
    }
}

type BrandLogoCache = Option<(ParsedSvg, Vec<(i32, Arc<RenderImage>)>)>;

/// Rasterize `bruhs.svg` at its exact display pixel size so Metal never
/// downsamples the fine halftone dot grid without mipmaps (which causes Moiré).
fn brand_logo_image(size_px: Pixels, scale_factor: f32, cx: &App) -> Option<Arc<RenderImage>> {
    thread_local! {
        static CACHE: RefCell<BrandLogoCache> =
            const { RefCell::new(None) };
    }
    let device_px = (f32::from(size_px) * scale_factor)
        .round()
        .to_i32_saturating()
        .max(1);
    CACHE.with(|slot| {
        let mut guard = slot.borrow_mut();
        let (parsed, entries) = match guard.as_mut() {
            Some(pair) => pair,
            None => {
                let parsed = cx.svg_renderer().parse_svg(assets::BRAND_LOGO_BYTES).ok()?;
                guard.insert((parsed, Vec::new()))
            }
        };
        if let Some((_, image)) = entries.iter().find(|(side, _)| *side == device_px) {
            return Some(Arc::clone(image));
        }
        let side = DevicePixels(device_px);
        let image = cx
            .svg_renderer()
            .render_parsed(parsed, SvgSize::ExactSize(size(side, side)))
            .ok()?;
        if entries.len() >= 8 {
            entries.remove(0);
        }
        entries.push((device_px, Arc::clone(&image)));
        Some(image)
    })
}
const SIDEBAR_BRAND_TEXT_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
pub(super) const SIDEBAR_CONTROLS_X_PADDING_PX: f32 = 8.0;
const SIDEBAR_CONTROLS_BOTTOM_PADDING_PX: f32 = 8.0;
pub(super) const SIDEBAR_CONTROLS_GAP_PX: f32 = 4.0;
const SIDEBAR_SEARCH_HEIGHT_PX: f32 = theme::CONTROL_PX;
const SIDEBAR_SEARCH_TEXT_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
pub(super) const SIDEBAR_ICON_BUTTON_PX: f32 = theme::CONTROL_PX;
const SIDEBAR_LABEL_TEXT_PX: f32 = 12.0;
/// Icons inside controls: buttons, the search field, fold headers, card
/// actions and the footer.
const SIDEBAR_ICON_PX: f32 = theme::ICON_PX;
/// Small icons beside a card's 12px text.
const SIDEBAR_SMALL_ICON_PX: f32 = theme::ICON_INLINE_SM_PX;
const SIDEBAR_RADIUS_GRAPE_PX: f32 = 8.0;
const SIDEBAR_RADIUS_LYCHEE_PX: f32 = 14.0;
const SIDEBAR_RADIUS_SEED_PX: f32 = 4.0;
const SIDEBAR_LIST_X_PADDING_PX: f32 = SIDEBAR_CONTROLS_X_PADDING_PX;
/// Right padding of the thread list: the scrollbar's thumb sits in it with a
/// 2px gap before the cards.
pub(super) const SIDEBAR_LIST_SCROLLBAR_PADDING_PX: f32 =
    bruhs_ui::scroll::SCROLLBAR_REACH_PX + 2.0;
const SIDEBAR_LIST_BOTTOM_PADDING_PX: f32 = 8.0;
const SIDEBAR_LIST_GAP_PX: f32 = 4.0;
const SIDEBAR_EMPTY_Y_PADDING_PX: f32 = 24.0;
pub(super) const SIDEBAR_CARD_X_PADDING_PX: f32 = 10.0;
const SIDEBAR_CARD_Y_PADDING_PX: f32 = 10.0;
const SIDEBAR_CARD_LINE_HEIGHT_PX: f32 = 20.0;
const SIDEBAR_CARD_LINE_GAP_PX: f32 = 4.0;
const SIDEBAR_CARD_META_HEIGHT_PX: f32 = 16.0;
/// Web: `max-w-24` on the role name.
const SIDEBAR_CARD_ROLE_MAX_WIDTH_PX: f32 = 96.0;
const SIDEBAR_CARD_MODEL_MAX_WIDTH_PX: f32 = 138.0;
const SIDEBAR_CARD_MODEL_GAP_PX: f32 = 4.0;
const SIDEBAR_CARD_TITLE_TEXT_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
const SIDEBAR_CARD_ROW_GAP_PX: f32 = 6.0;
const SIDEBAR_CARD_DOT_PX: f32 = 9.0;
const SIDEBAR_CARD_DELETE_PX: f32 = theme::CONTROL_XS_PX;
const SIDEBAR_CARD_DELETE_INSET_PX: f32 = 8.0;
const SIDEBAR_CARD_SETTLE_LABEL: &str = "Settle";
const SIDEBAR_CARD_SETTLE_ICON_GAP_PX: f32 = 4.0;
const SIDEBAR_CARD_SETTLE_X_PADDING_PX: f32 = 8.0;
const SIDEBAR_CARD_QUICK_GAP_PX: f32 = 2.0;
/// Web `right-2`: the actions button sits in the card's top right corner.
const SIDEBAR_CARD_MENU_RIGHT_PX: f32 = SIDEBAR_CARD_DELETE_INSET_PX;

#[derive(Clone)]
struct CardModel {
    id: String,
    handoff: bool,
    handoff_from: Option<String>,
    chat: Entity<super::ChatView>,
}

impl CardModel {
    fn description(&self, cx: &App) -> String {
        let mut description = bruhs_models::agent::model_label(&self.id);
        if let Some(from) = &self.handoff_from {
            description.push_str("\nHandoff parent model: ");
            description.push_str(&bruhs_models::agent::model_label(from));
        } else if self.handoff {
            description.push_str("\nHandoff thread");
        }
        let mut seen = std::collections::HashSet::from([self.id.as_str()]);
        for model in self
            .chat
            .read(cx)
            .messages
            .iter()
            .rev()
            .filter(|message| message.role == super::MessageRole::Assistant)
            .filter_map(|message| message.model.as_deref())
            .filter(|model| seen.insert(*model))
            .take(8)
        {
            description.push_str("\nEarlier model: ");
            description.push_str(&bruhs_models::agent::model_label(model));
        }
        description
    }

    fn render(&self, available: Pixels, window: &Window, cx: &App) -> AnyElement {
        let label = bruhs_models::agent::model_label(&self.id);
        let compact_label = label.strip_prefix("Claude ").unwrap_or(&label).to_owned();
        let label_width = sidebar_meta_text_width(&compact_label, window)
            + px(assets::PROVIDER_LOGO_SIZE_PX + SIDEBAR_CARD_MODEL_GAP_PX);
        let show_label = label_width <= available.min(px(SIDEBAR_CARD_MODEL_MAX_WIDTH_PX));
        let provider = bruhs_models::agent::AgentProvider::for_model(&self.id);
        div()
            .id("sidebar-card-model")
            .debug_selector(|| "desktop-thread-card-model".to_string())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(SIDEBAR_CARD_MODEL_GAP_PX))
            .aria_label(format!("Model {label}"))
            .child(provider_mark(provider, cx))
            .when(show_label, |el| {
                el.child(
                    div()
                        .debug_selector(|| "desktop-thread-card-model-name".to_string())
                        .whitespace_nowrap()
                        .child(compact_label),
                )
            })
            .into_any_element()
    }
}

fn sidebar_meta_text_width(text: &str, window: &Window) -> Pixels {
    let text = text.lines().next().unwrap_or_default();
    window
        .text_system()
        .layout_line(
            text,
            px(SIDEBAR_LABEL_TEXT_PX),
            &[TextRun {
                len: text.len(),
                font: font(theme::UI_SMALL_FONT_FAMILY),
                ..Default::default()
            }],
            None,
        )
        .width
}

fn card_model_id<'a>(thread: &'a DesktopThread, chat: &'a super::ChatView) -> &'a str {
    if chat.messages.is_empty() {
        &chat.model_id
    } else {
        chat.messages
            .iter()
            .rev()
            .filter(|message| message.role == super::MessageRole::Assistant)
            .find_map(|message| message.model.as_deref())
            .unwrap_or(&thread.model_id)
    }
}

#[derive(Clone)]
struct CardIdentity {
    project: SharedString,
    mark: ProjectMark,
    title: SharedString,
    branch: Option<String>,
    role: Option<String>,
    model: CardModel,
    has_meta: bool,
}

impl CardIdentity {
    fn project_line(&self) -> Div {
        div()
            .h(px(SIDEBAR_CARD_LINE_HEIGHT_PX))
            .flex()
            .items_center()
            .gap(px(SIDEBAR_CARD_ROW_GAP_PX))
            .text_size(px(SIDEBAR_LABEL_TEXT_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_500())
            .child(self.mark.render(14.))
    }

    fn meta_line(
        &self,
        card_width: Pixels,
        pull: Option<String>,
        debug_key: u64,
        window: &Window,
        cx: &App,
    ) -> Div {
        let gap = px(SIDEBAR_CARD_ROW_GAP_PX);
        let branch_width = self
            .branch
            .as_ref()
            .map_or(px(0.), |branch| sidebar_meta_text_width(branch, window));
        let role_width = self.role.as_ref().map_or(px(0.), |role| {
            sidebar_meta_text_width(role, window).min(px(SIDEBAR_CARD_ROLE_MAX_WIDTH_PX)) + gap
        });
        let pull_width = pull
            .as_ref()
            .map_or(px(0.), |pull| sidebar_meta_text_width(pull, window) + gap);
        let model_space = card_width
            - px(2.0 * SIDEBAR_CARD_X_PADDING_PX)
            - gpui::px(2.0)
            - branch_width
            - role_width
            - pull_width
            - gap;
        div()
            .h(px(SIDEBAR_CARD_META_HEIGHT_PX))
            .flex()
            .items_center()
            .gap(gap)
            .text_size(px(SIDEBAR_LABEL_TEXT_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_500())
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .when_some(self.branch.clone(), |el, branch| {
                        el.debug_selector(move || format!("desktop-thread-card-branch-{debug_key}"))
                            .truncate()
                            .child(branch)
                    }),
            )
            .when_some(self.role.clone(), |el, role| {
                el.child(
                    div()
                        .debug_selector(move || format!("desktop-thread-card-role-{debug_key}"))
                        .flex_shrink_0()
                        .max_w(px(SIDEBAR_CARD_ROLE_MAX_WIDTH_PX))
                        .truncate()
                        .text_color(theme::rambutan_400())
                        .child(role),
                )
            })
            .children(pull.map(|pull| div().flex_none().child(pull)))
            .child(self.model.render(model_space, window, cx))
    }
}
/// Web thread menu: `w-52`.
const THREAD_MENU_WIDTH_PX: f32 = 208.0;
/// Thread menu rows: shadcn `DropdownMenuItem` (32px, `px-2`).
const THREAD_MENU_ROW_PX: f32 = theme::CONTROL_PX;
const THREAD_MENU_ROW_X_PADDING_PX: f32 = 8.0;
/// Focus slots: one per `ThreadMenuItem`.
pub(super) const THREAD_MENU_MAX_ITEMS: usize =
    ThreadMenuItem::ALL.len() + super::snooze_options::MAX_OPTIONS;
const SIDEBAR_SETTLED_TOP_PADDING_PX: f32 = 8.0;
pub(super) const SIDEBAR_SEARCH_INSET_PX: f32 = 8.0;
/// Match the search glyph's leading edge inside a 1px focus border.
pub(super) const SIDEBAR_SECTION_LABEL_INSET_PX: f32 = SIDEBAR_SEARCH_INSET_PX - 1.0;
const SIDEBAR_FOOTER_PADDING_PX: f32 = 8.0;
/// Footer Apps popover width: aligns flush inside the 248px sidebar (`248 - 16`).
const SIDEBAR_APPS_MENU_WIDTH_PX: f32 = 232.0;
const SIDEBAR_APPS_ROW_PX: f32 = 30.0;
const SIDEBAR_APPS_CHEVRON_PX: f32 = 12.0;
const SIDEBAR_APPS_CHECK_PX: f32 = 13.0;
/// Number of views listed inside the footer's Apps popover.
pub(super) const SIDEBAR_APPS_ITEM_COUNT: usize = SIDEBAR_APP_SPECS.len();
/// Agent workflows' unread count pill (`h-[16px] min-w-[16px] px-1 text-[11px]`).
const SIDEBAR_BADGE_HEIGHT_PX: f32 = 16.0;
const SIDEBAR_BADGE_X_PADDING_PX: f32 = 4.0;
const SIDEBAR_BADGE_TEXT_PX: f32 = 11.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarAppGroup {
    Workspace,
    ToolsAndAgents,
}

#[derive(Clone, Copy)]
struct SidebarAppSpec {
    slot: usize,
    group: SidebarAppGroup,
    label: &'static str,
    icon_path: &'static str,
    selector: &'static str,
}

impl SidebarAppSpec {
    /// Slots follow the menu's order: the arrow keys step through them.
    fn view(self) -> AppView {
        match self.slot {
            0 => AppView::Chat,
            1 => AppView::Today,
            2 => AppView::Inbox,
            3 => AppView::Tasks,
            4 => AppView::Calendar,
            5 => AppView::Meetings,
            6 => AppView::Knowledge,
            7 => AppView::People,
            8 => AppView::Life,
            9 => AppView::Whiteboards { board_id: None },
            10 => AppView::Crew,
            11 => AppView::Terminal,
            12 => AppView::Workbench,
            _ => AppView::Automations,
        }
    }

    fn is_automations(self) -> bool {
        self.slot == 13
    }
}

const SIDEBAR_APP_SPECS: [SidebarAppSpec; 14] = [
    SidebarAppSpec {
        slot: 0,
        group: SidebarAppGroup::Workspace,
        label: "Chat",
        icon_path: assets::MESSAGE_SQUARE_ICON_PATH,
        selector: "desktop-sidebar-nav-chat",
    },
    SidebarAppSpec {
        slot: 1,
        group: SidebarAppGroup::Workspace,
        label: "Today",
        icon_path: assets::SUN_ICON_PATH,
        selector: "desktop-sidebar-nav-today",
    },
    SidebarAppSpec {
        slot: 2,
        group: SidebarAppGroup::Workspace,
        label: "Inbox",
        icon_path: assets::INBOX_ICON_PATH,
        selector: "desktop-sidebar-nav-inbox",
    },
    SidebarAppSpec {
        slot: 3,
        group: SidebarAppGroup::Workspace,
        label: "Tasks",
        icon_path: assets::LIST_CHECKS_ICON_PATH,
        selector: "desktop-sidebar-nav-tasks",
    },
    SidebarAppSpec {
        slot: 4,
        group: SidebarAppGroup::Workspace,
        label: "Calendar",
        icon_path: assets::CALENDAR_ICON_PATH,
        selector: "desktop-sidebar-nav-calendar",
    },
    SidebarAppSpec {
        slot: 5,
        group: SidebarAppGroup::Workspace,
        label: "Meetings",
        icon_path: assets::MIC_ICON_PATH,
        selector: "desktop-sidebar-nav-meetings",
    },
    SidebarAppSpec {
        slot: 6,
        group: SidebarAppGroup::Workspace,
        label: "Knowledge",
        icon_path: assets::BOOK_OPEN_ICON_PATH,
        selector: "desktop-sidebar-nav-knowledge",
    },
    SidebarAppSpec {
        slot: 7,
        group: SidebarAppGroup::Workspace,
        label: "People",
        icon_path: assets::USERS_ICON_PATH,
        selector: "desktop-sidebar-nav-people",
    },
    SidebarAppSpec {
        slot: 8,
        group: SidebarAppGroup::Workspace,
        label: "Life",
        icon_path: assets::LAYOUT_DASHBOARD_ICON_PATH,
        selector: "desktop-sidebar-nav-life",
    },
    SidebarAppSpec {
        slot: 9,
        group: SidebarAppGroup::Workspace,
        label: "Whiteboards",
        icon_path: assets::SQUARE_PEN_ICON_PATH,
        selector: "desktop-sidebar-nav-whiteboards",
    },
    SidebarAppSpec {
        slot: 10,
        group: SidebarAppGroup::ToolsAndAgents,
        label: "Crew",
        icon_path: assets::BOT_ICON_PATH,
        selector: "desktop-sidebar-nav-crew",
    },
    SidebarAppSpec {
        slot: 11,
        group: SidebarAppGroup::ToolsAndAgents,
        label: "Terminal",
        icon_path: assets::TOOL_TERMINAL_ICON_PATH,
        selector: "desktop-sidebar-nav-terminal",
    },
    SidebarAppSpec {
        slot: 12,
        group: SidebarAppGroup::ToolsAndAgents,
        label: "Workbench",
        icon_path: assets::WRENCH_ICON_PATH,
        selector: "desktop-sidebar-nav-workbench",
    },
    SidebarAppSpec {
        slot: 13,
        group: SidebarAppGroup::ToolsAndAgents,
        label: "Agent workflows",
        icon_path: bruhs_ui::icons::ZAP,
        selector: "desktop-sidebar-nav-agent-workflows",
    },
];
const RING_WHITE_10: f32 = 0.10;

pub const SIDEBAR_BRAND_LABEL: &str = "bruhs";
pub const SIDEBAR_SEARCH_PLACEHOLDER: &str = "Search";
/// A card's project line for a thread without a project.
pub const SIDEBAR_NO_PROJECT_LABEL: &str = "No project";
pub const SIDEBAR_EMPTY_LABEL: &str = "No threads yet.";
/// Under [`SIDEBAR_EMPTY_LABEL`]: the shortcut, as caps, then what it does.
pub const SIDEBAR_EMPTY_HINT: &str = "⌘⇧O to start one";
pub const SIDEBAR_NO_MATCH_LABEL: &str = "No threads match.";
pub const SIDEBAR_NEW_THREAD_LABEL: &str = "New thread (⌘⇧O)";
const SIDEBAR_NEW_PROJECT_LABEL: &str = "Filter threads by project";

/// The list the sidebar shows: Chat's threads, the Crew's bruhs and rooms,
/// Inbox's views and accounts, Calendar's month and calendars, Tasks'
/// projects, Meetings' coming up, views and folders, or, for every other
/// app, nothing but the agents' status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarMode {
    Chat,
    Crew,
    Inbox,
    Calendar,
    Tasks,
    Meetings,
    Knowledge,
    Life,
    Search,
    People,
    Automations,
    Today,
    Other,
}

/// What the agents are doing, for an app that does not show the threads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct AgentActivity {
    pub working: usize,
    pub waiting: usize,
    pub first_waiting: Option<String>,
}

impl AgentActivity {
    /// `1 needs you, 2 working`, or `None` when no agent is at work.
    pub fn label(&self) -> Option<String> {
        let waiting = (self.waiting > 0).then(|| format!("{} needs you", self.waiting));
        let working = (self.working > 0).then(|| format!("{} working", self.working));
        match (waiting, working) {
            (None, None) => None,
            (Some(one), None) | (None, Some(one)) => Some(one),
            (Some(waiting), Some(working)) => Some(format!("{waiting}, {working}")),
        }
    }
}

/// What a card shows at its right edge instead of the age.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardStatus {
    Working,
    Approval,
    Unread,
    Idle,
}

/// Sidebar search: a case-insensitive match on the title or the project
/// name, so typing a project's name lists its threads.
pub fn thread_matches(project_name: &str, title: &str, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || title.to_lowercase().contains(&q) || project_name.to_lowercase().contains(&q)
}

fn icon(path: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(path)
        .size(px(size))
        .text_color(color)
        .flex_shrink_0()
}

/// What a thread menu row runs, given the thread id.
type ThreadMenuAction = Rc<dyn Fn(&mut Workspace, &str, &mut Window, &mut Context<'_, Workspace>)>;

/// Box a thread menu row's action (gives the closure its signature).
fn menu_action(
    action: impl Fn(&mut Workspace, &str, &mut Window, &mut Context<'_, Workspace>) + 'static,
) -> ThreadMenuAction {
    Rc::new(action)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ThreadMenuPage {
    Actions,
    Snooze,
    QuickSnooze,
}

enum ThreadMenuRow {
    Action(ThreadMenuEntry),
    Snooze,
    Back,
    Messaging,
    Preset(usize, super::snooze_options::Choice),
}

/// Each action has a stable focus slot across menu pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThreadMenuItem {
    Pin,
    Settle,
    Wake,
    UserSnooze(usize),
    InAnHour,
    LaterToday,
    Tomorrow,
    NextWeek,
    Regenerate,
    Discard,
    Archive,
    Delete,
    Custom,
    ProjectSettings,
    Rename,
    Snooze,
    Back,
    Messaging,
}

impl ThreadMenuItem {
    const ALL: [Self; 17] = [
        Self::Pin,
        Self::Settle,
        Self::Wake,
        Self::InAnHour,
        Self::LaterToday,
        Self::Tomorrow,
        Self::NextWeek,
        Self::Regenerate,
        Self::Discard,
        Self::Custom,
        Self::Archive,
        Self::Delete,
        Self::ProjectSettings,
        Self::Rename,
        Self::Snooze,
        Self::Back,
        Self::Messaging,
    ];

    /// The slot for a shared menu row. Separators have none.
    fn for_entry(entry: &ThreadMenuEntry) -> Option<Self> {
        Some(match entry {
            ThreadMenuEntry::Pin { .. } => Self::Pin,
            ThreadMenuEntry::Settle { .. } => Self::Settle,
            ThreadMenuEntry::Wake => Self::Wake,
            ThreadMenuEntry::Snooze(preset) => match preset.when {
                SnoozeWhen::InAnHour => Self::InAnHour,
                SnoozeWhen::LaterToday => Self::LaterToday,
                SnoozeWhen::Tomorrow => Self::Tomorrow,
                SnoozeWhen::NextWeek => Self::NextWeek,
            },
            ThreadMenuEntry::SnoozeCustom => Self::Custom,
            ThreadMenuEntry::ProjectSettings => Self::ProjectSettings,
            ThreadMenuEntry::Rename => Self::Rename,
            ThreadMenuEntry::RegenerateTitle { .. } => Self::Regenerate,
            ThreadMenuEntry::DiscardDraft => Self::Discard,
            ThreadMenuEntry::Archive { .. } => Self::Archive,
            ThreadMenuEntry::Delete => Self::Delete,
            ThreadMenuEntry::Separator => return None,
        })
    }

    /// Index into `Workspace::thread_menu_items`.
    fn slot(self) -> usize {
        if let Self::UserSnooze(index) = self {
            return Self::ALL.len() + index;
        }
        Self::ALL
            .iter()
            .position(|item| *item == self)
            .unwrap_or_default()
    }

    fn icon_path(self) -> Option<&'static str> {
        use bruhs_ui::icons;

        Some(match self {
            Self::Pin => icons::PIN,
            Self::Settle => icons::CHECK,
            Self::Wake => icons::SUN,
            Self::Snooze => icons::CLOCK,
            Self::Back => icons::CHEVRON_LEFT,
            Self::Messaging => icons::MESSAGE_SQUARE,
            Self::Rename => icons::PENCIL,
            Self::ProjectSettings => icons::SETTINGS,
            Self::Regenerate => icons::REFRESH,
            Self::Discard => icons::CLOSE,
            Self::Archive => icons::ARCHIVE,
            Self::Delete => icons::IconName::Trash.path(),
            Self::Custom => icons::CALENDAR,
            Self::InAnHour
            | Self::LaterToday
            | Self::Tomorrow
            | Self::NextWeek
            | Self::UserSnooze(_) => return None,
        })
    }

    /// Element id and debug selector.
    fn id(self) -> &'static str {
        match self {
            Self::UserSnooze(i) => [
                "desktop-thread-snooze-0",
                "desktop-thread-snooze-1",
                "desktop-thread-snooze-2",
                "desktop-thread-snooze-3",
                "desktop-thread-snooze-4",
                "desktop-thread-snooze-5",
                "desktop-thread-snooze-6",
                "desktop-thread-snooze-7",
            ][i],
            Self::Archive => "desktop-thread-menu-archive",
            Self::Delete => "desktop-thread-menu-delete",
            Self::Pin => "desktop-thread-menu-pin",
            Self::Settle => "desktop-thread-menu-settle",
            Self::Wake => "desktop-thread-menu-wake",
            Self::InAnHour => "desktop-thread-menu-hour",
            Self::LaterToday => "desktop-thread-menu-later",
            Self::Tomorrow => "desktop-thread-menu-tomorrow",
            Self::NextWeek => "desktop-thread-menu-next-week",
            Self::Regenerate => "desktop-thread-menu-regenerate",
            Self::Discard => "desktop-thread-menu-discard",
            Self::Custom => "desktop-thread-menu-custom",
            Self::ProjectSettings => "desktop-thread-menu-project-settings",
            Self::Rename => "desktop-thread-menu-rename",
            Self::Snooze => "desktop-thread-menu-snooze",
            Self::Back => "desktop-thread-menu-back",
            Self::Messaging => "desktop-thread-menu-messaging",
        }
    }
}

/// What choosing `entry` does to thread `id`. Snooze times count from the
/// click, not from when the menu opened.
fn thread_menu_action(entry: ThreadMenuEntry) -> ThreadMenuAction {
    match entry {
        ThreadMenuEntry::Pin { .. } => menu_action(|this, id, _, cx| {
            this.toggle_pinned_by_id(id, cx);
        }),
        ThreadMenuEntry::Settle { .. } => menu_action(|this, id, _window, cx| {
            this.toggle_settled_by_id(id, cx);
        }),
        ThreadMenuEntry::Wake => {
            menu_action(|this, id, _window, cx| this.wake_thread_by_id(id, cx))
        }
        ThreadMenuEntry::Snooze(preset) => menu_action(move |this, id, _window, cx| {
            let now = EpochMs::now().as_millis();
            let until = snooze_presets(now, threads_ui::utc_offset_minutes_east())
                .into_iter()
                .find(|fresh| fresh.when == preset.when)
                .map(|fresh| fresh.until_ms);
            if let Some(until) = until {
                this.snooze_thread_by_id(id, until, cx);
            }
        }),
        ThreadMenuEntry::SnoozeCustom => {
            menu_action(|this, id, window, cx| this.open_snooze_custom(id, window, cx))
        }
        ThreadMenuEntry::ProjectSettings => menu_action(|this, id, window, cx| {
            if let Some(thread) = this.threads.iter().find(|thread| thread.id == id) {
                let scope = thread.chat.read(cx).settings_project_path().to_owned();
                this.open_project_settings(scope, window, cx);
            }
        }),
        ThreadMenuEntry::Rename => {
            menu_action(|this, id, window, cx| this.start_sidebar_rename(id, window, cx))
        }
        ThreadMenuEntry::RegenerateTitle { .. } => {
            menu_action(|this, id, _window, cx| this.regenerate_title_by_id(id, cx))
        }
        ThreadMenuEntry::DiscardDraft => {
            menu_action(|this, _id, window, cx| this.discard_active_draft(window, cx))
        }
        ThreadMenuEntry::Archive { .. } => {
            menu_action(|this, id, _, cx| this.archive_thread(id, cx))
        }
        ThreadMenuEntry::Delete => {
            menu_action(|this, id, window, cx| this.request_thread_delete(id, window, cx))
        }
        ThreadMenuEntry::Separator => menu_action(|_this, _id, _window, _cx| {}),
    }
}

/// Hairline between thread menu groups (web: `my-1 h-px bg-white/10`).
fn thread_menu_separator() -> AnyElement {
    div()
        .my_1()
        .h(px(1.0))
        .flex_shrink_0()
        .bg(gpui::white().opacity(RING_WHITE_10))
        .into_any_element()
}

impl Workspace {
    fn card_has_meta(&self, thread: &DesktopThread, cx: &App) -> bool {
        let chat = thread.chat.read(cx);
        thread.branch.is_some()
            || !chat.messages.is_empty()
            || chat.role.is_some()
            || matches!(
                self.thread_origins.get(&thread.id),
                Some(super::thread_details::Origin::Handoff(_))
            )
    }

    fn card_identity(&self, thread: &DesktopThread, cx: &Context<'_, Self>) -> CardIdentity {
        let chat = thread.chat.read(cx);
        let scope = chat.settings_project_path();
        let (project, mark) = if chat.scratch_folder().is_some() {
            ("Scratch".into(), ProjectMark::Folder)
        } else if thread.project_name.is_empty() {
            (SIDEBAR_NO_PROJECT_LABEL.into(), ProjectMark::Folder)
        } else {
            let name = self
                .project_list
                .title(scope)
                .unwrap_or(&thread.project_name);
            (name.into(), self.project_mark(scope, name, cx))
        };
        let (handoff, handoff_from) = match self.thread_origins.get(&thread.id) {
            Some(super::thread_details::Origin::Handoff(parent)) => (
                true,
                self.threads
                    .iter()
                    .find(|thread| &thread.id == parent)
                    .map(|thread| card_model_id(thread, thread.chat.read(cx)).to_owned()),
            ),
            _ => (false, None),
        };
        CardIdentity {
            project,
            mark,
            title: bruhs_models::logic::text::plain_title(&chat.thread_title)
                .into_owned()
                .into(),
            branch: thread.branch.clone(),
            role: chat.role_profile.as_ref().map(|role| role.name.clone()),
            model: CardModel {
                id: card_model_id(thread, chat).to_owned(),
                handoff,
                handoff_from,
                chat: thread.chat.clone(),
            },
            has_meta: self.card_has_meta(thread, cx),
        }
    }

    pub(super) fn sidebar_query(&self, cx: &App) -> String {
        self.sidebar_search.read(cx).value().to_string()
    }

    pub(super) fn render_sidebar(
        &self,
        width: Pixels,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> Div {
        let theme = cx.theme();
        let inner = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when_some(
                theme.color_role("cssSidebarInnerBackground"),
                |el, color| el.bg(color),
            )
            .children(crate::views::workspace::appearance::background_layer(
                "SidebarInner",
                cx,
            ))
            .when_some(
                theme.color_role("cssSidebarInnerForeground"),
                |el, color| el.text_color(color),
            )
            .child(self.render_sidebar_header(window, cx))
            // Each app brings its own list; the others' are not drawn at all.
            .map(|inner| match self.sidebar_mode() {
                SidebarMode::Chat => inner
                    .child(self.render_sidebar_controls(window, cx))
                    .children(self.render_linked_conversations(cx))
                    .child(self.render_sidebar_list(
                        (width - px(2.0 * SIDEBAR_LIST_X_PADDING_PX) - gpui::px(1.0)).max(px(0.0)),
                        window,
                        cx,
                    )),
                SidebarMode::Crew => inner.children(self.render_crew_rail(cx)),
                SidebarMode::Inbox => inner
                    .child(self.render_inbox_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Calendar => inner
                    .child(self.render_calendar_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Tasks => inner
                    .child(self.render_tasks_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Meetings => inner
                    .child(self.render_meetings_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Knowledge => inner
                    .child(self.render_knowledge_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Life => inner
                    .child(self.render_life_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Search => inner
                    .child(self.render_search_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::People => inner
                    .child(self.render_people_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Automations => inner
                    .child(self.render_automations_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Today => inner
                    .child(self.render_today_sidebar(cx))
                    .children(self.render_agent_status(cx)),
                SidebarMode::Other => inner
                    .child(div().flex_1().min_h_0())
                    .children(self.render_agent_status(cx)),
            })
            .child(self.render_sidebar_undo(cx))
            .children(self.render_sidebar_update_button(cx))
            .child(self.render_sidebar_footer(cx));
        div()
            .w_full()
            .h_full()
            .relative()
            .debug_selector(|| "desktop-workspace-sidebar".to_string())
            .track_focus(
                self.area_focus
                    .handle(super::workspace_focus::Area::Sidebar),
            )
            .key_context("Sidebar")
            .bg(theme
                .color_role("cssSidebarBackground")
                .or_else(|| theme.color_role("sidebar"))
                .unwrap_or_else(theme::longan_900))
            .when(
                theme.color_role("cssSidebarBackground").is_none()
                    && theme.color_role("cssSidebarInnerBackground").is_none(),
                |el| el.theme_region("sidebar", cx),
            )
            .border_r_1()
            .children(crate::views::workspace::appearance::background_layer(
                "Sidebar", cx,
            ))
            .border_color(
                theme.color_role("cssSidebarBorder").unwrap_or_else(|| {
                    theme::longan_800().opacity(WORKSPACE_SIDEBAR_BORDER_OPACITY)
                }),
            )
            .font_family(theme::UI_FONT_FAMILY)
            .text_color(
                theme
                    .color_role("cssSidebarForeground")
                    .unwrap_or_else(theme::rambutan_300),
            )
            .flex()
            .flex_col()
            .child(inner)
    }

    /// Which app's list the sidebar shows, from the page on screen.
    pub(super) fn sidebar_mode(&self) -> SidebarMode {
        match self.active_view.app_destination() {
            AppView::Chat => SidebarMode::Chat,
            AppView::Crew => SidebarMode::Crew,
            AppView::Inbox => SidebarMode::Inbox,
            AppView::Calendar => SidebarMode::Calendar,
            AppView::Tasks => SidebarMode::Tasks,
            AppView::Meetings => SidebarMode::Meetings,
            AppView::Knowledge => SidebarMode::Knowledge,
            AppView::Life => SidebarMode::Life,
            AppView::Search => SidebarMode::Search,
            AppView::People => SidebarMode::People,
            AppView::Automations => SidebarMode::Automations,
            AppView::Today => SidebarMode::Today,
            _ => SidebarMode::Other,
        }
    }

    /// Threads still at work, and the first one waiting on the user, so an
    /// app without the thread list still says what the agents are doing.
    fn agent_activity(&self, cx: &App) -> AgentActivity {
        let mut activity = AgentActivity::default();
        for thread in &self.threads {
            match self.card_status(thread, cx) {
                CardStatus::Approval => {
                    activity.waiting += 1;
                    activity
                        .first_waiting
                        .get_or_insert_with(|| thread.id.clone());
                }
                CardStatus::Working => activity.working += 1,
                CardStatus::Unread | CardStatus::Idle => {}
            }
        }
        activity
    }

    /// Outside Chat: one line for the agents at work, which opens the thread
    /// that needs the user, or Chat. Nothing when every agent is idle.
    fn render_agent_status(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let activity = self.agent_activity(cx);
        let label = activity.label()?;
        let waiting = activity.first_waiting;
        Some(
            on_press_view(
                div()
                    .id("desktop-sidebar-agent-status")
                    .debug_selector(|| "desktop-sidebar-agent-status".to_string())
                    .role(Role::Button)
                    .aria_label(format!("{label}, open Chat"))
                    .tab_index(0)
                    .mx(px(SIDEBAR_CONTROLS_X_PADDING_PX))
                    .mb_1()
                    .px_2()
                    .min_h(px(SIDEBAR_ICON_BUTTON_PX))
                    .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .text_size(px(SIDEBAR_LABEL_TEXT_PX))
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_color(theme::rambutan_300())
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .child(
                        div()
                            .size(px(6.0))
                            .flex_shrink_0()
                            .rounded_full()
                            // Waiting on you is a call to act; work alone is
                            // information.
                            .bg(if waiting.is_some() {
                                theme::persimmon_400()
                            } else {
                                theme::blueberry_400()
                            }),
                    )
                    .child(div().min_w_0().truncate().child(label)),
                cx,
                move |this, window, cx| match &waiting {
                    Some(id) => this.select_thread_by_id(id, cx),
                    None => this.activate_sidebar_view(AppView::Chat, window, cx),
                },
            )
            .into_any_element(),
        )
    }

    /// The brand starts at the same height as the workspace navigation.
    fn render_sidebar_header(&self, window: &Window, cx: &Context<'_, Self>) -> AnyElement {
        let logo_size = px(SIDEBAR_BRAND_LOGO_PX);
        div()
            .id("sidebar-header")
            .debug_selector(|| "desktop-sidebar-header".to_string())
            .h(px(SIDEBAR_BRAND_ROW_HEIGHT_PX))
            .pl_4()
            .pr(px(SIDEBAR_CONTROLS_X_PADDING_PX))
            .when_some(Self::traffic_light_inset(window), |el, inset| el.pl(inset))
            .flex()
            .items_center()
            .gap(px(SIDEBAR_HEADER_GAP_PX))
            .flex_shrink_0()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(SIDEBAR_HEADER_GAP_PX))
                    .debug_selector(|| "desktop-sidebar-drag-area".into())
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .size(logo_size)
                            .flex_shrink_0()
                            .debug_selector(|| "desktop-sidebar-brand-logo".into())
                            .child(BrandLogo(logo_size)),
                    )
                    .child(
                        div()
                            .text_size(px(SIDEBAR_BRAND_TEXT_PX))
                            .line_height(px(SIDEBAR_BRAND_TEXT_PX))
                            .text_color(theme::rambutan_100())
                            .child(SIDEBAR_BRAND_LABEL),
                    ),
            )
            .child(self.render_command_palette_button(cx))
            .into_any_element()
    }

    fn render_command_palette_button(&self, cx: &Context<'_, Self>) -> Stateful<Div> {
        let label = self
            .keybindings
            .iter()
            .find(|rule| rule.command == "command.palette" && !rule.key.is_empty())
            .map_or_else(
                || "Command palette".to_owned(),
                |rule| {
                    format!(
                        "Command palette ({})",
                        keybindings_ui::shortcut_label(&rule.key)
                    )
                },
            );
        self.sidebar_icon_button(
            "desktop-sidebar-command-palette",
            label.clone(),
            icon(
                bruhs_ui::icons::COMMAND,
                SIDEBAR_ICON_PX,
                theme::rambutan_400(),
            ),
            |this, window, cx| this.focus_command_bar(&FocusCommandBar, window, cx),
            cx,
        )
        .aria_expanded(self.command_bar_visible())
        .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
    }

    fn sidebar_icon_button(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        mark: impl IntoElement,
        on_activate: impl Fn(&mut Self, &mut Window, &mut Context<'_, Self>) + 'static,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .size(px(SIDEBAR_ICON_BUTTON_PX))
            .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .text_color(theme::rambutan_400())
            .hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
            .tab_index(0)
            .role(Role::Button)
            .aria_label(label)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .map(|el| on_press_view(el, cx, on_activate))
            .child(mark)
    }

    /// One row for thread search, project scope, and a new thread.
    fn render_sidebar_controls(&self, window: &Window, cx: &Context<'_, Self>) -> Div {
        div()
            .px(px(SIDEBAR_CONTROLS_X_PADDING_PX))
            .pb(px(SIDEBAR_CONTROLS_BOTTOM_PADDING_PX))
            .flex()
            .items_center()
            .gap(px(SIDEBAR_CONTROLS_GAP_PX))
            .flex_shrink_0()
            .child(
                div()
                    .id("sidebar-search")
                    .debug_selector(|| "desktop-sidebar-search".to_string())
                    .h(px(SIDEBAR_SEARCH_HEIGHT_PX))
                    .min_w_0()
                    .flex_1()
                    .px(px(SIDEBAR_SEARCH_INSET_PX))
                    .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(theme::rambutan_400())
                    .hover(|el| el.bg(theme::fill_hover()))
                    .child(icon(
                        assets::TOOL_SEARCH_ICON_PATH,
                        SIDEBAR_ICON_PX,
                        theme::rambutan_500(),
                    ))
                    .child(
                        div().min_w_0().flex_1().child(
                            Input::new(&self.sidebar_search)
                                .aria_label("Search threads and projects")
                                .appearance(false)
                                // Web: a bare <input> after the icon's gap.
                                .px_0()
                                .bordered(false)
                                .focus_bordered(false)
                                .cleanable(false)
                                .font_family(theme::CODE_FONT_FAMILY)
                                .text_size(px(SIDEBAR_SEARCH_TEXT_PX)),
                        ),
                    ),
            )
            .child(self.render_sidebar_project_filter(window, cx))
            .child(self.sidebar_icon_button(
                "desktop-sidebar-new-thread",
                SIDEBAR_NEW_THREAD_LABEL,
                icon(
                    assets::SQUARE_PEN_ICON_PATH,
                    SIDEBAR_ICON_PX,
                    theme::rambutan_400(),
                ),
                Self::start_sidebar_project_thread,
                cx,
            ))
    }

    /// Pinned and active cards, then the Working, Snoozed, and Settled folds.
    fn render_sidebar_list(
        &self,
        card_width: Pixels,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let shelves = self.sidebar_shelves(cx);
        let query = self.sidebar_query(cx);
        let searching = !query.trim().is_empty();
        let empty = shelves.pinned.is_empty()
            && shelves.active.is_empty()
            && shelves.working.is_empty()
            && shelves.snoozed.is_empty()
            && shelves.settled.is_empty();
        let rows = viewport::sidebar_rows(self, &shelves, cx);
        let (state, rows, focus) = self.sidebar_viewport.borrow_mut().prepare(
            rows,
            viewport::SidebarScope { query },
            cx.theme().font_size,
            cx,
        );
        let (start, end) = self.sidebar_viewport.borrow().boundaries();
        // The list runs to the sidebar's edge and keeps a scrollbar gutter
        // on the right. It stays when nothing overflows: a width that changed
        // with the overflow would re-lay out every card and move the scroll.
        let card_width = (card_width
            - px(SIDEBAR_LIST_SCROLLBAR_PADDING_PX - SIDEBAR_LIST_X_PADDING_PX))
        .max(px(0.));
        let drag_layout = self.sidebar_drag_layout(cx);
        let drag_overlays = drag_layout.map_or_else(Vec::new, |layout| {
            self.sidebar_drag_overlays(layout, window, cx)
        });
        let len = rows.len();
        let content = list(
            state.clone(),
            cx.processor(move |this, index: usize, window, cx| {
                let row = rows[index].clone();
                let (offset, hidden) =
                    drag_layout.map_or((px(0.), false), |layout| layout.row(index, row.section()));
                let element = match row {
                    viewport::SidebarRow::Thread {
                        index: thread_index,
                        folder,
                        ..
                    } => this.render_thread_card(
                        &this.threads[thread_index],
                        folder,
                        &focus[index],
                        card_width,
                        window,
                        cx,
                    ),
                    viewport::SidebarRow::Folder {
                        path,
                        checkout,
                        name,
                        count,
                        open,
                    } => {
                        let tooltip = checkout.clone();
                        let debug_path = path.clone();
                        let searching = !this.sidebar_query(cx).trim().is_empty();
                        let folder = div()
                            .id(SharedString::from(format!("sidebar-folder-{path}")))
                            .debug_selector(move || format!("desktop-sidebar-folder-{debug_path}"))
                            .track_focus(&focus[index].card)
                            .tab_index(0)
                            .role(Role::Button)
                            .aria_expanded(open)
                            .aria_label(format!("{name}, {count} threads"))
                            .cursor_pointer()
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .rounded(px(6.))
                            .focus_visible(|el| el.border_color(theme::persimmon_400()))
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .text_size(px(SIDEBAR_LABEL_TEXT_PX))
                            .text_color(theme::rambutan_400())
                            .when(!tooltip.is_empty(), |el| {
                                el.tooltip(move |w, cx| {
                                    bruhs_ui::tooltip::Tooltip::new(tooltip.clone()).build(w, cx)
                                })
                            })
                            .child(this.project_icon(checkout.as_ref(), SIDEBAR_SMALL_ICON_PX, cx))
                            .child(div().min_w_0().flex_1().truncate().child(name))
                            .child(count.to_string())
                            .child(
                                icon(
                                    assets::CHEVRON_DOWN_ICON_PATH,
                                    SIDEBAR_SMALL_ICON_PX,
                                    theme::rambutan_500(),
                                )
                                .when(!open, |el| {
                                    el.with_transformation(Transformation::rotate(Radians(
                                        -std::f32::consts::FRAC_PI_2,
                                    )))
                                }),
                            );
                        on_press_view(folder, cx, move |this, _, cx| {
                            if !searching {
                                if !this.labs_sidebar.collapsed.remove(path.as_ref()) {
                                    this.labs_sidebar.collapsed.insert(path.to_string());
                                }
                                this.persist_and_notify(cx);
                            }
                        })
                        .into_any_element()
                    }
                    viewport::SidebarRow::Shelf {
                        section,
                        count,
                        open,
                    } => this
                        .render_shelf_header(section, count, open, &focus[index].card, cx)
                        .into_any_element(),
                };
                let element = if hidden || offset != px(0.) {
                    div()
                        .relative()
                        .top(offset)
                        .when(hidden, |el| el.opacity(0.))
                        .child(element)
                        .into_any_element()
                } else {
                    element
                };
                div()
                    .id(("sidebar-list-row", index))
                    .w_full()
                    .role(Role::ListItem)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(len)
                    .when(index + 1 < len, |el| el.pb(px(SIDEBAR_LIST_GAP_PX)))
                    .child(element)
                    .into_any_element()
            }),
        )
        .size_full()
        .pr(px(SIDEBAR_LIST_SCROLLBAR_PADDING_PX))
        .pb(px(SIDEBAR_LIST_BOTTOM_PADDING_PX)
            + drag_layout.map_or(px(0.), drag::DragLayout::bottom_padding));
        div()
            .id("sidebar-threads")
            .debug_selector(|| "desktop-sidebar-threads".to_string())
            .role(Role::List)
            .aria_label("Threads")
            .on_drag_move(cx.listener(Self::update_sidebar_drag))
            .on_drop(cx.listener(Self::drop_sidebar_drag))
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
                if this.sidebar_drag.is_some() {
                    let workspace = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = workspace.update(cx, |this, cx| this.clear_sidebar_drag(cx));
                    });
                }
            }))
            .flex_1()
            .min_h_0()
            .relative()
            .pl(px(SIDEBAR_LIST_X_PADDING_PX))
            .when(empty, |el| el.pr(px(SIDEBAR_LIST_X_PADDING_PX)))
            .overflow_hidden()
            .flex()
            .flex_col()
            .when(empty, |el| el.pb(px(SIDEBAR_LIST_BOTTOM_PADDING_PX)))
            // a11y-exempt: zero-size programmatic focus boundaries, never tab stops.
            .child(
                div()
                    .size_0()
                    .track_focus(&start)
                    .tab_index(0)
                    .tab_stop(false),
            )
            .when(empty, |el| {
                el.child(
                    div()
                        .debug_selector(|| "desktop-sidebar-empty".to_string())
                        .px_2()
                        .py(px(SIDEBAR_EMPTY_Y_PADDING_PX))
                        .text_center()
                        .text_size(px(SIDEBAR_LABEL_TEXT_PX))
                        .font_family(theme::UI_SMALL_FONT_FAMILY)
                        .text_color(theme::rambutan_500())
                        .map(|el| {
                            if searching {
                                el.child(SIDEBAR_NO_MATCH_LABEL)
                            } else {
                                el.flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_1()
                                    .child(SIDEBAR_EMPTY_LABEL)
                                    .child(bruhs_ui::kbd::shortcut_hint(SIDEBAR_EMPTY_HINT))
                            }
                        }),
                )
            })
            .when(!empty, |el| {
                el.child(content).child(
                    canvas(
                        cx.processor(|this, _, _, _| {
                            this.sidebar_viewport.borrow_mut().seed_height_hints();
                        }),
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_0(),
                )
            })
            .child(
                div()
                    .size_0()
                    .track_focus(&end)
                    .tab_index(0)
                    .tab_stop(false),
            )
            .vertical_scrollbar(&state)
            .children(drag_overlays)
            .into_any_element()
    }

    /// Shelf headers share the same list as their variable-height cards.
    fn render_shelf_header(
        &self,
        section: SidebarSection,
        count: usize,
        open: bool,
        focus: &FocusHandle,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        let (id, name) = viewport::shelf_labels(section);
        let label = format!("{name} ({count})");
        div()
            .id(id)
            .track_focus(focus)
            .debug_selector(move || id.to_string())
            .mt(px(SIDEBAR_SETTLED_TOP_PADDING_PX))
            .pl(px(SIDEBAR_SECTION_LABEL_INSET_PX))
            .pr(px((SIDEBAR_ICON_BUTTON_PX - SIDEBAR_ICON_PX) / 2.0 - 1.0))
            .py_1()
            .min_h(px(theme::CONTROL_PX))
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(SIDEBAR_LABEL_TEXT_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_500())
            .tab_index(0)
            .role(Role::Button)
            .aria_expanded(open)
            .aria_label(label.clone())
            .border_1()
            .border_color(gpui::transparent_black())
            .when(self.sidebar_drag_over_shelf(section, cx), |el| {
                el.border_color(theme::persimmon_400())
                    .text_color(theme::persimmon_400())
            })
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .hover(|el| el.text_color(theme::rambutan_300()))
            .map(|el| {
                on_press_view(el, cx, move |this, _window, cx| {
                    this.toggle_shelf(section, cx)
                })
            })
            .child(div().flex_shrink_0().child(label))
            .child(
                div()
                    .flex_1()
                    .h(px(1.0))
                    .bg(theme::longan_800().opacity(0.8)),
            )
            .child(
                icon(
                    assets::CHEVRON_DOWN_ICON_PATH,
                    SIDEBAR_ICON_PX,
                    theme::rambutan_500(),
                )
                .when(open, |el| {
                    el.with_transformation(Transformation::rotate(Radians(std::f32::consts::PI)))
                }),
            )
    }

    /// Working / approval / unread / idle, like the web card's status dot.
    fn card_status(&self, thread: &DesktopThread, cx: &App) -> CardStatus {
        let chat = thread.chat.read(cx);
        if chat.is_streaming && chat.has_pending_permission() {
            CardStatus::Approval
        } else if chat.is_working() {
            CardStatus::Working
        } else if self.unread_thread_ids.contains(&thread.id) {
            CardStatus::Unread
        } else {
            CardStatus::Idle
        }
    }

    /// One thread card: project (or "Chat") + pin + age/status, the title,
    /// then branch and model. Delete shows on hover at the top right.
    fn render_thread_card(
        &self,
        thread: &DesktopThread,
        folder: bool,
        focus: &viewport::SidebarRowFocus,
        card_width: Pixels,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let chat = thread.chat.read(cx);
        let identity = self.card_identity(thread, cx);
        let is_active = self.active_view == AppView::Chat
            && self.active_thread_id.as_deref() == Some(thread.id.as_str());
        // While its menu is open the card keeps its hover look: the backdrop
        // that closes the menu covers the card.
        let menu_open = self.thread_menu_id.as_deref() == Some(thread.id.as_str());
        let snooze_open = menu_open && self.thread_menu_page == ThreadMenuPage::QuickSnooze;
        let status = self.card_status(thread, cx);
        let quick_actions = !folder
            && identity.has_meta
            && matches!(status, CardStatus::Idle | CardStatus::Unread)
            && self.section_for_thread(thread, cx) == SidebarSection::Active;
        let key = thread.chat.entity_id();
        let debug_key = element_key(&thread.id);
        let row_group: SharedString = format!("desktop-thread-row-{key}").into();
        let menu_group: SharedString = format!("desktop-thread-actions-{key}").into();
        let age = relative_age(thread.updated_at_ms, EpochMs::now());
        let id_for_select = thread.id.clone();
        let id_for_file_drop = thread.id.clone();
        let id_for_delete_key = thread.id.clone();
        let id_for_menu = thread.id.clone();
        let id_for_menu_key = thread.id.clone();
        let id_for_context_key = thread.id.clone();
        let id_for_context_click = thread.id.clone();
        let card_focus = focus.card.clone();
        let renaming = self
            .sidebar_rename
            .as_ref()
            .filter(|edit| edit.id == thread.id);
        let drag = (renaming.is_none() && self.sidebar_arrangement_enabled(cx))
            .then(|| self.sidebar_drag_item(thread, identity.clone()));
        let hover = (!menu_open && renaming.is_none() && !cx.has_active_drag()).then(|| {
            card_hover::ThreadCardHover::new(
                identity.clone(),
                chat.settings_project_path(),
                self,
                cx.weak_entity(),
                key,
            )
        });

        let status_slot: AnyElement = match status {
            CardStatus::Idle => div()
                .debug_selector(move || format!("desktop-thread-card-age-{debug_key}"))
                .child(age)
                .into_any_element(),
            other => {
                let (color, label) = match other {
                    CardStatus::Working => (theme::blueberry_400(), "Working"),
                    CardStatus::Approval => (theme::durian_400(), "Waiting for approval"),
                    _ => (theme::pandan_400(), "Ready"),
                };
                let dot = div()
                    .debug_selector(move || format!("desktop-thread-card-status-{debug_key}"))
                    .size(px(SIDEBAR_CARD_DOT_PX))
                    .rounded_full()
                    .bg(color)
                    .id(("desktop-thread-card-status", key))
                    .role(Role::Image)
                    .aria_label(label);
                // Web `animate-status-pulse`: the Working mark breathes
                // unless the system asks for reduced motion.
                if other == CardStatus::Working && !crate::motion::reduce_motion(cx) {
                    div()
                        .debug_selector(move || format!("desktop-thread-card-pulse-{debug_key}"))
                        .child(
                            dot.with_animation(
                                ("desktop-thread-card-pulse", key),
                                Animation::new(std::time::Duration::from_millis(
                                    STATUS_PULSE_PERIOD_MS,
                                ))
                                .repeat(),
                                |dot, delta| dot.opacity(status_pulse_opacity(delta)),
                            ),
                        )
                        .into_any_element()
                } else {
                    dot.into_any_element()
                }
            }
        };

        let top_line = identity
            .project_line()
            .child(
                div()
                    .debug_selector(move || format!("desktop-thread-card-project-{debug_key}"))
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(identity.project.clone()),
            )
            .when(thread.pinned, |el| {
                el.child(
                    div()
                        .debug_selector(move || format!("desktop-thread-pin-{debug_key}"))
                        .flex_shrink_0()
                        // The row's buttons cover this spot, like the age.
                        .group_hover(row_group.clone(), |el| el.invisible())
                        .when(menu_open, |el| el.invisible())
                        .child(icon(
                            assets::PIN_ICON_PATH,
                            SIDEBAR_SMALL_ICON_PX,
                            theme::rambutan_500(),
                        )),
                )
            });
        let status_line = div()
            .id(("desktop-thread-card-status-slot", key))
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_end()
            .h(px(SIDEBAR_CARD_LINE_HEIGHT_PX))
            .child(
                div()
                    .group_hover(row_group.clone(), |el| el.invisible())
                    .when(menu_open, |el| el.invisible())
                    .child(status_slot),
            )
            .when(
                quick_actions && renaming.is_none() && !menu_open || snooze_open,
                |el| {
                    let settle_width = sidebar_meta_text_width(SIDEBAR_CARD_SETTLE_LABEL, window)
                        .ceil()
                        + px(SIDEBAR_SMALL_ICON_PX
                            + SIDEBAR_CARD_SETTLE_ICON_GAP_PX
                            + 2.0 * SIDEBAR_CARD_SETTLE_X_PADDING_PX);
                    let actions_width =
                        settle_width + px(SIDEBAR_CARD_DELETE_PX + SIDEBAR_CARD_QUICK_GAP_PX);
                    el.group_hover(row_group.clone(), |el| el.w(actions_width))
                        .when(snooze_open, |el| el.w(actions_width))
                        .child(
                            self.sidebar_quick_actions(
                                thread,
                                row_group.clone(),
                                snooze_open,
                                settle_width,
                                cx,
                            )
                            .w(actions_width),
                        )
                },
            );

        let title_line = div()
            .mt(px(SIDEBAR_CARD_LINE_GAP_PX))
            .text_size(px(SIDEBAR_CARD_TITLE_TEXT_PX))
            .text_color(if is_active || status == CardStatus::Unread {
                theme::rambutan_100()
            } else {
                theme::rambutan_200()
            })
            .truncate()
            .debug_selector(move || format!("desktop-thread-card-title-{debug_key}"))
            .when(renaming.is_none(), |el| el.child(identity.title.clone()))
            .when_some(renaming, |el, edit| {
                el.child(
                    Input::new(&edit.input)
                        .aria_label("Thread title")
                        .h(px(SIDEBAR_CARD_LINE_HEIGHT_PX)),
                )
            })
            .when(self.title_requests.contains_key(&thread.id), |row| {
                row.child(
                    div()
                        .id(("regenerating-title", key))
                        .absolute()
                        .role(Role::Status)
                        .aria_label("Regenerating title")
                        .a11y_synthetic_children(|tree| {
                            tree.parent_node().set_live(gpui::accesskit::Live::Polite)
                        }),
                )
            });

        // The role's id keeps the line; its current name fills it. A deleted
        // role leaves the name out (web).
        let meta_line = (if folder {
            self.labs_sidebar.two_lines
        } else {
            identity.has_meta
        })
        .then(|| {
            let pull = folder
                .then(|| self.known_thread_pulls.get(&thread.id))
                .flatten()
                .filter(|p| {
                    thread.branch.as_ref() == Some(&p.branch)
                        && super::labs::folder(thread, cx) == p.project
                })
                .map(|pull| format!("#{}", pull.number));
            identity
                .meta_line(card_width, pull, debug_key, window, cx)
                .mt(px(SIDEBAR_CARD_LINE_GAP_PX))
        });

        // Web: an `ellipsis` icon button, `hover:bg-fill-hover
        // hover:text-rambutan-100`. Enter and Space click it too (GPUI
        // keyboard clicks), and the menu takes focus when it opens.
        let menu_button = div()
            .id(("desktop-thread-actions", key))
            .track_focus(&focus.menu)
            .debug_selector(move || format!("desktop-thread-actions-{debug_key}"))
            .group(menu_group.clone())
            .absolute()
            .right(px(SIDEBAR_CARD_MENU_RIGHT_PX))
            .top(px(SIDEBAR_CARD_DELETE_INSET_PX))
            .size(px(SIDEBAR_CARD_DELETE_PX))
            .rounded(px(SIDEBAR_RADIUS_SEED_PX))
            .flex()
            .items_center()
            .justify_center()
            .invisible()
            .when(!quick_actions, |el| {
                el.group_hover(row_group.clone(), |el| el.visible())
            })
            .hover(|el| el.bg(theme::fill_hover()))
            .when(menu_open && !snooze_open, |el| {
                el.visible().bg(theme::fill_hover())
            })
            .tab_index(0)
            .role(Role::Button)
            .aria_label("Thread actions")
            .aria_expanded(menu_open)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.visible().border_color(theme::persimmon_400()))
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                cx.stop_propagation();
                // Keys open it on key down, before the card can see them.
                if !event.is_keyboard() {
                    this.toggle_thread_menu(&id_for_menu, window, cx);
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if is_web_button_activation_key(event.keystroke.key.as_str()) {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.toggle_thread_menu(&id_for_menu_key, window, cx);
                }
            }))
            .child(
                icon(
                    assets::ELLIPSIS_ICON_PATH,
                    SIDEBAR_ICON_PX,
                    if menu_open {
                        theme::rambutan_100()
                    } else {
                        theme::rambutan_500()
                    },
                )
                .group_hover(menu_group, |el| el.text_color(theme::rambutan_100())),
            );
        // The menu hangs from a box over the button (same insets), so it
        // follows the card as the list scrolls.
        let menu_anchor = (menu_open && !snooze_open).then(|| {
            div()
                .absolute()
                .right(px(SIDEBAR_CARD_MENU_RIGHT_PX))
                .top(px(SIDEBAR_CARD_DELETE_INSET_PX))
                .size(px(SIDEBAR_CARD_DELETE_PX))
                .child(menu_popover::menu_popover(
                    size(px(SIDEBAR_CARD_DELETE_PX), px(SIDEBAR_CARD_DELETE_PX)),
                    self.render_thread_menu(thread, cx),
                ))
        });

        div()
            .id(("desktop-thread-row", key))
            .track_focus(&focus.card)
            .debug_selector(move || format!("desktop-thread-row-{debug_key}"))
            .group(row_group)
            .relative()
            .w_full()
            .rounded(px(SIDEBAR_RADIUS_LYCHEE_PX))
            .px(px(SIDEBAR_CARD_X_PADDING_PX))
            .py(px(SIDEBAR_CARD_Y_PADDING_PX))
            .flex()
            .flex_col()
            .tab_index(0)
            .role(Role::Button)
            .aria_label(format!("Open conversation {}", chat.thread_title))
            .aria_selected(is_active)
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .cursor_pointer()
            .when_some(hover, |el, hover| {
                el.tooltip_show_delay(std::time::Duration::from_millis(450))
                    .tooltip(move |_, cx| cx.new(|_| hover.clone()).into())
            })
            .when(is_active, |el| {
                el.bg(theme::selection())
                    .border_1()
                    .border_color(gpui::white().opacity(RING_WHITE_10))
            })
            .when(!is_active, |el| {
                el.border_1()
                    .border_color(gpui::transparent_black())
                    .hover(move |el| el.bg(theme::fill_hover()))
            })
            .drag_over::<ExternalPaths>(|el, _, _, _| {
                el.bg(theme::longan_800())
                    .border_color(theme::persimmon_400())
            })
            .when_some(drag, |el, item| self.attach_sidebar_drag(el, item, cx))
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, window, cx| {
                if paths.paths().is_empty() {
                    return;
                }
                let Some(chat) = this
                    .threads
                    .iter()
                    .find(|thread| thread.id == id_for_file_drop)
                    .map(|thread| thread.chat.clone())
                else {
                    return;
                };
                cx.stop_propagation();
                this.select_thread_by_id(&id_for_file_drop, cx);
                chat.update(cx, |chat, cx| {
                    chat.enqueue_paths(paths.paths(), cx);
                    chat.focus_composer(window, cx);
                });
            }))
            .when(renaming.is_none(), |el| {
                el.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if event.is_keyboard() {
                        return;
                    }
                    cx.stop_propagation();
                    if event.click_count() == 2
                        && !event.modifiers().modified()
                        && this.active_view == AppView::Chat
                        && this.active_thread_id.as_deref() == Some(id_for_select.as_str())
                    {
                        this.start_sidebar_rename(&id_for_select, window, cx);
                    } else {
                        this.select_thread_by_id(&id_for_select, cx);
                    }
                }))
            })
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if card_focus.is_focused(window)
                    && this.sidebar_rename.is_none()
                    && is_web_button_activation_key(&event.keystroke.key)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.select_thread_by_id(&id_for_context_key, cx);
                    return;
                }
                let modifiers = event.keystroke.modifiers;
                if card_focus.is_focused(window)
                    && is_thread_delete_key(
                        &event.keystroke.key,
                        modifiers.platform || modifiers.control,
                        modifiers.shift,
                        modifiers.alt,
                    )
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    if !event.is_held {
                        this.request_thread_delete(&id_for_delete_key, window, cx);
                    }
                    return;
                }
                if !card_focus.is_focused(window)
                    || modifiers.platform
                    || modifiers.control
                    || modifiers.alt
                {
                    return;
                }
                if !modifiers.shift
                    && this.sidebar_viewport.borrow().navigate_threads(
                        &event.keystroke.key,
                        window,
                        cx,
                    )
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let rename = event.keystroke.key == "f2" && !modifiers.shift;
                if !rename && !is_thread_menu_key(&event.keystroke.key, modifiers.shift) {
                    return;
                }
                window.prevent_default();
                cx.stop_propagation();
                if !event.is_held {
                    if rename {
                        this.start_sidebar_rename(&id_for_context_key, window, cx);
                    } else {
                        this.toggle_thread_menu(&id_for_context_key, window, cx);
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.toggle_thread_menu(&id_for_context_click, window, cx);
                }),
            )
            .child(if folder {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(title_line))
                    .child(status_line)
            } else {
                div().child(top_line.child(status_line)).child(title_line)
            })
            .children(meta_line)
            .child(menu_button)
            .children(menu_anchor)
            .into_any_element()
    }

    fn sidebar_quick_actions(
        &self,
        thread: &DesktopThread,
        row_group: SharedString,
        snooze_open: bool,
        settle_width: Pixels,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        let key = thread.chat.entity_id();
        let debug_key = element_key(&thread.id);
        let snooze_id = thread.id.clone();
        let settle_id = thread.id.clone();
        let button = |id, name| {
            div()
                .id((id, key))
                .h(px(SIDEBAR_CARD_DELETE_PX))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(SIDEBAR_RADIUS_SEED_PX))
                .role(Role::Button)
                .aria_label(name)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .cursor_pointer()
                .text_color(theme::rambutan_400())
                .hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
        };
        let snooze = button("desktop-thread-quick-snooze", "Snooze thread")
            .debug_selector(move || format!("desktop-thread-quick-snooze-{debug_key}"))
            .w(px(SIDEBAR_CARD_DELETE_PX))
            .aria_expanded(snooze_open)
            .when(snooze_open, |el| el.bg(theme::fill_hover()))
            .child(icon(
                assets::CLOCK_ICON_PATH,
                SIDEBAR_SMALL_ICON_PX,
                theme::rambutan_400(),
            ));
        let settle = button("desktop-thread-quick-settle", "Settle thread")
            .debug_selector(move || format!("desktop-thread-quick-settle-{debug_key}"))
            .w(settle_width)
            .px(px(SIDEBAR_CARD_SETTLE_X_PADDING_PX))
            .gap(px(SIDEBAR_CARD_SETTLE_ICON_GAP_PX))
            .child(
                icon(
                    assets::CHECK_ICON_PATH,
                    SIDEBAR_SMALL_ICON_PX,
                    theme::rambutan_400(),
                )
                .debug_selector(move || format!("desktop-thread-quick-settle-icon-{debug_key}")),
            )
            .child(
                div()
                    .debug_selector(move || {
                        format!("desktop-thread-quick-settle-label-{debug_key}")
                    })
                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                    .text_size(px(SIDEBAR_LABEL_TEXT_PX))
                    .whitespace_nowrap()
                    .child(SIDEBAR_CARD_SETTLE_LABEL),
            );
        div()
            .id(("desktop-thread-quick-actions", key))
            .absolute()
            .right_0()
            .top(px(
                (SIDEBAR_CARD_LINE_HEIGHT_PX - SIDEBAR_CARD_DELETE_PX) / 2.0
            ))
            .invisible()
            .group_hover(row_group, |el| el.visible())
            .when(snooze_open, |el| el.visible())
            .flex()
            .gap(px(SIDEBAR_CARD_QUICK_GAP_PX))
            .child(on_press_view(snooze, cx, move |this, window, cx| {
                this.open_sidebar_snooze(&snooze_id, window, cx);
            }))
            .child(on_press_view(settle, cx, move |this, window, cx| {
                if this.thread_section(&settle_id, cx) == Some(SidebarSection::Active) {
                    this.thread_menu_id = None;
                    this.toggle_settled_by_id(&settle_id, cx);
                    this.focus_thread_menu_button(&settle_id, window, cx);
                }
            }))
            .when(snooze_open, |el| {
                let button_size = px(SIDEBAR_CARD_DELETE_PX);
                el.child(div().absolute().top_0().left_0().size(button_size).child(
                    menu_popover::menu_popover(
                        size(button_size, button_size),
                        self.render_thread_menu(thread, cx),
                    ),
                ))
            })
    }

    fn open_sidebar_snooze(&mut self, id: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.thread_menu_id.as_deref() == Some(id)
            && self.thread_menu_page == ThreadMenuPage::QuickSnooze
        {
            self.close_thread_menu(window, cx);
            return;
        }
        self.show_snooze_menu(id, ThreadMenuPage::QuickSnooze, window, cx);
    }

    fn snooze_menu_rows(&self, scope: &str, now: i64) -> Vec<ThreadMenuRow> {
        let mut rows: Vec<_> = if let Some(choices) = self.snooze_choices(scope) {
            let mut available: Vec<_> = choices
                .iter()
                .take(super::snooze_options::MAX_OPTIONS)
                .enumerate()
                .filter_map(|(i, choice)| Some((choice.until(now)?, i, choice)))
                .collect();
            available.sort_by_key(|(time, index, _)| (*time, *index));
            available
                .into_iter()
                .map(|(_, i, choice)| ThreadMenuRow::Preset(i, choice.clone()))
                .collect()
        } else {
            snooze_presets(now, threads_ui::utc_offset_minutes_east())
                .into_iter()
                .map(|preset| ThreadMenuRow::Action(ThreadMenuEntry::Snooze(preset)))
                .collect()
        };
        rows.push(ThreadMenuRow::Action(ThreadMenuEntry::SnoozeCustom));
        rows
    }

    fn show_snooze_menu(
        &mut self,
        id: &str,
        page: ThreadMenuPage,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(thread) = self.threads.iter().find(|thread| thread.id == id) else {
            return;
        };
        let rows = self.snooze_menu_rows(
            thread.chat.read(cx).settings_project_path(),
            EpochMs::now().as_millis(),
        );
        let first = match rows.first() {
            Some(ThreadMenuRow::Preset(i, _)) => ThreadMenuItem::UserSnooze(*i),
            Some(ThreadMenuRow::Action(entry)) => {
                ThreadMenuItem::for_entry(entry).unwrap_or(ThreadMenuItem::Custom)
            }
            _ => ThreadMenuItem::Custom,
        };
        self.thread_menu_id = Some(id.to_owned());
        self.thread_menu_page = page;
        self.thread_menu_items[first.slot()].focus(window, cx);
        cx.notify();
    }

    fn back_from_snooze(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.thread_menu_page = ThreadMenuPage::Actions;
        self.thread_menu_items[ThreadMenuItem::Snooze.slot()].focus(window, cx);
        cx.notify();
    }

    fn start_sidebar_rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.sidebar_rename.is_some() {
            return;
        }
        let Some(thread) = self.threads.iter().find(|thread| thread.id == id) else {
            return;
        };
        let Some([return_focus, _]) = self
            .sidebar_viewport
            .borrow()
            .row_targets(thread.chat.entity_id())
        else {
            return;
        };
        let title = thread.chat.read(cx).thread_title.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title.clone()));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.finish_sidebar_rename(true, window, cx),
                InputEvent::Blur => this.finish_sidebar_rename(false, window, cx),
                _ => {}
            },
        );
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..title.len(), cx);
        });
        self.sidebar_rename = Some(SidebarRename {
            id: id.into(),
            input,
            return_focus,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn finish_sidebar_rename(
        &mut self,
        restore_focus: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(edit) = self.sidebar_rename.take() else {
            return;
        };
        if let Some(thread) = self.threads.iter().find(|thread| thread.id == edit.id) {
            let draft = edit.input.read(cx).value();
            if let Some(title) = bruhs_models::logic::text::resolve_rename(
                &draft,
                &thread.chat.read(cx).thread_title,
            ) {
                thread.chat.update(cx, |chat, cx| {
                    chat.thread_title = title;
                    cx.notify();
                });
                self.title_requests.remove(&edit.id);
                self.persist_and_notify(cx);
            }
        }
        if restore_focus {
            edit.return_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn cancel_sidebar_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some(edit) = self.sidebar_rename.as_ref() else {
            return false;
        };
        if !edit.input.focus_handle(cx).is_focused(window) {
            return false;
        }
        let target = edit.return_focus.clone();
        self.sidebar_rename = None;
        target.focus(window, cx);
        cx.notify();
        true
    }

    fn render_sidebar_undo(&self, cx: &Context<'_, Self>) -> AnyElement {
        let Some(entry) = self.sidebar_undo.as_ref() else {
            return div().into_any_element();
        };
        let message = entry.message.clone();
        div()
            .id("desktop-sidebar-undo")
            .debug_selector(|| "desktop-sidebar-undo".to_string())
            .role(Role::Status)
            .mx(px(8.0))
            .mb(px(8.0))
            .min_h(px(40.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
            .bg(theme::longan_800())
            .border_1()
            .border_color(gpui::white().opacity(RING_WHITE_10))
            .text_size(px(SIDEBAR_LABEL_TEXT_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(theme::rambutan_100())
            .child(div().flex_1().min_w_0().truncate().child(message))
            .child(
                div()
                    .id("desktop-sidebar-undo-button")
                    .debug_selector(|| "desktop-sidebar-undo-button".to_string())
                    .min_h(px(theme::CONTROL_PX))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded(px(SIDEBAR_RADIUS_SEED_PX))
                    .text_color(theme::persimmon_400())
                    .cursor_pointer()
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label("Undo")
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .on_click(cx.listener(|this, _ev, window, cx| {
                        cx.stop_propagation();
                        this.undo_sidebar(window, cx);
                    }))
                    .child("Undo"),
            )
            .into_any_element()
    }

    fn render_thread_menu(&self, thread: &DesktopThread, cx: &Context<'_, Self>) -> AnyElement {
        let id = thread.id.clone();
        let chat = thread.chat.read(cx);
        let now = EpochMs::now().as_millis();
        let facts = ThreadMenuFacts {
            pinned: thread.pinned,
            settled: self.section_for_thread(thread, cx) == SidebarSection::Settled,
            snoozed: thread.snoozed_until_ms.is_some_and(|until| until > now),
            title_action_disabled: self.title_requests.contains_key(&id),
            has_draft: self.active_thread_id.as_deref() == Some(id.as_str())
                && !chat.input_state.read(cx).value().is_empty(),
            has_project: chat.project_scoped && !chat.settings_project_path().is_empty(),
            archive: Some(!chat.is_streaming),
        };
        use ThreadMenuRow::Action;
        let entries = match self.thread_menu_page {
            ThreadMenuPage::Actions => {
                let mut entries: Vec<_> = facts.shelf_actions().into_iter().map(Action).collect();
                entries.extend([ThreadMenuRow::Snooze, Action(ThreadMenuEntry::Separator)]);
                entries.extend(facts.edit_actions().into_iter().map(Action));
                entries.push(ThreadMenuRow::Messaging);
                if facts.has_project {
                    entries.push(Action(ThreadMenuEntry::ProjectSettings));
                }
                entries.push(Action(ThreadMenuEntry::Separator));
                entries.extend(facts.removal_actions().map(Action));
                entries
            }
            page => {
                let mut entries = Vec::new();
                if page == ThreadMenuPage::Snooze {
                    entries.extend([ThreadMenuRow::Back, Action(ThreadMenuEntry::Separator)]);
                }
                entries.extend(self.snooze_menu_rows(chat.settings_project_path(), now));
                entries
            }
        };
        let mut enabled = Vec::new();
        let mut rows = Vec::new();
        for entry in entries {
            let (item, label, on, action): (_, SharedString, _, _) = match entry {
                Action(entry) => {
                    let Some(item) = ThreadMenuItem::for_entry(&entry) else {
                        rows.push(thread_menu_separator());
                        continue;
                    };
                    let label =
                        if matches!(entry, ThreadMenuEntry::RegenerateTitle { enabled: false }) {
                            "Regenerating…"
                        } else {
                            entry.label()
                        };
                    (
                        item,
                        label.into(),
                        entry.enabled(),
                        thread_menu_action(entry),
                    )
                }
                ThreadMenuRow::Messaging => (
                    ThreadMenuItem::Messaging,
                    if chat.thread_access == bruhs_models::thread_link::ThreadAccess::Off {
                        "Enable thread messaging"
                    } else {
                        "Disable thread messaging"
                    }
                    .into(),
                    true,
                    menu_action(|this, id, _, cx| {
                        if let Some(thread) = this.threads.iter().find(|thread| thread.id == id) {
                            thread.chat.update(cx, |chat, cx| {
                                use bruhs_models::thread_link::ThreadAccess;
                                chat.thread_access = if chat.thread_access == ThreadAccess::Off {
                                    ThreadAccess::Message
                                } else {
                                    ThreadAccess::Off
                                };
                                cx.notify();
                            });
                        }
                    }),
                ),
                ThreadMenuRow::Snooze => (
                    ThreadMenuItem::Snooze,
                    "Snooze".into(),
                    true,
                    menu_action(|this, id, window, cx| {
                        this.show_snooze_menu(id, ThreadMenuPage::Snooze, window, cx)
                    }),
                ),
                ThreadMenuRow::Back => (
                    ThreadMenuItem::Back,
                    "Back".into(),
                    true,
                    menu_action(|this, _, window, cx| this.back_from_snooze(window, cx)),
                ),
                ThreadMenuRow::Preset(index, choice) => (
                    ThreadMenuItem::UserSnooze(index),
                    choice.label().into(),
                    true,
                    menu_action(move |this, id, _, cx| {
                        if let Some(until) = choice.until(EpochMs::now().as_millis()) {
                            this.snooze_thread_by_id(id, until, cx);
                        }
                    }),
                ),
            };
            if on {
                enabled.push(item);
            }
            rows.push(self.thread_menu_item(item, label, on, &id, cx, action));
        }
        div()
            .id("desktop-thread-menu")
            .debug_selector(|| "desktop-thread-menu".to_string())
            .key_context("ThreadMenu")
            .w(px(THREAD_MENU_WIDTH_PX))
            .p_1()
            .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
            .bg(theme::longan_700())
            .border_1()
            .border_color(theme::ring_floating())
            .occlude()
            .flex()
            .flex_col()
            .role(Role::Menu)
            .aria_label(if self.thread_menu_page != ThreadMenuPage::Actions {
                "Snooze thread"
            } else {
                "Thread actions"
            })
            .when(self.thread_menu_page == ThreadMenuPage::Snooze, |el| {
                el.on_action(cx.listener(|this, _: &super::CloseOverlays, window, cx| {
                    cx.stop_propagation();
                    this.back_from_snooze(window, cx);
                }))
            })
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let modifiers = event.keystroke.modifiers;
                if modifiers.platform || modifiers.control || modifiers.alt || modifiers.function {
                    return;
                }
                if event.keystroke.key == "left" && this.thread_menu_page == ThreadMenuPage::Snooze
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.back_from_snooze(window, cx);
                    return;
                }
                if event.keystroke.key == "right"
                    && this.thread_menu_items[ThreadMenuItem::Snooze.slot()].is_focused(window)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.show_snooze_menu(&id, ThreadMenuPage::Snooze, window, cx);
                    return;
                }
                // Tab is routed by the workspace keystroke interceptor, which
                // runs before the window root's Tab binding (`key_decision`).
                let current = enabled
                    .iter()
                    .position(|item| this.thread_menu_items[item.slot()].is_focused(window));
                let next = menu_step(current, enabled.len(), event.keystroke.key.as_str());
                if let Some(item) = next.and_then(|next| enabled.get(next)) {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.thread_menu_items[item.slot()].focus(window, cx);
                }
            }))
            .children(rows)
            .into_any_element()
    }

    /// One menu row (web: `min-h-control rounded-seed px-2 text-label-sm`).
    /// Choosing a row closes the menu and returns focus to the card's
    /// button. Each item keeps its own focus slot, so a row that appears or
    /// disables while the menu is open never shifts focus onto another action.
    fn thread_menu_item(
        &self,
        item: ThreadMenuItem,
        label: impl Into<SharedString>,
        enabled: bool,
        thread_id: &str,
        cx: &Context<'_, Self>,
        action: ThreadMenuAction,
    ) -> AnyElement {
        let label = label.into();
        let id = item.id();
        // Delete reads in the danger color (web `text-lychee-400`).
        let danger = item == ThreadMenuItem::Delete;
        let thread_id = thread_id.to_string();
        let run =
            move |this: &mut Workspace, window: &mut Window, cx: &mut Context<'_, Workspace>| {
                if matches!(item, ThreadMenuItem::Snooze | ThreadMenuItem::Back) {
                    action(this, &thread_id, window, cx);
                    return;
                }
                this.thread_menu_id = None;
                if matches!(
                    item,
                    ThreadMenuItem::Pin
                        | ThreadMenuItem::Archive
                        | ThreadMenuItem::Delete
                        | ThreadMenuItem::ProjectSettings
                ) {
                    // The prompt saves the current focus for when it closes.
                    this.focus_thread_menu_button(&thread_id, window, cx);
                }
                action(this, &thread_id, window, cx);
                if !this.overlay_open()
                    && !window.has_active_prompt()
                    && (item != ThreadMenuItem::Rename || this.sidebar_rename.is_none())
                {
                    this.focus_thread_menu_button(&thread_id, window, cx);
                }
                cx.notify();
            };
        let run_for_key = run.clone();
        let focus = self.thread_menu_items[item.slot()].clone();
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .min_h(px(THREAD_MENU_ROW_PX))
            .w_full()
            .px(px(THREAD_MENU_ROW_X_PADDING_PX))
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(SIDEBAR_RADIUS_SEED_PX))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_size(px(SIDEBAR_LABEL_TEXT_PX))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_color(if danger {
                theme::lychee_400()
            } else {
                theme::rambutan_200()
            })
            .role(Role::MenuItem)
            .aria_label(label.clone())
            .when(item == ThreadMenuItem::Snooze, |el| {
                el.aria_expanded(false)
                    .aria_description("Choose when this thread wakes up")
            })
            .when(item == ThreadMenuItem::Back, |el| {
                el.aria_label("Back to thread actions")
            })
            .when(!enabled, |el| el.opacity(0.5).cursor_not_allowed())
            .when(enabled, |el| {
                el.track_focus(&focus)
                    .tab_index(0)
                    .cursor_pointer()
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .hover(move |el| {
                        el.bg(if danger {
                            theme::lychee_500().opacity(0.1)
                        } else {
                            theme::fill_hover()
                        })
                    })
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        if !event.is_keyboard() {
                            run(this, window, cx);
                        }
                    }))
                    // Keys stop here: the menu hangs from its card, whose
                    // Enter would open the thread.
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if is_web_button_activation_key(event.keystroke.key.as_str()) {
                            window.prevent_default();
                            cx.stop_propagation();
                            run_for_key(this, window, cx);
                        }
                    }))
            })
            .child(div().size(px(SIDEBAR_ICON_PX)).flex_none().when_some(
                item.icon_path(),
                |slot, path| {
                    slot.child(icon(
                        path,
                        SIDEBAR_ICON_PX,
                        if danger {
                            theme::lychee_400()
                        } else {
                            theme::rambutan_400()
                        },
                    ))
                },
            ))
            .child(div().min_w_0().flex_1().child(label))
            .when(item == ThreadMenuItem::Snooze, |row| {
                row.child(icon(
                    assets::CHEVRON_RIGHT_ICON_PATH,
                    SIDEBAR_SMALL_ICON_PX,
                    theme::rambutan_400(),
                ))
            })
            .into_any_element()
    }

    /// Open thread `id`'s menu with its first item focused, or close it when
    /// it is already open.
    pub(super) fn toggle_thread_menu(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.thread_menu_id.as_deref() == Some(id) {
            self.close_thread_menu(window, cx);
            return;
        }
        self.sidebar_apps_open = false;
        self.thread_menu_id = Some(id.to_string());
        self.thread_menu_page = ThreadMenuPage::Actions;
        self.thread_menu_items[ThreadMenuItem::Pin.slot()].focus(window, cx);
        cx.notify();
    }

    /// Whether thread `id`'s card is in the shown sidebar list this frame
    /// (sidebar shown; folds, filter and search applied). `drawer`: the
    /// window is narrow enough that the sidebar opens as a drawer.
    fn thread_card_shown(&self, id: &str, drawer: bool, cx: &App) -> bool {
        let sidebar_shown = if drawer {
            self.compact_sidebar_open
        } else {
            self.sidebar_visible
        };
        sidebar_shown
            && viewport::sidebar_rows(self, &self.sidebar_shelves(cx), cx)
                .into_iter()
                .any(|row| {
                    matches!(row, viewport::SidebarRow::Thread { index, .. }
                        if self.threads[index].id == id)
                })
    }

    /// Whether the open thread menu's card is shown. The menu draws with it.
    pub(super) fn thread_menu_card_shown(&self, drawer: bool, cx: &App) -> bool {
        self.thread_menu_id
            .as_deref()
            .is_some_and(|id| self.thread_card_shown(id, drawer, cx))
    }

    /// Whether keyboard focus is on one of the thread menu's items.
    pub(super) fn thread_menu_has_focus(&self, window: &Window) -> bool {
        self.thread_menu_items
            .iter()
            .any(|item| item.is_focused(window))
    }

    /// Close the open thread menu and return focus to its card's button.
    pub(super) fn close_thread_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.thread_menu_id.take() {
            self.focus_thread_menu_button(&id, window, cx);
            cx.notify();
        }
    }

    /// Focus thread `id`'s "…" button. When an action moved the card out of
    /// the list (into a closed fold, say), focus the workspace instead: a
    /// handle that no longer draws would take every shortcut down with it.
    pub(super) fn focus_thread_menu_button(
        &self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let button = self
            .thread_card_shown(id, Self::sidebar_drawer_layout(window), cx)
            .then(|| self.threads.iter().find(|thread| thread.id == id))
            .flatten()
            .and_then(|thread| {
                self.sidebar_viewport
                    .borrow()
                    .menu_focus(thread.chat.entity_id())
            });
        match button {
            Some(button) => button.focus(window, cx),
            None => self.workspace_focus_handle.focus(window, cx),
        }
    }

    /// Whether keyboard focus is on one of the Apps popover's items.
    pub(super) fn sidebar_apps_menu_has_focus(&self, window: &Window) -> bool {
        self.sidebar_apps_items
            .iter()
            .any(|item| item.is_focused(window))
    }

    /// Close the footer Apps popover and return focus to its trigger button.
    pub(super) fn close_sidebar_apps_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.sidebar_apps_open {
            self.sidebar_apps_open = false;
            self.sidebar_apps_trigger_focus.focus(window, cx);
            cx.notify();
        }
    }

    fn toggle_sidebar_apps_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.sidebar_apps_open {
            self.close_sidebar_apps_menu(window, cx);
            return;
        }
        self.thread_menu_id = None;
        self.sidebar_apps_open = true;
        let focus_slot = SIDEBAR_APP_SPECS
            .iter()
            .find(|spec| {
                self.active_view.app_destination() == spec.view() && !self.settings_visible()
            })
            .map_or(0, |spec| spec.slot);
        self.sidebar_apps_items[focus_slot].focus(window, cx);
        cx.notify();
    }

    fn unread_pill_badge(selector: &'static str, unread: usize) -> Div {
        div()
            .debug_selector(move || selector.to_string())
            .h(px(SIDEBAR_BADGE_HEIGHT_PX))
            .min_w(px(SIDEBAR_BADGE_HEIGHT_PX))
            .px(px(SIDEBAR_BADGE_X_PADDING_PX))
            .rounded(px(SIDEBAR_BADGE_HEIGHT_PX / 2.0))
            .bg(theme::blueberry_400())
            .text_color(theme::longan_950())
            .text_size(px(SIDEBAR_BADGE_TEXT_PX))
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(px(SIDEBAR_BADGE_HEIGHT_PX))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .child(if unread > 99 {
                "99+".to_string()
            } else {
                unread.to_string()
            })
    }

    fn render_sidebar_apps_group_header(title: &'static str) -> AnyElement {
        bruhs_ui::eyebrow::eyebrow(title)
            .px(px(THREAD_MENU_ROW_X_PADDING_PX))
            .pt(px(4.0))
            .pb(px(3.0))
            .into_any_element()
    }

    fn render_sidebar_app_menu_row(
        &self,
        spec: SidebarAppSpec,
        unread: usize,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let view = spec.view();
        let active = self.active_view.app_destination() == view && !self.settings_visible();
        let focus = self.sidebar_apps_items[spec.slot].clone();
        let aria_label: SharedString = if spec.is_automations() {
            crate::views::reactive_automations::unread_label(spec.label, unread).into()
        } else {
            spec.label.into()
        };
        let run =
            move |this: &mut Workspace, window: &mut Window, cx: &mut Context<'_, Workspace>| {
                this.sidebar_apps_open = false;
                if matches!(spec.view(), AppView::Whiteboards { .. }) {
                    this.show_whiteboard(false, window, cx);
                } else {
                    this.activate_sidebar_view(spec.view(), window, cx);
                }
            };
        let run_for_key = run;
        div()
            .id(ElementId::Name(spec.selector.into()))
            .debug_selector(move || spec.selector.to_string())
            .track_focus(&focus)
            .tab_index(0)
            .role(Role::MenuItem)
            .aria_label(aria_label)
            .aria_selected(active)
            .h(px(SIDEBAR_APPS_ROW_PX))
            .w_full()
            .px(px(THREAD_MENU_ROW_X_PADDING_PX))
            .rounded(px(SIDEBAR_RADIUS_SEED_PX))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .cursor_pointer()
            .when(active, |el| el.bg(theme::selection()))
            .when(!active, |el| el.hover(|el| el.bg(theme::fill_hover())))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                cx.stop_propagation();
                if !event.is_keyboard() {
                    run(this, window, cx);
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if is_web_button_activation_key(event.keystroke.key.as_str()) {
                    window.prevent_default();
                    cx.stop_propagation();
                    run_for_key(this, window, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .flex_1()
                    .child(icon(
                        spec.icon_path,
                        SIDEBAR_ICON_PX,
                        if active {
                            theme::rambutan_100()
                        } else {
                            theme::rambutan_400()
                        },
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(SIDEBAR_LABEL_TEXT_PX))
                            .font_family(theme::UI_SMALL_FONT_FAMILY)
                            .when(active, |el| el.font_weight(FontWeight::MEDIUM))
                            .text_color(if active {
                                theme::rambutan_100()
                            } else {
                                theme::rambutan_200()
                            })
                            .child(spec.label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_shrink_0()
                    .when(spec.is_automations() && unread > 0, |el| {
                        el.child(Self::unread_pill_badge(
                            "desktop-sidebar-agent-workflows-badge",
                            unread,
                        ))
                    })
                    .when(active, |el| {
                        el.child(icon(
                            assets::CHECK_ICON_PATH,
                            SIDEBAR_APPS_CHECK_PX,
                            theme::persimmon_400(),
                        ))
                    }),
            )
            .into_any_element()
    }

    /// Floating grouped view-switcher popover anchored above the footer `Apps` trigger.
    fn render_sidebar_apps_menu(&self, unread: usize, cx: &Context<'_, Self>) -> AnyElement {
        let mut rows: Vec<AnyElement> = Vec::with_capacity(SIDEBAR_APP_SPECS.len() + 3);
        rows.push(Self::render_sidebar_apps_group_header("Workspace"));
        for spec in SIDEBAR_APP_SPECS
            .iter()
            .copied()
            .filter(|spec| spec.group == SidebarAppGroup::Workspace)
        {
            rows.push(self.render_sidebar_app_menu_row(spec, unread, cx));
        }
        rows.push(thread_menu_separator());
        rows.push(Self::render_sidebar_apps_group_header("Tools & agents"));
        for spec in SIDEBAR_APP_SPECS
            .iter()
            .copied()
            .filter(|spec| spec.group == SidebarAppGroup::ToolsAndAgents)
        {
            rows.push(self.render_sidebar_app_menu_row(spec, unread, cx));
        }
        div()
            .id("desktop-sidebar-apps-menu")
            .debug_selector(|| "desktop-sidebar-apps-menu".to_string())
            .key_context("SidebarAppsMenu")
            .w(px(SIDEBAR_APPS_MENU_WIDTH_PX))
            .p(px(6.0))
            .rounded(px(8.0))
            .bg(theme::longan_700())
            .border_1()
            .border_color(theme::ring_floating())
            .occlude()
            .flex()
            .flex_col()
            .gap(px(1.0))
            .role(Role::Menu)
            .aria_label("Apps")
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let modifiers = event.keystroke.modifiers;
                if modifiers.platform || modifiers.control || modifiers.alt || modifiers.function {
                    return;
                }
                if event.keystroke.key == "tab" {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.close_sidebar_apps_menu(window, cx);
                    return;
                }
                let current = this
                    .sidebar_apps_items
                    .iter()
                    .position(|item| item.is_focused(window));
                if let Some(next) = menu_step(
                    current,
                    this.sidebar_apps_items.len(),
                    event.keystroke.key.as_str(),
                ) {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.sidebar_apps_items[next].focus(window, cx);
                }
            }))
            .children(rows)
            .into_any_element()
    }

    /// The Apps switcher sits on the left and Usage and Settings sit on the right.
    fn render_sidebar_footer(&self, cx: &Context<'_, Self>) -> AnyElement {
        let unread = self.reactive_automations.read(cx).unread_count();
        let active_app = (!self.settings_visible())
            .then(|| {
                SIDEBAR_APP_SPECS
                    .iter()
                    .copied()
                    .find(|spec| self.active_view.app_destination() == spec.view())
            })
            .flatten();
        let trigger_highlighted = self.sidebar_apps_open || active_app.is_some();
        let trigger_icon_path =
            active_app.map_or(assets::LAYOUT_DASHBOARD_ICON_PATH, |spec| spec.icon_path);
        let trigger_label = active_app.map_or("Apps", |spec| spec.label);
        let trigger_aria: SharedString = if unread > 0 {
            crate::views::reactive_automations::unread_label(trigger_label, unread).into()
        } else if active_app.is_some() {
            format!("{trigger_label}, switch app").into()
        } else {
            "Apps".into()
        };

        let apps_trigger = on_press_view(
            div()
                .id("desktop-sidebar-apps-trigger")
                .debug_selector(|| "desktop-sidebar-apps-trigger".to_string())
                .track_focus(&self.sidebar_apps_trigger_focus)
                .w_full()
                .h(px(SIDEBAR_ICON_BUTTON_PX))
                .px(px(8.0))
                .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
                .border_1()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .cursor_pointer()
                .tab_index(0)
                .role(Role::Button)
                .aria_label(trigger_aria)
                .when(trigger_highlighted, |el| {
                    el.bg(if active_app.is_some() {
                        theme::selection()
                    } else {
                        theme::fill_hover()
                    })
                    .border_color(theme::longan_700().opacity(0.75))
                    .text_color(theme::rambutan_100())
                })
                .when(!trigger_highlighted, |el| {
                    el.bg(theme::longan_800().opacity(0.32))
                        .border_color(theme::longan_800().opacity(0.70))
                        .text_color(theme::rambutan_200())
                        .hover(|el| {
                            el.bg(theme::fill_hover())
                                .border_color(theme::longan_700().opacity(0.65))
                                .text_color(theme::rambutan_100())
                        })
                })
                .focus_visible(|el| el.border_color(theme::persimmon_400()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w_0()
                        .flex_1()
                        .child(icon(
                            trigger_icon_path,
                            SIDEBAR_ICON_PX,
                            if trigger_highlighted {
                                theme::rambutan_100()
                            } else {
                                theme::rambutan_400()
                            },
                        ))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(SIDEBAR_LABEL_TEXT_PX))
                                .font_family(theme::UI_SMALL_FONT_FAMILY)
                                .font_weight(FontWeight::MEDIUM)
                                .child(trigger_label),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .flex_shrink_0()
                        .when(unread > 0, |el| {
                            el.child(Self::unread_pill_badge(
                                "desktop-sidebar-apps-unread-badge",
                                unread,
                            ))
                        })
                        .child(icon(
                            assets::CHEVRON_DOWN_ICON_PATH,
                            SIDEBAR_APPS_CHEVRON_PX,
                            if trigger_highlighted {
                                theme::rambutan_300()
                            } else {
                                theme::rambutan_500()
                            },
                        )),
                ),
            cx,
            |this, window, cx| {
                this.toggle_sidebar_apps_menu(window, cx);
            },
        );

        let apps_slot = div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(apps_trigger)
            .when(self.sidebar_apps_open, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(px(SIDEBAR_ICON_BUTTON_PX))
                        .child(menu_popover::menu_popover(
                            size(px(SIDEBAR_APPS_MENU_WIDTH_PX), px(SIDEBAR_ICON_BUTTON_PX)),
                            self.render_sidebar_apps_menu(unread, cx),
                        )),
                )
            });

        let settings_active = self.settings_visible();
        let settings_label = self.ui_language().text("Settings");
        let settings = div()
            .id("desktop-sidebar-nav-settings")
            .debug_selector(|| "desktop-sidebar-nav-settings".to_string())
            .size(px(SIDEBAR_ICON_BUTTON_PX))
            .flex_shrink_0()
            .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
            .flex()
            .items_center()
            .justify_center()
            .text_color(if settings_active {
                theme::rambutan_100()
            } else {
                theme::rambutan_500()
            })
            .when(settings_active, |el| el.bg(theme::selection()))
            .when(!settings_active, |el| {
                el.hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
            })
            .tab_index(0)
            .role(Role::Tab)
            .aria_label(settings_label)
            .aria_selected(settings_active)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .tooltip(move |window, cx| {
                bruhs_ui::tooltip::Tooltip::new(settings_label).build(window, cx)
            })
            .cursor_pointer()
            .map(|el| {
                on_press_view(el, cx, |this, window, cx| {
                    this.open_settings(&OpenSettings, window, cx);
                })
            })
            .child(icon(
                "icons/settings.svg",
                SIDEBAR_ICON_PX,
                if settings_active {
                    theme::rambutan_100()
                } else {
                    theme::rambutan_500()
                },
            ));
        let usage = on_press_view(
            bruhs_ui::press::focusable_control(
                div()
                    .id("desktop-sidebar-nav-usage")
                    .debug_selector(|| "desktop-sidebar-nav-usage".into())
                    .track_focus(&self.usage_hubs.dashboard_footer_focus)
                    .size(px(SIDEBAR_ICON_BUTTON_PX))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(SIDEBAR_RADIUS_GRAPE_PX))
                    .hover(|el| el.bg(theme::fill_hover()))
                    .child(icon(
                        bruhs_ui::icons::GAUGE,
                        SIDEBAR_ICON_PX,
                        theme::rambutan_500(),
                    )),
                Role::Button,
                self.ui_language().text("Usage"),
                bruhs_ui::press::Interactivity::Enabled,
            )
            .tooltip(|window, cx| bruhs_ui::tooltip::Tooltip::new("Usage").build(window, cx)),
            cx,
            |this, window, cx| {
                this.usage_hubs.dashboard_footer_focus.focus(window, cx);
                this.open_usage_dashboard(window, cx);
            },
        );
        let utilities = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .flex_shrink_0()
            .child(usage)
            .child(settings);

        div()
            .id("sidebar-footer")
            .debug_selector(|| "desktop-sidebar-footer".to_string())
            .role(Role::Group)
            .aria_label("Views")
            .px(px(SIDEBAR_FOOTER_PADDING_PX))
            .py(px(SIDEBAR_FOOTER_PADDING_PX))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .flex_shrink_0()
            .child(apps_slot)
            .child(utilities)
            .into_any_element()
    }

    /// Footer nav: primary views switch like the top bar used to; web-only
    /// views show their placeholder page.
    pub(super) fn activate_sidebar_view(
        &mut self,
        view: AppView,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.task_thread_view = None;
        match view {
            AppView::Crew => self.open_crew_app(window, cx),
            AppView::Today
            | AppView::Chat
            | AppView::Tasks
            | AppView::Calendar
            | AppView::Terminal => {
                self.activate_primary_view(view, window, cx);
            }
            other => {
                let focus_search = other == AppView::Search;
                if focus_search {
                    // Refresh once on entry. Query keystrokes then touch only the
                    // normalized index; MeetingsHub revisions cover background data.
                    self.universal_search_index.replace(None);
                }
                self.active_view = other;
                self.compact_sidebar_open = false;
                self.close_transient_surfaces();
                self.persist_and_notify(cx);
                if focus_search {
                    // Web `search_page` autofocuses its query input.
                    self.search_query_input
                        .update(cx, |input, cx| input.focus(window, cx));
                }
            }
        }
    }
}

impl Workspace {
    /// The sidebar title search; edits redraw the list.
    pub(super) fn new_sidebar_search(
        language: crate::views::language::Language,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Entity<InputState> {
        let sidebar_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(language.text(SIDEBAR_SEARCH_PLACEHOLDER))
        });
        subscriptions.push(redraw_on_edit(&sidebar_search, window, cx));
        sidebar_search
    }
}

#[cfg(test)]
mod tests {
    use super::{status_pulse_opacity, thread_matches, CardStatus};
    use crate::app_state::DesktopState;

    #[test]
    fn the_agent_status_says_who_needs_you_first() {
        let activity = |working, waiting| super::AgentActivity {
            working,
            waiting,
            first_waiting: None,
        };
        assert_eq!(activity(0, 0).label(), None);
        assert_eq!(activity(2, 0).label().as_deref(), Some("2 working"));
        assert_eq!(activity(0, 1).label().as_deref(), Some("1 needs you"));
        assert_eq!(
            activity(3, 1).label().as_deref(),
            Some("1 needs you, 3 working")
        );
    }

    #[gpui::test]
    fn each_app_shows_only_its_own_list(cx: &mut gpui::TestAppContext) {
        use bruhs_models::AppView;
        let (workspace, cx, _, _) = super::super::tests::thread_menu_workspace(cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-sidebar-threads").is_some());
        assert!(cx.debug_bounds("desktop-sidebar-search").is_some());
        assert!(cx.debug_bounds("desktop-crew-rail").is_none());
        for (view, mode) in [
            (AppView::Inbox, super::SidebarMode::Inbox),
            (AppView::Calendar, super::SidebarMode::Calendar),
            (AppView::Tasks, super::SidebarMode::Tasks),
            (AppView::Meetings, super::SidebarMode::Meetings),
            (AppView::Crew, super::SidebarMode::Crew),
            (AppView::Knowledge, super::SidebarMode::Knowledge),
            (AppView::Life, super::SidebarMode::Life),
            (AppView::Search, super::SidebarMode::Search),
            (AppView::People, super::SidebarMode::People),
            (AppView::Automations, super::SidebarMode::Automations),
            (AppView::Today, super::SidebarMode::Today),
        ] {
            workspace.update_in(cx, |workspace, window, cx| {
                workspace.activate_sidebar_view(view.clone(), window, cx);
                assert_eq!(workspace.sidebar_mode(), mode, "{view:?}");
            });
            cx.run_until_parked();
            assert!(
                cx.debug_bounds("desktop-sidebar-threads").is_none(),
                "{view:?} draws no threads"
            );
            assert!(
                cx.debug_bounds("desktop-sidebar-search").is_none(),
                "{view:?} has no thread search"
            );
            assert_eq!(
                cx.debug_bounds("desktop-crew-rail").is_some(),
                mode == super::SidebarMode::Crew,
                "{view:?}: the crew only in Crew"
            );
            assert_eq!(
                cx.debug_bounds("desktop-inbox-sidebar").is_some(),
                mode == super::SidebarMode::Inbox,
                "{view:?}: the Inbox views only in Inbox"
            );
            assert_eq!(
                cx.debug_bounds("desktop-calendar-sidebar").is_some(),
                mode == super::SidebarMode::Calendar,
                "{view:?}: the month and calendars only in Calendar"
            );
            assert_eq!(
                cx.debug_bounds("desktop-project-sidebar").is_some(),
                mode == super::SidebarMode::Tasks,
                "{view:?}: the projects only in Tasks"
            );
            assert_eq!(
                cx.debug_bounds("desktop-meetings-sidebar").is_some(),
                mode == super::SidebarMode::Meetings,
                "{view:?}: the folders only in Meetings"
            );
            assert_eq!(
                cx.debug_bounds("desktop-knowledge-sidebar").is_some(),
                mode == super::SidebarMode::Knowledge,
                "{view:?}: the record kinds only in Knowledge"
            );
            assert_eq!(
                cx.debug_bounds("desktop-life-sidebar").is_some(),
                mode == super::SidebarMode::Life,
                "{view:?}: Finance and Health only in Life"
            );
            for (selector, own) in [
                ("desktop-search-sidebar", super::SidebarMode::Search),
                ("desktop-people-sidebar", super::SidebarMode::People),
                (
                    "desktop-automations-sidebar",
                    super::SidebarMode::Automations,
                ),
                ("desktop-today-sidebar", super::SidebarMode::Today),
            ] {
                assert_eq!(
                    cx.debug_bounds(selector).is_some(),
                    mode == own,
                    "{view:?}: {selector} only in its own app"
                );
            }
            assert!(cx.debug_bounds("desktop-sidebar-apps-trigger").is_some());
        }
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.activate_sidebar_view(AppView::Chat, window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-sidebar-threads").is_some());
    }

    #[gpui::test]
    fn sidebar_unpinned_card_hover_shows_details_and_keeps_quick_actions_local(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::Modifiers;
        let (workspace, cx, selected, target) = super::super::tests::thread_menu_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            workspace.threads[1].branch = Some("main".into());
            cx.notify();
        });
        cx.run_until_parked();
        let key = super::element_key(&target);
        let selector = |name| Box::leak(format!("desktop-thread-{name}-{key}").into_boxed_str());
        let row = cx.debug_bounds(selector("row")).unwrap();
        cx.simulate_mouse_move(row.center(), None, Modifiers::default());
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(500));
        cx.run_until_parked();
        let hover = cx.debug_bounds("desktop-sidebar-thread-hover").unwrap();
        let row = cx.debug_bounds(selector("row")).unwrap();
        assert!(hover.left() >= row.right());
        assert!((hover.top() - row.top()).abs() <= gpui::px(1.));

        let snooze = cx.debug_bounds(selector("quick-snooze")).unwrap();
        let project = cx
            .debug_bounds(Box::leak(
                format!("desktop-thread-card-project-{key}").into_boxed_str(),
            ))
            .unwrap();
        assert!(project.right() <= snooze.left());
        let settle = cx.debug_bounds(selector("quick-settle")).unwrap();
        let icon = cx.debug_bounds(selector("quick-settle-icon")).unwrap();
        let label = cx.debug_bounds(selector("quick-settle-label")).unwrap();
        let padding = super::px(super::SIDEBAR_CARD_SETTLE_X_PADDING_PX);
        assert!(icon.left() - settle.left() >= padding - gpui::px(1.));
        assert!(settle.right() - label.right() >= padding - gpui::px(1.));
        cx.simulate_click(snooze.center(), Modifiers::default());
        cx.run_until_parked();
        let menu = cx.debug_bounds("desktop-thread-menu").unwrap();
        assert!((menu.left() - snooze.left()).abs() <= gpui::px(1.));
        assert!(cx.debug_bounds("desktop-thread-menu-hour").is_some());
        assert!(cx.debug_bounds("desktop-thread-menu-pin").is_none());
        assert!(cx.debug_bounds("desktop-sidebar-thread-hover").is_none());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.simulate_mouse_move(row.center(), None, Modifiers::default());
        cx.run_until_parked();
        let settle = cx.debug_bounds(selector("quick-settle")).unwrap();
        cx.simulate_click(settle.center(), Modifiers::default());
        workspace.read_with(cx, |workspace, _| {
            assert_eq!(
                workspace.active_thread_id.as_deref(),
                Some(selected.as_str())
            );
            assert!(
                workspace
                    .threads
                    .iter()
                    .find(|thread| thread.id == target)
                    .unwrap()
                    .settled
            );
        });
    }

    #[gpui::test]
    fn sidebar_card_keeps_only_the_provider_logo_when_the_model_name_cannot_fit(
        cx: &mut gpui::TestAppContext,
    ) {
        let (workspace, cx, _, _) = super::super::tests::thread_menu_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            let thread = &mut workspace.threads[1];
            thread.branch = Some("main".into());
            thread
                .chat
                .update(cx, |chat, _| chat.model_id = "claude-sonnet-4-6".into());
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-thread-card-model-name").is_some());

        workspace.update(cx, |workspace, cx| {
            workspace.threads[1].branch = Some("feature/longer-project-checkout-names".into());
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("desktop-thread-card-model-name").is_none());
        let model = cx.debug_bounds("desktop-thread-card-model").unwrap();
        assert_eq!(
            model.size.width,
            super::px(crate::assets::PROVIDER_LOGO_SIZE_PX)
        );
    }

    #[gpui::test]
    fn sidebar_card_uses_the_recorded_models_and_handoff_origin(cx: &mut gpui::TestAppContext) {
        use crate::views::chat::Message;
        let (workspace, cx, parent, child) = super::super::tests::thread_menu_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            workspace
                .thread_origins
                .insert(child, super::super::thread_details::Origin::Handoff(parent));
            let source = &workspace.threads[0];
            source.chat.update(cx, |chat, _| {
                chat.messages.push(Message::assistant_streaming(
                    1,
                    Some("claude-sonnet-4-6".into()),
                ));
            });
            let target = &workspace.threads[1];
            target
                .chat
                .update(cx, |chat, _| chat.model_id = "gpt-5.4".into());
            let draft = workspace.card_identity(target, cx);
            assert!(draft.has_meta);
            assert_eq!(draft.model.id, "gpt-5.4");
            assert!(draft.model.description(cx).contains("Handoff parent model"));
            target.chat.update(cx, |chat, _| {
                chat.messages
                    .push(Message::assistant_streaming(2, Some("gpt-5.4".into())));
                chat.messages.push(Message::assistant_streaming(
                    3,
                    Some("claude-opus-4-6".into()),
                ));
                chat.model_id = "claude-sonnet-4-6".into();
            });
            let recorded = workspace.card_identity(target, cx);
            assert_eq!(recorded.model.id, "claude-opus-4-6");
            assert!(recorded.model.description(cx).contains("Earlier model:"));
        });
    }

    /// Web `bruhs-status-pulse`'s keyframes.
    #[test]
    fn the_working_mark_pulses_like_web() {
        assert_eq!(status_pulse_opacity(0.0), 1.0);
        assert_eq!(status_pulse_opacity(0.39), 1.0);
        assert!((status_pulse_opacity(0.45) - 0.725).abs() < 1e-4);
        assert_eq!(status_pulse_opacity(0.5), 0.45);
        assert_eq!(status_pulse_opacity(0.89), 0.45);
        assert!((status_pulse_opacity(0.95) - 0.725).abs() < 1e-4);
        assert!((status_pulse_opacity(1.0) - 1.0).abs() < 1e-4);
    }

    /// Like web's `animate-status-pulse`, a Working card's mark pulses
    /// unless the system asks for reduced motion; the mark itself stays.
    #[gpui::test]
    fn the_working_mark_pulses_only_with_motion(cx: &mut gpui::TestAppContext) {
        use super::super::{element_key, performance_tests::fixture};
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let id = workspace.update_in(cx, |workspace, window, cx| {
            workspace.new_thread_in_project("proj".into(), "/tmp/bruhs-pulse".into(), window, cx);
            let thread = workspace.threads.last().expect("a thread");
            thread.chat.update(cx, |chat, _| chat.is_streaming = true);
            let id = thread.id.clone();
            workspace.sidebar_working_open = true;
            cx.notify();
            id
        });
        let key = element_key(&id);
        let pulse: &'static str =
            Box::leak(format!("desktop-thread-card-pulse-{key}").into_boxed_str());
        let mark: &'static str =
            Box::leak(format!("desktop-thread-card-status-{key}").into_boxed_str());
        for reduced in [false, true] {
            cx.update(|_, cx| crate::motion::set_reduced_motion(reduced, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds(mark).is_some(), "the Working mark shows");
            assert_eq!(
                cx.debug_bounds(pulse).is_some(),
                !reduced,
                "reduced: {reduced}"
            );
        }
    }

    #[gpui::test]
    fn thread_with_running_teamwork_task_shows_working_status_after_turn_ends(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::super::{element_key, performance_tests::fixture};
        let (workspace, cx) = fixture(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let (id, task_id) = workspace.update_in(cx, |workspace, window, cx| {
            workspace.new_thread_in_project(
                "proj".into(),
                "/tmp/bruhs-teamwork".into(),
                window,
                cx,
            );
            let thread = workspace.threads.last().expect("a thread");
            let id = thread.id.clone();
            let task = cx.global::<DesktopState>().app.registry().register(
                id.clone(),
                bruhs_core::TaskKind::Swarm,
                "builder-1",
                serde_json::json!({ "worker_name": "builder-1", "persists_after_turn": true }),
            );
            workspace.sidebar_working_open = true;
            cx.notify();
            (id, task.id)
        });
        cx.run_until_parked();
        let key = element_key(&id);
        let mark: &'static str =
            Box::leak(format!("desktop-thread-card-status-{key}").into_boxed_str());
        assert!(
            cx.debug_bounds(mark).is_some(),
            "Working mark must show while teamwork worker runs even when not streaming"
        );
        assert!(
            cx.debug_bounds("desktop-chat-active-runs").is_some(),
            "Active runs strip must surface running background tasks directly in chat"
        );
        workspace.update_in(cx, |workspace, _window, cx| {
            let thread = workspace.threads.iter().find(|t| t.id == id).unwrap();
            assert!(!thread.chat.read(cx).is_streaming);
            assert_eq!(workspace.card_status(thread, cx), CardStatus::Working);
            cx.global::<DesktopState>()
                .app
                .registry()
                .stop_task(&task_id)
                .unwrap();
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("desktop-chat-active-runs").is_none(),
            "Active runs strip hides once all background runs stop"
        );
        workspace.update_in(cx, |workspace, _window, cx| {
            let thread = workspace.threads.iter().find(|t| t.id == id).unwrap();
            assert_ne!(workspace.card_status(thread, cx), CardStatus::Working);
        });
    }

    #[test]
    fn search_matches_titles_and_project_names() {
        assert!(thread_matches("bruhs", "Fix login", ""));
        assert!(thread_matches("", "Groceries", "  "));
        assert!(thread_matches("bruhs", "Add tests", "TEST"));
        assert!(thread_matches("bruhs-ai", "Fix login", "Bruhs"));
        assert!(!thread_matches("bruhs", "Add tests", "login"));
        assert!(!thread_matches("", "Groceries", "bruhs"));
    }
}
