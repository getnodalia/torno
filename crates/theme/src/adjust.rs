// SPDX-License-Identifier: MIT OR Apache-2.0
//! The adjustments theme files ask for, which must never cost readability.

use egui::Color32;

use crate::Tokens;
use crate::color::{composite, contrast_ratio};
use crate::panel::{TEXT_CONTRAST, lowest_readable};

/// The range of the panel opacity option, in percent.
const OPACITY: (f32, f32) = (40.0, 100.0);
/// The range of the surface brightness option, in percent.
const BRIGHTNESS: (f32, f32) = (60.0, 120.0);

/// Whether `ink` reads on `surface` both over black and over white.
fn reads(ink: Color32, surface: Color32) -> bool {
    [Color32::BLACK, Color32::WHITE].into_iter().all(|behind| {
        let ground = composite(surface, behind);
        contrast_ratio(composite(ink, ground), ground) >= TEXT_CONTRAST
    })
}

/// `surface` with `rgb`, made as opaque as `inks` need from `floor` up; `None` if even opaque fails.
fn opaque_enough(rgb: [u8; 3], floor: u8, inks: &[Color32]) -> Option<Color32> {
    lowest_readable(rgb, floor, |surface| inks.iter().all(|ink| reads(*ink, surface)))
}

fn solid([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Tokens {
    /// Raises the panel's alpha until its text reads over anything.
    pub fn protect_tab_panel(&mut self) {
        let inks = [self.text, self.text_dim, self.form_ink, self.dialog_label];
        if inks.iter().all(|ink| reads(*ink, self.panel)) {
            return;
        }
        let [r, g, b, a] = self.panel.to_srgba_unmultiplied();
        self.panel = opaque_enough([r, g, b], a, &inks).unwrap_or_else(|| solid([r, g, b]));
    }

    /// Makes panels and dialogs translucent, to `percent` (40 to 100) of their alpha, as far as
    /// their text stays readable.
    pub fn apply_panel_opacity(&mut self, percent: f32) {
        if !percent.is_finite() || percent >= OPACITY.1 {
            return;
        }
        let share = percent.max(OPACITY.0) / 100.0;
        let all = [self.text, self.form_ink, self.dialog_label, self.text_dim, self.form_dim];
        let main = [self.text, self.form_ink, self.dialog_label];
        let thin = |surface: &mut Color32, preferred: &[Color32], essential: &[Color32]| {
            let [r, g, b, a] = surface.to_srgba_unmultiplied();
            let target = (f32::from(a) * share).round() as u8;
            // Keeping the quieter inks is not worth a fully opaque surface.
            *surface = opaque_enough([r, g, b], target, preferred)
                .filter(|raised| raised.a() < u8::MAX)
                .or_else(|| opaque_enough([r, g, b], target, essential))
                .unwrap_or_else(|| solid([r, g, b]));
        };
        for surface in [
            &mut self.panel,
            &mut self.panel_header,
            &mut self.toolbar,
            &mut self.timeline,
            &mut self.dialog_bg,
            &mut self.dialog_body,
            &mut self.dialog_footer,
            &mut self.overlay,
        ] {
            thin(surface, &all, &main);
        }
        let tip = [self.nav_tip_ink];
        thin(&mut self.nav_tip, &tip, &tip);
    }

    /// Scales the brightness of surfaces and lines to `percent` (60 to 120); inks stay.
    pub fn apply_surface_brightness(&mut self, percent: f32) {
        if !percent.is_finite() || percent == 100.0 {
            return;
        }
        let factor = percent.clamp(BRIGHTNESS.0, BRIGHTNESS.1) / 100.0;
        let scale = |colour: &mut Color32| {
            if colour.a() == 0 {
                return;
            }
            let [r, g, b, a] = colour.to_srgba_unmultiplied();
            let [r, g, b] = [r, g, b].map(|channel| (f32::from(channel) * factor).round().clamp(0.0, 255.0) as u8);
            *colour = Color32::from_rgba_unmultiplied(r, g, b, a);
        };
        for surface in [
            &mut self.panel,
            &mut self.panel_header,
            &mut self.toolbar,
            &mut self.timeline,
            &mut self.timeline_item,
            &mut self.dialog_bg,
            &mut self.dialog_body,
            &mut self.dialog_footer,
            &mut self.overlay,
            &mut self.field,
            &mut self.control_fill,
            &mut self.app_bar,
            &mut self.app_bar_tab_active,
            &mut self.nav_tip,
            &mut self.nav_field,
            &mut self.nav_viewport,
            &mut self.glyph_bg,
            &mut self.navigator_face,
            &mut self.viewport_top,
            &mut self.viewport_bottom,
            &mut self.grid,
            &mut self.grid_major,
            &mut self.border,
            &mut self.dialog_border,
            &mut self.dialog_rule,
            &mut self.control_border,
            &mut self.app_bar_separator,
            &mut self.nav_tip_key_border,
            &mut self.navigator_border,
            &mut self.file_background,
        ] {
            scale(surface);
        }
        let lines = &mut self.borders;
        let inset = lines.primary_inset.as_mut().map(|inset| &mut inset.stroke);
        for line in [&mut lines.primary, &mut lines.secondary, &mut lines.tertiary, &mut lines.container, &mut lines.control]
            .into_iter()
            .filter_map(Option::as_mut)
            .chain(inset)
        {
            scale(&mut line.color);
        }
    }
}
