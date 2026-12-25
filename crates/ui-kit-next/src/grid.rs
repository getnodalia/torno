// SPDX-License-Identifier: MIT OR Apache-2.0
//! An editable grid over data the caller owns: a cursor and a range, editing, the clipboard and
//! filling, reported as edits for the caller to apply. Only the rows in view are built.

mod ops;
mod source;
mod view;

use egui::{Context, Id, Ui};

pub use source::{CellEditor, CellKind, Edit, Gesture, GridColumn, GridOutput, GridSource, RowRef};

use crate::table::{Column, Table, table_custom};

/// Cells whose refusal is kept at once.
const MAX_NOTES: usize = 1000;

/// A cell by the key of its row, with where that row was last shown.
#[derive(Clone, Debug)]
struct Spot {
    key: String,
    row: usize,
    col: usize,
}

#[derive(Clone)]
struct Editing {
    at: Spot,
    text: String,
    original: String,
    /// Not drawn yet: takes the keyboard when it is.
    fresh: bool,
    select_all: bool,
    /// Where the click that started it was, from the left of the cell.
    click: Option<f32>,
    /// Why the source refused it, while it stays open.
    error: Option<String>,
    /// Events of this frame that were used before the edit began.
    skip: usize,
}

/// What a grid keeps between frames.
#[derive(Clone, Default)]
struct State {
    cursor: Option<Spot>,
    anchor: Option<Spot>,
    edit: Option<Editing>,
    notes: Vec<(String, usize, String)>,
    /// The last commit of one cell: row key, column, text, whether by key.
    committed: Option<(String, usize, String, bool)>,
    /// Why the owner's command failed after that commit.
    refusal: Option<String>,
    /// Takes the keyboard next.
    take: bool,
    scroll: bool,
    drag: bool,
    selection: Option<(usize, usize, usize, usize)>,
}

impl State {
    fn note(&mut self, key: &str, col: usize, words: String) {
        self.unnote(key, col);
        if self.notes.len() >= MAX_NOTES {
            self.notes.remove(0);
        }
        self.notes.push((key.to_owned(), col, words));
    }

    fn unnote(&mut self, key: &str, col: usize) {
        self.notes.retain(|(k, c, _)| !(k == key && *c == col));
    }

    /// The range between anchor and cursor: first and last row, first and last column.
    fn range(&self) -> Option<(usize, usize, usize, usize)> {
        let cursor = self.cursor.as_ref()?;
        let anchor = self.anchor.as_ref().unwrap_or(cursor);
        Some((cursor.row.min(anchor.row), cursor.row.max(anchor.row), cursor.col.min(anchor.col), cursor.col.max(anchor.col)))
    }
}

/// The source rows that are shown, in order.
enum Rows {
    All(usize),
    Kept(Vec<usize>),
}

impl Rows {
    fn len(&self) -> usize {
        match self {
            Rows::All(len) => *len,
            Rows::Kept(rows) => rows.len(),
        }
    }

    /// The source row shown at `at`.
    fn source(&self, at: usize) -> Option<usize> {
        match self {
            Rows::All(len) => (at < *len).then_some(at),
            Rows::Kept(rows) => rows.get(at).copied(),
        }
    }

    fn key<S: GridSource>(&self, source: &S, at: usize) -> Option<String> {
        self.source(at).map(|row| source.row_key(row).into_owned())
    }

    /// Where the row named `key` is shown, looking first where it was.
    fn find<S: GridSource>(&self, source: &S, key: &str, was: usize) -> Option<usize> {
        let is = |at: usize| self.source(at).is_some_and(|row| source.row_key(row) == key);
        if is(was) { Some(was) } else { (0..self.len()).find(|at| is(*at)) }
    }
}

/// The temporary fact that the cell edited under this id holds an expression.
fn expression_cell(editor: Id) -> Id {
    editor.with("expression")
}

pub struct Grid<'a> {
    id: &'a str,
    state: Option<Id>,
    empty: &'a str,
    resizable: Option<Id>,
    filter: Option<&'a dyn Fn(usize) -> bool>,
}

impl<'a> Grid<'a> {
    pub fn new(id: &'a str) -> Self {
        Self { id, state: None, empty: "", resizable: None, filter: None }
    }

    pub fn state(mut self, id: Id) -> Self {
        self.state = Some(id);
        self
    }

    pub fn state_of(id: &str) -> Id {
        Id::unique(("torno_grid", id))
    }

    pub fn empty(mut self, text: &'a str) -> Self {
        self.empty = text;
        self
    }

    pub fn resizable(mut self, key: Id) -> Self {
        self.resizable = Some(key);
        self
    }

    /// Shows only the source rows `keep` accepts.
    pub fn filter(mut self, keep: &'a dyn Fn(usize) -> bool) -> Self {
        self.filter = Some(keep);
        self
    }

    pub fn show<S: GridSource>(self, ui: &mut Ui, source: &mut S) -> GridOutput {
        self.show_with(ui, source, |_, _, _| {})
    }

    /// [`Grid::show`], with further rows drawn by `footer` after the last one.
    pub fn show_with<S: GridSource>(self, ui: &mut Ui, source: &mut S, footer: impl FnOnce(&mut Ui, &mut Table<'_>, &mut S)) -> GridOutput {
        let state_id = self.state.unwrap_or_else(|| Self::state_of(self.id));
        let grid_columns = source.columns();
        let count = source.row_count();
        let rows = match self.filter {
            Some(keep) => Rows::Kept((0..count).filter(|row| keep(*row)).collect()),
            None => Rows::All(count),
        };
        let mut state: State = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
        let mut view = view::View::new(self.id, state_id, &grid_columns, &rows);
        view.settle(source, &mut state);
        view.keyboard(ui, source, &mut state);

        let mut columns: Vec<Column<'_>> = grid_columns
            .iter()
            .map(|column| {
                let mut out = Column::new(&column.label, column.weight).min_content_width(column.min_content);
                if column.flex {
                    out = out.flex();
                }
                if column.icon_only {
                    out = out.icon_only();
                }
                out
            })
            .collect();
        let adds_columns = source.can_add_column();
        if adds_columns {
            columns.push(Column::new("", 0.0).icon_only().min_content_width(crate::row_height()));
        }
        table_custom(ui, self.id, &columns, self.empty, |ui, table| {
            {
                let header = |ui: &mut Ui, col: usize| view.heading(ui, source, col);
                match self.resizable {
                    Some(key) => table.headers_resizable(ui, key, header),
                    None => table.headers(ui, header),
                }
            }
            view.rows(ui, table, source, &mut state);
            footer(ui, table, source);
            if let Some(prompt) = source.add_row().map(|words| words.into_owned())
                && table.add_prompt(ui, &prompt, "").clicked()
            {
                view.out.add_row = true;
            }
        });
        view.finish(ui, &mut state);
        let out = view.out;
        ui.data_mut(|d| d.insert_temp(state_id, state));
        out
    }

    /// The owner's command for the last edit failed: the edit opens again, or its cell says why.
    pub fn refuse(ctx: &Context, id: Id, message: &str) {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<State>(id).refusal = Some(message.to_owned()));
        ctx.request_repaint();
    }

    pub fn forget(ctx: &Context, id: Id) {
        ctx.data_mut(|d| d.remove::<State>(id));
    }

    /// The row key, column and text of the cell being edited.
    pub fn editing(ctx: &Context, id: Id) -> Option<(String, usize, String)> {
        ctx.data(|d| d.get_temp::<State>(id)).and_then(|state| state.edit).map(|edit| (edit.at.key, edit.at.col, edit.text))
    }

    /// Moves the cursor, drops any edit and takes the keyboard.
    pub fn select(ctx: &Context, id: Id, row_key: &str, row: usize, col: usize) {
        ctx.data_mut(|d| {
            let state = d.get_temp_mut_or_default::<State>(id);
            let spot = Spot { key: row_key.to_owned(), row, col };
            state.cursor = Some(spot.clone());
            state.anchor = Some(spot);
            state.edit = None;
            state.take = true;
            state.scroll = true;
        });
        ctx.request_repaint();
    }

    /// First and last row, first and last column of the selection, in shown rows.
    pub fn selection(ctx: &Context, id: Id) -> Option<(usize, usize, usize, usize)> {
        ctx.data(|d| d.get_temp::<State>(id)).and_then(|state| state.selection)
    }
}
