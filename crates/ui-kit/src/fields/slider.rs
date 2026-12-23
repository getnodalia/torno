//! The slider, and the one with a field for its value.
use super::numbers::scalar;
use crate::{dimension, form, label, row_height, settings_search};
use egui::emath::Numeric;
use egui::{Color32, FontId, Rect, Response, Role, Stroke, TextEdit, TextStyle, Ui, WidgetInfo, vec2};
use std::ops::RangeInclusive;
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_rect, publish_target};
use torno_ui_text::tr_label;

/// How a [`slider`] works. How it looks is always the same.
pub struct Slider {
    /// What it moves by. The value it is given stays as it is until it is moved.
    pub step: Option<f64>,
    /// How its value is written.
    pub format: fn(f64) -> String,
    /// Has a box with its value beside it, to type it in.
    pub show_value: bool,
    pub integer: bool,
    /// Takes the workspace's colour and not the form's.
    pub workspace_accent: bool,
    /// Its zero is "off", which has no colour.
    pub off_endpoint: bool,
}

impl Default for Slider {
    fn default() -> Self {
        Self { format: |value| format!("{value:.2}"), show_value: true, step: None, integer: false, workspace_accent: false, off_endpoint: false }
    }
}

/// How high the slider is, and how low a narrow row makes it. NDL has it no shorter than twice its
/// height, so in a narrow row it would otherwise be past the edge.
const HIGH: f32 = 26.0;
const LOW: f32 = 14.0;

/// NDL's slider (`nodalia_theme::slider`) in a form's row.
pub fn slider<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, options: Slider) -> Response {
    if settings_search::suppress_chrome(ui) {
        return settings_search::hidden_response(ui);
    }
    crate::scope(ui, |ui| {
        ui.visuals_mut().selection.stroke.color = accent(ui, &options, value.to_f64());
        ui.style_mut().drag_value_text_style = TextStyle::Monospace;
        let mut width = ui.available_width();
        if options.show_value {
            // Room for the longest of its values, so it stays as wide while it moves.
            let longest = [range.start().to_f64(), range.end().to_f64(), value.to_f64()].map(options.format);
            width -= box_width(ui, &longest, TextStyle::Monospace.resolve(ui.style())) + ui.spacing().item_spacing.x;
        }
        let size = vec2(dimension(width), (dimension(width) / 2.0).clamp(LOW, HIGH));
        let response = ui.add(native(value, range, &options).width(size.x).height(size.y));
        if has_keyboard(ui, &response) {
            settings_search::note_key_sink(ui.ctx());
        }
        form::publish(ui, &response, Role::Slider);
        let name = label(ui);
        let (now, enabled) = (value.to_f64(), ui.is_enabled());
        response.widget_info(|| WidgetInfo::slider(enabled, now, tr_label(name)));
        let track = Rect::from_min_size(response.rect.min, vec2(size.x.min(response.rect.width()), response.rect.height()));
        publish_rect(&format!("dialog:slider_track:{name}"), track);
        publish_target(&format!("dialog:slider:{name}"), response.rect);
        response
    })
}

/// egui's slider, which NDL paints. This is the only one in Torno.
fn native<'a, T: Numeric>(value: &'a mut T, range: RangeInclusive<T>, options: &Slider) -> nodalia_theme::slider::Slider<'a> {
    let mut slider = egui::Slider::new(value, range).show_value(options.show_value);
    if options.show_value {
        let format = options.format;
        slider = slider.custom_formatter(move |value, _| format(value));
    }
    if options.integer {
        slider = slider.integer();
    }
    if let Some(step) = options.step {
        slider = slider.step_by(step);
    }
    if options.off_endpoint {
        // A saved value between two steps is not moved to one by being shown.
        slider = slider.clamping(egui::SliderClamping::Edits);
    }
    slider.into()
}

fn accent(ui: &Ui, options: &Slider, value: f64) -> Color32 {
    let t = Tokens::get();
    if options.off_endpoint && value == 0.0 {
        t.form_dim
    } else if options.workspace_accent {
        TabAccent::current(ui.ctx()).ink
    } else {
        t.form_primary
    }
}

/// Whether the keyboard is in the slider or in its box: then the arrows are not for a search.
fn has_keyboard(ui: &Ui, slider: &Response) -> bool {
    let ctx = ui.ctx();
    let Some(id) = ctx.memory(|memory| memory.focused()) else { return false };
    let within = ctx.read_response(id).is_some_and(|focused| slider.rect.contains(focused.rect.center()));
    within || TextEdit::load_state(ctx, id).is_some()
}

/// The width of a box for the longest of `values`.
fn box_width(ui: &Ui, values: &[String], font: FontId) -> f32 {
    let width = |value: &String| ui.painter().layout_no_wrap(value.clone(), font.clone(), Color32::PLACEHOLDER).size().x;
    let text = values.iter().map(width).fold(0.0, f32::max).ceil();
    (text + 2.0 * ui.spacing().button_padding.x).max(ui.spacing().interact_size.x)
}

/// A slider with a field for its value at the right. While the things it is for differ the field
/// says `mixed`. The caller says when a change counts.
pub fn mixed_slider(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>, mixed: Option<&str>) -> Response {
    let t = Tokens::get();
    let row = |ui: &mut Ui| {
        let longest = [range.start(), range.end()].map(|value| format!("{value:.2}"));
        let least = if mixed.is_some() { t.space_24 * 2.0 } else { 0.0 };
        let field = (box_width(ui, &longest, FontId::monospace(t.font_label)) + t.space_2).max(least);
        let track = vec2(dimension(ui.available_width() - field - t.space_8), row_height());
        let look = Slider { show_value: false, workspace_accent: true, ..Default::default() };
        let moved = ui.allocate_ui(track, |ui| slider(ui, value, range.clone(), look)).inner;
        let typed = ui.allocate_ui(vec2(field, row_height()), |ui| {
            // Its number has no box until the pointer is on it.
            let rest = &mut ui.visuals_mut().widgets.inactive;
            (rest.bg_fill, rest.weak_bg_fill, rest.bg_stroke) = (Color32::TRANSPARENT, Color32::TRANSPARENT, Stroke::NONE);
            ui.style_mut().text_styles.insert(TextStyle::Monospace, FontId::monospace(t.font_label));
            scalar(ui, value, range, mixed, true)
        });
        typed.inner.union(moved)
    };
    ui.horizontal(row).inner
}
