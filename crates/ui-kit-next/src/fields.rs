// SPDX-License-Identifier: MIT OR Apache-2.0
//! Value fields: text and expression boxes, numbers, sliders, drop-downs and pickers.

mod canvas;
mod cells;
mod count;
mod dropdown;
mod language;
mod numbers;
mod picker;
mod scrub;
mod searchable;
mod selection;
mod slider;
mod text;

pub use canvas::*;
pub use cells::*;
pub use count::{Count, count_field, whole_number_field};
pub use dropdown::*;
pub use language::*;
pub use numbers::*;
pub use picker::{Picked, SearchChoice, SearchPicker, search_picker};
pub use scrub::{Literal, literal, scrub_step, scrub_text, scrubbed};
pub use searchable::*;
pub use selection::{Selection, selection_field};
pub use slider::*;
pub use text::*;

pub(crate) use cells::grid_editor;
pub(crate) use dropdown::{dropdown_targeted, entry as list_entry, publish_both};
pub(crate) use numbers::show as drag_box;
pub(crate) use scrub::drag_label;
pub(crate) use text::{expression, line_edit};

use egui::{Id, Ui};

use crate::widget;

/// The translated label of the row `ui` is in, if it is in one.
pub(crate) fn row_name(ui: &Ui) -> Option<String> {
    let row = widget::row_label(ui);
    (!row.is_empty()).then(|| torno_ui_text::tr_label(row).trim_start().to_owned())
}

/// Names the widget `id` for assistive technology: `name`, else the row's label.
pub(crate) fn name_widget(ui: &Ui, id: Id, name: Option<&str>) {
    let name = name.filter(|name| !name.is_empty()).map(str::to_owned).or_else(|| row_name(ui));
    if let Some(name) = name {
        ui.ctx().accesskit_node_builder(id, |node| node.set_label(name));
    }
}

/// `text` translated, or nothing for nothing.
pub(crate) fn words(text: &str) -> &str {
    if text.is_empty() { "" } else { torno_ui_text::tr_label(text) }
}
