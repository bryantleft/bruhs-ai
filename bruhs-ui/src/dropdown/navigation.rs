//! Focus, key dispatch and selection for dropdown triggers, options and search fields.

use super::{OptionFocus, SelectHandler, ToggleHandler};
use crate::{
    actions::CloseOverlays,
    button::is_web_button_activation_key,
    input::{Enter, Input, InputState, MoveDown, MoveLeft, MoveUp},
};
use gpui::prelude::*;
use gpui::*;
use std::rc::Rc;

pub(super) fn navigation_index(index: usize, count: usize, key: &str) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let key = match key {
        "arrowdown" => "down",
        "arrowup" => "up",
        key => key,
    };
    bruhs_models::logic::menu::menu_step(Some(index.min(last)), count, key)
}

#[derive(Clone)]
pub(super) struct ListFocus {
    pub targets: Rc<[OptionFocus]>,
    pub scroll: ScrollHandle,
}

impl ListFocus {
    fn focus(&self, index: usize, window: &mut Window, cx: &mut App) {
        if let Some(target) = self.targets.get(index) {
            self.scroll.scroll_to_item(target.row);
            target.handle.focus(window, cx);
        }
    }

    fn step(&self, index: usize, key: &str) -> Option<usize> {
        navigation_index(index, self.targets.len(), key)
    }

    pub(super) fn bind_option(
        &self,
        row: Stateful<Div>,
        index: usize,
        has_action: bool,
        select: SelectHandler,
    ) -> Stateful<Div> {
        let list = self.clone();
        let click = select.clone();
        let value = self.targets[index].value.clone();
        row.on_click(move |_, window, cx| click(&value, window, cx))
            .on_key_down(move |event, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let key = event.keystroke.key.as_str();
                if key == "right" && has_action {
                    consume_key(window, cx);
                    window.focus_next(cx);
                } else if is_web_button_activation_key(key) {
                    consume_key(window, cx);
                    select(&list.targets[index].value, window, cx);
                } else if let Some(next) = list.step(index, key) {
                    consume_key(window, cx);
                    list.focus(next, window, cx);
                }
            })
    }
}

pub(super) struct KeyboardOptions {
    pub search: Option<Entity<InputState>>,
    pub search_start: usize,
    pub selected: usize,
    pub open: bool,
    pub roving: bool,
    pub action_menu: bool,
    pub has_accessories: bool,
}

pub(super) struct DropdownKeyboard {
    pub list: ListFocus,
    pub toggle: ToggleHandler,
    pub select: SelectHandler,
    trigger: FocusHandle,
    options: KeyboardOptions,
}

impl DropdownKeyboard {
    pub(super) fn new(
        list: ListFocus,
        trigger: FocusHandle,
        toggle: ToggleHandler,
        select: SelectHandler,
        options: KeyboardOptions,
    ) -> Self {
        let initial = (!options.open && (options.action_menu || options.roving))
            .then(|| {
                list.targets
                    .get(if options.roving { options.selected } else { 0 })
            })
            .flatten()
            .map(|target| target.handle.clone());
        let focus = trigger.clone();
        let action_menu = options.action_menu;
        Self {
            list,
            trigger,
            options,
            toggle: Rc::new(move |window, cx| {
                toggle(window, cx);
                if let Some(initial) = &initial {
                    initial.focus(window, cx);
                }
            }),
            select: Rc::new(move |value, window, cx| {
                // A command can open a prompt that needs to take keyboard focus.
                if action_menu {
                    focus.focus(window, cx);
                }
                select(value, window, cx);
                if !action_menu {
                    focus.focus(window, cx);
                }
            }),
        }
    }

    pub(super) fn bind_trigger(self: &Rc<Self>, trigger: Stateful<Div>) -> Stateful<Div> {
        let toggle = self.toggle.clone();
        let keyboard = self.clone();
        trigger
            .on_click(move |_, window, cx| toggle(window, cx))
            .on_key_down(move |event, window, cx| keyboard.trigger_key(event, window, cx))
    }

    fn trigger_key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let KeyboardOptions {
            open,
            roving,
            selected,
            ..
        } = self.options;
        if is_web_button_activation_key(key) || (roving && key == "right" && !open) {
            consume_key(window, cx);
            (self.toggle)(window, cx);
        } else if !roving && self.list.step(selected, key).is_some() {
            consume_key(window, cx);
            if !open {
                (self.toggle)(window, cx);
            }
            let index = match key {
                "home" | "Home" => 0,
                "end" | "End" => self.list.targets.len() - 1,
                _ => selected,
            };
            self.list.focus(index, window, cx);
        }
    }

    pub(super) fn bind_container(self: &Rc<Self>, container: Div) -> Div {
        let enter = self.clone();
        let overlay = self.clone();
        let keyboard = self.clone();
        container
            .capture_action(move |action: &Enter, window, cx| enter.enter(action, window, cx))
            .on_action(move |_: &CloseOverlays, window, cx| {
                if overlay.options.open {
                    cx.stop_propagation();
                    overlay.close_and_restore_focus(window, cx);
                } else {
                    cx.propagate();
                }
            })
            .on_key_down(move |event, window, cx| keyboard.container_key(event, window, cx))
    }

    fn enter(&self, action: &Enter, window: &mut Window, cx: &mut App) {
        if action.secondary || action.shift {
            return;
        }
        if self.trigger.is_focused(window) {
            (self.toggle)(window, cx);
        } else if self.options.open {
            let query = self
                .options
                .search
                .as_ref()
                .filter(|field| field.focus_handle(cx).is_focused(window));
            let row = self
                .list
                .targets
                .iter()
                .find(|row| row.handle.is_focused(window))
                .or_else(|| {
                    query
                        .filter(|field| !field.read(cx).is_composing())
                        .and_then(|_| self.list.targets.get(self.options.search_start))
                });
            if let Some(row) = row {
                (self.select)(&row.value, window, cx);
            } else if self.options.has_accessories && query.is_none() {
                cx.propagate();
                return;
            }
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn close_and_restore_focus(&self, window: &mut Window, cx: &mut App) {
        (self.toggle)(window, cx);
        self.trigger.focus(window, cx);
    }

    fn container_key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let modifiers = event.keystroke.modifiers;
        if !self.options.open
            || modifiers.control
            || modifiers.alt
            || modifiers.platform
            || modifiers.function
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        if key == "escape" || (key == "left" && self.options.roving) {
            consume_key(window, cx);
        } else if key != "tab" {
            return;
        }
        self.close_and_restore_focus(window, cx);
    }

    pub(super) fn search_field(
        self: &Rc<Self>,
        input: Entity<InputState>,
        name: &'static str,
        rail: Option<FocusHandle>,
        start_at_selection: bool,
    ) -> Div {
        let search_start = self.options.search_start;
        let (down, up) = if start_at_selection {
            (
                self.list.step(search_start, "down"),
                self.list.step(search_start, "up"),
            )
        } else {
            (Some(0), self.list.targets.len().checked_sub(1))
        };
        let focus = |index| {
            let list = self.list.clone();
            move |window: &mut Window, cx: &mut App| {
                if let Some(index) = index {
                    list.focus(index, window, cx);
                }
                cx.stop_propagation();
            }
        };
        let keyboard = self.clone();
        let query = input.clone();
        div()
            .p_1()
            .when(self.options.has_accessories || start_at_selection, |el| {
                let move_down = focus(down);
                let move_up = focus(up);
                el.capture_action(move |_: &MoveDown, window, cx| move_down(window, cx))
                    .capture_action(move |_: &MoveUp, window, cx| move_up(window, cx))
            })
            .when_some(rail, |el, rail| {
                el.capture_action(move |_: &MoveLeft, window, cx| {
                    rail.focus(window, cx);
                    cx.stop_propagation();
                })
            })
            .capture_key_down(move |event, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let Some(initial) = keyboard.list.targets.get(search_start) else {
                    return;
                };
                let index = match event.keystroke.key.as_str() {
                    "down" => down,
                    "up" => up,
                    "enter" if !query.read(cx).is_composing() => {
                        (keyboard.select)(&initial.value, window, cx);
                        None
                    }
                    _ => return,
                };
                if let Some(index) = index {
                    keyboard.list.focus(index, window, cx);
                }
                consume_key(window, cx);
            })
            .child(Input::new(&input).tab_index(-1).aria_label(name))
    }
}

fn consume_key(window: &mut Window, cx: &mut App) {
    window.prevent_default();
    cx.stop_propagation();
}
