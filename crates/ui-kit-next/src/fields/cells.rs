// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fields of table cells, searches and names.

use egui::{
    FontId, Frame, Id, Key, Rect, Response, Role, Sense, Shape, StrokeKind, TextEdit, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

use super::text::{Flag, Ground, Look, text_box};
use super::words;
use crate::container::value_hosts::{self, Menu};
use crate::{BackingTooltipExt as _, catalog, disclosure, icons, style, text_menu, value_focus, widget};

/// The most characters a menu filter takes.
const FILTER_LIMIT: usize = 256;
/// The most characters the search of the catalog dialog takes.
const CATALOG_SEARCH_LIMIT: usize = 128;

fn cell_look<'a>(ui: &Ui, id: Id, hint: &'a str, invalid: bool, width: f32) -> Look<'a> {
    let t = Tokens::get();
    let ground = if crate::table::in_cell(ui) { Ground::Flat } else { Ground::Input };
    let flag = if invalid { Flag::Error } else { Flag::Fine };
    Look { flag, ground, ..Look::new(FontId::monospace(t.font_label), width).id(id).hint(hint) }
}

/// The editor of a grid cell, completing expressions of the host's language.
pub(crate) fn grid_editor(ui: &mut Ui, id: Id, value: &mut String, invalid: bool, expression: bool) -> (Response, bool) {
    let look = Look { expression, publish: false, ..cell_look(ui, id, "", invalid, widget::available(ui)) };
    let typed = text_box(ui, value, look);
    (typed.response, typed.taken)
}

/// The field of a table cell. What Enter does is the caller's.
pub fn cell_editor(ui: &mut Ui, id: Id, value: &mut String, hint: &str, invalid: bool) -> Response {
    let look = cell_look(ui, id, words(hint), invalid, widget::available(ui));
    text_box(ui, value, look).response
}

/// A [`cell_editor`] of at most `limit` characters.
pub fn bounded_cell_editor(ui: &mut Ui, id: Id, value: &mut String, hint: &str, invalid: bool, limit: usize) -> Response {
    let look = Look { limit: Some(limit), ..cell_look(ui, id, words(hint), invalid, widget::available(ui)) };
    text_box(ui, value, look).response
}

/// A [`cell_editor`] that spreads over its neighbours, up to `right`, while what is being typed
/// does not fit. `note` is shown under it, in the error ink when its flag is set.
pub fn wide_cell_editor(ui: &mut Ui, id: Id, value: &mut String, hint: &str, invalid: bool, right: f32, note: (&str, bool)) -> Response {
    let t = Tokens::get();
    let cell = widget::available(ui);
    let was = id.with("was-focused");
    let focused = ui.memory(|m| m.has_focus(id)) || ui.data(|d| d.get_temp::<bool>(was)).unwrap_or(false);
    let start = ui.cursor().min;
    let room = crate::dimension(right - start.x);
    let font = FontId::monospace(t.font_label);
    let spread = focused
        && room > cell + 1.0
        && widget::unwrapped(ui, value.get(..value.floor_char_boundary(4096)).unwrap_or(""), font.clone(), t.form_ink).size().x
            > cell - 2.0 * t.form_inset;
    let response = if spread {
        // The cell keeps its place while the box lies over it.
        ui.allocate_exact_size(vec2(cell, t.control_height), Sense::hover());
        // The box takes no line break: Enter and Shift+Enter end the edit.
        let enter = ui.input(|i| i.key_pressed(Key::Enter) && (i.modifiers.is_none() || i.modifiers.shift_only()));
        let mut out = None;
        let clip = ui.clip_rect();
        // The text, not the box around it, starts where the cell does.
        let edge = egui::Frame::popup(ui.style()).total_margin();
        let at = pos2(start.x.max(clip.left()) - edge.left, start.y - edge.top);
        let held = ui.memory(|m| m.has_focus(id));
        value_hosts::float_box(ui.ctx(), id.with("wide"), at, |ui| {
            // A new box is measured unseen, which takes the keyboard from it: it is given back.
            let measuring = ui.is_sizing_pass();
            ui.set_width(crate::dimension(room - 2.0 * t.space_8));
            let mut edit =
                TextEdit::multiline(value).id(id).font(font.clone()).desired_rows(1).desired_width(f32::INFINITY).frame(Frame::NONE).return_key(None);
            if !hint.is_empty() {
                edit = edit.hint_text(words(hint).to_owned());
            }
            if invalid {
                edit = edit.text_color(t.form_error);
            }
            let output = edit.show(ui);
            if measuring && held {
                ui.memory_mut(|m| m.request_focus(id));
            }
            let mut edited = text_menu::attach(ui, &output, value, text_menu::Field::LINE);
            if value.contains(['\r', '\n']) {
                *value = value.replace("\r\n", " ").replace(['\r', '\n'], " ");
                edited = true;
            }
            let mut response = output.response.response;
            if edited {
                response.mark_changed();
            }
            if invalid {
                ui.painter().rect_stroke(response.rect, style::control_radius(&t), (style::LINE, t.form_error), StrokeKind::Outside);
            }
            if !note.0.is_empty() {
                let ink = if note.1 { t.form_error } else { t.form_dim };
                ui.add(egui::Label::new(egui::RichText::new(note.0).size(t.font_small).color(ink)).wrap());
            }
            out = Some(response);
        });
        match out {
            Some(response) => {
                if enter && response.has_focus() {
                    response.surrender_focus();
                }
                if response.has_focus() {
                    value_focus::report_editor(ui.ctx(), id);
                }
                response
            }
            None => cell_editor(ui, id, value, hint, invalid),
        }
    } else {
        cell_editor(ui, id, value, hint, invalid)
    };
    let holds = response.has_focus();
    ui.data_mut(|d| d.insert_temp(was, holds));
    response
}

/// A box with a magnifier before the text, `width` wide.
pub(super) fn searching(ui: &mut Ui, id: Id, value: &mut String, hint: &str, width: f32, ground: Ground, limit: Option<usize>) -> Response {
    let t = Tokens::get();
    let width = crate::dimension(width);
    let height = if catalog::in_catalog(ui) { t.space_16 + t.space_2 } else { t.control_height };
    let slot = ui.painter().add(Shape::Noop);
    let left_pad = t.space_24 as i8;
    let right_pad = t.space_8 as i8;
    let mut edit = TextEdit::singleline(value)
        .id(id)
        .font(FontId::proportional(t.font_small))
        .align(egui::Align2::LEFT_CENTER)
        .clip_text(true)
        .frame(Frame::NONE)
        .margin(egui::Margin { left: left_pad, right: right_pad, top: 0, bottom: 0 })
        .desired_width((width - f32::from(left_pad) - f32::from(right_pad)).max(0.0))
        .min_size(vec2(width, height));
    if let Some(limit) = limit {
        edit = edit.char_limit(limit);
    }
    if !hint.is_empty() {
        edit = edit.hint_text(hint.to_owned());
    }
    let output = edit.show(ui);
    let menu_field = text_menu::Field { limit, ..text_menu::Field::LINE };
    let edited = text_menu::attach(ui, &output, value, menu_field);
    let mut response = output.response.response;
    if edited {
        response.mark_changed();
    }
    let rect = response.rect;
    if response.has_focus() {
        value_focus::report_editor(ui.ctx(), response.id);
        crate::settings_search::note_key_sink(ui.ctx());
    }
    super::name_widget(ui, response.id, Some(hint));
    widget::publish_value(ui, &response);
    if ui.is_rect_visible(rect) {
        if ground != Ground::Bare {
            let visuals = ui.visuals();
            let (fill, edge) = if ground == Ground::Window {
                (visuals.window_fill, visuals.window_stroke)
            } else {
                (t.input_fill(), t.control_border_stroke(t.control_border))
            };
            let radius = style::control_radius(&t);
            ui.painter().set(slot, egui::epaint::RectShape::new(rect, radius, fill, edge, StrokeKind::Inside));
            if response.has_focus() {
                ui.painter().rect_stroke(rect, radius, style::focus_ring(&t), StrokeKind::Inside);
            }
        }
        let icon = Rect::from_center_size(pos2(rect.left() + t.space_12, rect.center().y), vec2(t.space_12, t.space_12));
        icons::paint_ink(ui.painter(), icon, "ndl:search", t.form_dim);
    }
    response
}

fn search_width(ui: &Ui) -> (f32, Option<usize>) {
    let t = Tokens::get();
    let room = widget::available(ui);
    if catalog::in_catalog(ui) { (room.min(t.form_card_width), Some(CATALOG_SEARCH_LIMIT)) } else { (room, None) }
}

pub fn search_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let (width, limit) = search_width(ui);
    searching(ui, id, value, words(hint), width, Ground::Input, limit)
}

/// The search of the app's own bars.
pub fn shell_search_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let (width, limit) = search_width(ui);
    searching(ui, id, value, words(hint), width, Ground::Window, limit)
}

/// The filter at the top of a menu.
pub fn menu_filter(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let width = widget::available(ui).max(2.0 * Tokens::get().form_label_width);
    let response = searching(ui, id, value, words(hint), width, Ground::Bare, Some(FILTER_LIMIT));
    ui.separator();
    response
}

/// A cell editor with a button that opens a menu of saved values.
pub fn library_cell(ui: &mut Ui, id: Id, value: &mut String, hint: &str, menu: impl FnOnce(&mut Ui)) -> Response {
    let t = Tokens::get();
    let room = widget::available(ui);
    let button = t.control_height.min(room);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_2;
        let shown = words(hint);
        let look = cell_look(ui, id, shown, false, crate::dimension(room - button - t.space_2));
        let response = text_box(ui, value, look).response;
        let response = if value.is_empty() { response.on_backed_text(shown.to_owned()) } else { response };

        let (rect, _) = ui.allocate_exact_size(vec2(button, t.control_height), Sense::hover());
        let trigger = widget::hand(ui.interact(rect, id.with("library"), Sense::click()));
        let name = torno_ui_text::tr_label("Library");
        let enabled = trigger.enabled();
        trigger.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
        if ui.is_rect_visible(rect) {
            let ink = if trigger.hovered() || trigger.has_focus() { t.form_ink } else { t.form_dim };
            disclosure::disclosure(ui.painter(), rect.center(), true, ink);
            widget::focus_ring(ui.painter(), rect, style::control_radius(&t), &trigger, &t);
        }
        if ui.is_visible() {
            publish_handle("dialog:menu:Library", rect.center());
            publish_rect("dialog:menu:Library", rect);
        }
        value_hosts::menu(&trigger, Menu::list(id.with("library-menu")), menu);
        response
    })
    .inner
}

/// A frameless field to rename something in place, painted in `rect`.
pub fn inline_name(ui: &mut Ui, rect: Rect, id: Id, value: &mut String) -> Response {
    // Layout cannot work with a place that is not a number.
    let rect = if rect.is_finite() { rect } else { Rect::from_min_size(ui.cursor().min, Vec2::ZERO) };
    let mut child = ui.new_child(UiBuilder::new().id_salt(("inline-name", id)).max_rect(rect));
    let font = TextStyle::Body.resolve(child.style());
    // The text sits where the name it replaces was painted, however low that is.
    let look = Look { ground: Ground::Bare, publish: false, height: crate::dimension(rect.height()), ..Look::new(font, rect.width()).id(id) };
    text_box(&mut child, value, look).response
}
