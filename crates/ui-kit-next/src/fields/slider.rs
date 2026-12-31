// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sliders, drawn by Nodalia Design's.

use std::ops::RangeInclusive;

use egui::emath::Numeric;
use egui::{Rect, Response, SliderClamping, TextStyle, Ui, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_handle, publish_rect};

use super::name_widget;
use super::numbers::{mixed_scalar_field, parse_number};
use crate::preferences::page_card;
use crate::{settings_search, widget};

/// How a slider looks and steps.
pub struct Slider {
    pub step: Option<f64>,
    pub format: fn(f64) -> String,
    pub show_value: bool,
    pub integer: bool,
    /// Drawn in the accent of the current tab.
    pub workspace_accent: bool,
    /// Zero means off: dim there, and a saved value beyond the ends is not moved.
    pub off_endpoint: bool,
}

fn two_decimals(value: f64) -> String {
    format!("{value:.2}")
}

impl Default for Slider {
    fn default() -> Self {
        Self { step: None, format: two_decimals, show_value: true, integer: false, workspace_accent: false, off_endpoint: false }
    }
}

/// The number typed into the value box, in the slider's own scale.
fn typed(text: &str, percent: bool) -> Option<f64> {
    let number = text.trim().trim_end_matches(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).trim_end();
    let number = parse_number(number)?;
    Some(if percent { number / 100.0 } else { number })
}

/// Whether `format` writes a share of one as a percentage.
fn writes_percent(format: fn(f64) -> String) -> bool {
    let one = format(1.0);
    one.trim_end().ends_with('%') && typed(&one, false) == Some(100.0)
}

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

pub fn slider<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, options: Slider) -> Response {
    if settings_search::suppress_chrome(ui) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let start = finite_or(range.start().to_f64(), 0.0);
    let end = finite_or(range.end().to_f64(), start + 1.0);
    let format = options.format;
    let before = value.to_f64();
    let mut shown = finite_or(before, start);
    let room = page_card::field_room(ui);

    let font = TextStyle::Button.resolve(ui.style());
    let box_width = if options.show_value {
        let widest = [start, end].into_iter().map(|v| widget::unwrapped(ui, &format(v), font.clone(), t.form_ink).size().x).fold(0.0_f32, f32::max);
        (widest + 2.0 * ui.spacing().button_padding.x.max(t.space_8)).ceil()
    } else {
        0.0
    };
    let gap = if options.show_value { ui.spacing().item_spacing.x } else { 0.0 };
    let width = crate::dimension(room - box_width - gap);
    let height = (width / 2.0).clamp(14.0, 26.0);
    let accent = if options.off_endpoint && shown == 0.0 {
        t.form_dim
    } else if options.workspace_accent {
        TabAccent::current(ui.ctx()).color
    } else {
        t.form_primary
    };
    let percent = writes_percent(format);
    let response = ui
        .scope(|ui| {
            ui.visuals_mut().selection.stroke.color = accent;
            let min_width = box_width.max(0.0);
            ui.spacing_mut().interact_size.x = min_width;
            let mut slider = nodalia_theme::slider::Slider::new(&mut shown, start..=end)
                .width(width)
                .height(height)
                .show_value(options.show_value)
                .custom_formatter(move |v, _| format(v))
                .custom_parser(move |text| typed(text, percent))
                .clamping(if options.off_endpoint { SliderClamping::Edits } else { SliderClamping::Always });
            if options.integer || T::INTEGRAL {
                slider = slider.integer();
            }
            if let Some(step) = options.step.filter(|step| step.is_finite() && *step > 0.0) {
                slider = slider.step_by(step);
            }
            ui.add(slider)
        })
        .inner;
    let mut response = response;
    // Written only when the slider changed it, so what was saved keeps every bit.
    let changed = shown.to_bits() != finite_or(before, start).to_bits();
    if changed {
        *value = T::from_f64(shown);
        response.mark_changed();
    }
    name_widget(ui, response.id, None);
    widget::publish_value(ui, &response);
    let row = widget::row_label(ui);
    let rail = width.min(response.rect.width());
    let track = Rect::from_min_size(pos2(response.rect.left(), response.rect.center().y - height / 2.0), vec2(rail, height));
    publish_rect(&format!("dialog:slider_track:{row}"), track);
    if ui.is_visible() {
        publish_handle(&format!("dialog:slider:{row}"), track.center());
        publish_rect(&format!("dialog:slider:{row}"), response.rect);
    }
    response
}

/// A slider beside a field with the number, for several things at once.
pub fn mixed_slider(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>, mixed: Option<&str>) -> Response {
    let t = Tokens::get();
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let room = widget::available(ui);
        let font = TextStyle::Monospace.resolve(ui.style());
        let words = mixed.map_or_else(|| two_decimals(*range.end()), str::to_owned);
        let least = if mixed.is_some() { 2.0 * t.space_24 } else { t.space_24 };
        let field = (widget::unwrapped(ui, &words, font, t.form_ink).size().x + 2.0 * t.space_6).ceil().max(least).min(room / 2.0);
        let options = Slider { show_value: false, ..Default::default() };
        let slid = ui
            .scope(|ui| {
                ui.set_max_width(crate::dimension(room - field - gap));
                slider(ui, value, range.clone(), options)
            })
            .inner;
        let typed = ui
            .scope(|ui| {
                // No box until the pointer is on it.
                let visuals = ui.visuals_mut();
                visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
                ui.spacing_mut().text_edit_width = field;
                mixed_scalar_field(ui, value, range, mixed)
            })
            .inner;
        slid | typed
    })
    .inner
}
