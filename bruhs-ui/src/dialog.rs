//! Modal dialog backdrop and card chrome (`role="dialog"` / `role="alertdialog"`).
//!
//! Warm `longan-950/70` scrim,
//! `22px` (`mango`) card radius, `longan-800` modal tone, and `ring_modal()` border
//! with no drop shadows.
//!
//! The scrim and its card enter together over [`motion::DIALOG_ENTER`]
//! (theme `animate-pop-in`, as a fade: gpui cannot scale a subtree). The
//! window's native blur lands at once, since it is not drawn by gpui.

use crate::motion::{self, Enter};
use crate::native_blur::BlurScrimHandle;
use crate::theme::{self, ActiveTheme};
use crate::zoom::px;
use gpui::prelude::*;
use gpui::{div, relative, App, Div, ElementId, IntoElement, Role, SharedString, Stateful};

mod prompt;
pub(crate) use prompt::render_prompt;

/// Modal scrim opacity (`bg-longan-950/70`).
pub const DIALOG_OVERLAY_OPACITY: f32 = 0.70;
/// Modal card corner radius (`rounded-mango`, as the bruhs `.dialog`).
pub const DIALOG_RADIUS_PX: f32 = 22.0;
/// Inside padding of a modal card (`.dialog`: `--spacing(6)`).
pub const DIALOG_PADDING_PX: f32 = 24.0;
/// Vertical edge padding for centered modals (`2rem` = 32px).
pub const DIALOG_EDGE_GAP_PX: f32 = 32.0;
/// Maximum horizontal share of the window a modal may occupy.
pub const DIALOG_MAX_WIDTH_RATIO: f32 = 0.92;

/// Full-window modal scrim that centers the dialog and blocks clicks underneath.
/// It and everything in it fade in when it opens; clicks and focus are live
/// from its first frame.
pub fn dialog_backdrop(id: impl Into<ElementId>) -> Enter<Stateful<Div>> {
    let backdrop = div()
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .left_0()
        .occlude()
        .id(id)
        .bg(theme::longan_950().opacity(DIALOG_OVERLAY_OPACITY))
        .flex()
        .items_center()
        .justify_center()
        .py(px(DIALOG_EDGE_GAP_PX));
    motion::enter(backdrop, motion::DIALOG_ENTER)
}

fn centered_dialog_backdrop(id: impl Into<ElementId>) -> Enter<Stateful<Div>> {
    dialog_backdrop(id)
}

/// Shared modal card with a native backdrop blur.
pub fn dialog_card(
    id: impl Into<ElementId>,
    aria_label: impl Into<SharedString>,
    role: Role,
    blur: &BlurScrimHandle,
    cx: &App,
) -> Stateful<Div> {
    dialog_panel(id, aria_label, role, cx).child(dialog_blur(blur))
}

/// Native blur mask for a card with the shared dialog radius.
pub fn dialog_blur(blur: &BlurScrimHandle) -> impl IntoElement {
    blur.backdrop(px(DIALOG_RADIUS_PX))
}

/// Modal card shell with `role="dialog"` (or `AlertDialog`), modal tone, and `tab_group()`.
pub fn dialog_panel(
    id: impl Into<ElementId>,
    aria_label: impl Into<SharedString>,
    role: Role,
    cx: &App,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(role)
        .aria_label(aria_label.into())
        .max_w(relative(DIALOG_MAX_WIDTH_RATIO))
        .rounded(px(DIALOG_RADIUS_PX))
        .border_1()
        .border_color(theme::ring_modal())
        .bg(theme::glass_surface(theme::longan_800()))
        .text_color(cx.theme().popover_foreground)
        .flex()
        .flex_col()
        .overflow_hidden()
        .tab_group()
}

#[cfg(test)]
mod tests {
    use super::{dialog_backdrop, dialog_card};
    use crate::native_blur::BlurScrimHandle;
    use ::core::prelude::v1::test;
    use gpui::{
        div, Context, InteractiveElement, IntoElement, ParentElement, Render, Role, Styled,
        TestAppContext, Window,
    };

    #[derive(Default)]
    struct Sample(BlurScrimHandle);

    impl Render for Sample {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            div().size_full().relative().child(
                dialog_backdrop("sample-overlay").child(
                    dialog_card("sample-dialog", "Sample", Role::Dialog, &self.0, cx)
                        .debug_selector(|| "sample-dialog".to_owned())
                        .w(gpui::px(420.0))
                        .p_4()
                        .child("Hello"),
                ),
            )
        }
    }

    #[gpui::test]
    fn dialog_shell_renders_centered_card(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (sample, cx) = cx.add_window_view(|_, _| Sample::default());
        cx.run_until_parked();
        let bounds = cx.debug_bounds("sample-dialog").expect("sample-dialog");
        assert_eq!(bounds.size.width, gpui::px(420.0));
        assert!(bounds.size.height > gpui::px(0.0));
        assert_eq!(
            sample.read_with(cx, |sample, _| sample.0.clear_bounds()),
            Some(bounds)
        );
    }
}
