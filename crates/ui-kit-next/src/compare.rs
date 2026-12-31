// SPDX-License-Identifier: MIT OR Apache-2.0
//! The before/after slider over a rendered picture.

use egui::{Align2, CursorIcon, FontId, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::publish_target;

use crate::{style, text};

/// The divider's place, kept off the very edges; the middle for a number that is not one.
pub fn comparison_position(position: f32) -> f32 {
    if position.is_finite() { position.clamp(0.05, 0.95) } else { 0.5 }
}

fn divider_x(canvas: Rect, position: f32) -> f32 {
    canvas.left() + canvas.width() * comparison_position(position)
}

/// The invisible rail that drags the divider.
pub fn comparison_divider(ui: &mut Ui, canvas: Rect, position: &mut f32, label: &str) -> Response {
    let t = Tokens::get();
    let x = divider_x(canvas, *position);
    let rail = Rect::from_min_max(pos2(x - t.space_8, canvas.top()), pos2(x + t.space_8, canvas.bottom()));
    let rail = if rail.is_finite() { rail } else { Rect::from_min_size(ui.cursor().min, Vec2::ZERO) };
    let mut response = ui.interact(rail, ui.scope_id().with(("compare", label)), Sense::drag());
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
        && canvas.width() > 0.0
    {
        let next = comparison_position((pointer.x - canvas.left()) / canvas.width());
        if next != *position {
            *position = next;
            response.mark_changed();
        }
    }
    let value = f64::from(comparison_position(*position));
    response.widget_info(|| WidgetInfo::slider(true, value, label));
    publish_target("render:compare:divider", rail);
    comparison_divider_chrome(ui, canvas, *position);
    response.on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal)
}

/// The line and grip of the divider.
pub fn comparison_divider_chrome(ui: &Ui, canvas: Rect, position: f32) {
    if !canvas.is_finite() || !canvas.is_positive() {
        return;
    }
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx()).color;
    let x = divider_x(canvas, position);
    ui.painter().vline(x, canvas.y_range(), Stroke::new(t.space_2, accent));
    let grip = Rect::from_center_size(pos2(x, canvas.center().y), vec2(t.space_16, 2.0 * t.space_16));
    ui.painter().rect(grip, style::pill(grip.width()), accent, Stroke::NONE, StrokeKind::Inside);
    for step in [-1.0, 0.0, 1.0] {
        ui.painter().circle_filled(pos2(x, grip.center().y + step * t.space_6), t.space_2, t.panel);
    }
    publish_target("render:compare:handle", grip);
}

/// The name of one side, in a top corner.
pub fn comparison_badge(ui: &mut Ui, bounds: Rect, label: &str, right: bool) {
    if !bounds.is_finite() || !bounds.is_positive() {
        return;
    }
    let t = Tokens::get();
    let font = FontId::proportional(t.font_label);
    let room = crate::dimension(bounds.width() - 2.0 * t.space_8);
    let width = (text::width(ui, label, font.clone()) + t.space_16).min(room);
    let x = if right { bounds.right() - t.space_8 - width } else { bounds.left() + t.space_8 };
    let chip = Rect::from_min_size(pos2(x, bounds.top() + t.space_8), vec2(width, t.control_height));
    let response = ui.interact(chip, ui.scope_id().with(("compare-badge", right)), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
    ui.painter().rect_filled(chip, style::control_radius(&t), t.panel);
    ui.painter().with_clip_rect(chip.intersect(ui.clip_rect())).text(chip.center(), Align2::CENTER_CENTER, label, font, t.form_ink);
    publish_target(if right { "render:compare:right-label" } else { "render:compare:left-label" }, chip);
}
