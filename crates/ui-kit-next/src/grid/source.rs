// SPDX-License-Identifier: MIT OR Apache-2.0
//! Data source contract, column schema, and edit output types for the interactive data grid.

use std::borrow::Cow;

use egui::{Id, Response, Ui};

/// High-level user action that produced a batch of cell edits in a single frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Single-cell edit confirmed.
    Commit,
    /// Same value applied across every writable cell in the selected range.
    CommitAll,
    /// Tabular clipboard content pasted into the selection.
    Paste,
    /// Selection filled from its leading cell or edge.
    Fill,
    /// Writable cells in the selection cleared.
    Clear,
}

/// Identifies either an existing data row by stable key or a newly created row slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowRef {
    /// Stable row identifier returned by [`GridSource::row_key`].
    Existing(String),
    /// Positional index of a newly requested row.
    New(usize),
}

/// One cell mutation reported by the grid after a user gesture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Cell assigned a new textual value.
    Set {
        /// Target row reference.
        row: RowRef,
        /// Target column index.
        col: usize,
        /// Committed cell text.
        text: String,
    },
    /// Cell cleared to an empty state.
    Clear {
        /// Target row reference.
        row: RowRef,
        /// Target column index.
        col: usize,
    },
}

impl Edit {
    /// Row targeted by this edit.
    pub fn row(&self) -> &RowRef {
        match self {
            Self::Set { row, .. } | Self::Clear { row, .. } => row,
        }
    }

    /// Zero-based column index targeted by this edit.
    pub fn col(&self) -> usize {
        match self {
            Self::Set { col, .. } | Self::Clear { col, .. } => *col,
        }
    }

    /// Replacement text, or an empty string for [`Edit::Clear`].
    pub fn text(&self) -> &str {
        match self {
            Self::Set { text, .. } => text.as_str(),
            Self::Clear { .. } => "",
        }
    }
}

/// Per-frame summary of edits, active editing state, and notices emitted by a grid.
#[derive(Debug, Default)]
pub struct GridOutput {
    /// Ordered mutations accepted by the source during this frame.
    pub edits: Vec<Edit>,
    /// Gesture that generated [`Self::edits`], if any.
    pub gesture: Option<Gesture>,
    /// Whether the gesture originated from keyboard interaction rather than pointer clicks.
    pub by_key: bool,
    /// First rejection message returned by [`GridSource::set_cell`], if any.
    pub refused: Option<String>,
    /// Non-blocking informational notice (for example when paste spans beyond available rows).
    pub notice: Option<String>,
    /// Active inline editor tuple `(row_key, col, current_text)` while editing.
    pub editing: Option<(String, usize, String)>,
    /// Tuple `(row_key, col)` if an active inline edit was cancelled this frame.
    pub cancelled: Option<(String, usize)>,
    /// True when the user clicked the trailing "add row" prompt.
    pub add_row: bool,
}

/// Result returned from a custom or default inline cell editor.
pub struct CellEditor {
    /// egui response of the editor widget.
    pub response: Response,
    /// True when the editor already consumed navigation/commit keys for this frame.
    pub taken: bool,
}

/// Editing behavior and display semantics for a column or an individual cell.
#[derive(Clone, Debug, PartialEq)]
pub enum CellKind {
    /// Free-form single-line text.
    Text,
    /// Numeric value optionally paired with a unit label.
    Number {
        /// Unit suffix displayed or interpreted alongside the number.
        unit: String,
    },
    /// Symbolic mathematical expression.
    Expression,
    /// Enumeration chosen from a fixed list of option strings.
    Choice(Vec<String>),
    /// Boolean toggle checkbox.
    Check,
    /// Non-editable display cell.
    ReadOnly,
    /// Cell rendered completely by [`GridSource::draw`].
    Custom,
}

impl CellKind {
    /// Whether the cell uses a text-entry inline editor when activated.
    pub(super) fn typed(&self) -> bool {
        matches!(self, Self::Text | Self::Number { .. } | Self::Expression)
    }

    /// Whether range gestures (paste, fill, clear, commit-all) may modify this cell.
    pub(super) fn writable(&self) -> bool {
        !matches!(self, Self::ReadOnly | Self::Custom)
    }
}

/// Schema definition for one column in a [`crate::Grid`].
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
    /// Creates a fixed-proportion column with the given key, header label, weight, and cell kind.
    pub fn new(key: &str, label: &str, weight: f32, kind: CellKind) -> Self {
        Self { key: key.to_owned(), label: label.to_owned(), weight, kind, flex: false, min_content: 0.0, icon_only: false, edit_on_click: false }
    }

    /// Allows this column to expand proportionally into remaining horizontal viewport space.
    pub fn flex(mut self) -> Self {
        self.flex = true;
        self
    }

    /// Sets a lower bound on the column's content width in points.
    pub fn min_content_width(mut self, width: f32) -> Self {
        self.min_content = width;
        self
    }

    /// Marks the column header as icon-only (no text label drawn by default).
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// Starts inline editing on a single click instead of requiring a second click or keypress.
    pub fn edit_on_click(mut self) -> Self {
        self.edit_on_click = true;
        self
    }

    /// Stable machine key identifying this column.
    pub fn key(&self) -> &str {
        self.key.as_str()
    }

    /// Display header label for this column.
    pub fn label(&self) -> &str {
        self.label.as_str()
    }
}

/// Host data model backing a [`crate::Grid`].
pub trait GridSource {
    /// Column definitions shown left to right.
    fn columns(&self) -> Vec<GridColumn>;

    /// Total number of unfiltered rows in the source.
    fn row_count(&self) -> usize;

    /// Stable identifier for `row` used to preserve cursor, selection, and notes across reorders.
    fn row_key(&self, row: usize) -> Cow<'_, str>;

    /// Current textual representation of cell `(row, col)`.
    fn text(&self, row: usize, col: usize) -> Cow<'_, str>;

    /// Optional per-cell kind override; falls back to the column's [`GridColumn`] kind when `None`.
    fn kind(&self, _row: usize, _col: usize) -> Option<CellKind> {
        None
    }

    /// Optional cell diagnostic `(message, is_error)` displayed alongside or inside the cell.
    fn message(&self, _row: usize, _col: usize) -> Option<(Cow<'_, str>, bool)> {
        None
    }

    /// Applies a single cell update; returns `Err(reason)` to reject the edit and display feedback.
    fn set_cell(&mut self, _row: usize, _col: usize, _text: &str) -> Result<(), String> {
        Ok(())
    }

    /// Optional label for an "add row" button rendered beneath the grid body.
    fn add_row(&self) -> Option<Cow<'_, str>> {
        None
    }

    /// Whether a trailing "+" header control is rendered to append new columns.
    fn can_add_column(&self) -> bool {
        false
    }

    /// Populates the popup menu opened from the trailing add-column header button.
    fn add_column(&mut self, _ui: &mut Ui) {}

    /// Custom header drawing hook; return `true` to suppress the default header label.
    fn header(&mut self, _ui: &mut Ui, _col: usize) -> bool {
        false
    }

    /// Custom display rendering hook for a cell; return `Some(response)` when handled.
    fn draw(&mut self, _ui: &mut Ui, _row: usize, _col: usize) -> Option<Response> {
        None
    }

    /// Renders the inline text editor for `(row, col)`.
    fn editor(&mut self, ui: &mut Ui, row: usize, col: usize, id: Id, text: &mut String) -> CellEditor {
        let invalid = self.message(row, col).is_some_and(|(_, is_err)| is_err);
        let expression = match self.kind(row, col) {
            Some(kind) => matches!(kind, CellKind::Expression),
            None => ui.data(|store| store.get_temp::<bool>(super::expression_cell(id)).unwrap_or(false)),
        };
        let (response, taken) = crate::fields::grid_editor(ui, id, text, invalid, expression);
        CellEditor { response, taken }
    }

    /// Notification invoked after a cell has been painted and interacted with.
    fn drawn(&mut self, _ui: &Ui, _row: usize, _col: usize, _response: &Response, _editing: bool) {}
}
