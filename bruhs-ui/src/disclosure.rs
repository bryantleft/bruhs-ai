//! The theme's `disclosure` (components.css "Disclosure: a native
//! `<details>`"): a summary row whose caret is drawn before the words and turns
//! a quarter as it opens, and what it holds under the words, past the caret.
//!
//! The caret turns over `duration-fast` on `ease-standard`, and only when the
//! state changes: a disclosure that is drawn open or shut stays still. Under
//! reduced motion it turns at once. The body appears at once; gpui cannot
//! size to `auto`, which is where the theme eases it too.
//!
//! ```ignore
//! Disclosure::new("advanced")
//!     .label("Advanced")
//!     .open(open)
//!     .on_toggle(cx.listener(|this, open: &bool, _, cx| this.set_open(*open, cx)))
//!     .child(advanced_rows)
//! ```
//!
//! A summary that holds more than words (a badge, a count) draws its own row
//! with [`DisclosureCaret`] at its start.

use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::*;
use gpui::{
    div, percentage, svg, AnyElement, App, FontWeight, SharedString, Transformation, Window,
};

use crate::motion;
use crate::press::{focusable_control, on_press, Interactivity};
use crate::zoom::px;
use crate::{icons, theme};

/// The caret: theme `icon-caret-right`, 1rem.
pub const DISCLOSURE_CARET_PX: f32 = 16.0;
/// Between the caret and the words (`gap: --spacing(2)`).
pub const DISCLOSURE_GAP_PX: f32 = 8.0;
/// Above and below the summary's words. The theme's `--spacing(2.5)` around
/// 14px words makes a 41px row; at the desktop's 13px words on a 20px line,
/// 9px and the 1px focus border make a whole 40px.
pub const DISCLOSURE_SUMMARY_Y_PX: f32 = 9.0;
/// The summary's line: whole pixels, so a row never lands between them.
pub const DISCLOSURE_LINE_PX: f32 = 20.0;
/// What it holds starts past the caret: caret and gap (`--spacing(6)`).
pub const DISCLOSURE_BODY_INDENT_PX: f32 = DISCLOSURE_CARET_PX + DISCLOSURE_GAP_PX;
/// Under what it holds (`--spacing(4)`).
pub const DISCLOSURE_BODY_BOTTOM_PX: f32 = 16.0;
/// `rounded-seed`, which the focus ring follows.
const SUMMARY_RADIUS_PX: f32 = 4.0;
const DISABLED_OPACITY: f32 = 0.6;
/// Open, the caret points down: a quarter turn.
const OPEN_TURN: f32 = 0.25;

/// Called with the state a press asks for (the opposite of the current one).
type ToggleHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A disclosure the caller keeps the state of: it draws `open` and reports a
/// press through [`Disclosure::on_toggle`]. Its children show while open.
#[derive(IntoElement)]
pub struct Disclosure {
    id: SharedString,
    label: SharedString,
    open: bool,
    disabled: bool,
    on_toggle: Option<ToggleHandler>,
    children: Vec<AnyElement>,
}

impl Disclosure {
    /// `id` names the summary row and doubles as its debug selector.
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: SharedString::default(),
            open: false,
            disabled: false,
            on_toggle: None,
            children: Vec::new(),
        }
    }

    /// The summary's words, which also name its button.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `handler` gets the new state when a click, Enter or Space toggles it.
    pub fn on_toggle(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Disclosure {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Disclosure {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let open = self.open;
        let state = Interactivity::disabled_if(self.disabled);
        let id = self.id.clone();
        let mut summary = disclosure_summary(self.id.clone(), self.label.clone(), open, state)
            .child(DisclosureCaret::new(format!("{id}-caret"), open))
            .child(self.label);
        if let Some(handler) = self.on_toggle.filter(|_| !self.disabled) {
            summary = on_press(summary, move |window, cx| handler(&!open, window, cx));
        }
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(summary)
            .when(open && !self.children.is_empty(), |el| {
                el.child(disclosure_body().children(self.children))
            })
    }
}

/// The summary row's shell, for a summary that draws more than words:
/// a focusable `role="button"` that reads as expanded or collapsed, with the
/// summary's type and spacing. Put a [`DisclosureCaret`] first; attach the
/// press with [`on_press`] or `on_press_view`.
pub fn disclosure_summary(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    open: bool,
    state: Interactivity,
) -> gpui::Stateful<gpui::Div> {
    let id = id.into();
    focusable_control(
        div().id(id.clone()).debug_selector(move || id.to_string()),
        gpui::Role::Button,
        label,
        state,
    )
    .aria_expanded(open)
    .flex()
    .items_center()
    .gap(px(DISCLOSURE_GAP_PX))
    .py(px(DISCLOSURE_SUMMARY_Y_PX))
    .min_w_0()
    .rounded(px(SUMMARY_RADIUS_PX))
    .font_family(theme::UI_FONT_FAMILY)
    .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
    .line_height(px(DISCLOSURE_LINE_PX))
    .font_weight(FontWeight::MEDIUM)
    .text_color(theme::rambutan_100())
    .when(state == Interactivity::Disabled, |el| {
        el.opacity(DISABLED_OPACITY)
    })
}

/// What a disclosure holds: under the words, past the caret, in the
/// secondary text color. Children that set their own color keep it.
pub fn disclosure_body() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .pl(px(DISCLOSURE_BODY_INDENT_PX))
        .pb(px(DISCLOSURE_BODY_BOTTOM_PX))
        .font_family(theme::CODE_FONT_FAMILY)
        .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
        // `text-secondary` on a card, where most disclosures sit.
        .text_color(theme::rambutan_300())
}

/// The caret before a summary's words: right when shut, down when open. It
/// turns when `open` changes between frames, from wherever it is, so a quick
/// second press reverses it mid-turn.
#[derive(IntoElement)]
pub struct DisclosureCaret {
    key: SharedString,
    open: bool,
}

impl DisclosureCaret {
    /// `key` keeps the caret's turn across frames; it must be unique in the
    /// window, such as the summary's id with `-caret`.
    pub fn new(key: impl Into<SharedString>, open: bool) -> Self {
        Self {
            key: key.into(),
            open,
        }
    }
}

/// Where a caret was last drawn and the turn it is making.
struct Turn {
    open: bool,
    from: f32,
    since: Option<Instant>,
}

impl Turn {
    fn target(open: bool) -> f32 {
        if open {
            OPEN_TURN
        } else {
            0.0
        }
    }

    /// The caret's angle, in turns, at `now`, and whether it is still moving.
    fn angle(&self, now: Instant, reduced: bool) -> (f32, bool) {
        let to = Self::target(self.open);
        let Some(since) = self.since.filter(|_| !reduced) else {
            return (to, false);
        };
        let t = motion::enter_progress(now.saturating_duration_since(since), motion::DURATION_FAST);
        let eased = motion::ease_standard(t);
        (self.from + (to - self.from) * eased, t < 1.0)
    }
}

impl RenderOnce for DisclosureCaret {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = self.open;
        let now = Instant::now();
        let reduced = motion::reduce_motion(cx);
        let turn = window.use_keyed_state(self.key, cx, |_, _| Turn {
            open,
            from: Turn::target(open),
            since: None,
        });
        // Updated without a notify: the caret's own redraw drives the turn.
        let (angle, moving) = turn.update(cx, |turn, _| {
            if turn.open != open {
                let (current, _) = turn.angle(now, reduced);
                turn.from = current;
                turn.open = open;
                turn.since = Some(now);
            }
            turn.angle(now, reduced)
        });
        if moving {
            window.request_animation_frame();
        }
        svg()
            .path(icons::CHEVRON_RIGHT)
            .size(px(DISCLOSURE_CARET_PX))
            .flex_shrink_0()
            // `text-secondary`; a caret is not text, and clears 3:1 on any
            // surface in this tone.
            .text_color(theme::rambutan_400())
            .with_transformation(Transformation::rotate(percentage(angle)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Disclosure, Turn, DISCLOSURE_BODY_INDENT_PX, OPEN_TURN};
    use ::core::prelude::v1::test;
    use gpui::{
        div, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled,
        TestAppContext, Window,
    };
    use std::time::{Duration, Instant};

    struct Two;

    impl Render for Two {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    Disclosure::new("shut").label("Shut").child(
                        div()
                            .id("shut-body")
                            .debug_selector(|| "shut-body".into())
                            .child("hidden"),
                    ),
                )
                .child(
                    Disclosure::new("open").label("Open").open(true).child(
                        div()
                            .id("open-body")
                            .debug_selector(|| "open-body".into())
                            .child("shown"),
                    ),
                )
        }
    }

    #[gpui::test]
    fn the_body_shows_only_while_open_and_starts_past_the_caret(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Two);
        cx.run_until_parked();
        assert!(cx.debug_bounds("shut-body").is_none());
        let summary = cx.debug_bounds("open").expect("summary");
        let body = cx.debug_bounds("open-body").expect("body");
        assert_eq!(
            body.origin.x - summary.origin.x,
            gpui::px(DISCLOSURE_BODY_INDENT_PX)
        );
        assert!(body.origin.y >= summary.origin.y + summary.size.height);
        assert_eq!(summary.size.height, gpui::px(40.0));
    }

    #[test]
    fn a_turn_eases_to_its_target_and_reverses_from_where_it_is() {
        let start = Instant::now();
        let mut turn = Turn {
            open: true,
            from: 0.0,
            since: Some(start),
        };
        let (begin, moving) = turn.angle(start, false);
        assert_eq!(begin, 0.0);
        assert!(moving);
        let (mid, _) = turn.angle(start + Duration::from_millis(50), false);
        assert!(mid > 0.0 && mid < OPEN_TURN, "{mid}");
        let (end, moving) = turn.angle(start + Duration::from_millis(200), false);
        assert_eq!(end, OPEN_TURN);
        assert!(!moving);

        // Shut again mid-turn: it goes back from `mid`, not from fully open.
        let reversed = start + Duration::from_millis(50);
        turn.from = mid;
        turn.open = false;
        turn.since = Some(reversed);
        let (back, _) = turn.angle(reversed, false);
        assert!((back - mid).abs() < 1e-6, "{back}");
    }

    #[test]
    fn under_reduced_motion_the_caret_lands_at_once() {
        let start = Instant::now();
        let turn = Turn {
            open: true,
            from: 0.0,
            since: Some(start),
        };
        assert_eq!(turn.angle(start, true), (OPEN_TURN, false));
    }
}
