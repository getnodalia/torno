//! Two pictures over each other, with a divider to wipe from one to the other.
use egui::{CursorIcon, FontId, Rangef, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_rect, publish_target};

/// `position` where the divider can still be reached: neither picture is ever wholly covered.
pub fn comparison_position(position: f32) -> f32 {
    if position.is_nan() || position.is_infinite() { 0.5 } else { position.clamp(0.05, 0.95) }
}

fn divider_x(canvas: Rect, position: f32) -> f32 {
    egui::lerp(canvas.x_range(), comparison_position(position))
}

/// The divider, `position` of the way across the canvas. While it is dragged the canvas must not
/// take the pointer.
pub fn comparison_divider(ui: &mut Ui, canvas: Rect, position: &mut f32, label: &str) -> Response {
    *position = comparison_position(*position);
    let reach = Rangef::point(divider_x(canvas, *position)).expand(Tokens::get().space_8);
    let rail = Rect::from_x_y_ranges(reach, canvas.y_range());
    let mut response = ui.interact(rail, ui.scope_id().with("comparison_divider"), Sense::drag());
    if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged()) {
        *position = comparison_position((pointer.x - canvas.left()) / canvas.width().max(1.0));
        response.mark_changed();
    }
    comparison_divider_chrome(ui, canvas, *position);
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, ui.is_enabled(), label));
    publish_target("render:compare:divider", rail);
    response.on_hover_cursor(CursorIcon::ResizeHorizontal)
}

/// The look of the divider: a line with a grip in the middle.
pub fn comparison_divider_chrome(ui: &Ui, canvas: Rect, position: f32) {
    let t = Tokens::get();
    let ink = TabAccent::current(ui.ctx()).ink;
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(canvas));
    let x = divider_x(canvas, position);
    painter.vline(x, canvas.y_range(), Stroke::new(t.space_2, ink));
    let grip = Rect::from_center_size(pos2(x, canvas.center().y), vec2(t.space_16, 2.0 * t.space_16));
    painter.rect_filled(grip, grip.width() / 2.0, ink);
    for step in [-1.0, 0.0, 1.0] {
        painter.circle_filled(grip.center() + vec2(0.0, step * t.space_6), t.space_2, t.panel);
    }
    publish_rect("render:compare:handle", grip);
}

/// The name of a picture, in the top corner of its side.
pub fn comparison_badge(ui: &mut Ui, bounds: Rect, label: &str, right: bool) {
    let t = Tokens::get();
    let words = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(t.font_label), t.form_ink);
    let room = bounds.shrink(t.space_8);
    let size = vec2((words.size().x + t.space_16).min(room.width().max(0.0)), t.control_height);
    let left = if right { room.right() - size.x } else { room.left() };
    let chip = Rect::from_min_size(pos2(left, room.top()), size);
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(bounds));
    painter.rect_filled(chip, t.control_radius, t.panel);
    let at = pos2(chip.left() + t.space_8, chip.center().y - words.size().y / 2.0);
    painter.with_clip_rect(chip.intersect(painter.clip_rect())).galley(at, words, t.form_ink);
    publish_rect(if right { "render:compare:right-label" } else { "render:compare:left-label" }, chip);
}
