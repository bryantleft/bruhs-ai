//! Backdrop blur for modal scrims — the web's `backdrop-blur-sm`.
//!
//! gpui has no backdrop filter (its only blur is `Shadow::blur_radius`), so
//! the blur comes from AppKit: a native child view of the gpui window — the
//! same arrangement the preview panel uses for its `WKWebView` — whose layer
//! carries a `CIGaussianBlur` in `backgroundFilters`. Core Animation's
//! background filters are exactly what CSS calls `backdrop-filter`.
//!
//! `NSVisualEffectView` is the obvious candidate and the wrong one: every
//! material washes the scrim towards grey. Measured against the web's
//! `bg-longan-950/70`, rgb(23, 20, 18), the least tinted material still
//! lands at rgb(33, 34, 31). A bare Gaussian adds no colour of its own.
//!
//! A single click-through view filters the whole window. Its even-odd mask
//! leaves the dialog and its border clear. Separate filter surfaces have
//! visible sampling edges, even when their frames meet exactly.
//!
//! Callers see [`BlurScrimHandle`]: hide it when no blurred dialog is open, then
//! hang `BlurScrimHandle::backdrop` inside each dialog. The backdrop is a
//! `canvas` that reports the dialog's laid-out bounds during prepaint, the
//! only point at which its height — driven by its content — is known.

use gpui::{canvas, Bounds, IntoElement, Pixels, Styled, Window};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Matches the web scrim's `backdrop-blur-sm`, a 4px Gaussian.
#[cfg(target_os = "macos")]
const BACKDROP_BLUR_RADIUS: f64 = 4.0;

/// Every dialog has a 1px border, and gpui lays an absolutely positioned
/// child out inside it, so the hole the backdrop leaves has to be that much
/// wider on each side or the blur eats the border.
const DIALOG_BORDER_PX: f32 = 1.0;

/// A rectangle in gpui's coordinate space (origin top-left).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn from_bounds(bounds: Bounds<Pixels>) -> Self {
        Self::new(
            f32::from(bounds.origin.x),
            f32::from(bounds.origin.y),
            f32::from(bounds.size.width),
            f32::from(bounds.size.height),
        )
    }

    /// The same rectangle, grown by `by` on every side.
    fn inflate(self, by: f32) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.width + by * 2.0,
            self.height + by * 2.0,
        )
    }

    #[cfg(target_os = "macos")]
    fn bottom(self) -> f32 {
        self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct BackdropLayout {
    viewport: Rect,
    opening: Rect,
    radius: f32,
}

/// The blur surface for one window, created the first time a dialog opens.
///
/// Cloning shares the surface, so the handle can be stored once on the view and
/// captured by each frame's probe closure.
#[derive(Clone, Default)]
pub struct BlurScrimHandle {
    state: Rc<RefCell<State>>,
    clear_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    suppressed: Rc<Cell<bool>>,
}

/// A window that cannot blur says so once, not once per frame.
#[derive(Default)]
enum State {
    #[default]
    Unbuilt,
    Ready(Box<platform::BlurScrim>),
    Unavailable,
}

impl BlurScrimHandle {
    /// Blur the window everywhere except `dialog`.
    fn show(&self, window: &mut Window, dialog: Bounds<Pixels>, radius: Pixels) {
        if self.suppressed.get() {
            return;
        }
        *self.clear_bounds.borrow_mut() = Some(dialog);
        let mut state = self.state.borrow_mut();
        if matches!(*state, State::Unbuilt) {
            *state = match platform::BlurScrim::new(window) {
                Ok(scrim) => State::Ready(Box::new(scrim)),
                Err(err) => {
                    tracing::warn!("no backdrop blur: {err}");
                    State::Unavailable
                }
            };
        }
        let State::Ready(scrim) = &mut *state else {
            return;
        };
        let viewport = window.viewport_size();
        let overlay = Rect::new(
            0.0,
            0.0,
            f32::from(viewport.width),
            f32::from(viewport.height),
        );
        let layout = BackdropLayout {
            viewport: overlay,
            opening: Rect::from_bounds(dialog).inflate(DIALOG_BORDER_PX),
            radius: f32::from(radius),
        };
        if let Err(err) = scrim.show(layout) {
            tracing::warn!("no backdrop blur: {err}");
            *state = State::Unavailable;
        }
    }

    /// Suspend native blur while an unblurred overlay covers a blurred dialog.
    pub fn set_suppressed(&self, suppressed: bool) {
        self.suppressed.set(suppressed);
        if suppressed {
            self.hide();
        }
    }

    /// Stop blurring. Cheap to call on every frame that has no dialog.
    pub fn hide(&self) {
        *self.clear_bounds.borrow_mut() = None;
        if let State::Ready(scrim) = &mut *self.state.borrow_mut() {
            scrim.hide();
        }
    }

    /// An element that draws nothing and blurs the window behind everything
    /// except itself. Add it as a child of a dialog and it fills that dialog.
    pub(crate) fn backdrop(&self, radius: Pixels) -> impl IntoElement {
        let handle = self.clone();
        canvas(
            move |bounds, window, _cx| handle.show(window, bounds, radius),
            |_bounds, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Keep a deferred popover crisp when it extends beyond its dialog.
    /// The dialog's backdrop resets the clear bounds on every frame.
    pub fn keep_clear(&self) -> impl IntoElement {
        let handle = self.clone();
        canvas(
            move |bounds, window, _cx| {
                let dialog = *handle.clear_bounds.borrow();
                if let Some(dialog) = dialog {
                    let clear = dialog.union(&bounds);
                    if clear != dialog {
                        handle.show(window, clear, Pixels::ZERO);
                    }
                }
            },
            |_bounds, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The dialog's cleared hole, as last laid out (tests).
    #[cfg(any(test, feature = "test-support"))]
    pub fn clear_bounds(&self) -> Option<Bounds<Pixels>> {
        self.clear_bounds
            .borrow()
            .map(|bounds| bounds.dilate(crate::zoom::px(DIALOG_BORDER_PX)))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{BackdropLayout, Rect, BACKDROP_BLUR_RADIUS};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::NSView;
    use objc2_core_graphics::CGMutablePath;
    use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSSize, NSString};
    use objc2_quartz_core::{kCAFillRuleEvenOdd, CALayer, CAShapeLayer};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    // AppKit pulls in Core Image, but nothing here references a symbol from
    // it, so ask for the framework explicitly and keep `CIFilter` loadable.
    // SAFETY: the block declares no items; it only links the framework.
    #[link(name = "CoreImage", kind = "framework")]
    unsafe extern "C" {}

    define_class!(
        /// A pane the mouse falls straight through, so the scrim underneath
        /// keeps its click-to-dismiss behaviour.
        #[unsafe(super(NSView))]
        #[thread_kind = MainThreadOnly]
        #[name = "BruhsBlurPane"]
        struct BlurPaneView;

        impl BlurPaneView {
            #[unsafe(method(hitTest:))]
            fn hit_test(&self, _point: NSPoint) -> *mut NSView {
                std::ptr::null_mut()
            }
        }
    );

    /// The Core Image filters the backdrop chain uses, each with the one
    /// input it sets. Keys come only from here, so key-value coding can never
    /// be handed a key the filter does not have (which would raise an
    /// Objective-C exception across the FFI boundary).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FilterKind {
        Crop,
        AffineClamp,
        GaussianBlur,
    }

    impl FilterKind {
        fn name(self) -> &'static str {
            match self {
                Self::Crop => "CICrop",
                Self::AffineClamp => "CIAffineClamp",
                Self::GaussianBlur => "CIGaussianBlur",
            }
        }

        /// The documented input this chain configures.
        fn input_key(self) -> &'static str {
            match self {
                Self::Crop => "inputRectangle",
                Self::AffineClamp => "inputTransform",
                Self::GaussianBlur => "inputRadius",
            }
        }
    }

    /// A `CIFilter` of a known kind. Its input can only be set through the
    /// typed constructors below, with the value type that input takes.
    struct CiFilter {
        kind: FilterKind,
        object: Retained<AnyObject>,
    }

    impl CiFilter {
        /// The filter with its default inputs.
        fn new(kind: FilterKind) -> Result<Self, String> {
            let class = AnyClass::get(c"CIFilter").ok_or("Core Image is not loaded")?;
            let name = NSString::from_str(kind.name());
            // SAFETY: `+[CIFilter filterWithName:]` takes an NSString and
            // returns an autoreleased filter, or nil for a name Core Image
            // does not know.
            let object: Option<Retained<AnyObject>> =
                unsafe { msg_send![class, filterWithName: &*name] };
            let object = object.ok_or_else(|| format!("no {} filter", kind.name()))?;
            Ok(Self { kind, object })
        }

        /// `CICrop` cutting its input to `frame`.
        fn crop(frame: NSRect) -> Result<Self, String> {
            let filter = Self::new(FilterKind::Crop)?;
            let vector_class = AnyClass::get(c"CIVector").ok_or("no CIVector")?;
            // SAFETY: `+[CIVector vectorWithX:Y:Z:W:]` takes four CGFloats;
            // for `inputRectangle` they are x, y, width and height.
            let rect: Option<Retained<AnyObject>> = unsafe {
                msg_send![
                    vector_class,
                    vectorWithX: frame.origin.x,
                    Y: frame.origin.y,
                    Z: frame.size.width,
                    W: frame.size.height,
                ]
            };
            filter.set_input(&*rect.ok_or("no crop rectangle")?);
            Ok(filter)
        }

        /// `CIAffineClamp` with an identity transform.
        fn affine_clamp() -> Result<Self, String> {
            let filter = Self::new(FilterKind::AffineClamp)?;
            // The documented default for `inputTransform` is the identity,
            // but what Core Image actually hands back collapses the backdrop
            // to a speck, so set it.
            let transform_class =
                AnyClass::get(c"NSAffineTransform").ok_or("no NSAffineTransform")?;
            // SAFETY: `+[NSAffineTransform transform]` returns a new identity
            // transform, autoreleased.
            let identity: Option<Retained<AnyObject>> =
                unsafe { msg_send![transform_class, transform] };
            filter.set_input(&*identity.ok_or("no identity transform")?);
            Ok(filter)
        }

        /// `CIGaussianBlur` of `radius` points.
        fn gaussian_blur(radius: f64) -> Result<Self, String> {
            let filter = Self::new(FilterKind::GaussianBlur)?;
            filter.set_input(&NSNumber::new_f64(radius));
            Ok(filter)
        }

        /// Private: only the constructors above call it, each with the value
        /// type its kind's input takes.
        fn set_input(&self, value: &AnyObject) {
            let key = NSString::from_str(self.kind.input_key());
            // SAFETY: `-[CIFilter setValue:forKey:]` with `key`, a documented
            // input of this filter kind (see `FilterKind::input_key`), and a
            // value of the type that input takes (see the constructors).
            unsafe { msg_send![&*self.object, setValue: value, forKey: &*key] }
        }
    }

    /// Sample the entire window and clamp at its outer edges before blurring.
    /// The layer mask excludes the dialog when Core Animation composites it.
    fn backdrop_filters(frame: NSRect) -> Result<Retained<NSArray<AnyObject>>, String> {
        let crop = CiFilter::crop(frame)?;
        let clamp = CiFilter::affine_clamp()?;
        let blur = CiFilter::gaussian_blur(BACKDROP_BLUR_RADIUS)?;
        Ok(NSArray::from_retained_slice(&[
            crop.object,
            clamp.object,
            blur.object,
        ]))
    }

    fn appkit_rect(rect: Rect, parent_height: f32) -> NSRect {
        NSRect::new(
            NSPoint::new(f64::from(rect.x), f64::from(parent_height - rect.bottom())),
            NSSize::new(f64::from(rect.width), f64::from(rect.height)),
        )
    }

    // The backdrop already contains the painted card. Fade out the filter
    // before its Gaussian kernel can carry card pixels into the dark scrim.
    const MASK_CLEARANCE: f32 = 2.5 * BACKDROP_BLUR_RADIUS as f32;
    const MASK_FEATHER: f64 = 3.0;

    fn set_mask_path(mask: &CAShapeLayer, layout: BackdropLayout) {
        let height = layout.viewport.height;
        // Extend the fill beyond the viewport so the feather leaves window edges opaque.
        let outer = appkit_rect(layout.viewport.inflate(MASK_CLEARANCE), height);
        let opening = appkit_rect(layout.opening.inflate(MASK_CLEARANCE), height);
        let radius = f64::from(layout.radius + MASK_CLEARANCE);
        let path = CGMutablePath::new();
        // SAFETY: Both subpaths are in the layer's local coordinates.
        unsafe {
            CGMutablePath::add_rect(Some(&path), std::ptr::null(), outer);
            CGMutablePath::add_rounded_rect(Some(&path), std::ptr::null(), opening, radius, radius);
        }
        mask.setPath(Some(&path));
    }

    /// Run `changes` in a Core Animation transaction and push it out.
    ///
    /// gpui draws with Metal and never commits an AppKit layer tree of its
    /// own, so the new frame and filters would otherwise sit unapplied
    /// until something else — the user moving the mouse, say — happened to
    /// drive a display cycle, and a dialog would open unblurred. Actions are
    /// disabled so the backdrop appears with the dialog.
    fn transaction<T>(changes: impl FnOnce() -> T) -> T {
        let class = AnyClass::get(c"CATransaction");
        if let Some(class) = class {
            // SAFETY: `+[CATransaction begin]` and `setDisableActions:` (a
            // BOOL) open Core Animation's implicit transaction; the blur is
            // only ever built and driven on the main thread.
            unsafe {
                let _: () = msg_send![class, begin];
                let _: () = msg_send![class, setDisableActions: true];
            }
        }
        let result = changes();
        if let Some(class) = class {
            // SAFETY: `+[CATransaction commit]` closes the transaction opened
            // above and `+flush` pushes it to the render server; main thread.
            unsafe {
                let _: () = msg_send![class, commit];
                let _: () = msg_send![class, flush];
            }
        }
        result
    }

    /// A click-through blur surface parented to the GPUI window's content view.
    pub(super) struct BlurScrim {
        view: Retained<BlurPaneView>,
        layer: Retained<CALayer>,
        mask: Retained<CAShapeLayer>,
        placed: Option<BackdropLayout>,
    }

    impl BlurScrim {
        pub(super) fn new(window: &gpui::Window) -> Result<Self, String> {
            let mtm =
                MainThreadMarker::new().ok_or("blur scrim must be built on the main thread")?;
            // `gpui::Window` has its own inherent `window_handle()`, so the
            // raw-window-handle trait method needs naming explicitly.
            let handle = HasWindowHandle::window_handle(window)
                .map_err(|e| format!("window handle: {e}"))?;
            let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
                return Err("not an AppKit window".to_string());
            };
            // SAFETY: gpui hands out a live NSView pointer for the window it
            // owns; `retain` takes our own reference to it.
            let parent: Retained<NSView> =
                unsafe { Retained::retain(appkit.ns_view.as_ptr().cast()) }
                    .ok_or("null NSView from gpui")?;
            // SAFETY: BlurPaneView is an NSView subclass without extra ivars.
            // The marker restricts its allocation and initialization to the main thread.
            let view: Retained<BlurPaneView> = unsafe { msg_send![BlurPaneView::alloc(mtm), init] };
            view.setWantsLayer(true);
            let layer = view.layer().ok_or("layer-backed view without a layer")?;
            layer.setMasksToBounds(true);
            let mask = CAShapeLayer::new();
            let feather = CiFilter::gaussian_blur(MASK_FEATHER)?;
            let filters = NSArray::from_retained_slice(&[feather.object]);
            // SAFETY: The mask is an unparented layer and the filter is a CIFilter.
            unsafe {
                mask.setFillRule(kCAFillRuleEvenOdd);
                mask.setFilters(Some(&filters));
                layer.setMask(Some(&mask));
            }
            view.setHidden(true);
            parent.addSubview(&view);
            Ok(Self {
                view,
                layer,
                mask,
                placed: None,
            })
        }

        pub(super) fn show(&mut self, layout: BackdropLayout) -> Result<(), String> {
            if self.placed == Some(layout) {
                return Ok(());
            }
            transaction(|| -> Result<(), String> {
                if self
                    .placed
                    .is_none_or(|old| old.viewport != layout.viewport)
                {
                    let frame = appkit_rect(layout.viewport, layout.viewport.height);
                    self.view.setFrame(frame);
                    self.mask.setFrame(frame);
                    let filters = backdrop_filters(frame)?;
                    // SAFETY: CALayer.backgroundFilters accepts an array of CIFilters.
                    unsafe { msg_send![&*self.layer, setBackgroundFilters: &*filters] }
                }
                set_mask_path(&self.mask, layout);
                self.layer.setHidden(false);
                self.view.setHidden(false);
                self.placed = Some(layout);
                Ok(())
            })
        }

        pub(super) fn hide(&mut self) {
            if self.placed.take().is_some() {
                transaction(|| {
                    self.view.setHidden(true);
                    self.layer.setHidden(true);
                    // SAFETY: Clearing the optional filter array removes the effect from
                    // the Metal content even before AppKit processes the hidden view.
                    unsafe {
                        let _: () = msg_send![&*self.layer, setBackgroundFilters: Option::<&NSArray<AnyObject>>::None];
                    }
                });
            }
        }
    }

    impl Drop for BlurScrim {
        fn drop(&mut self) {
            self.view.removeFromSuperview();
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{
            backdrop_filters, set_mask_path, BackdropLayout, CAShapeLayer, FilterKind, Rect,
        };
        use objc2_core_graphics::CGPath;
        use objc2_foundation::{NSPoint, NSRect, NSSize};

        #[test]
        fn blur_is_continuous_beside_the_dialog_and_excludes_its_border() {
            let layout = BackdropLayout {
                viewport: Rect::new(0.0, 0.0, 1000.0, 800.0),
                opening: Rect::new(300.0, 100.0, 400.0, 200.0),
                radius: 14.0,
            };
            let mask = CAShapeLayer::new();
            set_mask_path(&mask, layout);
            let path = mask.path().expect("dialog mask path");
            let blurred = |x, y| {
                // SAFETY: Use the same even-odd rule and untransformed path as the shape layer.
                unsafe {
                    CGPath::contains_point(
                        Some(&path),
                        std::ptr::null(),
                        NSPoint::new(x, 800.0 - y),
                        true,
                    )
                }
            };
            for y in [99.0, 100.0, 101.0, 299.0, 300.0, 301.0] {
                assert!(blurred(50.0, y) && blurred(950.0, y));
                assert!(!blurred(500.0, y));
            }
            assert!(blurred(500.0, 80.0) && blurred(500.0, 320.0));
        }

        #[test]
        fn each_filter_sets_only_its_documented_input() {
            assert_eq!(FilterKind::Crop.input_key(), "inputRectangle");
            assert_eq!(FilterKind::AffineClamp.input_key(), "inputTransform");
            assert_eq!(FilterKind::GaussianBlur.input_key(), "inputRadius");
        }

        #[test]
        fn the_backdrop_chain_builds_with_core_image() {
            let frame = NSRect::new(NSPoint::new(10.0, 20.0), NSSize::new(300.0, 200.0));
            let filters = backdrop_filters(frame).expect("Core Image filters");
            assert_eq!(filters.count(), 3);
        }
    }
}

/// Elsewhere the dialogs simply have no backdrop blur.
#[cfg(not(target_os = "macos"))]
mod platform {
    use super::BackdropLayout;

    pub(super) struct BlurScrim;

    impl BlurScrim {
        pub(super) fn new(_window: &gpui::Window) -> Result<Self, String> {
            Err("backdrop blur is implemented for macOS only".to_string())
        }

        pub(super) fn show(&mut self, _layout: BackdropLayout) -> Result<(), String> {
            Ok(())
        }

        pub(super) fn hide(&mut self) {}
    }
}
