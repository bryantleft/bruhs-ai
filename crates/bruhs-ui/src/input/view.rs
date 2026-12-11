//! The field components: [`Input`] (one line) and [`Textarea`] (many).

use gpui::prelude::*;
use gpui::{
    div, px, rems, AnyElement, App, Edges, ElementId, Entity, Focusable, Font, Pixels, Role,
    SharedString, StyleRefinement, StyledText, TextRun, UnderlineStyle, Window,
};

use bruhs_models::num::ToFloatLossy as _;

use super::actions::*;
use super::element::EditorElement;
use super::markdown::Mark;
use super::state::{EditorState, FieldKind, InputContentType, MultiLine, SingleLine};
use super::text_layout::EditorText;
use crate::icons::{Icon, IconName};
use crate::theme;
use crate::zoom::px as css_px;

/// A field's size: its height and inner padding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    XSmall,
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    fn height(self) -> f32 {
        match self {
            Size::XSmall => 20.0,
            Size::Small => 24.0,
            Size::Medium => theme::CONTROL_PX,
            Size::Large => 44.0,
        }
    }

    /// Horizontal padding: the web's shared `Input` is `px-2.5`.
    fn px(self) -> f32 {
        match self {
            Size::XSmall => 4.0,
            Size::Small => 8.0,
            Size::Medium => theme::FIELD_PADDING_X_PX,
            Size::Large => 12.0,
        }
    }

    fn py(self) -> f32 {
        match self {
            Size::XSmall => 0.0,
            Size::Small => 2.0,
            Size::Medium => 8.0,
            Size::Large => 10.0,
        }
    }

    /// Vertical padding for single-line [`Input`]: keeps default font metrics
    /// within [`Size::height`] while allowing tall font metrics to grow.
    fn input_py(self) -> f32 {
        match self {
            Size::XSmall => 0.0,
            Size::Small => 1.0,
            Size::Medium => 4.0,
            Size::Large => 8.0,
        }
    }
}

/// Components that come in sizes.
pub trait Sizable: Sized {
    fn with_size(self, size: Size) -> Self;
    fn xsmall(self) -> Self {
        self.with_size(Size::XSmall)
    }
    fn small(self) -> Self {
        self.with_size(Size::Small)
    }
    fn large(self) -> Self {
        self.with_size(Size::Large)
    }
}

/// The look and behaviour both field components share.
struct Chrome {
    style: StyleRefinement,
    size: Size,
    appearance: bool,
    bordered: bool,
    focus_bordered: bool,
    disabled: bool,
    /// Web `aria-invalid`: a critical tint and edge.
    invalid: bool,
    /// Web `readonly`: focusable, selectable and copyable, never edited.
    readonly: bool,
    aria_label: Option<SharedString>,
    tab_index: isize,
    role: Option<Role>,
    expanded: Option<bool>,
    content_type: Option<InputContentType>,
}

impl Default for Chrome {
    fn default() -> Self {
        Self {
            style: StyleRefinement::default(),
            size: Size::Medium,
            appearance: true,
            bordered: true,
            focus_bordered: true,
            disabled: false,
            invalid: false,
            readonly: false,
            aria_label: None,
            tab_index: 0,
            role: None,
            expanded: None,
            content_type: None,
        }
    }
}

impl Chrome {
    fn editor<K: FieldKind>(
        &self,
        state: &Entity<EditorState<K>>,
        window: &Window,
        cx: &App,
    ) -> EditorElement<K> {
        EditorElement {
            state: state.clone(),
            text: text_element(state, self, window, cx),
            caret_color: theme::persimmon_400(),
            disabled: self.disabled,
            readonly: self.readonly,
        }
    }
}

const LINE_HEIGHT_REM: f32 = 1.25;
const RADIUS_PX: f32 = 8.0;
const DISABLED_OPACITY: f32 = 0.6;
/// An invalid field's tint and its edge at rest (`status-critical` at 5% and
/// 40%).
const INVALID_FILL_OPACITY: f32 = 0.05;
const INVALID_RING_OPACITY: f32 = 0.40;
const BUTTON_ICON_PX: f32 = 14.0;

/// The drawn text: the value (masked, with its ghost), or the placeholder.
fn text_element<K: FieldKind>(
    state: &Entity<EditorState<K>>,
    chrome: &Chrome,
    window: &Window,
    cx: &App,
) -> EditorText {
    let s = state.read(cx);
    let base = window.text_style();
    let mut font: Font = base.font();
    if let Some(family) = chrome.style.text.font_family.clone() {
        font.family = family;
    } else if !K::MULTI_LINE {
        // The theme's `.input` is set in Neon, the body face, as the
        // dropdown's field trigger is.
        font.family = theme::FontFace::Code.into();
    }
    let color = chrome.style.text.color.unwrap_or(theme::rambutan_100());
    if s.core.text.is_empty() && s.inline_completion.is_none() {
        let placeholder = if s.placeholder.is_empty() {
            SharedString::from(" ")
        } else {
            s.placeholder.clone()
        };
        let len = placeholder.len();
        return EditorText::Flow(StyledText::new(placeholder).with_runs(vec![TextRun {
            len,
            font,
            color: theme::rambutan_500(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }]));
    }
    let map = s.display_map(window);
    let value: String = if s.masked {
        s.core.text.chars().map(|_| super::state::MASK).collect()
    } else {
        map.projection
            .as_ref()
            .map_or_else(|| s.core.text.clone(), |p| p.text.clone())
    };
    let (display, ghost) = match (&s.inline_completion, map.ghost) {
        (Some(ghost), Some((at, _))) => {
            let at = map.to_display(at);
            let mut display = value;
            display.insert_str(at, ghost);
            (display, Some(at..at + ghost.len()))
        }
        _ => (value, None),
    };
    let selection = s.core.selection.range();
    let selection = map.to_display(selection.start)..map.to_display(selection.end);
    let marked = s
        .marked
        .clone()
        .map(|range| map.to_display(range.start)..map.to_display(range.end));
    // Cut runs at every boundary, then style each piece.
    let mut cuts = vec![0, display.len()];
    for range in [Some(selection.clone()), ghost.clone(), marked.clone()]
        .into_iter()
        .flatten()
    {
        cuts.extend([range.start, range.end]);
    }
    if let Some(p) = &map.projection {
        for run in &p.parts {
            cuts.extend([
                map.to_display(run.source.start),
                map.to_display(run.source.end),
            ]);
        }
    }
    let syntax = s.syntax_colors();
    for (range, _) in syntax {
        cuts.extend([map.to_display(range.start), map.to_display(range.end)]);
    }
    cuts.retain(|at| *at <= display.len());
    cuts.sort_unstable();
    cuts.dedup();
    let runs = cuts
        .windows(2)
        .map(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let inside = |range: &Option<std::ops::Range<usize>>| {
                range
                    .as_ref()
                    .is_some_and(|r| a >= r.start && b <= r.end && r.start < r.end)
            };
            let in_ghost = inside(&ghost);
            let face = map
                .projection
                .as_ref()
                .and_then(|p| {
                    if in_ghost {
                        return None;
                    }
                    let at = if let Some(g) = &ghost {
                        if a >= g.end {
                            a - g.len()
                        } else {
                            a
                        }
                    } else {
                        a
                    };
                    p.parts
                        .get(p.parts.partition_point(|run| run.drawn.end <= at))
                        .map(|run| run.face)
                })
                .unwrap_or_default();
            let mut font = font.clone();
            if face.bold {
                font.weight = gpui::FontWeight::BOLD
            }
            if face.italic {
                font.style = gpui::FontStyle::Italic
            }
            if face.code {
                font.family = crate::theme::FontFace::Code.into();
            }
            let source_offset = map.to_value(a);
            let syntax_color = syntax
                .get(syntax.partition_point(|(r, _)| r.end <= source_offset))
                .filter(|(r, _)| r.contains(&source_offset))
                .map(|(_, token)| token.color());
            TextRun {
                len: b - a,
                font,
                color: if in_ghost || face.muted {
                    theme::rambutan_500()
                } else {
                    syntax_color.unwrap_or(color)
                },
                background_color: (!in_ghost && inside(&Some(selection.clone())))
                    .then(theme::selection)
                    .or_else(|| (face.code && !face.block).then(theme::longan_800)),
                underline: inside(&marked).then_some(UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(color),
                    wavy: false,
                }),
                strikethrough: face.strike.then_some(gpui::StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(color),
                }),
            }
        })
        .collect();
    let font_size = chrome.style.text.font_size.map_or_else(
        || css_px(theme::APP_INPUT_TEXT_SIZE_PX),
        |size| size.to_pixels(window.rem_size()),
    );
    EditorText::new(display, runs, &map, s.soft_wrap, &font, font_size, window)
}

/// The focusable frame both components draw: key context, actions, focus
/// ring, accessibility.
fn frame<K: FieldKind>(
    id: ElementId,
    state: &Entity<EditorState<K>>,
    chrome: &Chrome,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    // The field's tab stop: its index this frame, and none while disabled
    // or taken out of the order (a negative index).
    let focus = state
        .focus_handle(cx)
        .tab_index(chrome.tab_index)
        .tab_stop(!chrome.disabled && chrome.tab_index >= 0);
    let focused = focus.contains_focused(window, cx);
    let s = state.read(cx);
    // A password never reaches assistive tech, shown or hidden.
    let secret = s.masked
        || matches!(
            chrome.content_type,
            Some(InputContentType::Password | InputContentType::NewPassword)
        );
    let value = if secret {
        SharedString::default()
    } else {
        s.value()
    };
    let placeholder = s.placeholder.clone();
    // Unnamed, a field is called by its placeholder, as a web input is.
    let label = chrome
        .aria_label
        .clone()
        .or_else(|| (!placeholder.is_empty()).then(|| placeholder.clone()));
    let role = chrome.role.unwrap_or(if K::MULTI_LINE {
        Role::MultilineTextInput
    } else if secret {
        Role::PasswordInput
    } else {
        Role::TextInput
    });
    let mut el = div()
        .id(id)
        .key_context(if s.markdown_enabled() {
            "Input RichComposer"
        } else {
            CONTEXT
        })
        // A disabled field takes no focus, so its keys never resolve.
        .when(!chrome.disabled, |el| el.track_focus(&focus))
        .role(role)
        .aria_value(value)
        .aria_placeholder(placeholder)
        .when_some(label, |el, label| el.aria_label(label))
        .when_some(chrome.expanded, |el, expanded| el.aria_expanded(expanded))
        .flex()
        .w_full()
        .line_height(rems(LINE_HEIGHT_REM))
        .text_size(css_px(theme::APP_INPUT_TEXT_SIZE_PX))
        .when(chrome.appearance, |el| {
            el.bg(if chrome.invalid {
                theme::status_critical().opacity(INVALID_FILL_OPACITY)
            } else {
                theme::control_surface()
            })
            .rounded(css_px(RADIUS_PX))
            .when(chrome.bordered, |el| {
                el.border_1().border_color(
                    match (focused && chrome.focus_bordered, chrome.invalid) {
                        (true, true) => theme::status_critical(),
                        (true, false) => theme::persimmon_400(),
                        (false, true) => theme::status_critical().opacity(INVALID_RING_OPACITY),
                        (false, false) => theme::ring_card(),
                    },
                )
            })
        })
        .when(chrome.disabled, |el| el.opacity(DISABLED_OPACITY));
    if !chrome.disabled && !chrome.readonly && state.read(cx).markdown_enabled() {
        el = el
            .on_action(window.listener_for(state, |field, _: &ToggleBold, w, cx| {
                field.format_mark(Mark::Bold, w, cx)
            }))
            .on_action(
                window.listener_for(state, |field, _: &ToggleItalic, w, cx| {
                    field.format_mark(Mark::Italic, w, cx)
                }),
            )
            .on_action(
                window.listener_for(state, |field, _: &ToggleStrike, w, cx| {
                    field.format_mark(Mark::Strike, w, cx)
                }),
            )
            .on_action(window.listener_for(state, |field, _: &ToggleCode, w, cx| {
                field.format_mark(Mark::Code, w, cx)
            }));
    }
    // A read-only field keeps its moves, selection and copy, not its edits.
    if !chrome.disabled && !chrome.readonly {
        el = el
            .on_action(window.listener_for(state, EditorState::backspace))
            .on_action(window.listener_for(state, EditorState::delete))
            .on_action(window.listener_for(state, EditorState::delete_to_beginning_of_line))
            .on_action(window.listener_for(state, EditorState::delete_to_end_of_line))
            .on_action(window.listener_for(state, EditorState::delete_to_previous_word_start))
            .on_action(window.listener_for(state, EditorState::delete_to_next_word_end))
            .on_action(window.listener_for(state, EditorState::cut))
            .on_action(window.listener_for(state, EditorState::paste))
            .on_action(window.listener_for(state, EditorState::undo))
            .on_action(window.listener_for(state, EditorState::redo));
    }
    if !chrome.disabled {
        el = el
            .on_action(window.listener_for(state, EditorState::left))
            .on_action(window.listener_for(state, EditorState::right))
            .on_action(window.listener_for(state, EditorState::up))
            .on_action(window.listener_for(state, EditorState::down))
            .on_action(window.listener_for(state, EditorState::select_left))
            .on_action(window.listener_for(state, EditorState::select_right))
            .on_action(window.listener_for(state, EditorState::select_up))
            .on_action(window.listener_for(state, EditorState::select_down))
            .on_action(window.listener_for(state, EditorState::home))
            .on_action(window.listener_for(state, EditorState::end))
            .on_action(window.listener_for(state, EditorState::move_to_start))
            .on_action(window.listener_for(state, EditorState::move_to_end))
            .on_action(window.listener_for(state, EditorState::previous_word))
            .on_action(window.listener_for(state, EditorState::next_word))
            .on_action(window.listener_for(state, EditorState::select_to_start_of_line))
            .on_action(window.listener_for(state, EditorState::select_to_end_of_line))
            .on_action(window.listener_for(state, EditorState::select_to_start))
            .on_action(window.listener_for(state, EditorState::select_to_end))
            .on_action(window.listener_for(state, EditorState::select_to_previous_word_start))
            .on_action(window.listener_for(state, EditorState::select_to_next_word_end))
            .on_action(window.listener_for(state, EditorState::select_all))
            .on_action(window.listener_for(state, EditorState::copy))
            .on_action(window.listener_for(state, EditorState::enter))
            .on_action(window.listener_for(state, EditorState::escape))
            .on_action(window.listener_for(state, EditorState::tab))
            .on_action(window.listener_for(state, EditorState::shift_tab))
            .on_action(window.listener_for(state, EditorState::character_palette))
            .on_action(window.listener_for(state, EditorState::page_up))
            .on_action(window.listener_for(state, EditorState::page_down));
    }
    el
}

fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    crate::press::on_press(
        div()
            .id(id)
            .flex_none()
            .ml(css_px(4.0))
            .rounded(css_px(4.0))
            .role(Role::Button)
            .aria_label(label)
            .cursor_pointer()
            .text_color(theme::rambutan_400())
            .hover(|el| el.text_color(theme::rambutan_200()))
            .child(Icon::new(icon).size(css_px(BUTTON_ICON_PX))),
        on_press,
    )
    .into_any_element()
}

/// The edit menu a right click opens, at the pointer.
fn edit_menu<K: FieldKind>(state: &Entity<EditorState<K>>, cx: &App) -> Option<AnyElement> {
    let s = state.read(cx);
    let at = s.context_menu?;
    let can_copy = s.can_copy();
    let editable = !s.readonly;
    let entity = state.entity_id();
    let item = |id: &'static str,
                label: &'static str,
                enabled: bool,
                run: fn(
        &mut EditorState<K>,
        &mut Window,
        &mut gpui::Context<'_, EditorState<K>>,
    )| {
        let state = state.clone();
        let row = div()
            .id((id, entity))
            .role(Role::MenuItem)
            .aria_label(label)
            .px(css_px(8.0))
            .py(css_px(4.0))
            .rounded(css_px(4.0))
            .text_size(css_px(12.0))
            .debug_selector(move || id.to_string())
            .child(label);
        if !enabled {
            return row.text_color(theme::rambutan_500()).into_any_element();
        }
        crate::press::on_press(
            row.text_color(theme::rambutan_100())
                .cursor_pointer()
                .hover(|el| el.bg(theme::control_surface())),
            move |window, cx| {
                state.update(cx, |state, cx| {
                    state.close_context_menu(cx);
                    run(state, window, cx);
                });
            },
        )
        .into_any_element()
    };
    let close = state.clone();
    let menu = div()
        .id(("edit-menu", entity))
        .role(Role::Menu)
        .min_w(css_px(140.0))
        .p(css_px(4.0))
        .flex()
        .flex_col()
        .rounded(css_px(8.0))
        .bg(theme::longan_700())
        .border_1()
        .border_color(theme::ring_floating())
        .on_mouse_down_out(move |_, _, cx| {
            close.update(cx, |state, cx| state.close_context_menu(cx))
        })
        .child(item("edit-cut", "Cut", can_copy && editable, |s, w, cx| {
            s.cut(&Cut, w, cx)
        }))
        .child(item("edit-copy", "Copy", can_copy, |s, w, cx| {
            s.copy(&Copy, w, cx)
        }))
        .child(item("edit-paste", "Paste", editable, |s, w, cx| {
            s.paste(&Paste, w, cx)
        }))
        .child(item("edit-select-all", "Select All", true, |s, w, cx| {
            s.select_all(&SelectAll, w, cx)
        }));
    Some(
        gpui::deferred(gpui::anchored().position(at).child(menu))
            .with_priority(2)
            .into_any_element(),
    )
}

/// The view of an editor state. Use [Input] or [Textarea] for the field's mode.
pub struct EditorField<K: FieldKind> {
    state: Entity<EditorState<K>>,
    chrome: Chrome,
    cleanable: bool,
    mask_toggle: bool,
    editor_padding: Option<Edges<Pixels>>,
}

/// A single-line text field.
pub type Input = EditorField<SingleLine>;
/// A multi-line text field.
pub type Textarea = EditorField<MultiLine>;

impl<K: FieldKind> EditorField<K> {
    pub fn new(state: &Entity<EditorState<K>>) -> Self {
        Self {
            state: state.clone(),
            chrome: Chrome::default(),
            cleanable: false,
            mask_toggle: false,
            editor_padding: None,
        }
    }

    /// Whether it draws its own background and border (on by default).
    pub fn appearance(mut self, appearance: bool) -> Self {
        self.chrome.appearance = appearance;
        self
    }

    pub fn bordered(mut self, bordered: bool) -> Self {
        self.chrome.bordered = bordered;
        self
    }

    /// Whether focus turns the border persimmon (on by default).
    pub fn focus_bordered(mut self, bordered: bool) -> Self {
        self.chrome.focus_bordered = bordered;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.chrome.disabled = disabled;
        self
    }

    /// Marks the value as wrong (web `aria-invalid`): a critical tint, a
    /// critical edge, and a critical focus border.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.chrome.invalid = invalid;
        self
    }

    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.chrome.aria_label = Some(label.into());
        self
    }

    pub fn tab_index(mut self, index: isize) -> Self {
        self.chrome.tab_index = index;
        self
    }
}

impl Input {
    /// A clear button while it holds text.
    pub fn cleanable(mut self, cleanable: bool) -> Self {
        self.cleanable = cleanable;
        self
    }

    /// An eye button that shows a masked field's text.
    pub fn mask_toggle(mut self) -> Self {
        self.mask_toggle = true;
        self
    }

    /// Web `readonly`: the field still takes focus, moves its caret, selects
    /// and copies, but typing, pasting, cutting, deleting and undo do nothing.
    /// The state keeps the flag, so every path that edits refuses, the edit
    /// menu's Cut and Paste among them, which draw disabled. Only the app's
    /// own `set_value` still sets the text.
    pub fn readonly(mut self, readonly: bool) -> Self {
        self.chrome.readonly = readonly;
        self
    }

    pub fn aria_expanded(mut self, expanded: bool) -> Self {
        self.chrome.expanded = Some(expanded);
        self
    }

    pub fn role(mut self, role: Role) -> Self {
        self.chrome.role = Some(role);
        self
    }

    /// What it holds, for platform autofill.
    pub fn content_type(mut self, content_type: InputContentType) -> Self {
        self.chrome.content_type = Some(content_type);
        self
    }
}

impl<K: FieldKind> Sizable for EditorField<K> {
    fn with_size(mut self, size: Size) -> Self {
        self.chrome.size = size;
        self
    }
}

impl<K: FieldKind> Styled for EditorField<K> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.chrome.style
    }
}

impl<K: FieldKind> IntoElement for EditorField<K>
where
    Self: RenderOnce,
{
    type Element = gpui::ViewElement<Self>;

    #[track_caller]
    fn into_element(self) -> Self::Element {
        gpui::ViewElement::new(self)
    }

    #[track_caller]
    #[inline(never)]
    fn into_any_element(self) -> AnyElement {
        gpui::Element::into_any(self.into_element())
    }
}

/// The state learns the component's read-only flag, which its edits obey.
fn sync_readonly<K: FieldKind>(state: &Entity<EditorState<K>>, readonly: bool, cx: &mut App) {
    if state.read(cx).readonly != readonly {
        state.update(cx, |state, _| state.readonly = readonly);
    }
}

impl RenderOnce for Input {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state;
        sync_readonly(&state, self.chrome.readonly, cx);
        let size = self.chrome.size;
        let editor = self.chrome.editor(&state, window, cx);
        let s = state.read(cx);
        let show_clear = self.cleanable
            && !s.core.text.is_empty()
            && !self.chrome.disabled
            && !self.chrome.readonly;
        let masked = s.masked;
        let mut el = frame(
            ("input", state.entity_id()).into(),
            &state,
            &self.chrome,
            window,
            cx,
        )
        .items_center()
        .when(self.chrome.style.size.height.is_none(), |el| {
            el.min_h(css_px(size.height()))
        })
        .px(css_px(size.px()))
        .py(css_px(size.input_py()))
        .child(div().flex_1().min_w_0().overflow_x_hidden().child(editor));
        if show_clear {
            let clear = state.clone();
            el = el.child(icon_button(
                ("input-clear", state.entity_id()),
                IconName::Close,
                "Clear",
                move |window, cx| {
                    clear.update(cx, |state, cx| {
                        state.clean(window, cx);
                        state.focus(window, cx);
                    })
                },
            ));
        }
        if self.mask_toggle {
            let toggle = state.clone();
            el = el.child(icon_button(
                ("input-mask", state.entity_id()),
                if masked {
                    IconName::Eye
                } else {
                    IconName::EyeOff
                },
                if masked { "Show" } else { "Hide" },
                move |window, cx| {
                    toggle.update(cx, |state, cx| {
                        let masked = state.is_masked();
                        state.set_masked(!masked, window, cx);
                    })
                },
            ));
        }
        // The caller's styles win over the size's.
        el.style().refine(&self.chrome.style);
        el.children(edit_menu(&state, cx))
    }
}

impl Textarea {
    /// The padding inside the scrolled area, in place of the size's: the
    /// text scrolls through it, and the scrollbar keeps clear of the text.
    pub fn editor_padding(mut self, padding: Edges<Pixels>) -> Self {
        self.editor_padding = Some(padding);
        self
    }
}

impl RenderOnce for Textarea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state;
        sync_readonly(&state, self.chrome.readonly, cx);
        let size = self.chrome.size;
        let fences = state.update(cx, |field, cx| field.prepare_fences(window, cx));
        let editor = self.chrome.editor(&state, window, cx);
        let s = state.read(cx);
        let line = window.rem_size() * LINE_HEIGHT_REM;
        let padding = self.editor_padding.unwrap_or(Edges {
            top: css_px(size.py()),
            right: css_px(size.px()),
            bottom: css_px(size.py()),
            left: css_px(size.px()),
        });
        let vertical = padding.top + padding.bottom;
        let min = line * s.rows.to_f32_lossy() + vertical;
        let max = s
            .auto_grow
            .map(|(_, max)| line * max.to_f32_lossy() + vertical);
        let fixed_height = self.chrome.style.size.height.is_some();
        let scroll = s.scroll.clone();
        let soft_wrap = s.soft_wrap;
        let mut lines = div()
            .when(soft_wrap, |el| el.w_full())
            .when(!soft_wrap, |el| el.w_auto().min_w_full().flex_none())
            .relative()
            .child(editor);
        for (index, fence) in fences.iter().enumerate() {
            lines = lines.child(super::fence_header::header(
                &state,
                fence,
                index,
                !self.chrome.readonly && !self.chrome.disabled,
                cx,
            ));
        }
        lines.style().padding = gpui::EdgesRefinement {
            top: Some(padding.top.into()),
            right: Some(padding.right.into()),
            bottom: Some(padding.bottom.into()),
            left: Some(padding.left.into()),
        };
        let area = div()
            .id(("textarea-scroll", state.entity_id()))
            .when(!soft_wrap, |el| el.flex().items_start().overflow_x_scroll())
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .when(!fixed_height, |el| {
                el.min_h(min).when_some(max, |el, max| el.max_h(max))
            })
            .when(fixed_height, |el| el.h_full())
            .on_mouse_down(gpui::MouseButton::Left, {
                let state = state.clone();
                move |event, window, cx| {
                    state.update(cx, |state, cx| {
                        state.click_below_text(event.position, window, cx)
                    });
                }
            })
            .child(lines)
            .child(crate::scroll::Scrollbar::vertical(&scroll))
            .when(!soft_wrap, |el| {
                el.child(crate::scroll::Scrollbar::horizontal(&scroll))
            });
        let mut el = frame(
            ("textarea", state.entity_id()).into(),
            &state,
            &self.chrome,
            window,
            cx,
        )
        .flex_col()
        .child(area);
        el.style().refine(&self.chrome.style);
        el.children(edit_menu(&state, cx))
    }
}
