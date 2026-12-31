// SPDX-License-Identifier: MIT OR Apache-2.0
//! Colour fields: a swatch that opens the picker, and linear light values.

mod picker;

use egui::{Color32, Id, PopupCloseBehavior, Response, Rgba, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

pub use picker::color_popover;

use crate::container::value_hosts::{self, Menu};
use crate::{BackingTooltipExt as _, fields, style, widget};

/// sRGB.
pub type Rgb = [u8; 3];

/// The largest `maximum` of [`linear_color_field`].
const LARGEST_LINEAR: f64 = 1e6;

/// A sample with a hairline edge.
fn swatch(ui: &mut Ui, color: Color32, sense: Sense) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(t.control_height + t.space_6, t.control_height), sense);
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        let edge = Stroke::new(style::LINE, t.form_ink.gamma_multiply(style::SWATCH_EDGE));
        ui.painter().rect(rect, radius, color, edge, StrokeKind::Inside);
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
    }
    response
}

/// Linear light values from 0 to `maximum`: a sample and three numbers. Untouched values keep
/// every bit.
pub fn linear_color_field(ui: &mut Ui, rgb: &mut [f64; 3], maximum: f64) -> Response {
    let maximum = if maximum.is_finite() { maximum.clamp(1.0, LARGEST_LINEAR) } else { LARGEST_LINEAR };
    let row = ui.horizontal(|ui| {
        let [r, g, b] = rgb.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) as f32 } else { 0.0 });
        let mut out = swatch(ui, Color32::from(Rgba::from_rgb(r, g, b)), Sense::hover());
        let gap = ui.spacing().item_spacing.x;
        let width = crate::dimension((widget::available(ui).min(ui.spacing().text_edit_width * 2.0) - 2.0 * gap) / 3.0);
        for value in rgb.iter_mut() {
            let mut edited = *value;
            let field =
                egui::DragValue::new(&mut edited).speed(0.01).range(0.0..=maximum).clamp_existing_to_range(false).custom_parser(fields::parse_number);
            let response = fields::drag_box(ui, width, field);
            if response.changed() {
                *value = edited;
            }
            out |= response;
        }
        out
    });
    row.inner
}

fn field(ui: &mut Ui, rgb: &mut Rgb, opacity: Option<&mut f64>, mixed: bool) -> Response {
    let t = Tokens::get();
    let [r, g, b] = *rgb;
    let mut response = widget::hand(swatch(ui, Color32::from_rgb(r, g, b), Sense::click()));
    let words = torno_ui_text::tr("color.edit");
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::ColorWell, enabled, words));
    if ui.is_visible() {
        let name = format!("dialog:color:{}", widget::row_label(ui));
        publish_rect(&name, response.rect);
        publish_handle(&name, response.rect.center());
    }
    let popup: Id = response.id.with("picker");
    let menu = Menu {
        behaviour: PopupCloseBehavior::CloseOnClickOutside,
        width: Some(t.form_card_width + t.space_24 + t.space_12),
        margin: Some(t.space_12),
        ..Menu::panel(popup)
    };
    let changed = value_hosts::menu(&response, menu, |ui| picker::picker(ui, popup, rgb, opacity, mixed));
    if !value_hosts::is_open(ui.ctx(), popup) {
        picker::forget(ui.ctx(), popup);
    }
    if changed == Some(true) {
        response.mark_changed();
    }
    let out = response.clone();
    response.on_backed_text(words);
    out
}

/// A swatch that opens the picker.
pub fn color_field(ui: &mut Ui, rgb: &mut Rgb) -> Response {
    field(ui, rgb, None, false)
}

/// A [`color_field`] whose eight digit codes also set the opacity.
pub fn color_field_with_opacity(ui: &mut Ui, rgb: &mut Rgb, opacity: &mut f64) -> Response {
    field(ui, rgb, Some(opacity), false)
}

/// A colour field over several things. While `mixed` says they differ, it is shown under the
/// field, and taking the colour shown also counts as a change.
pub fn mixed_color_field(ui: &mut Ui, rgb: &mut Rgb, opacity: Option<&mut f64>, mixed: Option<&str>) -> Response {
    ui.vertical(|ui| {
        let response = field(ui, rgb, opacity, mixed.is_some());
        if let Some(note) = mixed.filter(|note| !note.is_empty()) {
            let t = Tokens::get();
            let words = egui::RichText::new(torno_ui_text::tr_label(note)).size(t.font_small).color(t.form_dim);
            let shown = ui.add(egui::Label::new(words).wrap());
            if ui.is_visible() {
                torno_ui_registry::publish_rect("dialog:note:color:mixed", shown.rect);
            }
        }
        response
    })
    .inner
}
