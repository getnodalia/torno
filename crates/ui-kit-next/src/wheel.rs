// SPDX-License-Identifier: MIT OR Apache-2.0
//! The horizontal wheel over a strip that scrolls sideways.

use egui::Ui;

/// The horizontal wheel delta for a strip at `offset` of `max_offset`; 0 when the wheel is mostly
/// vertical. The delta is taken from the input unless the strip is already at the end it pushes
/// against, so that an outer scroller can use it.
#[allow(dead_code, reason = "used by the strips of later packages")]
pub(crate) fn take_horizontal_wheel(ui: &Ui, offset: f32, max_offset: f32) -> f32 {
    ui.input_mut(|input| {
        let delta = input.smooth_scroll_delta;
        if !delta.x.is_finite() || delta.y.abs() >= delta.x.abs() {
            return 0.0;
        }
        // A positive delta moves towards the start.
        let pushing_end = (delta.x > 0.0 && offset <= 0.0) || (delta.x < 0.0 && offset >= max_offset);
        if !pushing_end {
            input.smooth_scroll_delta.x = 0.0;
        }
        delta.x
    })
}
