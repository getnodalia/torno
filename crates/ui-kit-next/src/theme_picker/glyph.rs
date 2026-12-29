// SPDX-License-Identifier: MIT OR Apache-2.0
//! Vector glyphs drawn inside theme picker segments, cards, slots, and browser paging buttons.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

use crate::checks;

/// Vector glyph variants for theme picker controls.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemeGlyph {
    None,
    Sun,
    Moon,
    Contrast,
    Monitor,
    Carousel,
    Grid,
    Check,
    Import,
    Previous,
    Next,
}

impl ThemeGlyph {
    /// Paints this glyph centered inside `rect` on a normalized 16×16 coordinate grid.
    pub(crate) fn paint(self, painter: &Painter, rect: Rect, ink: Color32) {
        if !rect.is_finite() || !rect.is_positive() {
            return;
        }
        let center = rect.center();
        let unit = rect.size().min_elem() / 16.0;
        let pt = |x: f32, y: f32| center + vec2(x * unit, y * unit);
        let stroke = Stroke::new((1.5 * unit).max(1.0), ink);
        let block = |x: f32, y: f32, w: f32, h: f32, fill: Color32| {
            painter.rect_filled(Rect::from_center_size(pt(x, y), vec2(w * unit, h * unit)), 1.5 * unit, fill);
        };

        match self {
            Self::None => {}
            Self::Sun => {
                painter.circle_filled(center, 3.4 * unit, ink);
                for ray in 0..8 {
                    let angle = ray as f32 * TAU / 8.0;
                    let (sin, cos) = angle.sin_cos();
                    painter.line_segment([pt(5.2 * cos, 5.2 * sin), pt(7.4 * cos, 7.4 * sin)], stroke);
                }
            }
            Self::Moon => {
                const STEPS: usize = 20;
                let outer = |step: usize| {
                    let t = step as f32 / STEPS as f32;
                    let angle = -FRAC_PI_2 + (-TAU + FRAC_PI_2) * t;
                    let (sin, cos) = angle.sin_cos();
                    pt(7.0 * cos, 7.0 * sin)
                };
                let inner = |step: usize| {
                    let t = step as f32 / STEPS as f32;
                    let angle = -PI * 0.85 + (-PI * 1.65 - (-PI * 0.85)) * t;
                    let (sin, cos) = angle.sin_cos();
                    pt(4.0 + 5.0 * cos, -4.0 + 5.0 * sin)
                };
                for step in 0..STEPS {
                    let quad = vec![outer(step), outer(step + 1), inner(step + 1), inner(step)];
                    painter.add(Shape::convex_polygon(quad, ink, Stroke::NONE));
                }
            }
            Self::Contrast => {
                painter.circle_stroke(center, 6.5 * unit, stroke);
                const STEPS: usize = 20;
                let mut half: Vec<Pos2> = Vec::with_capacity(STEPS + 1);
                for step in 0..=STEPS {
                    let angle = -FRAC_PI_2 + PI * step as f32 / STEPS as f32;
                    let (sin, cos) = angle.sin_cos();
                    half.push(pt(6.5 * cos, 6.5 * sin));
                }
                painter.add(Shape::convex_polygon(half, ink, Stroke::NONE));
            }
            Self::Monitor => {
                let screen = Rect::from_center_size(pt(0.0, -1.5), vec2(14.0 * unit, 9.0 * unit));
                painter.rect_stroke(screen, 1.5 * unit, stroke, StrokeKind::Inside);
                painter.line_segment([pt(0.0, 3.0), pt(0.0, 6.0)], stroke);
                painter.line_segment([pt(-3.5, 6.0), pt(3.5, 6.0)], stroke);
            }
            Self::Carousel => {
                let side = ink.gamma_multiply(0.5);
                block(-6.3, 0.0, 3.0, 8.0, side);
                block(6.3, 0.0, 3.0, 8.0, side);
                block(0.0, 0.0, 6.0, 12.0, ink);
            }
            Self::Grid => {
                for (x, y) in [(-3.8, -3.8), (3.8, -3.8), (-3.8, 3.8), (3.8, 3.8)] {
                    block(x, y, 5.6, 5.6, ink);
                }
            }
            Self::Check => {
                checks::paint_check_glyph(painter, rect.expand(unit), false, ink);
            }
            Self::Import => {
                painter.line_segment([pt(0.0, -6.5), pt(0.0, 2.0)], stroke);
                painter.add(Shape::line(vec![pt(-3.5, -1.5), pt(0.0, 2.0), pt(3.5, -1.5)], stroke));
                painter.add(Shape::line(vec![pt(-6.0, 2.5), pt(-6.0, 6.0), pt(6.0, 6.0), pt(6.0, 2.5)], stroke));
            }
            Self::Previous => {
                painter.add(Shape::line(vec![pt(2.2, -5.0), pt(-2.8, 0.0), pt(2.2, 5.0)], stroke));
            }
            Self::Next => {
                painter.add(Shape::line(vec![pt(-2.2, -5.0), pt(2.8, 0.0), pt(-2.2, 5.0)], stroke));
            }
        }
    }
}
