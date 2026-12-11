//! Accessible tab lists, triggers, and panels (`role="tablist"` / `role="tab"` /
//! `role="tabpanel"`).
//!
//! Covers text tabs on a hairline (the theme's `.tabs`, used in the import
//! and move-in pickers) and segmented tabs (`.segmented`, used in compact
//! switchers like Capture). Prefer [`Tabs`] over
//! raw [`tab_list`] + [`tab_trigger`] so the list owns roving focus and
//! Left/Right/Home/End keyboard movement per the W3C APG tabs pattern.

use std::rc::Rc;

use crate::press::on_press;
use crate::theme::{self, FontFace};
use crate::zoom::px;
use gpui::prelude::*;
use gpui::{
    div, AnyElement, App, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent, Orientation, Role,
    SharedString, Stateful, StyleRefinement, Window,
};

/// The segmented track's corners (`radius-grape`).
const SEGMENTED_RADIUS_PX: f32 = 8.0;
/// A segmented item's and a text tab's corners (`radius-seed`): the focus
/// ring follows them.
const TRIGGER_RADIUS_PX: f32 = 4.0;
/// The web's 14px tab labels, one step down for desktop density.
const TAB_TEXT_SIZE_PX: f32 = theme::APP_UI_TEXT_SIZE_PX;
/// Space between text tabs (web `gap: --spacing(5)`).
const LINE_TAB_GAP_PX: f32 = 20.0;
/// A text tab's side padding (web `--spacing(0.5)`).
const LINE_TAB_PADDING_X_PX: f32 = 2.0;
/// The chosen text tab's accent line.
const LINE_TAB_MARK_PX: f32 = 2.0;
/// Inside the segmented track's 1px ring (`padding: --spacing(1)`): with
/// 24px items the track is a whole 32px control.
const SEGMENTED_INSET_PX: f32 = 3.0;
/// A segmented item's side padding. The theme's 12px is for 14px words on
/// a 41px track; the desktop's 24px items take 10px.
const SEGMENTED_ITEM_X_PX: f32 = 10.0;
/// Between a segmented item's icon and its words (`--spacing(1.5)`).
const SEGMENTED_ITEM_GAP_PX: f32 = 6.0;
/// The words' line: whole pixels, so the item is a whole 24px.
const SEGMENTED_LINE_PX: f32 = 20.0;

/// Visual treatment for a tab list and its triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabStyle {
    /// Scrollable row of text tabs on a hairline (the theme's `.tabs`): the
    /// chosen tab takes the text color and a 2px accent line under it. For
    /// dialog source pickers.
    Line,
    /// A `fill` track in a 10% ring with the chosen item raised
    /// (`longan-700` in a 10% ring), the theme's `.segmented`.
    Segmented,
}

/// Callback invoked when a tab is activated via pointer, Enter/Space, or arrow keys.
pub type TabSelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// One tab inside [`Tabs`].
pub struct TabItem {
    id: ElementId,
    aria_label: SharedString,
    debug_selector: Option<SharedString>,
    group: Option<SharedString>,
    focus: Option<FocusHandle>,
    disabled: bool,
    content: Vec<AnyElement>,
}

impl TabItem {
    pub fn new(id: impl Into<ElementId>, aria_label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            aria_label: aria_label.into(),
            debug_selector: None,
            group: None,
            focus: None,
            disabled: false,
            content: Vec::new(),
        }
    }

    /// Attach a debug selector to this tab trigger.
    pub fn debug_selector(mut self, selector: impl Into<SharedString>) -> Self {
        self.debug_selector = Some(selector.into());
        self
    }

    /// Attach a GPUI hover group name to this tab trigger.
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Reuse a caller-owned focus handle instead of allocating an internal one.
    pub fn focus_handle(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Prevent pointer and keyboard selection on this tab.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Append visual content inside the trigger (text, icon, etc.).
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.content.push(child.into_any_element());
        self
    }
}

/// A `role="tablist"` with roving focus and Left/Right/Home/End keyboard
/// navigation across its [`TabItem`]s.
#[derive(IntoElement)]
pub struct Tabs {
    id: SharedString,
    aria_label: SharedString,
    style: TabStyle,
    selected: usize,
    items: Vec<TabItem>,
    on_select: Option<TabSelectHandler>,
    touch_targets: bool,
    column_triggers: bool,
    fill: bool,
    radio: bool,
    refinement: StyleRefinement,
}

impl Tabs {
    pub fn new(
        id: impl Into<SharedString>,
        aria_label: impl Into<SharedString>,
        style: TabStyle,
        selected: usize,
    ) -> Self {
        Self {
            id: id.into(),
            aria_label: aria_label.into(),
            style,
            selected,
            items: Vec::new(),
            on_select: None,
            column_triggers: false,
            touch_targets: false,
            fill: false,
            radio: false,
            refinement: StyleRefinement::default(),
        }
    }

    pub fn touch_targets(mut self) -> Self {
        self.touch_targets = true;
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = TabItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn item(mut self, item: TabItem) -> Self {
        self.items.push(item);
        self
    }

    /// Stack trigger children vertically (e.g., an icon above its label).
    pub fn column_triggers(mut self) -> Self {
        self.column_triggers = true;
        self
    }

    /// Share the list's width equally among the items. Without it each item
    /// is as wide as its words, as in the theme.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// A choice in a form rather than a switch between views: a
    /// `radiogroup` of `radio`s, checked rather than selected. The keys and
    /// the look are the same.
    pub fn radio(mut self) -> Self {
        self.radio = true;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl Styled for Tabs {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.refinement
    }
}

fn next_enabled_index(current: usize, enabled: &[bool], key: &str) -> Option<usize> {
    let count = enabled.len();
    if count == 0 || !enabled.iter().any(|ok| *ok) {
        return None;
    }
    match key {
        "right" | "arrowright" | "ArrowRight" => (1..=count)
            .map(|step| (current + step) % count)
            .find(|&idx| enabled[idx]),
        "left" | "arrowleft" | "ArrowLeft" => (1..=count)
            .map(|step| (current + count - step) % count)
            .find(|&idx| enabled[idx]),
        "home" | "Home" => (0..count).find(|&idx| enabled[idx]),
        "end" | "End" => (0..count).rev().find(|&idx| enabled[idx]),
        _ => None,
    }
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.items.len();
        let state = window.use_keyed_state(
            SharedString::from(format!("{}-tabs-focus", self.id)),
            cx,
            |_, _| Vec::<FocusHandle>::new(),
        );
        let handles: Rc<[FocusHandle]> = state.update(cx, |stored, cx| {
            while stored.len() < count {
                stored.push(cx.focus_handle());
            }
            stored.truncate(count);
            self.items
                .iter()
                .enumerate()
                .map(|(index, item)| item.focus.clone().unwrap_or_else(|| stored[index].clone()))
                .collect::<Vec<_>>()
                .into()
        });
        let enabled: Rc<[bool]> = self.items.iter().map(|item| !item.disabled).collect();
        let active_index = if count == 0 {
            0
        } else if self.selected < count && enabled[self.selected] {
            self.selected
        } else {
            enabled.iter().position(|ok| *ok).unwrap_or(0)
        };
        let on_select = self.on_select;
        let column_triggers = self.column_triggers;
        let fill = self.fill || column_triggers;
        let radio = self.radio;
        let style = self.style;

        let mut list = tab_list(self.id, self.aria_label, style)
            .when(radio, |list| list.role(Role::RadioGroup));
        list.style().refine(&self.refinement);

        list.children(self.items.into_iter().enumerate().map(|(index, item)| {
            let selected = index == self.selected;
            let is_tab_stop = index == active_index && !item.disabled;
            let handle = handles[index].clone().tab_index(0).tab_stop(is_tab_stop);
            let mut trigger = tab_trigger(item.id, item.aria_label, selected, style)
                .aria_position_in_set(index + 1)
                .aria_size_of_set(count)
                .tab_stop(is_tab_stop)
                .track_focus(&handle)
                .when_some(item.debug_selector, |el, selector| {
                    el.debug_selector(move || selector.to_string())
                })
                .when_some(item.group, |el, group| el.group(group))
                .when(radio, |el| {
                    el.role(Role::RadioButton).aria_toggled(if selected {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                })
                .when(fill, |el| el.flex_1().min_w_0())
                .when(column_triggers, |el| el.flex_col().gap_1().px_1().py_2())
                .when(item.disabled, |el| el.cursor_not_allowed().opacity(0.5))
                .when(self.touch_targets, |el| {
                    el.min_h(gpui::px(theme::TOUCH_TARGET_PT))
                        .whitespace_normal()
                })
                .children(item.content);

            if !item.disabled {
                if let Some(select) = on_select.clone() {
                    let focus_on_press = handle;
                    let activate = select.clone();
                    trigger = trigger
                        .on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
                            activate(index, window, cx)
                        });
                    trigger = on_press(trigger, move |window, cx| {
                        focus_on_press.focus(window, cx);
                        select(index, window, cx);
                    });
                }
                let nav_handles = handles.clone();
                let nav_enabled = enabled.clone();
                let nav_select = on_select.clone();
                trigger = trigger.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    if let Some(next) =
                        next_enabled_index(index, &nav_enabled, event.keystroke.key.as_str())
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                        nav_handles[next].focus(window, cx);
                        if let Some(select) = &nav_select {
                            select(next, window, cx);
                        }
                    }
                });
            }
            trigger
        }))
    }
}

/// A `role="tablist"` container.
pub fn tab_list(
    id: impl Into<ElementId>,
    aria_label: impl Into<SharedString>,
    style: TabStyle,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .role(Role::TabList)
        .aria_orientation(Orientation::Horizontal)
        .aria_label(aria_label.into())
        .flex();
    match style {
        // The hairline is the list's own bottom border. gpui clips a
        // sideways-scrolling element's children to inside a colored border,
        // so the chosen tab's line sits on the hairline, not over it as on
        // the web.
        TabStyle::Line => base
            .gap(px(LINE_TAB_GAP_PX))
            .overflow_x_scroll()
            .border_b_1()
            .border_color(theme::hairline()),
        TabStyle::Segmented => base
            .gap_1()
            .rounded(px(SEGMENTED_RADIUS_PX))
            .bg(theme::fill())
            .border_1()
            .border_color(theme::ring_card())
            .focus_visible(crate::press::focus_ring)
            .p(px(SEGMENTED_INSET_PX)),
    }
}

/// A `role="tabpanel"` container paired with a tab list.
pub fn tab_panel(id: impl Into<ElementId>, aria_label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::TabPanel)
        .aria_label(aria_label.into())
}

/// A `role="tab"` trigger. Attach activation with `on_press` / `on_press_view`.
pub fn tab_trigger(
    id: impl Into<ElementId>,
    aria_label: impl Into<SharedString>,
    selected: bool,
    style: TabStyle,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .role(Role::Tab)
        .aria_label(aria_label.into())
        .aria_selected(selected)
        .tab_index(0)
        .border_1()
        .border_color(gpui::transparent_black())
        .rounded(px(TRIGGER_RADIUS_PX))
        .font_family(FontFace::Interface)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(TAB_TEXT_SIZE_PX))
        .cursor_pointer()
        .focus_visible(crate::press::focus_ring);
    // Hover changes the text color only: no fill, as in the theme.
    let resting = |el: Stateful<Div>| {
        el.text_color(theme::rambutan_400())
            .hover(|el| el.text_color(theme::rambutan_100()))
    };
    match style {
        TabStyle::Line => base
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .min_h(px(theme::CONTROL_PX))
            .px(px(LINE_TAB_PADDING_X_PX))
            .whitespace_nowrap()
            .map(|el| {
                if selected {
                    // Over the tab's own bottom border, flush with the list's
                    // hairline; the focus ring keeps all four sides.
                    el.text_color(theme::rambutan_100()).child(
                        div()
                            .absolute()
                            .left(px(-1.0))
                            .right(px(-1.0))
                            .bottom(px(-1.0))
                            .h(px(LINE_TAB_MARK_PX))
                            .bg(theme::persimmon_400()),
                    )
                } else {
                    resting(el)
                }
            }),
        TabStyle::Segmented => base
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(SEGMENTED_ITEM_GAP_PX))
            .min_h(px(theme::CONTROL_XS_PX))
            .px(px(SEGMENTED_ITEM_X_PX))
            .line_height(px(SEGMENTED_LINE_PX))
            .whitespace_nowrap()
            .text_center()
            .map(|el| {
                if selected {
                    el.bg(theme::longan_700())
                        .border_color(theme::ring_card())
                        .text_color(theme::rambutan_100())
                } else {
                    resting(el)
                }
            }),
    }
}

#[cfg(test)]
mod tests {
    use super::{tab_list, tab_panel, tab_trigger, TabItem, TabStyle, Tabs};
    use ::core::prelude::v1::test;
    use gpui::{
        actions, div, Context, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
        ParentElement, Render, Styled, TestAppContext, Window,
    };

    actions!(tabs_test, [FocusNext]);

    struct Sample;

    impl Render for Sample {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    tab_list("pills", "Sources", TabStyle::Line)
                        .child(
                            tab_trigger("p1", "First", true, TabStyle::Line)
                                .debug_selector(|| "tab-p1".to_owned())
                                .child("First"),
                        )
                        .child(
                            tab_trigger("p2", "Second", false, TabStyle::Line)
                                .debug_selector(|| "tab-p2".to_owned())
                                .child("Second"),
                        ),
                )
                .child(
                    tab_list("segs", "Modes", TabStyle::Segmented).child(
                        tab_trigger("s1", "One", true, TabStyle::Segmented)
                            .debug_selector(|| "tab-s1".to_owned())
                            .child("One"),
                    ),
                )
        }
    }

    struct KeyboardTabs {
        selected: usize,
        root_focus: FocusHandle,
        after_focus: FocusHandle,
    }

    impl Render for KeyboardTabs {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let view = cx.entity().downgrade();
            let labels = ["First", "Second", "Third"];
            div()
                .size_full()
                .track_focus(&self.root_focus)
                .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
                .child(
                    Tabs::new("kb-tabs", "Choices", TabStyle::Segmented, self.selected)
                        .items(labels.into_iter().enumerate().map(|(i, label)| {
                            TabItem::new(("kb-tab", i), label)
                                .debug_selector(format!("kb-tab-{i}"))
                                .child(label)
                        }))
                        .on_select(move |index, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.selected = index;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    tab_panel("kb-panel", labels[self.selected]).child(
                        div()
                            .id("after-tabs")
                            .track_focus(&self.after_focus)
                            .tab_index(0)
                            .child("Panel control"),
                    ),
                )
        }
    }

    #[gpui::test]
    fn tabs_render_both_styles(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Sample);
        cx.run_until_parked();
        for selector in ["tab-p1", "tab-p2", "tab-s1"] {
            let bounds = cx.debug_bounds(selector).expect(selector);
            assert!(bounds.size.width > gpui::px(0.0), "{selector}");
            assert!(bounds.size.height > gpui::px(0.0), "{selector}");
        }
    }

    #[gpui::test]
    fn tabs_support_roving_focus_and_arrow_navigation(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            cx.bind_keys([KeyBinding::new("tab", FocusNext, None)]);
        });
        let (view, cx) = cx.add_window_view(|_, cx| KeyboardTabs {
            selected: 0,
            root_focus: cx.focus_handle(),
            after_focus: cx.focus_handle().tab_index(0).tab_stop(true),
        });
        cx.update(|window, cx| {
            let root = view.read(cx).root_focus.clone();
            root.focus(window, cx);
        });
        cx.run_until_parked();

        // Tab enters the tablist on the active tab (single tab stop).
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.selected), 0);

        // Right/Left/End/Home move selection and wrap across tabs.
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.selected), 1);

        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.selected), 2);

        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.selected), 0);

        cx.simulate_keystrokes("left");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.selected), 2);

        cx.simulate_keystrokes("home");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.selected), 0);

        // Tab leaves the entire tablist straight to the panel control instead of
        // stopping on every unselected tab.
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(
                view.read(cx).after_focus.is_focused(window),
                "Tab should leave the tablist directly to the panel control"
            );
        });
    }

    struct Inline;

    impl Render for Inline {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div().w(gpui::px(600.0)).flex().items_start().child(
                Tabs::new("inline", "View", TabStyle::Segmented, 0)
                    .radio()
                    .item(
                        TabItem::new("short", "List")
                            .debug_selector("inline-short")
                            .child("List"),
                    )
                    .item(
                        TabItem::new("long", "Board view")
                            .debug_selector("inline-long")
                            .child("Board view"),
                    ),
            )
        }
    }

    #[gpui::test]
    fn segmented_items_take_their_words_width_in_a_32px_track(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Inline);
        cx.run_until_parked();
        let short = cx.debug_bounds("inline-short").expect("short");
        let long = cx.debug_bounds("inline-long").expect("long");
        assert_eq!(short.size.height, gpui::px(crate::theme::CONTROL_XS_PX));
        assert!(long.size.width > short.size.width);
        // 1px ring and 3px inset above and below.
        assert_eq!(short.origin.y, gpui::px(4.0));
        assert!(long.origin.x + long.size.width < gpui::px(300.0));
    }
}
