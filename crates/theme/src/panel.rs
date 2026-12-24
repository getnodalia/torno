// SPDX-License-Identifier: MIT OR Apache-2.0
//! Keeping floating panels readable over whatever is behind them.

use egui::Color32;
use nodalia_theme::Density;

use crate::color::{luminance, luminance_ratio};
use crate::{Tokens, is_dark};

/// The tallest an expanded wide panel host may be with controls and content on one row.
pub const PANEL_INLINE_MAX_HEIGHT: f32 = 2.0 * Density::REGULAR.control_height;

/// The contrast panel text must keep.
pub(crate) const TEXT_CONTRAST: f64 = 4.5;

/// `authored` with its panel surfaces and inks replaced by the built-in ones, which always read.
pub fn panel_fallback_tokens(authored: Tokens) -> Tokens {
    let known = if is_dark() { Tokens::dark() } else { Tokens::light() };
    let ground = known.file_background.to_opaque();
    Tokens {
        panel: ground,
        panel_header: ground,
        text: known.text,
        form_ink: known.text,
        dialog_label: known.text,
        text_dim: known.text_dim,
        form_dim: known.text_dim,
        ..authored
    }
}

/// Whether every panel ink reads on `fill` over any background from black to white, in either of
/// the blends [`panel_composite_bounds`] covers.
pub fn panel_surface_readable(fill: Color32, tokens: &Tokens) -> bool {
    let low = panel_composite_bounds(fill, Color32::BLACK).0;
    let high = panel_composite_bounds(fill, Color32::WHITE).1;
    let (ground_low, ground_high) = (luminance(low), luminance(high));
    [tokens.text, tokens.text_dim, tokens.form_ink, tokens.form_dim, tokens.dialog_label].into_iter().all(|ink| {
        let ink_low = luminance(panel_composite_bounds(ink, low).0);
        let ink_high = luminance(panel_composite_bounds(ink, high).1);
        if ink_low > ground_high {
            luminance_ratio(ink_low, ground_high) >= TEXT_CONTRAST
        } else {
            ink_high < ground_low && luminance_ratio(ink_high, ground_low) >= TEXT_CONTRAST
        }
    })
}

/// The lowest alpha in `floor..=255` at which `rgb` passes `readable`, which more opacity helps.
pub(crate) fn lowest_readable(rgb: [u8; 3], floor: u8, readable: impl Fn(Color32) -> bool) -> Option<Color32> {
    let [r, g, b] = rgb;
    let at = |a: u8| Color32::from_rgba_unmultiplied(r, g, b, a);
    if !readable(at(255)) {
        return None;
    }
    let (mut low, mut high) = (floor, u8::MAX);
    while low < high {
        let middle = low + (high - low) / 2;
        if readable(at(middle)) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    Some(at(low))
}

/// The thinnest readable version of `fill` at or above the `requested` opacity (0 to 1).
pub fn panel_surface_fill(fill: Color32, tokens: &Tokens, requested: f32) -> Option<Color32> {
    if !(0.0..=1.0).contains(&requested) {
        return None;
    }
    let [r, g, b, _] = fill.to_srgba_unmultiplied();
    lowest_readable([r, g, b], (requested * 255.0).ceil() as u8, |candidate| panel_surface_readable(candidate, tokens))
}

/// Per-channel bounds of what the premultiplied `source` over `background` can look like, whether
/// the renderer blends in gamma space or linear light, with half a step of dithering on the source.
pub fn panel_composite_bounds(source: Color32, background: Color32) -> (Color32, Color32) {
    if source.a() == u8::MAX {
        return (source, source);
    }
    let alpha = f64::from(source.a()) / 255.0;
    let bounds = |channel: u8, under: u8| {
        let under = f64::from(under) / 255.0;
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for dither in [-0.5, 0.0, 0.5] {
            let top = ((f64::from(channel) + dither) / 255.0).clamp(0.0, 1.0);
            let cover = (alpha + dither.abs() * -dither.signum() / 255.0).clamp(0.0, 1.0);
            let gamma = top + under * (1.0 - cover);
            let behind = torno_color::srgb::decode(under) * (1.0 - cover);
            // Linear light, from the premultiplied value as stored or from the straight colour.
            let stored = torno_color::srgb::encode(torno_color::srgb::decode(top) + behind);
            let straight = if cover > 0.0 { (top / cover).min(1.0) } else { 0.0 };
            let straight = torno_color::srgb::encode(torno_color::srgb::decode(straight) * cover + behind);
            for value in [gamma, stored, straight] {
                low = low.min(value);
                high = high.max(value);
            }
        }
        ((low * 255.0).clamp(0.0, 255.0).floor() as u8, (high * 255.0).clamp(0.0, 255.0).ceil() as u8)
    };
    let (r, g, b) = (bounds(source.r(), background.r()), bounds(source.g(), background.g()), bounds(source.b(), background.b()));
    (Color32::from_rgb(r.0, g.0, b.0), Color32::from_rgb(r.1, g.1, b.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fill can read when blended in gamma space and not when blended in linear light.
    #[test]
    fn readability_covers_linear_light_blending() {
        let tokens = Tokens::dark();
        let inks = [tokens.text, tokens.text_dim, tokens.form_ink, tokens.form_dim, tokens.dialog_label];
        let [r, g, b, _] = tokens.panel.to_srgba_unmultiplied();
        let fill = panel_surface_fill(tokens.panel, &tokens, 0.5).unwrap_or(Color32::from_rgb(r, g, b));
        assert!(panel_surface_readable(fill, &tokens));
        let white = panel_composite_bounds(fill, Color32::WHITE).1;
        for ink in inks {
            assert!(crate::contrast_ratio(ink, white) >= TEXT_CONTRAST);
        }
    }
}
