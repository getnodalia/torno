// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a grid shows, and what it reports back.

use std::borrow::Cow;

use egui::{Id, Response, Ui};

/// What a cell holds and how it is edited.
#[derive(Clone, Debug, PartialEq)]
pub enum CellKind {
    Text,
    Number { unit: String },
    Expression,
    Choice(Vec<String>),
    Check,
    ReadOnly,
    Custom,
}

impl CellKind {
    /// Whether a text box edits it.
    pub(super) fn typed(&self) -> bool {
        matches!(self, CellKind::Text | CellKind::Number { .. } | CellKind::Expression)
    }

    /// Whether a gesture may write it.
    pub(super) fn writable(&self) -> bool {
        !matches!(self, CellKind::ReadOnly | CellKind::Custom)
    }
}

#[derive(Clone, Debug)]
pub struct GridColumn {
    pub(super) key: String,
    pub(super) label: String,
    pub(super) weight: f32,
    pub(super) kind: CellKind,
    pub(super) flex: bool,
    pub(super) min_content: f32,
    pub(super) icon_only: bool,
    pub(super) edit_on_click: bool,
}

impl GridColumn {
    pub fn new(key: &str, label: &str, weight: f32, kind: CellKind) -> Self {
        Self { key: key.to_owned(), label: label.to_owned(), weight, kind, flex: false, min_content: 0.0, icon_only: false, edit_on_click: false }
    }

    pub fn flex(mut self) -> Self {
        self.flex = true;
        self
    }

    pub fn min_content_width(mut self, width: f32) -> Self {
        self.min_content = width;
        self
    }

    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// One click edits, with the text cursor where clicked.
    pub fn edit_on_click(mut self) -> Self {
        self.edit_on_click = true;
        self
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn label(&self) -> &str {
        &self.label
    }
}

/// A row of the source by its key, or one to be added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowRef {
    Existing(String),
    New(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Set { row: RowRef, col: usize, text: String },
    Clear { row: RowRef, col: usize },
}

impl Edit {
    pub fn row(&self) -> &RowRef {
        match self {
            Edit::Set { row, .. } | Edit::Clear { row, .. } => row,
        }
    }

    pub fn col(&self) -> usize {
        match self {
            Edit::Set { col, .. } | Edit::Clear { col, .. } => *col,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Edit::Set { text, .. } => text,
            Edit::Clear { .. } => "",
        }
    }
}

/// What the person did that made the edits of a frame: one undo step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Commit,
    CommitAll,
    Paste,
    Fill,
    Clear,
}

#[derive(Debug, Default)]
pub struct GridOutput {
    pub edits: Vec<Edit>,
    pub gesture: Option<Gesture>,
    /// The edits or the cancel came from the keyboard.
    pub by_key: bool,
    /// The first reason the source gave for refusing.
    pub refused: Option<String>,
    pub notice: Option<String>,
    /// The row key, column and text of the cell being edited.
    pub editing: Option<(String, usize, String)>,
    pub cancelled: Option<(String, usize)>,
    pub add_row: bool,
}

pub struct CellEditor {
    pub response: Response,
    /// The field used this frame's keys.
    pub taken: bool,
}

/// Data a grid shows and edits. The caller owns it and applies [`GridOutput::edits`] itself.
pub trait GridSource {
    fn columns(&self) -> Vec<GridColumn>;
    fn row_count(&self) -> usize;
    /// A name of the row that stays with it through sorting and filtering.
    fn row_key(&self, row: usize) -> Cow<'_, str>;
    fn text(&self, row: usize, col: usize) -> Cow<'_, str>;

    /// The kind of one cell, if not that of its column.
    fn kind(&self, _row: usize, _col: usize) -> Option<CellKind> {
        None
    }

    /// Words about a cell, and whether they say it is wrong.
    fn message(&self, _row: usize, _col: usize) -> Option<(Cow<'_, str>, bool)> {
        None
    }

    /// Whether `text` is acceptable for the cell. Nothing is written here.
    fn set_cell(&mut self, _row: usize, _col: usize, _text: &str) -> Result<(), String> {
        Ok(())
    }

    /// The words of the line that adds a row, if rows can be added.
    fn add_row(&self) -> Option<Cow<'_, str>> {
        None
    }

    fn can_add_column(&self) -> bool {
        false
    }

    /// Fills the menu that adds a column.
    fn add_column(&mut self, _ui: &mut Ui) {}

    /// Draws a heading and returns true, or leaves it to the column's label.
    fn header(&mut self, _ui: &mut Ui, _col: usize) -> bool {
        false
    }

    /// Draws a cell of kind [`CellKind::Custom`].
    fn draw(&mut self, _ui: &mut Ui, _row: usize, _col: usize) -> Option<Response> {
        None
    }

    /// The field that edits a cell, with the given id.
    fn editor(&mut self, ui: &mut Ui, row: usize, col: usize, id: Id, text: &mut String) -> CellEditor {
        let invalid = self.message(row, col).is_some_and(|message| message.1);
        // The grid says what its column holds, so the columns are not asked for again.
        let expression = match self.kind(row, col) {
            Some(kind) => kind == CellKind::Expression,
            None => ui.data(|d| d.get_temp::<bool>(super::expression_cell(id))).unwrap_or(false),
        };
        let (response, taken) = crate::fields::grid_editor(ui, id, text, invalid, expression);
        CellEditor { response, taken }
    }

    /// Told of every cell that was built.
    fn drawn(&mut self, _ui: &Ui, _row: usize, _col: usize, _response: &Response, _editing: bool) {}
}
