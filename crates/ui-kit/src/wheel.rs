//! The wheel over strips that scroll sideways.
use egui::Ui;

/// How far a sideways turn of the wheel moves a strip scrolled by `offset`, or zero when the
/// turn is mostly up or down, which is for the page around it. The turn is used up unless the
/// strip is already at that end.
pub fn take_horizontal_wheel(ui: &Ui, offset: f32, max_offset: f32) -> f32 {
    ui.input_mut(|input| {
        let turn = &mut input.smooth_scroll_delta;
        if turn.x.abs() <= turn.y.abs() {
            return 0.0;
        }
        let moved = turn.x;
        if (offset - moved).clamp(0.0, max_offset) != offset {
            turn.x = 0.0;
        }
        moved
    })
}
