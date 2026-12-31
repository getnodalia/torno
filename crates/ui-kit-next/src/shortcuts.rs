// SPDX-License-Identifier: MIT OR Apache-2.0
//! Keyboard shortcuts as key caps, and the search box.

use egui::{CornerRadius, FontId, Id, Rect, Response, Role, Sense, TextEdit, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

use crate::icons::paint_ink;
use crate::widget;
use crate::{BackingTooltipExt as _, row_height, style, text_menu, type_face, value_focus};

/// The keys of a chord such as `Ctrl+Shift+K`; a trailing `+` is the plus key.
fn keys(chord: &str) -> Vec<&str> {
    let (head, plus) = match chord.strip_suffix('+') {
        Some(head) => (head.strip_suffix('+').unwrap_or(head), true),
        None => (chord, false),
    };
    let mut keys: Vec<&str> = head.split('+').filter(|key| !key.is_empty()).collect();
    if plus {
        keys.push("+");
    }
    keys
}

fn cap_font() -> FontId {
    type_face::medium(Tokens::get().font_small)
}

fn cap_width(ui: &Ui, key: &str) -> f32 {
    let t = Tokens::get();
    (widget::unwrapped(ui, key, cap_font(), t.form_ink).size().x + 2.0 * t.space_6).max(t.space_24).ceil()
}

fn cap_height() -> f32 {
    let t = Tokens::get();
    t.control_height - t.space_8
}

fn paint_cap(ui: &Ui, rect: Rect, key: &str) {
    let t = Tokens::get();
    let radius = style::control_radius(&t);
    ui.painter().rect_filled(rect, radius, style::surface(&t));
    ui.painter().rect_stroke(rect, radius, t.control_border_stroke(t.control_border), egui::StrokeKind::Inside);
    let galley = widget::unwrapped(ui, key, cap_font(), t.form_ink);
    widget::paint_centred(ui.painter(), rect, galley, t.form_ink);
}

/// The width [`shortcut_binding`] takes.
pub fn shortcut_binding_width(ui: &Ui, chord: &str, unassigned: &str) -> f32 {
    let t = Tokens::get();
    let keys = keys(chord);
    if keys.is_empty() {
        return widget::unwrapped(ui, unassigned, FontId::proportional(t.font_small), t.form_dim).size().x.ceil();
    }
    let gaps = t.space_4 * (keys.len() - 1) as f32;
    keys.iter().map(|key| cap_width(ui, key)).sum::<f32>() + gaps
}

/// The keys of a chord as caps, or `unassigned`. An editable one is a button.
pub fn shortcut_binding(ui: &mut Ui, chord: &str, unassigned: &str, editable: bool) -> Response {
    let t = Tokens::get();
    let width = shortcut_binding_width(ui, chord, unassigned);
    let sense = if editable { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, cap_height()), sense);
    let response = if editable { widget::hand(response) } else { response };
    if editable && response.clicked() {
        response.request_focus();
    }
    let spoken = if chord.is_empty() { unassigned } else { chord };
    let role = if editable { Role::Button } else { Role::Label };
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(role, enabled, spoken));
    if ui.is_rect_visible(rect) {
        let keys = keys(chord);
        if keys.is_empty() {
            let galley = widget::unwrapped(ui, unassigned, FontId::proportional(t.font_small), t.form_dim);
            widget::paint_left(ui.painter(), rect, galley, t.form_dim);
        }
        let mut left = rect.left();
        for key in keys {
            let width = cap_width(ui, key);
            paint_cap(ui, Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height())), key);
            left += width + t.space_4;
        }
        if editable {
            widget::focus_ring(ui.painter(), rect, style::control_radius(&t), &response, &t);
        }
    }
    response
}

/// How `key` is written here.
pub fn chord_label(key: &str) -> String {
    chord_label_for_platform(key, cfg!(target_os = "macos"))
}

/// [`chord_label`] for a named platform.
pub fn chord_label_for_platform(key: &str, mac: bool) -> String {
    if !mac {
        return key.to_owned();
    }
    let keeps_control = key.starts_with("Ctrl+Cmd+");
    let parts: Vec<&str> = key
        .split('+')
        .map(|part| match part {
            "Alt" => "Option",
            "Ctrl" if !keeps_control => "Cmd",
            other => other,
        })
        .collect();
    parts.join("+")
}

/// A filled box with a magnifier, for one line of search.
pub struct SearchBox {
    pub magnifier: Option<Response>,
    rect: Rect,
    id: Id,
}

impl SearchBox {
    /// Draws the box in `rect` for the editor `id`. With `end` the magnifier is a button named
    /// by it.
    pub fn frame(ui: &mut Ui, rect: Rect, id: Id, radius: impl Into<CornerRadius>, end: Option<&str>, prefix: &str) -> Self {
        let t = Tokens::get();
        let radius = radius.into();
        let background = ui.interact(rect, id.with("frame"), Sense::CLICK);
        if background.clicked() {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let visible = ui.is_rect_visible(rect);
        if visible {
            ui.painter().rect_filled(rect, radius, t.input_fill());
            if ui.memory(|memory| memory.has_focus(id)) {
                ui.painter().rect_stroke(rect, radius, style::focus_ring(&t), egui::StrokeKind::Inside);
            }
        }
        let side = style::ICON.min(rect.height());
        let square = Rect::from_min_size(pos2(rect.left() + t.space_8, rect.center().y - side / 2.0), vec2(side, side));
        let magnifier = end.map(|name| {
            let response = widget::hand(ui.interact(square, id.with("magnifier"), Sense::click()));
            let enabled = response.enabled();
            response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
            if visible {
                widget::focus_ring(ui.painter(), square, style::control_radius(&t), &response, &t);
            }
            response.on_backed_text(name.to_owned())
        });
        if visible {
            paint_ink(ui.painter(), square, "ndl:search", t.form_dim);
        }
        if ui.is_visible() {
            publish_rect(&format!("{prefix}:search:frame"), rect);
        }
        Self { magnifier, rect, id }
    }

    /// The text field in the box, `trailing` points short of its end.
    pub fn editor(&self, ui: &mut Ui, value: &mut String, hint: &str, limit: usize, trailing: f32) -> Response {
        let t = Tokens::get();
        let left = self.rect.left() + 2.0 * t.space_8 + style::ICON;
        let right = (self.rect.right() - t.space_8 - crate::dimension(trailing)).max(left);
        let area = Rect::from_min_max(pos2(left, self.rect.top()), pos2(right, self.rect.bottom()));
        let builder = UiBuilder::new().id_salt(self.id.with("editor")).max_rect(area);
        let mut child = ui.new_child(builder.layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.set_clip_rect(area.intersect(child.clip_rect()));
        let mut edit = TextEdit::singleline(value).id(self.id).char_limit(limit).desired_width(area.width()).frame(egui::Frame::NONE);
        edit = crate::fields::text_input(edit).margin(egui::Margin::ZERO).min_size(vec2(0.0, area.height()));
        if !hint.is_empty() {
            edit = edit.hint_text(torno_ui_text::tr_label(hint));
        }
        let output = edit.show(&mut child);
        let field = text_menu::Field { limit: (limit > 0).then_some(limit), ..text_menu::Field::LINE };
        let changed = text_menu::attach(&mut child, &output, value, field);
        let mut response = output.response.response;
        if changed {
            response.mark_changed();
        }
        value_focus::report_field(ui.ctx(), response.id, value.chars().count(), response.has_focus());
        widget::publish_value(ui, &response);
        response
    }
}

/// Most characters a search takes.
const QUERY_CHARS: usize = 256;

/// The search field of the settings window.
pub fn preferences_search_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str, prefix: &str) -> Response {
    let t = Tokens::get();
    // As high as the place it is given (the settings window's header), up to a row.
    let height = row_height().min(ui.available_height());
    let (rect, _) = ui.allocate_exact_size(vec2(widget::available(ui), height), Sense::hover());
    let search = SearchBox::frame(ui, rect, id, style::control_radius(&t), None, prefix);
    let empty = value.is_empty();
    let shortcut = chord_label("Ctrl+F").replace('+', " ");
    let trailing = if empty { cap_width(ui, &shortcut) } else { style::ICON };
    let mut response = search.editor(ui, value, hint, QUERY_CHARS, trailing + t.space_4);
    let end = Rect::from_min_size(pos2(rect.right() - t.space_8 - trailing, rect.center().y - cap_height() / 2.0), vec2(trailing, cap_height()));
    if empty {
        if ui.is_rect_visible(end) {
            paint_cap(ui, end, &shortcut);
        }
        return response;
    }
    let clear = widget::hand(ui.interact(end, id.with("clear"), Sense::click()));
    let name = torno_ui_text::tr_label("Clear");
    let enabled = clear.enabled();
    clear.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    if clear.clicked() {
        value.clear();
        response.mark_changed();
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    if ui.is_rect_visible(end) {
        let ink = if clear.hovered() || clear.has_focus() { t.form_ink } else { t.form_dim };
        paint_ink(ui.painter(), Rect::from_center_size(end.center(), vec2(style::ICON, style::ICON)), "ndl:close", ink);
        widget::focus_ring(ui.painter(), end, style::control_radius(&t), &clear, &t);
    }
    if ui.is_visible() {
        publish_handle(&format!("{prefix}:search:clear"), end.center());
    }
    clear.on_backed_text(name.to_owned());
    response
}

#[cfg(test)]
mod tests {
    use super::keys;

    #[test]
    fn a_trailing_plus_is_the_plus_key() {
        assert_eq!(keys("Ctrl+Shift+K"), ["Ctrl", "Shift", "K"]);
        assert_eq!(keys("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(keys("+"), ["+"]);
        assert_eq!(keys(""), Vec::<&str>::new());
    }
}
