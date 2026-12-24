//! Tables in the Nodalia Design Language: a filled heading band, flat rows split by hairlines,
//! and fields that show their box only under the pointer or while they are edited.
//!
//! A table is a horizontal scroller around rows of one height. [`solve_widths`] decides the
//! columns, [`Table`] draws the band and the rows, and the caller fills the cells.
use super::metrics::*;
use crate::{BackingTooltipExt as _, Container, Surface, icons, type_face};
use egui::{Align, Align2, Color32, CursorIcon, Id, Layout, Rect, Response, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use std::cmp::Ordering;
use torno_theme::Tokens;
use torno_ui_registry as registry;
use torno_ui_text::tr_label;

/// Set on the stack of a table cell: a field in it is flat until it is pointed at or edited.
pub(super) const CELL: &str = "torno_table_cell";

/// How strongly the heading band stands off the surface under it.
const BAND_TINT: f32 = 0.06;

/// The narrowest a column can be dragged.
const NARROWEST: f32 = 24.0;

/// More dragged widths than this are not remembered.
const MOST_DRAGGED: usize = 64;

/// One column: its heading and how its width is found.
pub struct Column<'a> {
    label: &'a str,
    /// A multiple of the form's label column, or the share of the free width when `flex`.
    weight: f32,
    floor: f32,
    heading: bool,
    flex: bool,
    dragged: Option<f32>,
}

impl<'a> Column<'a> {
    pub fn new(label: &'a str, width: f32) -> Self {
        Column { label, weight: dimension(width), floor: 0.0, heading: true, flex: false, dragged: None }
    }

    /// The width a person dragged the column to, which stands in for the automatic one.
    pub fn manual_width(self, width: Option<f32>) -> Self {
        Column { dragged: width.filter(|w| w.is_finite() && *w > 0.0).map(|w| w.max(NARROWEST)), ..self }
    }

    /// Take a share of the width the other columns leave, in proportion to this column's width.
    pub fn flex(self) -> Self {
        Column { flex: true, ..self }
    }

    /// No heading is drawn; the label still names the column for automation.
    pub fn icon_only(self) -> Self {
        Column { heading: false, ..self }
    }

    /// Never narrower than this; a table that cannot fit then scrolls sideways.
    pub fn min_content_width(self, width: f32) -> Self {
        Column { floor: dimension(width), ..self }
    }

    /// The column's own width, before any free width is shared out.
    fn own_width(&self, ui: &Ui) -> f32 {
        if let Some(dragged) = self.dragged {
            return dragged;
        }
        if self.flex || !self.heading {
            return self.floor.max(row_height());
        }
        self.floor.max(label_width(ui, self.label)).max(header_column(ui, self.label) * self.weight)
    }

    fn share(&self) -> f32 {
        if self.flex && self.dragged.is_none() { self.weight } else { 0.0 }
    }
}

/// Share `free` points out among columns, given each one's own width and share (0 for a fixed
/// column). A column whose share would be narrower than its own width keeps its own width; the
/// rest divide what is left.
fn solve_widths(own: &[f32], share: &[f32], free: f32) -> Vec<f32> {
    let mut widths = own.to_vec();
    let mut order: Vec<usize> = (0..own.len()).filter(|i| share.get(*i).is_some_and(|s| *s > 0.0)).collect();
    let at = |list: &[f32], i: usize| list.get(i).copied().unwrap_or(0.0);
    let fixed: f32 = (0..own.len()).filter(|i| !order.contains(i)).map(|i| at(own, i)).sum();
    let mut room = (free - fixed).max(0.0);
    let mut shares: f32 = order.iter().map(|i| at(share, *i)).sum();
    // The hungriest column for its share first: once one fits its share, all the others do.
    order.sort_by(|a, b| (at(own, *b) / at(share, *b)).total_cmp(&(at(own, *a) / at(share, *a))));
    for i in order {
        let fair = room * at(share, i) / shares.max(f32::MIN_POSITIVE);
        let width = fair.max(at(own, i));
        if let Some(slot) = widths.get_mut(i) {
            *slot = width;
        }
        room = (room - width).max(0.0);
        shares -= at(share, i);
    }
    widths
}

/// Move every column edge onto a pixel, so the sum never grows past the width it was given.
fn snap_widths(widths: &mut [f32], ppp: f32) {
    let (mut exact, mut snapped) = (0.0_f32, 0.0_f32);
    for width in widths {
        exact += *width;
        let edge = (exact * ppp).round() / ppp;
        *width = edge - snapped;
        snapped = edge;
    }
}

fn pixels(ui: &Ui) -> f32 {
    ui.ctx().pixels_per_point().max(0.5)
}

pub struct Table<'a> {
    id: &'a str,
    columns: &'a [Column<'a>],
    widths: Vec<f32>,
    empty: &'a str,
    /// Rows so far, built or skipped.
    rows: usize,
    said_empty: bool,
    reveal: Option<Rect>,
}

/// Draw a table named `id`; `add` draws its headings and rows. `empty` shows when it adds none.
pub fn table_custom<R>(ui: &mut Ui, id: &str, columns: &[Column<'_>], empty: &str, add: impl FnOnce(&mut Ui, &mut Table<'_>) -> R) -> R {
    let scroller = egui::ScrollArea::horizontal().id_salt(("table", id)).content_margin(egui::Margin::ZERO).auto_shrink([false, true]);
    let output = scroller.show_viewport(ui, |ui, viewport| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // The scroller rounds its content rect: measure inside it, whole pixels only, or a table
        // that fits would still get a scroll bar.
        let ppp = pixels(ui);
        let room = (dimension(ui.available_width()).min(viewport.width()) * ppp).floor() / ppp;
        let gaps = Tokens::get().space_8 * (columns.len() + 1) as f32;
        let own: Vec<f32> = columns.iter().map(|c| c.own_width(ui)).collect();
        let share: Vec<f32> = columns.iter().map(Column::share).collect();
        let mut widths = solve_widths(&own, &share, room - gaps);
        snap_widths(&mut widths, ppp);
        let mut table = Table { id, columns, widths, empty, rows: 0, said_empty: false, reveal: None };
        let result = add(ui, &mut table);
        table.say_empty(ui);
        (result, table.reveal)
    });
    registry::publish_rect(&format!("dialog:table:{id}:viewport"), output.inner_rect);
    registry::publish_count(&format!("dialog:table:{id}:content_width"), f64::from(output.content_size.x));
    let (result, reveal) = output.inner;
    // Asked for out here: inside, the sideways scroller would swallow it before the card's own.
    if let Some(rect) = reveal {
        ui.scroll_to_rect(rect, None);
    }
    result
}

impl Table<'_> {
    fn width(&self) -> f32 {
        self.widths.iter().sum::<f32>() + Tokens::get().space_8 * (self.widths.len() + 1) as f32
    }

    /// The rect of each column within `row`.
    fn cells(&self, ui: &Ui, row: Rect) -> Vec<Rect> {
        let gap = Tokens::get().space_8;
        let ppp = pixels(ui);
        let mut left = (row.left() * ppp).round() / ppp + gap;
        let mut cells = Vec::with_capacity(self.widths.len());
        for width in &self.widths {
            cells.push(Rect::from_min_size(pos2(left, row.top()), vec2(*width, row.height())));
            left += width + gap;
        }
        cells
    }

    fn say_empty(&mut self, ui: &mut Ui) {
        if self.rows == 0 && !self.said_empty {
            super::text(ui, self.empty, super::Text::Note(self.id));
            self.said_empty = true;
        }
    }

    /// Bring a new row into view in the card around the table.
    pub fn reveal_row(&mut self, rect: Rect) {
        self.reveal = Some(rect);
    }

    /// The heading band. `header` draws a heading of its own and returns true, or leaves the label.
    pub fn headers(&self, ui: &mut Ui, header: impl FnMut(&mut Ui, usize) -> bool) {
        self.band(ui, None, header);
    }

    /// [`Table::headers`] with a grip between columns: drag it for a width, double-click it for the
    /// automatic one. The widths persist under `key`, and tables with the same key share them.
    pub fn headers_resizable(&self, ui: &mut Ui, key: Id, header: impl FnMut(&mut Ui, usize) -> bool) {
        self.band(ui, Some(key), header);
    }

    fn band(&self, ui: &mut Ui, resize: Option<Id>, mut header: impl FnMut(&mut Ui, usize) -> bool) {
        let t = Tokens::get();
        let (band, _) = ui.allocate_exact_size(vec2(self.width(), row_height()), Sense::hover());
        ui.painter().rect_filled(band, t.control_radius, t.form_ink.gamma_multiply(BAND_TINT));
        let cells = self.cells(ui, band);
        for (index, (column, cell)) in self.columns.iter().zip(&cells).enumerate() {
            let place = UiBuilder::new().id_salt((self.id, "heading", index)).max_rect(*cell).layout(Layout::left_to_right(Align::Center));
            ui.scope_builder(place, |ui| {
                ui.shrink_clip_rect(*cell);
                if !header(ui, index) && column.heading {
                    heading(ui, column.label);
                }
            });
            registry::publish_rect(&format!("dialog:column:{}:{}", self.id, column.label), *cell);
        }
        if let Some(key) = resize {
            for (index, cell) in cells.iter().enumerate().take(cells.len().saturating_sub(1)) {
                self.grip(ui, key, index, *cell);
            }
        }
        ui.advance_cursor_after_rect(band);
    }

    /// The grip after column `index`, whose heading is `cell`.
    fn grip(&self, ui: &mut Ui, key: Id, index: usize, cell: Rect) {
        let t = Tokens::get();
        let x = cell.right() + t.space_8 / 2.0;
        let grip = Rect::from_x_y_ranges(x - t.space_4..=x + t.space_4, cell.y_range());
        let response = ui.interact(grip, ui.make_persistent_id((self.id, "grip", index)), Sense::click_and_drag());
        let response = response.on_hover_cursor(CursorIcon::ResizeColumn);
        registry::publish_target(&format!("dialog:column_divider:{}:{index}", self.id), grip);
        if response.hovered() || response.dragged() {
            let ink = if response.dragged() { t.accent } else { t.form_dim };
            let bar = Rect::from_center_size(grip.center(), vec2(t.space_2, cell.height() * 0.5));
            ui.painter().rect_filled(bar, t.space_2 / 2.0, ink);
        }
        let moved = response.drag_delta().x;
        let width = if response.double_clicked() {
            None
        } else if response.dragged() && moved.is_finite() && moved != 0.0 {
            Some((cell.width() + moved).max(NARROWEST))
        } else {
            return;
        };
        let count = self.columns.len().min(MOST_DRAGGED);
        ui.data_mut(|data| {
            let kept = data.get_persisted_mut_or_default::<Vec<Option<f32>>>(key);
            kept.resize(count, None);
            if let Some(slot) = kept.get_mut(index) {
                *slot = width;
            }
        });
        ui.ctx().request_repaint();
    }

    /// A row named `key`, whose cells `add` fills in column order.
    pub fn row(&mut self, ui: &mut Ui, key: &str, selected: bool, add: impl FnOnce(&mut TableRow<'_>)) -> Response {
        self.row_visible(ui, key, selected, true, add)
    }

    /// [`Table::row`], but off screen it only keeps its place, unless `force` (an edit in progress).
    pub fn row_visible(&mut self, ui: &mut Ui, key: &str, selected: bool, force: bool, add: impl FnOnce(&mut TableRow<'_>)) -> Response {
        let t = Tokens::get();
        let first = self.rows == 0;
        self.rows += 1;
        let (rect, response) = ui.allocate_exact_size(vec2(self.width(), table_row_height()), Sense::click());
        if !force && !ui.is_rect_visible(rect) {
            return response;
        }
        if selected {
            ui.painter().rect_filled(rect, t.control_radius, t.selected_bg);
        } else if ui.is_enabled() && ui.rect_contains_pointer(rect) {
            ui.painter().rect_filled(rect, t.control_radius, t.hover);
        }
        if !first {
            ui.painter().hline(rect.x_range().shrink(t.space_8), rect.top(), egui::Stroke::new(1.0, t.dialog_rule));
        }
        response.widget_info(|| WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, key));
        let name = format!("dialog:table:{}:{key}", self.id);
        registry::publish_rect(&name, rect);
        let cells = self.cells(ui, rect);
        ui.push_id((self.id, key), |ui| add(&mut TableRow { ui, name, columns: self.columns, cells, next: 0 }));
        ui.advance_cursor_after_rect(rect);
        response
    }

    /// Keep the place of `count` rows a long table does not build.
    pub fn skip_rows(&mut self, ui: &mut Ui, count: usize) {
        self.rows += count;
        if count > 0 {
            ui.allocate_space(vec2(0.0, count as f32 * table_row_height()));
        }
    }

    /// The line under the last row that asks for a new one: a plus and a label in the accent, with
    /// a fill only under the pointer.
    pub fn add_prompt(&mut self, ui: &mut Ui, label: &str, tooltip: &str) -> Response {
        let t = Tokens::get();
        self.say_empty(ui);
        let (rect, response) = ui.allocate_exact_size(vec2(self.width(), row_height()), Sense::click());
        let label = tr_label(label);
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, t.control_radius, t.hover);
        }
        plus_label(ui, rect.left() + t.space_8, rect, label, t.form_primary);
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        let name = format!("dialog:table:{}:add", self.id);
        registry::publish_handle(&name, rect.center());
        registry::publish_rect(&name, rect);
        response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(tr_label(tooltip))
    }
}

pub struct TableRow<'a> {
    ui: &'a mut Ui,
    name: String,
    columns: &'a [Column<'a>],
    cells: Vec<Rect>,
    next: usize,
}

impl TableRow<'_> {
    /// The next cell, clipped to its column. A cell past the last column has no room and is not seen.
    pub fn cell<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        let index = self.next;
        self.next += 1;
        let label = self.columns.get(index).map_or("", |c| c.label);
        let rect = self.cells.get(index).copied().unwrap_or_else(|| {
            let end = self.cells.last().map_or(self.ui.max_rect().right_top(), Rect::right_top);
            Rect::from_min_size(end, vec2(0.0, table_row_height()))
        });
        registry::publish_rect(&format!("{}:cell:{label}", self.name), rect);
        let tags = egui::UiStackInfo::default().with_tag(CELL).with_tag_value(super::layout::LABEL, label.to_owned());
        let place = UiBuilder::new().id_salt(("cell", index)).max_rect(rect).layout(Layout::left_to_right(Align::Center)).ui_stack_info(tags);
        let shown = self.ui.scope_builder(place, |ui| {
            ui.shrink_clip_rect(rect);
            ui.spacing_mut().text_edit_width = rect.width();
            add(ui)
        });
        shown.inner
    }
}

/// Whether a field drawn in `ui` over `rect` shows its box: always in a form, and in a table only
/// under the pointer or while it has the keyboard.
pub(super) fn field_box_shown(ui: &Ui, field: Id, rect: Rect) -> bool {
    !ui.stack().iter().any(|node| node.tags().contains(CELL))
        || ui.memory(|m| m.has_focus(field))
        || (ui.is_enabled() && ui.rect_contains_pointer(rect))
}

/// A plus and a label from `left`, centred on `rect`'s height.
fn plus_label(ui: &Ui, left: f32, rect: Rect, label: &str, ink: Color32) {
    let t = Tokens::get();
    let icon = Rect::from_center_size(pos2(left + t.space_14 / 2.0, rect.center().y), egui::Vec2::splat(t.space_14));
    icons::paint_ink(ui.painter(), icon, "plus", ink);
    let text = Rect::from_min_max(pos2(icon.right() + t.space_6, rect.top()), rect.max);
    super::text::paint_text(ui, text, label, type_face::semibold(t.font_label), ink, false);
}

/// A column's heading, cut with its full text in the tooltip.
fn heading(ui: &mut Ui, label: &str) {
    let t = Tokens::get();
    let label = tr_label(label);
    let text = egui::RichText::new(label).font(type_face::semibold(t.font_small)).color(t.form_dim);
    ui.add(egui::Label::new(text).truncate()).backing_on_hover_text(label);
}

/// A row's name, then its actions.
pub fn label_actions(ui: &mut Ui, text: &str, add: impl FnOnce(&mut Ui)) {
    let name = vec2(dimension(ui.available_width()) * LABEL_ACTIONS_SHARE, row_height());
    ui.allocate_ui_with_layout(name, Layout::left_to_right(Align::Center), |ui| super::text(ui, text, super::Text::Cell));
    add(ui);
}

/// The order of a table's rows by one column; `Listed` is the owner's own order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Sort {
    #[default]
    Listed,
    Ascending,
    Descending,
}

impl Sort {
    /// What a click on the heading changes to.
    pub fn next(self) -> Self {
        match self {
            Self::Listed => Self::Ascending,
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Listed,
        }
    }

    /// Sort `items` by the name `key` gives ([`natural_cmp`]); equal names stay as they were.
    pub fn apply<T>(self, items: &mut [T], key: impl Fn(&T) -> &str) {
        if self != Self::Listed {
            items.sort_by(|a, b| {
                let order = natural_cmp(key(a), key(b));
                if self == Self::Descending { order.reverse() } else { order }
            });
        }
    }
}

/// The digits `text` starts with and the rest of it.
fn split_number(text: &str) -> (&str, &str) {
    text.split_at(text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len()))
}

/// Compare names as people read them: "d2" before "d10", and "alpha" beside "Alpha". Names that
/// read the same fall back to their bytes, so the order is always total.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a, b);
    loop {
        let (Some(p), Some(q)) = (left.chars().next(), right.chars().next()) else {
            return left.len().cmp(&right.len()).then_with(|| a.cmp(b));
        };
        let order = if p.is_ascii_digit() && q.is_ascii_digit() {
            let ((m, after_m), (n, after_n)) = (split_number(left), split_number(right));
            (left, right) = (after_m, after_n);
            // As text, so a number of any length compares without overflowing: without its leading
            // zeros the longer one is larger. "1" goes before "01".
            let (value_m, value_n) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
            (value_m.len(), value_m, m.len()).cmp(&(value_n.len(), value_n, n.len()))
        } else {
            left = left.get(p.len_utf8()..).unwrap_or("");
            right = right.get(q.len_utf8()..).unwrap_or("");
            p.to_lowercase().cmp(q.to_lowercase())
        };
        if order.is_ne() {
            return order;
        }
    }
}

/// A heading that sorts by its column: each click takes the next [`Sort`], and a chevron points
/// the way the rows run.
pub fn sort_header(ui: &mut Ui, label: &str, sort: &mut Sort) -> Response {
    let t = Tokens::get();
    let rect = ui.max_rect();
    let response = ui.allocate_rect(rect, Sense::click());
    if response.clicked() {
        *sort = sort.next();
    }
    let label = tr_label(label);
    let sorted = *sort != Sort::Listed;
    let ink = if sorted || response.hovered() { t.form_ink } else { t.form_dim };
    let font = type_face::semibold(t.font_small);
    let wide = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), ink).size().x.ceil();
    let room = (rect.width() - t.space_14 - t.space_4).max(0.0);
    let text = Rect::from_min_size(rect.min, vec2(wide.min(room), rect.height()));
    super::text::paint_text(ui, text, label, font, ink, false);
    let chevron = Align2::LEFT_CENTER.anchor_size(pos2(text.right() + t.space_4, rect.center().y), egui::Vec2::splat(t.space_14));
    let tip = match *sort {
        Sort::Ascending => {
            icons::paint_ink_flipped(ui.painter(), chevron, "chevron", t.form_primary);
            "Sort Z to A"
        }
        Sort::Descending => {
            icons::paint_ink(ui.painter(), chevron, "chevron", t.form_primary);
            "Back to the original order"
        }
        Sort::Listed => {
            if response.hovered() {
                icons::paint_ink(ui.painter(), chevron, "chevron", t.form_dim);
            }
            "Sort A to Z"
        }
    };
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(tr_label(tip))
}

/// A heading whose column can be removed: under the pointer it shows a ×. True when that is clicked.
pub fn removable_header(ui: &mut Ui, label: &str) -> bool {
    let t = Tokens::get();
    let rect = ui.max_rect();
    // The cells below are fields: line up with their text.
    ui.add_space(t.form_inset);
    if !ui.rect_contains_pointer(rect) {
        heading(ui, label);
        return false;
    }
    let side = rect.height().min(t.space_10 * 2.0);
    let remove = Align2::RIGHT_CENTER.anchor_size(rect.right_center(), egui::Vec2::splat(side));
    let text = rect.with_min_x(rect.left() + t.form_inset).with_max_x(remove.left());
    ui.scope_builder(UiBuilder::new().max_rect(text), |ui| heading(ui, label));
    let response = super::actions::icon_button_colored(ui, remove, "close", "Remove the column", Some(t.form_error));
    let name = format!("dialog:button:{label}:×");
    registry::publish_handle(&name, remove.center());
    registry::publish_rect(&name, remove);
    response.clicked()
}

/// The bin that deletes a row: quiet at rest, red under the pointer or with the keyboard on it.
pub fn bin_button(ui: &mut Ui, tooltip: &str) -> Response {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(t.control_height), Sense::hover());
    let ink = if ui.is_enabled() && ui.rect_contains_pointer(rect) { t.form_error } else { t.form_dim };
    let response = super::actions::icon_button_colored(ui, rect, "delete", tooltip, Some(ink));
    // Scripts name the bin by its row's label or by "Actions", with a word or a ×.
    for row in ["Actions", super::layout::label(ui)] {
        for action in [tr_label("Delete"), "Delete", "×"] {
            let name = format!("dialog:button:{row}:{action}");
            registry::publish_handle(&name, rect.center());
            registry::publish_rect(&name, rect);
        }
    }
    response
}

/// The button over a table that opens the menu of columns to add. The menu stays open for a click
/// inside it (it has a filter); its entries close it.
pub fn add_column_button<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = Tokens::get();
    let label = tr_label("Add column");
    let text = ui.painter().layout_no_wrap(label.to_owned(), type_face::semibold(t.font_label), t.form_ink).size().x.ceil();
    let content = t.space_14 + t.space_6 + text;
    let (rect, response) = ui.allocate_exact_size(vec2(content + t.space_12 * 2.0, t.control_height), Sense::click());
    let (fill, ink, _) = super::actions::normal_button_look(ui, &response);
    ui.painter().rect_filled(rect, t.control_radius, fill);
    plus_label(ui, rect.left() + t.space_12, rect, label, ink);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    registry::publish_handle("dialog:menu:Add Column", rect.center());
    registry::publish_rect("dialog:menu:Add Column", rect);
    let response = response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(tr_label("Add Column"));
    let menu = Container::new(ui.ctx(), Surface::Popup).menu(&response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let was_open = menu.is_open();
    let shown = menu.show(|ui| super::scope(ui, add));
    if was_open {
        // Escape closed the menu; the dialog behind must not take it too.
        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }
    shown.map(|shown| shown.inner)
}

/// The pill beside the configuration in use: the accent, filled.
pub fn active_pill(ui: &mut Ui) {
    let t = Tokens::get();
    let label = tr_label("Active");
    let font = type_face::semibold(t.font_small);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, t.on_accent);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x.ceil() + t.space_16, t.font_small + t.space_8), Sense::hover());
    ui.painter().rect_filled(rect, rect.height() / 2.0, t.accent);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, t.on_accent);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), label));
    let name = format!("dialog:inline:{label}");
    registry::publish_handle(&name, rect.center());
    registry::publish_rect(&name, rect);
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
