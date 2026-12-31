// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lists of problems and the pieces their entries are made of.

use egui::{Align, FontId, Frame, Layout, Rect, Response, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect, publish_target};

use crate::widget;
use crate::{BackingTooltipExt as _, dashed_line, dimension, row_height, style, type_face};

/// A tinted ground around `add`.
fn tinted<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let t = Tokens::get();
    let shown = Frame::new().fill(style::surface(&t)).corner_radius(style::control_radius(&t)).inner_margin(t.space_6).show(ui, |ui| {
        ui.set_width(widget::available(ui));
        add(ui)
    });
    (shown.inner, shown.response.rect)
}

/// The tint of a list, without the scrolling.
pub fn list_frame<R>(ui: &mut Ui, key: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (inner, rect) = tinted(ui, add);
    if ui.is_visible() {
        publish_rect(&format!("dialog:list:{key}"), rect);
    }
    inner
}

/// A list frame with an explicit fill colour and vertical inner padding.
pub fn list_frame_filled<R>(ui: &mut Ui, key: &str, fill: egui::Color32, vertical: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let pad_x = t.space_6.round().clamp(0.0, f32::from(i8::MAX)) as i8;
    let pad_y = dimension(vertical).round().clamp(0.0, f32::from(i8::MAX)) as i8;
    let shown = Frame::new().fill(fill).corner_radius(style::control_radius(&t)).inner_margin(egui::Margin::symmetric(pad_x, pad_y)).show(ui, |ui| {
        ui.set_width(widget::available(ui));
        add(ui)
    });
    if ui.is_visible() {
        publish_rect(&format!("dialog:list:{key}"), shown.response.rect);
    }
    shown.inner
}

/// A tinted list that scrolls above `height`.
pub fn report_list<R>(ui: &mut Ui, key: &str, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (output, rect) =
        tinted(ui, |ui| ScrollArea::vertical().id_salt(("report-list", key)).max_height(dimension(height)).auto_shrink([false, true]).show(ui, add));
    if ui.is_visible() {
        publish_rect(&format!("dialog:list:{key}"), rect);
        publish_rect(&format!("dialog:list:{key}:viewport"), output.inner_rect);
        publish_count(&format!("dialog:list:{key}:content_width"), f64::from(output.content_size.x));
    }
    output.inner
}

/// A hairline across the whole of a list.
pub fn report_divider(ui: &mut Ui, key: &str) {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(widget::available(ui), style::LINE), Sense::hover());
    if ui.is_rect_visible(rect) {
        t.secondary_hline(ui.painter(), rect.x_range(), rect.center().y, t.dialog_rule);
    }
    if ui.is_visible() {
        publish_rect(&format!("dialog:divider:{key}"), rect);
    }
}

/// A file path in a chip, with what can be done with it at the right.
pub fn path_chip(ui: &mut Ui, path: &str, actions: impl FnOnce(&mut Ui)) {
    let t = Tokens::get();
    let width = widget::available(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, row_height() + t.space_4), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, style::control_radius(&t), style::surface(&t));
    }
    let mut side = ui.new_child(
        UiBuilder::new().id_salt(("path", path)).max_rect(rect.shrink2(vec2(t.space_6, 0.0))).layout(Layout::right_to_left(Align::Center)),
    );
    actions(&mut side);
    let end = if side.min_rect().width() > 0.0 { side.min_rect().left() - t.space_6 } else { rect.right() - t.space_6 };
    let words = Rect::from_min_max(pos2(rect.left() + t.space_8, rect.top()), pos2(end.max(rect.left() + t.space_8), rect.bottom()));
    let galley = widget::line(ui, path, FontId::monospace(t.font_small), t.form_ink, words.width());
    widget::paint_left(ui.painter(), words, galley, t.form_ink);
    let response = ui.interact(words, ui.make_persistent_id(("path-words", path)), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, path));
    response.on_backed_text(path.to_owned());
    if ui.is_visible() {
        publish_target(&format!("dialog:cell:{path}"), rect);
    }
}

/// The head of one entry: its kind, how many times it happened, when, and what can be done.
pub fn report_header(ui: &mut Ui, kind: &str, count: u64, time: &str, name: &str, actions: impl FnOnce(&mut Ui)) {
    let t = Tokens::get();
    let width = widget::available(ui);
    let height = 2.0 * row_height();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let top = Rect::from_min_size(rect.min, vec2(width, height / 2.0));
    let under = Rect::from_min_max(pos2(rect.left(), top.bottom()), rect.max);
    let mut side = ui.new_child(UiBuilder::new().id_salt(("report", name)).max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    actions(&mut side);
    let end = if side.min_rect().width() > 0.0 { side.min_rect().left() - t.space_6 } else { rect.right() };
    let room = (end - rect.left()).max(0.0);

    let pill = (count > 1).then(|| widget::unwrapped(ui, &format!("×{count}"), type_face::medium(t.font_badge), t.form_dim));
    let pill_width = pill.as_ref().map_or(0.0, |g| g.size().x + 2.0 * t.space_6);
    let title = widget::line(ui, kind, type_face::semibold(t.font_label), t.form_ink, (room - pill_width - t.space_8).max(0.0));
    let title_width = title.size().x;
    let when = widget::line(ui, time, FontId::proportional(t.font_small), t.form_dim, room);
    if ui.is_rect_visible(rect) {
        widget::paint_left(ui.painter(), top, title, t.form_ink);
        widget::paint_left(ui.painter(), under, when, t.form_dim);
        if let Some(galley) = pill {
            let at = Rect::from_min_size(
                pos2(rect.left() + title_width + t.space_8, top.center().y - galley.size().y / 2.0 - 1.0),
                vec2(pill_width, galley.size().y + t.space_2),
            );
            ui.painter().rect_filled(at, style::pill(at.height()), style::surface(&t));
            widget::paint_centred(ui.painter(), at, galley, t.form_dim);
        }
    }
    let words = Rect::from_min_max(rect.min, pos2(end.max(rect.left()), rect.bottom()));
    let response: Response = ui.interact(words, ui.make_persistent_id(("report-words", name)), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, name));
    response.on_backed_text(name.to_owned());
    if ui.is_visible() {
        publish_target(&format!("dialog:cell:{name}"), words);
    }
}

/// A dashed box that says there is nothing here.
pub fn empty_box(ui: &mut Ui, key: &str, message: &str) {
    let t = Tokens::get();
    let width = widget::available(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 3.0 * row_height()), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, message));
    if ui.is_rect_visible(rect) {
        let inner = rect.shrink(style::LINE);
        let radius = f32::from(t.control_radius).min(inner.height() / 2.0).min(inner.width() / 2.0).max(0.0);
        let mut outline = Vec::new();
        // Each corner as a short arc, clockwise from the top left.
        for (center, from) in [
            (pos2(inner.left() + radius, inner.top() + radius), 2.0_f32),
            (pos2(inner.right() - radius, inner.top() + radius), 3.0),
            (pos2(inner.right() - radius, inner.bottom() - radius), 0.0),
            (pos2(inner.left() + radius, inner.bottom() - radius), 1.0),
        ] {
            for step in 0..=4u8 {
                let angle = (from + f32::from(step) / 4.0) * std::f32::consts::FRAC_PI_2;
                outline.push(center + radius * vec2(angle.cos(), angle.sin()));
            }
        }
        if let Some(first) = outline.first().copied() {
            outline.push(first);
        }
        let stroke = Stroke::new(style::LINE, t.control_border);
        ui.painter().extend(dashed_line(&outline, ui.clip_rect(), stroke, t.space_4, t.space_4));
        let galley = widget::wrapped(ui, message, FontId::proportional(t.font_label), t.form_dim, (rect.width() - 2.0 * t.space_8).max(0.0));
        ui.painter_at(rect).galley(rect.center() - galley.size() / 2.0, galley, t.form_dim);
    }
    if ui.is_visible() {
        publish_rect(&format!("dialog:empty:{key}"), rect);
    }
}
