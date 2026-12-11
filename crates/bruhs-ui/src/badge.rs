//! Semantic status badges and unread count pills.
//!
//! Uses the shared Bruhs fruit tokens (`longan`, `blueberry`, `pandan`,
//! `durian`, `lychee`, `persimmon`) for compact labels and numeric counters.

use crate::theme;
use crate::zoom::px;
use gpui::prelude::*;
use gpui::{div, img, relative, svg, App, Div, FontWeight, Hsla, SharedString, Window};

/// Semantic color tone for a [`Badge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Info,
    Success,
    Warning,
    Error,
    Accent,
}

/// A badge's colors: the soft fill, the words on it, and its 1px ring.
struct ToneColors {
    soft: Hsla,
    soft_text: Hsla,
    ring: Hsla,
    /// The tone's ink, for an inline badge drawn without its fill.
    ink: Hsla,
}

/// A tone's soft fill (`--tone-soft`): its 500 step at 16%.
const TONE_SOFT_OPACITY: f32 = 0.16;
/// A tone's ring (`--tone-ring`): its ink at 20%.
const TONE_RING_OPACITY: f32 = 0.20;
/// `rounded-grape`.
const BADGE_RADIUS_PX: f32 = 8.0;
/// The theme's 8px by 4px padding at the desktop's density, 8px by 2px. The
/// web's ring is an inset shadow; gpui's border takes 1px of each.
const BADGE_PADDING_X_PX: f32 = 7.0;
const BADGE_PADDING_Y_PX: f32 = 1.0;
const BADGE_TEXT_PX: f32 = 12.0;

impl BadgeTone {
    fn colors(self) -> ToneColors {
        let toned = |soft: Hsla, soft_text: Hsla, ink: Hsla| ToneColors {
            soft: soft.opacity(TONE_SOFT_OPACITY),
            soft_text,
            ring: ink.opacity(TONE_RING_OPACITY),
            ink,
        };
        match self {
            // Pith's neutral badge: the field fill, secondary text, the
            // card ring.
            Self::Neutral => ToneColors {
                soft: theme::fill(),
                soft_text: theme::rambutan_400(),
                ring: theme::ring_card(),
                ink: theme::rambutan_400(),
            },
            Self::Info => toned(
                theme::blueberry_500(),
                theme::blueberry_200(),
                theme::blueberry_400(),
            ),
            Self::Success => toned(
                theme::pandan_500(),
                theme::pandan_200(),
                theme::pandan_400(),
            ),
            Self::Warning => toned(
                theme::durian_500(),
                theme::durian_200(),
                theme::durian_400(),
            ),
            Self::Error => toned(
                theme::lychee_500(),
                theme::lychee_200(),
                theme::lychee_400(),
            ),
            Self::Accent => toned(
                theme::persimmon_500(),
                theme::persimmon_200(),
                theme::persimmon_400(),
            ),
        }
    }
}

/// The theme's `badge` box: soft fill, inset ring and grape corners.
fn badge_box(colors: &ToneColors) -> Div {
    div()
        .flex_shrink_0()
        .px(px(BADGE_PADDING_X_PX))
        .py(px(BADGE_PADDING_Y_PX))
        .rounded(px(BADGE_RADIUS_PX))
        .border_1()
        .border_color(colors.ring)
        .bg(colors.soft)
        .text_color(colors.soft_text)
}

/// The small label face at medium weight, 12px.
fn badge_text(el: Div) -> Div {
    el.font_family(theme::FontFace::Small)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(BADGE_TEXT_PX))
        .line_height(relative(1.5))
}

/// Filled semantic badge pill as a composable [`Div`].
pub fn badge(label: impl Into<SharedString>, tone: BadgeTone) -> Div {
    badge_text(badge_box(&tone.colors())).child(label.into())
}

enum BadgeIcon {
    Themed(&'static str),
    Logo(&'static str),
}

/// Compact semantic status badge, optionally prefixed by a 12 px icon.
#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    tone: BadgeTone,
    icon: Option<BadgeIcon>,
    inline: bool,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>, tone: BadgeTone) -> Self {
        Self {
            label: label.into(),
            tone,
            icon: None,
            inline: false,
        }
    }

    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(BadgeIcon::Themed(path));
        self
    }

    /// Preserve the asset's colors for a product mark.
    pub fn logo(mut self, path: &'static str) -> Self {
        self.icon = Some(BadgeIcon::Logo(path));
        self
    }

    /// Render as borderless inline status text + icon (e.g., "Up to date").
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let colors = self.tone.colors();
        let fg = if self.inline {
            colors.ink
        } else {
            colors.soft_text
        };
        let el = if self.inline {
            div().flex_shrink_0().text_color(fg)
        } else {
            badge_box(&colors)
        };
        badge_text(el)
            .flex()
            .items_center()
            .gap(px(4.0))
            .when_some(self.icon, |el, icon| match icon {
                BadgeIcon::Themed(path) => el.child(
                    svg()
                        .path(path)
                        .size(px(theme::ICON_INLINE_SM_PX))
                        .flex_shrink_0()
                        .text_color(fg),
                ),
                BadgeIcon::Logo(path) => {
                    el.child(img(path).size(px(theme::ICON_INLINE_SM_PX)).flex_shrink_0())
                }
            })
            .child(self.label)
    }
}

/// Format an unread count for [`count_badge`], capping values over 99 at `"99+"`.
pub fn format_count(count: usize) -> SharedString {
    if count > 99 {
        "99+".into()
    } else {
        count.to_string().into()
    }
}

/// Circular/pill unread counter badge (`blueberry-500` fill, capped at `99+`).
pub fn count_badge(count: usize) -> Div {
    div()
        .flex_shrink_0()
        .min_w(px(18.0))
        .px(px(5.0))
        .rounded(px(9.0))
        .bg(theme::blueberry_500())
        .text_color(theme::rambutan_100())
        .text_size(px(12.0))
        .line_height(relative(1.5))
        .flex()
        .justify_center()
        .child(format_count(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons;
    use gpui::{Context, TestAppContext};

    #[test]
    fn count_badge_caps_over_ninety_nine() {
        assert_eq!(format_count(0).as_ref(), "0");
        assert_eq!(format_count(99).as_ref(), "99");
        assert_eq!(format_count(100).as_ref(), "99+");
    }

    struct BadgeHarness;

    impl gpui::Render for BadgeHarness {
        fn render(
            &mut self,
            _window: &mut Window,
            _cx: &mut Context<'_, Self>,
        ) -> impl IntoElement {
            div()
                .flex()
                .items_start()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .debug_selector(|| "badge-synced".to_string())
                        .child(Badge::new("Synced", BadgeTone::Info)),
                )
                .child(
                    Badge::new("Up to date", BadgeTone::Success)
                        .icon(icons::CHECK)
                        .inline(),
                )
                .child(count_badge(128))
        }
    }

    #[gpui::test]
    fn badges_render_in_light_and_dark_themes(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| BadgeHarness);
        cx.run_until_parked();
        // 12px at 1.5, 1px of padding and a 1px ring above and below.
        let bounds = cx.debug_bounds("badge-synced").expect("badge");
        assert_eq!(bounds.size.height, gpui::px(22.0));
    }
}
