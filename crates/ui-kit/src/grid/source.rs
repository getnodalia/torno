//! What a table is about: its columns, its data and what comes back from it.
use crate::{Column, cell_editor, expressions};
use egui::{Id, Response, Ui};
use std::borrow::Cow;

/// What a cell holds: how it is drawn and edited, and what can be pasted in it.
#[derive(Clone, Debug, PartialEq)]
pub enum CellKind {
    Text,
    /// A number at the right of its cell. Its text has its unit ("20 mm"), in the edit too.
    Number {
        unit: String,
    },
    /// In the host's language, which completes it ([`crate::install_expressions`]).
    Expression,
    /// One of these, from a list.
    Choice(Vec<String>),
    /// A tick, whose text is `true` or `false`.
    Check,
    /// To read and copy.
    ReadOnly,
    /// What the source draws ([`GridSource::draw`]), such as a button. Copied as its text.
    Custom,
}

impl CellKind {
    /// Whether it is edited in a field.
    pub(super) fn is_typed(&self) -> bool {
        matches!(self, Self::Text | Self::Number { .. } | Self::Expression)
    }

    /// Whether a paste, a fill and a clear write in it.
    pub(super) fn is_written(&self) -> bool {
        self.is_typed() || matches!(self, Self::Choice(_) | Self::Check)
    }
}

/// A column: its key, for handles, its name, its cells and how it shares the width ([`Column`]).
#[derive(Clone, Debug)]
pub struct GridColumn {
    pub(super) key: String,
    pub(super) label: String,
    pub(super) kind: CellKind,
    pub(super) edit_on_click: bool,
    weight: f32,
    least: f32,
    flex: bool,
    icon_only: bool,
}

impl GridColumn {
    /// A column headed `label`, which is translated, as wide as its `weight` among the others.
    pub fn new(key: &str, label: &str, weight: f32, kind: CellKind) -> Self {
        let (key, label) = (key.to_owned(), label.to_owned());
        Self { key, label, kind, weight, edit_on_click: false, least: 0.0, flex: false, icon_only: false }
    }

    /// Takes the width that is left, as [`Column::flex`].
    pub fn flex(self) -> Self {
        Self { flex: true, ..self }
    }

    /// Is no narrower than what is in its cells, as [`Column::min_content_width`].
    pub fn min_content_width(self, width: f32) -> Self {
        Self { least: width, ..self }
    }

    /// Does not show its name, as [`Column::icon_only`].
    pub fn icon_only(self) -> Self {
        Self { icon_only: true, ..self }
    }

    /// Edits a cell with one click, where it lands in the text, as in a form.
    pub fn edit_on_click(self) -> Self {
        Self { edit_on_click: true, ..self }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    /// The column of the table, `dragged` to a width or not.
    pub(super) fn layout(&self, dragged: Option<f32>) -> Column<'_> {
        let column = Column::new(&self.label, self.weight).min_content_width(self.least).manual_width(dragged);
        let column = if self.flex { column.flex() } else { column };
        if self.icon_only { column.icon_only() } else { column }
    }
}

/// The row of an edit: one there is, by its key, or one a paste needs after the last (0 is the
/// first of those). New ones only come up where the source can add rows ([`GridSource::add_row`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowRef {
    Existing(String),
    New(usize),
}

/// A change to a cell. `col` is its place in [`GridSource::columns`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Set { row: RowRef, col: usize, text: String },
    Clear { row: RowRef, col: usize },
}

impl Edit {
    pub fn row(&self) -> &RowRef {
        let (Self::Set { row, .. } | Self::Clear { row, .. }) = self;
        row
    }

    pub fn col(&self) -> usize {
        let (Self::Set { col, .. } | Self::Clear { col, .. }) = self;
        *col
    }

    /// What the cell is to say.
    pub fn text(&self) -> &str {
        if let Self::Set { text, .. } = self { text } else { "" }
    }
}

/// What a person did to make a list of edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Kept the edit of one cell, picked from its list or ticked it.
    Commit,
    /// Wrote one text in the whole range.
    CommitAll,
    Paste,
    Fill,
    Clear,
}

/// What was done in a frame.
#[derive(Debug, Default)]
pub struct GridOutput {
    /// The changes, to make in one step.
    pub edits: Vec<Edit>,
    pub gesture: Option<Gesture>,
    /// It was a key that kept the edit, and not going elsewhere.
    pub by_key: bool,
    /// Why the source would not have one of the changes ([`GridSource::set_cell`]).
    pub refused: Option<String>,
    /// Something to say about it, such as that a paste did not fit.
    pub notice: Option<String>,
    /// The cell that is being edited: its row's key, its column and its text up to now.
    pub editing: Option<(String, usize, String)>,
    /// The cell whose edit Escape dropped: its row's key and its column.
    pub cancelled: Option<(String, usize)>,
    /// The button for a new row was pressed.
    pub add_row: bool,
}

/// The field a source drew ([`GridSource::editor`]).
pub struct CellEditor {
    pub response: Response,
    /// It had a use of its own for this frame's keys, such as taking a suggestion.
    pub taken: bool,
}

/// The data of a table, which it reads and never changes.
pub trait GridSource {
    /// Asked for once in a frame.
    fn columns(&self) -> Vec<GridColumn>;
    fn row_count(&self) -> usize;
    /// What tells a row from the others, however they are sorted or filtered.
    fn row_key(&self, row: usize) -> Cow<'_, str>;
    /// What a cell says, and what is copied and edited.
    fn text(&self, row: usize, col: usize) -> Cow<'_, str>;
    /// What a cell holds, if it is not what its column does.
    fn kind(&self, _row: usize, _col: usize) -> Option<CellKind> {
        None
    }
    /// Something about a cell for its tooltip, and whether it is an error.
    fn message(&self, _row: usize, _col: usize) -> Option<(Cow<'_, str>, bool)> {
        None
    }
    /// Whether a cell can say `text`, or why not. It changes nothing: the edits do.
    fn set_cell(&mut self, _row: usize, _col: usize, _text: &str) -> Result<(), String> {
        Ok(())
    }
    /// The name of the button for a new row, if there can be one. Then a paste makes those it needs.
    fn add_row(&self) -> Option<Cow<'_, str>> {
        None
    }
    /// Whether there can be another column, from a button after the last heading.
    fn can_add_column(&self) -> bool {
        false
    }
    /// The menu of that button.
    fn add_column(&mut self, _ui: &mut Ui) {}
    /// Draws a heading in place of its name, and answers whether it did.
    fn header(&mut self, _ui: &mut Ui, _col: usize) -> bool {
        false
    }
    /// Draws a cell that is not being edited in place of its text, or answers None. It is asked about
    /// every one that is not a list or a tick.
    fn draw(&mut self, _ui: &mut Ui, _row: usize, _col: usize) -> Option<Response> {
        None
    }
    /// Draws the field of a cell, whose id is `id`.
    fn editor(&mut self, ui: &mut Ui, row: usize, col: usize, id: Id, text: &mut String) -> CellEditor {
        let wrong = self.message(row, col).is_some_and(|(_, error)| error);
        let completes = self.kind(row, col) == Some(CellKind::Expression);
        let response = cell_editor(ui, id, text, "", wrong);
        let language = expressions(ui.ctx()).filter(|_| completes);
        let taken = language.is_some_and(|language| language.complete(ui, &response, text));
        CellEditor { response, taken }
    }
    /// Told of each cell that was drawn, for handles of the source's own.
    fn drawn(&mut self, _ui: &Ui, _row: usize, _col: usize, _response: &Response, _editing: bool) {}
}
