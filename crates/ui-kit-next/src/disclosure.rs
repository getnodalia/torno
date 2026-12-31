// SPDX-License-Identifier: MIT OR Apache-2.0
//! The chevrons that open and close things. The only disclosure painter of the kit.

use egui::{Color32, CursorIcon, Painter, Pos2, Rect, Response, Role, Sense, StrokeKind, Ui, Vec2, WidgetInfo, vec2};
use torno_theme::Tokens;

use crate::{BackingTooltipExt as _, icons, style};

fn chevron(center: Pos2) -> Rect {
    Rect::from_center_size(center, Vec2::splat(Tokens::get().form_section_icon_size))
}

/// Down when open, right when closed.
pub fn disclosure(painter: &Painter, center: Pos2, open: bool, ink: Color32) {
    let name = if open { "disclosure_open" } else { "disclosure_closed" };
    icons::paint_ink(painter, chevron(center), name, ink);
}

pub fn disclosure_up(painter: &Painter, center: Pos2, ink: Color32) {
    icons::paint_ink_flipped(painter, chevron(center), "disclosure_open", ink);
}

pub fn dropdown_indicator(painter: &Painter, rect: Rect, ink: Color32) {
    icons::paint_ink(painter, rect, "chevron", ink);
}

pub fn disclosure_button_at(ui: &mut Ui, rect: Rect, open: bool, label: &str) -> Response {
    let t = Tokens::get();
    let id = ui.scope_id().with(("disclosure", label));
    let response = ui.interact(rect, id, Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, enabled, open, label));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(open));
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter().rect_filled(rect, style::control_radius(&t), t.hover);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(rect, style::control_radius(&t), style::focus_ring(&t), StrokeKind::Inside);
        }
        let ink = if response.hovered() || response.has_focus() { t.form_ink } else { t.form_dim };
        disclosure(ui.painter(), rect.center(), open, ink);
    }
    response.on_hover_cursor(CursorIcon::PointingHand).on_backed_text(label)
}

/// A square chevron beside a side strip; flipped when the strip is collapsed, with its name then.
pub fn strip_toggle(ui: &mut Ui, expanded: bool, label: &str) -> Response {
    let t = Tokens::get();
    let galley = (!expanded).then(|| ui.painter().layout_no_wrap(label.to_owned(), egui::FontId::proportional(t.font_label), t.form_dim));
    let height = match &galley {
        Some(g) => t.control_height + t.space_6 + g.size().x + t.space_4,
        None => t.control_height,
    };
    let (rect, response) = ui.allocate_exact_size(vec2(t.control_height, height), Sense::click());
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, expanded, label));
    if ui.is_rect_visible(rect) {
        let top = egui::Rect::from_min_size(rect.min, vec2(t.control_height, t.control_height));
        if response.hovered() {
            ui.painter().rect_filled(rect, style::control_radius(&t), t.hover);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(rect, style::control_radius(&t), style::focus_ring(&t), StrokeKind::Inside);
        }
        let ink = if response.hovered() || response.has_focus() { t.form_ink } else { t.form_dim };
        if let Some(galley) = galley {
            disclosure_up(ui.painter(), top.center(), ink);
            let at = egui::pos2(top.center().x + galley.size().y / 2.0, top.bottom() + t.space_6);
            let mut shape = egui::epaint::TextShape::new(at, galley, t.form_dim);
            shape.angle = std::f32::consts::FRAC_PI_2;
            ui.painter().add(shape);
        } else {
            disclosure(ui.painter(), top.center(), true, ink);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand).on_backed_text(label)
}
