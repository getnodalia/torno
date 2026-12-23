//! Buttons and the answers of a card.
//!
//! [`tone`] decides how a button looks in each state, so every kind of them answers the pointer
//! and the keyboard alike; the other modules lay them out.
use egui::{CursorIcon, Response, Ui};

mod answers;
mod buttons;
mod glyphs;
mod tone;

pub(crate) use answers::footer_with_left;
pub use answers::{Action, Footer, HeaderActions, footer, keyboard};
pub use buttons::{
    Button, PairButton, action_menu, button, button_at, button_pair, button_row_in_card, command_menu_button, native_button_focus,
    persistent_button_shape, primary_button, text_button, wide_form_button, wide_primary_button,
};
pub use glyphs::{
    FilterButton, MOVE_DOWN, MOVE_UP, compact_button, compact_icon_label_button, filter_button_at, icon_action, icon_button_at, icon_button_colored,
    icon_label_action, icon_label_button, icon_label_width, mirrored_icon_button_at, quiet_icon_button_at, selection_actions,
};

/// Everything that can be pressed shows the hand; what can't keeps the arrow.
fn pointing_hand(ui: &Ui, response: &Response) {
    if response.enabled() && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

/// The fill, ink and outline of a normal button in the state of `response`, for a control that
/// paints its own contents but has to read as one.
pub(super) fn normal_button_look(ui: &Ui, response: &Response) -> (egui::Color32, egui::Color32, egui::Stroke) {
    let tone::Look { fill, ink, stroke } = tone::look(ui, Some(response), tone::Tone::Normal);
    (fill, ink, stroke)
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
