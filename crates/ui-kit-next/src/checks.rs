// SPDX-License-Identifier: MIT OR Apache-2.0
//! Check boxes: the only control with an outline at rest.

use egui::{Color32, FontId, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextWrapMode, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;

use crate::preferences::page_card::{self, Place};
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

/// The size of a settings card's switch.
pub(crate) fn switch_size(t: &Tokens) -> egui::Vec2 {
    vec2(t.space_24 + t.space_10, t.space_16 + t.space_4)
}

/// A switch filling `track`.
pub(crate) fn paint_switch(ui: &Ui, track: Rect, response: &Response, on: bool, mixed: bool) {
    let t = Tokens::get();
    let painter = ui.painter();
    let round = style::pill(track.height());
    let how = ui.ctx().animate_bool_responsive(response.id.with("switch"), on);
    let (off, live) = (widget::mix(t.dialog_body, t.form_ink, 0.22), t.form_primary_fill);
    let fill = if response.enabled() { widget::mix(off, live, how) } else { widget::mix(t.dialog_body, t.form_ink, 0.14) };
    painter.rect_filled(track, round, fill);
    let inset = t.space_2 + style::LINE;
    let radius = (track.height() / 2.0 - inset).max(0.0);
    let ends = (track.left() + inset + radius, track.right() - inset - radius);
    let at = if mixed { 0.5 } else { how };
    let knob = if response.enabled() { t.figure_white } else { t.dialog_body };
    painter.circle_filled(pos2(ends.0 + (ends.1 - ends.0) * at, track.center().y), radius, knob);
    focus_ring(painter, track.expand(style::RING), round, response, &t);
}

/// A check box that is a row of a settings card: the words at the left, a switch at the right,
/// and the whole row to click. In a horizontal row it leaves room for a help icon.
fn card_check(ui: &mut Ui, label: &str, name: &str, icon: Option<&str>, value: &mut bool, mixed: bool, place: &Place) -> Response {
    let t = Tokens::get();
    page_card::rule(ui, place);
    let sideways = ui.layout().is_horizontal();
    let track = switch_size(&t);
    let icon_room = icon.map_or(0.0, |_| t.space_16 + t.space_6);
    let help_room = if sideways { style::ICON + ui.spacing().item_spacing.x } else { 0.0 };
    let room = crate::dimension(place.right - place.left - track.x - t.space_16 - icon_room - help_room);
    let enabled = ui.is_enabled();
    let ink = if enabled { t.form_ink } else { t.form_dim };
    let words = widget::wrapped(ui, label, FontId::proportional(t.font_label), ink, room);
    let height = words.size().y.max(crate::row_height());
    let width = if sideways { icon_room + words.size().x } else { place.right - place.left };
    let (slot, spot) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let row = Rect::from_x_y_ranges(place.left..=place.right, slot.y_range());
    let mut response = hand(ui.interact(row, spot.id.with("row"), Sense::click()));
    if response.clicked() {
        *value = mixed || !*value;
        response.mark_changed();
    }
    if ui.is_rect_visible(row) {
        let mut x = row.left();
        if let Some(icon) = icon {
            let at = Rect::from_min_size(pos2(x, row.center().y - t.space_8), vec2(t.space_16, t.space_16));
            icons::paint_icon(ui.painter(), at, icon, if enabled { 1.0 } else { 0.4 });
            x += icon_room;
        }
        ui.painter().galley(pos2(x, row.center().y - words.size().y / 2.0), words, ink);
        let at = Rect::from_min_size(pos2(row.right() - track.x, row.center().y - track.y / 2.0), track);
        paint_switch(ui, at, &response, *value, mixed);
    }
    let on = *value;
    response.widget_info(|| {
        if mixed { WidgetInfo::labeled(Role::CheckBox, enabled, name) } else { WidgetInfo::selected(Role::CheckBox, enabled, on, name) }
    });
    widget::publish_value(ui, &response);
    widget::remember(ui, label, row);
    response
}

fn check(ui: &mut Ui, label: &str, icon: Option<&str>, value: &mut bool, mixed: bool) -> Response {
    let name = widget::name_of(ui, label);
    if widget::left_out(ui, &[label, &name]) {
        return settings_search::hidden_response(ui);
    }
    if !label.is_empty()
        && let Some(place) = page_card::across(ui)
    {
        return card_check(ui, label, &name, icon, value, mixed, &place);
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

/// A setting that is on or off, with a help icon after its words.
pub fn settings_check(ui: &mut Ui, label: &str, value: &mut bool, help: &str) -> Response {
    // Among search results there is no help beside it, and one left out takes no row.
    if settings_search::suppress_chrome(ui) {
        return checkbox(ui, label, value);
    }
    ui.horizontal_top(|ui| {
        let t = Tokens::get();
        ui.spacing_mut().item_spacing.x = t.space_6;
        let quiet = help.is_empty();
        let help_room = if quiet { 0.0 } else { style::ICON + t.space_6 };
        let response = if page_card::across(ui).is_some() {
            checkbox(ui, label, value)
        } else {
            let words = widget::unwrapped(ui, label, FontId::proportional(t.font_label), t.form_ink).size().x.ceil();
            let width = (words + t.space_14 + t.space_6).min(crate::dimension(widget::available(ui) - help_room));
            ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| checkbox(ui, label, value)).inner
        };
        if !quiet && response.rect.is_positive() {
            crate::help_icon(ui, help);
        }
        response
    })
    .inner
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
