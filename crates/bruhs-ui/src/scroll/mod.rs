//! Scrollbars and scrollable containers.
//!
//! - [`ScrollableElement::overflow_y_scrollbar`] (and `_x_`, both) turns an
//!   element into a scroll area with a bar.
//! - [`ScrollableElement::vertical_scrollbar`] overlays a bar on an element
//!   that already scrolls with a [`gpui::ScrollHandle`].
//! - [`Scrollbar`] is the bar itself, for a gpui `list` or `uniform_list`.
//! - [`reveal_on_focus`] scrolls a control into view when it takes focus,
//!   and [`reveal_now`] on the frame that draws it.

mod reveal;
mod scrollable;
mod scrollbar;

pub use reveal::{reveal_now, reveal_on_focus, revealed_offset, RevealOnFocus};
pub use scrollable::{Scrollable, ScrollableElement};
pub use scrollbar::{
    scrollbar_style, set_scrollbar_style, Scrollbar, ScrollbarAxis, ScrollbarHandle, ScrollbarMode,
    ScrollbarStyle, SCROLLBAR_REACH_PX,
};
