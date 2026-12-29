// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bundled IBM Plex interface faces and symbol fallback configuration for `egui`.

use std::sync::Arc;

use egui::epaint::text::{FontTweak, VariationCoords};
use egui::{Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle};
use torno_ui_kit::type_face::{BOLD_FAMILY, MEDIUM_FAMILY, SEMIBOLD_FAMILY, SYMBOL_FALLBACK, sans_families, semibold};

/// Embedded IBM Plex Sans variable font bytes.
pub const PLEX_SANS: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/ibm-plex-sans/IBMPlexSans-Variable.ttf"));

/// Embedded IBM Plex Mono regular font bytes.
pub const PLEX_MONO: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/ibm-plex-mono/IBMPlexMono-Regular.ttf"));

/// Bundled sans-serif weight keys paired with their `wght` axis coordinates.
pub const WEIGHTS: [(&str, f32); 4] = [("plex-sans", 400.0), (MEDIUM_FAMILY, 500.0), (SEMIBOLD_FAMILY, 600.0), (BOLD_FAMILY, 700.0)];

/// Builds `egui` font definitions layering IBM Plex Sans (all four weights) and IBM Plex Mono
/// ahead of `egui`'s default fallback chains, with symbol fallback last in every sans family.
pub fn definitions() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let default_proportional = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();

    for ((key, weight), family) in WEIGHTS.into_iter().zip(sans_families()) {
        let mut data = FontData::from_static(PLEX_SANS);
        data.tweak = FontTweak { coords: VariationCoords::new([(b"wght", weight)]), ..FontTweak::default() };
        defs.font_data.insert(key.to_owned(), Arc::new(data));

        let mut chain = Vec::with_capacity(1 + default_proportional.len());
        chain.push(key.to_owned());
        chain.extend(default_proportional.iter().cloned());
        defs.families.insert(family, chain);
    }

    defs.font_data.insert("plex-mono".to_owned(), Arc::new(FontData::from_static(PLEX_MONO)));
    let mono_chain = defs.families.entry(FontFamily::Monospace).or_default();
    mono_chain.retain(|entry| entry != "plex-mono");
    mono_chain.insert(0, "plex-mono".to_owned());

    with_symbol_fallback(defs)
}

/// Ensures [`SYMBOL_FALLBACK`] appears once at the tail of every sans weight family when present
/// in `fonts.font_data`, leaving monospace and missing-symbol configurations unchanged.
pub fn with_symbol_fallback(mut fonts: FontDefinitions) -> FontDefinitions {
    if !fonts.font_data.contains_key(SYMBOL_FALLBACK) {
        return fonts;
    }
    for family in sans_families() {
        let chain = fonts.families.entry(family).or_default();
        chain.retain(|name| name != SYMBOL_FALLBACK);
        chain.push(SYMBOL_FALLBACK.to_owned());
    }
    fonts
}

/// Applies `fonts` to `ctx` and assigns the semibold sans family to [`TextStyle::Heading`] while
/// preserving each theme's heading size.
pub fn apply(ctx: &Context, fonts: FontDefinitions) {
    ctx.set_fonts(fonts);
    let heading_family = semibold(torno_theme::Tokens::get().font_heading).family;
    ctx.all_styles_mut(|style| {
        if let Some(heading) = style.text_styles.get_mut(&TextStyle::Heading) {
            *heading = FontId::new(heading.size, heading_family.clone());
        }
    });
}

/// Installs Torno's default IBM Plex font definitions and heading style onto `ctx`.
pub fn install(ctx: &Context) {
    apply(ctx, definitions());
}
