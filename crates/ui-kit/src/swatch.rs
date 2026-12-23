//! Samples of colour that can be dragged onto the model.
use crate::{BackingTooltipExt as _, dimension};
use egui::{Color32, CursorIcon, Id, Painter, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};
use torno_theme::Tokens;

/// The gap between two samples.
fn gap() -> f32 {
    Tokens::get().space_2
}

/// The room of a sample, with that of the ring of the one chosen.
fn side() -> f32 {
    let t = Tokens::get();
    t.control_height + t.space_6
}

/// A hair of the ink: a sample of the colour of the panel has to be seen.
pub(crate) fn sample_edge() -> Stroke {
    Stroke::new(1.0, Tokens::get().form_ink.gamma_multiply(0.15))
}

/// The chequered ground that tells a colour is not opaque.
fn chequer(painter: &Painter, rect: Rect) {
    const SQUARES: u8 = 6;
    let t = Tokens::get();
    let square = rect.size() / f32::from(SQUARES);
    for at in 0..SQUARES * SQUARES {
        let (row, column) = (at / SQUARES, at % SQUARES);
        if (row + column) % 2 == 0 {
            let corner = rect.min + vec2(f32::from(column), f32::from(row)) * square;
            painter.rect_filled(Rect::from_min_size(corner, square), 0.0, t.border);
        }
    }
}

/// A colour in use. Dragging it carries `payload`.
pub fn color_swatch<T: Send + Sync + 'static>(ui: &mut Ui, id: Id, color: Color32, selected: bool, tip: &str, payload: T) -> Response {
    let t = Tokens::get();
    let dragged = ui.dnd_drag_source(id, payload, |ui| {
        let (room, _) = ui.allocate_exact_size(Vec2::splat(side()), Sense::hover());
        if selected {
            ui.painter().rect_stroke(room, t.radius_lg, Stroke::new(t.space_2, t.form_primary), StrokeKind::Inside);
        }
        let sample = room.shrink(if selected { t.space_3 } else { t.space_2 });
        if color.a() < u8::MAX {
            ui.painter().rect_filled(sample, t.control_radius, t.control_fill);
            chequer(ui.painter(), sample.shrink(t.space_2));
        }
        ui.painter().rect(sample, t.control_radius, color, sample_edge(), StrokeKind::Inside);
    });
    ui.interact(dragged.response.rect, id.with("click"), Sense::click()).on_hover_cursor(CursorIcon::Grab).backing_on_hover_text(tip)
}

/// Lays samples in rows as wide as the room.
pub fn swatch_grid<T>(ui: &mut Ui, values: &[T], mut each: impl FnMut(&mut Ui, &T)) {
    /// More would be a line too long to look through.
    const MOST: f32 = 64.0;
    let columns = ((dimension(ui.available_width()) + gap()) / (side() + gap())).floor().clamp(1.0, MOST) as usize;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap());
        for line in values.chunks(columns) {
            ui.horizontal(|ui| line.iter().for_each(|value| each(ui, value)));
        }
    });
}

/// The colour of something in the library, in its row. Dragging it carries `payload`.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub fn color_thumbnail<T: Send + Sync + 'static>(ui: &mut Ui, id: Id, color: Color32, tip: &str, payload: T) -> Response {
    let t = Tokens::get();
    let dragged = ui.dnd_drag_source(id, payload, |ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(t.space_16), Sense::hover());
        ui.painter().rect(rect, t.radius_sm, color, sample_edge(), StrokeKind::Inside);
    });
    dragged.response.backing_on_hover_text(tip)
}
