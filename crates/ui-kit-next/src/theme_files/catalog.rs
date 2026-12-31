// SPDX-License-Identifier: MIT OR Apache-2.0
//! Process-wide built-in theme shelf, Gruvbox alias migration, slug generation, and custom collection.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use serde_json::Value;

use super::parser::parse_builtin_value;
use super::schema::ThemeFile;
use super::{GRUVBOX_ALIASES, MAX_BYTES, MAX_CUSTOM};

type BuiltinSources = &'static [(&'static str, &'static str)];

static BUILTIN_SOURCES: OnceLock<BuiltinSources> = OnceLock::new();
static BUILTIN_THEMES: OnceLock<Vec<ThemeFile>> = OnceLock::new();

const RESERVED_MODE_IDS: [&str; 3] = ["dark", "light", "system"];

/// Installs the static built-in theme sources once; returns `true` iff `sources` is the installed slice.
pub fn install_builtin(sources: &'static [(&'static str, &'static str)]) -> bool {
    let installed = *BUILTIN_SOURCES.get_or_init(|| sources);
    std::ptr::eq(installed.as_ptr(), sources.as_ptr()) && installed.len() == sources.len()
}

/// Returns the parsed built-in themes sorted by their `order` metadata, or `&[]` if none installed.
pub fn builtin() -> &'static [ThemeFile] {
    let Some(&sources) = BUILTIN_SOURCES.get() else {
        return &[];
    };
    BUILTIN_THEMES
        .get_or_init(|| match read_builtin(sources) {
            Ok(themes) => themes,
            Err(err) => {
                log::warn!("failed to load built-in themes: {err}");
                Vec::new()
            }
        })
        .as_slice()
}

/// Parses and validates a list of built-in `(id, json_source)` pairs, returning them sorted by `order`.
pub fn read_builtin(sources: &[(&str, &str)]) -> Result<Vec<ThemeFile>, String> {
    if sources.is_empty() {
        return Err("built-in theme list must not be empty".to_owned());
    }

    let mut seen_ids = BTreeSet::new();
    let mut seen_orders = BTreeSet::new();
    let mut entries = Vec::with_capacity(sources.len());

    for &(id, text) in sources {
        if id.is_empty() || !seen_ids.insert(id) {
            return Err(format!("invalid or duplicate built-in theme id {id:?}"));
        }
        if text.len() > MAX_BYTES {
            return Err(format!("built-in theme {id:?} exceeds {} KiB limit", MAX_BYTES / 1024));
        }
        let value: Value = serde_json::from_str(text).map_err(|err| format!("built-in theme {id:?} is not a theme file: {err}"))?;
        let root = value.as_object().ok_or_else(|| format!("built-in theme {id:?} must be a JSON object"))?;

        let provenance = root
            .get("provenance")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("built-in theme {id:?} missing non-empty provenance"))?;
        let _ = provenance;

        let order = root.get("order").and_then(Value::as_u64).ok_or_else(|| format!("built-in theme {id:?} missing non-negative integer order"))?;
        if !seen_orders.insert(order) {
            return Err(format!("built-in theme {id:?} duplicates order {order}"));
        }

        let theme = parse_builtin_value(id, &value).map_err(|err| format!("built-in theme {id:?}: {err}"))?;
        entries.push((order, theme));
    }

    entries.sort_by_key(|(order, _)| *order);
    Ok(entries.into_iter().map(|(_, theme)| theme).collect())
}

/// Looks up a theme by `id` in [`builtin()`] first, then in `custom`.
pub fn find<'a>(id: &str, custom: &'a [ThemeFile]) -> Option<&'a ThemeFile> {
    if RESERVED_MODE_IDS.contains(&id) || legacy_gruvbox(id).is_some() {
        return None;
    }
    builtin().iter().find(|t| t.id == id).or_else(|| custom.iter().find(|t| t.id == id))
}

/// Maps a retired Gruvbox theme ID to `(family_id, contrast_choice_id)`.
pub fn legacy_gruvbox(id: &str) -> Option<(&'static str, &'static str)> {
    GRUVBOX_ALIASES.iter().find_map(|&(legacy, family, contrast)| (legacy == id).then_some((family, contrast)))
}

/// Converts a display name into a lowercase ASCII hyphenated identifier, falling back to `"theme"`.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;

    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
            pending_dash = false;
        } else {
            pending_dash = true;
        }
    }

    if out.is_empty() { "theme".to_owned() } else { out }
}

fn is_reserved_id(id: &str) -> bool {
    RESERVED_MODE_IDS.contains(&id) || legacy_gruvbox(id).is_some() || builtin().iter().any(|t| t.id == id)
}

/// Adds or replaces a custom theme in `custom`, disambiguating IDs that collide with reserved themes.
pub fn add(custom: &mut Vec<ThemeFile>, mut theme: ThemeFile) -> Result<String, String> {
    if theme.id.is_empty() {
        theme.id = slug(&theme.name);
    }
    if is_reserved_id(&theme.id) {
        theme.id = format!("custom-{}", theme.id);
    }

    let id = theme.id.clone();
    if let Some(existing) = custom.iter_mut().find(|t| t.id == id) {
        *existing = theme;
        return Ok(id);
    }
    if custom.len() >= MAX_CUSTOM {
        return Err(format!("custom theme limit ({MAX_CUSTOM}) reached"));
    }
    custom.push(theme);
    Ok(id)
}
