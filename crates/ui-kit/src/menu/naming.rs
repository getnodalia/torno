//! A name asked for where the thing being named is.
use super::Menu;
use crate::{Action, Footer};
use egui::text::{CCursor, CCursorRange};
use egui::{Id, Key, TextEdit, Ui};
use torno_theme::Tokens;

/// A small box with a name in it, all of it selected when it opens. `Some(true)` accepts the name
/// and `Some(false)` gives up. `focused` is the caller's to keep: false gives the field the
/// keyboard (again).
pub fn rename_menu(ui: &mut Ui, value: &mut String, focused: &mut bool) -> Option<bool> {
    let width = Tokens::get().form_card_width;
    Menu::show(ui, width, |ui| crate::scope(ui, |ui| ask(ui, value, focused)))
}

fn ask(ui: &mut Ui, value: &mut String, focused: &mut bool) -> Option<bool> {
    Menu::heading(ui, "Rename");
    let id = Id::unique("rename_menu_name");
    let field = crate::fields::text_input(TextEdit::singleline(value).id(id)).desired_width(ui.available_width());
    let response = ui.add(field);
    Tokens::get().input_bevel(ui, &response);
    torno_ui_registry::publish_target("rename:name", response.rect);
    if !std::mem::replace(focused, true) {
        response.request_focus();
        if let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
            let end = CCursor::new(value.chars().count());
            state.cursor.set_char_range(Some(CCursorRange::two(CCursor::default(), end)));
            state.store(ui.ctx(), id);
        }
    }
    let [enter, tab, escape] = [Key::Enter, Key::Tab, Key::Escape].map(|key| ui.input(|input| input.key_pressed(key)));
    let named = !value.trim().is_empty();
    match crate::footer(ui, "OK", "Cancel", named, Footer::default()) {
        Action::Ok => return Some(true),
        Action::Cancel => return Some(false),
        _ => {}
    }
    if escape {
        return Some(false);
    }
    // Tab moves on to the next thing with the name kept, as in a table.
    (enter || (tab && response.lost_focus())).then_some(true)
}
