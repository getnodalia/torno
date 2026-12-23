//! Drawing for the ribbon and the bars that go with it.
use crate::text::on_pixel;
use crate::type_face::RichTextExt as _;
use egui::{Color32, Galley, Painter, Pos2, Rect, RichText, TextStyle, TextWrapMode, Ui, Vec2, WidgetText, pos2};
use std::sync::Arc;

/// The chevron of a control that opens a menu.
pub fn dropdown_arrow(painter: &Painter, at: Pos2, ink: Color32) {
    const SIDE: f32 = 10.0;
    crate::dropdown_indicator(painter, Rect::from_center_size(at, Vec2::splat(SIDE)), ink);
}

/// A line of text with its middle at `at`.
pub fn text(ui: &Ui, at: Pos2, text: &str, size: f32, color: Color32, bold: bool) {
    let plain = RichText::new(text).size(size).color(color);
    let words = WidgetText::from(if bold { plain.semibold() } else { plain });
    let line = words.into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, TextStyle::Button);
    galley_at(ui, at, line, color);
}

/// Text already laid out with its middle at `at`.
pub fn galley_at(ui: &Ui, at: Pos2, galley: Arc<Galley>, color: Color32) {
    let corner = at - galley.size() / 2.0;
    ui.painter().galley(pos2(on_pixel(ui, corner.x), on_pixel(ui, corner.y)), galley, color);
}
