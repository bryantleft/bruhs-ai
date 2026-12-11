//! A text field's editing actions and their key bindings (in the "Input"
//! key context, which every field sets).

use gpui::{actions, App, KeyBinding};
use serde::Deserialize;

/// The key context every text field sets.
pub const CONTEXT: &str = "Input";

actions!(
    text_field,
    [
        ToggleBold,
        ToggleItalic,
        ToggleStrike,
        ToggleCode,
        Backspace,
        Delete,
        DeleteToBeginningOfLine,
        DeleteToEndOfLine,
        DeleteToPreviousWordStart,
        DeleteToNextWordEnd,
        Escape,
        MoveUp,
        MoveDown,
        MoveLeft,
        MoveRight,
        MoveHome,
        MoveEnd,
        MoveToStart,
        MoveToEnd,
        MoveToPreviousWord,
        MoveToNextWord,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectToStartOfLine,
        SelectToEndOfLine,
        SelectToStart,
        SelectToEnd,
        SelectToPreviousWordStart,
        SelectToNextWordEnd,
        SelectAll,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        /// The system emoji and symbols picker.
        ShowCharacterPalette,
        MovePageUp,
        MovePageDown,
        /// Tab in a field. A field never traps it: unhandled, it moves focus.
        IndentInline,
        /// Shift-Tab in a field.
        OutdentInline,
    ]
);

/// Enter in a field. A multi-line field inserts a newline for a plain or
/// Shift Enter (unless it submits on Enter); every Enter reports
/// [`super::InputEvent::PressEnter`].
#[derive(gpui::Action, Clone, PartialEq, Eq, Deserialize)]
#[action(namespace = text_field, no_json)]
pub struct Enter {
    /// Cmd-Enter (Ctrl-Enter off macOS): always a submit.
    pub secondary: bool,
    /// Shift was held.
    pub shift: bool,
}

impl Enter {
    /// Whether `action` is a plain or Shift Enter (not the secondary one).
    pub fn is_primary(action: &dyn gpui::Action) -> bool {
        action.partial_eq(&Enter {
            secondary: false,
            shift: false,
        }) || action.partial_eq(&Enter {
            secondary: false,
            shift: true,
        })
    }
}

pub(super) fn bind_keys(cx: &mut App) {
    let ctx = Some(CONTEXT);
    let mac = cfg!(target_os = "macos");
    macro_rules! platform_binding {
        ($action:ident, $mac_prefix:literal, $suffix:literal, $context:expr) => {
            KeyBinding::new(
                if mac {
                    concat!($mac_prefix, "-", $suffix)
                } else {
                    concat!("ctrl-", $suffix)
                },
                $action,
                $context,
            )
        };
    }
    let mut bindings = vec![
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("shift-backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new("shift-delete", Delete, ctx),
        KeyBinding::new("escape", Escape, ctx),
        KeyBinding::new("up", MoveUp, ctx),
        KeyBinding::new("down", MoveDown, ctx),
        KeyBinding::new("left", MoveLeft, ctx),
        KeyBinding::new("right", MoveRight, ctx),
        KeyBinding::new("home", MoveHome, ctx),
        KeyBinding::new("end", MoveEnd, ctx),
        KeyBinding::new("ctrl-home", MoveToStart, ctx),
        KeyBinding::new("ctrl-end", MoveToEnd, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new("shift-home", SelectToStartOfLine, ctx),
        KeyBinding::new("shift-end", SelectToEndOfLine, ctx),
        KeyBinding::new("ctrl-shift-home", SelectToStart, ctx),
        KeyBinding::new("ctrl-shift-end", SelectToEnd, ctx),
        KeyBinding::new("tab", IndentInline, ctx),
        KeyBinding::new("shift-tab", OutdentInline, ctx),
        KeyBinding::new("pageup", MovePageUp, ctx),
        KeyBinding::new("pagedown", MovePageDown, ctx),
        KeyBinding::new(
            "enter",
            Enter {
                secondary: false,
                shift: false,
            },
            ctx,
        ),
        KeyBinding::new(
            "shift-enter",
            Enter {
                secondary: false,
                shift: true,
            },
            ctx,
        ),
        KeyBinding::new(
            if mac { "cmd-enter" } else { "ctrl-enter" },
            Enter {
                secondary: true,
                shift: false,
            },
            ctx,
        ),
    ];
    if mac {
        bindings.extend([
            KeyBinding::new("cmd-backspace", DeleteToBeginningOfLine, ctx),
            KeyBinding::new("cmd-delete", DeleteToEndOfLine, ctx),
            KeyBinding::new("cmd-left", MoveHome, ctx),
            KeyBinding::new("cmd-right", MoveEnd, ctx),
            KeyBinding::new("ctrl-a", MoveHome, ctx),
            KeyBinding::new("ctrl-e", MoveEnd, ctx),
            KeyBinding::new("cmd-up", MoveToStart, ctx),
            KeyBinding::new("cmd-down", MoveToEnd, ctx),
            KeyBinding::new("shift-cmd-left", SelectToStartOfLine, ctx),
            KeyBinding::new("shift-cmd-right", SelectToEndOfLine, ctx),
            KeyBinding::new("ctrl-shift-a", SelectToStartOfLine, ctx),
            KeyBinding::new("ctrl-shift-e", SelectToEndOfLine, ctx),
            KeyBinding::new("cmd-shift-up", SelectToStart, ctx),
            KeyBinding::new("cmd-shift-down", SelectToEnd, ctx),
            KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, ctx),
        ]);
    } else {
        bindings.extend([KeyBinding::new("ctrl-y", Redo, ctx)]);
    }
    bindings.extend([
        platform_binding!(DeleteToPreviousWordStart, "alt", "backspace", ctx),
        platform_binding!(DeleteToNextWordEnd, "alt", "delete", ctx),
        platform_binding!(MoveToPreviousWord, "alt", "left", ctx),
        platform_binding!(MoveToNextWord, "alt", "right", ctx),
        platform_binding!(SelectToPreviousWordStart, "alt", "shift-left", ctx),
        platform_binding!(SelectToNextWordEnd, "alt", "shift-right", ctx),
        platform_binding!(SelectAll, "cmd", "a", ctx),
        platform_binding!(Copy, "cmd", "c", ctx),
        platform_binding!(Cut, "cmd", "x", ctx),
        platform_binding!(Paste, "cmd", "v", ctx),
        platform_binding!(Undo, "cmd", "z", ctx),
        platform_binding!(Redo, "cmd", "shift-z", ctx),
    ]);
    let rich = Some("RichComposer");
    bindings.extend([
        platform_binding!(ToggleBold, "cmd", "b", rich),
        platform_binding!(ToggleItalic, "cmd", "i", rich),
        platform_binding!(ToggleStrike, "cmd", "shift-s", rich),
        platform_binding!(ToggleCode, "cmd", "e", rich),
    ]);
    cx.bind_keys(bindings);
}

/// The formatting command owned by a focused rich composer.
pub fn composer_format_action(stroke: &gpui::Keystroke) -> Option<Box<dyn gpui::Action>> {
    let m = stroke.modifiers;
    let command = if cfg!(target_os = "macos") {
        m.platform && !m.control
    } else {
        m.control && !m.platform
    };
    if !command || m.alt || m.function {
        return None;
    }
    match (stroke.key.as_str(), m.shift) {
        ("b", false) => Some(Box::new(ToggleBold)),
        ("i", false) => Some(Box::new(ToggleItalic)),
        ("s", true) => Some(Box::new(ToggleStrike)),
        ("e", false) => Some(Box::new(ToggleCode)),
        _ => None,
    }
}
