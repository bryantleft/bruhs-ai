//! Bruhs-styled dropdown for settings rows: a trigger showing the current
//! label, and — while open — an inline listbox with optional group headers
//! and per-option descriptions. The owning view holds the value and open
//! state; the element retains focus targets and scroll position across renders.

use crate::zoom::px;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use crate::{input::InputState, scroll::Scrollbar};
use gpui::prelude::*;
use gpui::*;

use crate::{icons, theme};

mod navigation;
#[cfg(test)]
use navigation::navigation_index;
use navigation::{DropdownKeyboard, ListFocus};

const TRIGGER_HEIGHT_PX: f32 = theme::CONTROL_PX;
const TRIGGER_RADIUS_PX: f32 = 8.0;
/// A disabled trigger, as the bruhs `.select:has(> select:disabled)`.
const TRIGGER_DISABLED_OPACITY: f32 = 0.6;
const LIST_MAX_HEIGHT_PX: f32 = 420.0;
/// Menu and listbox surface radius (`rounded-lychee`, the bruhs `.popover`).
const LIST_RADIUS_PX: f32 = 14.0;
/// Row labels use the interface label size; descriptions the small size.
const OPTION_TEXT_SIZE_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
const OPTION_DESCRIPTION_TEXT_SIZE_PX: f32 = 12.0;
/// Row radius (`rounded-grape`, the bruhs `.menu-item`).
const OPTION_RADIUS_PX: f32 = 8.0;
const GROUP_TEXT_SIZE_PX: f32 = 12.0;

pub struct DropdownOption {
    pub value: SharedString,
    pub label: String,
    pub description: Option<String>,
}

impl DropdownOption {
    /// Match every search word against the group, display name, id or details.
    pub fn matches_search(&self, group: Option<&str>, query: &str) -> bool {
        let haystack = format!(
            "{} {} {} {}",
            group.unwrap_or_default(),
            self.label,
            self.value,
            self.description.as_deref().unwrap_or_default()
        )
        .to_lowercase();
        query
            .split_whitespace()
            .all(|word| haystack.contains(&word.to_lowercase()))
    }
}

pub struct DropdownGroup {
    /// Header above the group, shown as written; `None` for a flat list.
    pub label: Option<SharedString>,
    /// Glyph rendered before the header (provider logo).
    pub mark: Option<AnyElement>,
    pub options: Vec<DropdownOption>,
}

pub type ToggleHandler = Rc<dyn Fn(&mut Window, &mut App)>;
pub type SelectHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Label of `value` in `groups`, for the trigger.
pub fn current_label(groups: &[DropdownGroup], value: &str) -> Option<String> {
    groups
        .iter()
        .flat_map(|g| g.options.iter())
        .find(|o| o.value.as_ref() == value)
        .map(|o| o.label.clone())
}

/// Whether a dropdown's listbox is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listbox {
    Popover,
    Open,
    Closed,
}

impl Listbox {
    pub fn open_if(open: bool) -> Self {
        if open {
            Self::Open
        } else {
            Self::Closed
        }
    }
}

/// Trigger + (when open) listbox stacked inline. `id` doubles as the
/// debug-selector prefix: `{id}` (trigger), `{id}-list`, `{id}-option-{value}`.
pub fn dropdown(
    id: impl Into<SharedString>,
    aria_label: &str,
    value: &str,
    groups: Vec<DropdownGroup>,
    listbox: Listbox,
    on_toggle: ToggleHandler,
    on_select: SelectHandler,
) -> AnyElement {
    Dropdown::new(id, aria_label, value, groups, listbox, on_toggle, on_select).into_any_element()
}

struct DropdownFocus {
    selection_revealed: bool,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    trigger: FocusHandle,
    options: HashMap<SharedString, FocusHandle>,
    scroll: ScrollHandle,
}

#[derive(Clone)]
struct OptionFocus {
    value: SharedString,
    handle: FocusHandle,
    row: usize,
}

type OptionElement = Rc<dyn Fn(&str) -> Option<AnyElement>>;

struct ListNavigation {
    action_menu: bool,
    destructive_command: Option<SharedString>,
    option_mark: Option<OptionElement>,
    accessory: Option<OptionElement>,
    focus: ListFocus,
    unavailable: Option<SharedString>,
    tab_stops: bool,
    max_height: Pixels,
}

type FocusTargets = (FocusHandle, ListFocus, Rc<Cell<Bounds<Pixels>>>);

fn focus_targets(
    id: &str,
    groups: &[DropdownGroup],
    unavailable: Option<&str>,
    reveal: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) -> FocusTargets {
    let state = window.use_keyed_state(SharedString::from(format!("{id}-focus")), cx, |_, cx| {
        DropdownFocus {
            selection_revealed: false,
            bounds: Rc::new(Cell::new(Bounds::default())),
            trigger: cx.focus_handle().tab_index(0).tab_stop(true),
            options: HashMap::new(),
            scroll: ScrollHandle::new(),
        }
    });
    state.update(cx, |state, cx| {
        let mut targets = Vec::new();
        let mut current_values = HashSet::new();
        let mut row = 0;
        for group in groups {
            row += usize::from(group.label.is_some());
            for option in &group.options {
                if Some(option.value.as_ref()) == unavailable {
                    row += 1;
                    continue;
                }
                current_values.insert(option.value.clone());
                let handle = state
                    .options
                    .entry(option.value.clone())
                    .or_insert_with(|| cx.focus_handle())
                    .clone();
                targets.push(OptionFocus {
                    value: option.value.clone(),
                    handle,
                    row,
                });
                row += 1;
            }
        }
        if !state.selection_revealed {
            if let Some(target) = targets
                .iter()
                .find(|row| Some(row.value.as_ref()) == reveal)
            {
                // The first layout establishes the list viewport and its scroll axis.
                let scroll = state.scroll.clone();
                let row = target.row;
                window.defer(cx, move |window, _| {
                    scroll.scroll_to_item(row);
                    window.refresh();
                });
            }
        }
        state.selection_revealed = reveal.is_some();
        state
            .options
            .retain(|value, _| current_values.contains(value));
        (
            state.trigger.clone(),
            ListFocus {
                targets: targets.into(),
                scroll: state.scroll.clone(),
            },
            state.bounds.clone(),
        )
    })
}

struct GroupSelection {
    summary: String,
    checked: Vec<SharedString>,
    defaults: Vec<SharedString>,
}

#[derive(Clone, Copy)]
enum TriggerIcon {
    Leading(&'static str),
    Only(&'static str),
    Actions(&'static str),
}

/// How a dropdown fits into the surrounding interface.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum DropdownTriggerVariant {
    /// An outlined select field with a down chevron.
    #[default]
    Field,
    /// A borderless toolbar select with a down chevron.
    Toolbar,
    /// A two-line settings row with a side submenu and a right chevron.
    Submenu,
}

#[derive(IntoElement)]
pub struct Dropdown {
    id: SharedString,
    label: SharedString,
    value: String,
    groups: Vec<DropdownGroup>,
    listbox: Listbox,
    on_toggle: ToggleHandler,
    on_select: SelectHandler,
    search: Option<(Entity<InputState>, &'static str, Option<FocusHandle>)>,
    compact: bool,
    trigger_variant: DropdownTriggerVariant,
    start_at_selection: bool,
    end_aligned_min_width: Option<Pixels>,
    roving_focus: Option<(FocusHandle, bool)>,
    trigger_icon: Option<TriggerIcon>,
    destructive_command: Option<SharedString>,
    group_selection: Option<GroupSelection>,
    sidebar: Option<(AnyElement, FocusHandle)>,
    option_mark: Option<OptionElement>,
    accessory: Option<OptionElement>,
    placeholder: Option<&'static str>,
    empty_label: &'static str,
    trigger_label: Option<String>,
    unavailable: Option<SharedString>,
    disabled: bool,
}

impl Dropdown {
    pub fn new(
        id: impl Into<SharedString>,
        label: &str,
        value: &str,
        groups: Vec<DropdownGroup>,
        listbox: Listbox,
        on_toggle: ToggleHandler,
        on_select: SelectHandler,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.to_owned().into(),
            value: value.into(),
            groups,
            listbox,
            on_toggle,
            on_select,
            search: None,
            sidebar: None,
            option_mark: None,
            accessory: None,
            placeholder: None,
            compact: false,
            trigger_variant: DropdownTriggerVariant::default(),
            start_at_selection: false,
            end_aligned_min_width: None,
            roving_focus: None,
            trigger_icon: None,
            destructive_command: None,
            group_selection: None,
            empty_label: "No matches",
            trigger_label: None,
            unavailable: None,
            disabled: false,
        }
    }

    /// Dim the trigger and ignore presses and keys; the listbox stays closed.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Display the effective selection when the saved preference falls back.
    pub fn selection_label(mut self, label: String, unavailable: Option<&str>) -> Self {
        self.trigger_label = Some(label);
        self.unavailable = unavailable.map(|value| SharedString::from(value.to_owned()));
        self
    }

    /// Widen a floating picker and line up its trailing edge with the trigger.
    pub fn end_aligned_popover(mut self, width: Pixels) -> Self {
        self.end_aligned_min_width = Some(width);
        self
    }

    /// Let a parent move focus between closed controls with Up and Down.
    pub fn roving_focus(mut self, focus: FocusHandle, tab_stop: bool) -> Self {
        self.roving_focus = Some((focus, tab_stop));
        self
    }

    /// Fit this trigger to its text when several controls share a row.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Choose the trigger presentation. Field is the default.
    pub fn trigger_variant(mut self, variant: DropdownTriggerVariant) -> Self {
        self.trigger_variant = variant;
        self
    }

    /// Use a compact icon trigger. The tooltip and accessibility value retain the selected label.
    pub fn icon_trigger(mut self, path: &'static str) -> Self {
        self.trigger_icon = Some(TriggerIcon::Only(path));
        self.compact = true;
        self
    }

    /// Open a menu of commands and move focus to its first item.
    pub fn action_menu(
        self,
        icon: &'static str,
        draw: impl Fn(&str) -> AnyElement + 'static,
        destructive_command: Option<&str>,
    ) -> Self {
        let mut this = self.option_mark(draw);
        this.destructive_command =
            destructive_command.map(|cmd| SharedString::from(cmd.to_owned()));
        this.trigger_icon = Some(TriggerIcon::Actions(icon));
        this.compact = true;
        this
    }

    /// Show an icon to the left of the selected value.
    pub fn leading_icon(mut self, path: &'static str) -> Self {
        self.trigger_icon = Some(TriggerIcon::Leading(path));
        self
    }

    /// Show a summary on the trigger and mark the selections in the other groups.
    pub fn group_selection(
        mut self,
        summary: String,
        checked: Vec<SharedString>,
        defaults: Vec<SharedString>,
    ) -> Self {
        self.group_selection = Some(GroupSelection {
            summary,
            checked,
            defaults,
        });
        self
    }

    pub fn search_field(mut self, input: &Entity<InputState>, name: &'static str) -> Self {
        self.search = Some((input.clone(), name, None));
        self
    }

    /// The owner observes the query, clears it and focuses it when opening.
    pub fn searchable(
        mut self,
        input: &Entity<InputState>,
        name: &'static str,
        trigger: &FocusHandle,
    ) -> Self {
        self.search = Some((input.clone(), name, Some(trigger.clone())));
        self
    }

    pub fn option_accessories(
        mut self,
        sidebar: Option<(AnyElement, FocusHandle)>,
        build: impl Fn(&str) -> Option<AnyElement> + 'static,
    ) -> Self {
        self.sidebar = sidebar;
        self.accessory = Some(Rc::new(build));
        self
    }

    /// Reveal the selected row on opening and start keyboard navigation there.
    pub(crate) fn start_at_selection(mut self) -> Self {
        self.start_at_selection = true;
        self
    }

    /// Draw a file or object icon before the selection and each option.
    pub fn option_mark<T: Into<Option<AnyElement>>>(
        mut self,
        draw: impl Fn(&str) -> T + 'static,
    ) -> Self {
        self.option_mark = Some(Rc::new(move |value| draw(value).into()));
        self
    }

    pub fn empty_label(mut self, text: &'static str) -> Self {
        self.empty_label = text;
        self
    }

    pub fn placeholder(mut self, label: &'static str) -> Self {
        self.placeholder = Some(label);
        self
    }
}

impl RenderOnce for Dropdown {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let grouped = self.group_selection.take();
        let summary = self
            .trigger_label
            .take()
            .or_else(|| grouped.as_ref().map(|g| g.summary.clone()));
        let label = summary
            .or_else(|| current_label(&self.groups, &self.value))
            .unwrap_or_else(|| {
                if self.value.is_empty() {
                    self.placeholder.unwrap_or_default().to_owned()
                } else {
                    self.value.clone()
                }
            });
        if let Some((query, _, _)) = &self.search {
            let text = query.read(cx).value().to_lowercase();
            if self.listbox != Listbox::Closed && !text.trim().is_empty() {
                for group in &mut self.groups {
                    let group_label = group.label.as_deref();
                    group
                        .options
                        .retain(|option| option.matches_search(group_label, &text));
                }
                self.groups.retain(|g| !g.options.is_empty());
            }
        }
        let reveal = (self.start_at_selection && self.listbox != Listbox::Closed)
            .then_some(self.value.as_str());
        let (trigger_focus, list_focus, bounds) = focus_targets(
            self.id.as_ref(),
            &self.groups,
            self.unavailable.as_deref(),
            reveal,
            window,
            cx,
        );
        let trigger_focus = self
            .search
            .as_ref()
            .and_then(|(_, _, trigger)| trigger.clone())
            .or_else(|| self.roving_focus.as_ref().map(|(focus, _)| focus.clone()))
            .unwrap_or(trigger_focus);
        let roving = self.roving_focus.is_some();
        let selected = list_focus
            .targets
            .iter()
            .position(|target| target.value.as_ref() == self.value)
            .unwrap_or(0);
        let search_start = if self.start_at_selection
            && self
                .search
                .as_ref()
                .is_some_and(|(field, _, _)| field.read(cx).value().trim().is_empty())
        {
            selected
        } else {
            0
        };
        let disabled = self.disabled;
        let open = self.listbox != Listbox::Closed && !disabled;
        let action_menu = matches!(self.trigger_icon, Some(TriggerIcon::Actions(_)));
        let has_accessories = self.accessory.is_some();
        let keyboard = Rc::new(DropdownKeyboard::new(
            list_focus,
            trigger_focus.clone(),
            self.on_toggle.clone(),
            self.on_select.clone(),
            navigation::KeyboardOptions {
                search: self.search.as_ref().map(|(field, _, _)| field.clone()),
                search_start,
                selected,
                open,
                roving,
                action_menu,
                has_accessories,
            },
        ));
        let trigger_bounds = bounds.clone();
        let trigger = dropdown_trigger(
            TriggerProps {
                id: self.id.clone(),
                aria_label: self.label.clone(),
                label,
                icon: self.trigger_icon,
                mark: self
                    .option_mark
                    .as_ref()
                    .filter(|_| self.trigger_icon.is_none())
                    .and_then(|draw| draw(&self.value)),
                open,
                compact: self.compact,
                variant: self.trigger_variant,
                disabled,
            },
            &trigger_focus,
        )
        .when_some(self.roving_focus.as_ref(), |el, (_, tab_stop)| {
            el.tab_stop(*tab_stop)
        })
        .when(disabled, |el| el.tab_stop(false));
        let trigger = if disabled {
            trigger
        } else {
            keyboard.bind_trigger(trigger)
        };

        let container = div()
            .relative()
            .on_children_prepainted(move |children, _, _| {
                if let Some(trigger) = children.first() {
                    trigger_bounds.set(*trigger);
                }
            })
            .when(!self.compact, |el| el.w_full())
            .max_w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1();
        keyboard
            .bind_container(container)
            .child(trigger)
            .when(open, |el| {
                el.child(self.render_panel(grouped.as_ref(), &keyboard, bounds, window))
            })
    }
}

impl Dropdown {
    fn render_panel(
        self,
        grouped: Option<&GroupSelection>,
        keyboard: &Rc<DropdownKeyboard>,
        bounds: Rc<Cell<Bounds<Pixels>>>,
        window: &Window,
    ) -> AnyElement {
        let submenu = self.trigger_variant == DropdownTriggerVariant::Submenu;
        let floating = self.listbox == Listbox::Popover || submenu;
        let roving = self.roving_focus.is_some();
        let has_accessories = self.accessory.is_some();
        let action_menu = matches!(self.trigger_icon, Some(TriggerIcon::Actions(_)));
        let rail_focus = self.sidebar.as_ref().map(|(_, focus)| focus.clone());
        let search = self.search.map(|(input, name, _)| {
            keyboard.search_field(input, name, rail_focus, self.start_at_selection)
        });
        let empty = keyboard.list.targets.is_empty() && search.is_some();
        let model_options_menu = floating && grouped.is_some();
        let max_height = if floating {
            use bruhs_models::logic::menu::{MENU_GAP_PX, MENU_WINDOW_MARGIN_PX};
            use bruhs_models::num::ToFloatLossy;
            let trigger = bounds.get();
            let room = trigger
                .top()
                .max(window.viewport_size().height - trigger.bottom());
            let inset =
                crate::zoom::window_px((MENU_GAP_PX + MENU_WINDOW_MARGIN_PX).to_f32_lossy());
            // The search field and its padding share the popover with the list.
            let search_height = if search.is_some() {
                px(theme::CONTROL_PX + 8.)
            } else {
                Pixels::ZERO
            };
            let available = (room - inset - search_height).max(px(TRIGGER_HEIGHT_PX));
            if model_options_menu {
                available
            } else {
                available.min(px(LIST_MAX_HEIGHT_PX))
            }
        } else {
            px(LIST_MAX_HEIGHT_PX)
        };
        let list = render_dropdown_list(
            self.id.as_ref(),
            self.label,
            &self.value,
            grouped,
            self.groups,
            keyboard.select.clone(),
            ListNavigation {
                action_menu,
                destructive_command: self.destructive_command,
                option_mark: self.option_mark,
                accessory: self.accessory,
                focus: keyboard.list.clone(),
                unavailable: self.unavailable,
                tab_stops: false,
                max_height,
            },
        );
        let list = if let Some(search) = search {
            div()
                .flex()
                .flex_col()
                .rounded(px(LIST_RADIUS_PX))
                .bg(theme::surface_floating())
                .child(search)
                .when(empty, |el| {
                    el.child(
                        div()
                            .p_2()
                            .text_color(theme::rambutan_400())
                            .child(self.empty_label),
                    )
                })
                .when(!empty, |el| el.child(list))
                .into_any_element()
        } else {
            list
        };
        let list = if let Some((sidebar, _)) = self.sidebar {
            div()
                .flex()
                .rounded(px(LIST_RADIUS_PX))
                .bg(theme::surface_floating())
                .child(sidebar)
                .child(div().flex_1().min_w_0().child(list))
                .into_any_element()
        } else {
            list
        };
        if floating {
            let size = bounds.get().size;
            let min_width = self.end_aligned_min_width.unwrap_or_else(|| {
                if roving {
                    size.width
                } else if model_options_menu {
                    px(224.)
                } else {
                    px(192.)
                }
            });
            let max_width = window.viewport_size().width;
            let width = size.width.max(min_width).min(max_width.max(px(1.)));
            let left = if self.end_aligned_min_width.is_some() {
                size.width - width
            } else {
                Pixels::ZERO
            };
            let toggle = keyboard.toggle.clone();
            let content = div()
                .id(SharedString::from(format!("{}-popover", self.id)))
                .occlude()
                .when(has_accessories, |el| {
                    el.rounded(px(LIST_RADIUS_PX))
                        .overflow_hidden()
                        .border_1()
                        .border_color(theme::ring_floating())
                        .bg(theme::surface_floating())
                })
                .w(width)
                .on_mouse_down_out(move |event, window, cx| {
                    if !bounds.get().contains(&event.position) {
                        toggle(window, cx);
                    }
                })
                .child(list);
            let content = content.into_any_element();
            let popover = if submenu {
                crate::menu_popover::submenu_popover(size, content)
            } else {
                crate::menu_popover::menu_popover(size, content)
            };
            div()
                .absolute()
                .left(left)
                .top_0()
                .child(popover)
                .into_any_element()
        } else {
            list
        }
    }
}

struct TriggerProps {
    id: SharedString,
    aria_label: SharedString,
    label: String,
    icon: Option<TriggerIcon>,
    mark: Option<AnyElement>,
    open: bool,
    compact: bool,
    variant: DropdownTriggerVariant,
    disabled: bool,
}

fn dropdown_trigger(props: TriggerProps, focus: &FocusHandle) -> Stateful<Div> {
    let TriggerProps {
        id,
        aria_label,
        label,
        icon,
        mark,
        open,
        compact,
        variant,
        disabled,
    } = props;
    let action_menu = matches!(icon, Some(TriggerIcon::Actions(_)));
    let toolbar = variant == DropdownTriggerVariant::Toolbar;
    let submenu = variant == DropdownTriggerVariant::Submenu;
    let id_for_selector = id.clone();
    let id_for_caption = id.clone();
    let id_for_chevron = id.clone();
    div()
        .id(id.clone())
        .debug_selector(move || id_for_selector.to_string())
        .w_full()
        .min_h(px(if submenu {
            theme::CONTROL_DETAIL_PX
        } else if toolbar || action_menu {
            theme::CONTROL_SM_PX
        } else {
            TRIGGER_HEIGHT_PX
        }))
        .px(px(theme::FIELD_PADDING_X_PX))
        .rounded(px(TRIGGER_RADIUS_PX))
        .border_1()
        .border_color(theme::ring_card())
        // The field fill and face match Input (the bruhs `.select`: `fill`, Neon).
        .bg(theme::control_surface())
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .font_family(if toolbar || submenu || action_menu {
            theme::FontFace::Interface
        } else {
            theme::FontFace::Code
        })
        .text_size(px(theme::APP_INPUT_TEXT_SIZE_PX))
        .text_color(theme::rambutan_100())
        .tab_index(0)
        .track_focus(focus)
        .when(action_menu, |el| {
            el.role(Role::Button)
                .size(px(theme::CONTROL_SM_PX))
                .px_0()
                .justify_center()
                .bg(gpui::transparent_black())
                .border_color(gpui::transparent_black())
        })
        .when(!action_menu, |el| {
            el.role(Role::ComboBox).aria_value(label.clone())
        })
        .when(compact && !action_menu, |el| {
            el.w_auto().max_w_full().px(px(8.)).gap(px(4.))
        })
        .when(toolbar || submenu, |el| {
            el.border_color(gpui::transparent_black())
                .bg(gpui::transparent_black())
                .text_size(px(12.))
        })
        .aria_label(aria_label.clone())
        .aria_expanded(open)
        .focus_visible(crate::press::focus_ring)
        .when(disabled, |el| {
            el.opacity(TRIGGER_DISABLED_OPACITY).cursor_not_allowed()
        })
        .when(!disabled, |el| {
            el.cursor_pointer().hover(move |el| {
                if action_menu || toolbar || submenu {
                    el.bg(theme::fill_hover())
                } else {
                    el.border_color(theme::ring_floating())
                }
            })
        })
        .children(mark)
        .map(|el| match icon {
            Some(icon) => {
                let (TriggerIcon::Only(path)
                | TriggerIcon::Leading(path)
                | TriggerIcon::Actions(path)) = icon;
                let el = el.child(
                    svg()
                        .path(path)
                        .size(px(if toolbar {
                            theme::ICON_XS_PX
                        } else {
                            theme::ICON_PX
                        }))
                        .flex_shrink_0()
                        .text_color(theme::rambutan_400()),
                );
                match icon {
                    TriggerIcon::Leading(_) => el.child(trigger_value(&id, label, compact)),
                    TriggerIcon::Actions(_) => el.tooltip(move |window, cx| {
                        crate::tooltip::Tooltip::new(aria_label.clone()).build(window, cx)
                    }),
                    TriggerIcon::Only(_) => el.tooltip(move |window, cx| {
                        crate::tooltip::Tooltip::new(label.clone()).build(window, cx)
                    }),
                }
            }
            None if submenu => el.child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .debug_selector(move || format!("{id_for_caption}-caption"))
                            .truncate()
                            .text_color(theme::rambutan_400())
                            .child(aria_label),
                    )
                    .child(trigger_value(&id, label, compact)),
            ),
            None => el.child(trigger_value(&id, label, compact)),
        })
        .when(!action_menu, |el| {
            el.child(
                div()
                    .debug_selector(move || format!("{id_for_chevron}-chevron"))
                    .flex_none()
                    .child(
                        svg()
                            .path(if submenu {
                                icons::CHEVRON_RIGHT
                            } else {
                                icons::CHEVRON_DOWN
                            })
                            .size(px(if toolbar || submenu {
                                theme::ICON_XS_PX
                            } else {
                                theme::ICON_PX
                            }))
                            .text_color(theme::rambutan_400()),
                    ),
            )
        })
}

fn trigger_value(id: &str, label: String, compact: bool) -> Div {
    let selector = format!("{id}-label");
    div()
        .debug_selector(move || selector)
        .min_w_0()
        .when(!compact, |el| el.flex_1())
        .truncate()
        .child(label)
}

/// The open listbox with group headers and options; callers decide where
/// it sits (inline under the trigger, or floated over content).
pub fn dropdown_list(
    id: impl Into<SharedString>,
    aria_label: &str,
    value: &str,
    groups: Vec<DropdownGroup>,
    on_select: SelectHandler,
) -> AnyElement {
    DropdownList {
        id: id.into(),
        label: aria_label.to_string().into(),
        value: value.into(),
        groups,
        on_select,
    }
    .into_any_element()
}

#[derive(IntoElement)]
struct DropdownList {
    id: SharedString,
    label: SharedString,
    value: String,
    groups: Vec<DropdownGroup>,
    on_select: SelectHandler,
}

impl RenderOnce for DropdownList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (_, focus, _) = focus_targets(self.id.as_ref(), &self.groups, None, None, window, cx);
        render_dropdown_list(
            self.id.as_ref(),
            self.label,
            &self.value,
            None,
            self.groups,
            self.on_select,
            ListNavigation {
                action_menu: false,
                destructive_command: None,
                option_mark: None,
                accessory: None,
                focus,
                unavailable: None,
                tab_stops: true,
                max_height: px(LIST_MAX_HEIGHT_PX),
            },
        )
    }
}

fn render_dropdown_list(
    id: &str,
    aria_label: SharedString,
    value: &str,
    grouped: Option<&GroupSelection>,
    groups: Vec<DropdownGroup>,
    on_select: SelectHandler,
    navigation: ListNavigation,
) -> AnyElement {
    let mut rows: Vec<AnyElement> = Vec::new();
    let mut option_index = 0;
    for group in groups {
        if let Some(header) = group.label {
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .pt_3()
                    .pb_1()
                    .text_size(px(GROUP_TEXT_SIZE_PX))
                    .font_family(theme::FontFace::Small)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::rambutan_500())
                    .children(group.mark)
                    .child(header)
                    .into_any_element(),
            );
        }
        for option in group.options {
            let is_current = option.value.as_ref() == value
                || grouped.is_some_and(|g| g.checked.contains(&option.value));
            if navigation.unavailable.as_deref() == Some(option.value.as_ref()) {
                let unavailable_selector = format!("{id}-unavailable");
                rows.push(
                    option_chrome(unavailable_selector)
                        .role(Role::ListBoxOption)
                        .aria_selected(is_current)
                        .aria_label(option.label.clone())
                        .text_color(theme::rambutan_500())
                        .child(option.label)
                        .into_any_element(),
                );
                continue;
            }
            rows.push(option_row(
                id,
                option,
                option_index,
                is_current,
                grouped,
                on_select.clone(),
                &navigation,
            ));
            option_index += 1;
        }
    }

    let list_selector = format!("{id}-list");
    let list = div()
        .id(ElementId::Name(list_selector.clone().into()))
        .debug_selector(move || list_selector)
        .role(if grouped.is_some() || navigation.action_menu {
            Role::Menu
        } else {
            Role::ListBox
        })
        .aria_label(aria_label)
        .w_full()
        .max_h(navigation.max_height)
        .track_scroll(&navigation.focus.scroll)
        .overflow_y_scroll()
        .when(navigation.accessory.is_none(), |el| {
            el.rounded(px(LIST_RADIUS_PX))
                .border_1()
                .border_color(theme::ring_floating())
                .bg(theme::glass_surface(theme::surface_floating()))
        })
        .when(navigation.action_menu, |el| {
            el.occlude().bg(theme::surface_floating())
        })
        .when(navigation.accessory.is_some(), |el| {
            el.border_t_1().border_color(theme::hairline())
        })
        .py_1()
        .children(rows);
    if navigation.action_menu {
        list.into_any_element()
    } else {
        // Keep the bar outside the tracked content. Its absolute child bounds
        // would otherwise count toward the list's scroll extent.
        div()
            .relative()
            .w_full()
            .child(list)
            .child(
                Scrollbar::vertical(&navigation.focus.scroll)
                    .id(SharedString::from(format!("{id}-scrollbar"))),
            )
            .into_any_element()
    }
}

fn option_chrome(selector: String) -> Stateful<Div> {
    div()
        .id(ElementId::Name(selector.clone().into()))
        .debug_selector(move || selector)
        .mx_1()
        .min_h(px(theme::CONTROL_PX))
        .flex()
        .items_center()
        .px_2()
        .py_1()
        .text_size(px(OPTION_TEXT_SIZE_PX))
        .font_family(theme::FontFace::Interface)
}

fn option_row(
    id: &str,
    option: DropdownOption,
    index: usize,
    is_current: bool,
    grouped: Option<&GroupSelection>,
    on_select: SelectHandler,
    navigation: &ListNavigation,
) -> AnyElement {
    let action = navigation
        .accessory
        .as_ref()
        .and_then(|build| build(option.value.as_ref()));
    let has_action = action.is_some();
    let is_default = grouped.is_some_and(|g| g.defaults.contains(&option.value));
    let is_destructive = navigation.destructive_command.as_deref() == Some(option.value.as_ref());
    let option_value = option.value;
    let selector = format!("{id}-option-{option_value}");
    let check_selector = format!("{selector}-check");
    // a11y-exempt: Configures the focus handle; the row below draws its focus ring.
    let focus = navigation.focus.targets[index]
        .handle
        .clone()
        .tab_index(0)
        .tab_stop(navigation.tab_stops);
    let row = option_chrome(selector)
        .when(has_action, |el| {
            el.group(format!("{id}-row-{option_value}"))
        })
        .rounded(px(OPTION_RADIUS_PX))
        .flex()
        .items_center()
        .gap_2()
        .text_color(if is_destructive {
            theme::status_critical()
        } else if is_current {
            theme::rambutan_100()
        } else {
            theme::rambutan_300()
        })
        // The choice keeps the selection tint under the pointer; a
        // destructive row takes the soft danger fill instead.
        .when(is_current && !is_destructive, |el| {
            el.bg(theme::selection())
        })
        .when(is_current && is_destructive, |el| {
            el.bg(theme::danger_soft())
        })
        .tab_index(0)
        .tab_stop(navigation.tab_stops)
        .track_focus(&focus)
        .aria_label(option.label.clone())
        .when(grouped.is_some(), |row| {
            row.role(Role::MenuItemRadio).aria_toggled(if is_current {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
        })
        .when(navigation.action_menu, |row| row.role(Role::MenuItem))
        .when(!navigation.action_menu && grouped.is_none(), |row| {
            row.role(Role::ListBoxOption).aria_selected(is_current)
        })
        .border_1()
        .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        // The keyboard-highlighted row keeps its focus ring and also takes
        // the pointer's fill.
        .focus_visible(move |el| {
            highlight(crate::press::focus_ring(el), is_current, is_destructive)
        })
        .cursor_pointer()
        .hover(move |el| highlight(el, is_current, is_destructive));
    navigation
        .focus
        .bind_option(row, index, has_action, on_select)
        .children(
            navigation
                .option_mark
                .as_ref()
                .and_then(|draw| draw(option_value.as_ref())),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().truncate().child(option.label))
                        .when(is_default, |row| {
                            row.child(
                                div()
                                    .flex_shrink_0()
                                    .px_1()
                                    .rounded(px(3.))
                                    .bg(theme::fill_hover())
                                    .text_size(px(10.))
                                    .text_color(theme::rambutan_400())
                                    .child("Default"),
                            )
                        }),
                )
                .children(option.description.map(|d| {
                    div()
                        .text_size(px(OPTION_DESCRIPTION_TEXT_SIZE_PX))
                        .font_family(theme::FontFace::Small)
                        .text_color(theme::rambutan_400())
                        .child(d)
                })),
        )
        // Web: the chosen row's check sits at the right.
        .when(is_current, |el| {
            el.child(
                svg()
                    .debug_selector(move || check_selector)
                    .path(icons::CHECK)
                    .size(px(theme::ICON_XS_PX))
                    .flex_shrink_0()
                    .text_color(theme::rambutan_100()),
            )
        })
        .children(action)
        .map(|row| {
            if index > 0 && is_destructive {
                div()
                    .child(div().h(px(1.)).my_1().bg(theme::hairline()))
                    .child(row)
                    .into_any_element()
            } else {
                row.into_any_element()
            }
        })
}

/// The row under the pointer or the arrow keys (bruhs `.menu-item`): the
/// plain `fill-hover`, except that the choice keeps its selection tint and a
/// destructive row takes the soft danger fill and its text.
fn highlight(style: StyleRefinement, is_current: bool, is_destructive: bool) -> StyleRefinement {
    if is_destructive {
        style
            .bg(theme::danger_soft())
            .text_color(theme::danger_soft_text())
    } else if is_current {
        style.bg(theme::selection())
    } else {
        style
            .bg(theme::fill_hover())
            .text_color(theme::rambutan_100())
    }
}

#[cfg(test)]
mod tests {
    use ::core::prelude::v1::test;
    // Explicit imports: `super::*` would pull in gpui's `test` macro.
    use super::{
        current_label, dropdown, navigation_index, DropdownGroup, DropdownOption, Listbox,
    };
    use crate::actions::CloseOverlays;
    use gpui::{
        div, Context, InteractiveElement, IntoElement, KeyBinding, Modifiers, ParentElement,
        Render, Styled, TestAppContext, Window,
    };
    use std::rc::Rc;

    #[test]
    fn current_label_finds_across_groups() {
        let groups = vec![
            DropdownGroup {
                label: Some("A".into()),
                mark: None,
                options: vec![DropdownOption {
                    value: "a1".into(),
                    label: "First".into(),
                    description: None,
                }],
            },
            DropdownGroup {
                label: None,
                mark: None,
                options: vec![DropdownOption {
                    value: "b1".into(),
                    label: "Second".into(),
                    description: Some("desc".into()),
                }],
            },
        ];
        assert_eq!(current_label(&groups, "b1").as_deref(), Some("Second"));
        assert_eq!(current_label(&groups, "a1").as_deref(), Some("First"));
        assert_eq!(current_label(&groups, "zz"), None);
    }

    #[test]
    fn option_navigation_wraps_and_handles_empty_and_changed_lists() {
        assert_eq!(navigation_index(0, 3, "up"), Some(2));
        assert_eq!(navigation_index(2, 3, "down"), Some(0));
        assert_eq!(navigation_index(99, 2, "home"), Some(0));
        assert_eq!(navigation_index(0, 2, "end"), Some(1));
        assert_eq!(navigation_index(0, 0, "down"), None);
        assert_eq!(navigation_index(0, 3, "tab"), None);
    }

    struct DropdownHarness {
        open: bool,
        value: String,
        dismissed: bool,
        long: bool,
    }

    impl Render for DropdownHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let toggle = cx.entity().downgrade();
            let select = toggle.clone();
            div()
                .size_full()
                .on_action(cx.listener(|this, _: &CloseOverlays, _, _| this.dismissed = true))
                .child(dropdown(
                    "test-dropdown",
                    "Test dropdown",
                    &self.value,
                    vec![DropdownGroup {
                        label: Some("Choices".into()),
                        mark: None,
                        options: (if self.long {
                            &[
                                "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
                                "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z",
                            ][..]
                        } else {
                            &["a", "b", "c"][..]
                        })
                        .iter()
                        .copied()
                        .map(|value| DropdownOption {
                            value: value.into(),
                            label: value.into(),
                            description: None,
                        })
                        .collect(),
                    }],
                    Listbox::open_if(self.open),
                    Rc::new(move |_, cx| {
                        let _ = toggle.update(cx, |this, cx| {
                            this.open = !this.open;
                            cx.notify();
                        });
                    }),
                    Rc::new(move |value, _, cx| {
                        let value = value.to_owned();
                        let _ = select.update(cx, |this, cx| {
                            this.value = value;
                            this.open = false;
                            cx.notify();
                        });
                    }),
                ))
        }
    }

    #[gpui::test]
    fn dropdown_keyboard_selection_escape_and_trigger_focus(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            cx.bind_keys([KeyBinding::new("escape", CloseOverlays, None)]);
        });
        let (view, cx) = cx.add_window_view(|_, _| DropdownHarness {
            open: false,
            value: "b".into(),
            dismissed: false,
            long: false,
        });
        cx.run_until_parked();
        let bounds = cx.debug_bounds("test-dropdown").expect("dropdown trigger");
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.run_until_parked();
        cx.simulate_keystrokes("down end enter");
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert_eq!(view.value, "c");
            assert!(!view.open);
        });
        // Space can reopen only if selection returned focus to the trigger.
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        view.read_with(cx, |view, _| assert!(view.open));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(!view.open);
            assert!(
                !view.dismissed,
                "Escape must close the dropdown before its parent"
            );
        });
        cx.simulate_keystrokes("down home enter");
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert_eq!(view.value, "a");
            assert!(!view.open);
        });
    }

    /// Like web, only the chosen option shows a check, at the right of its
    /// label.
    #[gpui::test]
    fn dropdown_check_sits_at_the_right_of_the_chosen_option(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_view, cx) = cx.add_window_view(|_, _| DropdownHarness {
            open: true,
            value: "b".into(),
            dismissed: false,
            long: false,
        });
        cx.run_until_parked();
        let option = cx
            .debug_bounds("test-dropdown-option-b")
            .expect("chosen option");
        let check = cx
            .debug_bounds("test-dropdown-option-b-check")
            .expect("its check");
        assert!(
            check.left() > option.center().x,
            "the check sits at the right"
        );
        assert_eq!(check.size.width, gpui::px(crate::theme::ICON_XS_PX));
        assert!(cx.debug_bounds("test-dropdown-option-a-check").is_none());
    }

    #[gpui::test]
    fn long_dropdown_keeps_keyboard_focused_option_in_view(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| DropdownHarness {
            open: false,
            value: "a".into(),
            dismissed: false,
            long: true,
        });
        cx.run_until_parked();
        let bounds = cx.debug_bounds("test-dropdown").expect("dropdown trigger");
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.run_until_parked();
        cx.simulate_keystrokes("down end");
        cx.run_until_parked();
        let list = cx
            .debug_bounds("test-dropdown-list")
            .expect("dropdown list");
        let last = cx
            .debug_bounds("test-dropdown-option-z")
            .expect("last option");
        assert!(last.top() >= list.top(), "focused row above viewport");
        assert!(last.bottom() <= list.bottom(), "focused row below viewport");
    }

    struct DropdownScrollHarness {
        scroll: gpui::ScrollHandle,
        overflow: bool,
    }

    impl Render for DropdownScrollHarness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let values: &[_] = if self.overflow {
                &["standard", "fast", "ultrafast"]
            } else {
                &["standard"]
            };
            let group = DropdownGroup {
                label: None,
                mark: None,
                options: values
                    .iter()
                    .map(|&value| DropdownOption {
                        value: value.into(),
                        label: value.into(),
                        description: None,
                    })
                    .collect(),
            };
            let targets = values
                .iter()
                .enumerate()
                .map(|(row, &value)| super::OptionFocus {
                    value: value.into(),
                    row,
                    handle: cx.focus_handle(),
                })
                .collect::<Vec<_>>()
                .into();
            super::render_dropdown_list(
                "scrolling-dropdown",
                "Service Tier".into(),
                "standard",
                None,
                vec![group],
                Rc::new(|_, _, _| {}),
                super::ListNavigation {
                    action_menu: false,
                    destructive_command: None,
                    option_mark: None,
                    accessory: None,
                    focus: super::ListFocus {
                        targets,
                        scroll: self.scroll.clone(),
                    },
                    unavailable: None,
                    tab_stops: false,
                    max_height: gpui::px(55.),
                },
            )
        }
    }

    #[gpui::test]
    fn dropdown_scroll_extent_excludes_the_scrollbar_overlay(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (view, cx) = cx.add_window_view(|_, _| DropdownScrollHarness {
            scroll: gpui::ScrollHandle::new(),
            overflow: false,
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert_eq!(view.scroll.max_offset().y, gpui::px(0.))
        });
        view.update(cx, |view, cx| {
            view.overflow = true;
            cx.notify();
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(view.scroll.max_offset().y > gpui::px(0.))
        });
    }

    struct TriggerGeometryHarness {
        focus: gpui::FocusHandle,
        marked: bool,
    }

    impl Render for TriggerGeometryHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div().size_full().child(
                super::dropdown_trigger(
                    super::TriggerProps {
                        id: "focus-dropdown".into(),
                        aria_label: "Model".into(),
                        label: "Claude Sonnet 4.6".into(),
                        icon: None,
                        mark: self.marked.then(|| {
                            div()
                                .debug_selector(|| "focus-dropdown-mark".to_string())
                                .size(gpui::px(12.0))
                                .flex_none()
                                .into_any_element()
                        }),
                        open: false,
                        compact: false,
                        variant: super::DropdownTriggerVariant::Field,
                        disabled: false,
                    },
                    &self.focus,
                )
                .w(gpui::px(240.0)),
            )
        }
    }

    #[gpui::test]
    fn native_dropdown_keeps_the_mark_next_to_its_label(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, cx| TriggerGeometryHarness {
            focus: cx.focus_handle(),
            marked: true,
        });
        cx.run_until_parked();
        let mark = cx.debug_bounds("focus-dropdown-mark").unwrap();
        let label = cx.debug_bounds("focus-dropdown-label").unwrap();
        let gap = label.left() - mark.right();
        assert!((gpui::px(6.0)..=gpui::px(10.0)).contains(&gap));
        assert!((label.center().y - mark.center().y).abs() <= gpui::px(1.0));
    }

    #[gpui::test]
    fn native_select_has_aligned_value_and_chevron_insets(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, cx| TriggerGeometryHarness {
            focus: cx.focus_handle(),
            marked: false,
        });
        cx.run_until_parked();
        let trigger = cx.debug_bounds("focus-dropdown").unwrap();
        let label = cx.debug_bounds("focus-dropdown-label").unwrap();
        let chevron = cx.debug_bounds("focus-dropdown-chevron").unwrap();
        let inset = gpui::px(crate::theme::FIELD_PADDING_X_PX + 1.0);
        assert_eq!(trigger.size.height, gpui::px(crate::theme::CONTROL_PX));
        assert_eq!(label.left() - trigger.left(), inset);
        assert_eq!(trigger.right() - chevron.right(), inset);
        assert_eq!(chevron.left() - label.right(), gpui::px(8.0));
        assert_eq!(chevron.size, gpui::size(gpui::px(16.0), gpui::px(16.0)));
        assert!((label.center().y - chevron.center().y).abs() <= gpui::px(1.0));
    }

    #[gpui::test]
    fn native_dropdown_keeps_content_still_during_keyboard_focus(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (view, cx) = cx.add_window_view(|_, cx| TriggerGeometryHarness {
            focus: cx.focus_handle(),
            marked: false,
        });
        cx.run_until_parked();
        let before = cx.debug_bounds("focus-dropdown").unwrap();
        let children = cx.debug_bounds("focus-dropdown-chevron").unwrap();
        cx.simulate_mouse_move(before.center(), None, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("focus-dropdown"), Some(before));
        assert_eq!(cx.debug_bounds("focus-dropdown-chevron").unwrap(), children);
        cx.simulate_keystrokes("right");
        view.update_in(cx, |view, window, cx| {
            view.focus.focus(window, cx);
            assert!(window.last_input_was_keyboard());
        });
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("focus-dropdown"), Some(before));
        assert_eq!(cx.debug_bounds("focus-dropdown-chevron").unwrap(), children);
    }

    #[gpui::test]
    fn dynamic_dropdown_option_churn_prunes_removed_focus_entries(cx: &mut TestAppContext) {
        struct ChurnHarness {
            generation: usize,
            retained: Rc<std::cell::Cell<usize>>,
        }
        impl Render for ChurnHarness {
            fn render(
                &mut self,
                window: &mut Window,
                cx: &mut Context<'_, Self>,
            ) -> impl IntoElement {
                let gen = self.generation;
                let groups = vec![DropdownGroup {
                    label: Some(format!("Group {gen}").into()),
                    mark: None,
                    options: (0..3)
                        .map(|i| DropdownOption {
                            value: format!("env-{gen}-{i}").into(),
                            label: format!("Environment {gen}-{i}"),
                            description: None,
                        })
                        .collect(),
                }];
                let (_, focus, _) =
                    super::focus_targets("churn-dropdown", &groups, None, None, window, cx);
                assert_eq!(focus.targets.len(), 3);
                let state = window.use_keyed_state(
                    gpui::SharedString::from("churn-dropdown-focus"),
                    cx,
                    |_, cx| super::DropdownFocus {
                        selection_revealed: false,
                        bounds: Rc::new(std::cell::Cell::new(gpui::Bounds::default())),
                        trigger: cx.focus_handle(),
                        options: std::collections::HashMap::new(),
                        scroll: gpui::ScrollHandle::new(),
                    },
                );
                self.retained.set(state.read(cx).options.len());
                div().child(dropdown(
                    "churn-dropdown",
                    "Environment",
                    &format!("env-{gen}-0"),
                    groups,
                    Listbox::Open,
                    Rc::new(|_, _| {}),
                    Rc::new(|_, _, _| {}),
                ))
            }
        }

        cx.update(crate::init);
        let retained = Rc::new(std::cell::Cell::new(0));
        let shared = retained.clone();
        let (view, cx) = cx.add_window_view(move |_, _| ChurnHarness {
            generation: 0,
            retained: shared,
        });
        for generation in 0..80 {
            view.update(cx, |this, cx| {
                this.generation = generation;
                cx.notify();
            });
            cx.run_until_parked();
        }
        assert_eq!(
            retained.get(),
            3,
            "removed dynamic option IDs should be dropped instead of accumulating"
        );
    }
}
