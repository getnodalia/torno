// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mouse gesture mapping and 3D mouse axis configuration table for preferences.

use egui::{Align, DragValue, FontId, Layout, Painter, Rect, Response, Sense, Stroke, Ui, UiBuilder, UiStackInfo, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use crate::{
    BackingTooltipExt as _, ContentWidth, dimension, form, paint_text, parse_number, row, settings_bindings, settings_form,
    settings_search as search, type_face,
};

/// Column headings for the 3D mouse axis table.
pub struct AxisColumns<'a> {
    pub axis: &'a str,
    pub live_input: &'a str,
    pub speed: &'a str,
    pub source: &'a str,
}

/// Renders the mouse-preset control followed by gesture bindings beside a caller-supplied mouse figure.
pub fn settings_mouse_mapping(ui: &mut Ui, bindings: &[(Vec<String>, String)], picture: fn(&Painter, Rect), mapping: impl FnOnce(&mut Ui)) {
    let borrowed_keys: Vec<Vec<&str>> = bindings.iter().map(|(keys, _)| keys.iter().map(String::as_str).collect()).collect();
    let gestures: Vec<(&[&str], &str)> = borrowed_keys.iter().zip(bindings).map(|(keys, (_, action))| (keys.as_slice(), action.as_str())).collect();

    mapping(ui);
    if search::suppress_chrome(ui) {
        settings_bindings(ui, &gestures);
        return;
    }

    let t = Tokens::get();
    ui.add_space(t.space_8);
    let room = dimension(ui.available_width());
    let mouse = vec2((5.0 * t.space_24).min(room), 6.0 * t.space_24);
    let gap = t.space_24;
    let list = room - mouse.x - gap;

    if list < 12.0 * t.space_24 {
        let (alloc, _) = ui.allocate_exact_size(vec2(room, mouse.y), Sense::hover());
        let place = Rect::from_center_size(alloc.center(), mouse);
        picture(&ui.painter_at(place), place);
        settings_bindings(ui, &gestures);
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let (side, _) = ui.allocate_exact_size(mouse, Sense::hover());
            let rows = ui.allocate_ui_with_layout(vec2(list, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                settings_bindings(ui, &gestures);
            });
            let place = Rect::from_center_size(pos2(side.center().x, rows.response.rect.center().y), mouse);
            picture(&ui.painter_at(place), place);
        });
    }
}

struct Cells;

impl Cells {
    fn fit(t: &Tokens, width: f32) -> bool {
        width >= 5.0 * (t.form_label_width + t.space_24)
    }

    fn of(t: &Tokens, row: Rect) -> [Rect; 5] {
        let label = t.form_label_width;
        let name_w = label + t.space_6;
        let wanted_live = 2.0 * label + t.space_24;
        let invert_w = label;
        let speed_w = 2.0 * t.space_24 + t.space_16;
        let source_min = label + t.space_24 + t.space_16;
        let remaining = row.width() - 4.0 * t.space_8 - name_w - invert_w - speed_w - source_min;
        let live_w = remaining.clamp(0.0, wanted_live);
        let widths = [name_w, live_w, invert_w, speed_w, f32::INFINITY];

        let mut from = row.left();
        widths.map(|w| {
            let to = (from + w).min(row.right()).max(from);
            let cell = Rect::from_min_max(pos2(from, row.top()), pos2(to, row.bottom()));
            from = (to + t.space_8).min(row.right());
            cell
        })
    }
}

/// Renders the column header row of the 3D mouse axis table.
pub fn settings_axis_header(ui: &mut Ui, columns: &AxisColumns<'_>) {
    if search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let (row_rect, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.space_24), Sense::hover());
    let font = type_face::semibold(t.font_small);
    if Cells::fit(&t, row_rect.width()) {
        let cells = Cells::of(&t, row_rect);
        let titles = [columns.axis, columns.live_input, "", columns.speed, columns.source];
        for (cell, title) in cells.into_iter().zip(titles) {
            if !title.is_empty() {
                paint_text(ui, cell, title, font.clone(), t.form_dim, false);
            }
        }
    } else {
        let mid = row_rect.center().x;
        paint_text(ui, row_rect.with_max_x(mid), columns.axis, font.clone(), t.form_dim, false);
        paint_text(ui, row_rect.with_min_x(mid), columns.live_input, font, t.form_dim, false);
    }
}

fn axis_bar_rect(t: &Tokens, cell: Rect) -> Rect {
    Rect::from_center_size(cell.center(), vec2(cell.width(), t.space_14))
}

fn axis_cell(ui: &mut Ui, place: Rect, id: &str, label: &str, add: impl FnOnce(&mut Ui)) {
    let info = UiStackInfo::default().with_tag_value(form::LABEL, label.to_owned());
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(place).layout(Layout::left_to_right(Align::Center)).ui_stack_info(info));
    child.shrink_clip_rect(place);
    child.spacing_mut().text_edit_width = place.width();
    add(&mut child);
}

/// Renders one 3D mouse axis row (5 columns when wide, 4 stacked lines when narrow).
#[allow(clippy::too_many_arguments)]
pub fn settings_axis_row(
    ui: &mut Ui,
    columns: &AxisColumns<'_>,
    name: &str,
    value: f32,
    dead_zone: [f32; 2],
    invert: impl FnOnce(&mut Ui),
    speed: impl FnOnce(&mut Ui),
    source: impl FnOnce(&mut Ui),
) {
    let t = Tokens::get();
    let line = t.control_height + t.space_4;
    let wide = Cells::fit(&t, ui.available_width());
    let height = if wide { line } else { 4.0 * line + 3.0 * t.space_8 };

    settings_form(ui, 0.0, |ui| {
        form::sized_row(ui, name, height, |ui| {
            let area = ui.max_rect();
            publish_rect(&format!("prefs:axis:{name}"), area);

            if wide {
                let [axis, live, inverted, gain, motion] = Cells::of(&t, area);
                paint_text(ui, axis, name, FontId::proportional(t.font_label), t.form_ink, false);
                ui.interact(axis, ui.scope_id().with("axis"), Sense::hover()).backing_on_hover_text(name);
                live_axis_bar_in(ui, axis_bar_rect(&t, live), value, dead_zone);
                axis_cell(ui, inverted, "invert", name, invert);
                axis_cell(ui, gain, "speed", name, speed);
                axis_cell(ui, motion, "source", name, source);
            } else {
                let step = line + t.space_8;
                let nth = |row_idx: f32| Rect::from_min_size(area.min + vec2(0.0, row_idx * step), vec2(area.width(), line));
                let first = nth(0.0);
                let mid = first.center().x;
                let axis = first.with_max_x(mid);
                let live = first.with_min_x(mid);
                paint_text(ui, axis, name, FontId::proportional(t.font_label), t.form_ink, false);
                let live_inset = live.with_min_x((live.left() + t.space_8).min(live.right()));
                live_axis_bar_in(ui, axis_bar_rect(&t, live_inset), value, dead_zone);

                axis_cell(ui, nth(1.0), "invert", name, invert);
                let titles = ContentWidth::label(ui, columns.speed).max(ContentWidth::label(ui, columns.source));
                axis_cell(ui, nth(2.0), "speed", name, |ui| {
                    settings_form(ui, titles, |ui| row(ui, columns.speed, speed));
                });
                axis_cell(ui, nth(3.0), "source", name, |ui| {
                    settings_form(ui, titles, |ui| row(ui, columns.source, source));
                });
            }
        });
    });
}

/// Paints a live bidirectional axis bar with dead-zone band and center zero tick inside `place`.
pub fn live_axis_bar_in(ui: &Ui, place: Rect, value: f32, dead_zone: [f32; 2]) {
    let t = Tokens::get();
    let share = |p: f32| if p.is_finite() { p } else { 0.0 };
    let painter = ui.painter().with_clip_rect(place.expand(t.space_2));
    let middle = place.center().x;
    let at_x = |part: f32| middle + part * place.width() / 2.0;

    // 1. Track background
    painter.rect_filled(place, t.radius_lg, t.dialog_rule);

    // 2. Dead-zone band
    let [back, forth] = dead_zone.map(|p| share(p).clamp(0.0, 1.0));
    let dead_rect = Rect::from_x_y_ranges(at_x(-back)..=at_x(forth), place.y_range());
    painter.rect_filled(dead_rect, t.radius_sm, t.dialog_rule.lerp_to_gamma(t.form_dim, 0.25));

    // 3. Active value bar
    let active_x = at_x(share(value).clamp(-1.0, 1.0));
    let active_rect = Rect::from_x_y_ranges(middle.min(active_x)..=middle.max(active_x), place.y_range().shrink(t.space_3));
    painter.rect_filled(active_rect, t.radius_lg, t.form_primary);

    // 4. Center zero-tick
    painter.vline(middle, place.y_range().expand(t.space_2), Stroke::new(1.0, t.form_dim));
}

/// Renders a 0.0..=3.0 gain multiplier drag value for a 3D mouse axis.
pub fn settings_axis_gain(ui: &mut Ui, gain: &mut f32) -> Response {
    if search::querying(ui) && (search::suppress_chrome(ui) || !ui.is_visible()) {
        return search::hidden_response(ui);
    }
    let response = ui.add(DragValue::new(gain).range(0.0..=3.0).speed(0.05).fixed_decimals(2).suffix("×").custom_parser(parse_number));
    let label = form::label(ui).to_owned();
    let enabled = ui.is_enabled();
    let current = f64::from(*gain);
    response.widget_info(|| WidgetInfo { label: Some(label.clone()), ..WidgetInfo::drag_value(enabled, current) });
    form::publish_geometry(ui, &response);
    response
}
