// SPDX-License-Identifier: MIT OR Apache-2.0
//! The pieces of the 3D controls' page in Preferences: the stage the bar is arranged on, the
//! picker of its place, and the tiles of the slots it can take.
use super::navigation::*;
use crate::ink::Ink;
use egui::{FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use nodalia_theme::engineering::layout::{ISLAND_RADIUS, ROW_RADIUS};
use torno_ui_kit::{BackingTooltipExt as _, Container, Surface, icons};

/// The stage, and how far inside it the bar sits.
pub const NAV_STAGE_HEIGHT: f32 = 96.0;
pub const NAV_STAGE_INSET: f32 = 12.0;
const STAGE_GRID: f32 = 16.0;
/// The bars of the anchor picker, inside its miniature view.
pub const NAV_ANCHOR_INSET: f32 = 9.0;
/// A tile: icon, name and add button.
pub const NAV_TILE_HEIGHT: f32 = 32.0;
pub const NAV_TILE_ADD: f32 = 22.0;
const TILE_ICON: f32 = 16.0;
const TILE_PAD: f32 = 10.0;
const TILE_GAP: f32 = 8.0;
const TILE_END: f32 = 5.0;
const PLUS: f32 = 14.0;
/// Where a dragged slot would land, and how faint it and its tile are meanwhile.
pub const NAV_MARKER_HEIGHT: f32 = 24.0;
pub const NAV_GHOST_OPACITY: f32 = 0.7;
pub const NAV_TILE_DRAG_OPACITY: f32 = 0.55;

/// A strip of the 3D view, with its background and ground grid, `width` wide.
pub fn navigation_stage(ui: &mut Ui, width: f32) -> Rect {
    let t = Ink::get();
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(0.0), NAV_STAGE_HEIGHT), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, ISLAND_RADIUS, t.viewport);
    // Lines out from the middle, every fourth one strong; none so near a side that it would cross
    // the round corners.
    let line = |step: i32| {
        let strong = step % 4 == 0;
        Stroke::new(if strong { 1.0 } else { 0.7 }, if strong { t.grid_major } else { t.grid })
    };
    let steps = |half: f32| {
        let most = ((half - ISLAND_RADIUS) / STAGE_GRID).max(0.0) as i32;
        -most..=most
    };
    let middle = rect.center();
    for step in steps(rect.width() / 2.0) {
        painter.vline(middle.x + step as f32 * STAGE_GRID, rect.y_range(), line(step));
    }
    for step in steps(rect.height() / 2.0) {
        painter.hline(rect.x_range(), middle.y + step as f32 * STAGE_GRID, line(step));
    }
    painter.rect_stroke(rect, ISLAND_RADIUS, Stroke::new(NAV_BORDER, t.border), StrokeKind::Inside);
    rect
}

/// The anchor field's miniature, measured from the shared spacing tokens.
pub fn navigation_anchor_size() -> egui::Vec2 {
    let t = Ink::get();
    vec2(t.space_24 * 5.0 + t.space_4, t.space_24 * 3.0)
}

/// Where the bar can go on the anchor picker, in the order it numbers them: along the top, along
/// the bottom (left, centre, right), and down the left and right sides.
pub const NAV_ANCHORS: usize = 8;

/// The miniature of the bar at anchor `index` of the picker's `view`, and the part of the view that
/// chooses it: the sides take the middle band, so every anchor has room to click.
fn anchor_places(view: Rect, index: usize) -> (Rect, Rect) {
    const LONG: f32 = 28.0;
    const THIN: f32 = 8.0;
    let inside = view.shrink(NAV_ANCHOR_INSET);
    let band = view.height() / 3.0;
    if index >= 6 {
        let left = index == 6;
        let x = if left { inside.left() + THIN / 2.0 } else { inside.right() - THIN / 2.0 };
        let half = if left { view.left()..=view.center().x } else { view.center().x..=view.right() };
        let middle = view.top() + band..=view.bottom() - band;
        return (Rect::from_center_size(pos2(x, view.center().y), vec2(THIN, LONG)), Rect::from_x_y_ranges(half, middle));
    }
    let (top, column) = (index < 3, index % 3);
    let x = match column {
        0 => inside.left() + LONG / 2.0,
        1 => inside.center().x,
        _ => inside.right() - LONG / 2.0,
    };
    let y = if top { inside.top() + THIN / 2.0 } else { inside.bottom() - THIN / 2.0 };
    let third = view.width() / 3.0;
    let from = view.left() + third * column as f32;
    let rows = if top { view.top()..=view.top() + band } else { view.bottom() - band..=view.bottom() };
    (Rect::from_center_size(pos2(x, y), vec2(LONG, THIN)), Rect::from_x_y_ranges(from..=from + third, rows))
}

/// The places the bar can take, on a miniature of the view. Returns the one clicked.
pub fn navigation_anchor_picker(ui: &mut Ui, id: &str, selected: usize, labels: &[&str; NAV_ANCHORS]) -> Option<usize> {
    let t = Ink::get();
    let (view, _) = ui.allocate_exact_size(navigation_anchor_size(), Sense::hover());
    ui.painter().rect(view, t.radius_lg, t.viewport, egui::Stroke::new(NAV_BORDER, t.border), egui::StrokeKind::Inside);
    let mut clicked = None;
    for (index, label) in labels.iter().enumerate() {
        let (bar, target) = anchor_places(view, index);
        let response = ui.interact(target, ui.scope_id().with((id, "anchor", index)), Sense::click());
        let on = index == selected;
        // Only the chosen place is filled with the accent; the others are quiet until pointed at.
        let ink = if on {
            t.form_primary
        } else if response.hovered() {
            t.form_dim
        } else {
            t.control_border
        };
        ui.painter().rect_filled(bar, 4, ink);
        if response.has_focus() {
            let ring = egui::Stroke::new(NAV_FOCUS_WIDTH, t.form_primary);
            ui.painter().rect_stroke(bar.expand(NAV_FOCUS_WIDTH + 1.0), 6, ring, egui::StrokeKind::Outside);
        }
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), on, *label));
        torno_ui_registry::publish_target(&format!("prefs:navbar:anchor:{index}"), target);
        if response.backing_on_hover_text(*label).clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

/// The picker with its name over it.
pub fn settings_anchor_field(ui: &mut Ui, label: &str, selected: usize, names: &[&str; NAV_ANCHORS]) -> Option<usize> {
    let t = Ink::get();
    torno_ui_kit::settings_form(ui, 0.0, |ui| {
        torno_ui_kit::layout::sized_row(ui, label, navigation_anchor_size().y + t.space_16 + t.space_4, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space_4;
                torno_ui_kit::settings_inline_note(ui, label);
                navigation_anchor_picker(ui, "anchor", selected, names)
            })
            .inner
        })
    })
}

/// What a tile shows before its name.
enum Mark<'a> {
    Icon(&'a str),
    /// The bar's own divider between two buttons.
    Divider,
}

/// The tile of a slot: drag it to the bar, or press its plus. Returns the tile and the plus.
pub fn navigation_tile(ui: &mut Ui, id: &str, label: &str, icon: &str, dragging: bool) -> (Response, Response) {
    tile(ui, id, label, Mark::Icon(icon), dragging)
}

/// The tile that separators come from. It is a layout piece and not a control: it has no fill of
/// its own until pointed at.
pub fn navigation_separator_source(ui: &mut Ui, id: &str, label: &str, dragging: bool) -> (Response, Response) {
    tile(ui, id, label, Mark::Divider, dragging)
}

fn tile(ui: &mut Ui, id: &str, label: &str, mark: Mark<'_>, dragging: bool) -> (Response, Response) {
    let t = Ink::get();
    let ink = if matches!(mark, Mark::Divider) { t.form_dim } else { t.form_ink };
    let name = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(NAV_TEXT), ink);
    let wanted = TILE_PAD + TILE_ICON + TILE_GAP + name.size().x + TILE_GAP + NAV_TILE_ADD + TILE_END;
    let (rect, _) = ui.allocate_exact_size(vec2(wanted.min(ui.max_rect().width().max(0.0)), NAV_TILE_HEIGHT), Sense::hover());
    let middle = rect.center().y;
    let add_rect = Rect::from_center_size(pos2(rect.right() - TILE_END - NAV_TILE_ADD / 2.0, middle), Vec2::splat(NAV_TILE_ADD));
    let response = ui.interact(rect, ui.scope_id().with((id, "tile")), Sense::click_and_drag());
    // After the tile, so that the plus takes its own clicks.
    let add = ui.interact(add_rect, ui.scope_id().with((id, "add")), Sense::click());

    let mut painter = ui.painter().clone();
    if dragging {
        painter.multiply_opacity(NAV_TILE_DRAG_OPACITY);
    }
    let fill = match mark {
        _ if response.hovered() || add.hovered() => Some(t.nav_hover),
        Mark::Icon(_) => Some(t.timeline_item),
        Mark::Divider => None,
    };
    if let Some(fill) = fill {
        painter.rect_filled(rect, ROW_RADIUS, fill);
    }
    let place = Rect::from_center_size(pos2(rect.left() + TILE_PAD + TILE_ICON / 2.0, middle), Vec2::splat(TILE_ICON));
    match mark {
        Mark::Icon(icon) => icons::paint_ink(&painter, place, icon, t.form_dim),
        Mark::Divider => {
            painter.vline(place.center().x, place.shrink(1.0).y_range(), Stroke::new(1.5, t.form_dim));
            for side in [-5.5, 5.5] {
                painter.circle_filled(place.center() + vec2(side, 0.0), 1.75, t.form_dim);
            }
        }
    }
    let left = place.right() + TILE_GAP;
    let room = Rect::from_x_y_ranges(left..=(add_rect.left() - TILE_GAP / 2.0).max(left), rect.y_range());
    painter.with_clip_rect(room.intersect(ui.clip_rect())).galley(pos2(left, middle - name.size().y / 2.0), name, ink);
    if add.hovered() {
        painter.circle_filled(add_rect.center(), NAV_TILE_ADD / 2.0, t.nav_press);
    }
    icons::paint_ink(&painter, Rect::from_center_size(add_rect.center(), Vec2::splat(PLUS)), "plus", t.form_primary);

    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let adds = || torno_ui_text::format("navbar.custom.add_slot", &[("slot", label)]);
    add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), adds()));
    (response, add)
}

/// The slot being dragged, faint, beside the pointer `at`.
pub fn navigation_drag_ghost(ui: &Ui, at: egui::Pos2, button: NavigationButton<'_>, size: NavigationSize) {
    let metrics = NavigationMetrics::for_size(size);
    let wide = if button.menu { metrics.menu_width() } else { metrics.button };
    let area = Container::new(ui.ctx(), Surface::Navigation).area(ui.scope_id().with("navigation_drag_ghost"));
    // Off the pointer, so that it doesn't hide where the slot would land.
    let area = area.order(egui::Order::Tooltip).interactable(false).fixed_pos(at + Vec2::splat(TILE_ICON));
    area.show(ui.ctx(), |ui| {
        ui.set_opacity(NAV_GHOST_OPACITY);
        let (rect, _) = ui.allocate_exact_size(vec2(wide, metrics.button), Sense::hover());
        ui.painter().rect_filled(rect, metrics.button_radius(), Ink::get().nav_hover);
        super::navigation_button_editable(ui, rect, button, true);
    });
}
