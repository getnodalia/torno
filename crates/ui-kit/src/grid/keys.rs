//! The keys of a table that has the keyboard and no cell being edited.
use super::memory::{Block, Caret, Editing, Place, Spot, Step};
use super::source::{CellKind, GridSource};
use super::writes::ticked;
use crate::grid_tsv::write_tsv;
use egui::{Event, EventFilter, ImeEvent, Key, Ui};

/// The keys that are the table's while it has the keyboard, and do not move it elsewhere.
pub(super) const OURS: EventFilter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };

/// Whether a key that would move the keyboard elsewhere came in this frame.
pub(super) fn moves(ui: &Ui) -> bool {
    let is_move = |event: &Event| match event {
        Event::Key { key, pressed: true, .. } => {
            matches!(key, Key::Tab | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight)
        }
        _ => false,
    };
    ui.input(|i| i.raw.events.iter().any(is_move))
}

/// A key and what is held with it. Alt is never.
#[derive(Clone, Copy)]
struct Chord {
    key: Key,
    shift: bool,
    command: bool,
    /// Counts again while it is held down.
    repeats: bool,
    /// Counts even if a dialog around the table took it first.
    first: bool,
}

impl Chord {
    const fn new(key: Key) -> Self {
        Self { key, shift: false, command: false, repeats: false, first: false }
    }

    const fn command(key: Key) -> Self {
        Self { command: true, ..Self::new(key) }
    }

    /// Whether it was pressed. If it was, nothing else gets it.
    fn pressed(self, ui: &Ui) -> bool {
        let is_this = |event: &Event| match event {
            Event::Key { key, pressed: true, repeat, modifiers, .. } => {
                *key == self.key && (self.repeats || !*repeat) && !modifiers.alt && (modifiers.shift, modifiers.command) == (self.shift, self.command)
            }
            _ => false,
        };
        ui.input_mut(|i| {
            let events = if self.first { &i.raw.events } else { &i.events };
            let pressed = events.iter().any(is_this);
            if pressed {
                i.events.retain(|event| !matches!(event, Event::Key { key, pressed: true, .. } if *key == self.key));
            }
            pressed
        })
    }
}

/// Takes the events that `wanted` answers for out of the frame, and returns the first answer.
fn take<T>(ui: &Ui, wanted: impl Fn(&Event) -> Option<T>) -> Option<T> {
    ui.input_mut(|i| {
        let found = i.events.iter().find_map(&wanted);
        if found.is_some() {
            i.events.retain(|event| wanted(event).is_none());
        }
        found
    })
}

impl<S: GridSource> super::Pass<'_, S> {
    pub(super) fn keys(&mut self, ui: &Ui) {
        if self.rows.len() == 0 || self.columns.is_empty() {
            return;
        }
        if self.memory.cursor.is_none() {
            self.go(Step::default());
        }
        self.moving(ui);
        let (Some(block), Some(cursor)) = (self.memory.block(), self.memory.cursor.clone()) else { return };
        if !block.is_one_cell() && Chord::new(Key::Escape).pressed(ui) {
            self.memory.go_to(cursor);
            return;
        }
        // The first that was asked for: each is a step of its own to undo.
        let _ = self.clipboard(ui, &block) || self.fill_or_tick(ui, &block, cursor.place) || self.begin(ui, &cursor);
    }

    fn moving(&mut self, ui: &Ui) {
        let (rows, cols) = (self.rows.len() as isize, self.columns.len() as isize);
        let far = rows.max(cols);
        // The key, how far it goes and how far with the command key.
        let arrows = [
            (Key::ArrowDown, (1, 0), (far, 0)),
            (Key::ArrowUp, (-1, 0), (-far, 0)),
            (Key::ArrowRight, (0, 1), (0, far)),
            (Key::ArrowLeft, (0, -1), (0, -far)),
        ];
        let ends = [(Key::Home, (0, -cols), (-rows, -cols)), (Key::End, (0, cols), (rows, cols))];
        let all = arrows.map(|key| (key, true)).into_iter().chain(ends.map(|key| (key, false)));
        for ((key, near, far), repeats) in all {
            for (command, (rows, cols)) in [(false, near), (true, far)] {
                for shift in [false, true] {
                    if (Chord { shift, command, repeats, ..Chord::new(key) }).pressed(ui) {
                        self.go(Step { rows, cols, wraps: false, extends: shift });
                    }
                }
            }
        }
        for (key, (rows, cols)) in [(Key::Tab, (0, 1)), (Key::Enter, (1, 0))] {
            for (shift, way) in [(false, 1), (true, -1)] {
                if (Chord { shift, first: true, ..Chord::new(key) }).pressed(ui) {
                    self.go(Step { rows: rows * way, cols: cols * way, wraps: cols != 0, extends: false });
                }
            }
        }
        if Chord::command(Key::A).pressed(ui) {
            let last = Place { row: self.rows.len().saturating_sub(1), col: self.columns.len().saturating_sub(1) };
            self.memory.anchor = self.spot(Place::default());
            self.memory.cursor = self.spot(last);
        }
    }

    /// Copies, cuts, pastes and clears. Returns whether something was written.
    fn clipboard(&mut self, ui: &Ui, block: &Block) -> bool {
        // The desktop has events for these, and the browser only the keys.
        let copied = take(ui, |event| matches!(event, Event::Copy).then_some(())).is_some();
        let was_cut = take(ui, |event| matches!(event, Event::Cut).then_some(())).is_some();
        let copied = Chord::command(Key::C).pressed(ui) || copied;
        let was_cut = Chord::command(Key::X).pressed(ui) || was_cut;
        if copied || was_cut {
            ui.ctx().copy_text(self.copy(block));
        }
        let pasted = take(ui, |event| if let Event::Paste(text) = event { Some(text.clone()) } else { None });
        if let Some(text) = pasted {
            self.paste(block, &text);
            return true;
        }
        let clears = was_cut || Chord::new(Key::Delete).pressed(ui) || Chord::new(Key::Backspace).pressed(ui);
        if clears {
            self.clear(block);
        }
        clears
    }

    fn copy(&self, block: &Block) -> String {
        let text = |row, col| self.rows.source(row).map(|row| self.source.text(row, col).into_owned()).unwrap_or_default();
        let lines: Vec<Vec<String>> = block.rows.clone().map(|row| block.cols.clone().map(|col| text(row, col)).collect()).collect();
        write_tsv(&lines)
    }

    /// Fills the range down, or ticks the cell with the cursor. Returns whether that was asked for.
    fn fill_or_tick(&mut self, ui: &Ui, block: &Block, cursor: Place) -> bool {
        if Chord::command(Key::D).pressed(ui) {
            self.fill_down(block);
            return true;
        }
        let Some(source_row) = self.rows.source(cursor.row) else { return false };
        if self.kind(source_row, cursor.col) != CellKind::Check || !Chord::new(Key::Space).pressed(ui) {
            return false;
        }
        let text = if ticked(&self.source.text(source_row, cursor.col)) { "false" } else { "true" };
        self.tick(cursor, text);
        true
    }

    /// Begins an edit: with the text of the cell, or in its place with what is typed. The range stays
    /// for Ctrl+Enter.
    fn begin(&mut self, ui: &Ui, cursor: &Spot) -> bool {
        let Place { row, col } = cursor.place;
        let Some(source_row) = self.rows.source(row).filter(|row| self.kind(*row, col).is_typed()) else { return false };
        let commanded = ui.input(|i| i.modifiers.command);
        let typed = |event: &Event| match event {
            Event::Text(text) if !commanded && !text.is_empty() && !text.chars().any(char::is_control) => Some(text.clone()),
            _ => None,
        };
        // A text that is still being composed goes on in the field.
        let composes = |event: &Event| matches!(event, Event::Ime(ImeEvent::Preedit { text, .. }) if !text.is_empty());
        let (text, caret) = if Chord::new(Key::F2).pressed(ui) {
            (self.source.text(source_row, col).into_owned(), Caret::All)
        } else if let Some(text) = take(ui, typed) {
            (text, Caret::End)
        } else if ui.input(|i| i.events.iter().any(composes)) {
            (String::new(), Caret::End)
        } else {
            return false;
        };
        self.memory.edit = Some(Editing::new(cursor.clone(), text, caret));
        true
    }
}
