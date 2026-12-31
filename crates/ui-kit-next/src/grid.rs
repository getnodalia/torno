// SPDX-License-Identifier: MIT OR Apache-2.0
//! Keyboard-navigable, virtualized spreadsheet-style data grid controller.

mod ops;
mod source;
mod view;

pub use source::{CellEditor, CellKind, Edit, Gesture, GridColumn, GridOutput, GridSource, RowRef};

use egui::{Context, Id, Ui};

use crate::table::{self, Column, Table};

const MAX_CELL_NOTES: usize = 1000;

/// Temp-data key indicating whether a default cell editor should enable expression completion.
pub(super) fn expression_cell(editor: Id) -> Id {
    editor.with("expression")
}

/// Stable grid cell address pairing row key with current visible coordinates.
#[derive(Clone, Debug)]
pub(super) struct Spot {
    pub(super) key: String,
    pub(super) row: usize,
    pub(super) col: usize,
}

/// Active inline editor session persisted across frames while typing in a cell.
#[derive(Clone)]
pub(super) struct Editing {
    pub(super) at: Spot,
    pub(super) text: String,
    pub(super) original: String,
    pub(super) fresh: bool,
    pub(super) select_all: bool,
    pub(super) click: Option<f32>,
    pub(super) error: Option<String>,
    pub(super) skip: usize,
}

/// Persistent interactive state for one grid instance.
#[derive(Clone, Default)]
pub(super) struct State {
    pub(super) cursor: Option<Spot>,
    pub(super) anchor: Option<Spot>,
    pub(super) edit: Option<Editing>,
    pub(super) notes: Vec<(String, usize, String)>,
    pub(super) committed: Option<(String, usize, String, bool)>,
    pub(super) refusal: Option<String>,
    pub(super) take: bool,
    pub(super) scroll: bool,
    pub(super) drag: bool,
    pub(super) selection: Option<(usize, usize, usize, usize)>,
}

impl State {
    /// Stores or replaces an inline error note on `(key, col)`, evicting oldest entries past capacity.
    pub(super) fn note(&mut self, key: &str, col: usize, words: String) {
        self.unnote(key, col);
        while self.notes.len() >= MAX_CELL_NOTES {
            self.notes.remove(0);
        }
        self.notes.push((key.to_owned(), col, words));
    }

    /// Removes any stored note attached to `(key, col)`.
    pub(super) fn unnote(&mut self, key: &str, col: usize) {
        self.notes.retain(|(entry_key, entry_col, _)| entry_key != key || *entry_col != col);
    }

    /// Normalized rectangular selection bounds `(row_min, row_max, col_min, col_max)` in visible coordinates.
    pub(super) fn range(&self) -> Option<(usize, usize, usize, usize)> {
        let head = self.cursor.as_ref()?;
        let tail = self.anchor.as_ref().unwrap_or(head);
        Some((head.row.min(tail.row), head.row.max(tail.row), head.col.min(tail.col), head.col.max(tail.col)))
    }
}

/// Mapping between visible row positions and underlying [`GridSource`] indices.
pub(super) enum Rows {
    All(usize),
    Filtered(Vec<usize>),
}

impl Rows {
    fn from_source(total: usize, keep: Option<&dyn Fn(usize) -> bool>) -> Self {
        match keep {
            None => Self::All(total),
            Some(predicate) => Self::Filtered((0..total).filter(|&idx| predicate(idx)).collect()),
        }
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::All(count) => *count,
            Self::Filtered(indices) => indices.len(),
        }
    }

    pub(super) fn source(&self, at: usize) -> Option<usize> {
        match self {
            Self::All(count) => (at < *count).then_some(at),
            Self::Filtered(indices) => indices.get(at).copied(),
        }
    }

    pub(super) fn key<S: GridSource>(&self, source: &S, at: usize) -> Option<String> {
        let src_row = self.source(at)?;
        Some(source.row_key(src_row).into_owned())
    }

    pub(super) fn find<S: GridSource>(&self, source: &S, key: &str, hint: usize) -> Option<usize> {
        if let Some(src_row) = self.source(hint)
            && source.row_key(src_row).as_ref() == key
        {
            return Some(hint);
        }
        (0..self.len()).find(|&shown| self.source(shown).is_some_and(|src_row| source.row_key(src_row).as_ref() == key))
    }
}

/// Builder and frame entry point for rendering a [`GridSource`].
pub struct Grid<'a> {
    id: &'a str,
    state_id: Option<Id>,
    empty_text: &'a str,
    resize_key: Option<Id>,
    row_filter: Option<&'a dyn Fn(usize) -> bool>,
}

impl<'a> Grid<'a> {
    /// Creates a new grid identified by `id`.
    pub fn new(id: &'a str) -> Self {
        Self { id, state_id: None, empty_text: "", resize_key: None, row_filter: None }
    }

    /// Overrides the egui temp-data key used to store interactive grid state.
    pub fn state(mut self, id: Id) -> Self {
        self.state_id = Some(id);
        self
    }

    /// Canonical state identifier derived from a grid string `id`.
    pub fn state_of(id: &str) -> Id {
        Id::unique(("torno_grid", id))
    }

    /// Sets the message displayed when no rows are visible.
    pub fn empty(mut self, text: &'a str) -> Self {
        self.empty_text = text;
        self
    }

    /// Enables draggable column dividers persisted under `key`.
    pub fn resizable(mut self, key: Id) -> Self {
        self.resize_key = Some(key);
        self
    }

    /// Displays only source rows for which `keep(source_row)` returns `true`.
    pub fn filter(mut self, keep: &'a dyn Fn(usize) -> bool) -> Self {
        self.row_filter = Some(keep);
        self
    }

    /// Renders the grid with no custom footer rows.
    pub fn show<S: GridSource>(self, ui: &mut Ui, source: &mut S) -> GridOutput {
        self.show_with(ui, source, |_, _, _| {})
    }

    /// Renders the grid and invokes `footer` inside the table body after all visible data rows.
    pub fn show_with<S: GridSource>(self, ui: &mut Ui, source: &mut S, footer: impl FnOnce(&mut Ui, &mut Table<'_>, &mut S)) -> GridOutput {
        let state_id = self.state_id.unwrap_or_else(|| Self::state_of(self.id));
        let schema = source.columns();
        let visible_rows = Rows::from_source(source.row_count(), self.row_filter);
        let mut state = ui.data(|store| store.get_temp::<State>(state_id)).unwrap_or_default();

        let mut frame = view::View::new(self.id, state_id, &schema, &visible_rows);
        frame.settle(source, &mut state);
        frame.keyboard(ui, source, &mut state);

        let mut table_cols: Vec<Column<'_>> = schema
            .iter()
            .map(|col| {
                let mut desc = Column::new(col.label.as_str(), col.weight).min_content_width(col.min_content);
                if col.flex {
                    desc = desc.flex();
                }
                if col.icon_only {
                    desc = desc.icon_only();
                }
                desc
            })
            .collect();
        if source.can_add_column() {
            table_cols.push(Column::new("", 0.0).icon_only().min_content_width(crate::row_height()));
        }

        let resize_key = self.resize_key;
        table::table_custom(ui, self.id, &table_cols, self.empty_text, |body_ui, tbl| {
            let mut draw_header = |header_ui: &mut Ui, idx: usize| frame.heading(header_ui, source, idx);
            if let Some(key) = resize_key {
                tbl.headers_resizable(body_ui, key, &mut draw_header);
            } else {
                tbl.headers(body_ui, &mut draw_header);
            }
            frame.rows(body_ui, tbl, source, &mut state);
            footer(body_ui, tbl, source);
            if let Some(prompt) = source.add_row()
                && tbl.add_prompt(body_ui, prompt.as_ref(), "").clicked()
            {
                frame.out.add_row = true;
            }
        });

        frame.finish(ui, &mut state);
        ui.data_mut(|store| store.insert_temp(state_id, state));
        frame.out
    }

    /// Rejects the previous frame's committed edit with `message`, reopening or annotating the cell next frame.
    pub fn refuse(ctx: &Context, id: Id, message: &str) {
        ctx.data_mut(|store| {
            let state = store.get_temp_mut_or_default::<State>(id);
            state.refusal = Some(message.to_owned());
        });
        ctx.request_repaint();
    }

    /// Discards all stored interactive state for grid `id`.
    pub fn forget(ctx: &Context, id: Id) {
        ctx.data_mut(|store| store.remove::<State>(id));
    }

    /// Returns `(row_key, col, buffer)` if an inline editor is currently open.
    pub fn editing(ctx: &Context, id: Id) -> Option<(String, usize, String)> {
        ctx.data(|store| {
            let state = store.get_temp::<State>(id)?;
            let edit = state.edit?;
            Some((edit.at.key, edit.at.col, edit.text))
        })
    }

    /// Moves selection and keyboard focus programmatically to `(row_key, row, col)`.
    pub fn select(ctx: &Context, id: Id, row_key: &str, row: usize, col: usize) {
        let target = Spot { key: row_key.to_owned(), row, col };
        ctx.data_mut(|store| {
            let state = store.get_temp_mut_or_default::<State>(id);
            state.cursor = Some(target.clone());
            state.anchor = Some(target);
            state.edit = None;
            state.take = true;
            state.scroll = true;
        });
        ctx.request_repaint();
    }

    /// Returns the last settled normalized selection range `(r0, r1, c0, c1)` in visible row indices.
    pub fn selection(ctx: &Context, id: Id) -> Option<(usize, usize, usize, usize)> {
        ctx.data(|store| store.get_temp::<State>(id).and_then(|state| state.selection))
    }
}
