//! Shared card, floating popover, and menu row primitives.
//!
//! Uses tone-and-ring elevation (no drop shadows), per `docs/ui-standards.md`.

use crate::button::ButtonState;
use crate::theme;
use crate::zoom::px;
use gpui::prelude::*;
use gpui::{div, relative, svg, Div, ElementId, FontWeight, Role, SharedString, Stateful};

/// Radius of a panel or card (`rounded-lychee`).
pub const CARD_RADIUS_PX: f32 = 14.0;
/// Radius of a floating popover, menu or details card (`rounded-lychee`).
pub const POPOVER_RADIUS_PX: f32 = 14.0;
/// Minimum menu/action row height inside popovers and cards: the shared
/// control size, so larger text grows the row instead of clipping it.
pub const MENU_ROW_HEIGHT_PX: f32 = theme::CONTROL_PX;
/// Radius of a menu row (`rounded-grape`).
pub const MENU_ROW_RADIUS_PX: f32 = 8.0;
const MENU_ROW_ICON_PX: f32 = theme::ICON_INLINE_PX;
const MENU_ROW_TEXT_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
/// A disabled menu row (bruhs `.menu-item:disabled`).
const MENU_ROW_DISABLED_OPACITY: f32 = 0.5;
const POPOVER_HEADER_HEIGHT_PX: f32 = 36.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardVariant {
    /// Solid muted surface with subtle ring (default).
    Solid,
    /// Slightly lifted surface sitting above the page background.
    Elevated,
    /// Quiet surface with a low-contrast ring for lightweight grouping.
    Subtle,
}

/// A bordered card container matching web's `Card`.
pub fn card(variant: CardVariant) -> Div {
    let (bg, border) = match variant {
        CardVariant::Solid => (theme::longan_800(), theme::ring_card()),
        CardVariant::Elevated => (theme::longan_700(), theme::ring_floating()),
        CardVariant::Subtle => (theme::longan_900(), theme::ring_panel()),
    };
    div()
        .rounded(px(CARD_RADIUS_PX))
        .p_4()
        .bg(bg)
        .border_1()
        .border_color(border)
}

/// A floating popover or card surface with tone-and-ring elevation (no drop
/// shadow): the `surface-floating` role inside the floating ring.
pub fn popover_card(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .rounded(px(POPOVER_RADIUS_PX))
        .border_1()
        .border_color(theme::ring_floating())
        .bg(theme::surface_floating())
        .overflow_hidden()
        .flex()
        .flex_col()
}

/// Crisp header strip with a bottom hairline for floating cards and popovers.
pub fn popover_header(title: impl Into<SharedString>) -> Div {
    div()
        .relative()
        .h(px(POPOVER_HEADER_HEIGHT_PX))
        .pl_3()
        .pr_2()
        .border_b_1()
        .border_color(theme::hairline())
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::rambutan_100())
                .child(title.into()),
        )
}

/// A full-width left-aligned action row with a leading 14px icon for menus
/// and popovers: 13px label, `fill-hover` under the pointer and while
/// keyboard-highlighted (with the focus ring).
pub fn menu_row(
    id: impl Into<SharedString>,
    icon_path: &'static str,
    label: impl Into<SharedString>,
    state: ButtonState,
) -> Stateful<Div> {
    let id = id.into();
    let selector = id.to_string();
    let label = label.into();
    let enabled = state == ButtonState::Enabled;
    div()
        .id(id)
        .role(Role::Button)
        .debug_selector(move || selector)
        .aria_label(label.clone())
        .border_1()
        .border_color(gpui::transparent_black())
        .flex()
        .items_center()
        .line_height(relative(1.5))
        .min_h(px(MENU_ROW_HEIGHT_PX))
        .w_full()
        .min_w_0()
        .px_2()
        .py_1()
        .rounded(px(MENU_ROW_RADIUS_PX))
        .justify_start()
        .gap_2()
        .font_family(theme::FontFace::Interface)
        .text_size(px(MENU_ROW_TEXT_PX))
        .text_color(theme::rambutan_200())
        .when(enabled, |el| {
            el.tab_index(0)
                .cursor_pointer()
                .hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
                .focus_visible(|el| crate::press::focus_ring(el).bg(theme::fill_hover()))
        })
        .when(!enabled, |el| {
            el.opacity(MENU_ROW_DISABLED_OPACITY).cursor_not_allowed()
        })
        .child(
            svg()
                .path(icon_path)
                .size(px(MENU_ROW_ICON_PX))
                .flex_shrink_0()
                .text_color(theme::rambutan_400()),
        )
        .child(div().min_w_0().truncate().child(label))
}

#[cfg(test)]
mod tests {
    use super::{card, menu_row, popover_card, popover_header, CardVariant, MENU_ROW_HEIGHT_PX};
    use crate::button::ButtonState;
    use crate::icons;
    use ::core::prelude::v1::test;
    use gpui::{
        div, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled,
        TestAppContext, Window,
    };

    struct Sample;

    impl Render for Sample {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    card(CardVariant::Solid)
                        .debug_selector(|| "solid-card".to_owned())
                        .child("Card body"),
                )
                .child(
                    popover_card("sample-popover")
                        .debug_selector(|| "sample-popover".to_owned())
                        .w(gpui::px(240.0))
                        .child(popover_header("Details"))
                        .child(div().p_1p5().child(menu_row(
                            "sample-row",
                            icons::CHECK,
                            "Action",
                            ButtonState::Enabled,
                        ))),
                )
        }
    }

    #[gpui::test]
    fn card_popover_and_menu_row_render_with_consistent_geometry(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Sample);
        cx.run_until_parked();
        assert!(cx.debug_bounds("solid-card").is_some());
        let popover = cx.debug_bounds("sample-popover").expect("sample-popover");
        assert_eq!(popover.size.width, gpui::px(240.0));
        let row = cx.debug_bounds("sample-row").expect("sample-row");
        assert_eq!(row.size.height, gpui::px(MENU_ROW_HEIGHT_PX));
    }

    #[gpui::test]
    fn component_rings_flip_polarity_between_dark_and_light_modes(cx: &mut TestAppContext) {
        use crate::theme::{self, Theme, ThemeMode};

        cx.update(|cx| {
            Theme::change(ThemeMode::Dark, None, cx);
            assert!(theme::ring_panel().l > 0.5);
            assert!(theme::ring_card().l > 0.5);
            assert!(theme::ring_floating().l > 0.5);

            Theme::change(ThemeMode::Light, None, cx);
            assert!(theme::ring_panel().l < 0.5);
            assert!(theme::ring_card().l < 0.5);
            assert!(theme::ring_floating().l < 0.5);

            Theme::change(ThemeMode::Dark, None, cx);
        });
    }
}
