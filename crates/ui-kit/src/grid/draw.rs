//! The cells of a table as they are drawn, and what is clicked in them.
use super::memory::{Caret, Place, Spot};
use super::source::{CellKind, GridSource};
use super::writes::ticked;
use crate::text::paint_text;
use crate::{BackingTooltipExt as _, checkbox, dropdown};
use egui::{Event, FontId, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

/// A press on a cell, or a click that edits it.
#[derive(Clone, Copy)]
pub(super) struct Click {
    pub place: Place,
    /// With Shift, which takes the range there.
    pub extends: bool,
    /// Edits it, from there in its text.
    pub edits: Option<Caret>,
}

impl<S: GridSource> super::Pass<'_, S> {
    /// Draws a cell and returns what was clicked in it.
    pub(super) fn cell(&mut self, ui: &mut Ui, at: &Spot, source_row: usize, answers: bool) -> Vec<Click> {
        let t = Tokens::get();
        let rect = ui.max_rect();
        let selected = self.memory.block().is_some_and(|block| !block.is_one_cell() && block.contains(at.place));
        if selected && answers {
            ui.painter().rect_filled(rect, 0.0, t.selected_bg);
        }
        if self.memory.is_edited(at.place) {
            self.edited(ui, at, source_row);
            return Vec::new();
        }
        let col = at.place.col;
        let kind = self.kind(source_row, col);
        let text = self.source.text(source_row, col).into_owned();
        let message = self.source.message(source_row, col).map(|(text, error)| (text.into_owned(), error));
        let refusal = self.memory.refusal(&at.key, col).map(|text| (text.to_owned(), true));
        let wrong = refusal.is_some() || message.as_ref().is_some_and(|(_, error)| *error);

        let mut response = ui.interact(rect, self.key.with(("cell", &at.key, col)), Sense::click_and_drag());
        match self.control(ui, at, source_row, &kind, &text) {
            Some(control) => response = response.union(control),
            None => words(ui, rect, &text, &kind, wrong, response.hovered()),
        }
        if let Some((message, _)) = refusal.or(message) {
            response = response.backing_on_hover_text(message);
        }
        if wrong {
            ui.painter().rect_stroke(rect.shrink(0.5), t.control_radius, Stroke::new(1.0, t.form_error), StrokeKind::Inside);
        }
        let is_cursor = self.memory.is_cursor(at.place);
        if is_cursor && answers {
            ui.painter().rect_stroke(rect, t.control_radius, Stroke::new(t.space_2, t.accent), StrokeKind::Inside);
        }
        let (name, enabled) = (self.name(at), ui.is_enabled());
        response.widget_info(|| WidgetInfo {
            current_text_value: Some(text.clone()),
            selected: Some(is_cursor || selected),
            ..WidgetInfo::labeled(Role::GridCell, enabled, &name)
        });
        publish_target(&self.handle(at), rect);
        let clicks = self.clicks(ui, at.place, &response, &kind, &text);
        self.source.drawn(ui, source_row, col, &response, false);
        clicks
    }

    /// What tests and scripts know a cell by.
    pub(super) fn handle(&self, at: &Spot) -> String {
        let column = self.columns.get(at.place.col).map_or("", |column| column.key.as_str());
        format!("grid:{}:{}:{column}", self.id, at.key)
    }

    /// What a screen reader calls a cell: its column and its row.
    pub(super) fn name(&self, at: &Spot) -> String {
        let column = self.columns.get(at.place.col).map_or("", |column| match column.label.as_str() {
            "" => column.key.as_str(),
            label => torno_ui_text::tr_label(label),
        });
        format!("{column}, {}", at.key)
    }

    /// Draws a cell that is more than its text: a list, a tick or what the source has for it.
    fn control(&mut self, ui: &mut Ui, at: &Spot, source_row: usize, kind: &CellKind, text: &str) -> Option<Response> {
        match kind {
            CellKind::Choice(options) => {
                let names: Vec<&str> = options.iter().map(String::as_str).collect();
                let now = options.iter().position(|option| option == text).unwrap_or(0);
                let mut picked = now;
                let list = dropdown(ui, &format!("{}:choice", self.handle(at)), &mut picked, &names);
                if let Some(option) = options.get(picked).filter(|_| picked != now) {
                    self.write_one(at, source_row, option);
                }
                Some(list)
            }
            CellKind::Check => {
                let mut value = ticked(text);
                let tick = checkbox(ui, "", &mut value);
                if tick.changed() {
                    self.write_one(at, source_row, if value { "true" } else { "false" });
                }
                Some(tick)
            }
            _ => self.source.draw(ui, source_row, at.place.col),
        }
    }

    fn clicks(&self, ui: &Ui, place: Place, response: &Response, kind: &CellKind, text: &str) -> Vec<Click> {
        // A click can begin and end in one frame, with its Shift: the press says what was held.
        let press = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::PointerButton { pressed: true, modifiers, .. } => Some(modifiers.shift),
                _ => None,
            })
        });
        let on_this = response.is_pointer_button_down_on() || response.clicked() || response.drag_started();
        let pressed = on_this && ui.input(|i| i.pointer.primary_pressed());
        let press_here = pressed.then(|| Click { place, extends: press.unwrap_or(false), edits: None });
        let shift = press.unwrap_or_else(|| ui.input(|i| i.modifiers.shift));
        let at_once = self.columns.get(place.col).is_some_and(|column| column.edit_on_click);
        let caret = if shift || !kind.is_typed() {
            None
        } else if response.double_clicked() {
            Some(Caret::All)
        } else if response.clicked() && at_once {
            let pointer = response.interact_pointer_pos();
            Some(pointer.map_or(Caret::End, |pointer| Caret::At(character_at(ui, text, response.rect, pointer))))
        } else {
            None
        };
        let edit = caret.map(|caret| Click { place, extends: false, edits: Some(caret) });
        press_here.into_iter().chain(edit).collect()
    }
}

/// Draws the text of a cell: numbers at the right, and with the ground of a field under the pointer
/// where it can be edited.
fn words(ui: &Ui, rect: Rect, text: &str, kind: &CellKind, wrong: bool, hovered: bool) {
    let t = Tokens::get();
    if hovered && kind.is_typed() {
        let field = Rect::from_center_size(rect.center(), vec2(rect.width(), t.control_height.min(rect.height())));
        ui.painter().rect_filled(field, t.control_radius, t.input_fill());
    }
    let ink = match kind {
        _ if wrong => t.form_error,
        kind if kind.is_written() => t.form_ink,
        _ => t.form_dim,
    };
    let font = FontId::monospace(t.font_label);
    let mut room = rect.shrink2(vec2(t.form_inset, 0.0));
    if matches!(kind, CellKind::Number { .. }) {
        let width = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), ink).size().x;
        room.min.x = room.min.x.max(room.max.x - width);
    }
    paint_text(ui, room, text, font, ink, false);
}

/// The character of `text`, in the cell `rect`, that `pointer` is before.
fn character_at(ui: &Ui, text: &str, rect: Rect, pointer: Pos2) -> usize {
    let t = Tokens::get();
    let line = ui.painter().layout_no_wrap(text.to_owned(), FontId::monospace(t.font_label), t.form_ink);
    let x = pointer.x - rect.left() - t.form_inset;
    line.cursor_from_pos(vec2(x, line.size().y / 2.0)).index.0
}
