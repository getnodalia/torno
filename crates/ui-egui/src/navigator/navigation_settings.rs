// SPDX-License-Identifier: MIT OR Apache-2.0
//! Preferences customisation widgets for the navigation bar: preview stage, 8-position anchor
//! picker, draggable slot/separator tiles, and floating drag ghost.

use egui::{Align, FontId, Layout, Order, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use nodalia_theme::engineering::layout;
use torno_ui_kit::{BackingTooltipExt as _, Container, Surface};

use super::{NAV_BORDER, NAV_FOCUS_WIDTH, NAV_TEXT, NavigationButton, NavigationMetrics, NavigationSize, navigation_button_editable};
use crate::ink::Ink;

pub const NAV_STAGE_HEIGHT: f32 = 96.0;
pub const NAV_STAGE_INSET: f32 = 12.0;
pub const NAV_ANCHOR_INSET: f32 = 9.0;
pub const NAV_TILE_HEIGHT: f32 = 32.0;
pub const NAV_TILE_ADD: f32 = 22.0;
pub const NAV_MARKER_HEIGHT: f32 = 24.0;
pub const NAV_GHOST_OPACITY: f32 = 0.7;
pub const NAV_TILE_DRAG_OPACITY: f32 = 0.55;
pub const NAV_ANCHORS: usize = 8;

const STAGE_GRID: f32 = 16.0;
const TILE_ICON: f32 = 16.0;
const TILE_PAD: f32 = 10.0;
const TILE_GAP: f32 = 8.0;
const TILE_END: f32 = 5.0;
const PLUS_SIDE: f32 = 14.0;
const ANCHOR_LONG: f32 = 28.0;
const ANCHOR_THIN: f32 = 8.0;

/// Allocates and paints the gridded viewport preview stage for navigation bar customisation.
pub fn navigation_stage(ui: &mut Ui, width: f32) -> Rect {
    let ink = Ink::get();
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(0.0), NAV_STAGE_HEIGHT), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, layout::ISLAND_RADIUS, ink.viewport);

    let center = rect.center();
    let max_x = ((rect.width() / 2.0 - layout::ISLAND_RADIUS) / STAGE_GRID).max(0.0) as i32;
    for step in -max_x..=max_x {
        let x = center.x + step as f32 * STAGE_GRID;
        let stroke = if step % 4 == 0 { Stroke::new(1.0, ink.grid_major) } else { Stroke::new(0.7, ink.grid) };
        painter.vline(x, rect.y_range(), stroke);
    }

    let max_y = ((rect.height() / 2.0 - layout::ISLAND_RADIUS) / STAGE_GRID).max(0.0) as i32;
    for step in -max_y..=max_y {
        let y = center.y + step as f32 * STAGE_GRID;
        let stroke = if step % 4 == 0 { Stroke::new(1.0, ink.grid_major) } else { Stroke::new(0.7, ink.grid) };
        painter.hline(rect.x_range(), y, stroke);
    }

    painter.rect_stroke(rect, layout::ISLAND_RADIUS, Stroke::new(NAV_BORDER, ink.border), StrokeKind::Inside);
    rect
}

/// Returns the fixed logical size of [`navigation_anchor_picker`].
pub fn navigation_anchor_size() -> Vec2 {
    let ink = Ink::get();
    vec2(ink.space_24 * 5.0 + ink.space_4, ink.space_24 * 3.0)
}

fn anchor_rects(view: Rect, index: usize) -> (Rect, Rect) {
    let inside = view.shrink(NAV_ANCHOR_INSET);
    let band = view.height() / 3.0;
    let third = view.width() / 3.0;

    match index {
        6 => {
            let bar = Rect::from_center_size(pos2(inside.left() + ANCHOR_THIN / 2.0, view.center().y), vec2(ANCHOR_THIN, ANCHOR_LONG));
            let target = Rect::from_min_max(pos2(view.left(), view.top() + band), pos2(view.center().x, view.bottom() - band));
            (bar, target)
        }
        7 => {
            let bar = Rect::from_center_size(pos2(inside.right() - ANCHOR_THIN / 2.0, view.center().y), vec2(ANCHOR_THIN, ANCHOR_LONG));
            let target = Rect::from_min_max(pos2(view.center().x, view.top() + band), pos2(view.right(), view.bottom() - band));
            (bar, target)
        }
        _ => {
            let col = index % 3;
            let top = index < 3;
            let bx = match col {
                0 => inside.left() + ANCHOR_LONG / 2.0,
                1 => inside.center().x,
                _ => inside.right() - ANCHOR_LONG / 2.0,
            };
            let by = if top { inside.top() + ANCHOR_THIN / 2.0 } else { inside.bottom() - ANCHOR_THIN / 2.0 };
            let bar = Rect::from_center_size(pos2(bx, by), vec2(ANCHOR_LONG, ANCHOR_THIN));
            let tx0 = view.left() + col as f32 * third;
            let (ty0, ty1) = if top { (view.top(), view.top() + band) } else { (view.bottom() - band, view.bottom()) };
            let target = Rect::from_min_max(pos2(tx0, ty0), pos2(tx0 + third, ty1));
            (bar, target)
        }
    }
}

/// Interactive 8-position viewport anchor picker returning the clicked anchor index (`0..8`).
pub fn navigation_anchor_picker(ui: &mut Ui, id: &str, selected: usize, labels: &[&str; NAV_ANCHORS]) -> Option<usize> {
    let ink = Ink::get();
    let (view, _) = ui.allocate_exact_size(navigation_anchor_size(), Sense::hover());
    ui.painter().rect(view, ink.radius_lg, ink.viewport, Stroke::new(NAV_BORDER, ink.border), StrokeKind::Inside);

    let mut chosen = None;
    for (index, label) in labels.iter().enumerate() {
        let (bar, target) = anchor_rects(view, index);
        let response = ui.interact(target, ui.scope_id().with((id, "anchor", index)), Sense::click());
        let on = index == selected;
        let fill = if on {
            ink.form_primary
        } else if response.hovered() {
            ink.form_dim
        } else {
            ink.control_border
        };
        ui.painter().rect_filled(bar, 4, fill);
        if response.has_focus() {
            ui.painter().rect_stroke(bar.expand(NAV_FOCUS_WIDTH + 1.0), 6, Stroke::new(NAV_FOCUS_WIDTH, ink.form_primary), StrokeKind::Outside);
        }
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, *label));
        torno_ui_registry::publish_target(&format!("prefs:navbar:anchor:{index}"), target);
        if response.clicked() {
            chosen = Some(index);
        }
        response.backing_on_hover_text(*label);
    }

    chosen
}

/// Settings form row wrapping [`navigation_anchor_picker`] with its inline caption.
pub fn settings_anchor_field(ui: &mut Ui, label: &str, selected: usize, names: &[&str; NAV_ANCHORS]) -> Option<usize> {
    let ink = Ink::get();
    let height = navigation_anchor_size().y + ink.space_16 + ink.space_4;
    torno_ui_kit::settings_form(ui, 0.0, |ui| {
        torno_ui_kit::sized_row(ui, label, height, |ui| {
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = ink.space_4;
                torno_ui_kit::settings_inline_note(ui, label);
                navigation_anchor_picker(ui, "anchor", selected, names)
            })
            .inner
        })
    })
}

fn palette_tile(ui: &mut Ui, id: &str, label: &str, icon: Option<&str>, dragging: bool) -> (Response, Response) {
    let ink = Ink::get();
    let is_icon = icon.is_some();
    let text_color = if is_icon { ink.form_ink } else { ink.form_dim };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(NAV_TEXT), text_color);

    let desired_w = (TILE_PAD + TILE_ICON + TILE_GAP + galley.size().x + TILE_GAP + NAV_TILE_ADD + TILE_END).min(ui.max_rect().width().max(0.0));
    let (rect, _) = ui.allocate_exact_size(vec2(desired_w, NAV_TILE_HEIGHT), Sense::hover());

    let middle = rect.center().y;
    let add_rect = Rect::from_center_size(pos2(rect.right() - TILE_END - NAV_TILE_ADD / 2.0, middle), Vec2::splat(NAV_TILE_ADD));

    let response = ui.interact(rect, ui.scope_id().with((id, "tile")), Sense::click_and_drag());
    let add = ui.interact(add_rect, ui.scope_id().with((id, "add")), Sense::click());

    let mut painter = ui.painter().clone();
    if dragging {
        painter.multiply_opacity(NAV_TILE_DRAG_OPACITY);
    }

    let bg = if response.hovered() || add.hovered() {
        Some(ink.nav_hover)
    } else if is_icon {
        Some(ink.timeline_item)
    } else {
        None
    };
    if let Some(fill) = bg {
        painter.rect_filled(rect, layout::ROW_RADIUS, fill);
    }

    let mark_rect = Rect::from_center_size(pos2(rect.left() + TILE_PAD + TILE_ICON / 2.0, middle), Vec2::splat(TILE_ICON));
    if let Some(icon_name) = icon {
        torno_ui_kit::icons::paint_ink(&painter, mark_rect, icon_name, ink.form_dim);
    } else {
        painter.vline(mark_rect.center().x, mark_rect.shrink(1.0).y_range(), Stroke::new(1.5, ink.form_dim));
        painter.circle_filled(mark_rect.center() - vec2(5.5, 0.0), 1.75, ink.form_dim);
        painter.circle_filled(mark_rect.center() + vec2(5.5, 0.0), 1.75, ink.form_dim);
    }

    let text_left = mark_rect.right() + TILE_GAP;
    let text_right = (add_rect.left() - 4.0).max(text_left);
    let text_clip = Rect::from_x_y_ranges(text_left..=text_right, rect.y_range()).intersect(ui.clip_rect());
    painter.with_clip_rect(text_clip).galley(pos2(text_left, middle - galley.size().y / 2.0), galley, text_color);

    if add.hovered() {
        painter.circle_filled(add_rect.center(), NAV_TILE_ADD / 2.0, ink.nav_press);
    }
    let plus_rect = Rect::from_center_size(add_rect.center(), Vec2::splat(PLUS_SIDE));
    torno_ui_kit::icons::paint_ink(&painter, plus_rect, "plus", ink.form_primary);

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let add_label = torno_ui_text::format("navbar.custom.add_slot", &[("slot", label)]);
    add.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &add_label));

    (response, add)
}

/// Draggable palette tile for adding a regular navigation slot to the bar.
pub fn navigation_tile(ui: &mut Ui, id: &str, label: &str, icon: &str, dragging: bool) -> (Response, Response) {
    palette_tile(ui, id, label, Some(icon), dragging)
}

/// Draggable palette tile for adding a visual separator to the bar.
pub fn navigation_separator_source(ui: &mut Ui, id: &str, label: &str, dragging: bool) -> (Response, Response) {
    palette_tile(ui, id, label, None, dragging)
}

/// Floating non-interactive drag preview rendered while dragging a navigation bar slot.
pub fn navigation_drag_ghost(ui: &Ui, at: Pos2, button: NavigationButton<'_>, size: NavigationSize) {
    let metrics = NavigationMetrics::for_size(size);
    let width = if button.menu { metrics.menu_width() } else { metrics.button };
    Container::new(ui.ctx(), Surface::Navigation)
        .area(ui.scope_id().with("navigation_drag_ghost"))
        .order(Order::Tooltip)
        .interactable(false)
        .fixed_pos(at + Vec2::splat(16.0))
        .show(ui.ctx(), |ui| {
            ui.set_opacity(NAV_GHOST_OPACITY);
            let (rect, _) = ui.allocate_exact_size(vec2(width, metrics.button), Sense::hover());
            ui.painter().rect_filled(rect, metrics.button_radius(), Ink::get().nav_hover);
            navigation_button_editable(ui, rect, button, true);
        });
}
