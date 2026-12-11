//! Breadcrumb navigation row (the theme's `.breadcrumb`): ancestors in the
//! secondary text, the current place in the text color, a caret between.
//!
//! Supports static labels, clickable ancestor buttons, and custom interactive
//! segments (such as toolbar filter dropdowns) in a single horizontal rail.

use crate::icons;
use crate::press::on_press;
use crate::theme::{self, FontFace};
use crate::zoom::px;
use gpui::prelude::*;
use gpui::{div, svg, AnyElement, App, FontWeight, Role, SharedString, Window};
use std::rc::Rc;

/// Crumb text: the web's 14px, one step down for desktop density.
const CRUMB_TEXT_SIZE_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
/// A link or the current place: room under a finger (web `--spacing(0.5)
/// --spacing(1.5)`).
const CRUMB_PADDING_X_PX: f32 = 6.0;
const CRUMB_PADDING_Y_PX: f32 = 2.0;
/// `radius-seed`.
const CRUMB_RADIUS_PX: f32 = 4.0;
/// The caret between crumbs, beside 13px text that is not clickable.
const CARET_SIZE_PX: f32 = theme::ICON_INLINE_SM_PX;

/// Handler invoked when a clickable [`BreadcrumbItem::Action`] is activated.
pub type BreadcrumbActionHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// One segment in a [`Breadcrumb`] trail.
pub enum BreadcrumbItem {
    /// Non-interactive root or ancestor label (`rambutan-400`).
    Root { label: SharedString },
    /// Current-location trailing label (`rambutan-100`, medium, truncates
    /// to fit).
    Current {
        label: SharedString,
        debug_selector: Option<SharedString>,
    },
    /// Clickable ancestor (`rambutan-400`, `fill-hover` on hover).
    Action {
        id: SharedString,
        label: SharedString,
        aria_label: SharedString,
        debug_selector: Option<SharedString>,
        on_press: BreadcrumbActionHandler,
    },
    /// Caller-supplied element (for example, a toolbar filter dropdown).
    Custom(AnyElement),
}

impl BreadcrumbItem {
    pub fn root(label: impl Into<SharedString>) -> Self {
        Self::Root {
            label: label.into(),
        }
    }

    pub fn current(label: impl Into<SharedString>) -> Self {
        Self::Current {
            label: label.into(),
            debug_selector: None,
        }
    }

    pub fn current_with_selector(
        label: impl Into<SharedString>,
        debug_selector: impl Into<SharedString>,
    ) -> Self {
        Self::Current {
            label: label.into(),
            debug_selector: Some(debug_selector.into()),
        }
    }

    pub fn action(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        aria_label: impl Into<SharedString>,
        on_press: BreadcrumbActionHandler,
    ) -> Self {
        let id = id.into();
        Self::Action {
            debug_selector: Some(id.clone()),
            id,
            label: label.into(),
            aria_label: aria_label.into(),
            on_press,
        }
    }

    pub fn custom(element: impl IntoElement) -> Self {
        Self::Custom(element.into_any_element())
    }
}

/// Horizontal breadcrumb bar with caret separators and `Role::Navigation`.
#[derive(IntoElement)]
pub struct Breadcrumb {
    id: SharedString,
    aria_label: SharedString,
    gap_px: f32,
    items: Vec<BreadcrumbItem>,
}

impl Breadcrumb {
    pub fn new(id: impl Into<SharedString>, items: Vec<BreadcrumbItem>) -> Self {
        Self {
            id: id.into(),
            aria_label: "Breadcrumb".into(),
            gap_px: 2.0,
            items,
        }
    }

    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = label.into();
        self
    }

    pub fn gap_px(mut self, gap: f32) -> Self {
        self.gap_px = gap;
        self
    }
}

impl RenderOnce for Breadcrumb {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut row = div()
            .id(self.id)
            .role(Role::Navigation)
            .aria_label(self.aria_label)
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(self.gap_px))
            .font_family(FontFace::Code)
            .text_size(px(CRUMB_TEXT_SIZE_PX))
            .text_color(theme::rambutan_400());

        for (index, item) in self.items.into_iter().enumerate() {
            if index > 0 {
                // Drawn, not written: an svg with no role or label is not
                // read out, as the web's `::before` caret is not.
                row = row.child(
                    svg()
                        .path(icons::CHEVRON_RIGHT)
                        .size(px(CARET_SIZE_PX))
                        .flex_shrink_0()
                        .text_color(theme::rambutan_500()),
                );
            }
            let node: AnyElement = match item {
                BreadcrumbItem::Root { label } => {
                    div().flex_shrink_0().child(label).into_any_element()
                }
                BreadcrumbItem::Current {
                    label,
                    debug_selector,
                } => div()
                    .when_some(debug_selector, |el, selector| {
                        el.debug_selector(move || selector.to_string())
                    })
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .px(px(CRUMB_PADDING_X_PX))
                    .py(px(CRUMB_PADDING_Y_PX))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::rambutan_100())
                    .child(label)
                    .into_any_element(),
                BreadcrumbItem::Action {
                    id,
                    label,
                    aria_label,
                    debug_selector,
                    on_press: handler,
                } => on_press(
                    div()
                        .id(id)
                        .role(Role::Button)
                        .tab_index(0)
                        .when_some(debug_selector, |el, selector| {
                            el.debug_selector(move || selector.to_string())
                        })
                        .aria_label(aria_label)
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        // The focus ring's 1px border is part of the padding,
                        // so a link's label lines up with the current place's.
                        .px(px(CRUMB_PADDING_X_PX - 1.0))
                        .py(px(CRUMB_PADDING_Y_PX - 1.0))
                        .rounded(px(CRUMB_RADIUS_PX))
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .cursor_pointer()
                        .hover(|el| el.bg(theme::fill_hover()).text_color(theme::rambutan_100()))
                        .focus_visible(crate::press::focus_ring)
                        .child(label),
                    move |window, cx| handler(window, cx),
                )
                .into_any_element(),
                BreadcrumbItem::Custom(el) => el,
            };
            row = row.child(node);
        }

        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, TestAppContext};

    struct BreadcrumbHarness {
        back_clicks: usize,
    }

    impl gpui::Render for BreadcrumbHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let entity = cx.entity().downgrade();
            Breadcrumb::new(
                "test-breadcrumb",
                vec![
                    BreadcrumbItem::root("Settings"),
                    BreadcrumbItem::action(
                        "crumb-back-about",
                        "About",
                        "Back to About",
                        Rc::new(move |_, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.back_clicks += 1;
                                cx.notify();
                            });
                        }),
                    ),
                    BreadcrumbItem::current_with_selector(
                        "Open source licenses",
                        "test-crumb-current",
                    ),
                ],
            )
        }
    }

    #[gpui::test]
    fn breadcrumb_activates_action_and_lays_out_current_segment(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| BreadcrumbHarness { back_clicks: 0 });
        cx.run_until_parked();

        let action = cx.debug_bounds("crumb-back-about").expect("action crumb");
        let current = cx
            .debug_bounds("test-crumb-current")
            .expect("current crumb");
        assert!(current.left() > action.right());

        cx.simulate_click(action.center(), gpui::Modifiers::default());
        assert_eq!(view.read_with(cx, |h, _| h.back_clicks), 1);
    }
}
