//! The few ribbon drawing helpers the application bar's workspace switcher shares with the
//! ribbon row.

use crate::type_face::RichTextExt as _;
use egui::{Color32, Pos2, Rect, pos2, vec2};

/// The dropdown chevron every ribbon menu shares.
pub fn dropdown_arrow(painter: &egui::Painter, at: Pos2, ink: Color32) {
    crate::dropdown_indicator(painter, Rect::from_center_size(at, vec2(10.0, 10.0)), ink);
}

/// A centred single line of ribbon text at `at`, on whole pixels.
pub fn text(ui: &egui::Ui, at: Pos2, text: &str, size: f32, color: Color32, bold: bool) {
    let text = egui::RichText::new(text).size(size).color(color);
    let text = if bold { text.semibold() } else { text };
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    galley_at(ui, at, galley, color);
}

/// `galley` centred at `at`, on whole pixels.
pub fn galley_at(ui: &egui::Ui, at: Pos2, galley: std::sync::Arc<egui::Galley>, color: Color32) {
    let origin = at - galley.size() / 2.0;
    let ppp = ui.ctx().pixels_per_point().max(0.5);
    let origin = pos2((origin.x * ppp).round() / ppp, (origin.y * ppp).round() / ppp);
    ui.painter().galley(origin, galley, color);
}
