// SPDX-License-Identifier: MIT OR Apache-2.0
//! Workspace panel tab painting and interactive tab chips.

use egui::{Color32, CursorIcon, FontId, Id, Rect, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};
use torno_theme::Tokens;

use super::control::start_of;
use crate::{BackingTooltipExt as _, paint_text, type_face};

/// Paints a panel tab chip inside `bounds` (used for both live tabs and incoming drop previews).
#[allow(clippy::too_many_arguments, reason = "matches the public paint_panel_tab contract")]
pub fn paint_panel_tab(ui: &Ui, bounds: Rect, label: &str, active: bool, lit: bool, incoming: bool, rtl: bool, label_opacity: f32) {
    let t = Tokens::get();
    let half = bounds.size().max(egui::Vec2::ZERO) / 2.0;
    let chip = bounds.shrink2(vec2(1.0, t.space_4).min(half));
    let clip = ui.clip_rect().intersect(chip);
    let painter = ui.painter().with_clip_rect(clip);

    let fill = if active || incoming {
        t.app_bar_tab_active
    } else if lit {
        t.app_bar_hover
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(chip, t.radius_md, fill);
    }
    if incoming {
        painter.rect_stroke(chip, t.radius_md, t.control_border_stroke(t.form_primary), StrokeKind::Inside);
    }

    let dim = if !(active || lit || incoming) { 0.7 } else { 1.0 };
    let ink = t.app_bar_text.gamma_multiply(label_opacity * dim);
    let font = if active { type_face::semibold(t.font_button) } else { FontId::proportional(t.font_button) };

    let room = chip.shrink2(vec2(t.space_8.min(half.x), 0.0));
    let aligned = start_of(&painter, room, label, &font, rtl);
    paint_text(ui, aligned, label, font, ink, false);
}

/// Renders an interactive draggable panel tab chip.
#[allow(clippy::too_many_arguments, reason = "matches the public panel_tab contract")]
pub fn panel_tab(ui: &mut Ui, id: Id, bounds: Rect, label: &str, active: bool, enabled: bool, rtl: bool, label_opacity: f32) -> Response {
    let enabled = enabled && ui.is_enabled();
    let response = ui.interact(bounds, id, if enabled { Sense::click_and_drag() } else { Sense::hover() });
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

    let lit = enabled && (response.hovered() || response.has_focus());
    paint_panel_tab(ui, bounds, label, active, lit, false, rtl, label_opacity);

    let response = if enabled { response.on_hover_cursor(CursorIcon::Grab) } else { response };
    response.backing_on_hover_text(label)
}
