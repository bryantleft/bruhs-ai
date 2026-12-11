//! The theme's `field` (components.css "Field: a control with its label
//! above and its help or its error below"): a column with an 8px gap, the
//! label in the text color at weight 500, and the help (secondary text) or
//! the error (critical) under the control.
//!
//! The words are 13px, the desktop's size for the theme's 14px.
//!
//! ```ignore
//! Field::new()
//!     .label("Name")
//!     .help("Shown in the sidebar.")
//!     .error(error)
//!     .child(Input::new(&name).aria_label("Name"))
//! ```
//!
//! An error takes the help's place: the line under the control says what is
//! wrong while something is.

use gpui::prelude::*;
use gpui::{div, AnyElement, App, Div, FontWeight, SharedString, StyleRefinement, Window};

use crate::theme;
use crate::zoom::px;

/// Between the label, the control and the line under it (`--spacing(2)`).
pub const FIELD_GAP_PX: f32 = 8.0;
/// The theme's `line-height: 1.5` at 13px, rounded to a whole pixel.
const FIELD_LINE_PX: f32 = 20.0;

/// The label over a control: Argon, weight 500, the text color.
pub fn field_label(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .font_family(theme::UI_FONT_FAMILY)
        .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
        .line_height(px(FIELD_LINE_PX))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::rambutan_100())
        .child(text.into())
}

/// The note under a control: Neon in the secondary text color.
pub fn field_help(text: impl Into<SharedString>) -> Div {
    note(text).text_color(theme::rambutan_400())
}

/// What is wrong with a control's value: Neon in `status-critical`.
pub fn field_error(text: impl Into<SharedString>) -> Div {
    note(text).text_color(theme::status_critical())
}

fn note(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .font_family(theme::CODE_FONT_FAMILY)
        .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
        .line_height(px(FIELD_LINE_PX))
        .font_weight(FontWeight::NORMAL)
        .child(text.into())
}

/// A label, the control (its children) and the help or error under it.
#[derive(IntoElement)]
pub struct Field {
    base: Div,
    label: Option<SharedString>,
    help: Option<SharedString>,
    error: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl Default for Field {
    fn default() -> Self {
        Self::new()
    }
}

impl Field {
    pub fn new() -> Self {
        Self {
            base: div(),
            label: None,
            help: None,
            error: None,
            children: Vec::new(),
        }
    }

    /// The words over the control. A field without one (its control is
    /// named another way) starts at the control.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The note under the control. Empty words draw nothing.
    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = Some(help.into()).filter(|help| !help.is_empty());
        self
    }

    /// What is wrong with the value, drawn in the help's place. `None` or
    /// empty words leave the help.
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into).filter(|error| !error.is_empty());
        self
    }
}

impl Styled for Field {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let under = match (self.error, self.help) {
            (Some(error), _) => Some(field_error(error)),
            (None, Some(help)) => Some(field_help(help)),
            (None, None) => None,
        };
        self.base
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(FIELD_GAP_PX))
            .children(self.label.map(field_label))
            .children(self.children)
            .children(under)
    }
}

#[cfg(test)]
mod tests {
    use super::{Field, FIELD_GAP_PX};
    use gpui::{
        div, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled,
        TestAppContext, Window,
    };

    struct Form;

    impl Render for Form {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    Field::new()
                        .label("Name")
                        .help("Shown in the sidebar.")
                        .child(
                            div()
                                .id("plain")
                                .debug_selector(|| "plain".into())
                                .h(gpui::px(32.0)),
                        ),
                )
                .child(
                    Field::new()
                        .help("Hidden while wrong.")
                        .error(Some("Required."))
                        .child(
                            div()
                                .id("wrong")
                                .debug_selector(|| "wrong".into())
                                .h(gpui::px(32.0)),
                        ),
                )
        }
    }

    #[gpui::test]
    fn the_label_sits_a_gap_above_the_control(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Form);
        cx.run_until_parked();
        let plain = cx.debug_bounds("plain").expect("control");
        // A 20px label line, then the gap.
        assert_eq!(plain.origin.y, gpui::px(20.0 + FIELD_GAP_PX));
        // The help line and a gap under the control, then the next field,
        // which has no label: its control starts at its top.
        let wrong = cx.debug_bounds("wrong").expect("control");
        assert_eq!(
            wrong.origin.y,
            plain.origin.y + plain.size.height + gpui::px(FIELD_GAP_PX + 20.0)
        );
    }

    #[test]
    fn an_error_takes_the_help_s_place_and_empty_words_draw_nothing() {
        let field = Field::new().help("Note").error(Some("Wrong"));
        assert_eq!(field.error.as_deref(), Some("Wrong"));
        let field = Field::new().help("").error(Some(""));
        assert!(field.help.is_none() && field.error.is_none());
        let field = Field::new().error(None::<&str>);
        assert!(field.error.is_none());
    }
}
