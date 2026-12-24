//! Fields over the model. They are as small as their text: under them there are things to pick.
use super::announce;
use crate::text_menu::{self, Field};
use crate::{BackingTooltipExt as _, form, value_focus};
use egui::{Color32, EventFilter, FontId, Id, Response, Role, TextEdit, TextStyle, Ui, Vec2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_text::tr_label;

/// The width for `value`: `base`, which a number fits in, or up to three times it for an expression.
fn width_for(ui: &Ui, value: &str, font: FontId, base: f32) -> f32 {
    let text = ui.painter().layout_no_wrap(value.to_owned(), font, Color32::PLACEHOLDER).size().x;
    // And the cursor after its last character.
    (text + Tokens::get().space_6).clamp(base, 3.0 * base)
}

/// The value of a dimension, where the dimension is. With `keep_tab` the caller is the one who acts
/// on Tab; `hint` is what an empty one stands for.
pub fn canvas_value_field(ui: &mut Ui, id: Id, value: &mut String, keep_tab: bool, hint: &str) -> Response {
    let t = Tokens::get();
    let width = width_for(ui, value, TextStyle::Body.resolve(ui.style()), t.space_24 * 3.0);
    // The room left is the area's of the frame before, so the width is asked for as the least too.
    let mut field = TextEdit::singleline(value).id(id).desired_width(width).min_size(vec2(width, 0.0)).background_color(t.input_fill());
    if !hint.is_empty() {
        field = field.hint_text(tr_label(hint).to_owned());
    }
    if keep_tab {
        field = field.event_filter(EventFilter { tab: true, horizontal_arrows: true, ..Default::default() });
    }
    let mut response = ui.add(field);
    text_menu::menu(ui, &mut response, value, Field::LINE);
    t.input_bevel(ui, &response);
    let drawn = (ui.ctx().cumulative_pass_nr(), response.id, value.chars().count());
    ui.data_mut(|data| data.insert_temp(value_focus::canvas_key(), drawn));
    response
}

/// How big [`placement_field`] is without its margins, for those who put another beside it.
pub fn placement_field_content_size(ui: &Ui, value: &str) -> Vec2 {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_body);
    // No higher than its line: what is above and below it can still be picked.
    let line = ui.fonts_mut(|fonts| fonts.row_height(&font)) + ui.spacing().extra_text_line_spacing;
    let base = t.control_height * 3.0 - t.space_6;
    vec2(width_for(ui, value, font, base), line + t.space_4)
}

/// A value asked for while something is being placed. The caller acts on Enter, Tab and the arrows,
/// also when the value is not one.
pub fn placement_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let t = Tokens::get();
    let size = placement_field_content_size(ui, value);
    let hint = tr_label(hint);
    let keys = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    let field = super::text_input(TextEdit::singleline(value))
        .id(id)
        .min_size(size)
        .desired_width(size.x)
        .clip_text(true)
        .return_key(None)
        .event_filter(keys)
        .font(FontId::proportional(t.font_body))
        .background_color(t.input_fill())
        .text_color(t.form_ink);
    // egui makes no field lower than what the theme gives a control.
    let usual = std::mem::replace(&mut ui.spacing_mut().interact_size.y, size.y);
    let mut response = ui.add(field);
    ui.spacing_mut().interact_size.y = usual;
    text_menu::menu(ui, &mut response, value, Field::LINE);
    form::publish(ui, &response, Role::TextInput);
    announce(ui, &response, Role::TextInput, hint, value);
    TabAccent::number_focus(ui, &response);
    response.backing_on_hover_text(hint)
}
