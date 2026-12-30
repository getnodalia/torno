// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bundled Nodalia Arco interface faces and symbol fallback configuration for `egui`.

use std::sync::Arc;

use egui::{Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle};
use torno_ui_kit::type_face::{BOLD_FAMILY, MEDIUM_FAMILY, SEMIBOLD_FAMILY, SYMBOL_FALLBACK, sans_families, semibold};

/// Embedded Nodalia Arco Técnica faces: regular, medium, semibold and bold.
pub const ARCO_TECNICA: [&[u8]; 4] = nodalia_arco::TECHNICAL;

/// Embedded Nodalia Arco Mono regular font bytes.
pub const ARCO_MONO: &[u8] = nodalia_arco::MONO;

/// Bundled sans-serif keys, in the order of [`ARCO_TECNICA`], paired with their weight.
pub const WEIGHTS: [(&str, f32); 4] = [("arco-tecnica", 400.0), (MEDIUM_FAMILY, 500.0), (SEMIBOLD_FAMILY, 600.0), (BOLD_FAMILY, 700.0)];

/// Builds `egui` font definitions layering Nodalia Arco Técnica (all four weights) and Nodalia Arco
/// Mono ahead of `egui`'s default fallback chains, with symbol fallback last in every sans family.
pub fn definitions() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let default_proportional = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();

    for (((key, _), face), family) in WEIGHTS.into_iter().zip(ARCO_TECNICA).zip(sans_families()) {
        defs.font_data.insert(key.to_owned(), Arc::new(FontData::from_static(face)));

        let mut chain = Vec::with_capacity(1 + default_proportional.len());
        chain.push(key.to_owned());
        chain.extend(default_proportional.iter().cloned());
        defs.families.insert(family, chain);
    }

    defs.font_data.insert("arco-mono".to_owned(), Arc::new(FontData::from_static(ARCO_MONO)));
    let mono_chain = defs.families.entry(FontFamily::Monospace).or_default();
    mono_chain.retain(|entry| entry != "arco-mono");
    mono_chain.insert(0, "arco-mono".to_owned());

    // Korean, Arabic and Armenian in Arco's own drawing, right behind it.
    nodalia_arco::scripts!(egui, defs);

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

/// Installs Torno's default Nodalia Arco font definitions and heading style onto `ctx`.
pub fn install(ctx: &Context) {
    apply(ctx, definitions());
}
