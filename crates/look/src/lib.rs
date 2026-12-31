// SPDX-License-Identifier: MIT OR Apache-2.0
//! Torno's visual identity assets and installers: icon sets, code-drawn glyphs, compass axis tips,
//! agent cursor painting, bundled Nodalia Arco fonts, and built-in themes.

pub mod compass;
pub mod fonts;
pub mod glyphs;
pub mod icons;
pub mod pointer;
mod settings;
pub mod themes;

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

/// Registers the process-wide static icon, glyph, built-in theme and settings name tables with `torno-ui-kit`.
///
/// Safe to call more than once.
pub fn install_tables() {
    icons::install();
    glyphs::install();
    themes::install();
    settings::install();
}

/// Registers all static visual tables and installs Torno's Nodalia Arco fonts on `ctx`.
///
/// Safe to call repeatedly across contexts or frames.
pub fn install(ctx: &egui::Context) {
    install_tables();
    fonts::install(ctx);
}
