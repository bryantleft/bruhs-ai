//! GPUI renderer for a run card's shared notes (`bruhs_models::reactive::run_notes_with_tone`).
use super::*;
use bruhs_ui::zoom::px;

pub(super) fn note((text, tone): (String, RunNoteTone)) -> Div {
    match tone {
        RunNoteTone::Muted => muted(text),
        RunNoteTone::Warning => div()
            .min_w_0()
            .text_size(px(12.0))
            .line_height(relative(1.5))
            .text_color(theme::durian_300())
            .child(text),
    }
}
