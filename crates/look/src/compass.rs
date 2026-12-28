// SPDX-License-Identifier: MIT OR Apache-2.0
//! View-compass axis shafts, tips, hover rings, and crisp whole-point axis labels.

use egui::epaint::{CircleShape, TextShape};
use egui::{Painter, Pos2, Shape, Stroke, pos2};
use torno_theme::Tokens;
use torno_ui_kit::type_face;

/// Nominal hit-test radius of a compass axis target at 1x scale.
pub const AXIS_RADIUS: f32 = 15.0;

const POSITIVE_DISC_RADIUS: f32 = 11.0;
const NEGATIVE_RING_RADIUS: f32 = 4.8;
const SHAFT_STROKE: f32 = 2.6;
const NEGATIVE_RING_STROKE: f32 = 2.4;
const HOVER_RING_STROKE: f32 = 2.0;
const AWAY_ALPHA: f32 = 0.50;
const NEGATIVE_ALPHA: f32 = 0.45;

/// Paints one axis shaft and endpoint marker of the 3D view compass scaled by `scale`.
pub fn axis_tip_scaled(painter: &Painter, c: Pos2, name: &str, d: [f64; 3], at: Pos2, depth: f64, hovered: bool, t: Tokens, scale: f32) {
    if !scale.is_finite() || scale <= 0.0 || !c.is_finite() || !at.is_finite() {
        return;
    }

    let axis_color = if d[0] != 0.0 {
        t.axis_x
    } else if d[1] != 0.0 {
        t.axis_y
    } else {
        t.axis_z
    };

    let positive = !name.starts_with('-');
    let facing = !depth.is_finite() || depth >= 0.0;
    let end_radius = (if positive { POSITIVE_DISC_RADIUS } else { NEGATIVE_RING_RADIUS }) * scale;

    // Draw the shaft first, stopping cleanly at the rim of the endpoint disc or ring.
    let delta = at - c;
    let distance = delta.length();
    if distance.is_finite() && distance > end_radius {
        let rim = at - (delta / distance) * end_radius;
        let shaft_color = if hovered || (positive && facing) {
            axis_color
        } else if positive {
            axis_color.gamma_multiply(AWAY_ALPHA)
        } else {
            axis_color.gamma_multiply(NEGATIVE_ALPHA)
        };
        painter.add(Shape::line_segment([c, rim], Stroke::new(SHAFT_STROKE * scale, shaft_color)));
    }

    // Draw the endpoint disc or hollow ring.
    if hovered {
        painter.add(Shape::Circle(CircleShape {
            center: at,
            radius: end_radius,
            fill: t.on_accent,
            stroke: Stroke::new(HOVER_RING_STROKE * scale, axis_color),
        }));
    } else if positive {
        let fill = if facing { axis_color } else { axis_color.gamma_multiply(AWAY_ALPHA) };
        painter.add(Shape::Circle(CircleShape::filled(at, end_radius, fill)));
    } else {
        painter.add(Shape::Circle(CircleShape::stroke(
            at,
            end_radius,
            Stroke::new(NEGATIVE_RING_STROKE * scale, axis_color.gamma_multiply(NEGATIVE_ALPHA)),
        )));
    }

    // Paint the uppercase letter on positive endpoints, snapped to whole points for sharp text.
    if positive && !name.is_empty() {
        let label = name.to_uppercase();
        let font = type_face::bold(t.font_compass * scale);
        let ink = if hovered {
            axis_color
        } else if facing {
            t.on_accent
        } else {
            t.on_accent.gamma_multiply(AWAY_ALPHA)
        };
        let galley = painter.layout_no_wrap(label, font, ink);
        let top_left = pos2((at.x - galley.size().x * 0.5).round(), (at.y - galley.size().y * 0.5).round());
        painter.add(Shape::Text(TextShape::new(top_left, galley, ink)));
    }
}
