//! Fields for numbers: typed, or dragged from side to side.
use super::language::expressions;
use crate::{dimension, form, label, row_height, settings_search};
use egui::emath::Numeric;
use egui::{Align, DragValue, Id, Layout, Response, TextStyle, Ui, WidgetInfo, vec2};
use std::cell::Cell;
use std::ops::RangeInclusive;
use std::sync::Arc;
use torno_theme::Tokens;
use torno_ui_registry::publish_target;
use torno_ui_text::tr_label;

/// Without its spaces, and with the minus of typeset text as a plain one.
fn plain(text: &str) -> String {
    text.split_whitespace().collect::<String>().replace('\u{2212}', "-")
}

/// A number as people type it, with a point or a comma for its decimals (#1347): "2.5" and "2,5"
/// are the same. With both, or two commas, it could mean two things and is not a number.
pub fn parse_number(text: &str) -> Option<f64> {
    let text = plain(text);
    let text = match text.split_once(',') {
        Some((whole, rest)) if !text.contains('.') && !rest.contains(',') => format!("{whole}.{rest}"),
        _ => text,
    };
    text.parse().ok().filter(|number: &f64| number.is_finite())
}

/// A sum of numbers, added to `now` when it begins with a sign: "+30" is 30 more, "0-5" is −5.
pub(super) fn relative_number(text: &str, now: f64) -> Option<f64> {
    let text = plain(text);
    // A sign begins a term, except at the start of one and in an exponent.
    let begins = |at: usize| !matches!(text.get(..at).and_then(|before| before.chars().last()), None | Some('+' | '-' | 'e' | 'E'));
    let cuts = text.match_indices(['+', '-']).map(|(at, _)| at).filter(|at| begins(*at));
    let mut total = if text.starts_with(['+', '-']) { now } else { 0.0 };
    let mut from = 0;
    for to in cuts.chain([text.len()]) {
        total += parse_number(text.get(from..to)?)?;
        from = to;
    }
    total.is_finite().then_some(total)
}

/// How a number field differs from the plain one.
#[derive(Clone, Copy, Default)]
struct Number {
    /// Leaves a value out of the range as it is until it is edited.
    keeps: bool,
    /// Writes large numbers in scientific notation while they are not edited.
    short: bool,
}

/// A number within `range`, `speed` a point of drag, with its unit in `suffix`.
pub fn number_field<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, speed: f64, suffix: &str) -> Response {
    number(ui, value, range, speed, suffix, Number::default())
}

/// [`number_field`] that shows a value now out of the range as it was saved. The range may follow
/// another choice, and opening the form must not lower what was asked for.
pub fn number_field_preserving<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, speed: f64, suffix: &str) -> Response {
    number(ui, value, range, speed, suffix, Number { keeps: true, ..Default::default() })
}

/// [`number_field`] for a narrow column, where a million takes scientific notation.
pub fn compact_number_field(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>, speed: f64, suffix: &str) -> Response {
    number(ui, value, range, speed, suffix, Number { short: true, ..Default::default() })
}

fn number<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, speed: f64, suffix: &str, kind: Number) -> Response {
    let editing = ui.memory(|memory| memory.has_focus(ui.next_auto_id()));
    let mut field = DragValue::new(value).range(range).clamp_existing_to_range(!kind.keeps).speed(speed).suffix(suffix).custom_parser(parse_number);
    if kind.short {
        field = field.custom_formatter(move |number, decimals| match number {
            _ if editing => number.to_string(),
            large if large.abs() >= 1e6 => format!("{large:.3e}"),
            _ => egui::emath::format_with_decimals_in_range(number, decimals),
        });
    }
    let response = ui.add(field);
    if response.has_focus() {
        settings_search::note_key_sink(ui.ctx());
    }
    Tokens::get().input_bevel(ui, &response);
    let (name, now, enabled) = (tr_label(label(ui)), value.to_f64(), ui.is_enabled());
    response.widget_info(|| WidgetInfo { label: Some(name.to_owned()), ..WidgetInfo::drag_value(enabled, now) });
    form::publish_geometry(ui, &response);
    response
}

/// Two halves of a row, each `draw`n with its index and value.
pub(super) fn halves<V, R>(ui: &mut Ui, label: &str, values: [V; 2], mut draw: impl FnMut(&mut Ui, usize, V) -> R) -> [R; 2] {
    form::row(ui, label, |ui| {
        let gap = Tokens::get().space_8;
        let half = vec2(dimension((dimension(ui.available_width()) - gap) / 2.0), row_height());
        ui.spacing_mut().item_spacing.x = gap;
        let mut index = 0;
        values.map(|value| {
            let drawn = ui.allocate_ui_with_layout(half, Layout::left_to_right(Align::Center), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                draw(ui, index, value)
            });
            index += 1;
            drawn.inner
        })
    })
}

/// Two [`number_field_preserving`] in one row.
pub fn number_pair_preserving<T: Numeric>(
    ui: &mut Ui,
    label: &str,
    values: [&mut T; 2],
    range: RangeInclusive<T>,
    speed: f64,
    suffix: &str,
) -> [Response; 2] {
    halves(ui, label, values, |ui, _, value| number_field_preserving(ui, value, range.clone(), speed, suffix))
}

/// Makes a number field as wide as the room it has.
fn fill_width(ui: &mut Ui, width: f32) {
    ui.spacing_mut().text_edit_width = width;
    ui.spacing_mut().interact_size.x = width;
}

/// The three numbers of a vector side by side. Returns whether one changed.
pub fn vector3_field(ui: &mut Ui, values: &mut [f64; 3], range: RangeInclusive<f64>, suffix: &str) -> bool {
    let name = label(ui).to_owned();
    ui.columns(3, |columns| {
        columns.iter_mut().zip(values).enumerate().fold(false, |changed, (axis, (ui, value))| {
            fill_width(ui, dimension(ui.available_width()));
            ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
            let response = number_field(ui, value, range.clone(), 0.01, suffix);
            publish_target(&format!("dialog:vector:{name}:{axis}"), response.rect);
            changed | response.changed()
        })
    })
}

/// Any number of numbers side by side, all as wide. Returns a response for each.
pub fn number_fields<T: Numeric>(ui: &mut Ui, values: &mut [T], range: RangeInclusive<T>, speed: f64, suffix: &str) -> Vec<Response> {
    let count = values.len().max(1) as f32;
    let gaps = ui.spacing().item_spacing.x * (count - 1.0);
    let room = vec2(dimension(ui.available_width() - gaps) / count, row_height());
    let mut draw = |(index, value): (usize, &mut T)| {
        let cell = |ui: &mut Ui| {
            fill_width(ui, room.x);
            number_field(ui, value, range.clone(), speed, suffix)
        };
        ui.push_id(index, |ui| ui.allocate_ui_with_layout(room, Layout::top_down_justified(Align::LEFT), cell).inner).inner
    };
    values.iter_mut().enumerate().map(&mut draw).collect()
}

/// A number under a range track, which also takes a sum: "+30" moves it by 30.
pub fn track_number(ui: &mut Ui, value: &mut f64, speed: f64, decimals: usize) -> Response {
    let now = *value;
    let field = DragValue::new(value).speed(speed).fixed_decimals(decimals).custom_parser(move |text| relative_number(text, now));
    let response = ui.add(field);
    Tokens::get().input_bevel(ui, &response);
    form::publish_geometry(ui, &response);
    response
}

/// Where along an edge a variable radius applies, short of both its ends.
pub fn fraction_field(ui: &mut Ui, value: &mut f64) -> Response {
    let field = DragValue::new(value).range(0.01..=0.99).speed(0.01).fixed_decimals(2).custom_parser(parse_number);
    let response = ui.add(field);
    publish_target(&format!("dialog:fraction:{}", label(ui)), response.rect);
    response
}

/// A number without a unit, such as a material's roughness.
pub fn scalar_field(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>) -> Response {
    scalar(ui, value, range, None, false)
}

/// [`scalar_field`] for several things at once: `mixed`, already translated, stands in for the
/// number while they differ. Typing or dragging sets them all.
pub fn mixed_scalar_field(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>, mixed: Option<&str>) -> Response {
    scalar(ui, value, range, mixed, false)
}

/// `beside` a slider the field is plain text with two decimals.
pub(super) fn scalar(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>, mixed: Option<&str>, beside: bool) -> Response {
    ui.style_mut().drag_value_text_style = TextStyle::Monospace;
    let (before, typed) = (*value, Cell::new(false));
    let read = |text: &str| {
        let number = parse_number(text);
        typed.set(number.is_some());
        number
    };
    let mut field = DragValue::new(value).range(range).speed(0.01).custom_parser(read);
    if beside {
        field = field.fixed_decimals(2);
    }
    let size = vec2(dimension(ui.available_width()), row_height());
    let mut response = ui.add_sized(size, |ui: &mut Ui| {
        // Dragged, it shows the number they all get.
        let dragged = ui.ctx().is_being_dragged(ui.next_auto_id());
        ui.add(match mixed.filter(|_| !dragged) {
            Some(mixed) => field.custom_formatter(|_, _| mixed.to_owned()),
            None => field,
        })
    });
    if mixed.is_some() {
        // The number the first one has already is a change for the others. Only looking is not.
        response.flags.set(egui::response::Flags::CHANGED, typed.get() || *value != before);
    }
    if !beside {
        Tokens::get().input_bevel(ui, &response);
    }
    publish_target(&format!("dialog:scalar:{}", label(ui)), response.rect);
    response
}

/// A length kept in millimetres and shown in the design's `units`, which also reads others
/// ("0.5 in", "2 cm + 3 mm").
pub fn length_field(ui: &mut Ui, value: &mut f64, units: &str, decimals: u8) -> Response {
    let response = ui.add(length(ui, value, units, decimals));
    Tokens::get().input_bevel(ui, &response);
    publish_target(&format!("dialog:length:{}", label(ui)), response.rect);
    response
}

/// [`length_field`] within a `range` of millimetres, `speed` of them a point of drag.
pub fn bounded_length_field(ui: &mut Ui, value: &mut f64, units: &str, decimals: u8, range: RangeInclusive<f64>, speed: f64) -> Response {
    let response = ui.add(length(ui, value, units, decimals).range(range).speed(speed));
    publish_target(&format!("dialog:length:{}", label(ui)), response.rect);
    response
}

/// The value stays exactly as it was until it is edited: only what is shown is rounded.
fn length<'a>(ui: &Ui, value: &'a mut f64, units: &str, decimals: u8) -> DragValue<'a> {
    let field = DragValue::new(value).speed(0.5);
    let Some(language) = expressions(ui.ctx()) else {
        let places = usize::from(decimals.min(8));
        return field.suffix(" mm").custom_formatter(move |mm, _| format!("{mm:.places$}")).custom_parser(parse_number);
    };
    let (scale, unit) = language.unit_scale(units);
    let reader = Arc::clone(&language);
    field
        .suffix(format!(" {unit}"))
        .custom_formatter(move |mm, _| language.length_number(mm, unit, decimals))
        .custom_parser(move |text| reader.parse_length_mm(text, scale))
}

/// An angle in degrees.
pub fn angle_field(ui: &mut Ui, value: &mut f64) -> Response {
    // An owner that keeps radians gives the angle back a hair off, which the field would take for
    // another one and write over what is being typed: "-3." lost its point (#10582). It is shown
    // the angle it set.
    let set: Id = ui.next_auto_id().with("torno_angle_set");
    let last: Option<f64> = ui.data(|data| data.get_temp(set));
    let mut shown = last.filter(|last| (last - *value).abs() <= 1e-9 * last.abs().max(1.0)).unwrap_or(*value);
    let response = ui.add(DragValue::new(&mut shown).speed(1.0).suffix(" deg").custom_parser(parse_number));
    if response.changed() {
        *value = shown;
        ui.data_mut(|data| data.insert_temp(set, shown));
    }
    Tokens::get().input_bevel(ui, &response);
    publish_target(&format!("dialog:angle:{}", label(ui)), response.rect);
    response
}
