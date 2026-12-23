//! Whether what is typed finds a text.
use std::cell::RefCell;
use std::collections::HashMap;
use torno_ui_text::{Locale, bidi, each_english_message, language};

/// Other words that find a setting: what it was called before, and what else it is known as. By
/// its name as [`fold`] leaves it, in order.
const ALSO: &[(&str, &[&str])] = &[
    ("add torno to ai apps", &["make torno available to ai apps on this computer"]),
    ("agent pointer", &["agent cursor"]),
    ("analysis", &["show viewport analysis status"]),
    ("anti-aliasing", &["antialiasing", "msaa"]),
    ("antialiasing", &["antialiasing", "msaa"]),
    ("ask first", &["ask before changes", "ask every time"]),
    ("ask for project options first", &["project options dialog"]),
    ("assistant button in the application bar", &["show assistant button in application bar"]),
    ("availability", &["assistant controls"]),
    ("axes", &["axes", "signed axes", "axes (signed)"]),
    ("axes (signed)", &["axes", "signed axes", "axes (signed)"]),
    ("axis distances in measure", &["show x/y/z distances"]),
    ("center and midpoint guides", &["center and midpoint alignment guides", "centre and midpoint alignment guides"]),
    ("center-point arc follows the cursor", &["center point arc follows the cursor's direction", "centre point arc follows the cursor's direction"]),
    ("centre and midpoint guides", &["center and midpoint alignment guides", "centre and midpoint alignment guides"]),
    ("centre-point arc follows the cursor", &["center point arc follows the cursor's direction", "centre point arc follows the cursor's direction"]),
    ("conflict color", &["conflicting geometry in the conflict color", "conflicting geometry in the conflict colour"]),
    ("conflict colour", &["conflicting geometry in the conflict color", "conflicting geometry in the conflict colour"]),
    ("connect the last agent at start", &["connect the last-used agent when torno starts"]),
    ("curved surfaces", &["display quality"]),
    ("design", &["design defaults"]),
    ("dimension new shapes fully", &["dimension new shapes"]),
    ("do everything", &["allow everything"]),
    ("dock the chat", &["agent chat side"]),
    ("double-click a component to activate it", &["double-click a component to activate it, or to edit a linked one in place"]),
    ("far-axis step", &["far-axis rotation step (°)", "fine rotation"]),
    ("files from unknown programs", &["for files from unknown programs"]),
    ("fold items", &["fold viewport status items"]),
    ("follow the camera", &["turn the camera to sketches"]),
    ("free", &["free orbit"]),
    ("guides from sketch points too", &["alignment guides from end points and corners while drawing"]),
    ("hide glyphs zoomed out", &["hide constraint glyphs when zoomed out"]),
    ("hide the origin folder in new designs", &["hide origin by default"]),
    ("insert design lists open designs first", &["insert design lists the designs open in other tabs first"]),
    ("keep", &["keep the current view"]),
    ("let ai agents connect", &["let ai agents connect (control channel / mcp)"]),
    ("line up with other sketch points", &["line up with other sketch points while drawing"]),
    ("live details", &["live viewport details"]),
    ("make edits", &["allow model edits", "auto-allow model edits"]),
    ("model", &["traced"]),
    ("move by click or drag", &["move holes by clicking or dragging"]),
    ("near-axis step", &["near-axis rotation step (°)", "coarse rotation"]),
    ("only while the view is still", &["only when the view is still"]),
    ("open the chat at start", &["open the assistant panel when torno starts"]),
    ("perspective", &["perspective view"]),
    ("picture position", &["position"]),
    ("place from the sketch origin", &["also place them from the origin (fully constrained)"]),
    ("prefer movable points where they overlap", &["prefer movable sketch points when points overlap"]),
    ("quick measurement", &["quick measurement in the view's corner"]),
    ("reference geometry through bodies", &["show reference geometry through bodies"]),
    ("return to the view before", &["return to the previous view"]),
    ("reverse horizontal pan", &["reverse horizontal pan direction"]),
    ("reverse trackpad orbit", &["reverse trackpad orbit direction"]),
    ("reverse vertical pan", &["reverse vertical pan direction"]),
    ("run slow commands in the background", &["run agent commands in the background"]),
    ("same as above", &["as set above"]),
    ("section", &["show viewport section status"]),
    ("select other reaches hidden geometry", &["select hidden geometry with select other"]),
    ("shortcut again switches mode", &["pressing a tool's shortcut again switches its mode"]),
    ("show it in the 3d view", &["show the 3d mouse in the 3d view"]),
    ("show the agent's pointer", &["show agent pointer"]),
    ("show values beside their handles", &["show values beside their handles in the view"]),
    ("single surface analysis", &["use a single surface analysis"]),
    ("snap to centers", &["snap to face and edge centers", "snap to face and edge centres", "hole snapping"]),
    ("snap to centres", &["snap to face and edge centers", "snap to face and edge centres", "hole snapping"]),
    ("snap to where two guides cross", &["auto snap to recent centers and midpoints", "auto snap to recent centres and midpoints"]),
    ("speed", &["motion speed"]),
    ("state icons", &["sketch icons in the color of their state", "sketch icons in the colour of their state"]),
    ("step values with arrows and wheel", &["step values with the arrow keys and the wheel"]),
    ("supersampling", &["supersampling (ssaa)"]),
    ("theme", &["dark", "light", "appearance"]),
    ("tool at the cursor", &["show tool at cursor"]),
    ("turn about the world's up axis", &["turn around the vertical axis"]),
    ("turn the view while a sketch is edited", &["turn sketches with the 3d mouse"]),
    ("two-finger zoom while holding", &["zoom with two-finger scroll while holding"]),
    ("under cursor", &["under the cursor"]),
    ("unless turned", &["return unless rotated"]),
    ("update changed links when a tab comes back", &["update changed linked designs when a tab comes back"]),
    ("use joint motion handles for move", &["use joint motion handles for assembly move"]),
    ("view center", &["classic"]),
    ("view centre", &["classic"]),
    ("whole bodies", &["click selects whole bodies"]),
];

fn also(text: &str) -> &'static [&'static str] {
    let name = fold(text);
    ALSO.binary_search_by_key(&name.as_str(), |(name, _)| name).ok().and_then(|at| ALSO.get(at)).map_or(&[], |(_, words)| words)
}

/// `text` in lower case and with no marks, so that "preferences" finds "Préférences".
pub(super) fn fold(text: &str) -> String {
    const PLAIN: [(&str, &str); 13] = [
        ("a", "àáâãäåāăą"),
        ("ae", "æ"),
        ("c", "çćč"),
        ("e", "èéêëēĕėęě"),
        ("i", "ìíîïīĭį"),
        ("n", "ñńň"),
        ("o", "òóôõöōőŏ"),
        ("oe", "œ"),
        ("s", "śšş"),
        ("ss", "ß"),
        ("u", "ùúûüūŭůűų"),
        ("y", "ýÿ"),
        ("z", "źżž"),
    ];
    let mut out = String::with_capacity(text.len());
    for letter in text.chars().flat_map(char::to_lowercase) {
        match PLAIN.iter().find(|(_, marked)| !letter.is_ascii() && marked.contains(letter)) {
            Some((plain, _)) => out.push_str(plain),
            None => out.push(letter),
        }
    }
    out
}

/// Whether `text` has `query` at the start of a word, or anywhere if it is of three letters or
/// more. Letters scattered through it are not enough: a page has too many settings for that.
fn finds(query: &str, text: &str) -> bool {
    let query = fold(query);
    let letters = query.chars().count();
    if letters < 2 {
        return false;
    }
    let text = fold(text);
    text.match_indices(&query).any(|(at, _)| letters > 2 || !text[..at].ends_with(char::is_alphanumeric))
}

/// The texts of the interface in the language in use, and in English.
#[derive(Default)]
struct Translations {
    language: String,
    /// The English of what is shown. Two texts can be shown alike.
    english: HashMap<String, Vec<String>>,
    /// How an English text, in lower case, is shown.
    shown: HashMap<String, Vec<String>>,
}

impl Translations {
    fn read(language: &str) -> Self {
        let mut read = Self { language: language.to_owned(), ..Self::default() };
        let locale = Locale::for_language(language);
        each_english_message(|id, english| {
            let shown = locale.text(id);
            // One with values to fill in is never shown as it is written.
            if shown != english && !english.contains('{') {
                read.english.entry(shown.to_owned()).or_default().push(english.to_owned());
                read.shown.entry(english.to_lowercase()).or_default().push(shown.to_owned());
            }
        });
        read
    }

    /// Whether `query` finds the English of `text`, or something it was called before in either
    /// of the two languages.
    fn find(&self, query: &str, text: &str) -> bool {
        let before = |word: &&str| finds(query, word) || self.shown.get(&word.to_lowercase()).into_iter().flatten().any(|text| finds(query, text));
        self.english.get(text).into_iter().flatten().any(|english| finds(query, english) || also(english).iter().any(before))
    }
}

fn finds_english(query: &str, text: &str) -> bool {
    thread_local!(static READ: RefCell<Translations> = RefCell::default());
    READ.with_borrow_mut(|read| {
        if read.language != language() {
            *read = Translations::read(language());
        }
        read.find(query, text)
    })
}

/// Whether `query` finds `text`, as it is shown or in English.
pub(super) fn says(query: &str, text: &str) -> bool {
    !text.is_empty() && (finds(query, text) || finds_english(query, text))
}

/// Whether `query` finds a setting with the words `text`, by them or by its other names.
pub(super) fn matches(query: &str, text: &str) -> bool {
    // Hebrew and Arabic are typed in the order they are read and drawn in the one they are seen.
    says(query, text) || finds(&bidi::visual(query), text) || also(text).iter().any(|word| finds(query, word))
}

/// Whether what is typed finds any of `texts`. Nothing finds them all.
pub fn matches_text(query: &str, texts: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || texts.iter().any(|text| matches(&query, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_names_are_in_order_and_each_finds_its_setting() {
        assert!(ALSO.is_sorted_by(|a, b| a.0 < b.0), "the list is searched by halves");
        for (name, words) in ALSO {
            assert_eq!(*name, fold(name), "{name} is not as it is looked up");
            assert!(words.iter().all(|word| matches(word, name)), "{name}");
        }
    }

    #[test]
    fn two_letters_find_the_start_of_a_word_and_three_any_part() {
        assert!(finds("zo", "Reverse zoom direction"));
        assert!(!finds("oo", "Reverse zoom direction"));
        assert!(finds("oom", "Reverse zoom direction"));
        assert!(!finds("z", "Reverse zoom direction"));
    }
}
