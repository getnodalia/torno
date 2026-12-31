// SPDX-License-Identifier: MIT OR Apache-2.0
//! Value boxes that float over the canvas.

use egui::{EventFilter, Id, Response, TextStyle, Ui, Vec2, vec2};
use torno_theme::Tokens;

use super::text::{Look, text_box};
use super::words;
use crate::{BackingTooltipExt as _, value_focus, widget};

/// The width of `value` in the code face with the box around it, from `least` to three times that.
fn width_for(ui: &Ui, value: &str, least: f32) -> f32 {
    let t = Tokens::get();
    let font = TextStyle::Monospace.resolve(ui.style());
    let words = widget::unwrapped(ui, value.get(..value.floor_char_boundary(512)).unwrap_or(""), font, t.form_ink).size().x;
    (words + 2.0 * t.form_inset + t.space_4).ceil().clamp(least, 3.0 * least)
}

/// Boxes over the canvas are lower than a panel's fields: the owner reserves 24 points, its frame
/// included, and places the next click beside them.
fn box_height() -> f32 {
    let t = Tokens::get();
    t.control_height - t.space_8
}

fn canvas_box(ui: &mut Ui, id: Id, value: &mut String, hint: &str, keys: EventFilter, look: Look<'_>) -> Response {
    let look = Look { publish: false, height: box_height(), ..look.id(id).hint(hint) };
    // The style's touch height is also a floor for text boxes; lower it for this one.
    let row = std::mem::replace(&mut ui.spacing_mut().interact_size.y, box_height());
    let response = text_box(ui, value, look).response;
    ui.spacing_mut().interact_size.y = row;
    if response.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, keys));
    }
    value_focus::report_canvas_field(ui.ctx(), response.id, value.chars().count());
    response
}

/// The value box over the canvas. The arrows stay in it (Up and Down move the cursor or step the
/// value, never the focus); with `keep_tab` Tab does too.
pub fn canvas_value_field(ui: &mut Ui, id: Id, value: &mut String, keep_tab: bool, hint: &str) -> Response {
    let width = width_for(ui, value, 3.0 * Tokens::get().space_24);
    let keys = EventFilter { tab: keep_tab, horizontal_arrows: true, vertical_arrows: true, escape: false };
    let look = Look::expression(ui, width);
    canvas_box(ui, id, value, words(hint), keys, look)
}

fn placement_width(ui: &Ui, value: &str) -> f32 {
    let t = Tokens::get();
    width_for(ui, value, 3.0 * t.control_height - t.space_6)
}

/// The size [`placement_field`] takes for `value`.
pub fn placement_field_content_size(ui: &Ui, value: &str) -> Vec2 {
    vec2(placement_width(ui, value), box_height())
}

/// A value box for placing things. It keeps Tab and the arrows; what Enter does is the owner's.
pub fn placement_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let width = placement_width(ui, value);
    let shown = words(hint);
    let keys = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };
    let look = Look { name: Some(shown), keeps_enter: true, ..Look::expression(ui, width) };
    let response = canvas_box(ui, id, value, shown, keys, look);
    response.on_backed_text(shown.to_owned())
}
