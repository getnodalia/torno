// SPDX-License-Identifier: MIT OR Apache-2.0
//! The pictures on the Preferences pages. Each is drawn by code from Torno's own subject, a part
//! turned on a lathe, in the colours of the NDL palette ([`Ink`]): grey faces with a text-coloured
//! outline for the part, the accent for what the preference changes.
//!
//! A picture is composed on a 120 x 64 sheet centred in the room it is given; its ground fills
//! the room. Any rectangle is safe to paint into.
use crate::ink::Ink;
use egui::emath::GuiRounding as _;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};
use torno_theme::Tokens;

/// Type drawn smaller than this cannot be laid out.
const SMALLEST_TYPE: f32 = 1.0;

const SHEET: Vec2 = Vec2::new(120.0, 64.0);
/// The longest side drawn into, so that a broken layout cannot ask for a huge picture.
const LONGEST: f32 = 4096.0;
/// Height of a circle lying on the ground over its width.
const TILT: f32 = 0.42;

/// One picture being drawn, in sheet units.
struct Sheet {
    p: Painter,
    origin: Pos2,
    scale: f32,
    ink: Ink,
}

impl Sheet {
    fn new(p: &Painter, rect: Rect) -> Option<Sheet> {
        let sheet = Sheet::clear(p, rect)?;
        sheet.p.rect_filled(rect, 0.0, sheet.ink.viewport);
        Some(sheet)
    }

    /// A sheet with no ground of its own.
    fn clear(p: &Painter, rect: Rect) -> Option<Sheet> {
        let size = rect.size();
        if !rect.is_finite() || !size.is_finite() || size.min_elem() < 1.0 || size.max_elem() > LONGEST {
            return None;
        }
        let scale = (size.x / SHEET.x).min(size.y / SHEET.y);
        Some(Sheet { p: p.with_clip_rect(rect.intersect(p.clip_rect())), origin: rect.center() - SHEET * scale / 2.0, scale, ink: Ink::get() })
    }

    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn pen(&self, width: f32, colour: Color32) -> Stroke {
        Stroke::new((width * self.scale).max(0.75), colour)
    }

    /// The part's outline.
    fn outline(&self) -> Stroke {
        self.pen(1.1, self.ink.text.gamma_multiply(0.85))
    }

    /// A face of the part: 0 is the lit top, higher shades turn away from the light.
    fn face(&self, shade: f32) -> Color32 {
        self.ink.viewport.lerp_to_gamma(self.ink.text, 0.10 + 0.13 * shade)
    }

    fn quiet(&self) -> Color32 {
        self.ink.text_dim.gamma_multiply(0.55)
    }

    fn line(&self, points: &[(f32, f32)], stroke: Stroke) {
        self.p.add(Shape::line(points.iter().map(|&(x, y)| self.at(x, y)).collect(), stroke));
    }

    fn dashes(&self, points: &[(f32, f32)], stroke: Stroke) {
        let points: Vec<Pos2> = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p.extend(Shape::dashed_line(&points, stroke, 3.0 * self.scale, 2.4 * self.scale));
    }

    /// A filled convex outline.
    fn area(&self, points: &[(f32, f32)], fill: Color32, stroke: Stroke) {
        self.p.add(Shape::convex_polygon(points.iter().map(|&(x, y)| self.at(x, y)).collect(), fill, stroke));
    }

    fn dot(&self, x: f32, y: f32, radius: f32, fill: Color32) {
        self.p.circle_filled(self.at(x, y), radius * self.scale, fill);
    }

    /// A picked point: filled, with the ground showing around it.
    fn pip(&self, x: f32, y: f32, radius: f32, fill: Color32) {
        self.dot(x, y, radius + 1.2, self.ink.viewport);
        self.dot(x, y, radius, fill);
    }

    fn arrow(&self, from: (f32, f32), to: (f32, f32), stroke: Stroke) {
        let along = vec2(to.0 - from.0, to.1 - from.1);
        if along.length() < 0.01 {
            return;
        }
        let along = along.normalized();
        let across = vec2(-along.y, along.x);
        let neck = vec2(to.0, to.1) - along * 4.6;
        self.line(&[from, (neck.x, neck.y)], stroke);
        let (a, b) = (neck + across * 2.2, neck - across * 2.2);
        self.area(&[to, (a.x, a.y), (b.x, b.y)], stroke.color, Stroke::NONE);
    }

    fn words(&self, x: f32, y: f32, size: f32, text: &str, colour: Color32) {
        self.p.text(self.at(x, y), Align2::CENTER_CENTER, text, FontId::proportional((size * self.scale).max(SMALLEST_TYPE)), colour);
    }

    fn tag(&self, x: f32, y: f32, w: f32, text: &str, colour: Color32) {
        let r = Rect::from_center_size(self.at(x, y), vec2(w, 11.0) * self.scale);
        self.p.rect(r, 3.0 * self.scale, self.ink.panel, self.pen(0.9, colour), StrokeKind::Inside);
        self.words(x, y, 7.0, text, self.ink.text);
    }

    fn cursor(&self, x: f32, y: f32) {
        let k = 1.0;
        let halo = self.pen(1.2, self.ink.viewport);
        let ink = self.ink.text;
        self.area(&[(x + 2.6 * k, y + 8.0 * k), (x + 4.8 * k, y + 7.0 * k), (x + 7.6 * k, y + 12.6 * k), (x + 5.4 * k, y + 13.7 * k)], ink, halo);
        self.area(&[(x, y), (x + 9.0 * k, y + 8.2 * k), (x, y + 11.6 * k)], ink, halo);
    }

    /// Points of an ellipse arc, angles in radians clockwise from the right.
    fn arc(c: (f32, f32), rx: f32, ry: f32, from: f32, to: f32, steps: usize) -> Vec<(f32, f32)> {
        let steps = steps.max(1);
        (0..=steps)
            .map(|i| {
                let a = from + (to - from) * i as f32 / steps as f32;
                (c.0 + rx * a.cos(), c.1 + ry * a.sin())
            })
            .collect()
    }

    /// A standing cylinder whose foot is centred on `foot`.
    fn drum(&self, foot: (f32, f32), radius: f32, height: f32, stroke: Stroke) {
        let ry = radius * TILT;
        let top = (foot.0, foot.1 - height);
        // Three bands of shade across the wall, darkest on the right.
        for (i, shade) in [(0, 1.0), (1, 1.7), (2, 2.6)] {
            let (a, b) = (PI - PI * i as f32 / 3.0, PI - PI * (i + 1) as f32 / 3.0);
            let mut wall = Sheet::arc(foot, radius, ry, a, b, 8);
            wall.extend(Sheet::arc(top, radius, ry, b, a, 8));
            // The band's upper edge is concave, so it is filled as quads.
            for j in 0..8 {
                if let (Some(&p0), Some(&p1), Some(&q1), Some(&q0)) = (wall.get(j), wall.get(j + 1), wall.get(16 - j), wall.get(17 - j)) {
                    self.area(&[p0, p1, q1, q0], self.face(shade), Stroke::new(0.4, self.face(shade)));
                }
            }
        }
        self.line(&Sheet::arc(foot, radius, ry, 0.0, PI, 24), stroke);
        self.line(&[(foot.0 - radius, foot.1), (foot.0 - radius, top.1)], stroke);
        self.line(&[(foot.0 + radius, foot.1), (foot.0 + radius, top.1)], stroke);
        self.disc(top, radius, self.face(0.0), stroke);
    }

    fn disc(&self, c: (f32, f32), radius: f32, fill: Color32, stroke: Stroke) {
        let mut rim = Sheet::arc(c, radius, radius * TILT, 0.0, TAU, 40);
        rim.pop();
        self.area(&rim, fill, stroke);
    }

    /// The subject: a flange with a boss and a bore, its foot centred on `(x, y)`.
    fn part(&self, x: f32, y: f32, size: f32) {
        let stroke = self.outline();
        self.drum((x, y), 20.0 * size, 7.0 * size, stroke);
        self.drum((x, y - 7.0 * size), 10.5 * size, 11.0 * size, stroke);
        self.disc((x, y - 18.0 * size), 5.0 * size, self.face(3.4), stroke);
    }

    /// A flat soft shade under the part.
    fn shade(&self, x: f32, y: f32, radius: f32, strength: f32) {
        for i in 0..5 {
            let grow = 1.0 - i as f32 * 0.09;
            let black = Color32::from_black_alpha((strength * 255.0 / 5.0).clamp(0.0, 255.0) as u8);
            self.disc((x, y), radius * grow, black, Stroke::NONE);
        }
    }

    /// A miniature window's rounded box.
    fn pane(&self, x: f32, y: f32, w: f32, h: f32, fill: Color32) -> Rect {
        let r = Rect::from_min_max(self.at(x, y), self.at(x + w, y + h));
        self.p.rect(r, 2.5 * self.scale, fill, self.pen(0.7, self.ink.border), StrokeKind::Inside);
        r
    }
}

/// `draw` on a grounded sheet, if `rect` can hold one.
fn on_sheet(p: &Painter, rect: Rect, draw: impl FnOnce(&Sheet)) {
    if let Some(sheet) = Sheet::new(p, rect) {
        draw(&sheet);
    }
}

// Graphics.

/// The turned part's end face as the mesh of a display quality draws it, over its true circle.
pub(crate) fn facets(p: &Painter, rect: Rect, segments: usize) {
    on_sheet(p, rect, |s| {
        let n = segments.clamp(3, 128);
        let (c, r) = ((60.0, 32.0), 25.0);
        let mut rim = Sheet::arc(c, r, r, -PI / 2.0, TAU - PI / 2.0, n);
        // Triangles to the centre, faint, then the rim itself as one closed path.
        if let Some(points) = rim.get(..n) {
            s.area(points, s.ink.accent.gamma_multiply(0.14), Stroke::NONE);
            for &point in points {
                s.line(&[c, point], s.pen(0.5, s.ink.accent.gamma_multiply(0.45)));
            }
        }
        if let Some(&first) = rim.first()
            && let Some(last) = rim.last_mut()
        {
            *last = first;
        }
        s.line(&rim, s.pen(1.5, s.ink.accent));
        s.dot(c.0, c.1, 1.6, s.ink.accent);
    });
}

/// The rim of a disc under a magnifier, with `samples` rows and columns of samples in each pixel.
pub(crate) fn edge_samples(p: &Painter, rect: Rect, samples: u32) {
    on_sheet(p, rect, |s| {
        let (cell, n) = (8.0, samples.clamp(1, 8));
        let inside = |x: f32, y: f32| (x - 34.0).powi(2) + (y - 74.0).powi(2) < 56.0_f32.powi(2);
        for row in 0..8 {
            for column in 0..15 {
                let (x, y) = (column as f32 * cell, row as f32 * cell);
                let hits = (0..n * n)
                    .filter(|i| {
                        let (sx, sy) = (i % n, i / n);
                        inside(x + (sx as f32 + 0.5) / n as f32 * cell, y + (sy as f32 + 0.5) / n as f32 * cell)
                    })
                    .count();
                if hits > 0 {
                    let share = hits as f32 / (n * n) as f32;
                    // Whole screen pixels, so neighbouring cells meet without a seam.
                    let r = Rect::from_min_max(s.at(x, y), s.at(x + cell, y + cell));
                    s.p.rect_filled(r.round_to_pixels(s.p.pixels_per_point()), 0.0, s.ink.viewport.lerp_to_gamma(s.ink.accent, share * 0.85));
                }
            }
        }
    });
}

pub(crate) fn contact_shading(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.shade(60.0, 49.0, 32.0, 0.42);
        s.part(60.0, 46.0, 1.1);
        // The crease between flange and boss is what the shading darkens.
        s.line(&Sheet::arc((60.0, 38.3), 12.4, 12.4 * TILT, 0.1, PI - 0.1, 20), s.pen(2.4, s.ink.accent.gamma_multiply(0.8)));
    });
}

pub(crate) fn grid(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        for i in -7..=7 {
            let d = i as f32 * 12.0;
            let stroke = if i % 3 == 0 { s.pen(0.9, s.ink.accent.gamma_multiply(0.9)) } else { s.pen(0.6, s.ink.accent.gamma_multiply(0.45)) };
            s.line(&[(d - 40.0, 38.0 - 50.0), (d + 160.0, 38.0 + 50.0)], stroke);
            s.line(&[(d - 40.0, 38.0 + 50.0), (d + 160.0, 38.0 - 50.0)], stroke);
        }
        s.part(60.0, 44.0, 0.85);
    });
}

pub(crate) fn ground_shadow(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.shade(72.0, 50.0, 28.0, 0.5);
        s.part(56.0, 44.0, 1.0);
    });
}

pub(crate) fn perspective(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        let eye = (60.0, 12.0);
        for x in [-30.0, 6.0, 36.0, 84.0, 114.0, 150.0] {
            s.line(&[eye, (x, 64.0)], s.pen(0.7, s.ink.accent.gamma_multiply(0.6)));
        }
        s.line(&[(0.0, eye.1), (120.0, eye.1)], s.pen(0.9, s.quiet()));
        for (x, y, size) in [(60.0, 21.0, 0.22), (43.0, 33.0, 0.45), (80.0, 55.0, 0.95)] {
            s.part(x, y, size);
        }
        s.pip(eye.0, eye.1, 2.0, s.ink.accent);
    });
}

pub(crate) fn view_angles(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        let c = (38.0, 50.0);
        s.line(&[(c.0 + 62.0, c.1), c, (c.0 + 42.0, c.1 - 38.0)], s.outline());
        s.line(&Sheet::arc(c, 30.0, 30.0, 0.0, -0.735, 20), s.pen(1.5, s.ink.accent));
        s.pip(c.0, c.1, 2.0, s.ink.accent);
        s.tag(84.0, 33.0, 24.0, "42\u{b0}", s.ink.accent);
    });
}

pub(crate) fn vertex_markers(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        let (l, f, r, b) = ((32.0, 25.0), (60.0, 38.0), (88.0, 25.0), (60.0, 12.0));
        let down = |q: (f32, f32)| (q.0, q.1 + 18.0);
        s.area(&[l, f, down(f), down(l)], s.face(1.2), s.outline());
        s.area(&[f, r, down(r), down(f)], s.face(2.4), s.outline());
        s.area(&[l, b, r, f], s.face(0.0), s.outline());
        for q in [l, f, r, b, down(l), down(f), down(r)] {
            s.pip(q.0, q.1, 2.3, s.ink.accent);
        }
    });
}

pub(crate) fn quick_measure(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.part(48.0, 50.0, 1.0);
        s.line(&Sheet::arc((48.0, 32.0), 10.5, 10.5 * TILT, 0.0, TAU, 40), s.pen(2.0, s.ink.accent));
        s.line(&[(58.0, 31.0), (76.0, 19.0)], s.pen(0.9, s.ink.accent));
        s.tag(91.0, 18.0, 34.0, "\u{2300} 21", s.ink.accent);
    });
}

pub(crate) fn frame_rate(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        for (i, h) in [14.0, 18.0, 15.0, 20.0, 19.0, 22.0, 21.0, 24.0, 23.0].into_iter().enumerate() {
            let x = 20.0 + i as f32 * 6.4;
            let r = Rect::from_min_max(s.at(x, 48.0 - h), s.at(x + 4.0, 48.0));
            s.p.rect_filled(r, 1.2 * s.scale, s.ink.accent.gamma_multiply(0.35 + 0.07 * i as f32));
        }
        s.line(&[(16.0, 50.0), (80.0, 50.0)], s.pen(0.9, s.quiet()));
        s.words(97.0, 32.0, 15.0, "60", s.ink.text);
        s.words(97.0, 44.0, 6.5, "fps", s.ink.text_dim);
    });
}

// Tools.

pub(crate) fn assembly_move(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.drum((60.0, 50.0), 17.0, 9.0, s.outline());
        s.drum((60.0, 33.0), 8.0, 12.0, s.outline());
        let pen = s.pen(1.6, s.ink.accent);
        s.arrow((60.0, 19.0), (60.0, 4.0), pen);
        let turn = Sheet::arc((60.0, 27.0), 25.0, 9.0, 2.6, 0.5, 26);
        s.line(&turn, pen);
        if let (Some(&from), Some(&to)) = (turn.get(turn.len().saturating_sub(3)), turn.last()) {
            s.arrow(from, (to.0 + 1.6, to.1 - 2.4), pen);
        }
    });
}

pub(crate) fn axis_distances(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        let [x, y, _] = Tokens::get().axes();
        let (a, b, corner) = ((28.0, 50.0), (88.0, 14.0), (88.0, 50.0));
        s.line(&[a, corner], s.pen(1.6, x));
        s.line(&[corner, b], s.pen(1.6, y));
        s.dashes(&[a, b], s.pen(1.0, s.ink.text_dim));
        s.words(58.0, 57.0, 7.0, "X 60", x);
        s.words(102.0, 33.0, 7.0, "Y 36", y);
        s.pip(a.0, a.1, 2.3, s.ink.accent);
        s.pip(b.0, b.1, 2.3, s.ink.accent);
    });
}

pub(crate) fn tool_at_cursor(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.cursor(44.0, 20.0);
        s.pane(60.0, 28.0, 22.0, 22.0, s.ink.panel);
        s.area(&[(65.0, 40.0), (71.0, 43.0), (77.0, 40.0), (71.0, 37.0)], s.ink.accent.gamma_multiply(0.35), s.pen(0.9, s.ink.accent));
        s.arrow((71.0, 40.0), (71.0, 30.5), s.pen(1.2, s.ink.accent));
    });
}

pub(crate) fn direct_interaction(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.drum((52.0, 52.0), 20.0, 18.0, s.outline());
        s.disc((52.0, 34.0), 20.0, s.ink.accent.gamma_multiply(0.45), s.pen(1.4, s.ink.accent));
        s.arrow((52.0, 34.0), (52.0, 10.0), s.pen(1.7, s.ink.accent));
        s.cursor(56.0, 16.0);
    });
}

// Navigation.

/// The turn drawn around an orbit's centre.
fn orbit_about(s: &Sheet, x: f32, y: f32) {
    let pen = s.pen(1.6, s.ink.accent);
    let turn = Sheet::arc((x, y), 15.0, 6.5, PI * 0.95, PI * 0.12, 26);
    s.line(&turn, pen);
    if let (Some(&from), Some(&to)) = (turn.get(turn.len().saturating_sub(3)), turn.last()) {
        s.arrow(from, (to.0 + 1.6, to.1 - 2.6), pen);
    }
    s.pip(x, y, 2.8, s.ink.accent);
}

pub(crate) fn orbit_origin(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.part(74.0, 40.0, 0.95);
        let [x, y, z] = Tokens::get().axes();
        for (to, colour) in [((46.0, 57.0), x), ((46.0, 35.0), y), ((28.0, 24.0), z)] {
            s.line(&[(28.0, 46.0), to], s.pen(1.2, colour));
        }
        orbit_about(s, 28.0, 46.0);
    });
}

pub(crate) fn orbit_view_centre(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.part(76.0, 47.0, 0.95);
        let pen = s.pen(1.0, s.quiet());
        for (x, y, dx, dy) in [(8.0, 8.0, 1.0, 1.0), (112.0, 8.0, -1.0, 1.0), (8.0, 56.0, 1.0, -1.0), (112.0, 56.0, -1.0, -1.0)] {
            s.line(&[(x + dx * 10.0, y), (x, y), (x, y + dy * 8.0)], pen);
        }
        orbit_about(s, 60.0, 32.0);
    });
}

pub(crate) fn orbit_cursor(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.part(48.0, 48.0, 1.05);
        orbit_about(s, 64.0, 39.0);
        s.cursor(65.0, 40.0);
    });
}

/// One signed world axis as a camera sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NavigatorAxis {
    /// `"x"`, `"-x"`, `"y"`, `"-y"`, `"z"` or `"-z"`.
    pub name: &'static str,
    /// The direction on screen, right and down, per unit of length.
    pub screen: Vec2,
    /// The part of the direction that points at the viewer: the axes are drawn back to front.
    pub depth: f64,
}

/// The view navigator with its six signed axes.
pub(crate) fn navigator_axes(p: &Painter, rect: Rect, axes: &[NavigatorAxis]) {
    on_sheet(p, rect, |s| {
        let c = (60.0, 32.0);
        s.p.circle_filled(s.at(c.0, c.1), 29.0 * s.scale, s.ink.panel.gamma_multiply(0.8));
        let mut order: Vec<&NavigatorAxis> = axes.iter().collect();
        order.sort_by(|a, b| a.depth.total_cmp(&b.depth));
        let colours = Tokens::get().axes();
        for axis in order {
            let letter = axis.name.trim_start_matches('-');
            let colour = match letter {
                "x" => colours[0],
                "y" => colours[1],
                _ => colours[2],
            };
            let tip = (c.0 + axis.screen.x * 21.0, c.1 + axis.screen.y * 21.0);
            let at = s.at(tip.0, tip.1);
            if axis.name.starts_with('-') {
                s.p.circle(at, 3.6 * s.scale, s.ink.panel, s.pen(1.1, colour.gamma_multiply(0.8)));
            } else {
                s.line(&[c, tip], s.pen(1.8, colour));
                s.p.circle_filled(at, 5.2 * s.scale, colour);
                let letter = letter.to_uppercase();
                s.words(tip.0, tip.1, 6.5, &letter, s.ink.ink_on(colour, s.ink.viewport, 3.0));
            }
        }
    });
}

/// The navigator with the person's own part in place of the axes.
pub(crate) fn navigator_custom(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.p.circle_filled(s.at(60.0, 32.0), 29.0 * s.scale, s.ink.panel.gamma_multiply(0.8));
        s.part(60.0, 43.0, 1.0);
    });
}

/// A mouse with its wheel marked, beside the list of what its buttons do.
pub(crate) fn mouse(p: &Painter, rect: Rect) {
    let Some(s) = Sheet::clear(p, rect) else { return };
    // The room is upright: draw to its height instead of the sheet's.
    let k = (rect.height() / 100.0).min(rect.width() / 70.0);
    let c = rect.center();
    let at = |x: f32, y: f32| c + vec2(x, y) * k;
    let body = Rect::from_min_max(at(-26.0, -42.0), at(26.0, 42.0));
    let line = Stroke::new((1.4 * k).max(0.75), s.ink.text_dim);
    s.p.rect(body, 25.0 * k, s.ink.panel_header, line, StrokeKind::Inside);
    s.p.line_segment([at(-26.0, -6.0), at(26.0, -6.0)], line);
    s.p.line_segment([at(0.0, -42.0), at(0.0, -6.0)], line);
    let wheel = Rect::from_center_size(at(0.0, -23.0), vec2(11.0, 20.0) * k);
    s.p.rect(wheel, 5.5 * k, s.ink.accent, Stroke::new((1.6 * k).max(0.75), s.ink.panel_header), StrokeKind::Outside);
}

/// Where the axes of a new design point: a right-handed triad on the ground, `(x, y, axis, name)`
/// for each tip around the centre `(60, 38)`.
fn triad(y_up: bool) -> [(f32, f32, usize, &'static str); 3] {
    if y_up {
        [(90.0, 53.0, 0, "X"), (60.0, 8.0, 1, "Y"), (30.0, 53.0, 2, "Z")]
    } else {
        [(90.0, 53.0, 0, "X"), (90.0, 23.0, 1, "Y"), (60.0, 8.0, 2, "Z")]
    }
}

fn up_axis(p: &Painter, rect: Rect, y_up: bool) {
    on_sheet(p, rect, |s| {
        let c = (60.0, 38.0);
        s.area(&[(60.0, 20.0), (96.0, 38.0), (60.0, 56.0), (24.0, 38.0)], s.ink.text_dim.gamma_multiply(0.10), s.pen(0.7, s.quiet()));
        let colours = Tokens::get().axes();
        for (x, y, axis, name) in triad(y_up) {
            let colour = colours.get(axis).copied().unwrap_or(s.ink.text);
            s.arrow(c, (x, y), s.pen(1.8, colour));
            let (dx, dy) = if x > c.0 { (7.0, 0.0) } else { (-7.0, 0.0) };
            s.words(x + dx, y + dy, 8.0, name, s.ink.text);
        }
        s.dot(c.0, c.1, 2.2, s.ink.text);
    });
}

pub(crate) fn z_up(p: &Painter, rect: Rect) {
    up_axis(p, rect, false);
}

pub(crate) fn y_up(p: &Painter, rect: Rect) {
    up_axis(p, rect, true);
}

// Sketch.

pub(crate) fn sketch_guides(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.line(&[(24.0, 48.0), (24.0, 20.0), (58.0, 20.0)], s.outline());
        s.dashes(&[(58.0, 20.0), (108.0, 20.0)], s.pen(1.0, s.ink.accent));
        s.dashes(&[(92.0, 8.0), (92.0, 58.0)], s.pen(1.0, s.ink.accent));
        s.line(&[(24.0, 48.0), (92.0, 20.0)], s.pen(1.5, s.ink.accent));
        s.pip(24.0, 48.0, 2.0, s.ink.text);
        s.pip(58.0, 20.0, 2.0, s.ink.text);
        s.pip(92.0, 20.0, 2.6, s.ink.accent);
    });
}

/// The sketch's plate seen from the front (`turned` 0) or tipped into the model's view (1).
fn plate(s: &Sheet, x: f32, turned: bool, stroke: Stroke, fill: Color32) {
    let outline = if turned {
        [(x - 17.0, 34.0), (x, 24.0), (x + 17.0, 34.0), (x, 44.0)]
    } else {
        [(x - 13.0, 21.0), (x + 13.0, 21.0), (x + 13.0, 47.0), (x - 13.0, 47.0)]
    };
    s.area(&outline, fill, stroke);
    if turned {
        s.disc((x, 34.0), 7.0, s.ink.viewport, stroke);
    } else {
        s.p.circle(s.at(x, 34.0), 6.5 * s.scale, s.ink.viewport, stroke);
    }
}

fn sketch_exit(p: &Painter, rect: Rect, back: bool) {
    on_sheet(p, rect, |s| {
        plate(s, 30.0, false, s.pen(1.1, s.quiet()), s.face(0.0));
        s.arrow((51.0, 34.0), (68.0, 34.0), s.pen(1.6, s.ink.accent));
        plate(s, 91.0, back, s.outline(), s.ink.accent.gamma_multiply(0.22));
    });
}

pub(crate) fn sketch_exit_previous(p: &Painter, rect: Rect) {
    sketch_exit(p, rect, true);
}

pub(crate) fn sketch_exit_keep(p: &Painter, rect: Rect) {
    sketch_exit(p, rect, false);
}

pub(crate) fn sketch_exit_unless_turned(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        plate(s, 26.0, false, s.pen(1.1, s.quiet()), s.face(0.0));
        let pen = s.pen(1.4, s.ink.accent);
        s.arrow((46.0, 28.0), (66.0, 18.0), pen);
        s.arrow((46.0, 40.0), (66.0, 47.0), pen);
        let line = s.outline();
        let fill = s.ink.accent.gamma_multiply(0.22);
        s.area(&[(76.0, 17.0), (91.0, 8.0), (106.0, 17.0), (91.0, 26.0)], fill, line);
        s.area(&[(81.0, 36.0), (101.0, 36.0), (101.0, 56.0), (81.0, 56.0)], fill, line);
    });
}

pub(crate) fn sketch_state_icons(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        let t = Tokens::get();
        for (y, w, colour) in [(12.0, 40.0, t.form_success), (27.0, 30.0, t.warning), (42.0, 36.0, t.error)] {
            s.pane(22.0, y, 76.0, 12.0, s.ink.panel);
            s.line(&[(36.0, y + 6.0), (36.0 + w, y + 6.0)], s.pen(1.8, s.quiet()));
            s.dot(29.0, y + 6.0, 2.6, colour);
        }
    });
}

pub(crate) fn sketch_conflict(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        let red = Tokens::get().error;
        s.line(&[(84.0, 18.0), (34.0, 18.0), (34.0, 46.0), (84.0, 46.0)], s.outline());
        s.line(&[(84.0, 18.0), (84.0, 46.0)], s.pen(2.2, red));
        s.tag(99.0, 32.0, 20.0, "28", red);
        s.tag(60.0, 32.0, 20.0, "30", red);
        for (x, y) in [(34.0, 18.0), (34.0, 46.0), (84.0, 18.0), (84.0, 46.0)] {
            s.pip(x, y, 1.8, s.ink.text);
        }
    });
}

pub(crate) fn sketch_hide_glyphs(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.line(&[(14.0, 14.0), (62.0, 14.0), (62.0, 50.0), (14.0, 50.0), (14.0, 14.0)], s.outline());
        for (x, y) in [(38.0, 14.0), (62.0, 32.0), (38.0, 50.0), (14.0, 32.0)] {
            let r = Rect::from_center_size(s.at(x, y), vec2(9.0, 9.0) * s.scale);
            s.p.rect(r, 2.0 * s.scale, s.ink.panel, s.pen(1.0, s.ink.accent), StrokeKind::Inside);
            s.line(&[(x - 2.2, y), (x + 2.2, y)], s.pen(1.2, s.ink.accent));
        }
        s.arrow((74.0, 32.0), (86.0, 32.0), s.pen(1.2, s.quiet()));
        s.line(&[(93.0, 25.0), (111.0, 25.0), (111.0, 39.0), (93.0, 39.0), (93.0, 25.0)], s.outline());
    });
}

pub(crate) fn select_faces_edges(p: &Painter, rect: Rect) {
    on_sheet(p, rect, |s| {
        s.part(60.0, 49.0, 1.2);
        s.disc((60.0, 27.4), 12.6, s.ink.accent.gamma_multiply(0.45), s.pen(1.8, s.ink.accent));
        s.disc((60.0, 27.4), 6.0, s.face(3.4), s.outline());
        s.cursor(67.0, 25.0);
    });
}

pub(crate) fn select_bodies(p: &Painter, rect: Rect) {
    let Some(mut s) = Sheet::new(p, rect) else { return };
    // The whole part takes the accent: its faces are washed with it and so is its outline.
    let plain = s.ink;
    s.ink.text = plain.accent;
    s.part(60.0, 49.0, 1.2);
    s.ink = plain;
    s.cursor(67.0, 25.0);
}

// Colour vision and layout.

/// Colour vision sample `index` in the colours of `t`, the mode being tried: fixed and projected
/// sketch lines, the axes, bends, draft and a failed feature. Any other index paints nothing.
pub(crate) fn colour_vision(p: &Painter, rect: Rect, index: usize, t: &Tokens) {
    on_sheet(p, rect, |s| {
        let draft = |i: usize| t.analysis.draft.get(i).copied().map_or(s.ink.text_dim, torno_theme::srgb);
        match index {
            0 | 1 => {
                let colour = if index == 0 { t.sketch_locked } else { t.sketch_projected };
                s.line(&[(22.0, 48.0), (52.0, 16.0), (98.0, 34.0)], s.pen(3.0, colour));
                for (x, y) in [(22.0, 48.0), (52.0, 16.0), (98.0, 34.0)] {
                    s.pip(x, y, 4.0, colour);
                }
            }
            2 => {
                s.arrow((40.0, 48.0), (92.0, 48.0), s.pen(3.0, t.axis_x));
                s.arrow((40.0, 48.0), (40.0, 9.0), s.pen(3.0, t.axis_y));
                s.dot(40.0, 48.0, 3.0, s.ink.text);
            }
            3 => {
                s.area(&[(18.0, 14.0), (102.0, 14.0), (102.0, 50.0), (18.0, 50.0)], s.face(0.0), s.outline());
                s.dashes(&[(46.0, 14.0), (46.0, 50.0)], s.pen(3.0, t.bend_up));
                s.dashes(&[(74.0, 14.0), (74.0, 50.0)], s.pen(3.0, t.bend_down));
            }
            4 => {
                for (i, x) in [(0, 18.0), (1, 46.0), (2, 74.0)] {
                    s.area(&[(x, 14.0), (x + 28.0, 14.0), (x + 28.0, 50.0), (x, 50.0)], draft(i), s.outline());
                }
                // Draft analysis hatches faces that lean the wrong way, so they read without colour.
                let hatch = t.analysis.draft.get(2).map_or(s.ink.text_dim, |c| torno_theme::srgb(c.map(|v| v * 0.6)));
                for i in 0..3 {
                    let y = 26.0 + i as f32 * 11.0;
                    s.line(&[(75.0, y), (75.0 + 26.0_f32.min(y - 15.0), y - 26.0_f32.min(y - 15.0))], s.pen(2.4, hatch));
                }
            }
            5 => {
                let r = Rect::from_min_max(s.at(14.0, 20.0), s.at(106.0, 44.0));
                s.p.rect(r, 5.0 * s.scale, t.timeline_item_error, s.pen(2.0, t.error), StrokeKind::Inside);
                s.line(&[(25.0, 27.0), (35.0, 37.0)], s.pen(3.0, t.error));
                s.line(&[(35.0, 27.0), (25.0, 37.0)], s.pen(3.0, t.error));
                s.line(&[(46.0, 32.0), (92.0, 32.0)], s.pen(3.0, s.quiet()));
            }
            _ => {}
        }
    });
}

/// What the window preview shows of the layout preferences.
#[derive(Clone, Copy)]
pub(crate) struct LayoutPreview {
    pub compact: bool,
    pub labels: bool,
    pub history_in_browser: bool,
}

/// Torno's window in miniature: ribbon, Browser, a dialog and the History, over the part.
pub(crate) fn layout_preview(ui: &mut egui::Ui, state: LayoutPreview, note: &str) {
    use crate::ui_kit::BackingTooltipExt as _;
    let width = crate::ui_kit::dimension(ui.available_width());
    let (outer, response) = ui.allocate_exact_size(vec2(width, width * 0.64), egui::Sense::hover());
    torno_ui_registry::publish_rect("prefs:layout_preview", outer);
    response.backing_on_hover_text(note);
    let Some(s) = Sheet::new(ui.painter(), outer) else { return };
    // Sizes are shares of the window, so the preview keeps its composition at any width.
    let at = |x: f32, y: f32| pos2(outer.left() + outer.width() * x, outer.top() + outer.height() * y);
    let (edge, round) = if state.compact { (0.0, 0.0) } else { (0.02, 5.0) };
    let island = |x0: f32, y0: f32, x1: f32, y1: f32, name: &str| {
        let r = Rect::from_min_max(at(x0, y0), at(x1, y1));
        s.p.rect(r, round, s.ink.panel, Stroke::new(1.0, s.ink.border), StrokeKind::Inside);
        if !name.is_empty() {
            let clip = s.p.with_clip_rect(r.intersect(s.p.clip_rect()));
            let (text, font) = (torno_ui_text::tr_label(name), FontId::proportional(s.ink.font_small));
            clip.text(pos2(r.left() + 8.0, r.top() + 11.0), Align2::LEFT_CENTER, text, font, s.ink.text_dim);
        }
        r
    };
    let ribbon_bottom = edge + if state.labels { 0.20 } else { 0.13 };
    let ribbon = island(edge, edge, 1.0 - edge, ribbon_bottom, "");
    let tools = 11;
    for i in 0..tools {
        let x = ribbon.left() + ribbon.width() * (i as f32 + 0.7) / (tools as f32 + 0.4);
        let y = if state.labels { ribbon.top() + ribbon.height() * 0.40 } else { ribbon.center().y };
        let tint = if i == 0 { s.ink.accent } else { s.quiet() };
        s.p.rect_filled(Rect::from_center_size(pos2(x, y), egui::Vec2::splat(ribbon.height() * 0.26)), 2.0, tint);
        if state.labels {
            let y = ribbon.bottom() - ribbon.height() * 0.20;
            s.p.line_segment([pos2(x - 5.0, y), pos2(x + 5.0, y)], Stroke::new(1.2, s.quiet()));
        }
    }
    let gap = if state.compact { 0.0 } else { 0.025 };
    let (top, foot) = (ribbon_bottom + gap, 1.0 - edge);
    let above = if state.history_in_browser { foot } else { foot - 0.13 - gap };
    s.part(60.0, 45.0, 0.7);
    let browser = island(edge, top, 0.27, above, "Browser");
    let rows = if state.history_in_browser { 7 } else { 4 };
    for i in 0..rows {
        let y = browser.top() + 25.0 + i as f32 * 9.0;
        if y < browser.bottom() - 5.0 {
            let indent = if i % 3 == 0 { 8.0 } else { 15.0 };
            // The History's rows follow the tree's when it lives in the Browser.
            let tint = if i > 3 { s.ink.accent.gamma_multiply(0.7) } else { s.quiet() };
            s.p.line_segment([pos2(browser.left() + indent, y), pos2(browser.right() - 10.0, y)], Stroke::new(1.6, tint));
        }
    }
    torno_ui_registry::publish_rect("prefs:layout_preview:browser", browser);
    if !state.history_in_browser {
        let (x0, x1) = if state.compact { (0.0, 1.0) } else { (0.24, 0.76) };
        let history = island(x0, foot - 0.13, x1, foot, "");
        for i in 0..7 {
            let c = pos2(history.center().x + (i as f32 - 3.0) * history.height() * 0.8, history.center().y);
            let tint = if i == 6 { s.ink.accent } else { s.quiet() };
            s.p.rect_filled(Rect::from_center_size(c, egui::Vec2::splat(history.height() * 0.45)), 2.0, tint);
        }
        torno_ui_registry::publish_rect("prefs:layout_preview:history", history);
    }
    let dialog = island(0.74, top, 1.0 - edge, top + (above - top) * 0.7, "Dialogs");
    torno_ui_registry::publish_rect("prefs:layout_preview:dialog", dialog);
    s.p.rect_stroke(outer, 0.0, Stroke::new(1.0, s.ink.border), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    type Picture = (&'static str, fn(&Painter, Rect));

    const PICTURES: [Picture; 34] = [
        ("coarse", |p, r| facets(p, r, 8)),
        ("ultra", |p, r| facets(p, r, 64)),
        ("one sample", |p, r| edge_samples(p, r, 1)),
        ("eight samples", |p, r| edge_samples(p, r, 8)),
        ("contact shading", contact_shading),
        ("grid", grid),
        ("shadow", ground_shadow),
        ("perspective", perspective),
        ("angles", view_angles),
        ("vertices", vertex_markers),
        ("measure", quick_measure),
        ("frame rate", frame_rate),
        ("move", assembly_move),
        ("axis distances", axis_distances),
        ("tool cursor", tool_at_cursor),
        ("direct", direct_interaction),
        ("origin", orbit_origin),
        ("centre", orbit_view_centre),
        ("cursor", orbit_cursor),
        ("custom", navigator_custom),
        ("mouse", mouse),
        ("z up", z_up),
        ("y up", y_up),
        ("guides", sketch_guides),
        ("previous", sketch_exit_previous),
        ("keep", sketch_exit_keep),
        ("unless turned", sketch_exit_unless_turned),
        ("states", sketch_state_icons),
        ("conflict", sketch_conflict),
        ("hide glyphs", sketch_hide_glyphs),
        ("faces", select_faces_edges),
        ("bodies", select_bodies),
        ("axes", |p, r| navigator_axes(p, r, &crate::viewport::navigator_axes(&torno_viewport::Camera::default()))),
        ("colour vision", |p, r| (0..7).for_each(|i| colour_vision(p, r, i, &Tokens::get()))),
    ];

    fn shapes(rect: Rect, paint: impl Fn(&Painter, Rect)) -> Vec<egui::epaint::ClippedShape> {
        let ctx = crate::fonts::test_context();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| paint(ui.painter(), rect));
        out.textures_delta.clear();
        out.shapes
    }

    #[test]
    fn every_picture_paints_inside_its_room_and_survives_a_broken_one() {
        let was = torno_theme::is_dark();
        for dark in [false, true] {
            torno_theme::set_dark(dark);
            for (name, paint) in PICTURES {
                let room = Rect::from_min_size(pos2(20.0, 10.0), vec2(180.0, 96.0));
                let painted = shapes(room, paint);
                assert!(painted.len() > 1, "{name} paints");
                for shape in painted {
                    let seen = shape.shape.visual_bounding_rect().intersect(shape.clip_rect);
                    assert!(!seen.is_positive() || room.expand(1.0).contains_rect(seen), "{name}: {seen:?}");
                }
                for broken in [
                    Rect::NOTHING,
                    Rect::EVERYTHING,
                    Rect::NAN,
                    Rect::from_min_size(Pos2::ZERO, vec2(0.0, 40.0)),
                    Rect::from_min_size(Pos2::ZERO, vec2(3.0, 2.0)),
                ] {
                    let _ = shapes(broken, paint);
                }
            }
        }
        torno_theme::set_dark(was);
    }

    #[test]
    fn a_picture_follows_the_theme() {
        let was = torno_theme::is_dark();
        let ground = |dark| {
            torno_theme::set_dark(dark);
            shapes(Rect::from_min_size(Pos2::ZERO, vec2(120.0, 64.0)), orbit_origin).into_iter().find_map(|s| match s.shape {
                Shape::Rect(r) => Some(r.fill),
                _ => None,
            })
        };
        let (light, dark) = (ground(false), ground(true));
        assert!(light.is_some() && light != dark);
        torno_theme::set_dark(was);
    }

    /// Seen from above, X turns to Y and Y to Z counter-clockwise, as in the 3D view (#5680).
    #[test]
    fn the_up_axis_pictures_are_right_handed() {
        for y_up in [false, true] {
            let [x, y, z] = triad(y_up).map(|(x, y, ..)| vec2(x - 60.0, y - 38.0));
            for (a, b) in [(x, y), (y, z)] {
                assert!(a.x * b.y - a.y * b.x < 0.0, "y_up {y_up}");
            }
        }
    }

    #[test]
    fn the_layout_preview_follows_each_choice() {
        let draw = |state| {
            let ctx = crate::fonts::test_context();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(320.0);
                layout_preview(ui, state, "note");
            });
            output.textures_delta.clear();
            output.shapes.iter().map(|s| format!("{:?}", s.shape)).collect::<Vec<_>>()
        };
        let base = LayoutPreview { compact: false, labels: true, history_in_browser: false };
        let first = draw(base);
        for state in
            [LayoutPreview { compact: true, ..base }, LayoutPreview { labels: false, ..base }, LayoutPreview { history_in_browser: true, ..base }]
        {
            assert_ne!(first, draw(state));
        }
        let _ = draw(base);
        let rect = |part: &str| torno_ui_registry::rect_of(&format!("prefs:layout_preview:{part}")).unwrap();
        assert!(rect("dialog").left() > rect("browser").right());
        assert!(rect("dialog").bottom() < rect("history").top());
    }
}
