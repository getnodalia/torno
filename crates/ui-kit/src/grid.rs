//! A table to edit like a spreadsheet: a cursor, ranges, copy and paste with other spreadsheets,
//! filling down and clearing.
//!
//! The data is the caller's, behind a [`GridSource`] that nothing changes while the table draws.
//! What a person does in one go (an edit, a paste, a fill) comes back from [`Grid::show`] as one list
//! of [`Edit`]s, to apply as one command and undo in one step. If that command is refused,
//! [`Grid::refuse`] opens the edit again. The table itself remembers only how it is looked at.
//!
//! | Keys | |
//! |---|---|
//! | Arrows, with Shift, with Ctrl | move, extend the range, go to the edge |
//! | Tab, Enter, with Shift | along the row and on to the next, down the column, and back |
//! | Home, End, with Ctrl | the ends of the row, of the table |
//! | Typing, F2 or a double click | edit the cell anew, or with its text selected |
//! | Enter or Tab, Escape, in an edit | keep it and move, drop it |
//! | Ctrl+Enter, in an edit | write it to the whole range |
//! | Ctrl+C, X, V, D, A | copy, cut, paste, fill down, select all |
//! | Delete, Backspace | clear |
//!
//! Every row is as high, so only those in sight are built and ten thousand cost no more than a
//! screenful.
mod draw;
mod editing;
mod keys;
mod memory;
mod source;
mod writes;

pub use source::{CellEditor, CellKind, Edit, Gesture, GridColumn, GridOutput, GridSource, RowRef};

use crate::metrics::table_row_height;
use crate::{Column, Table, table_custom};
use draw::Click;
use egui::{Context, FocusDirection, Id, Popup, Rect, Sense, Ui, vec2};
use memory::{After, Caret, Editing, Memory, Place, Rows, Spot};
use torno_theme::Tokens;

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;

/// The table, made anew in each frame.
pub struct Grid<'a> {
    id: &'a str,
    memory: Option<Id>,
    empty: &'a str,
    widths: Option<Id>,
    keep: Option<&'a dyn Fn(usize) -> bool>,
}

impl<'a> Grid<'a> {
    /// A table named `id`: its rows are `dialog:table:{id}:{row key}` for tests and scripts, and its
    /// cells `grid:{id}:{row key}:{column key}`.
    pub fn new(id: &'a str) -> Self {
        Self { id, memory: None, empty: "", widths: None, keep: None }
    }

    /// Remembers its cursor and edit under `id`. A window that passes another one each time it opens
    /// does not find the edit it was closed with.
    pub fn state(self, id: Id) -> Self {
        Self { memory: Some(id), ..self }
    }

    /// What the table named `id` remembers things under without [`Grid::state`].
    pub fn state_of(id: &str) -> Id {
        Id::unique(("torno_grid", id))
    }

    /// Says `text` when there are no rows.
    pub fn empty(self, text: &'a str) -> Self {
        Self { empty: text, ..self }
    }

    /// Lets its columns be dragged wider, and keeps their widths under `key`.
    pub fn resizable(self, key: Id) -> Self {
        Self { widths: Some(key), ..self }
    }

    /// Has only the rows of the source that `keep` answers for.
    pub fn filter(self, keep: &'a dyn Fn(usize) -> bool) -> Self {
        Self { keep: Some(keep), ..self }
    }

    /// Draws the table and returns what was done in it.
    pub fn show<S: GridSource>(self, ui: &mut Ui, source: &mut S) -> GridOutput {
        self.show_with(ui, source, |_, _, _| {})
    }

    /// [`Grid::show`] with rows of the caller's after the last one, which `footer` draws.
    pub fn show_with<S: GridSource>(self, ui: &mut Ui, source: &mut S, footer: impl FnOnce(&mut Ui, &mut Table<'_>, &mut S)) -> GridOutput {
        let ctx = ui.ctx().clone();
        let key = self.memory.unwrap_or_else(|| Self::state_of(self.id));
        let rows = Rows::new(source.row_count(), self.keep);
        let mut pass =
            Pass { id: self.id, key, memory: Memory::load(&ctx, key), columns: source.columns(), rows, source, out: GridOutput::default() };
        pass.find_spots();
        let answers = pass.before(ui);
        let clicks = pass.table(ui, self.empty, self.widths, answers, footer);
        pass.after(ui, clicks);
        let Pass { memory, mut out, .. } = pass;
        out.editing = memory.edit.as_ref().map(Editing::shown);
        memory.store(&ctx, key);
        out
    }

    /// The command for what was last done was refused, because of `message`. An edit kept with a key
    /// opens again as it was, with the reason; one kept by going elsewhere shows the reason on its
    /// cell.
    pub fn refuse(ctx: &Context, id: Id, message: &str) {
        let mut memory = Memory::load(ctx, id);
        let Some(last) = memory.last.take() else { return };
        if last.by_key {
            memory.go_to(last.at.clone());
            memory.edit = Some(Editing { message: Some(message.to_owned()), ..Editing::new(last.at, last.text, Caret::End) });
        } else {
            memory.note_refusal(&last.at.key, last.at.place.col, message);
        }
        memory.store(ctx, id);
    }

    /// Forgets the cursor, the range and the edit of a table.
    pub fn forget(ctx: &Context, id: Id) {
        ctx.data_mut(|data| data.remove::<Memory>(id));
    }

    /// The cell that is being edited: its row's key, its column and what is typed in it.
    pub fn editing(ctx: &Context, id: Id) -> Option<(String, usize, String)> {
        Memory::load(ctx, id).edit.as_ref().map(Editing::shown)
    }

    /// Puts the cursor on a cell, as a click there would.
    pub fn select(ctx: &Context, id: Id, row_key: &str, row: usize, col: usize) {
        let mut memory = Memory::load(ctx, id);
        memory.go_to(Spot { key: row_key.to_owned(), place: Place { row, col } });
        memory.edit = None;
        memory.wants_keyboard = true;
        memory.store(ctx, id);
    }

    /// The range: its first and last row among those shown, and its first and last column.
    pub fn selection(ctx: &Context, id: Id) -> Option<(usize, usize, usize, usize)> {
        let block = Memory::load(ctx, id).block()?;
        Some((*block.rows.start(), *block.rows.end(), *block.cols.start(), *block.cols.end()))
    }
}

/// One frame of a table: what it remembers, what it is about and what comes of it.
struct Pass<'p, S> {
    id: &'p str,
    key: Id,
    memory: Memory,
    source: &'p mut S,
    columns: Vec<GridColumn>,
    rows: Rows,
    out: GridOutput,
}

impl<S: GridSource> Pass<'_, S> {
    /// What has the keyboard while no cell is edited.
    fn keyboard(&self) -> Id {
        self.key.with("keyboard")
    }

    fn editor(&self, at: &Spot) -> Id {
        self.key.with(("editor", &at.key, at.place.col))
    }

    fn kind(&self, source_row: usize, col: usize) -> CellKind {
        let of_column = || self.columns.get(col).map(|column| column.kind.clone());
        self.source.kind(source_row, col).or_else(of_column).unwrap_or(CellKind::ReadOnly)
    }

    fn spot(&self, place: Place) -> Option<Spot> {
        let key = self.source.row_key(self.rows.source(place.row)?).into_owned();
        Some(Spot { key, place })
    }

    /// Takes the keys of this frame. Returns whether the table has the keyboard, or is about to.
    fn before(&mut self, ui: &Ui) -> bool {
        let ctx = ui.ctx();
        let id = self.keyboard();
        // egui keeps the arrows and Tab for a widget from its second frame with the keyboard. In the
        // first one they can take the keyboard away, and here it is taken back.
        let lost = self.memory.held && self.memory.keyed && self.memory.edit.is_none() && !ctx.memory(|m| m.has_focus(id));
        self.memory.wants_keyboard |= lost;
        self.take_keyboard(ctx);
        let in_edit = self.memory.edit.as_ref().is_some_and(|edit| ctx.memory(|m| m.has_focus(self.editor(&edit.at))));
        let in_table = ctx.memory(|m| m.has_focus(id));
        if (in_table || in_edit) && keys::moves(ui) {
            ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
        }
        if in_table && self.memory.edit.is_none() && !Popup::is_any_open(ctx) {
            self.keys(ui);
        }
        in_table || in_edit || self.memory.wants_keyboard
    }

    /// Takes the keyboard if it was asked for. A press gives it to something else at the end of its
    /// frame, so then it waits for the next one.
    fn take_keyboard(&mut self, ctx: &Context) {
        let pressing = ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_released());
        if self.memory.wants_keyboard && self.memory.edit.is_none() && !pressing {
            let id = self.keyboard();
            ctx.memory_mut(|m| {
                m.request_focus(id);
                m.set_focus_lock_filter(id, keys::OURS);
            });
            self.memory.wants_keyboard = false;
        }
    }

    /// Draws the table, and returns the clicks on its cells for when all of them are drawn.
    fn table(&mut self, ui: &mut Ui, empty: &str, widths: Option<Id>, answers: bool, footer: impl FnOnce(&mut Ui, &mut Table<'_>, &mut S)) -> Clicks {
        let dragged: Vec<Option<f32>> = widths.and_then(|key| ui.data_mut(|data| data.get_persisted(key))).unwrap_or_default();
        let columns = self.columns.clone();
        let mut layout: Vec<Column<'_>> =
            columns.iter().enumerate().map(|(index, column)| column.layout(dragged.get(index).copied().flatten())).collect();
        let adds = self.source.can_add_column();
        if adds {
            layout.push(Column::new("", 0.0).icon_only().min_content_width(Tokens::get().form_close_size));
        }
        let mut clicks = Clicks::default();
        table_custom(ui, self.id, &layout, empty, |ui, table| {
            let heading = |ui: &mut Ui, index: usize| self.heading(ui, index);
            match widths {
                Some(key) => table.headers_resizable(ui, key, heading),
                None => table.headers(ui, heading),
            }
            let id = self.keyboard();
            let holder = ui.interact(Rect::from_min_size(ui.cursor().min, vec2(1.0, 1.0)), id, Sense::focusable_noninteractive());
            if holder.has_focus() {
                ui.memory_mut(|m| m.set_focus_lock_filter(id, keys::OURS));
            }
            let mut above = 0;
            for row in self.built(ui) {
                table.skip_rows(ui, row.saturating_sub(above));
                above = row + 1;
                self.row(ui, table, row, answers, adds, &mut clicks);
            }
            table.skip_rows(ui, self.rows.len().saturating_sub(above));
            footer(ui, table, self.source);
            if let Some(label) = self.source.add_row().map(std::borrow::Cow::into_owned) {
                self.out.add_row |= table.add_prompt(ui, &label, &label).clicked();
            }
        });
        clicks
    }

    /// Draws the heading of a column if it is not its name alone. Returns whether it did.
    fn heading(&mut self, ui: &mut Ui, index: usize) -> bool {
        if index >= self.columns.len() {
            crate::add_column_button(ui, |ui| self.source.add_column(ui));
            return true;
        }
        if self.source.header(ui, index) {
            return true;
        }
        // In line with the text of the fields under it.
        if self.columns.get(index).is_some_and(|column| column.kind.is_typed()) {
            ui.add_space(Tokens::get().form_inset);
        }
        false
    }

    /// The rows to build, in order: those in sight, the one that is edited, whose field has the
    /// keyboard, and the one to scroll to.
    fn built(&self, ui: &Ui) -> Vec<usize> {
        let count = self.rows.len();
        let above = |y: f32| ((y - ui.cursor().top()) / table_row_height()).max(0.0);
        let first = (above(ui.clip_rect().top()).floor() as usize).min(count);
        let last = (above(ui.clip_rect().bottom()).ceil() as usize).min(count);
        let edited = self.memory.edit.as_ref().map(|edit| edit.at.place.row);
        let sought = self.memory.cursor.as_ref().filter(|_| self.memory.reveal).map(|at| at.place.row);
        let mut rows: Vec<usize> = (first..last).chain(edited).chain(sought).filter(|row| *row < count).collect();
        rows.sort_unstable();
        rows.dedup();
        rows
    }

    fn row(&mut self, ui: &mut Ui, table: &mut Table<'_>, row: usize, answers: bool, adds: bool, clicks: &mut Clicks) {
        let Some(source_row) = self.rows.source(row) else { return };
        let key = self.source.row_key(source_row).into_owned();
        let mut sought = None;
        table.row_visible(ui, &key, false, true, |cells| {
            for col in 0..self.columns.len() {
                cells.cell(|ui| {
                    let place = Place { row, col };
                    let rect = ui.max_rect();
                    clicks.cells.push((place, rect));
                    clicks.made.extend(self.cell(ui, &Spot { key: key.clone(), place }, source_row, answers));
                    if self.memory.reveal && self.memory.is_cursor(place) {
                        sought = Some(rect);
                    }
                });
            }
            if adds {
                cells.cell(|_| {});
            }
        });
        if let Some(rect) = sought {
            table.reveal_row(rect);
            self.memory.reveal = false;
        }
    }

    /// Does what waited for every cell to be drawn: the move of an edit that was kept, clicks and
    /// the range that is dragged.
    fn after(&mut self, ui: &Ui, clicks: Clicks) {
        match self.memory.after.take() {
            Some(After::Move(step)) => self.go(step),
            Some(After::WriteAll(text)) => self.write_all(&text),
            None => {}
        }
        // A press elsewhere ends the edit, before anything else begins.
        let elsewhere = |click: &Click| self.memory.edit.as_ref().is_some_and(|edit| edit.at.place != click.place);
        if clicks.made.iter().any(elsewhere) {
            self.keep_edit(None);
        }
        for click in clicks.made {
            self.click(click);
        }
        if self.memory.dragging {
            self.drag(ui, &clicks.cells);
        }
        self.take_keyboard(ui.ctx());
        let id = self.keyboard();
        self.memory.held = ui.memory(|m| m.has_focus(id));
        self.memory.keyed = keys::moves(ui);
    }

    fn click(&mut self, click: Click) {
        let Some(at) = self.spot(click.place) else { return };
        let Some(caret) = click.edits else {
            self.memory.move_to(at, click.extends);
            self.memory.dragging = true;
            self.memory.wants_keyboard = true;
            return;
        };
        let Some(source_row) = self.rows.source(click.place.row) else { return };
        if self.kind(source_row, click.place.col).is_typed() {
            let text = self.source.text(source_row, click.place.col).into_owned();
            self.memory.go_to(at.clone());
            self.memory.edit = Some(Editing::new(at, text, caret));
            self.memory.dragging = false;
            self.memory.wants_keyboard = false;
        }
    }

    /// Takes the range to the cell under the pointer.
    fn drag(&mut self, ui: &Ui, cells: &[(Place, Rect)]) {
        let (down, pointer) = ui.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
        self.memory.dragging = down;
        let over = pointer.filter(|_| down).and_then(|pointer| cells.iter().find(|(_, rect)| rect.contains(pointer)));
        if let Some(&(place, _)) = over
            && !self.memory.is_cursor(place)
            && let Some(at) = self.spot(place)
        {
            self.memory.move_to(at, true);
        }
    }
}

/// Where the cells were drawn in a frame, and what was clicked.
#[derive(Default)]
struct Clicks {
    cells: Vec<(Place, Rect)>,
    made: Vec<Click>,
}
