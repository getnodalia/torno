// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a theme file's `borders` object overrides, and the classic 3D bevel.

use std::f32::consts::PI;

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, pos2};

/// Which border of the interface is being drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderRole {
    Primary,
    Secondary,
    Tertiary,
    Container,
    Control,
}

/// A second line `gap` points inside a primary border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsetBorder {
    pub stroke: Stroke,
    pub gap: f32,
}

/// A two-ring 3D edge, each ring `width` thick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bevel {
    pub width: f32,
    pub highlight: Color32,
    pub light: Color32,
    pub shadow: Color32,
    pub dark_shadow: Color32,
}

/// The borders a theme replaces; the built-in palettes replace none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Borders {
    pub primary: Option<Stroke>,
    pub secondary: Option<Stroke>,
    pub secondary_dotted: bool,
    pub tertiary: Option<Stroke>,
    pub container: Option<Stroke>,
    pub control: Option<Stroke>,
    pub primary_inset: Option<InsetBorder>,
    pub bevel: Option<Bevel>,
}

impl Borders {
    /// No theme strokes and no bevel.
    pub const LEGACY: Borders = Borders {
        primary: None,
        secondary: None,
        secondary_dotted: false,
        tertiary: None,
        container: None,
        control: None,
        primary_inset: None,
        bevel: None,
    };

    /// The theme's stroke for `role`, else `fallback`.
    pub fn stroke(self, role: BorderRole, fallback: Stroke) -> Stroke {
        let own = match role {
            BorderRole::Primary => self.primary,
            BorderRole::Secondary => self.secondary,
            BorderRole::Tertiary => self.tertiary,
            BorderRole::Container => self.container,
            BorderRole::Control => self.control,
        };
        own.unwrap_or(fallback)
    }
}

/// How strongly a disabled bevel is drawn.
const DISABLED_OPACITY: f32 = 0.5;
/// Straight pieces each eighth of a circle is drawn with.
const ARC_STEPS: u8 = 4;

impl Bevel {
    /// Draws the bevel inside `rect`; a recessed one swaps light and shade.
    pub fn paint(self, painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, recessed: bool, enabled: bool) {
        let width = self.width;
        if !rect.is_finite() || !width.is_finite() || width <= 0.0 {
            return;
        }
        let side = rect.width().min(rect.height());
        if side <= 4.0 * width {
            return;
        }
        let radius = radius.into();
        let rings = if recessed {
            [(self.shadow, self.highlight), (self.dark_shadow, self.light)]
        } else {
            [(self.highlight, self.dark_shadow), (self.light, self.shadow)]
        };
        for ((top_left, bottom_right), depth) in rings.into_iter().zip([0.5, 1.5]) {
            let inset = depth * width;
            let ring = rect.shrink(inset);
            let corner = |r: u8| (f32::from(r) - inset).clamp(0.0, side / 2.0 - inset);
            // Centre, radius of each corner, clockwise from the top left.
            let nw = corner(radius.nw);
            let ne = corner(radius.ne);
            let se = corner(radius.se);
            let sw = corner(radius.sw);
            let nw = (pos2(ring.left() + nw, ring.top() + nw), nw);
            let ne = (pos2(ring.right() - ne, ring.top() + ne), ne);
            let se = (pos2(ring.right() - se, ring.bottom() - se), se);
            let sw = (pos2(ring.left() + sw, ring.bottom() - sw), sw);
            let dim = |colour: Color32| if enabled { colour } else { colour.gamma_multiply(DISABLED_OPACITY) };
            let top_left = Stroke::new(width, dim(top_left));
            let bottom_right = Stroke::new(width, dim(bottom_right));
            // The straight edges, then each corner; the two shared corners are split in the middle.
            for (from, to, stroke) in [
                (pos2(ring.left(), sw.0.y), pos2(ring.left(), nw.0.y), top_left),
                (pos2(nw.0.x, ring.top()), pos2(ne.0.x, ring.top()), top_left),
                (pos2(ring.right(), ne.0.y), pos2(ring.right(), se.0.y), bottom_right),
                (pos2(se.0.x, ring.bottom()), pos2(sw.0.x, ring.bottom()), bottom_right),
            ] {
                painter.line_segment([from, to], stroke);
            }
            for (corner, from, to, stroke) in [
                (sw, 0.75, 1.0, top_left),
                (nw, 1.0, 1.5, top_left),
                (ne, 1.5, 1.75, top_left),
                (ne, 1.75, 2.0, bottom_right),
                (se, 0.0, 0.5, bottom_right),
                (sw, 0.5, 0.75, bottom_right),
            ] {
                if corner.1 > 0.0 {
                    painter.add(Shape::line(arc(corner, from, to), stroke));
                }
            }
        }
    }
}

/// Points of an arc from `from` to `to`, in half turns clockwise from the positive x axis.
fn arc((centre, radius): (Pos2, f32), from: f32, to: f32) -> Vec<Pos2> {
    (0..=ARC_STEPS)
        .map(|step| {
            let angle = PI * (from + (to - from) * f32::from(step) / f32::from(ARC_STEPS));
            centre + radius * egui::vec2(angle.cos(), angle.sin())
        })
        .collect()
}
