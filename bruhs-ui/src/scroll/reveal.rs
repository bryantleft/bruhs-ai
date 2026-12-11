//! Keeping a focused control in view inside a scroll area, as a browser
//! scrolls a focused control into view. gpui moves focus on Tab without
//! scrolling, so in a short window or at a large text size Tab can land on
//! a field below the fold.

use gpui::{
    point, AnyElement, App, Bounds, Element, ElementId, FocusHandle, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, ScrollHandle, Window,
};
use std::panic::Location;

/// Wraps `child` so that when `focus`, or a control inside it, takes focus,
/// `scroll` moves just enough to show it. It scrolls once per arrival, so
/// the person can scroll away while it keeps focus. `scroll` must be the
/// handle of a scroll area that holds `child`, at any depth.
#[track_caller]
pub fn reveal_on_focus(
    focus: &FocusHandle,
    scroll: &ScrollHandle,
    child: impl IntoElement,
) -> RevealOnFocus {
    RevealOnFocus {
        id: ElementId::CodeLocation(*Location::caller()),
        focus: Some(focus.clone()),
        scroll: scroll.clone(),
        child: child.into_any_element(),
    }
}

/// Wraps `child` so that the frame that draws it moves `scroll` just enough
/// to show it, focused or not. Draw it this way for one frame, when
/// something asks for the reveal (an undo that brings a row back), or the
/// person could not scroll away from it. `scroll` must be the handle of a
/// scroll area that holds `child`, at any depth.
#[track_caller]
pub fn reveal_now(scroll: &ScrollHandle, child: impl IntoElement) -> RevealOnFocus {
    RevealOnFocus {
        id: ElementId::CodeLocation(*Location::caller()),
        focus: None,
        scroll: scroll.clone(),
        child: child.into_any_element(),
    }
}

/// See [`reveal_on_focus`] and [`reveal_now`].
pub struct RevealOnFocus {
    id: ElementId,
    /// `None` reveals on every frame that draws it ([`reveal_now`]).
    focus: Option<FocusHandle>,
    scroll: ScrollHandle,
    child: AnyElement,
}

impl RevealOnFocus {
    /// Set the id that remembers focus across frames. Needed only when one
    /// call site draws several of these under the same parent.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }
}

/// The vertical scroll offset that shows `item` in `view`, given the
/// current offset (zero or negative, as gpui keeps it) and the furthest the
/// area scrolls. An item taller than the view shows its top.
pub fn revealed_offset(
    view: Bounds<Pixels>,
    item: Bounds<Pixels>,
    offset: Pixels,
    max: Pixels,
) -> Pixels {
    let shifted = if item.top() < view.top() || item.size.height > view.size.height {
        offset + (view.top() - item.top())
    } else if item.bottom() > view.bottom() {
        offset - (item.bottom() - view.bottom())
    } else {
        offset
    };
    shifted.clamp(-max, Pixels::ZERO)
}

impl IntoElement for RevealOnFocus {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for RevealOnFocus {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let arrived = match &self.focus {
            Some(focus) => {
                let focused = focus.contains_focused(window, cx);
                id.is_some_and(|id| {
                    window.with_element_state(id, |was: Option<bool>, _| {
                        (focused && !was.unwrap_or(false), focused)
                    })
                })
            }
            None => true,
        };
        if arrived {
            let view = self.scroll.bounds();
            let offset = self.scroll.offset();
            let y = revealed_offset(view, bounds, offset.y, self.scroll.max_offset().y);
            if y != offset.y {
                // This frame already placed the area's children, so move it
                // after the frame and draw again.
                let scroll = self.scroll.clone();
                window.defer(cx, move |window, _| {
                    scroll.set_offset(point(offset.x, y));
                    window.refresh();
                });
            }
        }
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::revealed_offset;
    use ::core::prelude::v1::test;
    use gpui::{point, px, size, Bounds};

    fn rows(top: f32, height: f32) -> Bounds<gpui::Pixels> {
        Bounds::new(point(px(0.0), px(top)), size(px(100.0), px(height)))
    }

    #[test]
    fn a_visible_item_does_not_scroll() {
        let view = rows(100.0, 200.0);
        assert_eq!(
            revealed_offset(view, rows(150.0, 40.0), px(-30.0), px(500.0)),
            px(-30.0)
        );
    }

    #[test]
    fn an_item_below_scrolls_up_to_its_bottom() {
        let view = rows(100.0, 200.0);
        // Its bottom at 360 is 60 past the view's 300.
        assert_eq!(
            revealed_offset(view, rows(320.0, 40.0), px(0.0), px(500.0)),
            px(-60.0)
        );
    }

    #[test]
    fn an_item_above_scrolls_back_to_its_top() {
        let view = rows(100.0, 200.0);
        assert_eq!(
            revealed_offset(view, rows(70.0, 40.0), px(-80.0), px(500.0)),
            px(-50.0)
        );
    }

    #[test]
    fn a_tall_item_shows_its_top_within_the_scroll_range() {
        let view = rows(100.0, 200.0);
        assert_eq!(
            revealed_offset(view, rows(400.0, 300.0), px(0.0), px(500.0)),
            px(-300.0)
        );
        assert_eq!(
            revealed_offset(view, rows(400.0, 300.0), px(0.0), px(120.0)),
            px(-120.0)
        );
    }
}
