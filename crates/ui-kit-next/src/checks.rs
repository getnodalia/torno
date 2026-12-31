// SPDX-License-Identifier: MIT OR Apache-2.0
//! Check boxes: the only control with an outline at rest.

use egui::{Color32, FontId, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextWrapMode, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;

use crate::widget::{self, focus_ring, hand};
use crate::{BackingTooltipExt as _, icons, settings_search, style};

/// The tick of a checked box, or the bar of a mixed one, inside `square`.
pub fn paint_check_glyph(painter: &Painter, square: Rect, mixed: bool, ink: Color32) {
    if !square.is_finite() || !square.is_positive() {
        return;
    }
    let snap_offset = |v: f32| (v * 2.0).round() / 2.0;
    let at = |x: f32, y: f32| pos2(square.left() + snap_offset(square.width() * x), square.top() + snap_offset(square.height() * y));
    let stroke = Stroke::new(Tokens::get().space_2, ink);
    if mixed {
        painter.line_segment([at(0.22, 0.5), at(0.78, 0.5)], stroke);
    } else {
        painter.add(Shape::line(vec![at(0.2, 0.52), at(0.42, 0.72), at(0.8, 0.3)], stroke));
    }
}

/// `rect` with its corner on a whole pixel.
fn snapped(ui: &Ui, min: Pos2, side: f32) -> Rect {
    let ppp = ui.ctx().pixels_per_point().max(0.1);
    let snap = |v: f32| (v * ppp).round() / ppp;
    Rect::from_min_size(pos2(snap(min.x), snap(min.y)), vec2(snap(side), snap(side)))
}

/// The pixel-snapped checkbox square centred at `center`.
pub fn box_at(ui: &Ui, center: Pos2) -> Rect {
    let side = Tokens::get().space_14;
    snapped(ui, pos2(center.x - side / 2.0, center.y - side / 2.0), side)
}

/// The box itself.
pub fn paint_box(ui: &Ui, square: Rect, response: &Response, checked: bool, mixed: bool) {
    let t = Tokens::get();
    let painter = ui.painter();
    let radius = egui::CornerRadius::same(t.radius_sm);
    let marked = checked || mixed;
    let enabled = response.enabled();
    let fill = match (marked, enabled) {
        (true, true) => t.accent,
        (true, false) => t.form_dim,
        (false, _) => t.input_fill(),
    };
    let stroke = if t.borders.bevel.is_none() && !marked {
        let edge = if enabled && response.hovered() { t.form_ink } else { t.form_dim };
        Stroke::new(style::LINE, edge)
    } else {
        Stroke::NONE
    };
    painter.rect(square, radius, fill, stroke, StrokeKind::Inside);
    if let Some(bevel) = t.borders.bevel {
        bevel.paint(painter, square, t.radius_sm, true, enabled);
    }
    if marked {
        paint_check_glyph(painter, square, mixed, widget::readable(&t, fill, t.on_accent));
    }
}

fn check(ui: &mut Ui, label: &str, icon: Option<&str>, value: &mut bool, mixed: bool) -> Response {
    let name = widget::name_of(ui, label);
    if widget::left_out(ui, &[label, &name]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let side = t.space_14;
    let gap = t.space_6;
    let icon_side = t.space_16;
    let least = t.form_checkbox_height;
    let icon_room = icon.map_or(0.0, |_| icon_side + gap);
    let words_room = (widget::available(ui) - side - gap - icon_room).max(0.0);
    let font = FontId::proportional(t.font_label);
    let enabled = ui.is_enabled();
    let ink = if enabled { t.form_ink } else { t.form_dim };
    let words = (!label.is_empty()).then(|| {
        if ui.style().wrap_mode == Some(TextWrapMode::Wrap) {
            widget::wrapped(ui, label, font.clone(), ink, words_room)
        } else {
            widget::line(ui, label, font.clone(), ink, words_room)
        }
    });
    let words_size = words.as_ref().map_or(egui::Vec2::ZERO, |g| g.size());
    let gap_before_words = if words.is_some() { gap } else { 0.0 };
    let width = (side + icon_room + gap_before_words + words_size.x).max(least).min(widget::available(ui));
    let height = words_size.y.max(side).max(least);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let mut response = hand(response);
    if response.clicked() {
        *value = mixed || !*value;
        response.mark_changed();
    }
    if ui.is_visible() {
        let square = snapped(ui, pos2(rect.left(), rect.center().y - side / 2.0), side);
        paint_box(ui, square, &response, *value, mixed);
        focus_ring(ui.painter(), square.expand(style::RING), style::control_radius(&t), &response, &t);
        let mut x = square.right() + gap;
        if let Some(icon) = icon {
            let at = Rect::from_min_size(pos2(x, rect.center().y - icon_side / 2.0), vec2(icon_side, icon_side));
            icons::paint_icon(ui.painter(), at, icon, if enabled { 1.0 } else { 0.4 });
            x += icon_side + gap;
        }
        if let Some(galley) = words {
            ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
        }
    }
    let on = *value;
    response.widget_info(|| {
        if mixed { WidgetInfo::labeled(Role::CheckBox, enabled, &name) } else { WidgetInfo::selected(Role::CheckBox, enabled, on, &name) }
    });
    widget::publish_value(ui, &response);
    widget::remember(ui, label, rect);
    response
}

/// A box with its words; the whole row is the target. The label is shown as given.
pub fn checkbox(ui: &mut Ui, label: &str, value: &mut bool) -> Response {
    check(ui, label, None, value, false)
}

pub fn checkbox_icon(ui: &mut Ui, label: &str, icon: &str, value: &mut bool) -> Response {
    check(ui, label, Some(icon), value, false)
}

/// A box over several values that differ while `mixed`: a click then turns all of them on.
pub fn checkbox_indeterminate(ui: &mut Ui, label: &str, value: &mut bool, mixed: bool) -> Response {
    check(ui, label, None, value, mixed)
}

/// The box alone in `rect`; `label` is its name and tooltip.
pub fn checkbox_at(ui: &mut Ui, rect: Rect, label: &str, value: &mut bool) -> Response {
    if widget::left_out(ui, &[label]) || !rect.is_finite() {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let id = ui.scope_id().with(("check-at", label));
    let mut response = hand(ui.interact(rect, id, Sense::click()));
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let side = t.space_14.min(rect.width()).min(rect.height()).max(0.0);
        let square = snapped(ui, rect.center() - vec2(side, side) / 2.0, side);
        paint_box(ui, square, &response, *value, false);
        focus_ring(ui.painter(), rect, style::control_radius(&t), &response, &t);
    }
    let (enabled, on) = (response.enabled(), *value);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, label));
    widget::publish_value(ui, &response);
    widget::remember(ui, label, rect);
    response.on_backed_text(label.to_owned())
}
