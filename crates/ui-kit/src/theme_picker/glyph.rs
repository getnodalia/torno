//! The marks of the picker, drawn on a square of 16 units with the middle at the origin.
use crate::checks::paint_check_glyph;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, PartialEq)]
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

/// Points of an arc around `center`, both ends included.
// Drawing coordinates of the glyphs, in pen units.
const BOWL: f32 = 4.0;
const SCREEN: (f32, f32) = (14.0, 9.0);

fn arc(center: Vec2, radius: f32, from: f32, to: f32) -> impl Iterator<Item = Vec2> {
    const STEPS: u8 = 20;
    (0..=STEPS).map(move |step| center + radius * Vec2::angled(from + (to - from) * f32::from(step) / f32::from(STEPS)))
}

/// A square to draw in.
struct Pen<'a> {
    painter: &'a Painter,
    center: Pos2,
    unit: f32,
    ink: Color32,
}

impl Pen<'_> {
    fn stroke(&self) -> Stroke {
        Stroke::new((1.5 * self.unit).max(1.0), self.ink)
    }

    fn line(&self, points: &[(f32, f32)]) {
        let points = points.iter().map(|(x, y)| self.center + self.unit * vec2(*x, *y)).collect();
        self.painter.add(Shape::line(points, self.stroke()));
    }

    /// A shape without holes, filled.
    fn fill(&self, points: impl Iterator<Item = Vec2>) {
        let points = points.map(|at| self.center + self.unit * at).collect();
        self.painter.add(Shape::convex_polygon(points, self.ink, Stroke::NONE));
    }

    fn block(&self, x: f32, y: f32, width: f32, height: f32, ink: Color32) {
        let rect = Rect::from_center_size(self.center + self.unit * vec2(x, y), self.unit * vec2(width, height));
        self.painter.rect_filled(rect, 1.5 * self.unit, ink);
    }
}

impl ThemeGlyph {
    pub(super) fn paint(self, painter: &Painter, rect: Rect, ink: Color32) {
        if !rect.is_finite() || !rect.is_positive() {
            return;
        }
        let pen = Pen { painter, center: rect.center(), unit: rect.size().min_elem() / 16.0, ink };
        match self {
            Self::None => {}
            Self::Sun => {
                painter.circle_filled(pen.center, 3.4 * pen.unit, ink);
                for ray in 0..8_u8 {
                    let (sin, cos) = (f32::from(ray) * TAU / 8.0).sin_cos();
                    pen.line(&[(5.2 * cos, 5.2 * sin), (7.4 * cos, 7.4 * sin)]);
                }
            }
            Self::Moon => {
                // A disc less another up and to the right, cut in strips so that each is convex.
                let outer: Vec<Vec2> = arc(Vec2::ZERO, 7.0, -FRAC_PI_2, -TAU).collect();
                let inner: Vec<Vec2> = arc(Vec2::new(BOWL, -BOWL), 5.0, -PI * 0.85, -PI * 1.65).collect();
                for (rim, bite) in outer.windows(2).zip(inner.windows(2)) {
                    if let ([a, b], [c, d]) = (rim, bite) {
                        pen.fill([*a, *b, *d, *c].into_iter());
                    }
                }
            }
            Self::Contrast => {
                painter.circle_stroke(pen.center, 6.5 * pen.unit, pen.stroke());
                pen.fill(arc(Vec2::ZERO, 6.5, -FRAC_PI_2, FRAC_PI_2));
            }
            Self::Monitor => {
                let screen = Rect::from_center_size(pen.center - vec2(0.0, 1.5 * pen.unit), pen.unit * Vec2::new(SCREEN.0, SCREEN.1));
                painter.rect_stroke(screen, 1.5 * pen.unit, pen.stroke(), StrokeKind::Inside);
                pen.line(&[(0.0, 3.0), (0.0, 6.0)]);
                pen.line(&[(-3.5, 6.0), (3.5, 6.0)]);
            }
            Self::Carousel => {
                let aside = ink.gamma_multiply(0.5);
                pen.block(-6.3, 0.0, 3.0, 8.0, aside);
                pen.block(0.0, 0.0, 6.0, 12.0, ink);
                pen.block(6.3, 0.0, 3.0, 8.0, aside);
            }
            Self::Grid => {
                for (x, y) in [(-3.8, -3.8), (3.8, -3.8), (-3.8, 3.8), (3.8, 3.8)] {
                    pen.block(x, y, 5.6, 5.6, ink);
                }
            }
            Self::Check => paint_check_glyph(painter, rect.expand(pen.unit), false, ink),
            Self::Import => {
                pen.line(&[(0.0, -6.5), (0.0, 2.0)]);
                pen.line(&[(-3.5, -1.5), (0.0, 2.0), (3.5, -1.5)]);
                pen.line(&[(-6.0, 2.5), (-6.0, 6.0), (6.0, 6.0), (6.0, 2.5)]);
            }
            Self::Previous => pen.line(&[(2.2, -5.0), (-2.8, 0.0), (2.2, 5.0)]),
            Self::Next => pen.line(&[(-2.2, -5.0), (2.8, 0.0), (-2.2, 5.0)]),
        }
    }
}
