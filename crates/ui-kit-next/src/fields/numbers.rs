// SPDX-License-Identifier: MIT OR Apache-2.0
//! Numbers that are dragged or typed.

use std::cell::Cell;
use std::ops::RangeInclusive;

use egui::emath::Numeric;
use egui::{DragValue, Response, Stroke, TextStyle, Ui, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_handle, publish_rect};

use super::{expressions, name_widget};
use crate::{style, widget};

/// The most decimals any field writes.
const MAX_DECIMALS: usize = 12;
/// Lengths without a language show at most this many decimals.
const PLAIN_LENGTH_DECIMALS: usize = 8;
/// From this size on, a compact field writes the number in scientific notation.
const COMPACT_FROM: f64 = 1e6;

/// The number `text` stands for: spaces are ignored, U+2212 is a minus and one comma is a decimal
/// mark when there is no point.
pub fn parse_number(text: &str) -> Option<f64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '−' { '-' } else { c }).collect();
    let commas = text.matches(',').count();
    if commas > 1 || (commas == 1 && text.contains('.')) {
        return None;
    }
    text.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The number `text` stands for when it may be a sum: with a leading sign it adds to `current`.
fn parse_sum(text: &str, current: f64) -> Option<f64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '−' { '-' } else { c }).collect();
    let mut total = if text.starts_with(['+', '-']) { current } else { 0.0 };
    let mut from = 0;
    let mut before = None;
    for (at, c) in text.char_indices() {
        // A sign right after `e` or another sign belongs to the number.
        if matches!(c, '+' | '-') && at > from && !matches!(before, Some('e' | 'E' | '+' | '-')) {
            total += parse_number(text.get(from..at)?)?;
            from = at;
        }
        before = Some(c);
    }
    total += parse_number(text.get(from..)?)?;
    total.is_finite().then_some(total)
}

/// How a box to drag or type in behaves.
pub(crate) struct Drag<'a> {
    pub range: Option<(f64, f64)>,
    /// Whether a saved value outside the range is brought into it at once.
    pub clamp: bool,
    pub speed: f64,
    pub suffix: &'a str,
    pub width: f32,
    pub integer: bool,
}

impl<'a> Drag<'a> {
    fn new<T: Numeric>(range: &RangeInclusive<T>, speed: f64, suffix: &'a str, width: f32) -> Self {
        Self { range: Some((range.start().to_f64(), range.end().to_f64())), clamp: true, speed, suffix, width, integer: T::INTEGRAL }
    }
}

/// A speed the toolkit can work with.
fn usable(speed: f64) -> f64 {
    if speed.is_finite() && speed > 0.0 { speed } else { 1.0 }
}

/// Draws `drag` with the ground and ring of the kit's boxes.
pub(crate) fn show(ui: &mut Ui, width: f32, drag: DragValue<'_>) -> Response {
    let t = Tokens::get();
    let response = ui
        .scope(|ui| {
            let ground = t.input_fill();
            let visuals = ui.visuals_mut();
            visuals.text_edit_bg_color = Some(ground);
            for w in [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active] {
                w.weak_bg_fill = ground;
                w.bg_fill = ground;
            }
            visuals.selection.stroke = Stroke::new(style::RING, t.form_primary);
            ui.spacing_mut().button_padding.x = t.form_inset;
            ui.add_sized(vec2(crate::dimension(width), t.control_height), drag)
        })
        .inner;
    if response.has_focus() {
        crate::settings_search::note_key_sink(ui.ctx());
    }
    t.input_bevel(ui, &response);
    TabAccent::number_focus(ui, &response);
    name_widget(ui, response.id, None);
    widget::publish_value(ui, &response);
    response
}

fn configure<'a, T: Numeric>(value: &'a mut T, options: &Drag<'_>) -> DragValue<'a> {
    let mut drag = DragValue::new(value).speed(usable(options.speed)).suffix(options.suffix.to_owned()).custom_parser(parse_number);
    if let Some((min, max)) = options.range {
        drag = drag.range(min..=max);
    }
    if options.integer {
        drag = drag.fixed_decimals(0);
    }
    drag.clamp_existing_to_range(options.clamp)
}

pub(crate) fn drag<T: Numeric>(ui: &mut Ui, value: &mut T, options: Drag<'_>) -> Response {
    let drag = configure(value, &options);
    show(ui, options.width, drag)
}

fn column_width(ui: &Ui) -> f32 {
    widget::available(ui).min(ui.spacing().text_edit_width)
}

/// Drag or type a number; one outside the range is brought into it.
pub fn number_field<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, speed: f64, suffix: &str) -> Response {
    let width = ui.spacing().interact_size.x.min(widget::available(ui));
    let options = Drag::new(&range, speed, suffix, width);
    drag(ui, value, options)
}

/// A [`number_field`] that leaves a saved value outside the range alone until it is edited.
pub fn number_field_preserving<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, speed: f64, suffix: &str) -> Response {
    let options = Drag { clamp: false, ..Drag::new(&range, speed, suffix, column_width(ui)) };
    drag(ui, value, options)
}

/// A [`number_field`] that writes large numbers in scientific notation while not being edited.
pub fn compact_number_field(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>, speed: f64, suffix: &str) -> Response {
    let options = Drag::new(&range, speed, suffix, column_width(ui));
    let editing = ui.memory(|m| m.has_focus(ui.next_auto_id()));
    let mut field = configure(value, &options);
    if !editing {
        field = field.custom_formatter(|v, decimals| {
            if v.abs() >= COMPACT_FROM { format!("{v:.3e}") } else { egui::emath::format_with_decimals_in_range(v, decimals) }
        });
    }
    show(ui, options.width, field)
}

/// Fields side by side in equal columns, as they are (not yet brought into the range).
fn columns<'a, T: Numeric>(ui: &mut Ui, values: impl ExactSizeIterator<Item = &'a mut T>, options: impl Fn(f32) -> Drag<'a>) -> Vec<Response> {
    let count = values.len().max(1) as f32;
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let width = crate::dimension((column_width(ui) - gap * (count - 1.0)) / count);
        values.map(|value| drag(ui, value, options(width))).collect()
    })
    .inner
}

/// A row labelled `label` with two numbers.
pub fn number_pair_preserving<T: Numeric>(
    ui: &mut Ui,
    label: &str,
    values: [&mut T; 2],
    range: RangeInclusive<T>,
    speed: f64,
    suffix: &str,
) -> [Response; 2] {
    crate::row(ui, label, |ui| {
        let [a, b] = values;
        ui.horizontal(|ui| {
            let gap = ui.spacing().item_spacing.x;
            let width = crate::dimension((column_width(ui) - gap) / 2.0);
            let options = || Drag { clamp: false, ..Drag::new(&range, speed, suffix, width) };
            [drag(ui, a, options()), drag(ui, b, options())]
        })
        .inner
    })
}

/// Three numbers of one vector. Returns whether any changed.
pub fn vector3_field(ui: &mut Ui, values: &mut [f64; 3], range: RangeInclusive<f64>, suffix: &str) -> bool {
    let row = widget::row_label(ui).to_owned();
    let responses = columns(ui, values.iter_mut(), |width| Drag::new(&range, 0.01, suffix, width));
    if ui.is_visible() {
        for (i, response) in responses.iter().enumerate() {
            publish_both(&format!("dialog:vector:{row}:{i}"), response);
        }
    }
    responses.iter().any(Response::changed)
}

pub fn number_fields<T: Numeric>(ui: &mut Ui, values: &mut [T], range: RangeInclusive<T>, speed: f64, suffix: &str) -> Vec<Response> {
    columns(ui, values.iter_mut(), |width| Drag::new(&range, speed, suffix, width))
}

/// A [`number_field`] that also takes sums: "+30" adds to what is there, "0-5" is minus five.
pub fn track_number(ui: &mut Ui, value: &mut f64, speed: f64, decimals: usize) -> Response {
    // As narrow as any number: several of them share one line under their track.
    let width = ui.spacing().interact_size.x.min(widget::available(ui));
    let current = *value;
    let field = DragValue::new(value)
        .speed(usable(speed))
        .max_decimals(decimals.min(MAX_DECIMALS))
        .custom_parser(move |text| parse_sum(text, current))
        // A sum applied at every keystroke would add up more than once.
        .update_while_editing(false);
    show(ui, width, field)
}

fn publish_both(name: &str, response: &Response) {
    publish_handle(name, response.rect.center());
    publish_rect(name, response.rect);
}

fn publish_row(ui: &Ui, kind: &str, response: &Response) {
    if ui.is_visible() {
        publish_both(&format!("dialog:{kind}:{}", widget::row_label(ui)), response);
    }
}

pub fn fraction_field(ui: &mut Ui, value: &mut f64) -> Response {
    let options = Drag::new(&(0.01..=0.99), 0.005, "", column_width(ui));
    let field = configure(value, &options).fixed_decimals(2);
    let response = show(ui, options.width, field);
    publish_row(ui, "fraction", &response);
    response
}

pub fn scalar_field(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>) -> Response {
    mixed_scalar_field(ui, value, range, None)
}

/// A [`scalar_field`] for several things at once: while their values differ it shows `mixed`.
pub fn mixed_scalar_field(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>, mixed: Option<&str>) -> Response {
    let typed = Cell::new(false);
    let options = Drag::new(&range, 0.01, "", column_width(ui));
    let mut field = configure(value, &options).custom_parser(|text| {
        let number = parse_number(text);
        typed.set(number.is_some());
        number
    });
    if let Some(mixed) = mixed {
        field = field.custom_formatter(|_, _| mixed.to_owned()).update_while_editing(false);
    }
    let mut response = ui
        .scope(|ui| {
            ui.style_mut().drag_value_text_style = TextStyle::Monospace;
            show(ui, options.width, field)
        })
        .inner;
    if mixed.is_some() && typed.get() {
        response.mark_changed();
    }
    publish_row(ui, "scalar", &response);
    response
}

/// A length stored in millimetres, shown and typed in the units of the document. The stored number
/// changes only when it is edited.
pub fn length_field(ui: &mut Ui, value: &mut f64, units: &str, decimals: u8) -> Response {
    bounded_length_field(ui, value, units, decimals, f64::NEG_INFINITY..=f64::INFINITY, 0.5)
}

pub fn bounded_length_field(ui: &mut Ui, value: &mut f64, units: &str, decimals: u8, range: RangeInclusive<f64>, speed: f64) -> Response {
    let width = column_width(ui);
    let field = DragValue::new(value).speed(usable(speed)).range(range).clamp_existing_to_range(false);
    let response = match expressions(ui.ctx()) {
        Some(language) => {
            let (scale, unit) = language.unit_scale(units);
            let parser = language.clone();
            let field = field
                .suffix(format!(" {unit}"))
                .custom_formatter(move |mm, _| language.length_number(mm, unit, decimals))
                .custom_parser(move |text| parser.parse_length_mm(text, scale).filter(|v| v.is_finite()));
            show(ui, width, field)
        }
        None => show(ui, width, field.suffix(" mm").max_decimals(PLAIN_LENGTH_DECIMALS).custom_parser(parse_number)),
    };
    publish_row(ui, "length", &response);
    response
}

/// An angle in degrees. It keeps showing exactly what was set, even if the owner stores it in
/// another unit and hands back a number that differs in the last places.
pub fn angle_field(ui: &mut Ui, value: &mut f64) -> Response {
    // Side by side with other controls (its own line inside a row) it takes only what it needs.
    let own = ui.stack().tags().get_downcast::<widget::RowTag>(widget::ROW_TAG).is_some();
    let beside = !own && ui.layout().is_horizontal();
    let width = if beside { column_width(ui).min(2.0 * ui.spacing().interact_size.x) } else { column_width(ui) };
    let key = ui.next_auto_id().with("angle");
    let kept: Option<f64> = ui.data(|d| d.get_temp(key));
    let mut shown = match kept {
        Some(kept) if (kept - *value).abs() <= 1e-9 * kept.abs().max(1.0) => kept,
        _ => *value,
    };
    let field = DragValue::new(&mut shown).speed(1.0).suffix(" deg").custom_parser(parse_number);
    let response = show(ui, width, field);
    if response.changed() {
        *value = shown;
    }
    ui.data_mut(|d| d.insert_temp(key, shown));
    publish_row(ui, "angle", &response);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_numbers() {
        assert_eq!(parse_number(" 1 000,5 "), Some(1000.5));
        assert_eq!(parse_number("−2"), Some(-2.0));
        for bad in ["1,2,3", "1,2.3", "", "nan", "inf", "1e999", "--1", "ten"] {
            assert_eq!(parse_number(bad), None, "{bad}");
        }
    }

    #[test]
    fn sums() {
        assert_eq!(parse_sum("+30", 12.0), Some(42.0));
        assert_eq!(parse_sum("-5", 12.0), Some(7.0));
        assert_eq!(parse_sum("0-5", 12.0), Some(-5.0));
        assert_eq!(parse_sum("1 + 2 + 3,5", 12.0), Some(6.5));
        assert_eq!(parse_sum("1e-3+1", 12.0), Some(1.001));
        assert_eq!(parse_sum("2", 12.0), Some(2.0));
        for bad in ["+", "1+", "+-1", "a+1", "1e308+1e308"] {
            assert_eq!(parse_sum(bad, 12.0), None, "{bad}");
        }
    }
}
