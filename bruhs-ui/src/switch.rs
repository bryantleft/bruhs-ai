//! The theme's `toggle` (design.bruhs.dev §10.17): 36×20, a 16px knob 2px
//! in. Off, a quiet knob (`fg-tertiary`) on the field fill with a 20% ring;
//! on, the accent fill with the knob in the primary button's label color.
//!
//! The switch is drawn and named here; the caller attaches the press, e.g.
//! `switch(..).when(enabled, |el| on_press_view(el, cx, toggle))`.

use crate::zoom::px;
use gpui::prelude::*;
use gpui::{div, Div, Role, SharedString, Stateful, Toggled};

use crate::press::{focusable_control, Interactivity};
use crate::theme;

pub const SWITCH_WIDTH_PX: f32 = 36.0;
pub const SWITCH_HEIGHT_PX: f32 = 20.0;
pub const SWITCH_THUMB_PX: f32 = 16.0;
const SWITCH_THUMB_OFF_X_PX: f32 = 2.0;
const SWITCH_THUMB_ON_X_PX: f32 = 18.0;
const SWITCH_DISABLED_OPACITY: f32 = 0.6;

/// A `role="switch"` named `label`, on when `checked`. `id` doubles as its
/// debug selector.
pub fn switch(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    checked: bool,
    state: Interactivity,
) -> Stateful<Div> {
    // The focus border is reserved in both states; the thumb sits inside it.
    let id = id.into();
    let border = 1.0;
    let thumb_x = if checked {
        SWITCH_THUMB_ON_X_PX
    } else {
        SWITCH_THUMB_OFF_X_PX
    } - border;
    let thumb_y = (SWITCH_HEIGHT_PX - SWITCH_THUMB_PX) / 2.0 - border;
    focusable_control(
        div().id(id.clone()).debug_selector(move || id.to_string()),
        Role::Switch,
        label,
        state,
    )
    .aria_toggled(if checked {
        Toggled::True
    } else {
        Toggled::False
    })
    .relative()
    .flex_shrink_0()
    .w(px(SWITCH_WIDTH_PX))
    .h(px(SWITCH_HEIGHT_PX))
    .rounded_full()
    .map(|el| {
        if checked {
            el.bg(theme::persimmon_500())
                .border_color(theme::persimmon_500())
        } else {
            // Off and enabled, a hover lifts the track to `fill-hover`; the
            // caller's press wiring is untouched.
            el.bg(theme::control_surface())
                .border_color(theme::ring_modal())
                .when(state == Interactivity::Enabled, |el| {
                    el.hover(|el| el.bg(theme::fill_hover()))
                })
        }
    })
    .when(state == Interactivity::Disabled, |el| {
        el.opacity(SWITCH_DISABLED_OPACITY)
    })
    .child(
        div()
            .absolute()
            .left(px(thumb_x))
            .top(px(thumb_y))
            .size(px(SWITCH_THUMB_PX))
            .rounded_full()
            .bg(if checked {
                theme::longan_950()
            } else {
                theme::rambutan_500()
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::{switch, SWITCH_HEIGHT_PX, SWITCH_WIDTH_PX};
    use crate::press::Interactivity;
    use ::core::prelude::v1::test;
    use gpui::{div, Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window};

    struct Two;

    impl Render for Two {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(switch("on", "On", true, Interactivity::Enabled))
                .child(switch("off", "Off", false, Interactivity::Disabled))
        }
    }

    #[gpui::test]
    fn a_switch_has_the_webs_size_on_and_off(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Two);
        cx.run_until_parked();
        for id in ["on", "off"] {
            let bounds = cx.debug_bounds(id).expect(id);
            assert_eq!(bounds.size.width, gpui::px(SWITCH_WIDTH_PX), "{id}");
            assert_eq!(bounds.size.height, gpui::px(SWITCH_HEIGHT_PX), "{id}");
        }
    }
}
