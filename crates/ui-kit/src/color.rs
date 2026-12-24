//! Fields for a color: a sample that opens a picker. The colors are of the design; those of the
//! interface come from the theme.
mod area;
mod channel;
mod picker;

pub use picker::color_popover;

use crate::form::label;
use crate::swatch::sample_edge;
use crate::{BackingTooltipExt as _, Container, Surface, Text};
use egui::{Color32, CursorIcon, Key, Modifiers, PopupCloseBehavior, Response, Rgba, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;
use torno_ui_text::tr;

type Rgb = [u8; 3];

fn solid(rgb: Rgb) -> Color32 {
    torno_theme::srgb(rgb.map(|channel| f32::from(channel) / 255.0))
}

/// A color as amounts of light, which can go past white up to `maximum`. The sample shows what of
/// it a screen can. What is not edited stays as it is, to the last digit.
pub fn linear_color_field(ui: &mut Ui, rgb: &mut [f64; 3], maximum: f64) -> Response {
    const BRIGHTEST: f64 = 1e6;
    let t = Tokens::get();
    let maximum = if maximum.is_finite() { maximum.clamp(1.0, BRIGHTEST) } else { BRIGHTEST };
    let mut changed = false;
    let mut response = ui
        .horizontal(|ui| {
            let [r, g, b] = rgb.map(|light| if light.is_finite() { light.clamp(0.0, 1.0) as f32 } else { 0.0 });
            let shown = Color32::from(Rgba::from_rgb(r, g, b));
            let mut sample = [shown.r(), shown.g(), shown.b()];
            if color_field(ui, &mut sample).changed() {
                let light = Rgba::from(solid(sample));
                *rgb = [light.r(), light.g(), light.b()].map(f64::from);
                changed = true;
            }
            let width = ((ui.available_width() - 2.0 * t.space_4) / 3.0).max(t.space_16);
            for (channel, light) in rgb.iter_mut().enumerate() {
                ui.push_id(channel, |ui| {
                    ui.set_width(width);
                    changed |= crate::number_field(ui, light, 0.0..=maximum, 0.01, "").changed();
                });
            }
        })
        .response;
    if changed {
        response.mark_changed();
    }
    response
}

/// An opaque color.
pub fn color_field(ui: &mut Ui, rgb: &mut Rgb) -> Response {
    field(ui, rgb, None, false)
}

/// A color and how opaque it is, which the picker takes in its code only.
pub fn color_field_with_opacity(ui: &mut Ui, rgb: &mut Rgb, opacity: &mut f64) -> Response {
    field(ui, rgb, Some(opacity), false)
}

/// The color of several things. When theirs differ `mixed` says so, and to accept the one that
/// shows is a change too.
pub fn mixed_color_field(ui: &mut Ui, rgb: &mut Rgb, opacity: Option<&mut f64>, mixed: Option<&str>) -> Response {
    let response = field(ui, rgb, opacity, mixed.is_some());
    if let Some(mixed) = mixed {
        crate::text(ui, mixed, Text::Note("color:mixed"));
    }
    response
}

fn field(ui: &mut Ui, rgb: &mut Rgb, opacity: Option<&mut f64>, mixed: bool) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(t.control_height + t.space_6, t.control_height), Sense::click());
    ui.painter().rect(rect, t.control_radius, solid(*rgb), sample_edge(), StrokeKind::Inside);
    response.widget_info(|| WidgetInfo::labeled(Role::ColorWell, ui.is_enabled(), tr("color.edit")));
    publish_target(&format!("dialog:color:{}", label(ui)), rect);

    let frame = Container::menu_frame().inner_margin(t.space_12);
    let menu = Container::new(ui.ctx(), Surface::Popup).menu(&response).frame(frame);
    let menu = menu.close_behavior(PopupCloseBehavior::CloseOnClickOutside).width(t.form_card_width + t.space_24 + t.space_12);
    let shown = menu.show(|ui| crate::scope(ui, |ui| picker::show(ui, rgb, opacity, mixed)));
    // The Escape that closed the picker is not for the dialog it is in.
    if shown.is_some() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        response.request_focus();
    }
    let mut response = response.on_hover_cursor(CursorIcon::PointingHand);
    if shown.is_some_and(|shown| shown.inner) {
        response.mark_changed();
    }
    if ui.style().explanation_tooltips { response.backing_on_hover_text(tr("color.edit")) } else { response }
}

#[cfg(test)]
#[path = "color_tests.rs"]
mod tests;
