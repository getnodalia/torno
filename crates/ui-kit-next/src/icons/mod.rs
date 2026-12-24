// SPDX-License-Identifier: MIT OR Apache-2.0
//! Icons. The kit ships no artwork: a host gives it an [`IconSet`] of its own, and some names are
//! drawn with Nodalia Design's line icons instead.

pub mod audit;
pub mod glyphs;
mod paint;
mod path;
mod render;
mod set;
mod svg;

pub use glyphs::{
    Glyphs, axis_radius, axis_tip, axis_tip_scaled, badge, brand_mark_silhouette, breadcrumb, cross, pin_icon, pointer, transport_glyph,
};
pub use paint::*;
pub use render::{Look, Palette, render, render_tinted, set_theme_palette, theme_palette, theme_palette_state};
pub use set::*;
pub use svg::Doc;

use egui::Color32;
use torno_theme::ColorVision;

/// [`IconSet::resolve`] on the installed set.
pub fn resolve(name: &str) -> Resolved {
    installed().resolve(name)
}

pub fn doc_for(master: &str, px: u32) -> Option<&'static Doc> {
    installed().doc_for(master, px)
}

pub fn add(name: &str, src: &str) -> Result<(), String> {
    installed().add(name, src)
}

pub fn accent_index(name: &str) -> Option<usize> {
    installed().accent_index(name)
}

pub fn primary(name: &str, dark: bool, vision: ColorVision) -> Color32 {
    installed().primary(name, dark, vision)
}

pub fn role_colour(name: &str, look: Look) -> Color32 {
    installed().role_colour(name, look)
}
