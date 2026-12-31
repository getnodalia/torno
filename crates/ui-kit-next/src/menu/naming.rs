// SPDX-License-Identifier: MIT OR Apache-2.0
//! The little menu that renames something.

use egui::{Button, Key, Modifiers, TextEdit, Ui, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use super::Menu;
use crate::{dimension, keyboard_focus, widget};

/// A text box with OK and Cancel. `Some(true)` accepts the name, `Some(false)` gives it up.
/// `focused` starts false and is set once the box has taken the focus.
pub fn rename_menu(ui: &mut Ui, value: &mut String, focused: &mut bool) -> Option<bool> {
    let t = Tokens::get();
    let escaped = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let width = dimension(t.form_card_width);
    Menu::show(ui, width, |ui| {
        Menu::heading(ui, "Rename");
        let id = ui.scope_id().with("rename-name");
        let edit = ui.add(TextEdit::singleline(value).id(id).desired_width(widget::available(ui)));
        if ui.is_visible() {
            publish_target("rename:name", edit.rect);
        }
        if !*focused {
            edit.request_focus();
            keyboard_focus::select_all_text(ui.ctx(), id, value);
            *focused = true;
        }
        let named = !value.trim().is_empty();
        let left = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab));
        ui.add_space(t.space_6);
        let (mut ok, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            let half = dimension((widget::available(ui) - ui.spacing().item_spacing.x) / 2.0);
            let size = vec2(half, t.control_height);
            let accept = ui.add_enabled(named, Button::new(torno_ui_text::tr_label("OK")).min_size(size));
            let dismiss = ui.add(Button::new(torno_ui_text::tr_label("Cancel")).min_size(size));
            if ui.is_visible() {
                publish_target("dialog:ok", accept.rect);
                publish_target("dialog:cancel", dismiss.rect);
            }
            ok = accept.clicked();
            cancel = dismiss.clicked();
        });
        if escaped || cancel {
            Some(false)
        } else if named && (ok || left) {
            Some(true)
        } else {
            None
        }
    })
}
