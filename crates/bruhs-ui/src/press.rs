//! What makes an element a button: it takes focus, shows the focus ring,
//! names itself to assistive tech and acts once per press of the mouse,
//! Enter or Space.
//!
//! gpui clicks a focused element on key **up**, after delivering the key
//! down, so an element that handles Enter/Space in `on_key_down` and also
//! listens to `on_click` acts twice for one keyboard press. [`on_press`]
//! acts on the key down and ignores the keyboard's click.

use std::rc::Rc;

use crate::theme;
use gpui::prelude::*;
use gpui::{
    App, Bounds, ClickEvent, Context, Div, ElementId, GlobalElementId, InspectorElementId,
    KeyDownEvent, LayoutId, Pixels, Role, Stateful, StyleRefinement, Window,
};

/// Enter and Space press a focused button, like a native `<button>`.
pub fn is_activation_key(key: &str) -> bool {
    matches!(key, "enter" | "space")
}

/// A press handler: called once per mouse click, Enter or Space.
pub type PressHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// `el` acts on a mouse click, Enter or Space, once each. Stops propagation,
/// so a press never also reaches the row or card behind the button.
pub fn on_press<E: StatefulInteractiveElement>(
    el: E,
    handler: impl Fn(&mut Window, &mut App) + 'static,
) -> E {
    let handler: PressHandler = Rc::new(handler);
    let key = Rc::clone(&handler);
    el.on_click(move |event: &ClickEvent, window, cx| {
        if !event.is_keyboard() {
            cx.stop_propagation();
            handler(window, cx);
        }
    })
    .on_key_down(move |event: &KeyDownEvent, window, cx| {
        if is_activation_key(event.keystroke.key.as_str()) {
            window.prevent_default();
            cx.stop_propagation();
            key(window, cx);
        }
    })
}

/// [`on_press`] for a handler on the view that renders the button.
pub fn on_press_view<V: 'static, E: StatefulInteractiveElement>(
    el: E,
    cx: &Context<'_, V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<'_, V>) + 'static,
) -> E {
    let view = cx.entity().downgrade();
    on_press(el, move |window, cx| {
        // A press on a view that is gone does nothing.
        let _ = view.update(cx, |this, cx| handler(this, window, cx));
    })
}

/// Attach a view's press handler while building a button.
pub trait Pressable {
    fn activate<V: 'static>(
        self,
        cx: &Context<'_, V>,
        handler: impl Fn(&mut V, &mut Window, &mut Context<'_, V>) + 'static,
    ) -> Self;
}

impl<E: StatefulInteractiveElement> Pressable for E {
    fn activate<V: 'static>(
        self,
        cx: &Context<'_, V>,
        handler: impl Fn(&mut V, &mut Window, &mut Context<'_, V>) + 'static,
    ) -> Self {
        on_press_view(self, cx, handler)
    }
}

/// The border color for a keyboard-focused control with an existing border.
pub fn focus_ring(style: StyleRefinement) -> StyleRefinement {
    style.border_color(theme::persimmon_400())
}

/// Whether a control takes presses, focus and hover styling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interactivity {
    Enabled,
    Disabled,
}

impl Interactivity {
    pub fn disabled_if(disabled: bool) -> Self {
        if disabled {
            Self::Disabled
        } else {
            Self::Enabled
        }
    }
}

/// The accessible, focusable shell of a custom control: `role`, a name, a
/// Tab stop and the persimmon focus ring on a transparent 1px border. Style
/// and children are the caller's. Disabled, it leaves the Tab order and
/// reads as disabled ("dimmed" in VoiceOver).
pub fn focusable_control(
    el: Stateful<Div>,
    role: Role,
    label: impl Into<gpui::SharedString>,
    state: Interactivity,
) -> Control {
    let enabled = state == Interactivity::Enabled;
    Control::new(
        el.role(role)
            .aria_label(label.into())
            .when(enabled, |el| el.tab_index(0).cursor_pointer())
            .when(!enabled, |el| el.cursor_not_allowed())
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(focus_ring),
        state,
    )
}

/// A control that tells assistive tech when it is disabled. gpui's div has
/// no disabled setter (zed d2a4fb6 never calls accesskit's `set_disabled`),
/// so this wraps the element, passes everything through, and marks its
/// accessibility node. It builds like the element it wraps.
pub struct Control<E = Stateful<Div>> {
    element: E,
    disabled: bool,
}

impl<E> Control<E> {
    pub fn new(element: E, state: Interactivity) -> Self {
        Self {
            element,
            disabled: state == Interactivity::Disabled,
        }
    }

    /// Whether assistive tech hears that the control is disabled.
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }
}

impl<E: Element> IntoElement for Control<E> {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl<E: Element> Element for Control<E> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = E::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        self.element.id()
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        self.element.source_location()
    }

    fn a11y_role(&self) -> Option<Role> {
        self.element.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        self.element.write_a11y_info(node);
        if self.disabled {
            node.set_disabled();
            // Nothing to press: gpui offers Click and Focus for any element
            // with a click listener or a focus handle.
            node.remove_action(gpui::accesskit::Action::Click);
            node.remove_action(gpui::accesskit::Action::Focus);
        }
    }

    fn a11y_synthetic_children(
        &mut self,
        prepaint: &mut Self::PrepaintState,
        builder: &mut gpui::A11ySubtreeBuilder<'_>,
    ) {
        self.element.a11y_synthetic_children(prepaint, builder);
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.element.request_layout(id, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.element
            .prepaint(id, inspector_id, bounds, request_layout, window, cx)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.element.paint(
            id,
            inspector_id,
            bounds,
            request_layout,
            prepaint,
            window,
            cx,
        );
    }
}

impl<E: Styled> Styled for Control<E> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.element.style()
    }
}

impl<E: InteractiveElement> InteractiveElement for Control<E> {
    fn interactivity(&mut self) -> &mut gpui::Interactivity {
        self.element.interactivity()
    }
}

impl<E: StatefulInteractiveElement> StatefulInteractiveElement for Control<E> {}

impl<E: ParentElement> ParentElement for Control<E> {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.element.extend(elements);
    }
}

#[cfg(test)]
mod control_tests {
    use super::{focusable_control, Interactivity};
    use crate::button::{web_button, WebButtonSize, WebButtonVariant};
    use ::core::prelude::v1::test;
    use gpui::accesskit::{Action, Node};
    use gpui::{div, Element, InteractiveElement, Role, StatefulInteractiveElement};

    fn node(control: &impl Element) -> Node {
        let mut node = Node::new(control.a11y_role().expect("a control has a role"));
        control.write_a11y_info(&mut node);
        node
    }

    #[test]
    fn a_disabled_button_reads_as_disabled_with_nothing_to_press() {
        for (state, disabled) in [
            (Interactivity::Enabled, false),
            (Interactivity::Disabled, true),
        ] {
            let button = web_button(
                "log-reply",
                WebButtonVariant::Primary,
                WebButtonSize::Default,
                state,
            )
            .aria_label("Log reply")
            .on_click(|_, _, _| {});
            let node = node(&button);
            assert_eq!(node.is_disabled(), disabled, "{state:?}");
            assert_eq!(node.label(), Some("Log reply"));
            assert_eq!(node.supports_action(Action::Click), !disabled, "{state:?}");
        }
    }

    #[test]
    fn a_disabled_custom_control_reads_as_disabled() {
        let control = focusable_control(
            div().id("switch"),
            Role::Switch,
            "Quiet hours",
            Interactivity::Disabled,
        );
        let node = node(&control);
        assert!(node.is_disabled());
        assert_eq!(node.role(), Role::Switch);
    }
}

#[cfg(test)]
mod tests {
    use super::on_press_view;
    use ::core::prelude::v1::test;
    use gpui::{
        div, Context, FocusHandle, InteractiveElement, IntoElement, Keystroke, Modifiers,
        ParentElement, Render, StatefulInteractiveElement, Styled, TestAppContext, Window,
    };
    use std::{cell::Cell, rc::Rc};

    struct Naive {
        presses: Rc<Cell<u32>>,
        focus: FocusHandle,
    }

    impl Render for Naive {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            let click = Rc::clone(&self.presses);
            let key = Rc::clone(&self.presses);
            div().size_full().child(
                div()
                    .id("naive")
                    .track_focus(&self.focus)
                    .tab_index(0)
                    .size_10()
                    .on_click(move |_, _, _| click.set(click.get() + 1))
                    .on_key_down(move |event, window, _| {
                        if super::is_activation_key(event.keystroke.key.as_str()) {
                            window.prevent_default();
                            key.set(key.get() + 1);
                        }
                    }),
            )
        }
    }

    struct Pressed {
        presses: u32,
        focus: FocusHandle,
    }

    impl Render for Pressed {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            div().size_full().child(on_press_view(
                div()
                    .id("pressed")
                    .debug_selector(|| "pressed".into())
                    .track_focus(&self.focus)
                    .tab_index(0)
                    .size_10(),
                cx,
                |this, _, _| this.presses += 1,
            ))
        }
    }

    fn press_key(cx: &mut gpui::VisualTestContext, key: &str) {
        let keystroke = Keystroke {
            modifiers: Modifiers::default(),
            key: key.into(),
            key_char: None,
        };
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(gpui::KeyUpEvent { keystroke });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_click_handler_and_a_key_handler_act_twice_per_keypress(cx: &mut TestAppContext) {
        let presses = Rc::new(Cell::new(0));
        let shared = Rc::clone(&presses);
        let (view, cx) = cx.add_window_view(|_, cx| Naive {
            presses: shared,
            focus: cx.focus_handle(),
        });
        let focus = view.read_with(cx, |v, _| v.focus.clone());
        cx.update(|window, cx| focus.focus(window, cx));
        press_key(cx, "enter");
        assert_eq!(presses.get(), 2, "gpui clicks a focused element on key up");
    }

    #[gpui::test]
    fn on_press_acts_once_per_key_and_click(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Pressed {
            presses: 0,
            focus: cx.focus_handle(),
        });
        let focus = view.read_with(cx, |v, _| v.focus.clone());
        cx.update(|window, cx| focus.focus(window, cx));
        press_key(cx, "enter");
        assert_eq!(view.read_with(cx, |v, _| v.presses), 1, "enter");
        press_key(cx, "space");
        assert_eq!(view.read_with(cx, |v, _| v.presses), 2, "space");
        press_key(cx, "a");
        assert_eq!(view.read_with(cx, |v, _| v.presses), 2, "other keys");
        let bounds = cx
            .debug_bounds("pressed")
            .map(|b| b.center())
            .unwrap_or_default();
        cx.simulate_click(bounds, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.presses), 3, "click");
    }
}
