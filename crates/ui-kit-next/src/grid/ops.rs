// SPDX-License-Identifier: MIT OR Apache-2.0
//! Writing cells: commits of the editor and the gestures over a range.

use egui::Ui;

use super::view::View;
use super::{Edit, Gesture, GridSource, RowRef, State};
use crate::grid_tsv::{read_tsv, write_tsv};

/// Whether tick text reads as on.
pub(super) fn ticked(text: &str) -> bool {
    let text = text.trim();
    ["true", "yes", "1"].iter().any(|on| text.eq_ignore_ascii_case(on))
}

pub(super) fn tick_text(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

impl View<'_> {
    /// Whether this frame still has no gesture.
    pub(super) fn free(&self) -> bool {
        self.out.gesture.is_none()
    }

    /// Records the first reason for a refusal and notes it on the cell.
    fn refused(&mut self, state: &mut State, key: &str, col: usize, why: String) {
        state.note(key, col, why.clone());
        self.out.refused.get_or_insert(why);
    }

    /// Writes one cell as one gesture. A refusal is handed back.
    pub(super) fn write<S: GridSource>(
        &mut self,
        source: &mut S,
        state: &mut State,
        (row, col): (usize, usize),
        text: &str,
        by_key: bool,
    ) -> Result<(), String> {
        let Some((src, key)) = self.rows.source(row).map(|src| (src, source.row_key(src).into_owned())) else {
            return Ok(());
        };
        source.set_cell(src, col, text)?;
        state.unnote(&key, col);
        state.committed = Some((key.clone(), col, text.to_owned(), by_key));
        self.out.edits.push(Edit::Set { row: RowRef::Existing(key), col, text: text.to_owned() });
        self.out.gesture = Some(Gesture::Commit);
        self.out.by_key = by_key;
        Ok(())
    }

    /// [`View::write`] for controls, which have nothing to keep open: a refusal is noted.
    pub(super) fn write_or_note<S: GridSource>(&mut self, source: &mut S, state: &mut State, at: (usize, usize), text: &str, by_key: bool) {
        if !self.free() {
            return;
        }
        if let Err(why) = self.write(source, state, at, text, by_key) {
            let key = self.rows.key(source, at.0).unwrap_or_default();
            self.refused(state, &key, at.1, why);
        }
    }

    /// The writable cells of the range, as (shown row, column).
    fn writable<S: GridSource>(&self, source: &S, state: &State) -> Vec<(usize, usize)> {
        let Some((r0, r1, c0, c1)) = state.range() else { return Vec::new() };
        let mut cells = Vec::new();
        for row in r0..=r1 {
            let Some(src) = self.rows.source(row) else { continue };
            for col in c0..=c1 {
                if self.kind(source, src, col).is_some_and(|kind| kind.writable()) {
                    cells.push((row, col));
                }
            }
        }
        cells
    }

    /// Sets one cell within a gesture over many.
    fn put<S: GridSource>(&mut self, source: &mut S, state: &mut State, (row, col): (usize, usize), text: &str) {
        let Some(src) = self.rows.source(row) else { return };
        let Some(kind) = self.kind(source, src, col).filter(|kind| kind.writable()) else { return };
        let text = if kind == super::CellKind::Check { tick_text(ticked(text)) } else { text };
        let key = source.row_key(src).into_owned();
        match source.set_cell(src, col, text) {
            Ok(()) => self.out.edits.push(Edit::Set { row: RowRef::Existing(key), col, text: text.to_owned() }),
            Err(why) => self.refused(state, &key, col, why),
        }
    }

    fn done(&mut self, state: &mut State, gesture: Gesture, by_key: bool) {
        state.committed = None;
        if !self.out.edits.is_empty() {
            self.out.gesture = Some(gesture);
            self.out.by_key = by_key;
        }
    }

    /// The text to every writable cell of the range.
    pub(super) fn write_all<S: GridSource>(&mut self, source: &mut S, state: &mut State, text: &str) {
        if !self.free() {
            return;
        }
        state.notes.clear();
        for cell in self.writable(source, state) {
            self.put(source, state, cell, text);
        }
        self.done(state, Gesture::CommitAll, true);
    }

    pub(super) fn copy<S: GridSource>(&self, ui: &Ui, source: &S, state: &State) {
        let Some((r0, r1, c0, c1)) = state.range() else { return };
        let rows: Vec<Vec<String>> =
            (r0..=r1).filter_map(|row| self.rows.source(row)).map(|src| (c0..=c1).map(|col| source.text(src, col).into_owned()).collect()).collect();
        ui.ctx().copy_text(write_tsv(&rows));
    }

    pub(super) fn clear<S: GridSource>(&mut self, source: &mut S, state: &mut State) {
        if !self.free() {
            return;
        }
        state.notes.clear();
        for (row, col) in self.writable(source, state) {
            let Some(src) = self.rows.source(row) else { continue };
            let key = source.row_key(src).into_owned();
            if source.set_cell(src, col, "").is_ok() {
                self.out.edits.push(Edit::Clear { row: RowRef::Existing(key), col });
            }
        }
        self.done(state, Gesture::Clear, true);
    }

    pub(super) fn paste<S: GridSource>(&mut self, source: &mut S, state: &mut State, text: &str) {
        let block = read_tsv(text);
        let Some((r0, _, c0, _)) = state.range() else { return };
        if !self.free() || block.is_empty() {
            return;
        }
        state.notes.clear();
        if let [row] = block.as_slice()
            && let [value] = row.as_slice()
        {
            for cell in self.writable(source, state) {
                self.put(source, state, cell, value);
            }
            self.done(state, Gesture::Paste, true);
            return;
        }
        let shown = self.rows.len();
        let grows = source.add_row().is_some();
        let columns = self.columns.len();
        let (mut last_row, mut last_col, mut written) = (r0, c0, 0);
        for (i, values) in block.iter().enumerate() {
            let row = r0.saturating_add(i);
            if row >= shown && !grows {
                break;
            }
            written += 1;
            for (col, value) in (c0..columns).zip(values) {
                if row < shown {
                    self.put(source, state, (row, col), value);
                    (last_row, last_col) = (last_row.max(row), last_col.max(col));
                } else if self.columns.get(col).is_some_and(|column| column.kind.writable()) {
                    let value = if self.columns.get(col).is_some_and(|c| c.kind == super::CellKind::Check) {
                        tick_text(ticked(value)).to_owned()
                    } else {
                        value.clone()
                    };
                    self.out.edits.push(Edit::Set { row: RowRef::New(row - shown), col, text: value });
                }
            }
        }
        if written < block.len() {
            let values = [("rows", written.to_string()), ("total", block.len().to_string())];
            let values: Vec<(&str, &str)> = values.iter().map(|(name, value)| (*name, value.as_str())).collect();
            self.out.notice = Some(torno_ui_text::format("ui.grid_paste_cut_off", &values));
        }
        // The pasted block becomes the range.
        if let Some(first) = state.range().and_then(|_| self.spot(source, r0, c0)) {
            let last = self.spot(source, last_row, last_col);
            state.anchor = last;
            state.cursor = Some(first);
        }
        self.done(state, Gesture::Paste, true);
    }

    /// The first row of the range into the rest; a single row takes the one above.
    pub(super) fn fill<S: GridSource>(&mut self, source: &mut S, state: &mut State) {
        let Some((r0, r1, c0, c1)) = state.range() else { return };
        if !self.free() {
            return;
        }
        let (from, first) = if r0 < r1 {
            (r0, r0 + 1)
        } else if r0 > 0 {
            (r0 - 1, r0)
        } else {
            return;
        };
        let Some(src) = self.rows.source(from) else { return };
        state.notes.clear();
        for col in c0..=c1 {
            let value = source.text(src, col).into_owned();
            for row in first..=r1 {
                self.put(source, state, (row, col), &value);
            }
        }
        self.done(state, Gesture::Fill, true);
    }
}
