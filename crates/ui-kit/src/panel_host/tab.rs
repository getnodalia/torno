//! The tabs of panels that share a place. They look like those of the documents.
use super::control::start_of;
use crate::text::paint_text;
use crate::{BackingTooltipExt as _, type_face};
use egui::{Color32, CursorIcon, FontId, Id, Rect, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};
use torno_theme::Tokens;

/// Paints a tab. `lit` is the one with the pointer or the keyboard, and `incoming` the one that a
/// drag would add.
#[allow(clippy::too_many_arguments)]
pub fn paint_panel_tab(ui: &Ui, bounds: Rect, label: &str, active: bool, lit: bool, incoming: bool, rtl: bool, label_opacity: f32) {
    let t = Tokens::get();
    let half = bounds.size() / 2.0;
    let chip = bounds.shrink2(vec2(1.0, t.space_4).min(half));
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(chip));
    let ground = match (active || incoming, lit) {
        (true, _) => t.app_bar_tab_active,
        (false, true) => t.app_bar_hover,
        (false, false) => Color32::TRANSPARENT,
    };
    painter.rect_filled(chip, t.radius_md, ground);
    if incoming {
        painter.rect_stroke(chip, t.radius_md, t.control_border_stroke(t.form_primary), StrokeKind::Inside);
    }
    let quiet = !(active || lit || incoming);
    let ink = t.app_bar_text.gamma_multiply(label_opacity * if quiet { 0.7 } else { 1.0 });
    let font = if active { type_face::semibold(t.font_button) } else { FontId::proportional(t.font_button) };
    let room = chip.shrink2(vec2(t.space_8.min(half.x), 0.0));
    paint_text(ui, start_of(&painter, room, label, &font, rtl), label, font, ink, false);
}

/// A tab, that can be dragged out.
#[allow(clippy::too_many_arguments)]
pub fn panel_tab(ui: &mut Ui, id: Id, bounds: Rect, label: &str, active: bool, enabled: bool, rtl: bool, label_opacity: f32) -> Response {
    let enabled = enabled && ui.is_enabled();
    let response = ui.interact(bounds, id, if enabled { Sense::click_and_drag() } else { Sense::hover() });
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let lit = enabled && (response.hovered() || response.has_focus());
    paint_panel_tab(ui, bounds, label, active, lit, false, rtl, label_opacity);
    let response = if enabled { response.on_hover_cursor(CursorIcon::Grab) } else { response };
    response.backing_on_hover_text(label)
}
