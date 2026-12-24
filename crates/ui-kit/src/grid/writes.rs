//! Writing in cells, one or a whole range.
use super::memory::{Block, Kept, Place, Spot};
use super::source::{Edit, Gesture, GridSource, RowRef};
use crate::grid_tsv::read_tsv;

/// Whether the text of a tick says that it is on.
pub(super) fn ticked(text: &str) -> bool {
    let text = text.trim();
    ["true", "yes", "1"].iter().any(|on| text.eq_ignore_ascii_case(on))
}

impl<S: GridSource> super::Pass<'_, S> {
    /// Writes in a cell what was picked in it.
    pub(super) fn write_one(&mut self, at: &Spot, source_row: usize, text: &str) {
        self.memory.go_to(at.clone());
        let col = at.place.col;
        match self.source.set_cell(source_row, col, text) {
            Ok(()) => {
                self.memory.last = Some(Kept { at: at.clone(), text: text.to_owned(), by_key: false });
                self.out.edits = vec![Edit::Set { row: RowRef::Existing(at.key.clone()), col, text: text.to_owned() }];
                self.out.gesture = Some(Gesture::Commit);
            }
            Err(message) => {
                self.memory.note_refusal(&at.key, col, &message);
                self.out.refused = Some(message);
            }
        }
    }

    /// The change that has a cell say `text`, or be empty without it. None if it cannot be written
    /// in, says that already or the source will not have it, which is noted on the cell.
    fn change(&mut self, Place { row, col }: Place, text: Option<&str>) -> Option<Edit> {
        let source_row = self.rows.source(row)?;
        let is_written = col < self.columns.len() && self.kind(source_row, col).is_written();
        if !is_written || text.is_some_and(|text| self.source.text(source_row, col) == text) {
            return None;
        }
        let key = self.source.row_key(source_row).into_owned();
        if let Err(message) = self.source.set_cell(source_row, col, text.unwrap_or("")) {
            self.memory.note_refusal(&key, col, &message);
            self.out.refused.get_or_insert(message);
            return None;
        }
        self.memory.forget_refusal(&key, col);
        let row = RowRef::Existing(key);
        Some(match text {
            Some(text) => Edit::Set { row, col, text: text.to_owned() },
            None => Edit::Clear { row, col },
        })
    }

    /// Hands `edits` back as what `gesture` did, if there are any.
    fn did(&mut self, gesture: Gesture, edits: Vec<Edit>) {
        if !edits.is_empty() {
            self.out.edits = edits;
            self.out.gesture = Some(gesture);
        }
    }

    /// Writes an edit in the whole range.
    pub(super) fn write_all(&mut self, text: &str) {
        let Some(block) = self.memory.block() else { return };
        self.memory.forget_refusals();
        self.out.edits = block.places().filter_map(|place| self.change(place, Some(text))).collect();
    }

    pub(super) fn clear(&mut self, block: &Block) {
        self.memory.forget_refusals();
        let edits = block.places().filter_map(|place| self.change(place, None)).collect();
        self.did(Gesture::Clear, edits);
    }

    pub(super) fn tick(&mut self, place: Place, text: &str) {
        let edits = self.change(place, Some(text)).into_iter().collect();
        self.did(Gesture::Commit, edits);
    }

    /// Writes the first row of the range in the others. A range of one row takes the one above it.
    pub(super) fn fill_down(&mut self, block: &Block) {
        let (first, last) = (*block.rows.start(), *block.rows.end());
        let from = if first == last { first.checked_sub(1) } else { Some(first) };
        let Some((from, source_row)) = from.and_then(|row| Some((row, self.rows.source(row)?))) else { return };
        self.memory.forget_refusals();
        let mut edits = Vec::new();
        for col in block.cols.clone() {
            let text = self.source.text(source_row, col).into_owned();
            edits.extend((from + 1..=last).filter_map(|row| self.change(Place { row, col }, Some(&text))));
        }
        self.did(Gesture::Fill, edits);
    }

    /// Pastes the cells in `text`. One goes in the whole range; more go from its first cell on, in
    /// new rows after the last if there can be any.
    pub(super) fn paste(&mut self, block: &Block, text: &str) {
        self.memory.forget_refusals();
        let lines = read_tsv(text);
        let edits = match lines.as_slice() {
            [line] if line.len() == 1 => {
                let text = line.first().map_or("", String::as_str);
                block.places().filter_map(|place| self.change(place, Some(text))).collect()
            }
            _ => self.paste_lines(block, &lines),
        };
        self.did(Gesture::Paste, edits);
    }

    fn paste_lines(&mut self, block: &Block, lines: &[Vec<String>]) -> Vec<Edit> {
        let (first_row, first_col) = (*block.rows.start(), *block.cols.start());
        let there = self.rows.len().saturating_sub(first_row);
        let adds = self.source.add_row().is_some();
        let mut edits = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            for (col, text) in (first_col..self.columns.len()).zip(line) {
                if index < there {
                    edits.extend(self.change(Place { row: first_row + index, col }, Some(text)));
                } else if adds && self.columns.get(col).is_some_and(|column| column.kind.is_written()) {
                    edits.push(Edit::Set { row: RowRef::New(index - there), col, text: text.clone() });
                }
            }
        }
        if !adds && lines.len() > there {
            let counts = [("rows", &*there.to_string()), ("total", &*lines.len().to_string())];
            self.out.notice = Some(torno_ui_text::format("ui.grid_paste_cut_off", &counts));
        }
        // What was pasted is the range now.
        let width = lines.iter().map(Vec::len).max().unwrap_or(0);
        let last = |first: usize, count: usize, len: usize| (first + count.max(1) - 1).min(len.saturating_sub(1));
        let corner = Place { row: last(first_row, lines.len(), self.rows.len()), col: last(first_col, width, self.columns.len()) };
        if let Some(anchor) = self.spot(Place { row: first_row, col: first_col }) {
            self.memory.go_to(anchor);
        }
        if let Some(cursor) = self.spot(corner) {
            self.memory.move_to(cursor, true);
        }
        edits
    }
}
