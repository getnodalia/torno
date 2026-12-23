//! Fields for words and expressions.
use super::{announce, edit, language::expressions};
use crate::text_menu::Field;
use crate::{BackingTooltipExt as _, dimension, form, label, row_height, settings_search, value_focus};
use egui::{FontId, Id, Key, Margin, Response, Role, ScrollArea, Stroke, StrokeKind, TextEdit, Ui, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_text::tr_label;

/// What a field answers with.
pub(super) struct Typed {
    /// Enter ended the edit, and no suggestion took it.
    pub enter: bool,
    pub changed: bool,
    pub response: Response,
}

/// A field for one line of text or, with `completion`, an expression.
pub(super) fn editor(ui: &mut Ui, value: &mut String, hint: &str, completion: bool) -> Typed {
    editor_beside(ui, value, hint, completion, 0.0)
}

/// [`editor`] whose text leaves `reserve` points free at its right, for what is drawn there.
pub(super) fn editor_beside(ui: &mut Ui, value: &mut String, hint: &str, completion: bool, reserve: f32) -> Typed {
    let t = Tokens::get();
    let left = t.form_inset.round() as i8;
    let right = left.saturating_add(reserve.max(0.0).round() as i8);
    let size = vec2(dimension(ui.available_width()), row_height());
    let response = edit(ui, size, value, Field::LINE, |edit| {
        let edit = edit.hint_text(hint.to_owned()).font(FontId::monospace(t.font_label));
        if reserve > 0.0 { edit.margin(Margin { left, right, top: 0, bottom: 0 }) } else { edit }
    });
    note_value_field(ui, &response, value, completion);
    TabAccent::number_focus(ui, &response);
    t.input_bevel(ui, &response);
    announce(ui, &response, Role::TextInput, tr_label(label(ui)), value);
    form::publish_geometry(ui, &response);
    let suggested = completion && expressions(ui.ctx()).is_some_and(|language| language.complete(ui, &response, value));
    let enter = !suggested && response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    Typed { enter, changed: response.changed(), response }
}

/// Leaves word of a field for those who pass the keyboard on ([`value_focus`]).
fn note_value_field(ui: &Ui, response: &Response, value: &str, completion: bool) {
    let (ctx, id) = (ui.ctx(), response.id);
    if response.has_focus() {
        ctx.data_mut(|data| data.insert_temp(value_focus::focused_key(), id));
        settings_search::note_key_sink(ctx);
    }
    if completion && ui.is_enabled() {
        let entry = (id, value.chars().count());
        ctx.data_mut(|data| {
            // Only while someone is collecting them.
            if let Some(mut drawn) = data.get_temp::<Vec<(Id, usize)>>(value_focus::drawn_key()) {
                drawn.push(entry);
                data.insert_temp(value_focus::drawn_key(), drawn);
            }
        });
    }
}

/// A field for an expression, whose text carries its own unit ("20 mm"). Returns whether Enter
/// accepted it.
pub fn field(ui: &mut Ui, value: &mut String) -> bool {
    editor(ui, value, "", true).enter
}

/// [`field`] with a `hint` while it is empty.
pub fn hint_field(ui: &mut Ui, value: &mut String, hint: &str) -> bool {
    editor(ui, value, hint, true).enter
}

/// [`hint_field`] for a value checked before the form runs. `flagged`, it has a ring in the
/// warning's colour; the caller puts the reason under it ([`crate::warning_caption`]).
pub fn checked_field(ui: &mut Ui, value: &mut String, hint: &str, flagged: bool) -> (bool, Response) {
    let typed = editor(ui, value, hint, true);
    if flagged {
        let t = Tokens::get();
        ui.painter().rect_stroke(typed.response.rect, t.control_radius, Stroke::new(1.0, t.warning), StrokeKind::Inside);
    }
    (typed.enter, typed.response)
}

/// A field for a name or any text that is not an expression. Returns whether Enter accepted it and
/// whether it changed.
pub fn text_field(ui: &mut Ui, value: &mut String, hint: &str) -> (bool, bool) {
    let typed = editor(ui, value, hint, false);
    (typed.enter, typed.changed)
}

/// [`text_field`] with `reserve` points free at its right, for a count or a button.
pub fn text_field_reserving(ui: &mut Ui, value: &mut String, hint: &str, reserve: f32) -> (bool, Response) {
    let typed = editor_beside(ui, value, hint, false, reserve);
    (typed.enter, typed.response)
}

/// [`text_field`] with a tooltip.
pub fn text_field_tip(ui: &mut Ui, value: &mut String, hint: &str, tip: &str) -> (bool, bool) {
    let typed = editor(ui, value, hint, false);
    typed.response.backing_on_hover_text(tip);
    (typed.enter, typed.changed)
}

/// [`field`] alone in a card, which never lets the keyboard go.
pub fn focused_field(ui: &mut Ui, value: &mut String) -> bool {
    keep_keyboard(editor(ui, value, "", true))
}

/// [`text_field`] alone in a card, which never lets the keyboard go.
pub fn focused_text_field(ui: &mut Ui, value: &mut String, hint: &str) -> bool {
    keep_keyboard(editor(ui, value, hint, false))
}

fn keep_keyboard(typed: Typed) -> bool {
    typed.response.request_focus();
    typed.enter
}

/// A row for a few lines of text. The caller decides what Enter does.
pub fn multiline_text_field(ui: &mut Ui, label: &str, id: Id, value: &mut String) -> Response {
    let height = row_height() * 3.0;
    form::sized_row(ui, label, height, |ui| {
        let size = vec2(dimension(ui.available_width()), height);
        let font = FontId::monospace(Tokens::get().font_label);
        let response = edit(ui, size, value, Field::LINES, |edit| edit.id(id).desired_rows(3).font(font));
        form::publish(ui, &response, Role::TextInput);
        response
    })
}

/// A field of up to 16 `rows` for data of at most `limit` characters. The caller checks it.
pub fn text_area(ui: &mut Ui, label: &str, id: Id, value: &mut String, rows: usize, limit: usize) -> Response {
    let t = Tokens::get();
    let rows = rows.clamp(1, 16);
    let size = vec2(dimension(ui.available_width()), row_height() * rows as f32);
    let font = FontId::monospace(t.font_label);
    let response = edit(ui, size, value, Field::LINES.limited(limit), |edit| edit.id(id).desired_rows(rows).font(font));
    t.input_bevel(ui, &response);
    announce(ui, &response, Role::MultilineTextInput, label, value);
    response
}

/// A field for a message, which grows with it. Its parent scrolls it and decides what Enter does.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub fn message_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let t = Tokens::get();
    let field = super::text_input(TextEdit::multiline(value))
        .id(id)
        .hint_text(hint.to_owned())
        .desired_rows(2)
        .desired_width(f32::INFINITY)
        .font(FontId::proportional(t.font_label))
        .background_color(t.input_fill());
    // It takes the height of its text, where the others are given theirs.
    let mut response = ui.add(field);
    crate::text_menu::menu(ui, &mut response, value, Field::LINES);
    t.input_bevel(ui, &response);
    response
}

/// A field for a secret, which it shows to no one.
pub fn password_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let size = vec2(dimension(ui.available_width()), row_height());
    let font = FontId::monospace(Tokens::get().font_label);
    let secret = Field { secret: true, ..Field::LINE };
    let response = edit(ui, size, value, secret, |edit| edit.id(id).hint_text(hint.to_owned()).font(font));
    form::publish(ui, &response, Role::TextInput);
    response
}

/// Text to read, select and copy, but not to change: a report, a log.
pub fn read_only_text(ui: &mut Ui, text: &str) -> Response {
    const TALLEST: f32 = 160.0;
    let show = |ui: &mut Ui| {
        let mut shown = text;
        let width = ui.available_width();
        let mut response = ui.add(TextEdit::multiline(&mut shown).code_editor().desired_rows(8).desired_width(width));
        crate::text_menu::menu(ui, &mut response, &mut shown, Field::LINES);
        response
    };
    ScrollArea::vertical().max_height(TALLEST).show(ui, show).inner
}

/// Two short expressions in one row, each after its `axes` caption. `names` tell them apart where
/// the captions do not.
pub fn value_pair(ui: &mut Ui, label: &str, values: [&mut String; 2], axes: [&str; 2], names: Option<[&str; 2]>) -> bool {
    let names = names.unwrap_or(axes);
    let mut enter = false;
    super::numbers::halves(ui, label, values, |ui, index, value| {
        let t = Tokens::get();
        let [axis, name] = [axes, names].map(|of| of.get(index).copied().unwrap_or(""));
        ui.label(egui::RichText::new(axis).size(t.font_label).color(t.dialog_label));
        enter |= form::named_control(ui, name, |ui| field(ui, value));
    });
    enter
}
