// SPDX-License-Identifier: MIT OR Apache-2.0
//! Font families, script fallbacks and the on-demand CJK face.

use egui::epaint::Shape;
use egui::{Context, FontDefinitions, FontFamily, FontId, RichText};

pub const MEDIUM_FAMILY: &str = nodalia_theme::engineering::MEDIUM;
pub const SEMIBOLD_FAMILY: &str = nodalia_theme::engineering::SEMIBOLD;
pub const BOLD_FAMILY: &str = nodalia_theme::engineering::BOLD;

/// Proportional, medium, semibold and bold, in that order.
pub fn sans_families() -> [FontFamily; 4] {
    [FontFamily::Proportional, FontFamily::Name(MEDIUM_FAMILY.into()), FontFamily::Name(SEMIBOLD_FAMILY.into()), FontFamily::Name(BOLD_FAMILY.into())]
}

/// Gives every weight family the definitions lack a copy of the proportional faces.
pub fn with_weight_families(mut fonts: FontDefinitions) -> FontDefinitions {
    let proportional = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for family in sans_families().into_iter().skip(1) {
        fonts.families.entry(family).or_insert_with(|| proportional.clone());
    }
    fonts
}

/// Applies [`with_weight_families`] to the context's current fonts (or the default definitions
/// when called before the first frame).
pub fn install_weight_families(ctx: &Context) {
    if ctx.cumulative_pass_nr() == 0 {
        ctx.set_fonts(with_weight_families(FontDefinitions::default()));
        return;
    }
    let current = ctx.fonts(|fonts| fonts.definitions().clone());
    let filled = with_weight_families(current.clone());
    if filled != current {
        ctx.set_fonts(filled);
    }
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM_FAMILY.into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD_FAMILY.into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD_FAMILY.into()))
}

/// The kit's weights for rich text.
pub trait RichTextExt: Sized {
    #[doc(hidden)]
    fn weight(self, name: &str) -> Self;

    fn medium(self) -> Self {
        self.weight(MEDIUM_FAMILY)
    }

    fn semibold(self) -> Self {
        self.weight(SEMIBOLD_FAMILY)
    }

    fn bold_face(self) -> Self {
        self.weight(BOLD_FAMILY)
    }
}

impl RichTextExt for RichText {
    fn weight(self, name: &str) -> Self {
        self.family(FontFamily::Name(name.into()))
    }
}

// Font data keys: hosts insert their faces under these names.
pub const UI_FONT: &str = "ui_font";
pub const CJK_FALLBACK: &str = "cjk_fallback";
pub const CHINESE_FALLBACK: &str = "chinese_fallback";
pub const HANGUL_FALLBACK: &str = "hangul_fallback";
pub const THAI_FALLBACK: &str = "thai_fallback";
pub const HEBREW_FALLBACK: &str = "hebrew_fallback";
pub const ARABIC_FALLBACK: &str = "arabic_fallback";
/// egui's monospace face, the last resort for symbols.
pub const SYMBOL_FALLBACK: &str = "Hack";

/// The script fallbacks with the language's own script first.
pub fn fallback_order(language: &str) -> [&'static str; 6] {
    let mut order = [CJK_FALLBACK, CHINESE_FALLBACK, HANGUL_FALLBACK, THAI_FALLBACK, HEBREW_FALLBACK, ARABIC_FALLBACK];
    let own = match language {
        "zh" | "zh-TW" => CHINESE_FALLBACK,
        "ko" => HANGUL_FALLBACK,
        "ar" => ARABIC_FALLBACK,
        _ => CJK_FALLBACK,
    };
    if let Some(at) = order.iter().position(|name| *name == own)
        && let Some(front) = order.get_mut(..=at)
    {
        front.rotate_right(1);
    }
    order
}

pub const CJK_LANGUAGES: &[&str] = &["ja", "ko", "zh", "zh-TW"];

pub fn needs_cjk_font(language: &str) -> bool {
    CJK_LANGUAGES.contains(&language)
}

/// Whether the text has kana or ideographs. Hangul alone does not count: it has its own fallback.
pub fn has_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{3000}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}')
    })
}

fn shape_has_cjk(shape: &Shape, depth: u8) -> bool {
    match shape {
        Shape::Text(text) => has_cjk(text.galley.text()),
        Shape::Vec(shapes) => depth < 8 && shapes.iter().any(|s| shape_has_cjk(s, depth + 1)),
        _ => false,
    }
}

/// Whether anything painted so far in this pass needs the CJK face: the background layer and
/// every area egui knows. Stops at the first hit.
pub fn painted_cjk(ctx: &Context) -> bool {
    let mut layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    let background = egui::LayerId::background();
    if !layers.contains(&background) {
        layers.push(background);
    }
    ctx.graphics(|graphics| {
        layers.iter().any(|layer| graphics.get(*layer).is_some_and(|list| list.all_entries().any(|s| shape_has_cjk(&s.shape, 0))))
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CjkFontStatus {
    #[default]
    Unloaded,
    Loading,
    Installed,
    Failed,
}

/// Drives the download of the CJK face for a host that fetches it on demand (the web build).
#[derive(Debug, Default)]
pub struct CjkFontLoader {
    status: CjkFontStatus,
    /// The language the user chose, kept while English stands in after a failed download.
    chosen: Option<String>,
}

impl CjkFontLoader {
    pub fn status(&self) -> CjkFontStatus {
        self.status
    }

    /// Call once per frame. `ready` says the face is present. True means "start fetching now".
    pub fn tick(&mut self, language: &mut String, ready: bool) -> bool {
        // A different choice after a failure deserves another try.
        if self.status == CjkFontStatus::Failed && language != "en" && self.chosen.as_deref() != Some(language.as_str()) {
            self.status = CjkFontStatus::Unloaded;
            self.chosen = None;
        }
        if !needs_cjk_font(torno_ui_text::effective_language(language)) {
            return false;
        }
        if ready {
            self.status = CjkFontStatus::Installed;
            return false;
        }
        match self.status {
            CjkFontStatus::Failed => {
                self.fall_back(language);
                false
            }
            CjkFontStatus::Unloaded | CjkFontStatus::Installed => {
                self.status = CjkFontStatus::Loading;
                true
            }
            CjkFontStatus::Loading => false,
        }
    }

    fn fall_back(&mut self, language: &mut String) {
        if language != "en" {
            self.chosen = Some(std::mem::replace(language, "en".to_owned()));
        }
    }

    /// True while nothing has been fetched: the host should check [`painted_cjk`].
    pub fn watching_text(&self) -> bool {
        self.status == CjkFontStatus::Unloaded
    }

    /// Text (a file name, a document) needs the face. True once: "start fetching".
    pub fn text_needs_font(&mut self) -> bool {
        let start = self.status == CjkFontStatus::Unloaded;
        if start {
            self.status = CjkFontStatus::Loading;
        }
        start
    }

    pub fn finished(&mut self, installed: bool, language: &mut String) {
        if installed {
            self.status = CjkFontStatus::Installed;
            return;
        }
        self.status = CjkFontStatus::Failed;
        if needs_cjk_font(torno_ui_text::effective_language(language)) {
            self.fall_back(language);
        }
    }

    /// What to save in preferences: a failed download never overwrites the user's choice.
    pub fn persisted_language<'a>(&'a self, live: &'a str) -> &'a str {
        self.chosen.as_deref().unwrap_or(live)
    }
}
