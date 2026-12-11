//! The theme's `text-eyebrow` (base.css "Eyebrow: small uppercase label
//! above a heading or group"): 11px Argon at weight 500, uppercase, in the
//! tertiary text color (`text-fg-tertiary`, as the theme's own pages set it).
//!
//! gpui has no `letter-spacing`, so the theme's `0.08em` tracking is drawn
//! with the small label face ([`theme::FontFace::Small`], the tracked
//! Argon instance 4% wider), the closest the desktop has. Eyebrows stay the
//! one place words are uppercase; everything else is sentence case.
//!
//! ```ignore
//! div().child(eyebrow("Briefing")).child(heading)
//! ```

use gpui::prelude::*;
use gpui::{div, Div, FontWeight, SharedString};

use crate::theme;
use crate::zoom::px;

/// The eyebrow's words (`font-size: 0.6875rem`).
pub const EYEBROW_TEXT_PX: f32 = 11.0;
/// The theme's `line-height: 1.5` at 11px, rounded to a whole pixel.
pub const EYEBROW_LINE_PX: f32 = 16.0;

/// The words as an eyebrow shows them: uppercase (`text-transform`).
pub fn eyebrow_text(text: &str) -> String {
    text.to_uppercase()
}

/// A small uppercase label above a heading or a group.
pub fn eyebrow(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .min_w_0()
        .font_family(theme::FontFace::Small)
        .text_size(px(EYEBROW_TEXT_PX))
        .line_height(px(EYEBROW_LINE_PX))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::rambutan_500())
        .child(eyebrow_text(&text))
}

#[cfg(test)]
mod tests {
    use super::{eyebrow, eyebrow_text, EYEBROW_LINE_PX};
    use gpui::{
        div, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled,
        TestAppContext, Window,
    };

    #[test]
    fn an_eyebrow_is_uppercase() {
        assert_eq!(eyebrow_text("Briefing"), "BRIEFING");
        assert_eq!(eyebrow_text("Up next"), "UP NEXT");
    }

    struct Group;

    impl Render for Group {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div()
                .w(gpui::px(300.0))
                .flex()
                .flex_col()
                .child(eyebrow("Briefing").debug_selector(|| "eyebrow".into()))
                .child(div().debug_selector(|| "under".into()).h(gpui::px(20.0)))
        }
    }

    #[gpui::test]
    fn an_eyebrow_takes_one_whole_pixel_line(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Group);
        cx.run_until_parked();
        let eyebrow = cx.debug_bounds("eyebrow").expect("eyebrow");
        let under = cx.debug_bounds("under").expect("under");
        assert_eq!(eyebrow.size.height, gpui::px(EYEBROW_LINE_PX));
        assert_eq!(under.origin.y, eyebrow.bottom());
    }
}
