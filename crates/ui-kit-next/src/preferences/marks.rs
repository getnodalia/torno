// SPDX-License-Identifier: MIT OR Apache-2.0
//! Small inline marks, font rows, compact segments, and rounded-perimeter geometry for preferences.

use std::f32::consts::FRAC_PI_2;

use egui::text::LayoutJob;
use egui::{Align, Color32, FontId, Layout, Painter, Pos2, Rect, Role, Sense, Ui, UiBuilder, UiStackInfo, WidgetInfo, pos2, vec2};
use torno_theme::{Tokens, contrast_ratio};

use crate::{
    ContentWidth, Segments, SettingsBadgeTone, below_row_control, dimension, form, paint_text, row, segmented, settings_form, settings_page_active,
    settings_search, settings_state_badge, type_face,
};

/// Minimum WCAG AA contrast threshold for warning badges outside a settings page.
const READABLE: f64 = 4.5;
/// Subdivisions per quarter-arc when sampling a rounded rectangle perimeter.
const CORNER_STEPS: usize = 8;

/// Renders a short status badge (delegating to [`settings_state_badge`] inside a settings page).
pub fn settings_badge(ui: &mut Ui, text: &str, warning: bool) {
    if settings_search::suppress_chrome(ui) && !settings_search::texts_hit(ui, &[text]) {
        return;
    }
    if settings_page_active(ui) {
        let tone = if warning { SettingsBadgeTone::Warning } else { SettingsBadgeTone::Success };
        settings_state_badge(ui, text, tone);
        return;
    }
    let t = Tokens::get();
    let (ink, fill) = if !warning {
        (t.form_success, t.form_success_fill)
    } else if contrast_ratio(t.warning, t.dialog_body) >= READABLE {
        (t.warning, t.warning.gamma_multiply(0.1))
    } else {
        (t.form_ink, t.warning.gamma_multiply(0.1))
    };
    let words = ui.painter().layout_no_wrap(text.to_owned(), type_face::semibold(t.font_small), ink);
    let (rect, _) = ui.allocate_exact_size(vec2(words.size().x + 2.0 * t.space_8, t.space_24), Sense::hover());
    ui.painter().rect_filled(rect, t.radius_xl, fill);
    ui.painter().galley(rect.center() - words.size() / 2.0, words, ink);
}

/// Renders a muted explanatory note aligned with settings controls.
pub fn settings_inline_note(ui: &mut Ui, text: &str) {
    if settings_search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let room = if settings_page_active(ui) && ui.layout().main_wrap() { dimension(ui.max_rect().width()) } else { f32::INFINITY };
    let words = ui.painter().layout(text.to_owned(), FontId::proportional(t.font_body), t.form_dim, room);
    let (rect, response) = ui.allocate_exact_size(words.size(), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, text));
    ui.painter().galley(rect.min, words, t.form_dim);
}

/// Renders a rounded specimen strip previewing the active interface font.
pub fn font_specimen(ui: &mut Ui, text: &str) {
    if settings_search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.control_height + t.space_10), Sense::hover());
    ui.painter().rect_filled(rect, t.control_radius, t.control_fill);
    paint_text(ui, rect.shrink2(vec2(t.space_12, 0.0)), text, FontId::proportional(t.font_button), t.form_ink, false);
}

/// Renders a font selector row (part `0`: selector; part `1`: secondary actions) with narrow stacking.
pub fn settings_font_row(ui: &mut Ui, label: &str, mut add: impl FnMut(&mut Ui, usize)) {
    let t = Tokens::get();
    let beside = 8.0 * t.space_24 + t.space_8;
    let is_narrow = dimension(ui.available_width()) < t.form_label_width + 14.0 * t.space_24;
    settings_form(ui, t.form_label_width, |ui| {
        let shown = row(ui, label, |ui| {
            if is_narrow {
                add(ui, 0);
                ui.is_visible()
            } else {
                let list = (dimension(ui.available_width()) - beside - t.space_8).max(t.space_24);
                ui.allocate_ui_with_layout(vec2(list, t.control_height), Layout::left_to_right(Align::Center), |ui| {
                    add(ui, 0);
                });
                ui.add_space(t.space_4);
                add(ui, 1);
                false
            }
        });
        if shown {
            below_row_control(ui, label, ui.available_width(), |ui| {
                ui.horizontal_wrapped(|ui| add(ui, 1));
            });
        }
    });
}

/// Computes the natural side-by-side width for a row of compact option segments.
pub(super) fn side_by_side(ui: &Ui, options: &[impl AsRef<str>]) -> f32 {
    let t = Tokens::get();
    let longest = options.iter().map(|opt| ContentWidth::name(ui, opt.as_ref())).fold(0.0_f32, f32::max);
    (longest + t.space_16) * options.len() as f32
}

/// Renders compact inline segments tagged with `label` for preferences search and registry targets.
pub fn settings_segments(ui: &mut Ui, label: &str, selected: &mut usize, options: &[&str]) -> bool {
    if settings_search::suppress_chrome(ui) && !settings_search::texts_hit(ui, &[label]) && !settings_search::texts_hit(ui, options) {
        return false;
    }
    let t = Tokens::get();
    let width = side_by_side(ui, options).min(dimension(ui.available_width()));
    let info = UiStackInfo::default().with_tag_value(form::LABEL, label.to_owned());
    let rect = Rect::from_min_size(ui.next_widget_position(), vec2(width, t.control_height));
    let changed = ui
        .scope_builder(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)).ui_stack_info(info), |ui| {
            segmented(ui, selected, options, Segments { compact: true, ..Default::default() })
        })
        .inner;
    ui.advance_cursor_after_rect(rect);
    changed
}

/// Paints a single line of text centered inside `rect`, clipped to `rect`.
pub fn centred_text(painter: &Painter, rect: Rect, label: &str, font: FontId, ink: Color32) {
    let mut job = LayoutJob::simple(label.to_owned(), font, ink, rect.width());
    job.wrap.max_rows = 1;
    job.halign = Align::Center;
    let line = painter.layout_job(job);
    let middle = rect.center() - line.rect.center().to_vec2();
    painter.with_clip_rect(rect).galley(middle, line, ink);
}

/// Samples a closed clockwise polyline around the rounded perimeter of `rect`.
pub fn rounded_perimeter(rect: Rect, radius: f32) -> Vec<Pos2> {
    let max_radius = (rect.width().min(rect.height()) / 2.0).max(0.0);
    let r = if radius.is_finite() { radius.clamp(0.0, max_radius) } else { 0.0 };
    let inner = rect.shrink(r);
    let corners = [inner.right_top(), inner.right_bottom(), inner.left_bottom(), inner.left_top()];
    let mut points = Vec::with_capacity(4 * (CORNER_STEPS + 1));
    for (quarter, center) in corners.into_iter().enumerate() {
        for step in 0..=CORNER_STEPS {
            let angle = FRAC_PI_2 * (quarter as f32 - 1.0 + step as f32 / CORNER_STEPS as f32);
            let (sin, cos) = angle.sin_cos();
            points.push(pos2(center.x + r * cos, center.y + r * sin));
        }
    }
    points
}
