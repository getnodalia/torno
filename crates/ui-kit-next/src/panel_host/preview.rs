// SPDX-License-Identifier: MIT OR Apache-2.0
//! Non-interactive tooltip-layer overlays for panel dock targets, insertion bars, and drag badges.

use egui::{Align2, FontId, LayerId, Order, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use torno_theme::Tokens;

fn preview_painter(ui: &Ui, clip: Rect) -> Painter {
    ui.ctx().layer_painter(LayerId::new(Order::Tooltip, ui.scope_id().with("panel_preview"))).with_clip_rect(clip)
}

/// Paints a translucent dock-target preview box with an optional centered rejection/status pill.
pub fn panel_host_preview(ui: &Ui, bounds: Rect, valid: bool, reason: Option<&str>, opacity: f32) {
    let t = Tokens::get();
    let painter = preview_painter(ui, ui.clip_rect());
    let ink = if valid { t.form_primary } else { t.form_error };
    let base = t.control_border_stroke(ink);
    let line = Stroke::new(base.width, base.color.gamma_multiply(opacity));
    painter.rect(bounds, t.radius_md, ink.gamma_multiply(0.12 * opacity), line, StrokeKind::Inside);

    if let Some(text) = reason {
        let wrap_w = (bounds.width() - 2.0 * t.space_8).max(t.space_2);
        let galley = ui.painter().layout(text.to_owned(), FontId::proportional(t.font_small), t.form_ink, wrap_w);
        let clipped = preview_painter(ui, ui.clip_rect().intersect(bounds));
        let pill_size = galley.size() + 2.0 * vec2(t.space_8, t.space_4);
        let pill = Rect::from_center_size(bounds.center(), pill_size).intersect(bounds);
        clipped.rect_filled(pill, t.radius_sm, t.dialog_body.to_opaque());
        let text_pos = Align2::CENTER_CENTER.anchor_size(pill.center(), galley.size()).min;
        clipped.galley(text_pos, galley, t.form_ink);
    }
}

/// Paints an outline indicating a neighbouring panel that will resize or be removed on drop.
pub fn panel_host_neighbour_preview(ui: &Ui, bounds: Rect, removed: bool, opacity: f32) {
    let t = Tokens::get();
    let painter = preview_painter(ui, ui.clip_rect());
    let line = Stroke::new(1.0, t.form_primary.gamma_multiply(0.7 * opacity));
    painter.rect_stroke(bounds, t.radius_sm, line, StrokeKind::Inside);
    if removed {
        painter.line_segment([bounds.min, bounds.max], line);
    }
}

/// Paints a solid tab-insertion indicator bar at `bounds`.
pub fn panel_host_tab_insertion(ui: &Ui, bounds: Rect, opacity: f32) {
    let t = Tokens::get();
    let painter = preview_painter(ui, ui.clip_rect());
    painter.rect_filled(bounds, 0, t.form_primary.gamma_multiply(opacity));
}

/// Paints a single-line drag-title badge near `at`, clamped within `domain` without allocating layout.
pub fn panel_host_drag_title(ui: &Ui, title: &str, at: Pos2, domain: Rect, rtl: bool) {
    let room = ui.clip_rect().intersect(domain);
    if !room.is_finite() || !room.is_positive() || !at.is_finite() || !room.contains(at) {
        return;
    }

    let t = Tokens::get();
    let galley = ui.painter().layout_no_wrap(title.to_owned(), FontId::proportional(t.font_label), t.form_ink);
    let air = vec2(t.space_8, t.space_4).min(room.size() / 4.0);
    let size = (galley.size() + 2.0 * air).min(room.size());

    let (corner, side) = if rtl { (Align2::RIGHT_TOP, -t.space_12) } else { (Align2::LEFT_TOP, t.space_12) };
    let wanted = corner.anchor_size(at + vec2(side, t.space_12), size);
    let min = wanted.min.min(room.max - size).max(room.min);
    let badge = Rect::from_min_size(min, size);

    let painter = preview_painter(ui, room);
    painter.rect_filled(badge, t.radius_sm, t.dialog_body.to_opaque());
    painter.rect_stroke(badge, t.radius_sm, t.control_border_stroke(t.dialog_border), StrokeKind::Inside);

    let text_painter = preview_painter(ui, badge.intersect(room));
    let x = if rtl { badge.right() - air.x - galley.size().x } else { badge.left() + air.x };
    let y = badge.top() + air.y;
    text_painter.galley(pos2(x, y), galley, t.form_ink);
}
