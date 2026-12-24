//! The cards of the themes, in a strip that turns by pages or in a grid that scrolls.
use super::{ThemeGlyph, WINDOW, square, well};
use crate::BackingTooltipExt as _;
use egui::scroll_area::{ScrollBarVisibility, ScrollSource};
use egui::{Align, CursorIcon, Id, Layout, Rect, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

/// How many cards a row of the grid has.
const COLUMNS: usize = 5;
/// How many rows of the grid show at once. The half says that there are more.
const ROWS: f32 = 2.5;
/// How long after the last turn of the wheel the strip settles on a card, in seconds.
const SETTLE: f64 = 0.15;

/// The names of the arrows of the strip.
pub struct PageLabels<'a> {
    pub previous: &'a str,
    pub next: &'a str,
}

/// Draws `count` cards with `item`, which is given the index and the width. `reveal` is brought
/// into view.
pub fn theme_browser(
    ui: &mut Ui,
    id: &str,
    count: usize,
    grid: bool,
    reveal: Option<usize>,
    arrows: &PageLabels<'_>,
    mut item: impl FnMut(&mut Ui, usize, f32),
) {
    well(ui, |ui, width| {
        if grid {
            show_grid(ui, id, count, reveal, width, &mut item);
        } else {
            let strip = Strip::new(ui.make_persistent_id((id, "strip")), count, width);
            strip.show(ui, reveal, arrows, &mut item);
        }
    });
}

fn card_height(width: f32) -> f32 {
    crate::cards::card_height(width, WINDOW, true)
}

fn show_grid(ui: &mut Ui, id: &str, count: usize, reveal: Option<usize>, width: f32, item: &mut dyn FnMut(&mut Ui, usize, f32)) {
    let t = Tokens::get();
    let (pad, gap) = (t.space_10, t.space_8);
    let each = |room: f32| crate::card_width(room - 2.0 * pad, COLUMNS, gap).max(1.0);
    let area = ScrollArea::vertical().id_salt((id, "grid")).auto_shrink([false, false]);
    let area = area.max_width(width).max_height(pad + ROWS * (card_height(each(width)) + gap));
    area.show(ui, |ui| {
        // The scroll bar took some of the width.
        let card = vec2(each(ui.available_width()), card_height(each(ui.available_width())));
        let rows = count.div_ceil(COLUMNS) as f32;
        let size = vec2(ui.available_width(), 2.0 * pad + rows * card.y + (rows - 1.0).max(0.0) * gap);
        let (page, _) = ui.allocate_exact_size(size, Sense::hover());
        for index in 0..count {
            let cell = vec2((index % COLUMNS) as f32, (index / COLUMNS) as f32);
            let place = Rect::from_min_size(page.min + Vec2::splat(pad) + cell * (card + Vec2::splat(gap)), card);
            show_card(ui, (id, index), place, index, item);
            if reveal == Some(index) {
                ui.scroll_to_rect(place, None);
            }
        }
    });
}

fn show_card(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, place: Rect, index: usize, item: &mut dyn FnMut(&mut Ui, usize, f32)) {
    let builder = UiBuilder::new().id_salt(salt).max_rect(place).layout(Layout::top_down(Align::Min));
    item(&mut ui.new_child(builder), index, place.width());
}

/// A row of cards wider than the view.
struct Strip {
    id: Id,
    count: usize,
    width: f32,
    card: Vec2,
    pad: f32,
    /// From the left of a card to the left of the next.
    step: f32,
    /// How far it can scroll.
    end: f32,
}

impl Strip {
    fn new(id: Id, count: usize, width: f32) -> Self {
        let t = Tokens::get();
        let card_width = 5.0 * t.space_24;
        let (pad, step) = (t.space_10, card_width + t.space_8);
        let strip = Self { id, count, width, card: vec2(card_width, card_height(card_width)), pad, step, end: 0.0 };
        Self { end: (strip.length() - width).max(0.0), ..strip }
    }

    fn length(&self) -> f32 {
        2.0 * self.pad + self.left(self.count.saturating_sub(1)) + self.card.x
    }

    /// Where a card starts, from the first.
    fn left(&self, index: usize) -> f32 {
        index as f32 * self.step
    }

    fn show(&self, ui: &mut Ui, reveal: Option<usize>, arrows: &PageLabels<'_>, item: &mut dyn FnMut(&mut Ui, usize, f32)) {
        let mut offset = ui.data(|data| data.get_temp::<f32>(self.id)).unwrap_or_default();
        if let Some(index) = reveal {
            // The least that shows the card whole. `min` last: in a narrow view its start counts.
            let left = self.left(index);
            offset = offset.max(left + self.card.x + 2.0 * self.pad - self.width).min(left);
        }
        offset = offset.clamp(0.0, self.end);
        let area = ScrollArea::horizontal().id_salt(self.id).auto_shrink([false, true]);
        let mut area = area.scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
        // Given only when it moves: an offset given every frame would cancel the area's own
        // scrolling, such as to the card a settings search opens.
        let left_at = self.id.with("left_at");
        if ui.data(|d| d.get_temp::<f32>(left_at)).is_none_or(|last| (last - offset).abs() > 0.1) {
            area = area.horizontal_scroll_offset(offset);
        }
        // An upright turn of the wheel is for the page; `settle` takes the others.
        let area = area.scroll_source(ScrollSource { mouse_wheel: false, ..Default::default() });
        let area = area.max_width(self.width).max_height(self.card.y + 2.0 * self.pad);
        let shown = area.show(ui, |ui| {
            let (row, _) = ui.allocate_exact_size(vec2(self.length(), self.card.y + 2.0 * self.pad), Sense::hover());
            for index in 0..self.count {
                let place = Rect::from_min_size(row.min + vec2(self.pad + self.left(index), self.pad), self.card);
                show_card(ui, index, place, index, item);
            }
        });
        let drawn = shown.state.clamped_offset().x;
        ui.data_mut(|d| d.insert_temp(left_at, drawn));
        let view = shown.inner_rect;
        offset = self.settle(ui, view, drawn);
        // A page is the cards that show whole, and never less than one (#11434).
        let page = (view.width() / self.step).floor().max(1.0) * self.step;
        for (name, handle, glyph, turn) in
            [(arrows.previous, "prefs:theme_previous", ThemeGlyph::Previous, -page), (arrows.next, "prefs:theme_next", ThemeGlyph::Next, page)]
        {
            let more = if turn < 0.0 { offset > 0.5 } else { offset < self.end - 0.5 };
            if more && self.arrow(ui, view, name, handle, glyph, turn) {
                offset = (offset + turn).clamp(0.0, self.end);
            }
        }
        if (offset - drawn).abs() > 0.1 {
            ui.request_repaint();
        }
        ui.data_mut(|data| data.insert_temp(self.id, offset));
        publish_rect("prefs:theme_viewport", view);
    }

    /// Moves with the wheel and, once it and the pointer rest, to the start of the nearest card.
    fn settle(&self, ui: &Ui, view: Rect, offset: f32) -> f32 {
        let turn = if ui.rect_contains_pointer(view) { crate::wheel::take_horizontal_wheel(ui, offset, self.end) } else { 0.0 };
        let moved = self.id.with("moved");
        let now = ui.input(|input| input.time);
        if turn != 0.0 || ui.input(|input| input.pointer.any_down()) {
            ui.data_mut(|data| data.insert_temp(moved, now));
            return (offset - turn).clamp(0.0, self.end);
        }
        let Some(last) = ui.data(|data| data.get_temp::<f64>(moved)) else {
            return offset;
        };
        if now - last <= SETTLE {
            ui.request_repaint();
            return offset;
        }
        ui.data_mut(|data| data.remove::<f64>(moved));
        ((offset / self.step).round() * self.step).clamp(0.0, self.end)
    }

    /// A round button over an end of the strip. Returns whether it was clicked.
    fn arrow(&self, ui: &mut Ui, view: Rect, name: &str, handle: &str, glyph: ThemeGlyph, turn: f32) -> bool {
        let t = Tokens::get();
        let radius = t.space_14;
        let from_edge = t.space_6 + radius;
        let x = if turn < 0.0 { view.left() + from_edge } else { view.right() - from_edge };
        let rect = square(pos2(x, view.center().y), 2.0 * radius);
        let response = ui.interact(rect, self.id.with(handle), Sense::click());
        let fill = if response.hovered() { t.hover } else { t.panel_header };
        ui.painter().add(t.shell_shadow().as_shape(rect, radius));
        ui.painter().circle_filled(rect.center(), radius, fill);
        if response.has_focus() {
            ui.painter().circle_stroke(rect.center(), radius - 0.5, Stroke::new(1.0, t.form_primary));
        }
        glyph.paint(ui.painter(), square(rect.center(), t.space_14), t.form_ink);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
        publish_target(handle, rect);
        response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(name).clicked()
    }
}
