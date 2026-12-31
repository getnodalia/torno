// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a query finds: folded text, the English behind a translated label, and other names.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};

/// The most characters of a query or a value that are looked at.
pub(super) const MAX_CHARS: usize = 256;

/// Other words for the same thing. A query using one of a group also tries the others. These are
/// Torno's own; add to a group rather than copying a list from elsewhere.
const SAME_THING: &[&[&str]] = &[
    &["anti-aliasing", "antialiasing", "msaa", "smoothing"],
    &["appearance", "dark", "dark mode", "theme"],
    &["autosave", "auto-save", "automatic saving"],
    &["center", "centre"],
    &["color", "colour"],
    &["cursor", "pointer"],
    &["font", "typeface"],
    &["gray", "grey"],
    &["hotkey", "keybinding", "shortcut"],
    &["language", "locale"],
    &["mouse wheel", "scroll wheel"],
    &["ribbon", "toolbar"],
    &["telemetry", "usage data"],
    &["update", "upgrade"],
];

/// The longer names settings had before their labels were cut short, by message id. People who
/// learned a setting by its old name still find it by it, in every language.
const FORMER_NAMES: &[(&str, &str)] = &[
    ("Section", "Show viewport section status"),
    ("ai.prefs.pointer_speed", "Motion speed"),
    ("joint_move.coarse", "Near-axis rotation step (°)"),
    ("joint_move.fine", "Far-axis rotation step (°)"),
    ("prefs.curved_surfaces", "Display quality"),
    ("prefs.graphics_page.fold_items", "Fold viewport status items"),
    ("prefs.graphics_page.live_details", "Live viewport details"),
    ("prefs.graphics_page.quick_measure", "Quick measurement in the view's corner"),
    ("prefs.graphics_page.supersampling", "Supersampling (SSAA)"),
    ("prefs.graphics_page.supersampling_adaptive", "Only when the view is still"),
    ("prefs.sketch.align_points", "Line up with other sketch points while drawing"),
    ("prefs.sketch.auto_locate", "Also place them from the origin (fully constrained)"),
    ("prefs.sketch.center_arc", "Center point arc follows the cursor's direction"),
    ("prefs.sketch.conflict_colour", "Conflicting geometry in the conflict color"),
    ("prefs.sketch.exit_keep", "Keep the current view"),
    ("prefs.sketch.exit_previous", "Return to the previous view"),
    ("prefs.sketch.exit_unless_rotated", "Return unless rotated"),
    ("prefs.sketch.hide_glyphs", "Hide constraint glyphs when zoomed out"),
    ("prefs.sketch.prefer_free_points", "Prefer movable sketch points when points overlap"),
    ("prefs.sketch.project_options", "Project options dialog"),
    ("prefs.sketch.recent_snap", "Auto snap to recent centers and midpoints"),
    ("prefs.sketch.select_other_hidden", "Select hidden geometry with Select Other"),
    ("prefs.sketch.shortcut_cycles_modes", "Pressing a tool's shortcut again switches its mode"),
    ("prefs.sketch.state_icons", "Sketch icons in the color of their state"),
    ("prefs.sketch.tracking_guides", "Center and midpoint alignment guides"),
    ("prefs.sketch.tracking_points", "Alignment guides from end points and corners while drawing"),
    ("prefs.sketch.whole_bodies", "Click selects whole bodies"),
    ("prefs.stand_up_unknown", "For files from unknown programs"),
    ("prefs.under_cursor", "Under the cursor"),
    ("settings.measure_axis_distances", "Show X/Y/Z distances"),
    ("ui.analysis", "Show viewport analysis status"),
    ("ui.hide_origin_by_default", "Hide origin by default"),
    ("ui.step_values", "Step values with the arrow keys and the wheel"),
];

/// Lower case without Latin diacritics, ligatures spelled out.
pub(super) fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
            'ñ' | 'ń' | 'ņ' | 'ň' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
            'ý' | 'ÿ' | 'ŷ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
            'æ' => "ae",
            'œ' => "oe",
            'ß' => "ss",
            // Marks of decomposed text.
            '\u{300}'..='\u{36f}' => "",
            other => {
                out.push(other);
                continue;
            }
        };
        out.push_str(plain);
    }
    out
}

/// Whether the folded `needle` is in the folded `hay`: one letter finds nothing, two must start
/// a word.
fn found(needle: &str, hay: &str) -> bool {
    match needle.chars().count() {
        0 | 1 => false,
        2 => hay.match_indices(needle).any(|(at, _)| !hay[..at].chars().next_back().is_some_and(char::is_alphanumeric)),
        _ => hay.contains(needle),
    }
}

/// Folded translated text, to the folded English messages it stands for.
type English = BTreeMap<String, Vec<String>>;

fn english() -> Arc<English> {
    static CACHE: RwLock<BTreeMap<&'static str, Arc<English>>> = RwLock::new(BTreeMap::new());
    let language = torno_ui_text::language();
    if let Some(known) = CACHE.read().unwrap_or_else(PoisonError::into_inner).get(language) {
        return known.clone();
    }
    let mut messages = Vec::new();
    torno_ui_text::each_english_message(|id, text| {
        // A message with a placeholder is never a label.
        if !text.contains('{') {
            messages.push((id.to_owned(), fold(text)));
            // An id that is a phrase is what the label said when it was first written.
            if id.contains(' ') && fold(id) != fold(text) {
                messages.push((id.to_owned(), fold(id)));
            }
        }
    });
    let mut map = English::new();
    for (id, text) in messages {
        map.entry(fold(torno_ui_text::tr(&id))).or_default().push(text);
    }
    let map = Arc::new(map);
    // Empty means the catalogs are not installed yet.
    if !map.is_empty() {
        CACHE.write().unwrap_or_else(PoisonError::into_inner).insert(language, map.clone());
    }
    map
}

/// The query as it is compared: trimmed, bounded, folded.
pub(super) fn needle(query: &str) -> String {
    let bounded: String = query.trim().chars().take(MAX_CHARS).collect();
    fold(&bounded)
}

/// `needle` with each word of a group swapped for the others, in English and in this language.
fn other_names(needle: &str) -> Vec<String> {
    let mut names = Vec::new();
    for group in SAME_THING {
        for word in *group {
            let Some(at) = needle.find(word) else { continue };
            let before = needle[..at].chars().next_back();
            let after = needle[at + word.len()..].chars().next();
            if before.is_some_and(char::is_alphanumeric) || after.is_some_and(char::is_alphanumeric) {
                continue;
            }
            for other in group.iter().filter(|o| *o != word) {
                let name = format!("{}{other}{}", &needle[..at], &needle[at + word.len()..]);
                let translated = fold(torno_ui_text::tr_label(&name));
                if translated != name {
                    names.push(translated);
                }
                names.push(name);
            }
        }
    }
    names
}

/// Matches `text` (as given, translated, or by its English) without other names.
pub(super) fn plainly(needle: &str, text: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let bounded: String = text.chars().take(MAX_CHARS).collect();
    let shown = fold(&bounded);
    found(needle, &shown)
        || found(needle, &fold(torno_ui_text::tr_label(&bounded)))
        || english().get(&shown).is_some_and(|sources| sources.iter().any(|s| found(needle, s)))
}

/// Whether `text` is the label of a setting whose former name holds `needle`. Three words of it at
/// least, or all of it: a shorter query is about what the settings are called now.
fn formerly(needle: &str, text: &str) -> bool {
    let several = needle.split_whitespace().nth(2).is_some();
    FORMER_NAMES.iter().any(|(id, name)| {
        let name = fold(name);
        (name == needle || several && name.contains(needle))
            && (torno_ui_text::tr(id) == text || torno_ui_text::tr_label(text) == torno_ui_text::tr(id))
    })
}

/// Matches the label of a setting, by its other names too.
pub(super) fn label(needle: &str, text: &str) -> bool {
    plainly(needle, text) || formerly(needle, text) || other_names(needle).iter().any(|name| plainly(name, text))
}

/// Whether a query finds any of `texts`.
pub fn matches_text(query: &str, texts: &[&str]) -> bool {
    let needle = needle(query);
    needle.is_empty() || texts.iter().any(|text| label(&needle, text))
}
