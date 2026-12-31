// SPDX-License-Identifier: MIT OR Apache-2.0
//! Text fields, and the one box every text field of the kit is drawn with.

use egui::{Align2, FontId, Frame, Id, Key, Margin, Response, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextStyle, Ui, vec2};
use torno_theme::{TabAccent, Tokens};

use super::{expressions, name_widget, words};
use crate::metrics::translated_label;
use crate::preferences::page_card;
use crate::{BackingTooltipExt as _, settings_search, style, text_menu, value_focus, widget};

/// Applies standard single-line input alignment, horizontal inset, and control height to `edit`.
pub fn text_input(edit: TextEdit<'_>) -> TextEdit<'_> {
    let t = Tokens::get();
    edit.align(Align2::LEFT_CENTER).margin(Margin::symmetric(t.form_inset.round() as i8, 0)).min_size(vec2(0.0, t.control_height))
}

/// What the box sits on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ground {
    Input,
    /// Flat until hovered, focused or invalid, as in a table cell.
    Flat,
    /// The colours of the window around the app.
    Window,
    Bare,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flag {
    Fine,
    Warning,
    Error,
}

/// How one box is drawn and what it takes part in.
pub(crate) struct Look<'a> {
    pub id: Option<Id>,
    /// Already translated.
    pub hint: &'a str,
    pub font: FontId,
    pub width: f32,
    /// The least height; a control's height unless said otherwise.
    pub height: f32,
    pub rows: usize,
    pub multiline: bool,
    pub limit: Option<usize>,
    pub password: bool,
    /// The host's language completes it and it is one of the value fields.
    pub expression: bool,
    pub flag: Flag,
    pub ground: Ground,
    /// The accessible name, if not the row's.
    pub name: Option<&'a str>,
    /// Publishes the names of a form control.
    pub publish: bool,
    /// Enter leaves the keyboard in the box: the owner decides what it does.
    pub keeps_enter: bool,
}

impl<'a> Look<'a> {
    pub(crate) fn new(font: FontId, width: f32) -> Self {
        Self {
            id: None,
            hint: "",
            font,
            width,
            height: Tokens::get().control_height,
            rows: 1,
            multiline: false,
            limit: None,
            password: false,
            expression: false,
            flag: Flag::Fine,
            ground: Ground::Input,
            name: None,
            publish: true,
            keeps_enter: false,
        }
    }

    pub(crate) fn plain(ui: &Ui, width: f32) -> Self {
        Self::new(TextStyle::Body.resolve(ui.style()), width)
    }

    pub(crate) fn mono(ui: &Ui, width: f32) -> Self {
        Self::new(TextStyle::Monospace.resolve(ui.style()), width)
    }

    pub(crate) fn expression(ui: &Ui, width: f32) -> Self {
        Self { expression: true, ..Self::mono(ui, width) }
    }

    pub(crate) fn hint(self, hint: &'a str) -> Self {
        Self { hint, ..self }
    }

    pub(crate) fn id(self, id: Id) -> Self {
        Self { id: Some(id), ..self }
    }
}

pub(crate) struct Typed {
    /// Enter accepted: the field gave up the keyboard with Enter this frame, and completion did
    /// not use that Enter.
    pub enter: bool,
    pub response: Response,
    /// The host's completion used this frame's keys.
    pub taken: bool,
}

pub(crate) fn text_box(ui: &mut Ui, value: &mut String, mut look: Look<'_>) -> Typed {
    let t = Tokens::get();
    // In a table a field is flat until it is under the pointer or has the keyboard.
    if look.ground == Ground::Input && crate::table::in_cell(ui) {
        look.ground = Ground::Flat;
    }
    let id = look.id.unwrap_or_else(|| {
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        id
    });
    let before = value.clone();
    let multiline = look.multiline || look.rows > 1;
    let ground = ui.painter().add(Shape::Noop);
    let inset = t.form_inset.round() as i8;
    let padding = if multiline { nodalia_theme::space::XS as i8 } else { 0 };
    let mut edit = if multiline {
        TextEdit::multiline(value).desired_rows(look.rows)
    } else {
        TextEdit::singleline(value).align(Align2::LEFT_CENTER).clip_text(true)
    };
    let width = if ui.is_sizing_pass() { crate::dimension(look.width).min(t.form_label_width) } else { crate::dimension(look.width) };
    edit = edit
        .id(id)
        .font(look.font.clone())
        .desired_width(width)
        // The margin goes in the frame: a field given a frame of its own ignores `margin`. The
        // width counts it.
        .frame(Frame::NONE.inner_margin(Margin::symmetric(inset, padding)))
        .min_size(vec2(0.0, look.height))
        .password(look.password);
    if let Some(limit) = look.limit {
        edit = edit.char_limit(limit);
    }
    if look.keeps_enter {
        edit = edit.return_key(None);
    }
    if !look.hint.is_empty() {
        edit = edit.hint_text(look.hint.to_owned());
    }
    if look.flag == Flag::Error {
        edit = edit.text_color(t.form_error);
    }
    let output = edit.show(ui);
    let menu_field = text_menu::Field { secret: look.password, multiline, limit: look.limit };
    let edited = text_menu::attach(ui, &output, value, menu_field);
    let mut response = output.response.response;

    let mut used = false;
    if look.expression
        && response.enabled()
        && let Some(language) = expressions(ui.ctx())
    {
        used = language.complete(ui, &response, value);
    }
    if edited || *value != before {
        response.mark_changed();
    }
    let enter = !used && response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));

    paint_ground(ui, ground, &response, &look, &t);

    let focused = response.has_focus();
    if look.expression && response.enabled() {
        value_focus::report_field(ui.ctx(), response.id, value.chars().count(), focused);
    } else if focused {
        value_focus::report_editor(ui.ctx(), response.id);
    }
    if focused {
        settings_search::note_key_sink(ui.ctx());
    }
    name_widget(ui, response.id, look.name);
    if look.publish {
        widget::publish_value(ui, &response);
    }
    Typed { enter, response, taken: used }
}

/// The fill and edge under the text, and the ring over it.
fn paint_ground(ui: &Ui, slot: egui::layers::ShapeIdx, response: &Response, look: &Look<'_>, t: &Tokens) {
    let rect = response.rect;
    if !ui.is_rect_visible(rect) {
        return;
    }
    let focused = response.has_focus();
    let shown = match look.ground {
        Ground::Input | Ground::Window => true,
        Ground::Flat => focused || look.flag == Flag::Error || ui.rect_contains_pointer(rect),
        Ground::Bare => false,
    };
    let radius = style::control_radius(t);
    if shown {
        let visuals = ui.visuals();
        let (mut fill, edge) = match look.ground {
            Ground::Window => (visuals.window_fill, visuals.window_stroke),
            _ => (t.input_fill(), t.control_border_stroke(t.control_border)),
        };
        if look.flag == Flag::Error {
            fill = t.form_error_fill;
        }
        ui.painter().set(slot, egui::epaint::RectShape::new(rect, radius, fill, edge, StrokeKind::Inside));
        if look.ground == Ground::Input {
            t.input_bevel(ui, response);
        }
    }
    let ring = match look.flag {
        Flag::Error => Some(Stroke::new(style::LINE, t.form_error)),
        Flag::Warning => Some(Stroke::new(style::LINE, t.warning)),
        Flag::Fine => (focused && look.ground != Ground::Bare).then(|| style::focus_ring(t)),
    };
    if let Some(ring) = ring {
        ui.painter().rect_stroke(rect, radius, ring, StrokeKind::Inside);
    }
    TabAccent::number_focus(ui, response);
}

fn full(ui: &Ui) -> f32 {
    page_card::field_room(ui)
}

/// A monospace field for a value or an expression.
pub(crate) fn expression(ui: &mut Ui, value: &mut String, hint: &str, warning: bool) -> Typed {
    let flag = if warning { Flag::Warning } else { Flag::Fine };
    let look = Look { flag, ..Look::expression(ui, full(ui)).hint(words(hint)) };
    text_box(ui, value, look)
}

/// A field for plain words.
pub(crate) fn line_edit(ui: &mut Ui, value: &mut String, hint: &str) -> Typed {
    let look = Look::plain(ui, full(ui)).hint(words(hint));
    text_box(ui, value, look)
}

/// An expression field. Returns whether Enter accepted it.
pub fn field(ui: &mut Ui, value: &mut String) -> bool {
    expression(ui, value, "", false).enter
}

pub fn hint_field(ui: &mut Ui, value: &mut String, hint: &str) -> bool {
    expression(ui, value, hint, false).enter
}

/// [`hint_field`] with a warning ring while `flagged`.
pub fn checked_field(ui: &mut Ui, value: &mut String, hint: &str, flagged: bool) -> (bool, Response) {
    let typed = expression(ui, value, hint, flagged);
    (typed.enter, typed.response)
}

/// A field for plain words. Returns whether Enter accepted it, and whether it changed.
pub fn text_field(ui: &mut Ui, value: &mut String, hint: &str) -> (bool, bool) {
    let typed = line_edit(ui, value, hint);
    (typed.enter, typed.response.changed())
}

/// A [`text_field`] that leaves `reserve` points free at its right.
pub fn text_field_reserving(ui: &mut Ui, value: &mut String, hint: &str, reserve: f32) -> (bool, Response) {
    let width = crate::dimension(full(ui) - crate::dimension(reserve));
    let look = Look::plain(ui, width).hint(words(hint));
    let typed = text_box(ui, value, look);
    (typed.enter, typed.response)
}

pub fn text_field_tip(ui: &mut Ui, value: &mut String, hint: &str, tip: &str) -> (bool, bool) {
    let typed = line_edit(ui, value, hint);
    let changed = typed.response.changed();
    typed.response.on_backed_text(words(tip).to_owned());
    (typed.enter, changed)
}

/// A [`field`] that asks for the keyboard every frame.
pub fn focused_field(ui: &mut Ui, value: &mut String) -> bool {
    let typed = expression(ui, value, "", false);
    typed.response.request_focus();
    typed.enter
}

/// A [`text_field`] that asks for the keyboard every frame. Returns whether Enter accepted it.
pub fn focused_text_field(ui: &mut Ui, value: &mut String, hint: &str) -> bool {
    let typed = line_edit(ui, value, hint);
    typed.response.request_focus();
    typed.enter
}

pub fn multiline_text_field(ui: &mut Ui, label: &str, id: Id, value: &mut String) -> Response {
    let name = translated_label(label);
    let in_row = !widget::row_label(ui).is_empty();
    let mut draw = |ui: &mut Ui| {
        let look = Look { rows: 3, multiline: true, name: Some(name.trim_start()), ..Look::mono(ui, full(ui)).id(id) };
        let response = text_box(ui, value, look).response;
        if ui.is_visible() && !in_row && !label.is_empty() {
            torno_ui_registry::publish_rect(&format!("dialog:widget:{label}"), response.rect);
            let seen = response.rect.intersect(ui.clip_rect());
            if seen.is_positive() {
                torno_ui_registry::publish_handle(&format!("dialog:{label}"), seen.center());
            }
        }
        response
    };
    // Outside a row the box makes one of its own, so that its label is seen.
    if in_row || label.is_empty() { draw(ui) } else { crate::row(ui, label, draw) }
}

/// A box of `rows` lines (1 to 16) that takes at most `limit` characters.
pub fn text_area(ui: &mut Ui, label: &str, id: Id, value: &mut String, rows: usize, limit: usize) -> Response {
    let name = translated_label(label);
    let look = Look {
        rows: rows.clamp(1, 16),
        multiline: true,
        limit: Some(limit),
        name: Some(name.trim_start()),
        publish: false,
        ..Look::plain(ui, full(ui)).id(id)
    };
    text_box(ui, value, look).response
}

/// A message of at least two lines that grows with its text. What Enter does is the caller's.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub fn message_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let look = Look { rows: 2, multiline: true, ..Look::plain(ui, full(ui)).id(id).hint(words(hint)) };
    text_box(ui, value, look).response
}

pub fn password_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let look = Look { password: true, ..Look::plain(ui, full(ui)).id(id).hint(words(hint)) };
    text_box(ui, value, look).response
}

/// Text in the code face that can be selected but not changed.
pub fn read_only_text(ui: &mut Ui, text: &str) -> Response {
    const ROWS: usize = 8;
    const TALLEST: f32 = 160.0;
    ScrollArea::vertical()
        .id_salt(("kit-read-only", ui.next_auto_id()))
        .max_height(TALLEST)
        .show(ui, |ui| {
            // A borrowed string is a buffer that cannot be written.
            let mut shown = text;
            ui.add(TextEdit::multiline(&mut shown).code_editor().desired_rows(ROWS).desired_width(f32::INFINITY))
        })
        .inner
}

/// One label with two boxes beside each other, each captioned with its axis. Returns whether
/// Enter accepted either.
pub fn value_pair(ui: &mut Ui, label: &str, values: [&mut String; 2], axes: [&str; 2], names: Option<[&str; 2]>) -> bool {
    let t = Tokens::get();
    let names = names.unwrap_or(axes);
    crate::row(ui, label, |ui| {
        let gap = ui.spacing().item_spacing.x;
        let half = crate::dimension((full(ui) - gap) / 2.0);
        let mut enter = false;
        for ((value, axis), name) in values.into_iter().zip(axes).zip(names) {
            let font = FontId::proportional(t.font_small);
            let caption = widget::line(ui, words(axis), font, t.form_dim, half / 2.0);
            let caption_width = caption.size().x.ceil();
            let (place, _) = ui.allocate_exact_size(vec2(caption_width, t.control_height), Sense::hover());
            widget::paint_left(ui.painter(), place, caption, t.form_dim);
            let width = crate::dimension(half - caption_width - gap);
            let look = Look { name: Some(words(name)), publish: false, ..Look::expression(ui, width) };
            let typed = text_box(ui, value, look);
            if ui.is_visible() {
                torno_ui_registry::publish_rect(&format!("dialog:widget:{name}"), typed.response.rect);
                let seen = typed.response.rect.intersect(ui.clip_rect());
                if seen.is_positive() {
                    torno_ui_registry::publish_handle(&format!("dialog:{name}"), seen.center());
                }
            }
            enter |= typed.enter;
        }
        enter
    })
}

/// Words of something that cannot be used: the theme's dim ink, fainter.
pub(crate) fn faded(ink: egui::Color32) -> egui::Color32 {
    ink.gamma_multiply(0.5)
}
