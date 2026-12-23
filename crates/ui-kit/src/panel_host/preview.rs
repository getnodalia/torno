//! Where a dragged panel would go. All of it is painted over the window and takes no pointer.
use egui::{Align2, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, vec2};
use torno_theme::Tokens;

fn over(ui: &Ui, clip: Rect) -> Painter {
    let layer: Id = ui.scope_id().with("panel_preview");
    ui.ctx().layer_painter(LayerId::new(Order::Tooltip, layer)).with_clip_rect(clip)
}

/// The place for the panel, or why it can't go there.
pub fn panel_host_preview(ui: &Ui, bounds: Rect, valid: bool, reason: Option<&str>, opacity: f32) {
    let t = Tokens::get();
    let painter = over(ui, ui.clip_rect());
    let ink = if valid { t.form_primary } else { t.form_error };
    let line = t.control_border_stroke(ink);
    let line = Stroke::new(line.width, line.color.gamma_multiply(opacity));
    painter.rect(bounds, t.radius_md, ink.gamma_multiply(0.12 * opacity), line, StrokeKind::Inside);
    let Some(reason) = reason else { return };
    let width = (bounds.width() - 2.0 * t.space_8).max(t.space_2);
    let reason = painter.layout(reason.to_owned(), FontId::proportional(t.font_small), t.form_ink, width);
    // On its own ground: what is under the preview is still seen.
    let painter = painter.with_clip_rect(ui.clip_rect().intersect(bounds));
    let ground = Align2::CENTER_CENTER.align_size_within_rect(reason.size() + 2.0 * vec2(t.space_8, t.space_4), bounds);
    painter.rect_filled(ground.intersect(bounds), t.radius_sm, t.dialog_body.to_opaque());
    painter.galley(Align2::CENTER_CENTER.align_size_within_rect(reason.size(), bounds).min, reason, t.form_ink);
}

/// What another panel would become. One that is `removed` is crossed out.
pub fn panel_host_neighbour_preview(ui: &Ui, bounds: Rect, removed: bool, opacity: f32) {
    let t = Tokens::get();
    let painter = over(ui, ui.clip_rect());
    let line = Stroke::new(1.0, t.form_primary.gamma_multiply(0.7 * opacity));
    painter.rect_stroke(bounds, t.radius_sm, line, StrokeKind::Inside);
    if removed {
        painter.line_segment([bounds.min, bounds.max], line);
    }
}

/// The line between two tabs where the panel would go.
pub fn panel_host_tab_insertion(ui: &Ui, bounds: Rect, opacity: f32) {
    over(ui, ui.clip_rect()).rect_filled(bounds, 0, Tokens::get().form_primary.gamma_multiply(opacity));
}

/// The name of the panel beside the pointer, inside `domain`.
pub fn panel_host_drag_title(ui: &Ui, title: &str, at: Pos2, domain: Rect, rtl: bool) {
    let room = ui.clip_rect().intersect(domain);
    if !room.is_finite() || !room.is_positive() || !at.is_finite() || !room.contains(at) {
        return;
    }
    let t = Tokens::get();
    let painter = over(ui, room);
    let title = painter.layout_no_wrap(title.to_owned(), FontId::proportional(t.font_label), t.form_ink);
    let air = vec2(t.space_8, t.space_4).min(room.size() / 4.0);
    let size = (title.size() + 2.0 * air).min(room.size());
    // Below the pointer, on the side the text goes to.
    let (corner, side) = if rtl { (Align2::RIGHT_TOP, -t.space_12) } else { (Align2::LEFT_TOP, t.space_12) };
    let wanted = corner.anchor_size(at + vec2(side, t.space_12), size);
    let badge = Rect::from_min_size(wanted.min.min(room.max - size).max(room.min), size);
    painter.rect_filled(badge, t.radius_sm, t.dialog_body.to_opaque());
    painter.rect_stroke(badge, t.radius_sm, t.control_border_stroke(t.dialog_border), StrokeKind::Inside);
    // A name that does not fit is cut at its end.
    let start = if rtl { badge.right() - air.x - title.size().x } else { badge.left() + air.x };
    painter.with_clip_rect(badge.intersect(room)).galley(Pos2::new(start, badge.top() + air.y), title, t.form_ink);
}
