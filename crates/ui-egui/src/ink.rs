// SPDX-License-Identifier: MIT OR Apache-2.0
//! The colours, sizes and type of Torno's interface, read from the NDL Engineering palette
//! (`torno_theme::ndl`) and NDL's scale. Every bar, tree and dialog drawn in this crate reads an
//! [`Ink`]; there is no other source of interface colour. Borders are plain one-pixel strokes,
//! NDL has no bevels or dotted rules.

use egui::{Color32, CornerRadius, Painter, Pos2, Stroke, emath::Rangef, pos2};
use nodalia_theme::{Palette, Rgba, engineering::layout, engineering::size};

fn c(c: Rgba) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// NDL's interface for the theme in use now.
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub text: Color32,
    pub text_dim: Color32,
    pub icon: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub hover: Color32,
    pub selected_bg: Color32,
    pub selected_ink: Color32,
    pub panel: Color32,
    pub panel_header: Color32,
    pub border: Color32,
    pub field: Color32,
    pub timeline: Color32,
    pub timeline_item: Color32,
    pub control_border: Color32,
    pub dialog_bg: Color32,
    pub dialog_body: Color32,
    pub dialog_rule: Color32,
    pub dialog_border: Color32,
    pub dialog_label: Color32,
    pub form_ink: Color32,
    pub form_dim: Color32,
    pub form_primary: Color32,
    pub form_error: Color32,
    pub form_error_fill: Color32,
    pub warning_fill: Color32,
    pub nav_hover: Color32,
    pub nav_press: Color32,
    pub nav_dim: Color32,
    pub nav_field: Color32,
    pub nav_tip: Color32,
    pub nav_tip_ink: Color32,
    pub nav_tip_key_border: Color32,
    /// The 3D view's flat background and its grid.
    pub viewport: Color32,
    pub grid: Color32,
    pub grid_major: Color32,
    pub space_2: f32,
    pub space_3: f32,
    pub space_4: f32,
    pub space_6: f32,
    pub space_8: f32,
    pub space_10: f32,
    pub space_12: f32,
    pub space_14: f32,
    pub space_16: f32,
    pub space_24: f32,
    pub radius_sm: u8,
    pub radius_lg: u8,
    pub control_radius: u8,
    pub control_height: f32,
    pub font_small: f32,
    pub font_label: f32,
    pub font_body: f32,
    pub font_heading: f32,
    pub form_label_width: f32,
    pub form_header_height: f32,
    pub form_close_size: f32,
    pub form_section_icon_size: f32,
}

impl Ink {
    /// The ink of the current theme.
    pub fn get() -> Ink {
        Ink::of(&torno_theme::ndl::palette(torno_theme::is_dark()))
    }

    /// The ink of `p`.
    pub fn of(p: &Palette) -> Ink {
        let [viewport, grid, grid_major] = torno_theme::ndl::viewport(torno_theme::is_dark());
        Ink {
            text: c(p.text_primary),
            text_dim: c(p.text_secondary),
            icon: c(p.text_secondary),
            accent: c(p.accent_default),
            on_accent: c(p.text_on_accent),
            hover: c(p.control_bg_hover),
            selected_bg: c(p.selection_bg),
            selected_ink: c(p.accent_text),
            panel: c(p.surface_panel),
            panel_header: c(p.surface_raised),
            border: c(p.border_subtle),
            field: c(p.control_field_bg),
            timeline: c(p.surface_panel),
            timeline_item: c(p.control_bg),
            control_border: c(p.border_default),
            dialog_bg: c(p.surface_overlay),
            dialog_body: c(p.surface_overlay),
            dialog_rule: c(p.border_subtle),
            dialog_border: c(p.border_subtle),
            dialog_label: c(p.text_secondary),
            form_ink: c(p.text_primary),
            form_dim: c(p.text_secondary),
            form_primary: c(p.accent_text),
            form_error: c(p.status_danger_fg),
            form_error_fill: c(p.status_danger_bg),
            warning_fill: c(p.status_warning_bg),
            nav_hover: c(p.control_bg_hover),
            nav_press: c(p.control_bg_pressed),
            nav_dim: c(p.text_tertiary),
            nav_field: c(p.control_field_bg),
            nav_tip: c(p.surface_inverse),
            nav_tip_ink: c(p.text_inverse),
            nav_tip_key_border: Color32::from_rgba_unmultiplied(128, 140, 160, 153),
            viewport,
            grid,
            grid_major,
            space_2: 2.0,
            space_3: 3.0,
            space_4: 4.0,
            space_6: 6.0,
            space_8: 8.0,
            space_10: 10.0,
            space_12: 12.0,
            space_14: 14.0,
            space_16: 16.0,
            space_24: 24.0,
            radius_sm: layout::ROW_RADIUS as u8,
            radius_lg: 8,
            control_radius: 6,
            control_height: 28.0,
            font_small: size::CAPTION,
            font_label: size::BODY,
            font_body: size::BODY,
            font_heading: 14.0,
            form_label_width: 70.0,
            form_header_height: 40.0,
            form_close_size: 26.0,
            form_section_icon_size: 11.0,
        }
    }

    /// A rule between sections.
    pub fn secondary_hline(&self, painter: &Painter, range: impl Into<Rangef>, y: f32, color: Color32) {
        let range = range.into();
        painter.line_segment([pos2(range.min, y), pos2(range.max, y)], Stroke::new(1.0, color));
    }

    /// A rule across a section.
    pub fn secondary_vline(&self, painter: &Painter, x: f32, range: impl Into<Rangef>, color: Color32) {
        let range = range.into();
        painter.line_segment([pos2(x, range.min), pos2(x, range.max)], Stroke::new(1.0, color));
    }

    /// The outline of a field or control.
    pub fn control_border_stroke(&self, color: Color32) -> Stroke {
        Stroke::new(1.0, color)
    }

    /// A one-pixel rule between two points.
    pub fn secondary_line(&self, painter: &Painter, points: [Pos2; 2], color: Color32) {
        painter.line_segment(points, Stroke::new(1.0, color));
    }

    /// `preferred` on `fill` when it reads (contrast at least `floor`), else the clearer of the
    /// selection ink and the form ink.
    pub fn ink_on(&self, fill: Color32, preferred: Color32, floor: f64) -> Color32 {
        use torno_theme::contrast_ratio;
        if contrast_ratio(preferred, fill) >= floor {
            return preferred;
        }
        if contrast_ratio(self.selected_ink, fill) >= contrast_ratio(self.form_ink, fill) { self.selected_ink } else { self.form_ink }
    }

    /// `radius_sm` as a corner radius.
    pub fn radius(&self) -> CornerRadius {
        CornerRadius::same(self.radius_sm)
    }
}
