//! App-owned motion follows the OS preference without polling or reading any
//! desktop content. Unknown/unsupported preferences use static feedback.
//!
//! Enter motion follows the Bruhs theme's named pairs (`animate-pop-in`,
//! `animate-rise-in`): something that opens over the page fades in, and a
//! toast rises in from 8px below. Menus, popovers and tooltips stay immediate,
//! as the theme keeps them ("a menu stays immediate, as the guide asks of
//! frequent actions"). Under reduced motion nothing enters: the new state
//! lands at once, as the theme's `prefers-reduced-motion` rule has it.
use gpui::{
    accesskit, A11ySubtreeBuilder, AnyElement, App, Bounds, Element, ElementId, Global,
    GlobalElementId, InspectorElementId, InteractiveElement, Interactivity, IntoElement, LayoutId,
    ParentElement, Pixels, StatefulInteractiveElement, StyleRefinement, Styled, Window,
};
use std::time::{Duration, Instant};

/// One turn of a loading spinner: theme `.spinner`, 600ms, linear.
pub const SPINNER_TURN: Duration = Duration::from_millis(600);
/// A spinner's turn under reduced motion: theme `.spinner` at 1.2s. It slows
/// instead of stopping, so the loader still says work is under way.
pub const SPINNER_TURN_REDUCED: Duration = Duration::from_millis(1200);

/// A dialog's or the palette's entrance (theme `animate-pop-in`). The theme
/// runs it over `duration-standard` (250ms); the app's motion standard caps
/// control transitions at 200ms, and the front-loaded entrance curve makes the
/// two look alike. gpui cannot scale a subtree, so the pop is the fade alone.
pub const DIALOG_ENTER: Duration = Duration::from_millis(200);
/// A notice's entrance (theme `.toast`: `bruhs-in` rising from below), held to
/// the same 200ms cap as [`DIALOG_ENTER`].
pub const NOTICE_ENTER: Duration = Duration::from_millis(200);
/// How far a rise travels: theme `--motion-distance`, 0.5rem.
pub const ENTER_DISTANCE_PX: f32 = 8.0;

/// Theme `--ease-entrance`, `cubic-bezier(0, 0, 0, 1)`: almost all of the
/// change lands early, then it settles.
///
/// With both control points' x at 0 the curve's x is `s³` and its y is
/// `3s² - 2s³`, so the bezier parameter for time `t` is `∛t` exactly.
pub fn ease_entrance(t: f32) -> f32 {
    let s = t.clamp(0.0, 1.0).cbrt();
    s * s * (3.0 - 2.0 * s)
}

/// Theme `--duration-fast`, 150ms: a control's own change, such as a
/// disclosure's caret turning.
pub const DURATION_FAST: Duration = Duration::from_millis(150);

/// Theme `--ease-standard`, `cubic-bezier(0.2, 0, 0, 1)`: a quick start that
/// settles, for a control changing state.
///
/// The curve's x is `0.6s(1-s)² + s³`, which rises with `s`, so the bezier
/// parameter for time `t` is found by halving; its y is `3s² - 2s³`.
pub fn ease_standard(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let x = |s: f32| 0.6 * s * (1.0 - s) * (1.0 - s) + s * s * s;
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if x(mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let s = (lo + hi) / 2.0;
    s * s * (3.0 - 2.0 * s)
}

/// Linear progress through an entrance, 0 at its start and 1 once it is over.
pub(crate) fn enter_progress(elapsed: Duration, duration: Duration) -> f32 {
    if duration.is_zero() {
        return 1.0;
    }
    (elapsed.as_secs_f32() / duration.as_secs_f32()).min(1.0)
}

/// When an [`Enter`] element first drew. gpui drops it on the first frame the
/// element is not drawn, so a surface that closes and opens again enters again.
struct EnterStart(Instant);

/// An element that enters: it fades in, and rises when [`Enter::rise`] says
/// so, the first time it draws under its id. It is the element it wraps in
/// every other way (style, children, handlers, role), so a builder can return
/// one where it returned that element. The motion moves paint only: hitboxes,
/// focus and keys are live from the first frame, and nothing waits for it.
/// The wrapped element needs an id; without one it simply appears.
pub struct Enter<E> {
    inner: E,
    duration: Duration,
    rise_px: f32,
}

/// Fades `element` in over `duration` on the theme's entrance curve.
pub fn enter<E>(element: E, duration: Duration) -> Enter<E> {
    Enter {
        inner: element,
        duration,
        rise_px: 0.0,
    }
}

impl<E> Enter<E> {
    /// Also rises `css_px` into place from below (theme `animate-rise-in`).
    /// It offsets the element's `top`, so it moves without reflowing its
    /// siblings; an element that sets its own `top` keeps it.
    pub fn rise(mut self, css_px: f32) -> Self {
        self.rise_px = css_px;
        self
    }
}

impl<E: Styled> Enter<E> {
    fn apply(&mut self, eased: f32) {
        let style = self.inner.style();
        style.opacity = Some(style.opacity.unwrap_or(1.0) * eased);
        if self.rise_px != 0.0 && style.inset.top.is_none() {
            let offset = crate::zoom::px(self.rise_px * (1.0 - eased));
            style.inset.top = Some(offset.into());
        }
    }
}

impl<E: Styled> Styled for Enter<E> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}

impl<E: ParentElement> ParentElement for Enter<E> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.inner.extend(elements);
    }
}

impl<E: InteractiveElement> InteractiveElement for Enter<E> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.inner.interactivity()
    }
}

impl<E: StatefulInteractiveElement> StatefulInteractiveElement for Enter<E> {}

impl<E: Element + Styled> IntoElement for Enter<E> {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl<E: Element + Styled> Element for Enter<E> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = E::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        self.inner.id()
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        self.inner.source_location()
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        self.inner.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        self.inner.write_a11y_info(node);
    }

    fn a11y_synthetic_children(
        &mut self,
        prepaint: &mut Self::PrepaintState,
        builder: &mut A11ySubtreeBuilder<'_>,
    ) {
        self.inner.a11y_synthetic_children(prepaint, builder);
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        // The element's own state shares its id; the type keeps them apart.
        if let Some(id) = id.filter(|_| !reduce_motion(cx)) {
            let now = cx.background_executor().now();
            let elapsed = window.with_element_state(id, |start: Option<EnterStart>, _| {
                let start = start.map_or(now, |start| start.0);
                (now.saturating_duration_since(start), EnterStart(start))
            });
            let progress = enter_progress(elapsed, self.duration);
            if progress < 1.0 {
                window.request_animation_frame();
                self.apply(ease_entrance(progress));
            }
        }
        self.inner.request_layout(id, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.inner
            .prepaint(id, inspector_id, bounds, request_layout, window, cx)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.paint(
            id,
            inspector_id,
            bounds,
            request_layout,
            prepaint,
            window,
            cx,
        );
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Preference {
    #[default]
    Reduced,
    Full,
}

impl Global for Preference {}

pub fn reduce_motion(cx: &App) -> bool {
    cx.try_global::<Preference>().copied().unwrap_or_default() == Preference::Reduced
}

/// How long a spinner takes for one turn under the current preference.
pub fn spinner_turn(cx: &App) -> Duration {
    if reduce_motion(cx) {
        SPINNER_TURN_REDUCED
    } else {
        SPINNER_TURN
    }
}

pub fn init(cx: &mut App) {
    if cx.try_global::<Preference>().is_some() {
        return;
    }
    set_reduced_motion(true, cx);
    #[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
    macos::install(cx);
}

pub fn set_reduced_motion(reduced: bool, cx: &mut App) {
    let preference = if reduced {
        Preference::Reduced
    } else {
        Preference::Full
    };
    if cx.try_global::<Preference>() != Some(&preference) {
        cx.set_global(preference);
        // A preference change must also replace an already-running animation.
        cx.refresh_windows();
    }
}

#[cfg(any(test, all(target_os = "macos", not(feature = "test-support"))))]
fn listen(
    cx: &mut App,
    changes: async_channel::Receiver<()>,
    probe: impl Fn() -> bool + 'static,
) -> gpui::Task<()> {
    cx.spawn(async move |cx| {
        while changes.recv().await.is_ok() {
            cx.update(|cx| set_reduced_motion(probe(), cx));
        }
    })
}

#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
mod macos {
    use super::*;
    use block2::RcBlock;
    use objc2::{rc::Retained, runtime::ProtocolObject, MainThreadMarker};
    use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol};
    use std::ptr::NonNull;

    struct Monitor {
        center: Retained<NSNotificationCenter>,
        token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
        _task: gpui::Task<()>,
    }

    impl Global for Monitor {}

    impl Drop for Monitor {
        fn drop(&mut self) {
            // SAFETY: This token came from this exact notification center.
            unsafe { self.center.removeObserver((*self.token).as_ref()) };
        }
    }

    pub(super) fn install(cx: &mut App) {
        if cx.try_global::<Monitor>().is_some() || MainThreadMarker::new().is_none() {
            return;
        }
        let workspace = NSWorkspace::sharedWorkspace();
        let center = workspace.notificationCenter();
        // Notifications are invalidations, not queued preference values. A burst
        // needs only one pending read of the current setting on the UI thread.
        let (sender, receiver) = async_channel::bounded(1);
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            let _ = sender.try_send(());
        });
        // SAFETY: no object/queue filter; the sendable callback only touches a
        // bounded thread-safe channel and never retains notification contents.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
                None,
                &block,
            )
        };
        // Subscribe before the initial read so a concurrent change is not lost.
        set_reduced_motion(workspace.accessibilityDisplayShouldReduceMotion(), cx);
        let task = listen(cx, receiver, || {
            NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
        });
        cx.set_global(Monitor {
            center,
            token,
            _task: task,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    #[gpui::test]
    fn missing_preference_uses_static_feedback(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| assert!(reduce_motion(cx)));
    }

    #[test]
    fn entrance_curve_is_front_loaded_and_ends_at_rest() {
        assert_eq!(ease_entrance(0.0), 0.0);
        assert_eq!(ease_entrance(1.0), 1.0);
        assert_eq!(ease_entrance(2.0), 1.0, "past the end it stays at rest");
        // cubic-bezier(0, 0, 0, 1): most of the change is in the first tenth.
        assert!(ease_entrance(0.1) > 0.4);
        assert!(ease_entrance(0.5) > 0.85);
        assert_eq!(enter_progress(Duration::ZERO, Duration::ZERO), 1.0);
        assert_eq!(
            enter_progress(Duration::from_millis(300), DIALOG_ENTER),
            1.0
        );
    }

    struct Entering {
        opened: bool,
        clicks: usize,
    }

    impl gpui::Render for Entering {
        fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<'_, Self>) -> impl IntoElement {
            use gpui::prelude::*;
            gpui::div()
                .size_full()
                .flex()
                .flex_col()
                .child(gpui::div().h(gpui::px(40.0)))
                .when(self.opened, |el| {
                    el.child(
                        enter(gpui::div().id("entering"), NOTICE_ENTER)
                            .rise(ENTER_DISTANCE_PX)
                            .debug_selector(|| "entering".to_owned())
                            .h(gpui::px(30.0))
                            .on_click(cx.listener(|this, _, _, _| this.clicks += 1)),
                    )
                })
        }
    }

    fn open_entering(
        cx: &mut gpui::TestAppContext,
        reduced: bool,
    ) -> (gpui::Entity<Entering>, &mut gpui::VisualTestContext) {
        cx.update(|cx| set_reduced_motion(reduced, cx));
        let (view, cx) = cx.add_window_view(|_, _| Entering {
            opened: true,
            clicks: 0,
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn top(cx: &mut gpui::VisualTestContext) -> f32 {
        f32::from(cx.debug_bounds("entering").expect("entering").origin.y)
    }

    /// Delivers the next frame, says how many frames were asked for, and redraws.
    fn next_frame(cx: &mut gpui::VisualTestContext) -> usize {
        let requested = cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        requested
    }

    #[gpui::test]
    fn enter_rises_into_place_without_holding_clicks(cx: &mut gpui::TestAppContext) {
        let (view, cx) = open_entering(cx, false);
        // Frame 1: below its place, and already taking clicks.
        let first = top(cx);
        assert_eq!(first, 40.0 + ENTER_DISTANCE_PX);
        let bounds = cx.debug_bounds("entering").expect("entering");
        cx.simulate_click(bounds.center(), gpui::Modifiers::default());
        assert_eq!(view.read_with(cx, |v, _| v.clicks), 1);

        cx.executor().advance_clock(NOTICE_ENTER / 4);
        assert!(next_frame(cx) > 0, "a running entrance asks for frames");
        let partway = top(cx);
        assert!(partway > 40.0 && partway < first, "{partway}");

        cx.executor().advance_clock(NOTICE_ENTER);
        next_frame(cx);
        assert_eq!(top(cx), 40.0);
        assert_eq!(next_frame(cx), 0, "a finished entrance stops asking");

        // Closing drops its start, so opening again enters again.
        view.update(cx, |v, cx| {
            v.opened = false;
            cx.notify();
        });
        cx.run_until_parked();
        view.update(cx, |v, cx| {
            v.opened = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(top(cx), 40.0 + ENTER_DISTANCE_PX);
    }

    #[gpui::test]
    fn reduced_motion_lands_at_once(cx: &mut gpui::TestAppContext) {
        let (_, cx) = open_entering(cx, true);
        assert_eq!(top(cx), 40.0);
        assert_eq!(next_frame(cx), 0, "nothing animates, so no frames");
    }

    #[gpui::test]
    fn preference_changes_are_coalesced_and_read_on_the_ui_thread(cx: &mut gpui::TestAppContext) {
        let setting = Rc::new(Cell::new(false));
        let probe_setting = setting.clone();
        let (sender, receiver) = async_channel::bounded(1);
        let task = cx.update(|cx| {
            init(cx); // Test builds never install the macOS observer or getter.
            listen(cx, receiver, move || probe_setting.get())
        });
        sender.try_send(()).unwrap();
        cx.run_until_parked();
        cx.update(|cx| assert!(!reduce_motion(cx)));
        sender.try_send(()).unwrap();
        assert!(sender.try_send(()).is_err());
        setting.set(true);
        cx.run_until_parked();
        cx.update(|cx| assert!(reduce_motion(cx)));
        setting.set(false);
        sender.try_send(()).unwrap();
        cx.run_until_parked();
        cx.update(|cx| assert!(!reduce_motion(cx)));
        drop(task);
        cx.run_until_parked();
        assert!(
            sender.is_closed(),
            "dropping the monitor must release its receiver"
        );
    }

    #[test]
    fn ease_standard_starts_quick_and_settles() {
        use super::ease_standard;
        assert_eq!(ease_standard(0.0), 0.0);
        assert!((ease_standard(1.0) - 1.0).abs() < 1e-4);
        // cubic-bezier(0.2, 0, 0, 1) is past 0.8 by the halfway mark.
        assert!(ease_standard(0.5) > 0.8, "{}", ease_standard(0.5));
        let mut last = 0.0;
        for i in 1..=20_u8 {
            let y = ease_standard(f32::from(i) / 20.0);
            assert!(y >= last);
            last = y;
        }
    }
}
