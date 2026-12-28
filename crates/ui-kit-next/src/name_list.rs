// SPDX-License-Identifier: MIT OR Apache-2.0
//! A short table of named things: the names take the spare width.

use egui::{Align, FontId, Id, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect};

use crate::widget;
use crate::{BackingTooltipExt as _, row_height, style, type_face};

const MAX_CELLS: usize = 16;

/// Where the columns are this frame, and what was measured while drawing.
struct Columns {
    id: Id,
    list_id: String,
    headings: Vec<String>,
    name: f32,
    /// Widths of the columns after the first.
    cells: [f32; MAX_CELLS],
    seen: [f32; MAX_CELLS],
    rows: usize,
}

pub struct NameList<'a, 'b> {
    ui: &'a mut Ui,
    columns: &'b mut Columns,
}

pub struct NameRow<'a, 'b> {
    ui: &'a mut Ui,
    columns: &'b mut Columns,
    row_key: String,
    row: Rect,
    left: f32,
    cell: usize,
    id: Id,
}

/// A table whose first column is the name. `columns` are its headings, `empty` what it says with
/// no rows.
pub fn name_list(ui: &mut Ui, id: &str, columns: &[&str], empty: &str, add: impl FnOnce(&mut NameList<'_, '_>)) {
    let t = Tokens::get();
    let key = ui.make_persistent_id(("name-list", id));
    let cells = ui.data(|d| d.get_temp::<[f32; MAX_CELLS]>(key)).unwrap_or([0.0; MAX_CELLS]);
    let used: f32 = cells.iter().filter(|w| **w > 0.0).map(|w| w + t.space_8).sum();
    let width = widget::available(ui);
    let name = (width - used - 2.0 * t.space_8).max(0.0).min(width);
    let mut layout = Columns {
        id: key,
        list_id: id.to_owned(),
        headings: columns.iter().map(|s| (*s).to_owned()).collect(),
        name,
        cells,
        seen: [0.0; MAX_CELLS],
        rows: 0,
    };

    // The headings are measured with the cells, so a column is never narrower than its title.
    let headings = columns.get(1..).unwrap_or_default();
    let font = type_face::semibold(t.font_caption);
    for (seen, title) in layout.seen.iter_mut().zip(headings) {
        *seen = widget::unwrapped(ui, title, font.clone(), t.form_dim).size().x.ceil();
    }
    if let Some(first) = columns.first() {
        let (rect, _) = ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
        let mut left = rect.left() + t.space_8;
        for (i, title) in std::iter::once(first).chain(headings.iter().take(MAX_CELLS)).enumerate() {
            let column = if i == 0 { name } else { layout.cells.get(i - 1).copied().unwrap_or(0.0) };
            let at = Rect::from_min_size(pos2(left, rect.top()), vec2(column, rect.height()));
            if ui.is_rect_visible(at) {
                let galley = widget::line(ui, title, font.clone(), t.form_dim, column + 0.5);
                widget::paint_left(ui.painter(), at, galley, t.form_dim);
            }
            left += column + t.space_8;
        }
    }

    add(&mut NameList { ui: &mut *ui, columns: &mut layout });

    if layout.rows == 0 {
        let (rect, response) = ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, empty));
        if ui.is_rect_visible(rect) {
            let galley = widget::line(ui, empty, FontId::proportional(t.font_body), t.form_dim, width);
            widget::paint_left(ui.painter(), rect, galley, t.form_dim);
        }
    }
    let changed = layout.seen.iter().zip(&layout.cells).any(|(seen, known)| (seen - known).abs() > 0.5);
    if changed {
        let seen = layout.seen;
        ui.data_mut(|d| d.insert_temp(key, seen));
        ui.ctx().request_discard("a name list column changed width");
    }
}

impl NameList<'_, '_> {
    pub fn row(&mut self, key: &str, add: impl FnOnce(&mut NameRow<'_, '_>)) -> Response {
        let t = Tokens::get();
        self.columns.rows = self.columns.rows.saturating_add(1);
        let width = widget::available(self.ui);
        let (rect, _) = self.ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
        let id = self.columns.id.with(("row", key));
        let response = self.ui.interact(rect, id, Sense::click());
        if self.ui.is_rect_visible(rect) {
            let radius = style::control_radius(&t);
            if response.hovered() || response.has_focus() {
                self.ui.painter().rect_filled(rect, radius, style::surface(&t));
            }
            widget::focus_ring(self.ui.painter(), rect, radius, &response, &t);
        }
        if self.ui.is_visible() {
            publish_rect(&format!("dialog:table:{}:{key}", self.columns.list_id), rect);
        }
        add(&mut NameRow {
            ui: &mut *self.ui,
            columns: &mut *self.columns,
            row_key: key.to_owned(),
            row: rect,
            left: rect.left() + t.space_8,
            cell: 0,
            id,
        });
        response
    }
}

impl NameRow<'_, '_> {
    /// The name, cut with a tooltip when it does not fit.
    pub fn name(&mut self, name: &str) -> Response {
        let t = Tokens::get();
        let width = self.columns.name;
        let rect = Rect::from_min_size(pos2(self.left, self.row.top()), vec2(width, self.row.height()));
        self.left += width + t.space_8;
        let galley = widget::line(self.ui, name, FontId::proportional(t.font_body), t.form_ink, width);
        let cut = galley.elided;
        let response = self.ui.interact(rect, self.id.with("name"), Sense::hover());
        let enabled = self.ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, name));
        if self.ui.is_rect_visible(rect) {
            widget::paint_left(self.ui.painter(), rect, galley, t.form_ink);
        }
        if self.ui.is_visible() {
            publish_rect(&format!("dialog:name:{name}"), rect);
            publish_count(&format!("dialog:name:{name}:cut"), f64::from(u8::from(cut)));
            if let Some(col) = self.columns.headings.first() {
                publish_rect(&format!("dialog:table:{}:{}:cell:{col}", self.columns.list_id, self.row_key), rect);
            }
        }
        if cut { response.on_backed_text(name.to_owned()) } else { response }
    }

    /// The next column of the row.
    pub fn cell<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        let t = Tokens::get();
        let known = self.columns.cells.get(self.cell).copied().unwrap_or(0.0);
        // A column not measured yet gets room to show what it needs.
        let width = if known > 0.0 { known } else { t.form_label_width };
        let rect = Rect::from_min_size(pos2(self.left, self.row.top()), vec2(width, self.row.height()));
        let builder = UiBuilder::new().id_salt((self.id, self.cell)).max_rect(rect).layout(Layout::left_to_right(Align::Center));
        let mut child = self.ui.new_child(builder);
        child.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        let inner = add(&mut child);
        if let Some(seen) = self.columns.seen.get_mut(self.cell) {
            *seen = seen.max(child.min_rect().width().ceil());
        }
        if self.ui.is_visible()
            && let Some(col) = self.columns.headings.get(self.cell + 1)
        {
            publish_rect(&format!("dialog:table:{}:{}:cell:{col}", self.columns.list_id, self.row_key), rect);
        }
        self.cell += 1;
        self.left += width + t.space_8;
        inner
    }
}
