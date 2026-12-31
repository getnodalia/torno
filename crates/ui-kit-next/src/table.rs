// SPDX-License-Identifier: MIT OR Apache-2.0
//! Horizontally scrollable tables with proportional flex columns, resizable dividers, virtualized rows, and natural sorting.

use std::cmp::Ordering;
use std::sync::Arc;

use egui::{
    Align, Color32, CursorIcon, FontId, Id, Layout, Rect, Response, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, UiKind, UiStackInfo, Vec2,
    WidgetInfo, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_handle, publish_rect};

use crate::actions::{Tone, paint_button};
use crate::container::value_hosts::{self, Menu as HostMenu};
use crate::widget::{ROW_TAG, RowKind, RowTag};
use crate::{BackingTooltipExt as _, dimension, disclosure, disclosure_up, icons, row_height, style, table_row_height, text, type_face, widget};

const CELL_STACK_TAG: &str = "torno-kit/table-cell";
const MIN_COLUMN_WIDTH: f32 = 24.0;
const MAX_RESIZABLE_COLUMNS: usize = 64;
const MAX_SKIPPED_ROWS: usize = 10_000_000;
const LABEL_ACTIONS_SHARE: f32 = 0.45;

/// Returns true while building widgets inside a [`TableRow::cell`] closure.
pub(crate) fn in_cell(ui: &Ui) -> bool {
    ui.stack().iter().any(|frame| frame.tags().get_downcast::<bool>(CELL_STACK_TAG).copied().unwrap_or(false))
}

/// Column layout specification for [`table_custom`].
pub struct Column<'a> {
    label: &'a str,
    weight: f32,
    manual: Option<f32>,
    flex: bool,
    icon_only: bool,
    min_content: f32,
}

impl<'a> Column<'a> {
    /// Creates a column with header `label` and proportional sizing `weight`.
    pub fn new(label: &'a str, weight: f32) -> Self {
        Self { label, weight, manual: None, flex: false, icon_only: false, min_content: 0.0 }
    }

    /// Overrides automatic sizing with an explicit width in points when finite and positive.
    pub fn manual_width(mut self, width: Option<f32>) -> Self {
        self.manual = width.filter(|w| w.is_finite() && *w > 0.0);
        self
    }

    /// Allows the column to absorb remaining horizontal space proportionally by weight.
    pub fn flex(mut self) -> Self {
        self.flex = true;
        self
    }

    /// Suppresses default header text rendering and uses compact minimum width.
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// Sets a lower bound on the column's content width in points.
    pub fn min_content_width(mut self, width: f32) -> Self {
        self.min_content = dimension(width);
        self
    }
}

/// Active table layout state passed to the body closure of [`table_custom`].
pub struct Table<'a> {
    id: &'a str,
    columns: &'a [Column<'a>],
    widths: Vec<f32>,
    total_width: f32,
    room: f32,
    rows: usize,
    reveal: Option<Rect>,
}

impl<'a> Table<'a> {
    /// Requests that the outer container scroll `rect` into view after the table finishes.
    pub fn reveal_row(&mut self, rect: Rect) {
        self.reveal = Some(rect);
    }

    /// Draws the column header strip without resize handles.
    pub fn headers(&self, ui: &mut Ui, header: impl FnMut(&mut Ui, usize) -> bool) {
        self.paint_headers(ui, &self.widths, self.total_width, header);
    }

    /// Draws the column header strip with interactive resize dividers persisted under `key`.
    pub fn headers_resizable(&self, ui: &mut Ui, key: Id, header: impl FnMut(&mut Ui, usize) -> bool) {
        let mut stored = load_stored_widths(ui, key, self.columns.len());
        let (widths, total_width) = resolve_layout(ui, self.columns, self.room, Some(&stored));
        let band = self.paint_headers(ui, &widths, total_width, header);

        let tokens = Tokens::get();
        let gap = tokens.space_8;
        let grip_half = tokens.space_4;
        let divider_count = self.columns.len().saturating_sub(1).min(MAX_RESIZABLE_COLUMNS);
        let mut cursor_x = band.left() + gap;
        let mut modified = false;

        for idx in 0..divider_count {
            let col_w = widths.get(idx).copied().unwrap_or(0.0);
            let divider_x = cursor_x + col_w + gap * 0.5;
            cursor_x += col_w + gap;

            let grip_rect = Rect::from_min_max(pos2(divider_x - grip_half, band.top()), pos2(divider_x + grip_half, band.bottom()));
            let grip_id = key.with(("divider", idx));
            let response = ui.interact(grip_rect, grip_id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeColumn);

            if ui.is_visible() {
                let name = format!("dialog:column_divider:{}:{idx}", self.id);
                publish_rect(&name, grip_rect);
                publish_handle(&name, grip_rect.center());
            }

            if response.double_clicked() {
                if let Some(slot) = stored.get_mut(idx) {
                    *slot = None;
                    modified = true;
                }
            } else if response.dragged() {
                let delta = response.drag_delta().x;
                if delta.is_finite() {
                    let updated = (col_w + delta).max(MIN_COLUMN_WIDTH);
                    if updated.is_finite()
                        && let Some(slot) = stored.get_mut(idx)
                    {
                        *slot = Some(updated);
                        modified = true;
                    }
                }
            }

            if (response.hovered() || response.dragged()) && ui.is_rect_visible(grip_rect) {
                ui.painter()
                    .line_segment([pos2(divider_x, band.top()), pos2(divider_x, band.bottom())], Stroke::new(style::RING, tokens.form_primary));
            }
        }

        if modified {
            ui.ctx().data_mut(|store| store.insert_persisted(key, stored));
            ui.ctx().request_repaint();
        }
    }

    fn paint_headers(&self, ui: &mut Ui, widths: &[f32], total_width: f32, mut header: impl FnMut(&mut Ui, usize) -> bool) -> Rect {
        let tokens = Tokens::get();
        let height = row_height();
        let (band, _) = ui.allocate_exact_size(vec2(total_width, height), Sense::hover());
        if ui.is_rect_visible(band) {
            ui.painter().rect_filled(band, 0.0, tokens.form_ink.gamma_multiply(0.06));
        }

        let gap = tokens.space_8;
        let mut cursor_x = band.left() + gap;
        for (idx, col) in self.columns.iter().enumerate() {
            let col_w = widths.get(idx).copied().unwrap_or(0.0);
            let cell_rect = Rect::from_min_size(pos2(cursor_x, band.top()), vec2(col_w, height));
            cursor_x += col_w + gap;

            if ui.is_visible() {
                publish_rect(&format!("dialog:column:{}:{}", self.id, col.label), cell_rect);
            }

            let mut cell_ui = ui
                .new_child(UiBuilder::new().id_salt(("table-header", self.id, idx)).max_rect(cell_rect).layout(Layout::left_to_right(Align::Center)));
            cell_ui.set_clip_rect(cell_rect.intersect(ui.clip_rect()));

            let custom_drawn = header(&mut cell_ui, idx);
            if !custom_drawn && !col.icon_only && !col.label.is_empty() {
                let translated = torno_ui_text::tr_label(col.label);
                let galley = widget::line(&cell_ui, translated, type_face::semibold(tokens.font_small), tokens.form_dim, col_w);
                if cell_ui.is_rect_visible(cell_rect) {
                    widget::paint_left(cell_ui.painter(), cell_rect, galley, tokens.form_dim);
                }
                let hover_resp = cell_ui.interact(cell_rect, cell_ui.scope_id().with("tip"), Sense::hover());
                let _ = hover_resp.on_backed_text(translated);
            }
        }
        band
    }

    /// Draws one interactive table row and populates its cells via `add`.
    pub fn row(&mut self, ui: &mut Ui, key: &str, selected: bool, add: impl FnOnce(&mut TableRow<'_>)) -> Response {
        let row_idx = self.rows;
        self.rows = self.rows.saturating_add(1);
        let tokens = Tokens::get();
        let height = table_row_height();
        let (rect, response) = ui.allocate_exact_size(vec2(self.total_width, height), Sense::click());
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, key));

        if ui.is_visible() {
            publish_rect(&format!("dialog:table:{}:{key}", self.id), rect);
        }

        if ui.is_rect_visible(rect) {
            let pointer_inside = ui.rect_contains_pointer(rect);
            if selected {
                ui.painter().rect_filled(rect, 0.0, tokens.selected_bg);
            } else if enabled && pointer_inside {
                ui.painter().rect_filled(rect, 0.0, tokens.hover);
            }
            if row_idx > 0 {
                tokens.secondary_hline(ui.painter(), rect.x_range(), rect.top(), tokens.control_border);
            }
        }

        let mut row_ctx = TableRow {
            ui,
            table_id: self.id,
            row_key: key,
            columns: self.columns,
            widths: &self.widths,
            rect,
            gap: tokens.space_8,
            cursor_x: rect.left() + tokens.space_8,
            col_index: 0,
        };
        add(&mut row_ctx);
        response
    }

    /// Draws a row only if it intersects the visible clip region (or `force` is true); otherwise reserves height.
    pub fn row_visible(&mut self, ui: &mut Ui, key: &str, selected: bool, force: bool, add: impl FnOnce(&mut TableRow<'_>)) -> Response {
        let height = table_row_height();
        let predicted = Rect::from_min_size(ui.cursor().min, vec2(self.total_width, height));
        if !force && !ui.is_rect_visible(predicted) {
            self.rows = self.rows.saturating_add(1);
            let (_, response) = ui.allocate_exact_size(vec2(self.total_width, height), Sense::hover());
            return response;
        }
        self.row(ui, key, selected, add)
    }

    /// Reserves vertical space for `count` off-screen virtualized rows without instantiating widgets.
    pub fn skip_rows(&mut self, ui: &mut Ui, count: usize) {
        if count == 0 {
            return;
        }
        self.rows = self.rows.saturating_add(count);
        let bounded = count.min(MAX_SKIPPED_ROWS) as f32;
        let height = dimension(table_row_height() * bounded);
        let _ = ui.allocate_exact_size(vec2(self.total_width, height), Sense::hover());
    }

    /// Draws the trailing "add row" action button below the table rows.
    pub fn add_prompt(&mut self, ui: &mut Ui, label: &str, tooltip: &str) -> Response {
        let tokens = Tokens::get();
        let band_height = table_row_height();
        let (band, _) = ui.allocate_exact_size(vec2(self.total_width, band_height), Sense::hover());
        let translated = torno_ui_text::tr_label(label);
        let font = type_face::medium(tokens.font_label);
        let text_galley = widget::unwrapped(ui, translated, font, tokens.form_primary);
        let btn_height = tokens.control_height;
        let btn_width = dimension(tokens.space_8 * 2.0 + style::ICON + style::ICON_GAP + text_galley.size().x).min(self.total_width);
        let btn_top = band.center().y - btn_height * 0.5;
        let btn_rect = Rect::from_min_size(pos2(band.left() + tokens.space_8, btn_top), vec2(btn_width, btn_height));
        let btn_id = ui.scope_id().with(("table-add", self.id));
        let mut response = widget::hand(ui.interact(btn_rect, btn_id, Sense::click()));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), translated));

        if ui.is_visible() {
            let name = format!("dialog:table:{}:add", self.id);
            publish_rect(&name, btn_rect);
            publish_handle(&name, btn_rect.center());
        }

        if ui.is_rect_visible(btn_rect) {
            let radius = style::control_radius(&tokens);
            if response.hovered() {
                ui.painter().rect_filled(btn_rect, radius, tokens.hover);
            }
            widget::focus_ring(ui.painter(), btn_rect, radius, &response, &tokens);

            let icon_center = pos2(btn_rect.left() + tokens.space_8 + style::ICON * 0.5, btn_rect.center().y);
            let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(style::ICON));
            icons::paint_ink(ui.painter(), icon_rect, "plus", tokens.form_primary);

            let label_left = icon_rect.right() + style::ICON_GAP;
            let label_rect = Rect::from_min_max(pos2(label_left, btn_rect.top()), pos2(btn_rect.right(), btn_rect.bottom()));
            widget::paint_left(ui.painter(), label_rect, text_galley, tokens.form_primary);
        }

        if !tooltip.is_empty() {
            response = response.on_backed_text(torno_ui_text::tr_label(tooltip));
        }
        response
    }
}

/// Cursor emitting sequential cells inside a single [`Table::row`].
pub struct TableRow<'a> {
    ui: &'a mut Ui,
    table_id: &'a str,
    row_key: &'a str,
    columns: &'a [Column<'a>],
    widths: &'a [f32],
    rect: Rect,
    gap: f32,
    cursor_x: f32,
    col_index: usize,
}

impl TableRow<'_> {
    /// Emits the next cell in the current row; extra cells past the column list run invisibly without rendering.
    pub fn cell<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        let idx = self.col_index;
        self.col_index = self.col_index.saturating_add(1);

        let Some(col) = self.columns.get(idx) else {
            let mut hidden = self.ui.new_child(
                UiBuilder::new()
                    .id_salt(("table-extra-cell", self.table_id, self.row_key, idx))
                    .max_rect(Rect::from_min_size(self.rect.min, Vec2::ZERO))
                    .invisible(),
            );
            hidden.set_clip_rect(Rect::NOTHING);
            return add(&mut hidden);
        };

        let col_w = self.widths.get(idx).copied().unwrap_or(0.0);
        let cell_rect = Rect::from_min_size(pos2(self.cursor_x, self.rect.top()), vec2(col_w, self.rect.height()));
        self.cursor_x += col_w + self.gap;

        if self.ui.is_visible() {
            publish_rect(&format!("dialog:table:{}:{}:cell:{}", self.table_id, self.row_key, col.label), cell_rect);
        }

        let cell_info = UiStackInfo::new(UiKind::GenericArea)
            .with_tag_value(ROW_TAG, RowTag { label: Arc::from(col.label), kind: RowKind::Form })
            .with_tag_value(CELL_STACK_TAG, true);
        let mut cell_ui = self.ui.new_child(
            UiBuilder::new()
                .id_salt(("table-cell", self.table_id, self.row_key, idx))
                .max_rect(cell_rect)
                .layout(Layout::left_to_right(Align::Center))
                .ui_stack_info(cell_info),
        );
        cell_ui.set_clip_rect(cell_rect.intersect(self.ui.clip_rect()));
        cell_ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        cell_ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
        cell_ui.spacing_mut().text_edit_width = col_w;
        add(&mut cell_ui)
    }
}

/// Renders a horizontally scrollable table with pixel-snapped column layout and empty-state copy.
pub fn table_custom<R>(ui: &mut Ui, id: &str, columns: &[Column<'_>], empty: &str, add: impl FnOnce(&mut Ui, &mut Table<'_>) -> R) -> R {
    let tokens = Tokens::get();
    let room = dimension(ui.available_width());
    let (widths, total_width) = resolve_layout(ui, columns, room, None);

    let mut reveal_target: Option<Rect> = None;
    let output = ScrollArea::horizontal().id_salt(("table", id)).auto_shrink([false, true]).content_margin(0).show(ui, |scroll_ui| {
        scroll_ui.spacing_mut().item_spacing.y = 0.0;
        let mut table = Table { id, columns, widths, total_width, room, rows: 0, reveal: None };
        let inner = add(scroll_ui, &mut table);
        if table.rows == 0 && !empty.is_empty() {
            scroll_ui.add_space(tokens.space_8);
            let translated = torno_ui_text::tr_label(empty);
            let galley = widget::wrapped(scroll_ui, translated, FontId::proportional(tokens.font_small), tokens.form_dim, room);
            let (rect, _) = scroll_ui.allocate_exact_size(galley.size(), Sense::hover());
            if scroll_ui.is_rect_visible(rect) {
                scroll_ui.painter().galley(rect.min, galley, tokens.form_dim);
            }
        }
        reveal_target = table.reveal;
        inner
    });

    if ui.is_visible() {
        publish_rect(&format!("dialog:table:{id}:viewport"), output.inner_rect);
        publish_count(&format!("dialog:table:{id}:content_width"), f64::from(output.content_size.x));
    }

    if let Some(rect) = reveal_target {
        ui.scroll_to_rect(rect, None);
    }
    output.inner
}

fn load_stored_widths(ui: &Ui, key: Id, col_count: usize) -> Vec<Option<f32>> {
    let mut stored: Vec<Option<f32>> = ui.ctx().data_mut(|store| store.get_persisted::<Vec<Option<f32>>>(key)).unwrap_or_default();
    stored.truncate(MAX_RESIZABLE_COLUMNS);
    for entry in &mut stored {
        if let Some(w) = *entry
            && (!w.is_finite() || w <= 0.0)
        {
            *entry = None;
        }
    }
    let target_len = col_count.min(MAX_RESIZABLE_COLUMNS);
    if stored.len() < target_len {
        stored.resize(target_len, None);
    }
    stored
}

fn resolve_layout(ui: &Ui, columns: &[Column<'_>], room: f32, dragged: Option<&[Option<f32>]>) -> (Vec<f32>, f32) {
    if columns.is_empty() {
        return (Vec::new(), room);
    }
    let tokens = Tokens::get();
    let gap = tokens.space_8;
    let total_gaps = gap * (columns.len() + 1) as f32;

    let mut own_widths = Vec::with_capacity(columns.len());
    let mut flex_flags = Vec::with_capacity(columns.len());
    let mut safe_weights = Vec::with_capacity(columns.len());

    for (idx, col) in columns.iter().enumerate() {
        let dragged_w = dragged.and_then(|list| list.get(idx).copied().flatten()).filter(|w| w.is_finite() && *w > 0.0);
        let weight = dimension(col.weight);
        let min_c = dimension(col.min_content);

        let own = if let Some(explicit) = dragged_w.or(col.manual) {
            explicit.max(MIN_COLUMN_WIDTH)
        } else if col.flex || col.icon_only || col.label.is_empty() {
            min_c.max(row_height())
        } else {
            let translated = torno_ui_text::tr_label(col.label);
            let words = text::width(ui, translated, type_face::semibold(tokens.font_small)).ceil();
            let header = (words + tokens.space_4).clamp(tokens.form_label_width, 1.6 * tokens.form_label_width);
            min_c.max(words).max(header * weight)
        };

        own_widths.push(dimension(own));
        flex_flags.push(col.flex && dragged_w.is_none());
        safe_weights.push(if weight > 0.0 { weight } else { 1.0 });
    }

    let mut final_widths = own_widths.clone();
    let mut locked: Vec<bool> = flex_flags.iter().map(|&is_flex| !is_flex).collect();
    let free_space = dimension(room - total_gaps);

    loop {
        let fixed_sum: f32 = final_widths.iter().zip(locked.iter()).filter_map(|(&w, &is_locked)| is_locked.then_some(w)).sum();
        let remaining = dimension(free_space - fixed_sum);
        let active_weight: f32 = safe_weights.iter().zip(locked.iter()).filter_map(|(&wt, &is_locked)| (!is_locked).then_some(wt)).sum();
        if active_weight <= 0.0 {
            break;
        }

        let mut locked_any = false;
        for idx in 0..columns.len() {
            if locked.get(idx).copied().unwrap_or(true) {
                continue;
            }
            let wt = safe_weights.get(idx).copied().unwrap_or(1.0);
            let share = remaining * (wt / active_weight);
            let floor_w = own_widths.get(idx).copied().unwrap_or(0.0);
            if share <= floor_w {
                if let Some(slot) = final_widths.get_mut(idx) {
                    *slot = floor_w;
                }
                if let Some(flag) = locked.get_mut(idx) {
                    *flag = true;
                }
                locked_any = true;
            } else if let Some(slot) = final_widths.get_mut(idx) {
                *slot = share;
            }
        }
        if !locked_any {
            break;
        }
    }

    let raw_ppp = ui.ctx().pixels_per_point();
    let ppp = if raw_ppp.is_finite() && raw_ppp > 0.0 { raw_ppp } else { 1.0 };
    let snap_floor = |pt: f32| -> f32 {
        let scaled = pt * ppp + 1.0e-3;
        if scaled.is_finite() { (scaled.floor() / ppp).max(0.0) } else { 0.0 }
    };

    let mut snapped = Vec::with_capacity(final_widths.len());
    let mut running = gap;
    let mut prev_snapped_end = snap_floor(running);
    for w in final_widths {
        let col_end = running + w;
        let snapped_end = snap_floor(col_end);
        let snapped_w = (snapped_end - prev_snapped_end).max(0.0);
        snapped.push(snapped_w);
        running = col_end + gap;
        prev_snapped_end = snap_floor(running);
    }

    let content_width = snapped.iter().copied().sum::<f32>() + total_gaps;
    let clamped_total =
        if content_width > room && snapped.iter().copied().sum::<f32>() + total_gaps <= room + 1.0 / ppp { room } else { content_width };
    (snapped, dimension(clamped_total))
}

/// Draws a single horizontal line pairing a left-aligned truncated label (45% width) with trailing action widgets.
pub fn label_actions(ui: &mut Ui, text_label: &str, add: impl FnOnce(&mut Ui)) {
    let tokens = Tokens::get();
    let available = widget::available(ui);
    let label_width = (available * LABEL_ACTIONS_SHARE).floor();
    ui.horizontal(|row_ui| {
        let translated = torno_ui_text::tr_label(text_label);
        let galley = widget::line(row_ui, translated, FontId::proportional(tokens.font_label), tokens.form_ink, label_width);
        let (rect, response) = row_ui.allocate_exact_size(vec2(label_width, row_height()), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, row_ui.is_enabled(), translated));
        if row_ui.is_visible() {
            publish_rect(&format!("dialog:cell:{text_label}"), rect);
            publish_handle(&format!("dialog:cell:{text_label}"), rect.center());
        }
        if row_ui.is_rect_visible(rect) {
            widget::paint_left(row_ui.painter(), rect, galley, tokens.form_ink);
        }
        add(row_ui);
    });
}

/// Three-state column ordering cycled by [`sort_header`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    /// Original source order.
    #[default]
    Listed,
    /// Ascending natural order.
    Ascending,
    /// Descending natural order.
    Descending,
}

impl Sort {
    /// Advances `Listed -> Ascending -> Descending -> Listed`.
    pub fn next(self) -> Self {
        match self {
            Self::Listed => Self::Ascending,
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Listed,
        }
    }

    /// Stably orders `items` according to `self` using [`natural_cmp`] on the extracted key.
    pub fn apply<T>(self, items: &mut [T], key: impl Fn(&T) -> &str) {
        match self {
            Self::Listed => {}
            Self::Ascending => items.sort_by(|left, right| natural_cmp(key(left), key(right))),
            Self::Descending => items.sort_by(|left, right| natural_cmp(key(right), key(left))),
        }
    }
}

/// Compares two strings using case-insensitive natural ordering where contiguous ASCII digit runs compare numerically.
pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let mut a = left;
    let mut b = right;

    while !a.is_empty() && !b.is_empty() {
        let a_digit = a.as_bytes().first().is_some_and(u8::is_ascii_digit);
        let b_digit = b.as_bytes().first().is_some_and(u8::is_ascii_digit);

        if a_digit && b_digit {
            let a_len = count_ascii_digits(a);
            let b_len = count_ascii_digits(b);
            let (a_run, a_rest) = a.split_at(a_len);
            let (b_run, b_rest) = b.split_at(b_len);

            let cmp = compare_digit_runs(a_run, b_run);
            if cmp != Ordering::Equal {
                return cmp;
            }
            a = a_rest;
            b = b_rest;
            continue;
        }

        let Some(ca) = a.chars().next() else {
            break;
        };
        let Some(cb) = b.chars().next() else {
            break;
        };

        let cmp = ca.to_lowercase().cmp(cb.to_lowercase());
        if cmp != Ordering::Equal {
            return cmp;
        }
        a = &a[ca.len_utf8()..];
        b = &b[cb.len_utf8()..];
    }

    a.is_empty().cmp(&b.is_empty()).reverse().then_with(|| left.len().cmp(&right.len())).then_with(|| left.cmp(right))
}

fn count_ascii_digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

fn compare_digit_runs(left: &str, right: &str) -> Ordering {
    let left_sig = left.trim_start_matches('0');
    let right_sig = right.trim_start_matches('0');
    left_sig.len().cmp(&right_sig.len()).then_with(|| left_sig.cmp(right_sig)).then_with(|| left.len().cmp(&right.len()))
}

/// Interactive column header that cycles `sort` on click and paints the matching directional chevron.
pub fn sort_header(ui: &mut Ui, label: &str, sort: &mut Sort) -> Response {
    let tokens = Tokens::get();
    let translated = torno_ui_text::tr_label(label);
    let size = vec2(widget::available(ui), row_height());
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    response = widget::hand(response);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), translated));

    if response.clicked() {
        *sort = sort.next();
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let icon_room = tokens.form_section_icon_size + tokens.space_4;
        let text_max = dimension(rect.width() - icon_room);
        let ink = if response.hovered() || *sort != Sort::Listed { tokens.form_ink } else { tokens.form_dim };
        let galley = widget::line(ui, translated, type_face::semibold(tokens.font_small), ink, text_max);
        let text_width = galley.size().x;
        widget::paint_left(ui.painter(), rect, galley, ink);

        let chevron_x =
            (rect.left() + text_width + tokens.space_4 + tokens.form_section_icon_size * 0.5).min(rect.right() - tokens.form_section_icon_size * 0.5);
        let center = pos2(chevron_x, rect.center().y);
        match *sort {
            Sort::Ascending => disclosure_up(ui.painter(), center, tokens.form_ink),
            Sort::Descending => disclosure(ui.painter(), center, true, tokens.form_ink),
            Sort::Listed if response.hovered() => disclosure(ui.painter(), center, true, tokens.form_dim),
            Sort::Listed => {}
        }
    }

    let tip = match *sort {
        Sort::Listed => "Sort A to Z",
        Sort::Ascending => "Sort Z to A",
        Sort::Descending => "Back to the original order",
    };
    response.on_backed_text(torno_ui_text::tr_label(tip))
}

/// Draws a column header with a right-aligned remove button revealed on hover or keyboard focus.
///
/// Returns true when the remove icon button was clicked.
pub fn removable_header(ui: &mut Ui, label: &str) -> bool {
    let tokens = Tokens::get();
    let translated = torno_ui_text::tr_label(label);
    let (rect, _) = ui.allocate_exact_size(vec2(widget::available(ui), row_height()), Sense::hover());

    let btn_side = tokens.control_height.min(rect.height()).min(rect.width());
    let btn_rect = Rect::from_min_size(pos2(rect.right() - btn_side, rect.center().y - btn_side * 0.5), vec2(btn_side, btn_side));
    let btn_id = ui.scope_id().with(("remove-col", label));
    let response = widget::hand(ui.interact(btn_rect, btn_id, Sense::click())).on_backed_text(torno_ui_text::tr_label("Remove the column"));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), torno_ui_text::tr_label("Remove the column")));

    if ui.is_rect_visible(rect) {
        let show_close = ui.rect_contains_pointer(rect) || response.has_focus();
        let right_limit = if show_close { btn_rect.left() - tokens.space_2 } else { rect.right() };
        let label_rect = Rect::from_min_max(pos2(rect.left() + tokens.form_inset, rect.top()), pos2(right_limit.max(rect.left()), rect.bottom()));
        let galley = widget::line(ui, translated, type_face::semibold(tokens.font_small), tokens.form_dim, dimension(label_rect.width()));
        widget::paint_left(ui.painter(), label_rect, galley, tokens.form_dim);

        if show_close {
            // Named only while it is there to be pressed.
            if ui.is_visible() {
                let name = format!("dialog:button:{label}:×");
                publish_rect(&name, btn_rect);
                publish_handle(&name, btn_rect.center());
            }
            let radius = style::control_radius(&tokens);
            if response.hovered() {
                ui.painter().rect_filled(btn_rect, radius, tokens.hover);
            }
            widget::focus_ring(ui.painter(), btn_rect, radius, &response, &tokens);
            let icon_rect = Rect::from_center_size(btn_rect.center(), Vec2::splat(style::ICON));
            icons::paint_ink(ui.painter(), icon_rect, "ndl:close", tokens.form_error);
        }
    }

    response.clicked()
}

/// Square trash-can icon button for deleting a table row.
pub fn bin_button(ui: &mut Ui, tooltip: &str) -> Response {
    let tokens = Tokens::get();
    let side = tokens.control_height;
    let (rect, raw_response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let mut response = widget::hand(raw_response);
    let delete_label = torno_ui_text::tr_label("Delete");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), delete_label));

    if ui.is_visible() {
        let row_scope = widget::row_label(ui);
        let scopes = ["Actions", row_scope];
        let actions = [delete_label, "Delete", "×"];
        for scope in scopes {
            if scope.is_empty() {
                continue;
            }
            for action in actions {
                let name = format!("dialog:button:{scope}:{action}");
                publish_rect(&name, rect);
                publish_handle(&name, rect.center());
            }
        }
    }

    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&tokens);
        let hot = response.hovered() || response.has_focus();
        if response.hovered() {
            ui.painter().rect_filled(rect, radius, tokens.hover);
        }
        widget::focus_ring(ui.painter(), rect, radius, &response, &tokens);
        let ink = if hot { tokens.form_error } else { tokens.form_dim };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(style::ICON));
        icons::paint_ink(ui.painter(), icon_rect, "delete", ink);
    }

    if !tooltip.is_empty() {
        response = response.on_backed_text(torno_ui_text::tr_label(tooltip));
    }
    response
}

/// Styled "+" button that opens a popup menu for adding a table column.
pub fn add_column_button<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    column_menu(ui, false, add)
}

/// Internal add-column popup trigger shared by [`add_column_button`] and compact grid headers.
pub(crate) fn column_menu<R>(ui: &mut Ui, narrow: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let tokens = Tokens::get();
    let translated = torno_ui_text::tr_label("Add column");
    let height = tokens.control_height;

    let (width, label_galley) = if narrow {
        (height, None)
    } else {
        let galley = widget::unwrapped(ui, translated, FontId::proportional(tokens.font_label), tokens.form_ink);
        let total = tokens.space_8 * 2.0 + style::ICON + style::ICON_GAP + galley.size().x;
        (dimension(total).min(widget::available(ui)), Some(galley))
    };

    let (rect, raw_response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let mut response = widget::hand(raw_response);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), translated));

    if ui.is_visible() {
        publish_rect("dialog:menu:Add Column", rect);
        publish_handle("dialog:menu:Add Column", rect.center());
    }

    if ui.is_rect_visible(rect) {
        let ink = paint_button(ui, rect, &response, Tone::Normal);
        if let Some(galley) = label_galley {
            let icon_center = pos2(rect.left() + tokens.space_8 + style::ICON * 0.5, rect.center().y);
            let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(style::ICON));
            icons::paint_ink(ui.painter(), icon_rect, "plus", ink);
            let text_rect = Rect::from_min_max(pos2(icon_rect.right() + style::ICON_GAP, rect.top()), rect.max);
            widget::paint_left(ui.painter(), text_rect, galley, ink);
        } else {
            let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(style::ICON));
            icons::paint_ink(ui.painter(), icon_rect, "plus", ink);
        }
    }

    if narrow {
        response = response.on_backed_text(translated);
    }

    let menu_id = response.id.with("column-menu");
    value_hosts::menu(&response, HostMenu::panel(menu_id), add)
}

/// Draws a filled primary-accent pill badge displaying the translated `"Active"` status label.
pub fn active_pill(ui: &mut Ui) {
    let tokens = Tokens::get();
    let words = torno_ui_text::tr_label("Active");
    let fill = tokens.form_primary;
    let ink = widget::readable(&tokens, fill, tokens.pref_on_accent);
    let galley = widget::unwrapped(ui, words, type_face::semibold(tokens.font_caption), ink);
    let height = tokens.font_caption + tokens.space_4;
    let width = galley.size().x + tokens.space_8 * 2.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), words));

    if ui.is_visible() {
        let name = format!("dialog:inline:{words}");
        publish_rect(&name, rect);
        publish_handle(&name, rect.center());
    }

    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, style::pill(height), fill);
        widget::paint_centred(ui.painter(), rect, galley, ink);
    }
}
