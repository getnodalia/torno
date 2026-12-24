// SPDX-License-Identifier: MIT OR Apache-2.0
//! Colour arithmetic: the blends the palettes are derived with, contrast and compositing.

use egui::Color32;
use torno_color::srgb as transfer;

/// `percent` of the way from the opaque colour `a` to the opaque colour `b`, in gamma space.
pub(crate) const fn mix(a: Color32, b: Color32, percent: u32) -> Color32 {
    const fn channel(a: u8, b: u8, percent: u32) -> u8 {
        ((a as u32 * (100 - percent) + b as u32 * percent + 50) / 100) as u8
    }
    Color32::from_rgb(channel(a.r(), b.r(), percent), channel(a.g(), b.g(), percent), channel(a.b(), b.b(), percent))
}

/// The opaque colour `c` at opacity `a`.
pub(crate) const fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(c.r(), c.g(), c.b(), a)
}

/// WCAG relative luminance of the colour, ignoring its alpha.
pub(crate) fn luminance(c: Color32) -> f64 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    0.2126 * transfer::decode8(r) + 0.7152 * transfer::decode8(g) + 0.0722 * transfer::decode8(b)
}

/// Contrast ratio of two relative luminances.
pub(crate) fn luminance_ratio(a: f64, b: f64) -> f64 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// WCAG 2.x contrast ratio, 1 to 21; alpha is ignored.
pub fn contrast_ratio(a: Color32, b: Color32) -> f64 {
    luminance_ratio(luminance(a), luminance(b))
}

/// `fill` drawn over `background` (source-over in gamma space, from the unmultiplied colour of
/// `fill`). The result is opaque.
pub fn composite(fill: Color32, background: Color32) -> Color32 {
    let under = background.to_opaque();
    let [r, g, b, a] = fill.to_srgba_unmultiplied();
    let (over, rest) = (u32::from(a), 255 - u32::from(a));
    let channel = |top: u8, bottom: u8| ((u32::from(top) * over + u32::from(bottom) * rest + 127) / 255).min(255) as u8;
    Color32::from_rgb(channel(r, under.r()), channel(g, under.g()), channel(b, under.b()))
}

/// An opaque colour from 0..1 components, rounded and clamped; NaN reads as 0.
pub fn srgb(c: [f32; 3]) -> Color32 {
    let [r, g, b] = c.map(|v| if v.is_nan() { 0 } else { (v.clamp(0.0, 1.0) * 255.0).round() as u8 });
    Color32::from_rgb(r, g, b)
}

/// Black or white, whichever reads better on `ground`.
pub(crate) fn black_or_white(ground: Color32) -> Color32 {
    let l = luminance(ground);
    if luminance_ratio(l, 0.0) >= luminance_ratio(l, 1.0) { Color32::BLACK } else { Color32::WHITE }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stored premultiplied byte and its alpha round trip through the straight colour.
    #[test]
    fn composite_blends_the_unmultiplied_fill() {
        let fill = Color32::from_rgba_premultiplied(32, 32, 32, 128);
        assert_eq!(composite(fill, Color32::from_gray(1)), Color32::from_gray(33));
    }
}
