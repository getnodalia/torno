// SPDX-License-Identifier: MIT OR Apache-2.0
//! Borders, bevels, separators and shadows drawn from the tokens.

use egui::{Color32, CornerRadius, Key, Painter, Pos2, Rangef, Rect, Response, Stroke, StrokeKind, Ui, pos2};
use nodalia_theme::{border_width, for_egui};

use crate::color::{contrast_ratio, luminance};
use crate::{BorderRole, Tokens, ndl};

/// The most dots one dotted separator is drawn with.
const MAX_DOTS: f32 = 2000.0;
/// Below this contrast against the panel the built-in control outline is left out.
const VISIBLE_LINE: f64 = 3.0;
/// A panel darker than this takes the shadow of the dark palette.
const DARK_PANEL_LUMINANCE: f64 = 0.18;

fn hairline(colour: Color32) -> Stroke {
    Stroke::new(border_width::THIN, colour)
}

impl Tokens {
    /// The fill of a text input.
    pub fn input_fill(&self) -> Color32 {
        if self.borders.bevel.is_some() { self.field } else { self.control_fill }
    }

    /// The sunken edge of an input, in themes with a bevel.
    pub fn input_bevel(&self, ui: &Ui, response: &Response) {
        if let Some(bevel) = self.borders.bevel {
            bevel.paint(ui.painter(), response.rect.shrink(border_width::THIN), self.control_radius, true, response.enabled());
        }
    }

    /// The edge of a button in themes with a bevel: sunken while selected or pressed.
    pub fn button_bevel(&self, ui: &Ui, response: &Response, selected: bool) {
        if let Some(bevel) = self.borders.bevel {
            let held = response.is_pointer_button_down_on()
                || (response.has_focus() && ui.input(|input| input.key_down(Key::Space) || input.key_down(Key::Enter)));
            let pressed = response.enabled() && held;
            bevel.paint(ui.painter(), response.rect, self.control_radius, selected || pressed, response.enabled());
        }
    }

    pub fn primary_border(&self, color: Color32) -> Stroke {
        self.borders.stroke(BorderRole::Primary, hairline(color))
    }

    pub fn tertiary_border(&self, color: Color32) -> Stroke {
        self.borders.stroke(BorderRole::Tertiary, hairline(color))
    }

    /// The outline of a control; none for the quiet built-in one, so controls stay flat.
    pub fn control_border_stroke(&self, color: Color32) -> Stroke {
        if self.borders.control.is_none() && color == self.control_border && contrast_ratio(color, self.panel) < VISIBLE_LINE {
            return Stroke::NONE;
        }
        self.borders.stroke(BorderRole::Control, hairline(color))
    }

    /// A secondary separator, dotted if the theme says so.
    pub fn secondary_line(&self, painter: &Painter, points: [Pos2; 2], color: Color32) {
        let stroke = self.borders.stroke(BorderRole::Secondary, hairline(color));
        if !self.borders.secondary_dotted {
            painter.line_segment(points, stroke);
            return;
        }
        let [from, to] = points;
        let along = to - from;
        let length = along.length();
        if !stroke.width.is_finite() || stroke.width <= 0.0 || !from.is_finite() || !length.is_finite() {
            return;
        }
        let step = (stroke.width * 3.0).max(length / MAX_DOTS);
        let direction = along.normalized();
        let count = (length / step).floor().min(MAX_DOTS) as u16;
        for dot in 0..=count {
            painter.circle_filled(from + direction * (f32::from(dot) * step), stroke.width / 2.0, stroke.color);
        }
    }

    pub fn secondary_hline(&self, painter: &Painter, x_range: impl Into<Rangef>, y: f32, color: Color32) {
        let x = x_range.into();
        self.secondary_line(painter, [pos2(x.min, y), pos2(x.max, y)], color);
    }

    pub fn secondary_vline(&self, painter: &Painter, x: f32, y_range: impl Into<Rangef>, color: Color32) {
        let y = y_range.into();
        self.secondary_line(painter, [pos2(x, y.min), pos2(x, y.max)], color);
    }

    /// A filled container with its border inside, raised in themes with a bevel.
    pub fn container_rect(&self, painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, fill: Color32, color: Color32) {
        let radius = radius.into();
        let stroke = self.borders.stroke(BorderRole::Container, hairline(color));
        painter.rect(rect, radius, fill, stroke, StrokeKind::Inside);
        if let Some(bevel) = self.borders.bevel {
            bevel.paint(painter, rect, radius, false, true);
        }
    }

    /// The radius of a ring `outset` around a corner of `radius`; square corners stay square.
    pub fn outset_radius(radius: f32, outset: f32) -> f32 {
        if radius > 0.0 { radius + outset } else { 0.0 }
    }

    /// The soft shadow of floating shell surfaces: NDL's overlay elevation at half its size, so
    /// it stays beside small floating controls and does not spill out of what holds them.
    pub fn shell_shadow(self) -> egui::Shadow {
        let shadow = ndl::palette(luminance(self.panel) < DARK_PANEL_LUMINANCE).elevation_overlay;
        egui::Shadow {
            offset: [(shadow.offset_x / 2.0) as i8, (shadow.offset_y / 2.0) as i8],
            blur: (shadow.blur / 2.0) as u8,
            spread: (shadow.spread / 2.0).max(0.0) as u8,
            color: for_egui::color(shadow.color),
        }
    }
}
