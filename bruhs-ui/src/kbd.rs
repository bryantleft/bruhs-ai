//! Keyboard shortcuts as keycaps: [`kbd`] draws one cap, [`shortcut`] a
//! whole chord with one cap per key (`⌘` `⇧` `O`), as Settings → Keybindings
//! shows them. [`keycaps`] splits a shortcut's text into those keys.

use crate::theme::{self, FontFace};
use crate::zoom::px;
use gpui::prelude::*;
use gpui::{div, Div, FontWeight, SharedString};

const KBD_RADIUS_PX: f32 = 4.0;
const KBD_MIN_WIDTH_PX: f32 = 18.0;
const KBD_HEIGHT_PX: f32 = 18.0;
const KBD_TEXT_SIZE_PX: f32 = 11.0;

const KBD_PADDING_X_PX: f32 = 6.0;

/// A keycap pill for inline shortcut hints: the theme's `kbd`, a card tone
/// with the card ring and the interface face at medium weight.
pub fn kbd(label: impl Into<SharedString>) -> Div {
    div()
        .min_w(px(KBD_MIN_WIDTH_PX))
        .h(px(KBD_HEIGHT_PX))
        .px(px(KBD_PADDING_X_PX))
        .rounded(px(KBD_RADIUS_PX))
        .bg(theme::longan_800())
        .border_1()
        .border_color(theme::ring_card())
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .font_family(FontFace::Interface)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(KBD_TEXT_SIZE_PX))
        .text_color(theme::rambutan_100())
        .child(label.into())
}

/// The modifier glyphs a macOS shortcut starts with, in display order.
pub const MODIFIERS: [char; 4] = ['⌃', '⌥', '⇧', '⌘'];
/// Room between the caps of one shortcut.
const SHORTCUT_GAP_PX: f32 = 4.0;
/// Between a hint's caps and its words.
const HINT_GAP_PX: f32 = 6.0;
/// Settings → Keybindings' larger cap.
const LARGE_HEIGHT_PX: f32 = 24.0;
const LARGE_TEXT_SIZE_PX: f32 = 14.0;

/// One key's name on its cap, as Settings → Keybindings names it: `Enter`,
/// `Esc`, `Space`, `Tab`, a capital letter, or the text as given.
fn key_name(key: &str) -> SharedString {
    match key.to_ascii_lowercase().as_str() {
        "↵" | "⏎" | "enter" | "return" => "Enter".into(),
        "esc" | "escape" | "⎋" => "Esc".into(),
        "space" | "␣" => "Space".into(),
        "tab" | "⇥" => "Tab".into(),
        "cmd" | "command" | "super" | "meta" => "⌘".into(),
        "ctrl" | "control" => "⌃".into(),
        "alt" | "option" | "opt" => "⌥".into(),
        "shift" => "⇧".into(),
        _ => {
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(only), None) => only.to_uppercase().collect::<String>().into(),
                _ => SharedString::from(key.to_owned()),
            }
        }
    }
}

/// The keys of a shortcut's text, one per cap: `⌘⇧O` → `⌘ ⇧ O`, `⌘↵` →
/// `⌘ Enter`, `ctrl-shift-k` or `Ctrl+Shift+K` → `⌃ ⇧ K`, `↑↓` → `↑ ↓`.
/// `None` for text with no key in it.
pub fn keycaps(shortcut: &str) -> Option<Vec<SharedString>> {
    let shortcut = shortcut.trim();
    if shortcut.is_empty() {
        return None;
    }
    // `Ctrl+Shift+K` or gpui's `ctrl-shift-k`; a lone `+` or `-` is a key.
    for separator in ['+', '-'] {
        if shortcut.len() > 1 && shortcut.contains(separator) && !shortcut.ends_with(separator) {
            let caps: Vec<_> = shortcut
                .split(separator)
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .map(key_name)
                .collect();
            return (!caps.is_empty()).then_some(caps);
        }
    }
    let mut caps: Vec<SharedString> = Vec::new();
    let mut rest = shortcut;
    while let Some(first) = rest.chars().next().filter(|c| MODIFIERS.contains(c)) {
        caps.push(first.to_string().into());
        rest = rest[first.len_utf8()..].trim_start();
    }
    if rest.chars().count() > 1 && rest.chars().all(|c| "↑↓←→".contains(c)) {
        caps.extend(rest.chars().map(|c| SharedString::from(c.to_string())));
    } else if !rest.is_empty() {
        caps.push(key_name(rest));
    }
    (!caps.is_empty()).then_some(caps)
}

/// Whether `text` reads as a shortcut to draw as caps: it starts with a
/// modifier glyph, names a modifier chord (`Ctrl+K`, `cmd-shift-k`), is one
/// named key (Enter, Esc, Space, Tab), arrows, or a single key (`T`, `/`).
pub fn is_shortcut(text: &str) -> bool {
    const MODIFIER_NAMES: [&str; 11] = [
        "ctrl", "control", "alt", "option", "opt", "shift", "cmd", "command", "super", "meta", "fn",
    ];
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    let mut chars = text.chars();
    let single = matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_whitespace());
    let chord = ['+', '-'].into_iter().any(|separator| {
        let mut keys: Vec<&str> = lower.split(separator).map(str::trim).collect();
        let last = keys.pop();
        !keys.is_empty()
            && last.is_some_and(|key| !key.is_empty() && !key.contains(' '))
            && keys.iter().all(|key| MODIFIER_NAMES.contains(key))
    });
    text.starts_with(MODIFIERS)
        || single
        || chord
        || matches!(
            lower.as_str(),
            "↵" | "⏎" | "esc" | "escape" | "enter" | "return" | "space" | "tab"
        )
        || (!text.is_empty() && text.chars().all(|c| "↑↓←→".contains(c)))
}

/// A shortcut as a row of caps, one per key, in the Keybindings tab's look
/// at the inline cap size. Text with no key draws as itself.
pub fn shortcut(text: &str) -> Div {
    let row = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(SHORTCUT_GAP_PX));
    match keycaps(text) {
        Some(caps) => row.children(
            caps.into_iter()
                .map(|cap| kbd(cap).text_color(theme::rambutan_200())),
        ),
        None => row.child(SharedString::from(text.to_owned())),
    }
}

/// A hint that starts with its shortcut, `⌘↵ log reply`: the shortcut's
/// caps, then the rest as text. Text with no leading shortcut draws as is.
pub fn shortcut_hint(text: &str) -> Div {
    let row = div().flex().items_center().gap(px(HINT_GAP_PX));
    match text.trim().split_once(char::is_whitespace) {
        Some((keys, rest)) if keys.starts_with(MODIFIERS) || is_named_key(keys) => {
            row.child(shortcut(keys)).child(
                div()
                    .min_w_0()
                    .child(SharedString::from(rest.trim().to_owned())),
            )
        }
        _ if is_shortcut(text) && !text.trim().contains(' ') => row.child(shortcut(text)),
        _ => row.child(SharedString::from(text.to_owned())),
    }
}

/// A key a hint can lead with on its own: Enter, Esc or arrows.
fn is_named_key(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "↵" | "⏎" | "esc" | "enter"
    ) || (!key.is_empty() && key.chars().all(|c| "↑↓←→".contains(c)))
}

/// [`shortcut`] at Settings → Keybindings' size.
pub fn shortcut_large(text: &str) -> Div {
    let row = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(SHORTCUT_GAP_PX));
    match keycaps(text) {
        Some(caps) => row.children(caps.into_iter().map(|cap| {
            kbd(cap)
                .min_w(px(LARGE_HEIGHT_PX))
                .h(px(LARGE_HEIGHT_PX))
                .text_size(px(LARGE_TEXT_SIZE_PX))
                .text_color(theme::rambutan_200())
        })),
        None => row.child(SharedString::from(text.to_owned())),
    }
}

#[cfg(test)]
mod keycap_tests {
    use super::{is_shortcut, keycaps};
    use ::core::prelude::v1::test;

    fn caps(text: &str) -> Vec<String> {
        keycaps(text)
            .unwrap_or_default()
            .into_iter()
            .map(|cap| cap.to_string())
            .collect()
    }

    #[test]
    fn a_shortcut_splits_into_one_cap_per_key() {
        assert_eq!(caps("⌘⇧O"), ["⌘", "⇧", "O"]);
        assert_eq!(caps("⌘↵"), ["⌘", "Enter"]);
        assert_eq!(caps("⌘ Enter"), ["⌘", "Enter"]);
        assert_eq!(caps("⌘⇧Space"), ["⌘", "⇧", "Space"]);
        assert_eq!(caps("⌘⇧SPACE"), ["⌘", "⇧", "Space"]);
        assert_eq!(caps("⌘."), ["⌘", "."]);
        assert_eq!(caps("⌘1"), ["⌘", "1"]);
        assert_eq!(caps("↵"), ["Enter"]);
        assert_eq!(caps("esc"), ["Esc"]);
        assert_eq!(caps("↑↓"), ["↑", "↓"]);
        assert_eq!(caps("t"), ["T"]);
        assert_eq!(caps("Ctrl+Shift+K"), ["⌃", "⇧", "K"]);
        assert_eq!(caps("cmd-shift-k"), ["⌘", "⇧", "K"]);
        assert_eq!(caps("⌘-"), ["⌘", "-"]);
        assert_eq!(caps("+"), ["+"]);
        assert!(keycaps("  ").is_none());
    }

    #[test]
    fn only_shortcut_looking_text_is_a_shortcut() {
        assert!(is_shortcut("⌘K"));
        assert!(is_shortcut("↵"));
        assert!(is_shortcut("esc"));
        assert!(is_shortcut("↑↓"));
        assert!(is_shortcut("T"));
        assert!(is_shortcut("Ctrl+Shift+K"));
        assert!(is_shortcut("ctrl-k"));
        assert!(!is_shortcut("main: ~/code/app"));
        assert!(!is_shortcut("beta"));
        assert!(!is_shortcut("read-only"));
        assert!(!is_shortcut("switch provider"));
        assert!(!is_shortcut(""));
    }
}

#[cfg(test)]
mod tests {
    use super::{kbd, KBD_HEIGHT_PX, KBD_MIN_WIDTH_PX};
    use ::core::prelude::v1::test;
    use gpui::{
        div, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled,
        TestAppContext, Window,
    };

    struct Sample;

    impl Render for Sample {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .items_start()
                .child(kbd("/").debug_selector(|| "kbd-slash".to_owned()))
        }
    }

    #[gpui::test]
    fn kbd_renders_at_keycap_height(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Sample);
        cx.run_until_parked();
        let bounds = cx.debug_bounds("kbd-slash").expect("kbd-slash");
        assert!(bounds.size.width >= gpui::px(KBD_MIN_WIDTH_PX));
        assert_eq!(bounds.size.height, gpui::px(KBD_HEIGHT_PX));
    }
}
