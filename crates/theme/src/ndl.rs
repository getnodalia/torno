// SPDX-License-Identifier: MIT OR Apache-2.0
//! Nodalia Design as Torno uses it: the engineering palette with Torno's accent.

use egui::Color32;
use nodalia_theme::{Accent, Mode, Palette, Rgba, engineering};

use crate::Tokens;

/// The engineering palette with another accent; the engineering dark surfaces are the lifted ones.
pub(crate) const fn accented(dark: bool, accent: Accent) -> Palette {
    if dark { engineering::lifted_dark(Mode::Dark.palette_with(accent)) } else { Mode::Light.palette_with(accent) }
}

/// The NDL palette with Torno's accent.
pub const fn palette(dark: bool) -> Palette {
    accented(dark, Accent::Torno)
}

/// An NDL colour as an opaque egui colour; its alpha is ignored.
pub const fn c(rgba: Rgba) -> Color32 {
    Color32::from_rgb(rgba.r, rgba.g, rgba.b)
}

/// Viewport background, grid and major grid of the built-in palettes.
pub const fn viewport(dark: bool) -> [Color32; 3] {
    let t = if dark { Tokens::dark() } else { Tokens::light() };
    [t.viewport_top, t.grid, t.grid_major]
}
