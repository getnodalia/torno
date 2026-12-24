//! What Preferences shows of the pointing devices: the gestures of the mouse beside a drawing of
//! it, and the table of the axes of a 3D mouse.
use crate::settings_search as search;
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, ContentWidth, dimension, form};
use egui::{Align, DragValue, FontId, Layout, Painter, Rect, Response, Sense, Stroke, Ui, UiBuilder, UiStackInfo, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;

/// The control that picks a set of gestures, then those gestures beside the mouse `picture` draws.
pub fn settings_mouse_mapping(ui: &mut Ui, bindings: &[(Vec<String>, String)], picture: fn(&Painter, Rect), mapping: impl FnOnce(&mut Ui)) {
    let keys: Vec<Vec<&str>> = bindings.iter().map(|(keys, _)| keys.iter().map(String::as_str).collect()).collect();
    let gestures: Vec<(&[&str], &str)> = keys.iter().zip(bindings).map(|(keys, (_, action))| (keys.as_slice(), action.as_str())).collect();
    mapping(ui);
    if search::suppress_chrome(ui) {
        crate::settings_bindings(ui, &gestures);
        return;
    }
    let t = Tokens::get();
    ui.add_space(t.space_8);
    let room = dimension(ui.available_width());
    let mouse = vec2((5.0 * t.space_24).min(room), 6.0 * t.space_24);
    let gap = t.space_24;
    let list = room - mouse.x - gap;
    // Under this the actions would be cut: the mouse goes on top instead.
    if list < 12.0 * t.space_24 {
        let (place, _) = ui.allocate_exact_size(vec2(room, mouse.y), Sense::hover());
        let place = Rect::from_center_size(place.center(), mouse);
        picture(&ui.painter_at(place), place);
        crate::settings_bindings(ui, &gestures);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let (side, _) = ui.allocate_exact_size(mouse, Sense::hover());
        let rows = ui.allocate_ui_with_layout(vec2(list, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            crate::settings_bindings(ui, &gestures);
        });
        // The mouse stands in the middle of its list.
        let place = Rect::from_center_size(pos2(side.center().x, rows.response.rect.center().y), mouse);
        picture(&ui.painter_at(place), place);
    });
}

/// The titles of the axis table, in the language of the app.
pub struct AxisColumns<'a> {
    pub axis: &'a str,
    pub live_input: &'a str,
    pub speed: &'a str,
    pub source: &'a str,
}

/// The cells of an axis: name, live input, inverted, speed and the motion that drives it.
struct Cells([Rect; 5]);

impl Cells {
    /// The widths the cells need, and the live input's most.
    fn wanted(t: &Tokens) -> [f32; 5] {
        let label = t.form_label_width;
        [label + t.space_6, 2.0 * label + t.space_24, label, 2.0 * t.space_24 + t.space_16, label + t.space_24 + t.space_16]
    }

    /// Whether a table this wide has all the cells side by side.
    fn fit(t: &Tokens, width: f32) -> bool {
        width >= 5.0 * (t.form_label_width + t.space_24)
    }

    /// The live input takes what the other cells leave, and the last one the rest of the row.
    fn of(t: &Tokens, row: Rect) -> Self {
        let mut widths = Self::wanted(t);
        let [name, live, invert, speed, source] = &mut widths;
        let left = row.width() - 4.0 * t.space_8 - *name - *invert - *speed - *source;
        *live = left.clamp(0.0, *live);
        *source = f32::INFINITY;
        let mut from = row.left();
        Self(widths.map(|width| {
            let to = (from + width).min(row.right()).max(from);
            let cell = Rect::from_x_y_ranges(from..=to, row.y_range());
            from = to + t.space_8;
            cell
        }))
    }
}

/// The titles over the axes. The narrow table only names what is on the first line of each.
pub fn settings_axis_header(ui: &mut Ui, columns: &AxisColumns<'_>) {
    if search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let (row, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.space_24), Sense::hover());
    let title = |cell: Rect, words: &str| {
        paint_text(ui, cell, words, semibold(t.font_small), t.form_dim, false);
    };
    if Cells::fit(&t, row.width()) {
        let [axis, live, _, speed, source] = Cells::of(&t, row).0;
        title(axis, columns.axis);
        title(live, columns.live_input);
        title(speed, columns.speed);
        title(source, columns.source);
    } else {
        let (axis, live) = row.split_left_right_at_fraction(0.5);
        title(axis, columns.axis);
        title(live, columns.live_input);
    }
}

/// An axis: what comes from the device now, and the controls that change what it does.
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
    crate::settings_form(ui, 0.0, |ui| {
        form::sized_row(ui, name, height, |ui| {
            let area = ui.max_rect();
            torno_ui_registry::publish_rect(&format!("prefs:axis:{name}"), area);
            let title = |ui: &Ui, place: Rect| {
                paint_text(ui, place, name, FontId::proportional(t.font_label), t.form_ink, false);
            };
            if wide {
                let [axis, live, inverted, gain, motion] = Cells::of(&t, area).0;
                title(ui, axis);
                ui.interact(axis, ui.scope_id().with("axis"), Sense::hover()).backing_on_hover_text(name);
                live_axis_bar_in(ui, bar(&t, live), value, dead_zone);
                cell(ui, inverted, "invert", name, invert);
                cell(ui, gain, "speed", name, speed);
                cell(ui, motion, "source", name, source);
                return;
            }
            let step = line + t.space_8;
            let nth = |n: f32| Rect::from_min_size(area.min + vec2(0.0, n * step), vec2(area.width(), line));
            let (axis, live) = nth(0.0).split_left_right_at_fraction(0.5);
            title(ui, axis);
            live_axis_bar_in(ui, bar(&t, live.with_min_x((live.left() + t.space_8).min(live.right()))), value, dead_zone);
            cell(ui, nth(1.0), "invert", name, invert);
            let titles = ContentWidth::label(ui, columns.speed).max(ContentWidth::label(ui, columns.source));
            cell(ui, nth(2.0), "speed", name, |ui| {
                crate::settings_form(ui, titles, |ui| crate::row(ui, columns.speed, speed));
            });
            cell(ui, nth(3.0), "source", name, |ui| {
                crate::settings_form(ui, titles, |ui| crate::row(ui, columns.source, source));
            });
        });
    });
}

/// The bar of the live input in the middle of its cell.
fn bar(t: &Tokens, cell: Rect) -> Rect {
    Rect::from_center_size(cell.center(), vec2(cell.width(), t.space_14))
}

/// A control in its cell of the axis `label`, which names it for assistive tools.
fn cell(ui: &mut Ui, place: Rect, id: &str, label: &str, add: impl FnOnce(&mut Ui)) {
    let named = UiStackInfo::default().with_tag_value(form::LABEL, label.to_owned());
    let mut ui = ui.new_child(UiBuilder::new().id_salt(id).max_rect(place).layout(Layout::left_to_right(Align::Center)).ui_stack_info(named));
    ui.shrink_clip_rect(place);
    ui.spacing_mut().text_edit_width = place.width();
    add(&mut ui);
}

/// What an axis gives now, from -1 to 1 with rest in the middle. `dead_zone` is the share of each
/// side that does nothing yet.
pub fn live_axis_bar_in(ui: &Ui, place: Rect, value: f32, dead_zone: [f32; 2]) {
    let t = Tokens::get();
    let painter = ui.painter().with_clip_rect(place.expand(t.space_2));
    let share = |part: f32| if part.is_finite() { part } else { 0.0 };
    let middle = place.center().x;
    let x = |part: f32| middle + part * place.width() / 2.0;
    painter.rect_filled(place, t.radius_lg, t.dialog_rule);
    let [back, forth] = dead_zone.map(|part| share(part).clamp(0.0, 1.0));
    let idle = Rect::from_x_y_ranges(x(-back)..=x(forth), place.y_range());
    painter.rect_filled(idle, t.radius_sm, t.dialog_rule.lerp_to_gamma(t.form_dim, 0.25));
    let at = x(share(value).clamp(-1.0, 1.0));
    let level = Rect::from_x_y_ranges(middle.min(at)..=middle.max(at), place.y_range().shrink(t.space_3));
    painter.rect_filled(level, t.radius_lg, t.form_primary);
    painter.vline(middle, place.y_range().expand(t.space_2), Stroke::new(1.0, t.form_dim));
}

/// How fast an axis goes, always with two decimals.
pub fn settings_axis_gain(ui: &mut Ui, gain: &mut f32) -> Response {
    if search::querying(ui) && (search::suppress_chrome(ui) || !ui.is_visible()) {
        return search::hidden_response(ui);
    }
    let field = DragValue::new(gain).range(0.0..=3.0).speed(0.05).fixed_decimals(2).suffix("×").custom_parser(crate::parse_number);
    let response = ui.add(field);
    let name = form::label(ui).to_owned();
    response.widget_info(|| WidgetInfo { label: Some(name.clone()), ..WidgetInfo::drag_value(ui.is_enabled(), f64::from(*gain)) });
    form::publish_geometry(ui, &response);
    response
}
