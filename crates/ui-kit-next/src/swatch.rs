// SPDX-License-Identifier: MIT OR Apache-2.0
//! Colour samples that can be picked and dragged.

use egui::{Color32, CursorIcon, Id, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, vec2};
use torno_theme::Tokens;

use crate::{BackingTooltipExt as _, dimension, style};

/// The most columns a swatch grid makes, however wide it is.
const MAX_COLUMNS: usize = 64;

/// The fill of a sample: translucent colours sit on a chequer.
fn sample(painter: &Painter, rect: Rect, color: Color32, t: &Tokens) {
    if !color.is_opaque() {
        painter.rect_filled(rect, 0.0, Color32::WHITE);
        let cell = style::CHEQUER;
        // Samples are small; the bound keeps a hostile rect from making endless cells.
        let count = |side: f32| (dimension(side) / cell).ceil().min(64.0) as u32;
        for row in 0..count(rect.height()) {
            for column in (row % 2..count(rect.width())).step_by(2) {
                let min = rect.min + vec2(column as f32 * cell, row as f32 * cell);
                painter.rect_filled(Rect::from_min_size(min, Vec2::splat(cell)).intersect(rect), 0.0, Color32::LIGHT_GRAY);
            }
        }
    }
    painter.rect(rect, style::control_radius(t), color, Stroke::new(style::LINE, t.form_ink.gamma_multiply(style::SWATCH_EDGE)), StrokeKind::Inside);
}

/// A colour to pick, and to drag as `payload`.
pub fn color_swatch<T: Send + Sync + 'static>(ui: &mut Ui, id: Id, color: Color32, selected: bool, tip: &str, payload: T) -> Response {
    let t = Tokens::get();
    let side = t.control_height + t.space_6;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, tip));
    response.dnd_set_drag_payload(payload);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let inset = if selected { t.space_3 } else { t.space_2 };
        sample(painter, rect.shrink(inset), color, &t);
        if selected {
            painter.rect_stroke(rect, style::control_radius(&t), Stroke::new(t.space_2, t.form_primary), StrokeKind::Inside);
        }
        if response.has_focus() {
            painter.rect_stroke(rect, style::control_radius(&t), style::focus_ring(&t), StrokeKind::Outside);
        }
    }
    response.on_hover_cursor(CursorIcon::Grab).on_backed_text(tip)
}

/// As many columns as fit.
pub fn swatch_grid<T>(ui: &mut Ui, values: &[T], mut each: impl FnMut(&mut Ui, &T)) {
    let t = Tokens::get();
    let cell = t.control_height + t.space_6;
    let columns = (((dimension(ui.available_width()) + t.space_2) / (cell + t.space_2)) as usize).clamp(1, MAX_COLUMNS);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(t.space_2);
        for row in values.chunks(columns) {
            ui.horizontal(|ui| {
                for value in row {
                    each(ui, value);
                }
            });
        }
    });
}

/// A small sample to drag.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub fn color_thumbnail<T: Send + Sync + 'static>(ui: &mut Ui, id: Id, color: Color32, tip: &str, payload: T) -> Response {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(t.space_16), Sense::hover());
    let response = ui.interact(rect, id, Sense::drag());
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Image, enabled, tip));
    response.dnd_set_drag_payload(payload);
    if ui.is_rect_visible(rect) {
        sample(ui.painter(), rect, color, &t);
    }
    response.on_hover_cursor(CursorIcon::Grab).on_backed_text(tip)
}
