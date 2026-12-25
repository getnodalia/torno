// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tables: columns sized from their headings, rows of cells, and the controls of their headings.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::sync::Arc;

use egui::{Align, CursorIcon, Id, Layout, Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder, UiStackInfo, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_rect};

use crate::actions::{Tone, paint_button};
use crate::container::value_hosts::{self, Menu};
use crate::widget::{self, ROW_TAG, RowKind, RowTag};
use crate::{BackingTooltipExt as _, disclosure, icons, style, type_face};

/// The stack tag of a table cell.
const CELL_TAG: &str = "torno-kit/table-cell";
/// Dragged widths that are kept for one key.
const MAX_WIDTHS: usize = 64;
/// The narrowest column a drag or a saved width gives.
const MIN_DRAGGED: f32 = 24.0;
/// Rows that can be skipped at once.
const MAX_SKIPPED: usize = 10_000_000;
/// The share of a row that [`label_actions`] gives to the name.
const NAME_SHARE: f32 = 0.45;

/// Whether `ui` is inside a table cell, where fields show only under the pointer or focus.
pub(crate) fn in_cell(ui: &Ui) -> bool {
    ui.stack().iter().any(|frame| frame.tags().contains(CELL_TAG))
}

pub struct Column<'a> {
    label: &'a str,
    weight: f32,
    manual: Option<f32>,
    flex: bool,
    icon_only: bool,
    min_content: f32,
}

impl<'a> Column<'a> {
    pub fn new(label: &'a str, width: f32) -> Self {
        Self { label, weight: width, manual: None, flex: false, icon_only: false, min_content: 0.0 }
    }

    pub fn manual_width(mut self, width: Option<f32>) -> Self {
        self.manual = width.filter(|w| w.is_finite() && *w > 0.0).map(|w| w.max(MIN_DRAGGED));
        self
    }

    pub fn flex(mut self) -> Self {
        self.flex = true;
        self
    }

    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    pub fn min_content_width(mut self, width: f32) -> Self {
        self.min_content = crate::dimension(width);
        self
    }

    fn headingless(&self) -> bool {
        self.icon_only || self.label.is_empty()
    }

    fn weight(&self) -> f32 {
        crate::dimension(self.weight)
    }
}

/// Divides `free` between columns. A column with a share above zero grows with it, but none goes
/// below its own width.
fn shared(own: &[f32], shares: &[f32], free: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = own.to_vec();
    let mut growing: Vec<bool> = shares.iter().map(|share| *share > 0.0).collect();
    loop {
        let held: f32 = own.iter().zip(&growing).filter(|(_, grows)| !**grows).map(|(own, _)| *own).sum();
        let weight: f32 = shares.iter().zip(&growing).filter(|(_, grows)| **grows).map(|(share, _)| *share).sum();
        if !(weight > 0.0) {
            return widths;
        }
        let rest = (free - held).max(0.0);
        let mut kept = false;
        for ((width, grows), (own, share)) in widths.iter_mut().zip(&mut growing).zip(own.iter().zip(shares)) {
            if !*grows {
                continue;
            }
            let part = rest * (*share / weight);
            if part < *own {
                *width = *own;
                *grows = false;
                kept = true;
            } else {
                *width = part;
            }
        }
        if !kept {
            return widths;
        }
    }
}

/// Puts the column edges on whole pixels, never past where they were.
fn snapped(widths: &[f32], pixels_per_point: f32) -> Vec<f32> {
    let scale = if pixels_per_point.is_finite() && pixels_per_point > 0.0 { pixels_per_point } else { 1.0 };
    let (mut edge, mut last) = (0.0_f32, 0.0_f32);
    widths
        .iter()
        .map(|width| {
            edge += width;
            let at = (edge * scale + 1e-3).floor() / scale;
            let snapped = (at - last).max(0.0);
            last = at;
            snapped
        })
        .collect()
}

/// The width of each column in `room`, with the widths the person dragged.
fn layout(ui: &Ui, columns: &[Column<'_>], dragged: &[Option<f32>], room: f32) -> Vec<f32> {
    let t = Tokens::get();
    let floor_row = crate::row_height();
    let font = type_face::semibold(t.font_small);
    let mut own = Vec::with_capacity(columns.len());
    let mut shares = Vec::with_capacity(columns.len());
    for (i, column) in columns.iter().enumerate() {
        let dragged = dragged.get(i).copied().flatten().filter(|w| w.is_finite()).map(|w| w.max(MIN_DRAGGED)).or(column.manual);
        let floor = column.min_content;
        let width = match dragged {
            Some(width) => width,
            None if column.flex || column.headingless() => floor.max(floor_row),
            None => {
                let words = crate::text::width(ui, torno_ui_text::tr_label(column.label), font.clone()).ceil();
                let header = (words + t.space_4).clamp(t.form_label_width, 1.6 * t.form_label_width);
                floor.max(words).max(header * column.weight())
            }
        };
        own.push(crate::dimension(width));
        shares.push(if column.flex && dragged.is_none() { column.weight() } else { 0.0 });
    }
    let free = crate::dimension(room - t.space_8 * (columns.len() as f32 + 1.0));
    snapped(&shared(&own, &shares, free), ui.ctx().pixels_per_point())
}

pub struct Table<'a> {
    id: &'a str,
    columns: &'a [Column<'a>],
    room: f32,
    widths: RefCell<Vec<f32>>,
    rows: usize,
    reveal: Option<Rect>,
}

/// A table that scrolls sideways when its columns do not fit. `empty` shows when no row is added.
pub fn table_custom<R>(ui: &mut Ui, id: &str, columns: &[Column<'_>], empty: &str, add: impl FnOnce(&mut Ui, &mut Table<'_>) -> R) -> R {
    let room = widget::available(ui);
    let widths = layout(ui, columns, &[], room);
    let output = ScrollArea::horizontal().id_salt(("table", id)).auto_shrink([false, true]).content_margin(0).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut table = Table { id, columns, room, widths: RefCell::new(widths), rows: 0, reveal: None };
        let out = add(ui, &mut table);
        if table.rows == 0 && !empty.is_empty() {
            let t = Tokens::get();
            let words = egui::RichText::new(torno_ui_text::tr_label(empty)).size(t.font_small).color(t.form_dim);
            ui.add_space(t.space_8);
            ui.add(egui::Label::new(words).wrap());
        }
        (out, table.reveal)
    });
    if ui.is_visible() {
        publish_rect(&format!("dialog:table:{id}:viewport"), output.inner_rect);
        publish_count(&format!("dialog:table:{id}:content_width"), f64::from(output.content_size.x));
    }
    let (out, reveal) = output.inner;
    if let Some(rect) = reveal {
        ui.scroll_to_rect(rect, None);
    }
    out
}

impl Table<'_> {
    /// The width of the rows: the columns and the gaps around them, and at least the room.
    fn width(&self) -> f32 {
        let t = Tokens::get();
        let widths = self.widths.borrow();
        let content: f32 = widths.iter().sum::<f32>() + t.space_8 * (widths.len() as f32 + 1.0);
        content.max(self.room)
    }

    /// The horizontal extent of each column in a row that starts at `left`.
    fn spans(&self, left: f32) -> Vec<(f32, f32)> {
        let gap = Tokens::get().space_8;
        let mut x = left + gap;
        self.widths
            .borrow()
            .iter()
            .map(|width| {
                let span = (x, *width);
                x += width + gap;
                span
            })
            .collect()
    }

    /// Scrolls the container around the table so `rect` shows.
    pub fn reveal_row(&mut self, rect: Rect) {
        self.reveal = Some(rect);
    }

    /// The band of headings. `header` draws one and returns true, or leaves it to its label.
    pub fn headers(&self, ui: &mut Ui, mut header: impl FnMut(&mut Ui, usize) -> bool) {
        self.header_band(ui, &mut header);
    }

    fn header_band(&self, ui: &mut Ui, header: &mut dyn FnMut(&mut Ui, usize) -> bool) -> Rect {
        let t = Tokens::get();
        let (band, _) = ui.allocate_exact_size(vec2(self.width(), crate::row_height()), Sense::hover());
        ui.painter().rect_filled(band, 0, t.form_ink.gamma_multiply(0.06));
        for (i, ((x, width), column)) in self.spans(band.left()).into_iter().zip(self.columns).enumerate() {
            let cell = Rect::from_min_size(pos2(x, band.top()), vec2(width, band.height()));
            let builder = UiBuilder::new().id_salt(("header", i)).max_rect(cell).layout(Layout::left_to_right(Align::Center));
            let mut child = ui.new_child(builder);
            child.set_clip_rect(cell.intersect(ui.clip_rect()));
            if !header(&mut child, i) && !column.icon_only && !column.label.is_empty() {
                let words = torno_ui_text::tr_label(column.label);
                if ui.is_rect_visible(cell) {
                    let galley = widget::line(ui, words, type_face::semibold(t.font_small), t.form_dim, width);
                    widget::paint_left(child.painter(), cell, galley, t.form_dim);
                }
                child.interact(cell, child.scope_id().with("heading"), Sense::hover()).on_backed_text(words.to_owned());
            }
            if ui.is_visible() {
                publish_rect(&format!("dialog:column:{}:{}", self.id, column.label), cell);
            }
        }
        band
    }

    /// Headings with a grip between columns. The widths are kept under `key`.
    pub fn headers_resizable(&self, ui: &mut Ui, key: Id, mut header: impl FnMut(&mut Ui, usize) -> bool) {
        let t = Tokens::get();
        let mut kept: Vec<Option<f32>> = ui.data_mut(|d| d.get_persisted(key)).unwrap_or_default();
        kept.truncate(MAX_WIDTHS);
        *self.widths.borrow_mut() = layout(ui, self.columns, &kept, self.room);
        let band = self.header_band(ui, &mut header);
        let spans = self.spans(band.left());
        let mut changed = false;
        let between = spans.len().saturating_sub(1).min(MAX_WIDTHS);
        for (i, (x, width)) in spans.into_iter().take(between).enumerate() {
            let at = x + width + t.space_8 / 2.0;
            let grip = Rect::from_x_y_ranges(at - t.space_4..=at + t.space_4, band.y_range());
            let id = key.with(("grip", self.id, i));
            let response = ui.interact(grip, id, Sense::click_and_drag()).on_hover_and_drag_cursor(CursorIcon::ResizeColumn);
            if response.drag_started() {
                ui.data_mut(|d| d.insert_temp(id, width));
            }
            let mut set = None;
            if response.dragged()
                && let Some(from) = ui.data(|d| d.get_temp::<f32>(id))
                && let Some((origin, now)) = ui.input(|input| input.pointer.press_origin().zip(input.pointer.latest_pos()))
            {
                let wanted = from + now.x - origin.x;
                if wanted.is_finite() {
                    set = Some(Some(wanted.max(MIN_DRAGGED)));
                }
            }
            if response.double_clicked() {
                set = Some(None);
            }
            if let Some(width) = set {
                if kept.len() <= i {
                    kept.resize(i + 1, None);
                }
                if let Some(slot) = kept.get_mut(i) {
                    changed |= *slot != width;
                    *slot = width;
                }
            }
            if response.hovered() || response.dragged() {
                ui.painter().vline(at, band.y_range(), egui::Stroke::new(style::RING, t.form_primary));
            }
            if ui.is_visible() {
                let name = format!("dialog:column_divider:{}:{i}", self.id);
                publish_rect(&name, grip);
                publish_handle(&name, grip.center());
            }
        }
        if changed {
            *self.widths.borrow_mut() = layout(ui, self.columns, &kept, self.room);
            ui.data_mut(|d| d.insert_persisted(key, kept));
            ui.ctx().request_repaint();
        }
    }

    /// A clickable row of cells.
    pub fn row(&mut self, ui: &mut Ui, key: &str, selected: bool, add: impl FnOnce(&mut TableRow<'_>)) -> Response {
        let t = Tokens::get();
        let first = self.rows == 0;
        self.rows = self.rows.saturating_add(1);
        let (rect, response) = ui.allocate_exact_size(vec2(self.width(), crate::table_row_height()), Sense::click());
        let enabled = ui.is_enabled();
        if ui.is_rect_visible(rect) {
            if selected {
                ui.painter().rect_filled(rect, 0, t.selected_bg);
            } else if enabled && response.contains_pointer() {
                ui.painter().rect_filled(rect, 0, t.hover);
            }
            if !first {
                t.secondary_hline(ui.painter(), rect.x_range(), rect.top(), t.control_border);
            }
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, key));
        if ui.is_visible() {
            publish_rect(&format!("dialog:table:{}:{key}", self.id), rect);
        }
        let spans = self.spans(rect.left());
        add(&mut TableRow { ui, table: self, key, rect, spans, next: 0 });
        response
    }

    /// Like [`Table::row`], but only takes the room of a row that is off screen and not forced.
    pub fn row_visible(&mut self, ui: &mut Ui, key: &str, selected: bool, force: bool, add: impl FnOnce(&mut TableRow<'_>)) -> Response {
        let size = vec2(self.width(), crate::table_row_height());
        if !force && !ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, size)) {
            self.rows = self.rows.saturating_add(1);
            return ui.allocate_exact_size(size, Sense::hover()).1;
        }
        self.row(ui, key, selected, add)
    }

    /// Takes the room of `count` rows.
    pub fn skip_rows(&mut self, ui: &mut Ui, count: usize) {
        if count == 0 {
            return;
        }
        self.rows = self.rows.saturating_add(count);
        let height = crate::table_row_height() * count.min(MAX_SKIPPED) as f32;
        ui.allocate_exact_size(vec2(self.width(), height), Sense::hover());
    }

    /// The line under the rows that adds one.
    pub fn add_prompt(&mut self, ui: &mut Ui, label: &str, tooltip: &str) -> Response {
        let t = Tokens::get();
        let words = torno_ui_text::tr_label(label);
        let font = type_face::medium(t.font_label);
        let text = crate::text::width(ui, words, font.clone()).ceil();
        let (line, _) = ui.allocate_exact_size(vec2(self.width(), crate::table_row_height()), Sense::hover());
        let width = (t.space_8 * 2.0 + style::ICON + style::ICON_GAP + text).min(line.width());
        let rect = Rect::from_min_size(pos2(line.left(), line.center().y - t.control_height / 2.0), vec2(width, t.control_height));
        let id = ui.scope_id().with(("add-prompt", self.id));
        let response = widget::hand(ui.interact(rect, id, Sense::click()));
        if ui.is_rect_visible(rect) {
            let radius = style::control_radius(&t);
            if response.hovered() || response.has_focus() {
                ui.painter().rect_filled(rect, radius, t.hover);
            }
            widget::focus_ring(ui.painter(), rect, radius, &response, &t);
            let icon = Rect::from_min_size(pos2(rect.left() + t.space_8, rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
            icons::paint_ink(ui.painter(), icon, "plus", t.form_primary);
            let galley = widget::line(ui, words, font, t.form_primary, crate::dimension(rect.right() - icon.right() - style::ICON_GAP));
            widget::paint_left(ui.painter(), rect.with_min_x(icon.right() + style::ICON_GAP), galley, t.form_primary);
        }
        let enabled = response.enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, words));
        if ui.is_visible() {
            let name = format!("dialog:table:{}:add", self.id);
            publish_rect(&name, rect);
            publish_handle(&name, rect.center());
        }
        if tooltip.is_empty() {
            response
        } else {
            let tip = torno_ui_text::tr_label(tooltip).to_owned();
            let out = response.clone();
            response.on_backed_text(tip);
            out
        }
    }
}

pub struct TableRow<'a> {
    ui: &'a mut Ui,
    table: &'a Table<'a>,
    key: &'a str,
    rect: Rect,
    spans: Vec<(f32, f32)>,
    next: usize,
}

impl TableRow<'_> {
    /// The next column's cell. Past the last column the contents are not shown.
    pub fn cell<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        let index = self.next;
        self.next = self.next.saturating_add(1);
        let (Some(&(x, width)), Some(column)) = (self.spans.get(index), self.table.columns.get(index)) else {
            let builder = UiBuilder::new().id_salt(("cell", self.key, index)).max_rect(Rect::from_min_size(self.rect.min, vec2(0.0, 0.0)));
            let mut child = self.ui.new_child(builder);
            child.set_invisible();
            child.set_clip_rect(Rect::NOTHING);
            return add(&mut child);
        };
        let cell = Rect::from_min_size(pos2(x, self.rect.top()), vec2(width, self.rect.height()));
        let tags = UiStackInfo::default()
            .with_tag_value(ROW_TAG, RowTag { label: Arc::from(column.label), kind: RowKind::Form })
            .with_tag_value(CELL_TAG, ());
        let builder =
            UiBuilder::new().id_salt(("cell", self.key, index)).max_rect(cell).layout(Layout::left_to_right(Align::Center)).ui_stack_info(tags);
        let mut child = self.ui.new_child(builder);
        child.set_clip_rect(cell.intersect(self.ui.clip_rect()));
        child.spacing_mut().text_edit_width = width;
        let resting = &mut child.visuals_mut().widgets.inactive;
        resting.bg_fill = egui::Color32::TRANSPARENT;
        resting.weak_bg_fill = egui::Color32::TRANSPARENT;
        resting.bg_stroke = egui::Stroke::NONE;
        if self.ui.is_visible() {
            publish_rect(&format!("dialog:table:{}:{}:cell:{}", self.table.id, self.key, column.label), cell);
        }
        add(&mut child)
    }
}

/// A name with the actions for it after it.
pub fn label_actions(ui: &mut Ui, text: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let t = Tokens::get();
        let width = (widget::available(ui) * NAME_SHARE).floor();
        let (rect, response) = ui.allocate_exact_size(vec2(width, crate::row_height()), Sense::hover());
        let words = torno_ui_text::tr_label(text);
        if ui.is_rect_visible(rect) {
            let galley = widget::line(ui, words, egui::FontId::proportional(t.font_label), t.form_ink, width);
            widget::paint_left(ui.painter(), rect, galley, t.form_ink);
        }
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, words));
        add(ui);
    });
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Sort {
    #[default]
    Listed,
    Ascending,
    Descending,
}

impl Sort {
    pub fn next(self) -> Self {
        match self {
            Sort::Listed => Sort::Ascending,
            Sort::Ascending => Sort::Descending,
            Sort::Descending => Sort::Listed,
        }
    }

    /// Sorts `items` by their key; equal ones keep their order.
    pub fn apply<T>(self, items: &mut [T], key: impl Fn(&T) -> &str) {
        match self {
            Sort::Listed => {}
            Sort::Ascending => items.sort_by(|a, b| natural_cmp(key(a), key(b))),
            Sort::Descending => items.sort_by(|a, b| natural_cmp(key(b), key(a))),
        }
    }
}

/// The run of digits at the start of `text`, and the rest.
fn digits(text: &str) -> (&str, &str) {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    text.split_at_checked(end).unwrap_or((text, ""))
}

/// Compares names as people read them: numbers by value, letters without case.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a, b);
    loop {
        let (mut l, mut r) = (left.chars(), right.chars());
        let (x, y) = match (l.next(), r.next()) {
            (Some(x), Some(y)) => (x, y),
            (x, y) => {
                // Ran out: the shorter first, then a full tie falls back to length and bytes.
                return x.is_some().cmp(&y.is_some()).then_with(|| a.len().cmp(&b.len())).then_with(|| a.cmp(b));
            }
        };
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let ((m, after_m), (n, after_n)) = (digits(left), digits(right));
            let (value_m, value_n) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
            (left, right) = (after_m, after_n);
            value_m.len().cmp(&value_n.len()).then_with(|| value_m.cmp(value_n)).then_with(|| m.len().cmp(&n.len()))
        } else {
            (left, right) = (l.as_str(), r.as_str());
            x.to_lowercase().cmp(y.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// A heading that fills its cell and cycles the order on a click.
pub fn sort_header(ui: &mut Ui, label: &str, sort: &mut Sort) -> Response {
    let t = Tokens::get();
    let size = vec2(widget::available(ui), crate::row_height().min(crate::dimension(ui.available_height())));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let mut response = widget::hand(response);
    if response.clicked() {
        *sort = sort.next();
        response.mark_changed();
    }
    let words = torno_ui_text::tr_label(label);
    if ui.is_rect_visible(rect) {
        widget::focus_ring(ui.painter(), rect, style::control_radius(&t), &response, &t);
        let galley = widget::line(ui, words, type_face::semibold(t.font_small), t.form_dim, crate::dimension(rect.width() - style::ICON));
        let at = pos2(rect.left() + galley.size().x + style::ICON / 2.0, rect.center().y);
        widget::paint_left(ui.painter(), rect, galley, t.form_dim);
        match *sort {
            Sort::Ascending => disclosure::disclosure_up(ui.painter(), at, t.form_ink),
            Sort::Descending => disclosure::disclosure(ui.painter(), at, true, t.form_ink),
            Sort::Listed if response.hovered() => disclosure::disclosure(ui.painter(), at, true, t.form_dim),
            Sort::Listed => {}
        }
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, words));
    let tip = match *sort {
        Sort::Listed => "Sort A to Z",
        Sort::Ascending => "Sort Z to A",
        Sort::Descending => "Back to the original order",
    };
    let out = response.clone();
    response.on_backed_text(torno_ui_text::tr_label(tip).to_owned());
    out
}

/// A heading of a column that can be removed. True when the person asked for that.
pub fn removable_header(ui: &mut Ui, label: &str) -> bool {
    let t = Tokens::get();
    let size = vec2(widget::available(ui), crate::row_height().min(crate::dimension(ui.available_height())));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let side = style::TARGET.min(rect.height());
    let cross = Rect::from_min_size(pos2(rect.right() - side, rect.center().y - side / 2.0), vec2(side, side));
    let id = ui.scope_id().with(("remove-column", label));
    let response = widget::hand(ui.interact(cross, id, Sense::click()));
    let words = torno_ui_text::tr_label(label);
    let tip = torno_ui_text::tr_label("Remove the column");
    if ui.is_rect_visible(rect) {
        let left = rect.left() + t.form_inset;
        let galley = widget::line(ui, words, type_face::semibold(t.font_small), t.form_dim, crate::dimension(cross.left() - left));
        widget::paint_left(ui.painter(), rect.with_min_x(left), galley, t.form_dim);
        if ui.rect_contains_pointer(rect) || response.has_focus() {
            icons::paint_ink(ui.painter(), cross.shrink((side - style::ICON).max(0.0) / 2.0), "ndl:close", t.form_error);
        }
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tip));
    if ui.is_visible() {
        let name = format!("dialog:button:{label}:\u{d7}");
        publish_rect(&name, cross);
        publish_handle(&name, cross.center());
    }
    let clicked = response.clicked();
    response.on_backed_text(tip.to_owned());
    clicked
}

/// The square button that deletes a row.
pub fn bin_button(ui: &mut Ui, tooltip: &str) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(t.control_height, t.control_height), Sense::click());
    let response = widget::hand(response);
    let words = torno_ui_text::tr_label(tooltip).to_owned();
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        let hot = response.hovered() || response.has_focus();
        if hot {
            ui.painter().rect_filled(rect, radius, t.hover);
        }
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
        let icon = Rect::from_min_size(rect.center() - vec2(style::ICON, style::ICON) / 2.0, vec2(style::ICON, style::ICON));
        icons::paint_ink(ui.painter(), icon, "delete", if hot { t.form_error } else { t.form_dim });
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &words));
    if ui.is_visible() {
        let row = widget::row_label(ui).to_owned();
        let translated = torno_ui_text::tr_label("Delete");
        for scope in ["Actions", row.as_str()] {
            if scope.is_empty() {
                continue;
            }
            for action in [translated, "Delete", "\u{d7}"] {
                let name = format!("dialog:button:{scope}:{action}");
                publish_rect(&name, rect);
                publish_handle(&name, rect.center());
            }
        }
    }
    let out = response.clone();
    if !words.is_empty() {
        response.on_backed_text(words);
    }
    out
}

/// "Add column", with the choices in a menu under it.
pub fn add_column_button<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    column_menu(ui, false, add)
}

/// [`add_column_button`], as only a plus when `narrow`.
pub(crate) fn column_menu<R>(ui: &mut Ui, narrow: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = Tokens::get();
    let words = torno_ui_text::tr_label("Add column");
    let font = type_face::medium(t.font_button);
    let text = if narrow { 0.0 } else { crate::text::width(ui, words, font.clone()).ceil() + style::ICON_GAP };
    let width = if narrow { t.control_height } else { 2.0 * t.space_8 + style::ICON + text };
    let width = width.min(widget::available(ui).max(t.control_height));
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.control_height), Sense::click());
    let response = widget::hand(response);
    if ui.is_rect_visible(rect) {
        let ink = paint_button(ui, rect, &response, Tone::Normal);
        let left = if narrow { rect.center().x - style::ICON / 2.0 } else { rect.left() + t.space_8 };
        let icon = Rect::from_min_size(pos2(left, rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
        icons::paint_ink(ui.painter(), icon, "plus", ink);
        if !narrow {
            let galley = widget::line(ui, words, font, ink, crate::dimension(rect.right() - icon.right() - style::ICON_GAP));
            widget::paint_left(ui.painter(), rect.with_min_x(icon.right() + style::ICON_GAP), galley, ink);
        }
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, words));
    if ui.is_visible() {
        publish_rect("dialog:menu:Add Column", rect);
        publish_handle("dialog:menu:Add Column", rect.center());
    }
    let id = ui.scope_id().with("add-column");
    let out = value_hosts::menu(&response, Menu::panel(id), add);
    if narrow {
        response.on_backed_text(words.to_owned());
    }
    out
}

/// The "Active" pill.
pub fn active_pill(ui: &mut Ui) {
    let t = Tokens::get();
    let words = torno_ui_text::tr_label("Active");
    let font = type_face::medium(t.font_small);
    let ink = widget::readable(&t, t.form_primary, t.pref_on_accent);
    let galley = widget::unwrapped(ui, words, font, ink);
    let height = galley.size().y + t.space_4;
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 2.0 * t.space_8, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, style::pill(height), t.form_primary);
        widget::paint_centred(ui.painter(), rect, galley, ink);
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, words));
    if ui.is_visible() {
        let name = format!("dialog:inline:{words}");
        publish_rect(&name, rect);
        publish_handle(&name, rect.center());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flex_columns_share_what_the_others_leave() {
        assert_eq!(shared(&[10.0, 10.0, 10.0], &[1.0, 2.0, 1.0], 400.0), vec![100.0, 200.0, 100.0]);
        assert_eq!(shared(&[50.0, 200.0, 10.0], &[0.0, 1.0, 1.0], 300.0), vec![50.0, 200.0, 50.0]);
        assert_eq!(shared(&[80.0, 90.0], &[1.0, 1.0], 20.0), vec![80.0, 90.0]);
        assert_eq!(shared(&[], &[], 100.0), Vec::<f32>::new());
    }

    #[test]
    fn snapped_columns_never_take_more_than_the_room() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for room in [100.0_f32, 333.33, 401.7] {
                let widths = snapped(&shared(&[10.0; 7], &[1.0; 7], room), scale);
                assert!(widths.iter().sum::<f32>() <= room + 1e-3, "{widths:?} in {room} at {scale}");
                assert!(widths.iter().all(|w| (w * scale - (w * scale).round()).abs() < 1e-3), "{widths:?} at {scale}");
            }
        }
    }
}
