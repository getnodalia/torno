//! Fields: text, expressions, numbers, lengths, lists to choose from and the slider.
//!
//! Every text field is built by [`edit`], so they share their inset, ground, menu and handles; each
//! one adds only what makes it different.
mod canvas;
mod cells;
mod count;
mod dropdown;
mod language;
mod numbers;
mod picker;
mod scrub;
mod searchable;
mod selection;
mod slider;
mod text;

pub use canvas::*;
pub use cells::*;
pub use count::{Count, count_field, whole_number_field};
pub use dropdown::*;
pub use language::*;
pub use numbers::*;
pub use picker::{Picked, SearchChoice, SearchPicker, search_picker};
pub(super) use scrub::scrub;
pub use scrub::{Literal, literal, scrub_step, scrub_text, scrubbed};
pub use searchable::*;
pub use selection::{Selection, selection_field};
pub use slider::*;
pub use text::*;

use crate::text_menu::{self, Field};
use egui::{Align2, Response, Role, TextEdit, Ui, Vec2, WidgetInfo, vec2};
use torno_theme::Tokens;

#[cfg(test)]
use {count::step_count, numbers::relative_number, text::editor};

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;

/// Sets a text field up for the kit. The text itself is centred, whatever its typeface, where a
/// margin above it would only suit one.
pub(super) fn text_input(edit: TextEdit<'_>) -> TextEdit<'_> {
    let t = Tokens::get();
    edit.align(Align2::LEFT_CENTER).margin(vec2(t.form_inset, 0.0)).min_size(vec2(0.0, t.control_height))
}

/// A text field `size` big with its menu; `shape` says how it differs from the plain one.
fn edit(ui: &mut Ui, size: Vec2, value: &mut String, field: Field, shape: impl for<'t> FnOnce(TextEdit<'t>) -> TextEdit<'t>) -> Response {
    let bare = if field.multiline { TextEdit::multiline(value) } else { TextEdit::singleline(value).clip_text(true) };
    let bare = text_input(bare).char_limit(field.limit).password(field.secret).background_color(Tokens::get().input_fill());
    let mut response = ui.add_sized(size, shape(bare));
    text_menu::menu(ui, &mut response, value, field);
    response
}

/// Tells assistive technology what a text field is for and what it says.
fn announce(ui: &Ui, response: &Response, role: Role, name: &str, value: &str) {
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo { current_text_value: Some(value.to_owned()), ..WidgetInfo::labeled(role, enabled, name) });
}
