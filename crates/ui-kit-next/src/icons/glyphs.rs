// SPDX-License-Identifier: MIT OR Apache-2.0
//! Marks the host paints: a table of functions given to the kit once.

use std::sync::OnceLock;

use egui::{Color32, Painter, Pos2, Rect, Stroke};
use torno_theme::Tokens;

type AxisTip = fn(&Painter, Pos2, &str, [f64; 3], Pos2, f64, bool, Tokens, f32);

#[derive(Clone, Copy)]
pub struct Glyphs {
    pub transport: fn(&Painter, Pos2, &str, Color32),
    pub badge: fn(&Painter, Rect, &str, Color32),
    pub pin: fn(&Painter, Rect, bool, Color32),
    pub cross: fn(&Painter, Rect, Stroke),
    pub breadcrumb: fn(&Painter, Pos2, Color32),
    pub axis_tip: AxisTip,
    pub axis_radius: f32,
    pub pointer: fn(&Painter, Pos2),
    pub brand_mark: fn(&Painter, Pos2, f32, Color32),
}

static GLYPHS: OnceLock<&'static Glyphs> = OnceLock::new();

pub fn install(glyphs: &'static Glyphs) {
    if !std::ptr::eq(*GLYPHS.get_or_init(|| glyphs), glyphs) {
        log::warn!("a second, different glyph table was ignored");
    }
}

fn with(draw: impl FnOnce(&Glyphs)) {
    if let Some(glyphs) = GLYPHS.get() {
        draw(glyphs);
    }
}

pub fn transport_glyph(p: &Painter, c: Pos2, what: &str, col: Color32) {
    with(|g| (g.transport)(p, c, what, col));
}

pub fn badge(p: &Painter, r: Rect, name: &str, c: Color32) {
    with(|g| (g.badge)(p, r, name, c));
}

pub fn pin_icon(p: &Painter, r: Rect, on: bool, col: Color32) {
    with(|g| (g.pin)(p, r, on, col));
}

pub fn cross(p: &Painter, r: Rect, s: Stroke) {
    with(|g| (g.cross)(p, r, s));
}

pub fn breadcrumb(p: &Painter, c: Pos2, col: Color32) {
    with(|g| (g.breadcrumb)(p, c, col));
}

#[allow(clippy::too_many_arguments, reason = "the signature hosts already provide")]
pub fn axis_tip(painter: &Painter, c: Pos2, name: &str, d: [f64; 3], at: Pos2, depth: f64, hovered: bool, t: Tokens) {
    axis_tip_scaled(painter, c, name, d, at, depth, hovered, t, 1.0);
}

/// Nothing for a scale that is not a positive number.
#[allow(clippy::too_many_arguments, reason = "the signature hosts already provide")]
pub fn axis_tip_scaled(painter: &Painter, c: Pos2, name: &str, d: [f64; 3], at: Pos2, depth: f64, hovered: bool, t: Tokens, scale: f32) {
    if scale.is_finite() && scale > 0.0 {
        with(|g| (g.axis_tip)(painter, c, name, d, at, depth, hovered, t, scale));
    }
}

/// 0 before [`install`].
pub fn axis_radius() -> f32 {
    GLYPHS.get().map_or(0.0, |g| g.axis_radius)
}

pub fn pointer(painter: &Painter, p: Pos2) {
    with(|g| (g.pointer)(painter, p));
}

pub fn brand_mark_silhouette(p: &Painter, c: Pos2, height: f32, ink: Color32) {
    with(|g| (g.brand_mark)(p, c, height, ink));
}
