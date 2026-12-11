//! Step grid arithmetic shared by native and web numeric controls.

use crate::num::ToIntSaturating;

/// Snap `value` to the step grid anchored at `min` or `0.0`, then apply bounds.
pub fn snap(value: f64, min: Option<f64>, max: Option<f64>, step: f64) -> f64 {
    let step = if step > 0.0 { step } else { 1.0 };
    let base = min.unwrap_or(0.0);
    let mut out = base + ((value - base) / step).round() * step;
    if let Some(lo) = min {
        out = out.max(lo);
    }
    if let Some(hi) = max {
        out = out.min(hi);
    }
    if step.fract() == 0.0 {
        out = out.round();
    }
    if out == 0.0 {
        0.0
    } else {
        out
    }
}

/// Format integer grids as integers and fractional grids with two decimals.
pub fn format_value(value: f64, step: f64) -> String {
    if step.fract() == 0.0 {
        format!("{}", value.round().to_i64_saturating())
    } else {
        format!("{value:.2}")
    }
}
