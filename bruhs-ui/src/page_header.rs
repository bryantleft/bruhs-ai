//! Page header: the page title, an optional one-line subtitle, and room for
//! actions on the right, drawn in the window's top bar.

use crate::theme;
use crate::zoom::px;
use gpui::prelude::*;
use gpui::*;

/// Where a page's content starts, in from the page's left edge: under the
/// sidebar toggle's icon in the top bar, so the page and the bar share one
/// edge. Grids that run edge to edge inset their text by it instead.
pub const PAGE_GUTTER_PX: f32 = 20.0;

/// The page's title in the window's top bar, beside the sidebar toggle:
/// the title, its subtitle in a quieter tone, then empty space that drags
/// the window. Add the page's actions with `.child(…)`; they sit on the
/// right. It fills the bar's height and takes the room left in it.
pub fn page_header(title: impl Into<SharedString>, subtitle: Option<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .gap_3()
        .child(
            // Its own width first (so a wrapping header moves the actions
            // under it), then whatever room is left; the subtitle gives
            // way when space is short.
            div()
                .debug_selector(|| "desktop-page-title".to_string())
                .flex_grow(1.0)
                .min_w_0()
                // Its line's height, not the header's: a wrapped header
                // would otherwise size the title to both lines.
                .self_stretch()
                .flex()
                .items_center()
                .gap_3()
                .child(page_title(title))
                .when_some(subtitle, |header, subtitle| {
                    header.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family(theme::FontFace::Code)
                            .text_size(px(12.0))
                            .text_color(theme::rambutan_500())
                            .child(subtitle),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .window_control_area(WindowControlArea::Drag),
                ),
        )
}

/// The page's `h1` at the top bar's text size, for pages whose top-bar row
/// is their own (a calendar's month, a project's name).
pub fn page_title(title: impl Into<SharedString>) -> Stateful<Div> {
    let title: SharedString = title.into();
    div()
        .id("page-title")
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(title.clone())
        .flex_shrink_0()
        .font_family(theme::FontFace::Heading)
        .text_size(px(15.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::rambutan_100())
        .child(title)
}

/// Empty top-bar space that drags the window, for a page's own row.
pub fn drag_space() -> Div {
    div()
        .flex_1()
        .h_full()
        .window_control_area(WindowControlArea::Drag)
}
