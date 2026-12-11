//! How a [`super::TextView`] draws its blocks. The defaults are the web's
//! chat prose (`.prose-msg`).

use std::sync::Arc;

use gpui::{rems, Hsla, Pixels, Rems, StyleRefinement, Styled as _};

use crate::theme;
use crate::zoom::px;

/// The text view's look. Body text takes the surrounding text style (font,
/// size, color); everything else comes from here.
#[derive(Clone)]
pub struct TextViewStyle {
    /// The gap between blocks (web: `.prose-msg > * + *`).
    pub paragraph_gap: Rems,
    /// The body line height, as a multiple of the font size.
    pub line_height: f32,
    heading_font_size: Arc<dyn Fn(u8, Pixels) -> Pixels + Send + Sync>,
    /// Refines the code block's box and its text (family, size, color).
    pub code_block: StyleRefinement,
    pub code_font_family: gpui::SharedString,
    /// The heading face (theme `.prose h1`–`h4`: Xenon, medium).
    pub heading_font_family: gpui::SharedString,
    pub heading_color: Hsla,
    pub strong_color: Hsla,
    pub muted_color: Hsla,
    pub link_color: Hsla,
    pub inline_code_color: Hsla,
    pub inline_code_background: Hsla,
    pub quote_color: Hsla,
    /// The quote's left bar (theme `.prose blockquote`: `accent-fill`).
    pub quote_bar_color: Hsla,
    pub border_color: Hsla,
    pub table_text_color: Hsla,
    pub table_head_color: Hsla,
    pub selection_color: Hsla,
}

impl Default for TextViewStyle {
    fn default() -> Self {
        Self {
            paragraph_gap: rems(0.65),
            line_height: 1.55,
            // h1 1.125rem, h2 1rem, the rest 0.875rem.
            heading_font_size: Arc::new(|level, _| match level {
                1 => px(18.0),
                2 => px(16.0),
                _ => px(14.0),
            }),
            // Theme `.prose pre`: the `surface` tone in a 5% ring, lychee
            // corners, 0.75rem text. Desktop keeps its compact 10px 12px
            // padding and the 1.55 line.
            code_block: StyleRefinement::default()
                .bg(theme::longan_900())
                .border_1()
                .border_color(theme::ring_panel())
                .rounded(px(14.0))
                .px(px(12.0))
                .py(px(10.0))
                .text_size(px(12.0))
                .line_height(gpui::relative(1.55))
                .font_family(theme::FontFace::Code)
                .text_color(theme::rambutan_300()),
            code_font_family: theme::FontFace::Code.into(),
            heading_font_family: theme::FontFace::Heading.into(),
            heading_color: theme::rambutan_100(),
            // Theme `.prose strong`: the text color at 600.
            strong_color: theme::rambutan_100(),
            muted_color: theme::rambutan_500(),
            // `role-accent`, the theme's `.link`.
            link_color: theme::persimmon_400(),
            // Theme `.prose :not(pre) > code`: a `fill` chip in the text
            // color. A text run cannot round its background, so the chip
            // keeps square corners.
            inline_code_color: theme::rambutan_100(),
            inline_code_background: theme::fill(),
            quote_color: theme::rambutan_400(),
            quote_bar_color: theme::persimmon_500(),
            border_color: theme::longan_800(),
            table_text_color: theme::rambutan_300(),
            table_head_color: theme::rambutan_100(),
            selection_color: theme::selection(),
        }
    }
}

impl TextViewStyle {
    pub fn paragraph_gap(mut self, gap: Rems) -> Self {
        self.paragraph_gap = gap;
        self
    }

    /// The font size of each heading level (1-6), given the body size.
    pub fn heading_font_size(
        mut self,
        size: impl Fn(u8, Pixels) -> Pixels + Send + Sync + 'static,
    ) -> Self {
        self.heading_font_size = Arc::new(size);
        self
    }

    pub fn code_block(mut self, style: StyleRefinement) -> Self {
        self.code_block = style;
        self
    }

    pub(super) fn heading_size(&self, level: u8, base: Pixels) -> Pixels {
        (self.heading_font_size)(level, base)
    }
}
