// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cut, Copy, Paste and Select All on a right click in a text box.

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::{TextEditOutput, TextEditState};
use egui::{Button, Context, Id, Key, Modifiers, Ui};

/// What the box lets be done with its text.
#[derive(Clone, Copy)]
pub struct Field {
    /// Its text never reaches the clipboard.
    pub secret: bool,
    pub multiline: bool,
    /// Most characters it takes.
    pub limit: Option<usize>,
}

impl Field {
    pub const LINE: Self = Self { secret: false, multiline: false, limit: None };
    pub const LINES: Self = Self { secret: false, multiline: true, limit: None };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

const ENTRIES: [(Entry, &str, &str); 4] = [
    (Entry::Cut, "ui.cut", "text_cut"),
    (Entry::Copy, "ui.copy", "text_copy"),
    (Entry::Paste, "ui.paste", "text_paste"),
    (Entry::SelectAll, "ui.select_all", "text_select_all"),
];

fn live(entry: Entry, editable: bool, selected: bool, secret: bool, pastable: bool, has_text: bool) -> bool {
    match entry {
        Entry::Cut => selected && !secret && editable,
        Entry::Copy => selected && !secret,
        Entry::Paste => pastable && editable,
        Entry::SelectAll => has_text,
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The selection afterwards, in characters.
    selection: (usize, usize),
    clipboard: Option<String>,
    changed: bool,
}

/// The byte where character `at` starts, or the end of the text.
fn byte_of(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(byte, _)| byte)
}

/// Applies `entry` to `text`. `range` is in characters; none means the caret is at the end.
fn apply(entry: Entry, text: &mut String, range: Option<(usize, usize)>, paste: &str, field: Field, editable: bool) -> Outcome {
    let count = text.chars().count();
    let (a, b) = range.unwrap_or((count, count));
    let (start, end) = (a.min(b).min(count), a.max(b).min(count));
    let mut outcome = Outcome { selection: (start, end), clipboard: None, changed: false };
    let bytes = byte_of(text, start)..byte_of(text, end);
    match entry {
        Entry::SelectAll => outcome.selection = (0, count),
        Entry::Copy | Entry::Cut => {
            if field.secret || start == end || (entry == Entry::Cut && !editable) {
                return outcome;
            }
            outcome.clipboard = text.get(bytes.clone()).map(str::to_owned);
            if entry == Entry::Cut && outcome.clipboard.is_some() {
                text.replace_range(bytes, "");
                outcome.selection = (start, start);
                outcome.changed = true;
            }
        }
        Entry::Paste => {
            if !editable || paste.is_empty() {
                return outcome;
            }
            let room = field.limit.map_or(usize::MAX, |limit| limit.saturating_sub(count - (end - start)));
            let flat = if field.multiline { paste.to_owned() } else { paste.replace("\r\n", " ").replace(['\r', '\n'], " ") };
            let inserted: String = flat.chars().take(room).collect();
            let length = inserted.chars().count();
            if length == 0 && start == end {
                return outcome;
            }
            if text.get(bytes.clone()).is_some() {
                text.replace_range(bytes, &inserted);
                outcome.selection = (start + length, start + length);
                outcome.changed = true;
            }
        }
    }
    outcome
}

#[cfg(not(target_arch = "wasm32"))]
fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()).ok().filter(|text| !text.is_empty())
}

#[cfg(target_arch = "wasm32")]
fn clipboard_text() -> Option<String> {
    None
}

fn menu_id(field: Id) -> Id {
    field.with("text-menu")
}

/// Whether the menu of the text box `field` is open.
pub fn text_menu_open(ctx: &Context, field: Id) -> bool {
    egui::Popup::is_id_open(ctx, menu_id(field))
}

/// Gives the box just drawn its menu. Returns whether the menu changed the text.
pub(crate) fn attach(ui: &mut Ui, output: &TextEditOutput, text: &mut String, field: Field) -> bool {
    let response = &output.response.response;
    let id = response.id;
    let selection_key = id.with("selection");
    let paste_key = id.with("paste");
    let menu = menu_id(id);
    let was_open = egui::Popup::is_id_open(ui.ctx(), menu);
    let saved: Option<(usize, usize)> = ui.data(|d| d.get_temp(selection_key));

    if response.has_focus() {
        crate::keyboard_focus::report_focused_box(ui.ctx(), id, text.chars().count());
    }

    if response.secondary_clicked() {
        // A click on the selection keeps it; elsewhere it moves the caret.
        let at = response.interact_pointer_pos().map(|pos| output.galley.cursor_from_pos(pos - output.galley_pos).index);
        let kept = match (saved, at) {
            (Some((a, b)), Some(at)) if a != b && (a.min(b)..=a.max(b)).contains(&at.0) => (a, b),
            (_, Some(at)) => (at.0, at.0),
            (saved, None) => saved.unwrap_or_default(),
        };
        ui.data_mut(|d| d.insert_temp(selection_key, kept));
        ui.data_mut(|d| d.insert_temp(paste_key, clipboard_text().unwrap_or_default()));
        select(ui.ctx(), id, kept);
    } else if !was_open && response.has_focus() {
        // Remembered every frame: the box forgets its selection when the menu takes the focus.
        let range = output.cursor_range.map(|range| (range.secondary.index.0, range.primary.index.0));
        if let Some(range) = range {
            ui.data_mut(|d| d.insert_temp(selection_key, range));
        }
    }
    if was_open && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        egui::Popup::close_id(ui.ctx(), menu);
        response.request_focus();
        return false;
    }

    let range: Option<(usize, usize)> = ui.data(|d| d.get_temp(selection_key));
    let paste: String = ui.data(|d| d.get_temp(paste_key)).unwrap_or_default();
    let editable = response.enabled();
    let selected = range.is_some_and(|(a, b)| a != b);
    let chosen = crate::container::context_menu(response, menu, |ui| {
        let mut chosen = None;
        for (entry, message, handle) in ENTRIES {
            let enabled = live(entry, editable, selected, field.secret, !paste.is_empty(), !text.is_empty());
            let button = ui.add_enabled(enabled, Button::new(torno_ui_text::tr(message)));
            torno_ui_registry::publish_handle(handle, button.rect.center());
            if button.clicked() {
                chosen = Some(entry);
                ui.close();
            }
        }
        chosen
    })
    .flatten();

    let Some(entry) = chosen else { return false };
    let outcome = apply(entry, text, range, &paste, field, editable);
    if let Some(copied) = outcome.clipboard {
        ui.ctx().copy_text(copied);
    }
    ui.data_mut(|d| d.insert_temp(selection_key, outcome.selection));
    select(ui.ctx(), id, outcome.selection);
    response.request_focus();
    outcome.changed
}

/// Gives a text box drawn directly via `egui::TextEdit` its context menu.
pub fn menu(ui: &Ui, response: &mut egui::Response, text: &mut dyn egui::TextBuffer, field: Field) {
    let id = response.id;
    let selection_key = id.with("selection");
    let paste_key = id.with("paste");
    let menu = menu_id(id);
    let was_open = egui::Popup::is_id_open(ui.ctx(), menu);

    if response.has_focus() {
        crate::keyboard_focus::report_focused_box(ui.ctx(), id, text.as_str().chars().count());
    }

    if response.secondary_clicked() {
        let current = TextEditState::load(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map(|r| (r.secondary.index.0, r.primary.index.0));
        let kept = current.or_else(|| ui.data(|d| d.get_temp(selection_key))).unwrap_or_default();
        ui.data_mut(|d| d.insert_temp(selection_key, kept));
        ui.data_mut(|d| d.insert_temp(paste_key, clipboard_text().unwrap_or_default()));
        select(ui.ctx(), id, kept);
    } else if !was_open
        && response.has_focus()
        && let Some(r) = TextEditState::load(ui.ctx(), id).and_then(|s| s.cursor.char_range())
    {
        ui.data_mut(|d| d.insert_temp(selection_key, (r.secondary.index.0, r.primary.index.0)));
    }
    if was_open && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        egui::Popup::close_id(ui.ctx(), menu);
        response.request_focus();
        return;
    }

    let range: Option<(usize, usize)> = ui.data(|d| d.get_temp(selection_key));
    let paste: String = ui.data(|d| d.get_temp(paste_key)).unwrap_or_default();
    let editable = response.enabled();
    let selected = range.is_some_and(|(a, b)| a != b);
    let chosen = crate::container::context_menu(response, menu, |ui| {
        let mut chosen = None;
        for (entry, message, handle) in ENTRIES {
            let enabled = live(entry, editable, selected, field.secret, !paste.is_empty(), !text.as_str().is_empty());
            let button = ui.add_enabled(enabled, Button::new(torno_ui_text::tr(message)));
            torno_ui_registry::publish_handle(handle, button.rect.center());
            if button.clicked() {
                chosen = Some(entry);
                ui.close();
            }
        }
        chosen
    })
    .flatten();

    let Some(entry) = chosen else { return };
    let mut buf = text.as_str().to_owned();
    let outcome = apply(entry, &mut buf, range, &paste, field, editable);
    if let Some(copied) = outcome.clipboard {
        ui.ctx().copy_text(copied);
    }
    if outcome.changed {
        text.replace_with(&buf);
        response.mark_changed();
    }
    ui.data_mut(|d| d.insert_temp(selection_key, outcome.selection));
    select(ui.ctx(), id, outcome.selection);
    response.request_focus();
}

/// Puts the selection of the box `id`, from the anchor to the caret.
fn select(ctx: &Context, id: Id, (anchor, caret): (usize, usize)) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let range = CCursorRange { primary: CCursor::new(caret), secondary: CCursor::new(anchor), h_pos: None };
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_live_follows_the_field() {
        assert!(!live(Entry::Cut, false, true, false, true, true), "read only");
        assert!(!live(Entry::Copy, true, true, true, true, true), "a secret is never copied");
        assert!(live(Entry::Copy, false, true, false, false, true));
        assert!(!live(Entry::Paste, true, false, false, false, true));
        assert!(!live(Entry::SelectAll, true, false, false, true, false));
    }

    #[test]
    fn editing_counts_characters_not_bytes() {
        let mut text = "añob".to_owned();
        let out = apply(Entry::Cut, &mut text, Some((3, 1)), "", Field::LINE, true);
        assert_eq!((text.as_str(), out.clipboard.as_deref(), out.selection, out.changed), ("ab", Some("ño"), (1, 1), true));
        // Ranges past the end are clamped, and no range is the end.
        let out = apply(Entry::Paste, &mut text, Some((9, 12)), "é\r\n1", Field::LINE, true);
        assert_eq!((text.as_str(), out.selection), ("abé 1", (5, 5)));
        let out = apply(Entry::Paste, &mut text, None, "xyz", Field { limit: Some(6), ..Field::LINE }, true);
        assert_eq!((text.as_str(), out.selection), ("abé 1x", (6, 6)));
        let mut secret = "key".to_owned();
        let out = apply(Entry::Cut, &mut secret, Some((0, 3)), "", Field { secret: true, ..Field::LINE }, true);
        assert_eq!((secret.as_str(), out.clipboard, out.changed), ("key", None, false));
        let out = apply(Entry::SelectAll, &mut secret, None, "", Field::LINE, true);
        assert_eq!(out.selection, (0, 3));
    }
}
