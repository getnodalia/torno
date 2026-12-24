//! The weights of the interface's letter, the names its faces go by and, for the web, when the
//! faces of other scripts are fetched.
//!
//! There are no faces here: the app has them and installs them. What draws with a weight needs its
//! family bound first, with [`with_weight_families`] in the app's own definitions or with
//! [`install_weight_families`] where there are none.
use egui::{Context, FontDefinitions, FontFamily, FontId, LayerId, RichText, Shape};
use nodalia_theme::engineering;
use torno_ui_text::effective_language;

/// The families of the weights, which are those of the whole engineering suite.
pub const MEDIUM_FAMILY: &str = engineering::MEDIUM;
pub const SEMIBOLD_FAMILY: &str = engineering::SEMIBOLD;
pub const BOLD_FAMILY: &str = engineering::BOLD;

const WEIGHTS: &[&str] = &[MEDIUM_FAMILY, SEMIBOLD_FAMILY, BOLD_FAMILY];

fn family(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

/// The families the interface is written in, from the lightest.
pub fn sans_families() -> [FontFamily; 4] {
    [FontFamily::Proportional, family(MEDIUM_FAMILY), family(SEMIBOLD_FAMILY), family(BOLD_FAMILY)]
}

/// `fonts` with the weights it lacks drawn by its regular faces.
pub fn with_weight_families(mut fonts: FontDefinitions) -> FontDefinitions {
    let regular = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for weight in WEIGHTS {
        fonts.families.entry(family(weight)).or_insert_with(|| regular.clone());
    }
    fonts
}

/// Gives a context without faces of its own the weights, all with egui's. It replaces the fonts of
/// `ctx`, since egui does not tell which it will use: with faces, use [`with_weight_families`].
pub fn install_weight_families(ctx: &Context) {
    ctx.set_fonts(with_weight_families(FontDefinitions::default()));
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, family(MEDIUM_FAMILY))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, family(SEMIBOLD_FAMILY))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, family(BOLD_FAMILY))
}

/// The weights for a [`RichText`], which keeps its size and colour.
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
        self.family(family(name))
    }
}

// The names of the faces in the app's definitions.

/// The face the user chose for the interface, before all the others.
pub const UI_FONT: &str = "ui_font";
/// Japanese, and the Chinese characters its face has.
pub const CJK_FALLBACK: &str = "cjk_fallback";
/// Chinese: a Japanese face has no simplified characters.
pub const CHINESE_FALLBACK: &str = "chinese_fallback";
pub const HANGUL_FALLBACK: &str = "hangul_fallback";
pub const THAI_FALLBACK: &str = "thai_fallback";
pub const HEBREW_FALLBACK: &str = "hebrew_fallback";
/// Arabic. The Latin face stays before it and draws the spaces and digits, so that every Arabic
/// word is shaped whole ([`torno_ui_text::bidi`]).
pub const ARABIC_FALLBACK: &str = "arabic_fallback";
/// The face egui has inside, for the symbols no other draws.
pub const SYMBOL_FALLBACK: &str = "Hack";

/// The order the faces of other scripts are looked up in, for an interface in `language`.
///
/// The language's own comes first even where another has its characters: a word that takes
/// characters of two faces has them at two heights, and an Arabic letter of a face that cannot
/// join it stands alone.
pub fn fallback_order(language: &str) -> [&'static str; 6] {
    let mut order = [CJK_FALLBACK, CHINESE_FALLBACK, HANGUL_FALLBACK, THAI_FALLBACK, HEBREW_FALLBACK, ARABIC_FALLBACK];
    let own = match language {
        "zh" | "zh-TW" => CHINESE_FALLBACK,
        "ko" => HANGUL_FALLBACK,
        "ar" => ARABIC_FALLBACK,
        _ => CJK_FALLBACK,
    };
    // A stable sort: the others stay as they are.
    order.sort_by_key(|face| *face != own);
    order
}

/// The languages the web app has to fetch a face for.
pub const CJK_LANGUAGES: &[&str] = &["ja", "zh", "zh-TW", "ko"];

pub fn needs_cjk_font(language: &str) -> bool {
    CJK_LANGUAGES.contains(&language)
}

/// Whether `text` has Japanese or Chinese characters, or their punctuation. Korean has a face of
/// its own and does not count.
pub fn has_cjk(text: &str) -> bool {
    text.chars().any(|letter| {
        matches!(letter,
            '\u{3000}'..='\u{30FF}' // punctuation and both kana
            | '\u{31F0}'..='\u{31FF}' // more katakana
            | '\u{3400}'..='\u{4DBF}' // ideographs, extension A
            | '\u{4E00}'..='\u{9FFF}' // ideographs
            | '\u{F900}'..='\u{FAFF}' // compatibility ideographs
            | '\u{FF00}'..='\u{FFEF}' // full and half width
        )
    })
}

/// Whether something drawn so far in this frame [`has_cjk`]: the name of a file or a text can,
/// whatever the language of the interface.
pub fn painted_cjk(ctx: &Context) -> bool {
    fn in_shape(shape: &Shape) -> bool {
        match shape {
            Shape::Text(text) => has_cjk(text.galley.text()),
            Shape::Vec(shapes) => shapes.iter().any(in_shape),
            _ => false,
        }
    }
    let mut layers: Vec<LayerId> = ctx.memory(|memory| memory.layer_ids().collect());
    layers.push(LayerId::background());
    ctx.graphics(|graphics| layers.iter().filter_map(|layer| graphics.get(*layer)).any(|list| list.all_entries().any(|entry| in_shape(&entry.shape))))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CjkFontStatus {
    #[default]
    Unloaded,
    Loading,
    Installed,
    Failed,
}

/// When the web app fetches the face of another script. It only decides: the app fetches.
#[derive(Debug, Default)]
pub struct CjkFontLoader {
    status: CjkFontStatus,
    /// The language chosen, while the interface is in English because its face did not come.
    chosen: Option<String>,
}

impl CjkFontLoader {
    pub fn status(&self) -> CjkFontStatus {
        self.status
    }

    /// Told in every frame the language of the interface and whether its face is there. Returns
    /// whether to fetch it now. Without the face the interface goes to English until the app is
    /// opened again, and the language chosen is kept.
    pub fn tick(&mut self, language: &mut String, ready: bool) -> bool {
        // Another language was chosen since: that is the one to keep, and it can be tried.
        if language != "en" && self.chosen.take().is_some() && self.status == CjkFontStatus::Failed {
            self.status = CjkFontStatus::Unloaded;
        }
        if !needs_cjk_font(effective_language(language)) {
            return false;
        }
        if ready {
            self.status = CjkFontStatus::Installed;
            return false;
        }
        if self.status == CjkFontStatus::Failed {
            self.go_english(language);
        }
        // Installed counts: it was the face of another of the languages.
        let fetch = matches!(self.status, CjkFontStatus::Unloaded | CjkFontStatus::Installed);
        if fetch {
            self.status = CjkFontStatus::Loading;
        }
        fetch
    }

    /// Whether to look for text that needs the face ([`painted_cjk`]).
    pub fn watching_text(&self) -> bool {
        self.status == CjkFontStatus::Unloaded
    }

    /// Told that there is such text. Returns whether to fetch the face, which is tried once.
    pub fn text_needs_font(&mut self) -> bool {
        let fetch = self.watching_text();
        if fetch {
            self.status = CjkFontStatus::Loading;
        }
        fetch
    }

    /// Told how the fetch went.
    pub fn finished(&mut self, installed: bool, language: &mut String) {
        self.status = if installed { CjkFontStatus::Installed } else { CjkFontStatus::Failed };
        if !installed && needs_cjk_font(effective_language(language)) {
            self.go_english(language);
        }
    }

    fn go_english(&mut self, language: &mut String) {
        self.chosen = Some(std::mem::replace(language, "en".to_owned()));
    }

    /// The language to save: the one chosen, whatever the interface is in now.
    pub fn persisted_language<'a>(&'a self, live: &'a str) -> &'a str {
        self.chosen.as_deref().unwrap_or(live)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kit sets every weight on a bare context with no host faces: binding the weight
    /// families to egui's own faces is enough, and the weights keep size and colour.
    #[test]
    fn the_kit_sets_type_with_egui_faces_when_no_host_fonts_are_installed() {
        let ctx = egui::Context::default();
        install_weight_families(&ctx);
        let ink = egui::Color32::from_rgb(10, 20, 30);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for (text, expected) in [
                (egui::RichText::new("Medium").color(ink).size(16.0).medium(), medium(16.0)),
                (egui::RichText::new("Semibold").color(ink).size(16.0).semibold(), semibold(16.0)),
                (egui::RichText::new("Bold").color(ink).size(16.0).bold_face(), bold(16.0)),
            ] {
                ui.label(text.clone());
                let galley = egui::WidgetText::from(text).into_galley(ui, None, f32::INFINITY, egui::TextStyle::Body);
                assert_eq!(galley.job.sections[0].format.font_id, expected);
                assert_eq!(galley.job.sections[0].format.color, ink);
            }
        });
        output.textures_delta.clear();
        let defaults = egui::FontDefinitions::default();
        let installed = ctx.fonts(|f| f.definitions().families.clone());
        for family in sans_families() {
            assert_eq!(installed[&family], defaults.families[&egui::FontFamily::Proportional], "{family:?} draws with egui's faces");
        }
        let width = |font: egui::FontId| ctx.fonts_mut(|f| f.layout_no_wrap("Chamfer".into(), font, ink).size().x);
        assert_eq!(width(semibold(16.0)), width(egui::FontId::proportional(16.0)), "no host face: every weight is egui's regular face");
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&bold(14.0), "Chamfer")));
    }

    /// A kit widget that sets its name in semibold draws it on a bare context after only
    /// [`install_weight_families`]; without that call the weight family is unbound and egui has no
    /// face to draw the name with.
    #[test]
    fn a_kit_widget_draws_on_a_bare_context_once_the_weights_are_bound() {
        let ctx = egui::Context::default();
        install_weight_families(&ctx);
        let mut name = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let status = crate::StatusHeader { icon: "", text: "Fully constrained", complete: true, fraction: 1.0 };
            crate::status_header(ui, "type_face", "Bracket", status);
            name = painted_text(&ctx).into_iter().find(|(text, _)| text == "Bracket").map(|(_, font)| font);
        });
        output.textures_delta.clear();
        let Some(font) = name else { panic!("the name is painted") };
        assert_eq!(font.family, semibold(1.0).family, "the name is set in semibold");
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, "Bracket")), "a face draws the semibold name");
        let bare = egui::Context::default();
        bare.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        assert!(!bare.fonts(|f| f.definitions().families.contains_key(&font.family)), "a bare context has no semibold family");
        assert!(!bare.fonts_mut(|f| f.has_glyphs(&font, "Bracket")), "without the binding no face draws the name");
    }

    fn painted_text(ctx: &egui::Context) -> Vec<(String, FontId)> {
        let layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
        let mut found = Vec::new();
        ctx.graphics(|g| {
            for list in layers.iter().filter_map(|l| g.get(*l)) {
                for clipped in list.all_entries() {
                    if let egui::Shape::Text(t) = &clipped.shape
                        && let Some(section) = t.galley.job.sections.first()
                    {
                        found.push((t.galley.job.text.clone(), section.format.font_id.clone()));
                    }
                }
            }
        });
        found
    }

    /// A family the host already bound keeps its own list.
    #[test]
    fn weight_families_keep_what_the_host_bound() {
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(semibold(1.0).family, vec!["host-semibold".to_owned()]);
        let bound = with_weight_families(fonts);
        assert_eq!(bound.families[&semibold(1.0).family], ["host-semibold"]);
        assert_eq!(bound.families[&medium(1.0).family], bound.families[&egui::FontFamily::Proportional]);
    }

    #[test]
    fn cjk_text_is_recognised() {
        for cjk in ["テスト", "ひらがな", "部品", "ﾃｽﾄ", "Bracket（改）", "Plate 板"] {
            assert!(has_cjk(cjk), "{cjk} has CJK characters");
        }
        for other in ["", "Bracket", "Ø12 × 3 mm", "Größe", "Привет", "한국어", "émoji ✓"] {
            assert!(!has_cjk(other), "{other} has no CJK characters the fallback draws");
        }
    }

    /// The painted-text check finds CJK in the frame's labels and nothing else.
    #[test]
    fn painted_cjk_sees_labels_in_the_frame() {
        let ctx = egui::Context::default();
        let run = |text: &'static str| {
            let mut seen = false;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.label(text);
                seen = painted_cjk(ui.ctx());
            });
            out.textures_delta.clear();
            seen
        };
        assert!(!run("Untitled"));
        assert!(run("テスト"));
    }
}
