use crate::theme;
use crate::zoom::px;
use gpui::prelude::*;
use gpui::*;

const WEB_BUTTON_GAP_PX: f32 = 6.0;
const WEB_BUTTON_RADIUS_PX: f32 = 8.0;
const WEB_BUTTON_LINE_HEIGHT: f32 = 1.5;
const WEB_BUTTON_DISABLED_OPACITY: f32 = 0.6;
const WEB_BUTTON_OUTLINE_RING_OPACITY: f32 = 0.15;

pub use crate::press::{
    is_activation_key as is_web_button_activation_key, Interactivity as ButtonState,
};

#[derive(Clone, Copy)]
pub enum WebButtonSize {
    Default,
    Small,
    IconDefault,
    IconSmall,
}

impl WebButtonSize {
    /// Minimum height, horizontal padding, vertical padding, and text size in CSS pixels.
    fn metrics(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Default => (theme::CONTROL_PX, 12.0, 5.0, theme::APP_UI_TEXT_SIZE_PX),
            Self::Small => (theme::CONTROL_SM_PX, 8.0, 4.0, 12.0),
            Self::IconDefault => (theme::CONTROL_PX, 8.0, 8.0, 14.0),
            Self::IconSmall => (theme::CONTROL_SM_PX, 6.0, 6.0, 12.0),
        }
    }
}

#[derive(Clone, Copy)]
pub enum WebButtonVariant {
    Primary,
    /// The accent at a soft fill (`btn-soft`): a secondary action that still
    /// reads as the theme's.
    Soft,
    Ghost,
    Outline,
    Destructive,
    /// Destructive but not the page's main action (`btn-soft-danger`): the
    /// default for delete buttons.
    SoftDanger,
}

/// The ring a soft button draws at rest: its ink at 20% (`--ring-20`).
const WEB_BUTTON_SOFT_RING_OPACITY: f32 = 0.20;

pub fn web_button(
    id: impl Into<ElementId>,
    variant: WebButtonVariant,
    size: WebButtonSize,
    state: ButtonState,
) -> Stateful<Div> {
    let disabled = state == ButtonState::Disabled;
    let (height, padding_x, padding_y, text_size) = size.metrics();
    let font = if matches!(size, WebButtonSize::Small | WebButtonSize::IconSmall) {
        theme::FontFace::Small
    } else {
        theme::FontFace::Interface
    };
    div()
        .id(id)
        .role(Role::Button)
        .when(!disabled, |el| el.tab_index(0))
        .when(disabled, |el| {
            el.aria_description(crate::press::UNAVAILABLE_DESCRIPTION)
        })
        .border_1()
        .border_color(gpui::transparent_black())
        // A persimmon ring vanishes on a persimmon button: the web draws its
        // ring outside the button, so the desktop's 1px inner ring turns
        // light on Primary instead.
        .focus_visible(move |el| {
            el.border_color(match variant {
                WebButtonVariant::Primary => theme::rambutan_100(),
                WebButtonVariant::Destructive | WebButtonVariant::SoftDanger => {
                    theme::status_critical()
                }
                _ => theme::persimmon_400(),
            })
        })
        .flex()
        .items_center()
        .justify_center()
        .gap(px(WEB_BUTTON_GAP_PX))
        .font_family(font)
        .font_weight(FontWeight::MEDIUM)
        .rounded(px(WEB_BUTTON_RADIUS_PX))
        .line_height(relative(WEB_BUTTON_LINE_HEIGHT))
        .min_h(px(height))
        .when(
            matches!(size, WebButtonSize::IconDefault | WebButtonSize::IconSmall),
            |el| el.min_w(px(height)),
        )
        .px(px(padding_x))
        .py(px(padding_y))
        .text_size(px(text_size))
        .map(|el| match variant {
            WebButtonVariant::Primary => el
                .border_1()
                .border_color(theme::persimmon_500())
                .bg(theme::persimmon_500())
                .text_color(theme::longan_950())
                .when(!disabled, |el| {
                    // Only the fill changes, so the focus ring keeps the edge.
                    el.hover(|el| el.bg(theme::persimmon_400()))
                        .active(|el| el.bg(theme::accent_fill_active()))
                }),
            WebButtonVariant::Soft => el
                .border_1()
                .border_color(theme::persimmon_400().opacity(WEB_BUTTON_SOFT_RING_OPACITY))
                .bg(theme::accent_soft())
                .text_color(theme::accent_soft_text())
                .when(!disabled, |el| {
                    el.hover(|el| el.bg(theme::accent_soft_hover()))
                }),
            // `fill-hover` is an ink overlay, so the hover shows on a card or
            // a menu as well as on the canvas.
            WebButtonVariant::Ghost => el
                .text_color(theme::rambutan_100())
                .when(!disabled, |el| el.hover(|el| el.bg(theme::fill_hover()))),
            WebButtonVariant::Outline => el
                .border_1()
                .border_color(theme::rambutan_100().opacity(WEB_BUTTON_OUTLINE_RING_OPACITY))
                .bg(hsla(0.0, 0.0, 0.0, 0.0))
                .text_color(theme::rambutan_100())
                .when(!disabled, |el| el.hover(|el| el.bg(theme::fill_hover()))),
            WebButtonVariant::Destructive => el
                .border_1()
                .border_color(theme::lychee_600())
                .bg(theme::lychee_600())
                .text_color(theme::lychee_50())
                .when(!disabled, |el| {
                    el.hover(|el| el.bg(theme::lychee_500()))
                        .active(|el| el.bg(theme::lychee_600()))
                }),
            WebButtonVariant::SoftDanger => el
                .border_1()
                .border_color(theme::status_critical().opacity(WEB_BUTTON_SOFT_RING_OPACITY))
                .bg(theme::danger_soft())
                .text_color(theme::danger_soft_text())
                .when(!disabled, |el| {
                    el.hover(|el| el.bg(theme::danger_soft_hover()))
                }),
        })
        .when(disabled, |el| {
            el.opacity(WEB_BUTTON_DISABLED_OPACITY).cursor_not_allowed()
        })
        .when(!disabled, |el| el.cursor_pointer())
}

#[cfg(test)]
mod tests {
    use gpui::{
        div, px, Context, FocusHandle, InteractiveElement, IntoElement, Modifiers, MouseButton,
        ParentElement, Render, Styled, TestAppContext, Window,
    };

    use super::{
        is_web_button_activation_key, WebButtonSize, WEB_BUTTON_DISABLED_OPACITY,
        WEB_BUTTON_GAP_PX, WEB_BUTTON_LINE_HEIGHT, WEB_BUTTON_OUTLINE_RING_OPACITY,
        WEB_BUTTON_RADIUS_PX,
    };

    #[test]
    fn activation_keys_should_match_web_button_keyboard_behavior() {
        assert!(is_web_button_activation_key("enter"));
        assert!(is_web_button_activation_key("space"));
        assert!(!is_web_button_activation_key("escape"));
    }

    struct ButtonHarness {
        focus: FocusHandle,
    }

    impl Render for ButtonHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div().size_full().flex().items_start().child(
                super::web_button(
                    "alignment-button",
                    super::WebButtonVariant::Ghost,
                    super::WebButtonSize::Default,
                    super::ButtonState::Enabled,
                )
                .track_focus(&self.focus)
                .debug_selector(|| "alignment-button".to_string())
                .child(
                    div()
                        .debug_selector(|| "alignment-label".to_string())
                        .child("Open"),
                ),
            )
        }
    }

    #[gpui::test]
    fn button_label_stays_centered_without_hover_or_focus_layout_shift(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ButtonHarness {
            focus: cx.focus_handle(),
        });
        cx.run_until_parked();
        let bounds = cx.debug_bounds("alignment-button").expect("button");
        let label = cx.debug_bounds("alignment-label").expect("label");
        assert!((f32::from(label.center().x - bounds.center().x)).abs() <= 0.5);
        assert!((f32::from(label.center().y - bounds.center().y)).abs() <= 0.5);

        cx.simulate_mouse_move(bounds.center(), None, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("alignment-button"), Some(bounds));
        assert_eq!(cx.debug_bounds("alignment-label"), Some(label));

        cx.simulate_mouse_down(bounds.center(), MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("alignment-button"), Some(bounds));
        cx.simulate_mouse_up(bounds.center(), MouseButton::Left, Modifiers::default());
        cx.simulate_keystrokes("right");
        view.update_in(cx, |view, window, cx| view.focus.focus(window, cx));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("alignment-button"), Some(bounds));
        assert_eq!(cx.debug_bounds("alignment-label"), Some(label));
        assert!(bounds.size.height >= px(32.0));
    }

    fn luminance(color: gpui::Hsla) -> f32 {
        let c = color.to_rgb();
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    #[test]
    fn a_pressed_primary_button_keeps_its_label_readable() {
        let (fill, label) = (
            luminance(crate::theme::accent_fill_active()),
            luminance(crate::theme::longan_950()),
        );
        let ratio = (fill + 0.05) / (label + 0.05);
        assert!(ratio >= 4.5, "pressed primary label {ratio:.2}:1");
    }

    struct Variants;

    impl Render for Variants {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            use super::WebButtonVariant::*;
            div().flex().children(
                [Primary, Soft, Ghost, Outline, Destructive, SoftDanger]
                    .into_iter()
                    .enumerate()
                    .map(|(index, variant)| {
                        super::web_button(
                            ("variant", index),
                            variant,
                            WebButtonSize::Default,
                            super::ButtonState::Enabled,
                        )
                        .child("Delete")
                    }),
            )
        }
    }

    #[gpui::test]
    fn every_variant_renders(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Variants);
        cx.run_until_parked();
    }

    #[test]
    fn desktop_web_button_metrics_should_match_web_reference() {
        assert_eq!(crate::theme::UI_FONT_FAMILY, "Monaspace Argon");
        assert_eq!(WEB_BUTTON_GAP_PX, 6.0);
        assert_eq!(WEB_BUTTON_RADIUS_PX, 8.0);
        assert_eq!(WEB_BUTTON_LINE_HEIGHT, 1.5);
        assert_eq!(WEB_BUTTON_DISABLED_OPACITY, 0.6);
        assert_eq!(WebButtonSize::Default.metrics(), (32.0, 12.0, 5.0, 13.0));
        assert_eq!(WebButtonSize::Small.metrics(), (28.0, 8.0, 4.0, 12.0));
        assert_eq!(WebButtonSize::IconDefault.metrics(), (32.0, 8.0, 8.0, 14.0));
        assert_eq!(WebButtonSize::IconSmall.metrics(), (28.0, 6.0, 6.0, 12.0));
        assert_eq!(WEB_BUTTON_OUTLINE_RING_OPACITY, 0.15);
    }
}
