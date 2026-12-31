// SPDX-License-Identifier: MIT OR Apache-2.0
//! Theme carousel strip (with horizontal wheel snap and paging arrows), grid view, and empty state.

use egui::scroll_area::{ScrollBarVisibility, ScrollSource};
use egui::{Align, CursorIcon, Layout, Rect, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

use super::{ThemeGlyph, WINDOW, well};
use crate::cards;
use crate::{BackingTooltipExt as _, Text, dimension, text, wheel};

const COLUMNS: usize = 5;
const ROWS: f32 = 2.5;
const SETTLE_SECONDS: f64 = 0.15;

/// Accessible labels for carousel paging arrows.
pub struct PageLabels<'a> {
    pub previous: &'a str,
    pub next: &'a str,
}

/// Renders the empty-filter notice and clear-filter link inside a Navigation well.
pub fn theme_empty(ui: &mut Ui, message: &str, clear: &str, reset: impl FnOnce()) {
    let t = Tokens::get();
    well(ui, |ui, _| {
        ui.set_min_height(4.0 * t.space_24);
        ui.vertical_centered(|ui| {
            ui.add_space(t.space_24);
            text(ui, message, Text::Inline);
            if ui.link(clear).clicked() {
                reset();
            }
        });
        publish_rect("prefs:theme_empty", ui.min_rect());
    });
}

/// Renders themes either in a 5-column vertical grid or a horizontal snapping carousel strip.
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
            show_grid(ui, id, width, count, reveal, &mut item);
        } else {
            show_strip(ui, id, width, count, reveal, arrows, &mut item);
        }
    });
}

fn show_grid(ui: &mut Ui, id: &str, width: f32, count: usize, reveal: Option<usize>, item: &mut impl FnMut(&mut Ui, usize, f32)) {
    let t = Tokens::get();
    let pad = t.space_10;
    let gap = t.space_8;
    let each = |room: f32| ((dimension(room - 2.0 * pad) - gap * (COLUMNS - 1) as f32) / COLUMNS as f32).max(1.0);
    let max_h = pad + ROWS * (cards::card_height(each(width), WINDOW, true) + gap);

    ScrollArea::vertical().id_salt((id, "grid")).auto_shrink([false, false]).max_width(width).max_height(max_h).show(ui, |ui| {
        let card_w = each(ui.available_width());
        let card_h = cards::card_height(card_w, WINDOW, true);
        let rows = count.div_ceil(COLUMNS) as f32;
        let total_h = 2.0 * pad + rows * card_h + (rows - 1.0).max(0.0) * gap;
        let (page, _) = ui.allocate_exact_size(vec2(ui.available_width(), total_h), Sense::hover());

        for index in 0..count {
            let col = index % COLUMNS;
            let row = index / COLUMNS;
            let place =
                Rect::from_min_size(page.min + vec2(pad + col as f32 * (card_w + gap), pad + row as f32 * (card_h + gap)), vec2(card_w, card_h));
            let mut child = ui.new_child(UiBuilder::new().id_salt((id, index)).max_rect(place).layout(Layout::top_down(Align::Min)));
            item(&mut child, index, place.width());
            if reveal == Some(index) {
                ui.scroll_to_rect(place, None);
            }
        }
    });
}

fn show_strip(
    ui: &mut Ui,
    id: &str,
    width: f32,
    count: usize,
    reveal: Option<usize>,
    arrows: &PageLabels<'_>,
    item: &mut impl FnMut(&mut Ui, usize, f32),
) {
    let t = Tokens::get();
    let strip_id = ui.make_persistent_id((id, "strip"));
    let card_width = 5.0 * t.space_24;
    let card_h = cards::card_height(card_width, WINDOW, true);
    let pad = t.space_10;
    let step = card_width + t.space_8;
    let left_of = |i: usize| i as f32 * step;
    let length = 2.0 * pad + left_of(count.saturating_sub(1)) + card_width;
    let end = (length - width).max(0.0);

    let mut offset = ui.data(|d| d.get_temp::<f32>(strip_id)).unwrap_or_default();
    if let Some(index) = reveal {
        let l = left_of(index);
        offset = offset.max(l + card_width + 2.0 * pad - width).min(l);
    }
    offset = offset.clamp(0.0, end);

    let left_at_id = strip_id.with("left_at");
    let last_drawn = ui.data(|d| d.get_temp::<f32>(left_at_id));

    let mut scroll = ScrollArea::horizontal()
        .id_salt(strip_id)
        .auto_shrink([false, true])
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .scroll_source(ScrollSource { mouse_wheel: false, ..Default::default() })
        .max_width(width)
        .max_height(card_h + 2.0 * pad);
    if last_drawn.is_none_or(|last| (last - offset).abs() > 0.1) {
        scroll = scroll.horizontal_scroll_offset(offset);
    }

    let shown = scroll.show(ui, |ui| {
        let (row, _) = ui.allocate_exact_size(vec2(length, card_h + 2.0 * pad), Sense::hover());
        for index in 0..count {
            let place = Rect::from_min_size(row.min + vec2(pad + left_of(index), pad), vec2(card_width, card_h));
            let mut child = ui.new_child(UiBuilder::new().id_salt(index).max_rect(place).layout(Layout::top_down(Align::Min)));
            item(&mut child, index, card_width);
        }
    });

    let drawn = shown.state.clamped_offset().x;
    ui.data_mut(|d| d.insert_temp(left_at_id, drawn));
    let view = shown.inner_rect;

    let turn = if ui.rect_contains_pointer(view) { wheel::take_horizontal_wheel(ui, drawn, end) } else { 0.0 };
    let moved_id = strip_id.with("moved");
    let now = ui.input(|i| i.time);
    let mut next_offset = if turn != 0.0 || ui.input(|i| i.pointer.any_down()) {
        ui.data_mut(|d| d.insert_temp(moved_id, now));
        (drawn - turn).clamp(0.0, end)
    } else if let Some(last) = ui.data(|d| d.get_temp::<f64>(moved_id)) {
        if now - last <= SETTLE_SECONDS {
            ui.ctx().request_repaint();
            drawn
        } else {
            ui.data_mut(|d| d.remove::<f64>(moved_id));
            ((drawn / step).round() * step).clamp(0.0, end)
        }
    } else {
        drawn
    };

    let page = (view.width() / step).floor().max(1.0) * step;
    if next_offset > 0.5 && arrow_button(ui, strip_id, view, true, arrows.previous, "prefs:theme_previous", ThemeGlyph::Previous) {
        next_offset = (next_offset - page).clamp(0.0, end);
    }
    if next_offset < end - 0.5 && arrow_button(ui, strip_id, view, false, arrows.next, "prefs:theme_next", ThemeGlyph::Next) {
        next_offset = (next_offset + page).clamp(0.0, end);
    }

    if (next_offset - drawn).abs() > 0.1 {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(strip_id, next_offset));
    publish_rect("prefs:theme_viewport", view);
}

fn arrow_button(ui: &mut Ui, strip_id: egui::Id, view: Rect, is_prev: bool, name: &str, handle: &str, glyph: ThemeGlyph) -> bool {
    let t = Tokens::get();
    let radius = t.space_14;
    let center_x = if is_prev { view.left() + t.space_6 + radius } else { view.right() - (t.space_6 + radius) };
    let center = pos2(center_x, view.center().y);
    let rect = Rect::from_center_size(center, Vec2::splat(2.0 * radius));
    let response = ui.interact(rect, strip_id.with(handle), Sense::click());

    ui.painter().add(t.shell_shadow().as_shape(rect, radius));
    let fill = if response.hovered() { t.hover } else { t.panel_header };
    ui.painter().circle_filled(center, radius, fill);
    if response.has_focus() {
        ui.painter().circle_stroke(center, radius - 0.5, Stroke::new(1.0, t.form_primary));
    }
    glyph.paint(ui.painter(), Rect::from_center_size(center, Vec2::splat(t.space_14)), t.form_ink);

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    publish_target(handle, rect);
    let response = response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(name);
    response.clicked()
}
