//! The theme's `spinner`: a ring with its right quarter left out, turning
//! once every 600ms in the color of the words around it. Under reduced
//! motion it turns at half speed rather than stopping, so it still says
//! work is under way.
//!
//! ```ignore
//! Spinner::new().size(px(14.)).color(theme::rambutan_400())
//! ```

use gpui::prelude::*;
use gpui::{
    div, percentage, svg, Animation, AnimationExt, App, Hsla, Pixels, Role, SharedString,
    Transformation, Window,
};

use crate::zoom::px;
use crate::{icons, motion, theme};

/// The theme's `1em` at the desktop's 13px words, rounded to the icon size.
pub const SPINNER_PX: f32 = 16.0;

/// A turning ring that names itself to assistive tech as busy.
#[derive(IntoElement)]
pub struct Spinner {
    size: Pixels,
    color: Hsla,
    label: SharedString,
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl Spinner {
    pub fn new() -> Self {
        Self {
            size: px(SPINNER_PX),
            color: theme::rambutan_400(),
            label: "Loading".into(),
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// The color of the words beside it, which it takes in the theme.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = color;
        self
    }

    /// What is under way, for assistive tech ("Loading" unless told).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .id("spinner")
            .flex_none()
            .size(self.size)
            .role(Role::ProgressIndicator)
            .aria_label(self.label)
            .child(
                svg()
                    .path(icons::SPINNER)
                    .size(self.size)
                    .text_color(self.color)
                    .with_animation(
                        "spinner",
                        Animation::new(motion::spinner_turn(cx)).repeat(),
                        |ring, turn| {
                            ring.with_transformation(Transformation::rotate(percentage(turn)))
                        },
                    ),
            )
    }
}
