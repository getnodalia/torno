//! The themes there are: those that come with the app, and those a person imported.

use super::model::ThemeFile;
use super::read::{StrangeTabs, read, too_big};
use super::{MAX_BYTES, MAX_CUSTOM};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// The id and the text of each theme that comes with the app.
type Sources = &'static [(&'static str, &'static str)];

static SOURCES: OnceLock<Sources> = OnceLock::new();

/// The values of the `theme` preference that are not themes.
const MODES: [&str; 3] = ["dark", "light", "system"];

/// Sets the themes that come with the app, before any is read. Only the first call does. Tells
/// whether those in use are `sources`.
pub fn install_builtin(sources: Sources) -> bool {
    std::ptr::eq(sources, *SOURCES.get_or_init(|| sources))
}

/// The themes that come with the app, in the order they are shown.
pub fn builtin() -> &'static [ThemeFile] {
    static THEMES: OnceLock<Vec<ThemeFile>> = OnceLock::new();
    // Asking before they are installed must not settle that there are none.
    let Some(sources) = SOURCES.get() else { return &[] };
    THEMES.get_or_init(|| {
        read_builtin(sources).unwrap_or_else(|error| {
            log::error!("the themes that come with the app: {error}");
            Vec::new()
        })
    })
}

/// Reads the themes that come with an app. They say two things more than a person's: their place
/// (`order`) and where their colours come from (`provenance`).
pub fn read_builtin(sources: &[(&str, &str)]) -> Result<Vec<ThemeFile>, String> {
    let mut ids = BTreeSet::new();
    let mut themes = BTreeMap::new();
    for (id, text) in sources {
        if id.is_empty() || !ids.insert(id) {
            return Err(format!("empty or duplicate theme id: {id}"));
        }
        let (order, theme) = read_one(id, text).map_err(|error| format!("theme {id}: {error}"))?;
        if themes.insert(order, theme).is_some() {
            return Err(format!("theme {id}: duplicate order {order}"));
        }
    }
    if themes.is_empty() { Err("no built-in themes".into()) } else { Ok(themes.into_values().collect()) }
}

fn read_one(id: &str, text: &str) -> Result<(u64, ThemeFile), String> {
    if text.len() > MAX_BYTES {
        return Err(too_big());
    }
    let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let order = value.get("order").and_then(Value::as_u64).ok_or("order must be a whole number, 0 or more")?;
    if value.get("provenance").and_then(Value::as_str).unwrap_or_default().trim().is_empty() {
        return Err("missing provenance".into());
    }
    Ok((order, ThemeFile { id: id.to_owned(), ..read(&value, StrangeTabs::Skip)? }))
}

/// The theme with that id, one of the app's before one of a person's.
pub fn find<'a>(id: &str, custom: &'a [ThemeFile]) -> Option<&'a ThemeFile> {
    builtin().iter().chain(custom).find(|theme| theme.id == id)
}

/// Themes that are now a contrast of another one: the old id, the theme and its contrast.
pub const GRUVBOX_ALIASES: [(&str, &str, &str); 4] = [
    ("gruvbox-dark-hard", "gruvbox-dark", "hard"),
    ("gruvbox-dark-soft", "gruvbox-dark", "soft"),
    ("gruvbox-light-hard", "gruvbox-light", "hard"),
    ("gruvbox-light-soft", "gruvbox-light", "soft"),
];

/// The theme and the contrast an id from before stands for.
pub fn legacy_gruvbox(id: &str) -> Option<(&'static str, &'static str)> {
    GRUVBOX_ALIASES.into_iter().find_map(|(old, theme, contrast)| (old == id).then_some((theme, contrast)))
}

/// An id made of the letters and digits of a name, with a dash for whatever is between them.
pub fn slug(name: &str) -> String {
    let lower = name.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).collect();
    if words.is_empty() { "theme".into() } else { words.join("-") }
}

/// Keeps an imported theme, in the place of the one with its id if there is one. An id that means
/// something to the app is changed. Returns the id it has.
pub fn add(custom: &mut Vec<ThemeFile>, mut theme: ThemeFile) -> Result<String, String> {
    if MODES.contains(&theme.id.as_str()) || legacy_gruvbox(&theme.id).is_some() || find(&theme.id, &[]).is_some() {
        theme.id.insert_str(0, "custom-");
    }
    let id = theme.id.clone();
    if let Some(old) = custom.iter_mut().find(|old| old.id == id) {
        *old = theme;
    } else if custom.len() < MAX_CUSTOM {
        custom.push(theme);
    } else {
        return Err(format!("at most {MAX_CUSTOM} imported themes; remove one first"));
    }
    Ok(id)
}
