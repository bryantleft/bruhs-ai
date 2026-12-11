//! The theme's `checkbox` (design.bruhs.dev §10.15): a 16px
//! `role="checkbox"` box, the accent fill (or the caller's color) with a
//! check when checked, the input tone with a ring otherwise, and an optional
//! label beside it that toggles it too.
//!
//! ```ignore
//! Checkbox::new("due")
//!     .label("Due tomorrow")
//!     .checked(due)
//!     .on_click(|checked, _window, _cx| println!("now {checked}"))
//! ```

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{div, svg, App, ClickEvent, ElementId, FontWeight, SharedString, Toggled, Window};

use crate::press::{focusable_control, on_press, Interactivity};
use crate::zoom::px;
use crate::{icons, theme};

const BOX_PX: f32 = 16.0;
/// `rounded-seed`.
const BOX_RADIUS_PX: f32 = 4.0;
/// A sixteenth in from each edge, so the check's tip clears the corner.
const CHECK_PX: f32 = 14.0;
const LABEL_GAP_PX: f32 = 8.0;
const LABEL_TEXT_PX: f32 = 13.0;
const DISABLED_OPACITY: f32 = 0.6;
/// The indeterminate bar's thickness (`0.125rem`).
const MIXED_BAR_PX: f32 = 2.0;

/// Semantic border color for an unchecked checkbox box. Clears the 3:1
/// non-text contrast benchmark across every theme family and surface.
pub(crate) fn unchecked_border_color() -> gpui::Hsla {
    theme::rambutan_500()
}

/// Called with the state a press asks for (the opposite of the current one).
type ChangeHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A checkbox the caller keeps the state of: it draws `checked` and reports
/// a press through [`Checkbox::on_click`].
#[derive(IntoElement)]
pub struct Checkbox {
    touch_kind: Option<ChoiceKind>,
    id: ElementId,
    debug_selector: Option<SharedString>,
    label: Option<SharedString>,
    aria_label: Option<SharedString>,
    checked: bool,
    indeterminate: bool,
    invalid: bool,
    disabled: bool,
    color: Option<gpui::Hsla>,
    on_click: Option<ChangeHandler>,
}

/// Selection semantics for a full-width, touch-sized choice.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChoiceKind {
    Checkbox,
    Radio,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            touch_kind: None,
            debug_selector: None,
            label: None,
            aria_label: None,
            checked: false,
            indeterminate: false,
            invalid: false,
            disabled: false,
            color: None,
            on_click: None,
        }
    }

    /// Optional debug selector attached to the focusable checkbox control.
    pub fn debug_selector(mut self, selector: impl Into<SharedString>) -> Self {
        self.debug_selector = Some(selector.into());
        self
    }

    /// Text beside the box, which also names it for assistive tech.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The name assistive tech reads, for a box whose label is drawn
    /// elsewhere.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Some but not all of what it stands for is chosen: the box takes the
    /// fill with a bar in place of the check, and reads as mixed. A press
    /// asks for checked, as a select-all box does.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    /// Make the label and indicator one focusable, full-width touch target.
    pub fn touch_row(mut self, kind: ChoiceKind) -> Self {
        self.touch_kind = Some(kind);
        self
    }

    /// Marks an unchecked box as wrong (`aria-invalid`): its edge turns
    /// `status-critical`.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// The checked fill, for a box that stands for something colored (a
    /// calendar); the accent otherwise.
    pub fn color(mut self, color: gpui::Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `handler` gets the new state when a click, Enter or Space toggles it.
    pub fn on_click(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let checked = self.checked;
        let mixed = self.indeterminate;
        let filled = checked || mixed;
        let state = Interactivity::disabled_if(self.disabled);
        let radio = self.touch_kind == Some(ChoiceKind::Radio);
        let next = radio || mixed || !checked;
        let fill = self.color.unwrap_or_else(theme::persimmon_500);
        let handler = self.on_click.filter(|_| !self.disabled);
        let label = self
            .aria_label
            .clone()
            .or_else(|| self.label.clone())
            .unwrap_or_default();

        let mut control = focusable_control(
            div()
                .id(self.id.clone())
                .when_some(self.debug_selector, |el, selector| {
                    el.debug_selector(move || selector.to_string())
                }),
            if radio {
                gpui::Role::RadioButton
            } else {
                gpui::Role::CheckBox
            },
            label,
            state,
        )
        .aria_toggled(if mixed {
            Toggled::Mixed
        } else if checked {
            Toggled::True
        } else {
            Toggled::False
        });
        if let Some(handler) = handler.clone() {
            let activate = handler.clone();
            control = on_press(
                control.on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
                    activate(&next, window, cx)
                }),
                move |window, cx| handler(&next, window, cx),
            );
        }
        let touch = self.touch_kind.is_some();
        let indicator = |el: crate::press::Control| {
            el.flex_none()
                .size(px(BOX_PX))
                .rounded(px(if radio { BOX_PX / 2. } else { BOX_RADIUS_PX }))
                .flex()
                .items_center()
                .justify_center()
                .map(|el| {
                    if filled {
                        el.bg(fill)
                    } else {
                        // Semantic outline keeps unchecked boxes above 3:1 contrast in
                        // both light and dark modes until keyboard focus takes over.
                        el.bg(theme::control_surface())
                            .border_color(if self.invalid {
                                theme::status_critical()
                            } else {
                                unchecked_border_color()
                            })
                            .when(state == Interactivity::Enabled, |el| {
                                el.hover(|el| el.bg(theme::ring_card()))
                            })
                    }
                })
                .when(radio && checked, |el| {
                    el.child(div().size(px(8.)).rounded_full().bg(theme::longan_950()))
                })
                .when(!radio && checked && !mixed, |el| {
                    el.child(
                        svg()
                            .path(icons::CHECK)
                            .size(px(CHECK_PX))
                            .text_color(theme::longan_950()),
                    )
                })
                // The bar is measured from the whole box: half its width, 2px tall.
                .when(mixed, |el| {
                    el.child(
                        div()
                            .w(px(BOX_PX / 2.0))
                            .h(px(MIXED_BAR_PX))
                            .bg(theme::longan_950()),
                    )
                })
                .when(self.disabled, |el| el.opacity(DISABLED_OPACITY))
        };
        let text_label = |text| {
            div()
                .min_w_0()
                .font_family(theme::FontFace::Code)
                .text_size(px(LABEL_TEXT_PX))
                .font_weight(FontWeight::NORMAL)
                .text_color(if self.disabled {
                    theme::rambutan_400()
                } else {
                    theme::rambutan_100()
                })
                .child(text)
        };
        if touch {
            let mark = crate::press::Control::new(
                div()
                    .id("indicator")
                    .border_1()
                    .border_color(gpui::transparent_black()),
                state,
            );
            return control
                .flex()
                .items_center()
                .gap(px(LABEL_GAP_PX))
                .min_h(gpui::px(theme::TOUCH_TARGET_PT))
                .px(px(8.))
                .rounded(px(BOX_RADIUS_PX))
                .child(indicator(mark))
                .children(self.label.map(text_label))
                .into_any_element();
        }
        let check = indicator(control);
        let Some(text) = self.label else {
            return check.into_any_element();
        };
        // Like a `<label>`, the text toggles the box; it takes no focus of its
        // own, so Tab stops on the box only.
        div()
            .id(ElementId::NamedChild(self.id.into(), "label".into()))
            .flex()
            .items_center()
            .gap(px(LABEL_GAP_PX))
            .when(self.disabled, |el| el.cursor_not_allowed())
            .child(check)
            // The theme's `choice`: the words in the body face, and the
            // secondary text color while disabled (the box alone fades).
            .child(text_label(text))
            .when_some(handler, |el, handler| {
                el.cursor_pointer()
                    .on_click(move |event: &ClickEvent, window, cx| {
                        if !event.is_keyboard() {
                            handler(&next, window, cx);
                        }
                    })
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        actions, Context, KeyBinding, Modifiers, MouseButton, TestAppContext, VisualTestContext,
    };
    use std::cell::RefCell;

    actions!(checkbox_test, [FocusNext]);

    struct Form {
        checked: bool,
        changes: Rc<RefCell<Vec<bool>>>,
        disabled: bool,
        focus: gpui::FocusHandle,
        touch: Option<ChoiceKind>,
    }

    impl Render for Form {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let changes = self.changes.clone();
            let view = cx.entity().downgrade();
            div()
                .size_full()
                .track_focus(&self.focus)
                .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
                .child(
                    Checkbox::new("due")
                        .label("Due tomorrow")
                        .checked(self.checked)
                        .disabled(self.disabled)
                        .when_some(self.touch, |el, kind| el.touch_row(kind))
                        .on_click(move |checked, _, cx| {
                            changes.borrow_mut().push(*checked);
                            let checked = *checked;
                            let _ = view.update(cx, |form, cx| {
                                form.checked = checked;
                                cx.notify();
                            });
                        }),
                )
        }
    }

    fn form(
        cx: &mut TestAppContext,
        disabled: bool,
        touch: Option<ChoiceKind>,
    ) -> (Rc<RefCell<Vec<bool>>>, &mut VisualTestContext) {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let shared = changes.clone();
        cx.update(|cx| cx.bind_keys([KeyBinding::new("tab", FocusNext, None)]));
        let (form, cx) = cx.add_window_view(move |_, cx| Form {
            checked: false,
            changes: shared,
            disabled,
            touch,
            focus: cx.focus_handle(),
        });
        // gpui dispatches no keys until something in the window has focus.
        cx.update(|window, cx| {
            let focus = form.read(cx).focus.clone();
            focus.focus(window, cx);
        });
        (changes, cx)
    }

    #[gpui::test]
    fn a_click_on_the_box_or_its_label_toggles_it(cx: &mut TestAppContext) {
        let (changes, cx) = form(cx, false, None);
        cx.simulate_click(gpui::point(px(12.0), px(12.0)), Modifiers::none());
        cx.simulate_click(gpui::point(px(60.0), px(12.0)), Modifiers::none());
        assert_eq!(*changes.borrow(), vec![true, false]);
    }

    #[gpui::test]
    fn space_toggles_the_focused_box_once(cx: &mut TestAppContext) {
        let (changes, cx) = form(cx, false, None);
        cx.simulate_keystrokes("tab space");
        assert_eq!(*changes.borrow(), vec![true]);
    }

    #[gpui::test]
    fn a_disabled_checkbox_ignores_presses(cx: &mut TestAppContext) {
        let (changes, cx) = form(cx, true, None);
        cx.simulate_mouse_down(
            gpui::point(px(12.0), px(12.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        cx.simulate_mouse_up(
            gpui::point(px(12.0), px(12.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        assert!(changes.borrow().is_empty());
    }

    #[gpui::test]
    fn tapping_the_bottom_of_a_radio_row_keeps_it_selected(cx: &mut TestAppContext) {
        let (changes, cx) = form(cx, false, Some(ChoiceKind::Radio));
        for _ in 0..2 {
            cx.simulate_click(gpui::point(px(60.), px(40.)), Modifiers::none());
        }
        assert_eq!(*changes.borrow(), vec![true, true]);
    }

    #[gpui::test]
    fn tapping_the_bottom_of_a_checkbox_row_toggles_once(cx: &mut TestAppContext) {
        let (changes, cx) = form(cx, false, Some(ChoiceKind::Checkbox));
        for _ in 0..2 {
            cx.simulate_click(gpui::point(px(60.), px(40.)), Modifiers::none());
        }
        assert_eq!(*changes.borrow(), vec![true, false]);
    }

    struct Mixed {
        changes: Rc<RefCell<Vec<bool>>>,
    }

    impl Render for Mixed {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            let changes = self.changes.clone();
            div()
                .size_full()
                .child(
                    Checkbox::new("all")
                        .label("Select all")
                        .checked(true)
                        .indeterminate(true)
                        .on_click(move |checked, _, _| changes.borrow_mut().push(*checked)),
                )
                .child(Checkbox::new("terms").label("Accept").invalid(true))
        }
    }

    #[gpui::test]
    fn a_mixed_box_asks_for_checked(cx: &mut TestAppContext) {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let shared = changes.clone();
        let (_, cx) = cx.add_window_view(move |_, _| Mixed { changes: shared });
        cx.simulate_click(gpui::point(px(12.0), px(12.0)), Modifiers::none());
        assert_eq!(*changes.borrow(), vec![true]);
    }

    fn relative_luminance(color: gpui::Rgba) -> f32 {
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    fn contrast_ratio(fg: gpui::Hsla, bg: gpui::Hsla) -> f32 {
        let bg_rgb = bg.to_rgb();
        let fg_rgb = fg.to_rgb();
        let alpha = fg_rgb.a.clamp(0.0, 1.0);
        let composited = gpui::Rgba {
            r: fg_rgb.r * alpha + bg_rgb.r * (1.0 - alpha),
            g: fg_rgb.g * alpha + bg_rgb.g * (1.0 - alpha),
            b: fg_rgb.b * alpha + bg_rgb.b * (1.0 - alpha),
            a: 1.0,
        };
        let l1 = relative_luminance(composited);
        let l2 = relative_luminance(bg_rgb);
        let (bright, dark) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (bright + 0.05) / (dark + 0.05)
    }

    #[gpui::test]
    fn unchecked_checkbox_border_clears_wcag_non_text_contrast(cx: &mut TestAppContext) {
        use crate::theme::{Theme, ThemeFamily, ThemeMode};

        for family in ThemeFamily::ALL {
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                cx.update(|cx| {
                    Theme::use_family(family, mode, None, cx);
                    let border = unchecked_border_color();
                    for (surface_name, surface) in [
                        ("canvas", theme::longan_950()),
                        ("panel", theme::longan_900()),
                        ("card", theme::longan_800()),
                    ] {
                        let ratio = contrast_ratio(border, surface);
                        assert!(
                            ratio >= 3.0,
                            "{family:?} {mode:?} on {surface_name}: unchecked checkbox border contrast {ratio:.2}:1 < 3.0:1"
                        );
                    }
                });
            }
        }
        cx.update(|cx| Theme::use_family(ThemeFamily::Bruhs, ThemeMode::Dark, None, cx));
    }
}
