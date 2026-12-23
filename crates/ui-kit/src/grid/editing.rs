//! The cell that is being edited.
use super::memory::{After, Caret, Editing, Kept, Spot, Step};
use super::source::{Edit, Gesture, GridSource, RowRef};
use crate::{BackingTooltipExt as _, CellKey, cell_key, keep_tab_in_cell};
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Event, Id, Key, Modifiers, Role, Stroke, StrokeKind, Ui, WidgetInfo};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

/// The key that ended an edit.
#[derive(Clone, Copy)]
pub(super) enum EndedBy {
    /// It moves on from the cell.
    Move(CellKey),
    /// It writes the text in the whole range.
    All,
}

impl<S: GridSource> super::Pass<'_, S> {
    /// Draws the field of the cell that is edited, and ends the edit if it is over.
    pub(super) fn edited(&mut self, ui: &mut Ui, at: &Spot, source_row: usize) {
        let id = self.editor(at);
        let Some(mut edit) = self.memory.edit.take() else { return };
        if let Some(caret) = edit.caret.take() {
            ui.memory_mut(|m| m.request_focus(id));
            place_caret(ui, id, caret, edit.text.chars().count());
        }
        let field = self.source.editor(ui, source_row, at.place.col, id, &mut edit.text);
        keep_tab_in_cell(ui, &field.response);
        let (has_keyboard, had_keyboard) = ui.memory(|m| (m.has_focus(id), m.had_focus_last_frame(id)));
        edit.without_keyboard = if has_keyboard { Some(0) } else { edit.without_keyboard.map(|frames| frames.saturating_add(1)) };
        ring(ui, &edit, &field.response);
        // For a frame it can be on its way back, from a suggestion.
        let left = field.response.lost_focus() || edit.without_keyboard.is_some_and(|frames| frames >= 2);
        self.memory.edit = Some(edit);

        let name = self.name(at);
        field.response.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, &name));
        publish_target(&self.handle(at), field.response.rect);
        self.source.drawn(ui, source_row, at.place.col, &field.response, true);
        if field.taken {
            return;
        }
        let ours = has_keyboard || had_keyboard;
        if ours && raw_key(ui, Key::Escape, |_| true) {
            ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            self.out.cancelled = Some((at.key.clone(), at.place.col));
            self.memory.edit = None;
            self.memory.wants_keyboard = true;
            return;
        }
        let everywhere = ours && raw_key(ui, Key::Enter, |keys| keys.command && !keys.shift);
        let ended = if everywhere { Some(EndedBy::All) } else { cell_key(ui, ours).map(EndedBy::Move) };
        if ended.is_some() {
            // A dialog around the table would take that Enter as its own.
            ui.input_mut(|i| [Modifiers::NONE, Modifiers::SHIFT, Modifiers::COMMAND].map(|keys| i.consume_key(keys, Key::Enter)));
        }
        if ended.is_some() || left {
            self.keep_edit(ended);
        }
    }

    /// Ends the edit and hands back its change. If the source will not have it, a key leaves the edit
    /// open with the reason, and going elsewhere leaves the reason on the cell.
    pub(super) fn keep_edit(&mut self, ended: Option<EndedBy>) {
        let Some(edit) = self.memory.edit.take() else { return };
        let Some(source_row) = self.rows.source(edit.at.place.row) else { return };
        if matches!(ended, Some(EndedBy::All)) {
            self.memory.last = None;
            self.memory.wants_keyboard = true;
            self.memory.after = Some(After::WriteAll(edit.text));
            self.out.by_key = true;
            self.out.gesture = Some(Gesture::CommitAll);
            return;
        }
        let col = edit.at.place.col;
        if edit.text != self.source.text(source_row, col) {
            let answer = self.source.set_cell(source_row, col, &edit.text);
            let refused = answer.is_err();
            match answer {
                Ok(()) => self.hand_back(edit, ended.is_some()),
                Err(message) => self.refuse_edit(edit, message, ended.is_some()),
            }
            if refused {
                return;
            }
        }
        if let Some(EndedBy::Move(key)) = ended {
            let (rows, cols) = match key {
                CellKey::Down => (1, 0),
                CellKey::Up => (-1, 0),
                CellKey::Next => (0, 1),
                CellKey::Previous => (0, -1),
            };
            self.memory.wants_keyboard = true;
            self.memory.after = Some(After::Move(Step { rows, cols, wraps: cols != 0, extends: false }));
        }
    }

    fn hand_back(&mut self, edit: Editing, by_key: bool) {
        let Editing { at, text, .. } = edit;
        self.memory.forget_refusal(&at.key, at.place.col);
        self.out.edits = vec![Edit::Set { row: RowRef::Existing(at.key.clone()), col: at.place.col, text: text.clone() }];
        self.out.gesture = Some(Gesture::Commit);
        self.out.by_key = by_key;
        self.memory.last = Some(Kept { at, text, by_key });
    }

    fn refuse_edit(&mut self, edit: Editing, message: String, by_key: bool) {
        self.out.refused = Some(message.clone());
        if by_key {
            // Its field gave the keyboard up at the Enter, and has it back.
            self.memory.edit = Some(Editing { caret: Some(Caret::End), message: Some(message), ..edit });
        } else {
            self.memory.note_refusal(&edit.at.key, edit.at.place.col, &message);
        }
    }
}

/// Puts the text cursor of the field `id` where the edit begins.
fn place_caret(ui: &Ui, id: Id, caret: Caret, characters: usize) {
    let (from, to) = match caret {
        Caret::All => (0, characters),
        Caret::End => (characters, characters),
        Caret::At(at) => (at.min(characters), at.min(characters)),
    };
    let mut field = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    field.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(from), CCursor::new(to))));
    field.store(ui.ctx(), id);
}

/// Marks the cell as the one with the keyboard, or as wrong with the reason in its tooltip.
fn ring(ui: &Ui, edit: &Editing, field: &egui::Response) {
    let t = Tokens::get();
    let ink = if edit.message.is_some() { t.form_error } else { t.accent };
    ui.painter().rect_stroke(ui.max_rect(), t.control_radius, Stroke::new(t.space_2, ink), StrokeKind::Outside);
    if let Some(message) = &edit.message {
        field.clone().backing_on_hover_text(message.clone());
    }
}

/// Whether `key` was pressed with modifiers that `with` takes. As it came from the window: the field
/// may already have taken it from the events of the frame.
fn raw_key(ui: &Ui, key: Key, with: impl Fn(&Modifiers) -> bool) -> bool {
    let is_it = |event: &Event| match event {
        Event::Key { key: pressed_key, pressed: true, repeat, modifiers, .. } => *pressed_key == key && !*repeat && with(modifiers),
        _ => false,
    };
    ui.input(|i| i.raw.events.iter().any(is_it))
}
