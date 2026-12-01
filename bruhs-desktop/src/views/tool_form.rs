//! Shared form controls for the API client and database panels.

use super::web_button::{web_button, ButtonState, WebButtonSize, WebButtonVariant};
use crate::theme;
use bruhs_ui::{input::InputState, text_field::TextField, zoom::px};
use gpui::{prelude::*, *};

pub(super) enum FieldKind {
    Line,
    Area,
    Secret,
}

pub(super) fn input(value: &str, kind: FieldKind, window: &mut Window, cx: &mut App) -> TextField {
    let field = match kind {
        FieldKind::Line => TextField::new(false, window, cx),
        FieldKind::Area => TextField::new(true, window, cx),
        FieldKind::Secret => TextField::Line(cx.new(|cx| InputState::new(window, cx).masked(true))),
    };
    field.set_value(value.to_owned(), window, cx);
    field
}

pub(super) fn value(input: &TextField, cx: &App) -> String {
    input.value(cx).to_string()
}

pub(super) fn text(label: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .text_size(px(12.0))
        .line_height(relative(1.5))
        .text_color(theme::rambutan_400())
        .child(label.into())
}

pub(super) fn field(label: &'static str, input: &TextField, disabled: bool) -> Div {
    let height = if input.is_multi_line() { 96.0 } else { 32.0 };
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_1()
        .child(text(label))
        .child(
            input
                .element(label, disabled)
                .h(px(height))
                .text_size(px(14.0)),
        )
}

pub(super) fn control(
    prefix: &'static str,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    let label = label.into();
    let selector = label.clone();
    web_button(
        id,
        WebButtonVariant::Outline,
        WebButtonSize::Small,
        ButtonState::disabled_if(disabled),
    )
    .aria_label(label.clone())
    .debug_selector(move || format!("{prefix}-{selector}"))
    .child(label)
}
