// SPDX-License-Identifier: MIT OR Apache-2.0
//! One frame of a grid: the keyboard, the rows in view, the pointer and the editor.

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{
    Event, EventFilter, FocusDirection, FontId, Id, ImeEvent, Key, Modifiers, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use super::ops::{tick_text, ticked};
use super::{CellEditor, CellKind, Editing, GridColumn, GridOutput, GridSource, Rows, Spot, State, expression_cell};
use crate::container::value_hosts;
use crate::table::{Table, column_menu};
use crate::{BackingTooltipExt as _, style, type_face, widget};

/// The most rows built for one view, whatever the clip rect claims.
const MAX_BUILT: usize = 512;

pub(super) struct View<'a> {
    id: &'a str,
    state_id: Id,
    pub(super) columns: &'a [GridColumn],
    pub(super) rows: &'a Rows,
    pub(super) out: GridOutput,
    /// The grid or its editor has the keyboard.
    holds: bool,
}

/// How an edit ends.
enum End {
    Drop,
    All,
    /// Keep, then move by the key that ended it.
    Keep(Option<Key>, bool),
}

impl<'a> View<'a> {
    pub(super) fn new(id: &'a str, state_id: Id, columns: &'a [GridColumn], rows: &'a Rows) -> Self {
        Self { id, state_id, columns, rows, out: GridOutput::default(), holds: false }
    }

    fn focus_id(&self) -> Id {
        self.state_id.with("keyboard")
    }

    pub(super) fn kind<S: GridSource>(&self, source: &S, src: usize, col: usize) -> Option<CellKind> {
        let column = self.columns.get(col)?;
        Some(source.kind(src, col).unwrap_or_else(|| column.kind.clone()))
    }

    pub(super) fn spot<S: GridSource>(&self, source: &S, row: usize, col: usize) -> Option<Spot> {
        if col >= self.columns.len() {
            return None;
        }
        self.rows.key(source, row).map(|key| Spot { key, row, col })
    }

    /// Where a remembered cell is now; a row that is gone leaves its place to the one there.
    fn follow<S: GridSource>(&self, source: &S, spot: &Spot) -> Option<Spot> {
        let col = spot.col.min(self.columns.len().checked_sub(1)?);
        match self.rows.find(source, &spot.key, spot.row) {
            Some(row) => Some(Spot { key: spot.key.clone(), row, col }),
            None => self.spot(source, spot.row.min(self.rows.len().checked_sub(1)?), col),
        }
    }

    /// Brings what was remembered up to date with the rows as they are now.
    pub(super) fn settle<S: GridSource>(&mut self, source: &mut S, state: &mut State) {
        state.cursor = state.cursor.as_ref().and_then(|spot| self.follow(source, spot));
        state.anchor = state.anchor.as_ref().and_then(|spot| self.follow(source, spot));
        state.edit = state.edit.take().and_then(|mut edit| {
            let row = self.rows.find(source, &edit.at.key, edit.at.row)?;
            edit.at.row = row;
            (edit.at.col < self.columns.len()).then_some(edit)
        });
        if let Some(why) = state.refusal.take()
            && let Some((key, col, text, by_key)) = state.committed.take()
        {
            let was = state.cursor.as_ref().map_or(0, |spot| spot.row);
            let row = self.rows.find(source, &key, was);
            match row.and_then(|row| self.rows.source(row).map(|src| (row, src))) {
                Some((row, src)) if by_key && col < self.columns.len() => {
                    let at = Spot { key, row, col };
                    state.cursor = Some(at.clone());
                    state.anchor = Some(at.clone());
                    state.edit = Some(Editing {
                        at,
                        text,
                        original: source.text(src, col).into_owned(),
                        fresh: true,
                        select_all: false,
                        click: None,
                        error: Some(why),
                        skip: usize::MAX,
                    });
                }
                _ => state.note(&key, col, why),
            }
        }
    }

    /// Moves the cursor; the range grows from the anchor when `extend`.
    fn go<S: GridSource>(&self, source: &S, state: &mut State, row: usize, col: usize, extend: bool) {
        let Some(spot) = self.spot(source, row, col) else { return };
        if !extend {
            state.anchor = Some(spot.clone());
        } else if state.anchor.is_none() {
            state.anchor = state.cursor.clone();
        }
        state.cursor = Some(spot);
        state.scroll = true;
    }

    /// The cell after or before, along the rows.
    fn along(&self, row: usize, col: usize, forward: bool) -> (usize, usize) {
        let (rows, columns) = (self.rows.len(), self.columns.len());
        if forward {
            if col + 1 < columns {
                (row, col + 1)
            } else if row + 1 < rows {
                (row + 1, 0)
            } else {
                (row, col)
            }
        } else if col > 0 {
            (row, col - 1)
        } else if row > 0 {
            (row - 1, columns.saturating_sub(1))
        } else {
            (row, col)
        }
    }

    /// Opens the editor on a typed cell. `replace` starts it empty.
    fn begin<S: GridSource>(
        &self,
        source: &S,
        state: &mut State,
        (row, col): (usize, usize),
        replace: bool,
        click: Option<f32>,
        skip: usize,
    ) -> bool {
        let Some(src) = self.rows.source(row) else { return false };
        if !self.kind(source, src, col).is_some_and(|kind| kind.typed()) {
            return false;
        }
        let Some(at) = self.spot(source, row, col) else { return false };
        let original = source.text(src, col).into_owned();
        let text = if replace { String::new() } else { original.clone() };
        let select_all = !replace && click.is_none();
        state.edit = Some(Editing { at, text, original, fresh: true, select_all, click, error: None, skip });
        true
    }

    /// Takes the keyboard and acts on the keys while no cell is being edited.
    pub(super) fn keyboard<S: GridSource>(&mut self, ui: &mut Ui, source: &mut S, state: &mut State) {
        let focus = self.focus_id();
        if state.take {
            ui.memory_mut(|m| m.request_focus(focus));
            state.take = false;
        }
        let holds = ui.memory(|m| m.has_focus(focus));
        if holds || state.edit.is_some() {
            // Tab and the arrows never leave the grid, even before its filter is in place.
            ui.memory_mut(|m| m.move_focus(FocusDirection::None));
        }
        ui.interact(Rect::from_min_size(ui.cursor().min, Vec2::ZERO), focus, Sense::focusable_noninteractive());
        ui.memory_mut(|m| {
            let all = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
            m.set_focus_lock_filter(focus, all);
        });
        self.holds = holds || state.edit.is_some();
        if !holds || state.edit.is_some() || !ui.is_enabled() || value_hosts::any_open(ui.ctx()) {
            return;
        }
        let events = ui.input(|i| i.raw.events.clone());
        let mut acted = false;
        for (n, event) in events.iter().enumerate() {
            if state.edit.is_some() || self.rows.len() == 0 || self.columns.is_empty() {
                break;
            }
            match event {
                Event::Key { key, pressed: true, modifiers, repeat, .. } if !modifiers.alt => {
                    self.key(ui, source, state, (*key, *modifiers, *repeat), n, &mut acted);
                }
                Event::Copy if !acted => {
                    self.copy(ui, source, state);
                    acted = true;
                }
                Event::Cut if !acted => {
                    self.copy(ui, source, state);
                    self.clear(source, state);
                    acted = true;
                }
                Event::Paste(text) if !acted => {
                    self.paste(source, state, text);
                    acted = true;
                }
                Event::Text(text) if !acted && text.chars().any(|c| !c.is_control()) => {
                    acted = self.type_over(source, state, n);
                }
                Event::Ime(ImeEvent::Preedit { text, .. } | ImeEvent::Commit(text)) if !acted && !text.is_empty() => {
                    acted = self.type_over(source, state, n);
                }
                _ => {}
            }
        }
    }

    /// Typed text starts an edit that replaces the cell; the editor takes the text itself.
    fn type_over<S: GridSource>(&self, source: &S, state: &mut State, event: usize) -> bool {
        let at = state.cursor.as_ref().map_or((0, 0), |spot| (spot.row, spot.col));
        if state.cursor.is_none() {
            self.go(source, state, 0, 0, false);
        }
        self.begin(source, state, at, true, None, event + 1)
    }

    fn key<S: GridSource>(
        &mut self,
        ui: &mut Ui,
        source: &mut S,
        state: &mut State,
        (key, modifiers, repeat): (Key, Modifiers, bool),
        event: usize,
        acted: &mut bool,
    ) {
        let (shift, command) = (modifiers.shift, modifiers.command);
        let (last_row, last_col) = (self.rows.len().saturating_sub(1), self.columns.len().saturating_sub(1));
        let at = state.cursor.as_ref().map(|spot| (spot.row, spot.col));
        let (row, col) = at.unwrap_or((0, 0));
        let mut used = true;
        match key {
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight => {
                let to = match key {
                    _ if at.is_none() => (0, 0),
                    Key::ArrowUp => (if command { 0 } else { row.saturating_sub(1) }, col),
                    Key::ArrowDown => (if command { last_row } else { (row + 1).min(last_row) }, col),
                    Key::ArrowLeft => (row, if command { 0 } else { col.saturating_sub(1) }),
                    _ => (row, if command { last_col } else { (col + 1).min(last_col) }),
                };
                self.go(source, state, to.0, to.1, shift);
            }
            Key::Tab if !command => {
                let to = if at.is_none() { (0, 0) } else { self.along(row, col, !shift) };
                self.go(source, state, to.0, to.1, false);
            }
            Key::Enter if !command => {
                let to = if shift { row.saturating_sub(1) } else { (row + 1).min(last_row) };
                self.go(source, state, if at.is_none() { 0 } else { to }, col, false);
            }
            Key::Home => self.go(source, state, if command { 0 } else { row }, 0, shift),
            Key::End => self.go(source, state, if command { last_row } else { row }, last_col, shift),
            Key::Escape if !repeat && state.anchor.as_ref().map(|a| (a.row, a.col)) != at => state.anchor = state.cursor.clone(),
            Key::A if command => {
                state.anchor = self.spot(source, 0, 0);
                state.cursor = self.spot(source, last_row, last_col);
            }
            Key::F2 if !*acted && at.is_some() => *acted = self.begin(source, state, (row, col), false, None, event + 1),
            Key::Space if !command && !repeat => {
                let src = at.and_then(|_| self.rows.source(row));
                if let Some(src) = src
                    && self.kind(source, src, col) == Some(CellKind::Check)
                {
                    let text = tick_text(!ticked(&source.text(src, col)));
                    self.write_or_note(source, state, (row, col), text, true);
                } else {
                    used = false;
                }
            }
            Key::C | Key::X if command && !*acted => {
                self.copy(ui, source, state);
                if key == Key::X {
                    self.clear(source, state);
                }
                *acted = true;
            }
            Key::D if command && !*acted => {
                self.fill(source, state);
                *acted = true;
            }
            Key::Delete | Key::Backspace if !command && !*acted => {
                self.clear(source, state);
                *acted = true;
            }
            _ => used = false,
        }
        if used {
            ui.input_mut(|i| i.consume_key(modifiers, key));
        }
    }

    pub(super) fn heading<S: GridSource>(&self, ui: &mut Ui, source: &mut S, col: usize) -> bool {
        let Some(column) = self.columns.get(col) else {
            column_menu(ui, true, |ui| source.add_column(ui));
            return true;
        };
        if source.header(ui, col) || column.icon_only || column.label.is_empty() {
            return true;
        }
        let t = Tokens::get();
        let rect = ui.max_rect();
        let words = torno_ui_text::tr_label(&column.label);
        let inset = if column.kind.typed() { t.form_inset } else { 0.0 };
        let inner = rect.with_min_x(rect.left() + inset);
        if ui.is_rect_visible(rect) {
            let galley = widget::line(ui, words, type_face::semibold(t.font_small), t.form_dim, inner.width());
            widget::paint_left(ui.painter(), inner, galley, t.form_dim);
        }
        ui.interact(rect, ui.scope_id().with("heading"), Sense::hover()).on_backed_text(words.to_owned());
        true
    }

    /// Builds the rows in view, and takes the room of the others.
    pub(super) fn rows<S: GridSource>(&mut self, ui: &mut Ui, table: &mut Table<'_>, source: &mut S, state: &mut State) {
        let count = self.rows.len();
        let height = crate::table_row_height();
        let top = ui.cursor().top();
        let clip = ui.clip_rect();
        // `as` takes what is not a number, or is below zero, as zero.
        let first = (((clip.top() - top) / height).floor() as usize).min(count);
        let last = (((clip.bottom() - top) / height).ceil() as usize).clamp(first, count).min(first.saturating_add(MAX_BUILT));
        let mut wanted: Vec<usize> = (first..last).collect();
        let edited = state.edit.as_ref().map(|edit| edit.at.row);
        let sought = state.scroll.then(|| state.cursor.as_ref().map(|spot| spot.row)).flatten();
        wanted.extend([edited, sought].into_iter().flatten().filter(|row| !(first..last).contains(row)));
        wanted.sort_unstable();
        wanted.dedup();
        let mut next = 0;
        for at in wanted {
            let Some(src) = self.rows.source(at) else { continue };
            table.skip_rows(ui, at.saturating_sub(next));
            let key = source.row_key(src).into_owned();
            table.row(ui, &key, false, |row| {
                for col in 0..self.columns.len() {
                    row.cell(|ui| self.cell(ui, source, state, (at, src, col), &key));
                }
            });
            next = at + 1;
        }
        table.skip_rows(ui, count.saturating_sub(next));
    }

    fn cell<S: GridSource>(&mut self, ui: &mut Ui, source: &mut S, state: &mut State, (at, src, col): (usize, usize, usize), key: &str) {
        let columns = self.columns;
        let (Some(column), Some(kind)) = (columns.get(col), self.kind(source, src, col)) else { return };
        let t = Tokens::get();
        let rect = ui.max_rect();
        let enabled = ui.is_enabled();
        let mut response = ui.interact(rect, self.state_id.with(("cell", key, col)), Sense::click_and_drag());
        let here = |spot: Option<&Spot>| spot.is_some_and(|spot| spot.col == col && spot.key == key);
        let mut editing = here(state.edit.as_ref().map(|edit| &edit.at));

        // The pointer.
        let inside = enabled && ui.rect_contains_pointer(rect);
        let (pressed, down, shift) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers.shift));
        if inside && pressed && !editing {
            self.leave(source, state);
            self.go(source, state, at, col, shift);
            state.scroll = false;
            state.drag = true;
            ui.memory_mut(|m| m.request_focus(self.focus_id()));
            self.holds = true;
            ui.ctx().request_repaint();
        } else if inside && down && state.drag && !here(state.cursor.as_ref()) {
            self.go(source, state, at, col, true);
            state.scroll = false;
            ui.ctx().request_repaint();
        }
        if enabled && !editing && kind.typed() {
            let click = response.interact_pointer_pos().map(|pos| pos.x - rect.left());
            let opened = if response.double_clicked() {
                self.begin(source, state, (at, col), false, None, usize::MAX)
            } else if column.edit_on_click && response.clicked() && !shift {
                self.begin(source, state, (at, col), false, click, usize::MAX)
            } else {
                false
            };
            if opened {
                editing = true;
                self.holds = true;
                state.drag = false;
            }
        }

        let selected = self.holds && state.range().is_some_and(|(r0, r1, c0, c1)| (r0..=r1).contains(&at) && (c0..=c1).contains(&col));
        let radius = style::control_radius(&t);
        let visible = ui.is_rect_visible(rect);
        if visible && selected {
            ui.painter().rect_filled(rect, radius, t.selected_bg);
        }
        let message = source.message(src, col).map(|(words, wrong)| (words.into_owned(), wrong));
        let note = state.notes.iter().find(|(k, c, _)| *c == col && k == key).map(|note| note.2.clone());
        let words = if column.label.is_empty() { column.key.as_str() } else { torno_ui_text::tr_label(&column.label) };
        let name = format!("{words}, {key}");
        let text = source.text(src, col).into_owned();

        let drawn;
        if editing {
            drawn = Some(self.editor(ui, source, state, (at, src, col), &kind, &name));
        } else {
            match &kind {
                CellKind::Check => {
                    let mut on = ticked(&text);
                    let side = t.control_height.min(rect.width());
                    let square = Rect::from_center_size(rect.center(), vec2(side, t.control_height));
                    let ticked_box = crate::checkbox_at(ui, square, &name, &mut on);
                    if ticked_box.changed() {
                        let by_key = !ui.input(|i| i.pointer.any_click());
                        self.write_or_note(source, state, (at, col), tick_text(on), by_key);
                    }
                    drawn = Some(ticked_box);
                }
                CellKind::Choice(options) => {
                    let mut picked = None;
                    let row_name = column.label.as_str();
                    let current = if text.is_empty() { "" } else { torno_ui_text::tr_label(&text) };
                    let list = crate::bounded_dropdown_menu(ui, "grid-choice", current, rect.width(), |ui| {
                        for option in options {
                            let shown = torno_ui_text::tr_label(option);
                            let entry = crate::fields::list_entry(ui, shown, None, *option == text);
                            if ui.is_visible() {
                                crate::fields::publish_both(&format!("dialog:{row_name}:{option}"), entry.rect);
                            }
                            if entry.clicked() {
                                picked = Some(option.clone());
                            }
                        }
                    });
                    if let Some(picked) = picked.filter(|picked| *picked != text) {
                        self.write_or_note(source, state, (at, col), &picked, false);
                    }
                    drawn = Some(list);
                }
                CellKind::Custom => drawn = source.draw(ui, src, col),
                CellKind::Text | CellKind::Number { .. } | CellKind::Expression | CellKind::ReadOnly => {
                    // The source may take over how the cell looks.
                    drawn = source.draw(ui, src, col);
                    if visible && drawn.is_none() {
                        if kind.typed() && enabled && response.hovered() {
                            ui.painter().rect_filled(rect.shrink(style::LINE), radius, t.input_fill());
                        }
                        let ink = match &message {
                            Some((_, true)) => t.form_error,
                            _ if kind == CellKind::ReadOnly => t.form_dim,
                            _ => t.form_ink,
                        };
                        let inner = rect.shrink2(vec2(t.form_inset.min(rect.width() / 2.0), 0.0));
                        let shown = text.get(..text.floor_char_boundary(1024)).unwrap_or("");
                        let galley = widget::line(ui, shown, FontId::monospace(t.font_label), ink, inner.width());
                        let left = if matches!(kind, CellKind::Number { .. }) { inner.right() - galley.size().x } else { inner.left() };
                        ui.painter().galley(pos2(left, inner.center().y - galley.size().y / 2.0), galley, ink);
                    }
                }
            }
        }

        // A widget the source drew lies over the cell and takes its clicks: they open it too.
        if let Some(own) = drawn.as_ref()
            && enabled
            && !editing
            && kind.typed()
        {
            let click = own.interact_pointer_pos().map(|pos| pos.x - rect.left());
            let opened = if own.double_clicked() {
                self.begin(source, state, (at, col), false, None, usize::MAX)
            } else {
                column.edit_on_click && own.clicked() && !shift && self.begin(source, state, (at, col), false, click, usize::MAX)
            };
            if opened {
                self.holds = true;
                state.drag = false;
                ui.ctx().request_repaint();
            }
        }

        if visible {
            if note.is_some() {
                ui.painter().rect_stroke(rect, radius, Stroke::new(style::LINE, t.form_error), StrokeKind::Inside);
            }
            if self.holds && here(state.cursor.as_ref()) {
                ui.painter().rect_stroke(rect, radius, Stroke::new(t.space_2, t.form_primary), StrokeKind::Inside);
            }
        }
        response.widget_info(|| {
            let mut info = WidgetInfo::selected(Role::GridCell, enabled, selected, &name);
            info.current_text_value = Some(text.clone());
            info
        });
        if let Some(tip) = note.or_else(|| message.map(|message| message.0))
            && !editing
        {
            let out = response.clone();
            response.on_backed_text(tip);
            response = out;
        }
        if ui.is_visible() {
            let published = format!("grid:{}:{key}:{}", self.id, column.key);
            publish_rect(&published, rect);
            torno_ui_registry::publish_handle(&published, rect.center());
        }
        if state.scroll && here(state.cursor.as_ref()) {
            ui.scroll_to_rect(rect, None);
            state.scroll = false;
        }
        source.drawn(ui, src, col, drawn.as_ref().unwrap_or(&response), editing);
    }

    /// Draws the editor of the edited cell and ends the edit if the person did.
    fn editor<S: GridSource>(
        &mut self,
        ui: &mut Ui,
        source: &mut S,
        state: &mut State,
        (at, src, col): (usize, usize, usize),
        kind: &CellKind,
        name: &str,
    ) -> Response {
        let Some(mut edit) = state.edit.take() else { return ui.response() };
        let editor_id = self.state_id.with(("editor", edit.at.key.as_str(), col));
        let was_fresh = std::mem::take(&mut edit.fresh);
        if was_fresh {
            ui.memory_mut(|m| m.request_focus(editor_id));
            place_caret(ui, editor_id, &edit);
            // Opened by a click: the box was not there to be hit, so the toolkit takes the
            // keyboard from it again in this same frame. It asks once more in the next one.
            if ui.input(|i| i.pointer.any_click()) {
                edit.fresh = true;
                ui.ctx().request_repaint();
            }
        }
        ui.data_mut(|d| d.insert_temp(expression_cell(editor_id), *kind == CellKind::Expression));
        let CellEditor { response, taken } = source.editor(ui, src, col, editor_id, &mut edit.text);
        ui.memory_mut(|m| {
            let filter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };
            m.set_focus_lock_filter(response.id, filter);
        });
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(name.to_owned()));
        if let Some(error) = &edit.error {
            let t = Tokens::get();
            ui.painter().rect_stroke(response.rect, style::control_radius(&t), Stroke::new(style::RING, t.form_error), StrokeKind::Inside);
            response.clone().on_backed_text(error.clone());
        }

        let skip = std::mem::replace(&mut edit.skip, 0);
        let pressed = ui.input(|i| {
            i.raw.events.iter().skip(skip).find_map(|event| match event {
                Event::Key { key: key @ (Key::Escape | Key::Enter | Key::Tab), pressed: true, repeat: false, modifiers, .. } if !modifiers.alt => {
                    Some((*key, *modifiers))
                }
                _ => None,
            })
        });
        let end = match pressed {
            _ if taken => None,
            Some((Key::Escape, _)) => Some(End::Drop),
            Some((Key::Enter, modifiers)) if modifiers.command => Some(End::All),
            Some((key, modifiers)) if !modifiers.command => Some(End::Keep(Some(key), modifiers.shift)),
            _ if response.lost_focus() && !was_fresh => Some(End::Keep(None, false)),
            _ => None,
        };
        let Some(end) = end else {
            state.edit = Some(edit);
            return response;
        };
        if let Some((key, modifiers)) = pressed {
            ui.input_mut(|i| i.consume_key(modifiers, key));
        }
        match end {
            End::Drop => {
                self.out.cancelled = Some((edit.at.key, col));
                self.out.by_key = true;
                state.take = true;
            }
            End::All => {
                self.write_all(source, state, &edit.text);
                state.take = true;
            }
            End::Keep(key, shift) => {
                let by_key = key.is_some();
                match self.commit(source, state, edit, by_key) {
                    Some(open) => state.edit = Some(open),
                    None if by_key => {
                        let to = match key {
                            Some(Key::Tab) => self.along(at, col, !shift),
                            _ if shift => (at.saturating_sub(1), col),
                            _ => ((at + 1).min(self.rows.len().saturating_sub(1)), col),
                        };
                        self.go(source, state, to.0, to.1, false);
                        state.take = true;
                    }
                    None => {}
                }
            }
        }
        response
    }

    /// Writes what was typed. An edit that stays open is handed back.
    fn commit<S: GridSource>(&mut self, source: &mut S, state: &mut State, mut edit: Editing, by_key: bool) -> Option<Editing> {
        if edit.text == edit.original {
            return None;
        }
        if !self.free() {
            edit.fresh = true;
            return Some(edit);
        }
        match self.write(source, state, (edit.at.row, edit.at.col), &edit.text, by_key) {
            Ok(()) => None,
            Err(why) => {
                self.out.refused.get_or_insert_with(|| why.clone());
                if by_key {
                    edit.error = Some(why);
                    edit.fresh = true;
                    edit.select_all = false;
                    edit.click = None;
                    Some(edit)
                } else {
                    state.note(&edit.at.key, edit.at.col, why);
                    None
                }
            }
        }
    }

    /// Keeps the open edit without moving, as when another cell is pressed.
    fn leave<S: GridSource>(&mut self, source: &mut S, state: &mut State) {
        if let Some(edit) = state.edit.take() {
            state.edit = self.commit(source, state, edit, false);
        }
    }

    pub(super) fn finish(&mut self, ui: &mut Ui, state: &mut State) {
        if state.take {
            ui.memory_mut(|m| m.request_focus(self.focus_id()));
            state.take = false;
            ui.ctx().request_repaint();
        } else if state.drag && state.edit.is_none() {
            // The toolkit takes the keyboard from whatever a click did not hit, and the grid's
            // keys belong to no rectangle.
            ui.memory_mut(|m| m.request_focus(self.focus_id()));
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            state.drag = false;
        }
        state.scroll = false;
        state.selection = state.range();
        self.out.editing = state.edit.as_ref().map(|edit| (edit.at.key.clone(), edit.at.col, edit.text.clone()));
    }
}

/// Puts the text cursor of a new editor: everything selected, where clicked, or at the end.
fn place_caret(ui: &Ui, id: Id, edit: &Editing) {
    if edit.select_all {
        crate::select_all_text(ui.ctx(), id, &edit.text);
        return;
    }
    let t = Tokens::get();
    let caret = match edit.click {
        Some(x) => {
            let galley = widget::unwrapped(ui, &edit.text, FontId::monospace(t.font_label), t.form_ink);
            galley.cursor_from_pos(vec2(x - t.form_inset, galley.size().y / 2.0))
        }
        None => CCursor::new(edit.text.chars().count()),
    };
    let mut kept = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    kept.cursor.set_char_range(Some(CCursorRange::one(caret)));
    kept.store(ui.ctx(), id);
}
