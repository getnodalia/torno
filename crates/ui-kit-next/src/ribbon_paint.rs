// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pixel-snapped text and dropdown indicator painters shared by the ribbon and workspace switcher.

use std::sync::Arc;

use egui::{Color32, Galley, Painter, Pos2, Rect, RichText, TextStyle, TextWrapMode, Ui, Vec2, WidgetText, pos2};

use crate::disclosure::dropdown_indicator;
use crate::text::on_pixel;
use crate::type_face::RichTextExt as _;

/// Paints a 10×10 dropdown chevron centered at `at`.
pub fn dropdown_arrow(painter: &Painter, at: Pos2, ink: Color32) {
    dropdown_indicator(painter, Rect::from_center_size(at, Vec2::splat(10.0)), ink);
}

/// Lays out `text` at `size` (using semibold when `bold` is true) and paints it pixel-snapped around `at`.
pub fn text(ui: &Ui, at: Pos2, text: &str, size: f32, color: Color32, bold: bool) {
    let mut rich = RichText::new(text).size(size).color(color);
    if bold {
        rich = rich.semibold();
    }
    let galley = WidgetText::from(rich).into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, TextStyle::Button);
    galley_at(ui, at, galley, color);
}

/// Paints `galley` centered on `at` with both corner coordinates snapped to physical pixels.
pub fn galley_at(ui: &Ui, at: Pos2, galley: Arc<Galley>, color: Color32) {
    let corner = at - galley.size() / 2.0;
    let snapped = pos2(on_pixel(ui, corner.x), on_pixel(ui, corner.y));
    ui.painter().galley(snapped, galley, color);
}
