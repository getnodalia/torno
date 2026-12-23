//! What a table remembers from one frame to the next, and where things are in it.
use super::source::GridSource;
use egui::{Context, Id};
use std::ops::RangeInclusive;

/// A cell among the rows that show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Place {
    pub row: usize,
    pub col: usize,
}

/// A cell by its row's key. The place is for when that row is gone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Spot {
    pub key: String,
    pub place: Place,
}

/// The cells between two, with both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Block {
    pub rows: RangeInclusive<usize>,
    pub cols: RangeInclusive<usize>,
}

impl Block {
    fn between(a: Place, b: Place) -> Self {
        Self { rows: a.row.min(b.row)..=a.row.max(b.row), cols: a.col.min(b.col)..=a.col.max(b.col) }
    }

    pub fn contains(&self, place: Place) -> bool {
        self.rows.contains(&place.row) && self.cols.contains(&place.col)
    }

    pub fn is_one_cell(&self) -> bool {
        self.rows.start() == self.rows.end() && self.cols.start() == self.cols.end()
    }

    /// Its cells, along each row.
    pub fn places(&self) -> impl Iterator<Item = Place> + use<> {
        let cols = self.cols.clone();
        self.rows.clone().flat_map(move |row| cols.clone().map(move |col| Place { row, col }))
    }
}

/// The rows that show, as rows of the source.
pub(super) enum Rows {
    All(usize),
    Kept(Vec<usize>),
}

impl Rows {
    pub fn new(count: usize, keep: Option<&dyn Fn(usize) -> bool>) -> Self {
        keep.map_or(Self::All(count), |keep| Self::Kept((0..count).filter(|row| keep(*row)).collect()))
    }

    pub fn len(&self) -> usize {
        match self {
            Self::All(count) => *count,
            Self::Kept(rows) => rows.len(),
        }
    }

    pub fn source(&self, row: usize) -> Option<usize> {
        match self {
            Self::All(count) => (row < *count).then_some(row),
            Self::Kept(rows) => rows.get(row).copied(),
        }
    }
}

/// Where the text cursor is when an edit begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Caret {
    /// With the whole text selected.
    All,
    End,
    /// Before this character.
    At(usize),
}

/// An edit that is under way.
#[derive(Clone, Debug)]
pub(super) struct Editing {
    pub at: Spot,
    pub text: String,
    /// Until its field is drawn with it.
    pub caret: Option<Caret>,
    /// For how many frames its field has not had the keyboard. None before it first does.
    pub without_keyboard: Option<u8>,
    /// Why it could not be kept.
    pub message: Option<String>,
}

impl Editing {
    pub fn new(at: Spot, text: String, caret: Caret) -> Self {
        Self { at, text, caret: Some(caret), without_keyboard: None, message: None }
    }

    /// Its row's key, its column and its text.
    pub fn shown(&self) -> (String, usize, String) {
        (self.at.key.clone(), self.at.place.col, self.text.clone())
    }
}

/// How far the cursor goes.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Step {
    pub rows: isize,
    pub cols: isize,
    /// From the end of a row to the next one.
    pub wraps: bool,
    /// Takes the range with it.
    pub extends: bool,
}

/// What an edit that was kept leaves for when every cell is drawn: those out of sight are not drawn,
/// but are part of the range.
#[derive(Clone, Debug)]
pub(super) enum After {
    Move(Step),
    WriteAll(String),
}

/// The edit of one cell that was last kept, in case its command is refused.
#[derive(Clone, Debug)]
pub(super) struct Kept {
    pub at: Spot,
    pub text: String,
    pub by_key: bool,
}

/// Why a cell would not have what was written in it.
#[derive(Clone, Debug)]
struct Refusal {
    key: String,
    col: usize,
    message: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Memory {
    pub cursor: Option<Spot>,
    /// The other end of the range.
    pub anchor: Option<Spot>,
    pub edit: Option<Editing>,
    /// The range is being dragged.
    pub dragging: bool,
    pub last: Option<Kept>,
    /// The table is to have the keyboard as soon as it can.
    pub wants_keyboard: bool,
    /// The cursor is to be scrolled to.
    pub reveal: bool,
    pub after: Option<After>,
    /// It had the keyboard when the last frame ended, and that frame had a key that moves.
    pub held: bool,
    pub keyed: bool,
    refusals: Vec<Refusal>,
}

impl Memory {
    pub fn load(ctx: &Context, id: Id) -> Self {
        ctx.data(|data| data.get_temp(id)).unwrap_or_default()
    }

    pub fn store(self, ctx: &Context, id: Id) {
        ctx.data_mut(|data| data.insert_temp(id, self));
    }

    pub fn is_cursor(&self, place: Place) -> bool {
        self.cursor.as_ref().is_some_and(|at| at.place == place)
    }

    pub fn is_edited(&self, place: Place) -> bool {
        self.edit.as_ref().is_some_and(|edit| edit.at.place == place)
    }

    /// Puts the cursor on a cell and the range with it.
    pub fn go_to(&mut self, at: Spot) {
        self.move_to(at, false);
    }

    /// Puts the cursor on a cell. If it `extends`, the range goes on from where it began.
    pub fn move_to(&mut self, at: Spot, extends: bool) {
        if !extends || self.cursor.is_none() || self.anchor.is_none() {
            self.anchor = Some(at.clone());
        }
        self.cursor = Some(at);
    }

    /// The range, which is one cell at the least.
    pub fn block(&self) -> Option<Block> {
        let cursor = self.cursor.as_ref()?;
        Some(Block::between(cursor.place, self.anchor.as_ref().unwrap_or(cursor).place))
    }

    pub fn refusal(&self, key: &str, col: usize) -> Option<&str> {
        self.refusals.iter().find(|refusal| refusal.col == col && refusal.key == key).map(|refusal| refusal.message.as_str())
    }

    pub fn note_refusal(&mut self, key: &str, col: usize, message: &str) {
        self.refusals.push(Refusal { key: key.to_owned(), col, message: message.to_owned() });
    }

    pub fn forget_refusal(&mut self, key: &str, col: usize) {
        self.refusals.retain(|refusal| refusal.col != col || refusal.key != key);
    }

    pub fn forget_refusals(&mut self) {
        self.refusals.clear();
    }
}

impl<S: GridSource> super::Pass<'_, S> {
    /// Finds the cells remembered among the rows there are now. An edit of a row that is gone ends;
    /// the cursor stays where it was, on the row that took its place.
    pub(super) fn find_spots(&mut self) {
        self.memory.cursor = self.memory.cursor.take().and_then(|at| self.nearest(at));
        let anchor = self.memory.anchor.take().filter(|_| self.memory.cursor.is_some());
        self.memory.anchor = anchor.and_then(|at| self.nearest(at));
        self.memory.edit = self.memory.edit.take().and_then(|edit| {
            let at = self.nearest(edit.at.clone())?;
            (at.key == edit.at.key).then_some(Editing { at, ..edit })
        });
    }

    fn nearest(&self, at: Spot) -> Option<Spot> {
        let last = Place { row: self.rows.len().checked_sub(1)?, col: self.columns.len().checked_sub(1)? };
        let place = Place { row: at.place.row.min(last.row), col: at.place.col.min(last.col) };
        let is_row = |row: usize| self.rows.source(row).is_some_and(|row| self.source.row_key(row) == at.key.as_str());
        // Where it was, most of the time.
        let row = if is_row(place.row) { Some(place.row) } else { (0..self.rows.len()).find(|row| is_row(*row)) };
        self.spot(Place { row: row.unwrap_or(place.row), ..place })
    }

    /// Moves the cursor, as far as there are cells.
    pub(super) fn go(&mut self, step: Step) {
        let (rows, cols) = (self.rows.len() as isize, self.columns.len() as isize);
        if rows == 0 || cols == 0 {
            return;
        }
        let from = self.memory.cursor.as_ref().map(|at| at.place).unwrap_or_default();
        let (mut row, mut col) = ((from.row as isize).saturating_add(step.rows), (from.col as isize).saturating_add(step.cols));
        if step.wraps && col >= cols && row + 1 < rows {
            (row, col) = (row + 1, 0);
        } else if step.wraps && col < 0 && row > 0 {
            (row, col) = (row - 1, cols - 1);
        }
        let place = Place { row: row.clamp(0, rows - 1) as usize, col: col.clamp(0, cols - 1) as usize };
        if let Some(at) = self.spot(place) {
            self.memory.move_to(at, step.extends);
            self.memory.reveal = true;
        }
    }
}
