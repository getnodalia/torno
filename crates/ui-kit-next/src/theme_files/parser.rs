// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parsing and strict validation of JSON theme documents, tables, options, and overlays.

use std::collections::{BTreeMap, BTreeSet};

use egui::Stroke;
use serde_json::{Map, Value};
use torno_theme::{Bevel, Borders, InsetBorder};

use super::catalog::slug;
use super::color_codec::{colors_of, parse_color, parse_opaque_rgb};
use super::schema::{Base, ChoiceValue, Condition, OptionDef, OptionEffect, OptionKind, OptionText, OptionValue, Overlay, ThemeFile, ThemeLayer};
use super::slots::{AXIS_TARGETS, MAX_RADIUS, RADIUS_KEYS, active_key_len, is_retired_key, navigator_alias_target};
use super::{FORMAT, MAX_BYTES, MAX_COLORS, MAX_OPTIONS, MAX_OVERLAYS, REQUIREMENTS_LEVEL, STANDARD_OPTIONS};
use crate::icons::{self, MAX_ACCENTS, MAX_ROLES, Palette};

const MAX_NAME_CHARS: usize = 128;
const MAX_ID_LEN: usize = 32;
const MAX_LABEL_CHARS: usize = 40;
const MAX_HELP_CHARS: usize = 160;
const MAX_SECTION_CHARS: usize = 24;
const MAX_UNIT_CHARS: usize = 4;
const MAX_TEXT_ENTRIES: usize = 64;
const MAX_LANG_KEY_LEN: usize = 32;
const MIN_CHOICE_VALUES: usize = 2;
const MAX_CHOICE_VALUES: usize = 12;

const TAB_SURFACE_KEYS: [&str; 3] = ["panel", "viewport_top", "viewport_bottom"];

/// Parses and validates a JSON theme document from raw text.
pub fn parse(text: &str) -> Result<ThemeFile, String> {
    if text.len() > MAX_BYTES {
        return Err(format!("theme file exceeds {} KiB limit", MAX_BYTES / 1024));
    }
    let value: Value = serde_json::from_str(text).map_err(|err| format!("not a theme file: {err}"))?;
    from_value(&value)
}

/// Parses and validates a JSON theme document from a [`serde_json::Value`].
pub fn from_value(value: &Value) -> Result<ThemeFile, String> {
    parse_document(value, None, true)
}

/// Parses a built-in theme source with a fixed `id` and skips tabs unknown to the host.
pub(super) fn parse_builtin_value(id: &str, value: &Value) -> Result<ThemeFile, String> {
    parse_document(value, Some(id), false)
}

fn parse_document(value: &Value, fixed_id: Option<&str>, strict_tabs: bool) -> Result<ThemeFile, String> {
    let root = value.as_object().ok_or_else(|| "not a theme file: root must be a JSON object".to_owned())?;

    let format = root.get("format").and_then(Value::as_str).ok_or_else(|| format!("missing or invalid format (expected {FORMAT:?})"))?;
    if format != FORMAT {
        return Err(format!("unsupported format {format:?} (expected {FORMAT:?})"));
    }

    let raw_name = root.get("name").and_then(Value::as_str).ok_or_else(|| "missing or invalid name".to_owned())?;
    let name = raw_name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err("invalid theme name".to_owned());
    }

    let base_str = root.get("base").and_then(Value::as_str).ok_or_else(|| "missing or invalid base (expected \"dark\" or \"light\")".to_owned())?;
    let base = match base_str {
        "dark" => Base::Dark,
        "light" => Base::Light,
        other => return Err(format!("invalid base {other:?} (expected \"dark\" or \"light\")")),
    };

    let requires = parse_requires(root)?;

    let colors = match root.get("colors") {
        Some(v) => parse_colors_value(v)?,
        None => BTreeMap::new(),
    };

    let radii = match root.get("radii") {
        Some(v) => parse_radii_value(v)?,
        None => BTreeMap::new(),
    };

    let borders = match root.get("borders") {
        Some(v) => parse_borders_value(v)?,
        None => BTreeMap::new(),
    };

    let icon_palette = match root.get("icon_palette") {
        Some(v) => parse_icon_palette_value(v)?,
        None => BTreeMap::new(),
    };

    let tabs = parse_tabs_value(root.get("tabs"), strict_tabs)?;

    let (options, overlays) = if requires > REQUIREMENTS_LEVEL {
        (Vec::new(), Vec::new())
    } else {
        let (_, opts, ovs) = parse_option_tables_from_map(root, requires)?;
        (opts, ovs)
    };

    let id = match fixed_id {
        Some(builtin_id) => builtin_id.to_owned(),
        None => slug(name),
    };

    Ok(ThemeFile { id, name: name.to_owned(), base, colors, radii, borders, icon_palette, tabs, options, overlays, requires })
}

fn parse_requires(root: &Map<String, Value>) -> Result<u64, String> {
    match root.get("requires") {
        None => Ok(1),
        Some(v) => v.as_u64().ok_or_else(|| "invalid requires: expected a non-negative integer".to_owned()),
    }
}

/// Validates and canonicalizes a JSON `colors` object, collecting all errors across entries.
pub(super) fn parse_colors_value(value: &Value) -> Result<BTreeMap<String, Value>, String> {
    let map = value.as_object().ok_or_else(|| "colors must be a JSON object".to_owned())?;
    if map.len() > MAX_COLORS {
        return Err(format!("colors exceeds maximum of {MAX_COLORS} entries"));
    }

    let mut errors = Vec::new();
    let mut gizmo_axes: Option<[Value; 3]> = None;
    let mut triad_axes: Option<[Value; 3]> = None;
    let mut nav_aliases: Vec<(&'static str, Value)> = Vec::new();
    let mut explicit: BTreeMap<String, Value> = BTreeMap::new();

    for (key, entry) in map {
        if is_retired_key(key) {
            continue;
        }
        if key == "gizmo" || key == "triad" {
            match colors_of(entry, 3) {
                Ok(_) => {
                    if let Some([x, y, z]) = entry.as_array().map(Vec::as_slice) {
                        let triple = [x.clone(), y.clone(), z.clone()];
                        if key == "gizmo" {
                            gizmo_axes = Some(triple);
                        } else {
                            triad_axes = Some(triple);
                        }
                    }
                }
                Err(_) => errors.push(format!("`{key}` must be a list of 3 colours")),
            }
            continue;
        }
        if let Some(target) = navigator_alias_target(key) {
            match colors_of(entry, 1) {
                Ok(_) => nav_aliases.push((target, entry.clone())),
                Err(err) => errors.push(format!("{key}: {err}")),
            }
            continue;
        }
        if key == "logo" {
            let parsed = colors_of(entry, 3).or_else(|_| colors_of(entry, 4));
            match parsed {
                Ok(_) => {
                    if let Some(items) = entry.as_array() {
                        let trimmed: Vec<Value> = items.iter().take(3).cloned().collect();
                        explicit.insert(key.clone(), Value::Array(trimmed));
                    }
                }
                Err(err) => errors.push(format!("{key}: {err}")),
            }
            continue;
        }
        let Some(expected_len) = active_key_len(key) else {
            errors.push(format!("unknown colour key {key:?}"));
            continue;
        };
        match colors_of(entry, expected_len) {
            Ok(_) => {
                explicit.insert(key.clone(), entry.clone());
            }
            Err(err) => errors.push(format!("{key}: {err}")),
        }
    }

    if !errors.is_empty() {
        return Err(errors.join("; "));
    }

    // Precedence within a layer: gizmo < triad < explicit axis_*; cube_* < explicit navigator_*.
    let mut out = BTreeMap::new();
    if let Some([x, y, z]) = gizmo_axes {
        out.insert(AXIS_TARGETS[0].to_owned(), x);
        out.insert(AXIS_TARGETS[1].to_owned(), y);
        out.insert(AXIS_TARGETS[2].to_owned(), z);
    }
    if let Some([x, y, z]) = triad_axes {
        out.insert(AXIS_TARGETS[0].to_owned(), x);
        out.insert(AXIS_TARGETS[1].to_owned(), y);
        out.insert(AXIS_TARGETS[2].to_owned(), z);
    }
    for (target, val) in nav_aliases {
        out.insert(target.to_owned(), val);
    }
    out.extend(explicit);
    Ok(out)
}

/// Validates a JSON `radii` object, collecting all entry errors.
fn parse_radii_value(value: &Value) -> Result<BTreeMap<String, u8>, String> {
    let map = value.as_object().ok_or_else(|| "radii must be a JSON object".to_owned())?;
    let mut errors = Vec::new();
    let mut out = BTreeMap::new();

    for (key, entry) in map {
        if !RADIUS_KEYS.contains(&key.as_str()) {
            errors.push(format!("unknown key radii.{key}"));
            continue;
        }
        match entry.as_u64() {
            Some(n) if n <= u64::from(MAX_RADIUS) => {
                out.insert(key.clone(), n as u8);
            }
            _ => errors.push(format!("radii.{key} must be an integer between 0 and {MAX_RADIUS}")),
        }
    }

    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(out)
}

/// Validates an already-typed `radii` map on [`ThemeFile`].
pub(super) fn validate_radii_map(radii: &BTreeMap<String, u8>) -> Result<(), String> {
    let mut errors = Vec::new();
    for (key, &val) in radii {
        if !RADIUS_KEYS.contains(&key.as_str()) {
            errors.push(format!("unknown key radii.{key}"));
        } else if val > MAX_RADIUS {
            errors.push(format!("radii.{key} must be at most {MAX_RADIUS}"));
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

fn parse_borders_value(value: &Value) -> Result<BTreeMap<String, Value>, String> {
    let map = value.as_object().ok_or_else(|| "borders must be a JSON object".to_owned())?;
    let entries: BTreeMap<String, Value> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let _ = parse_borders(&entries)?;
    Ok(entries)
}

fn parse_f32_field(obj: &Map<String, Value>, field: &str, path: &str) -> Result<f32, String> {
    let raw = obj.get(field).and_then(Value::as_f64).ok_or_else(|| format!("{path}.{field} must be a number"))?;
    let val = raw as f32;
    if val.is_finite() { Ok(val) } else { Err(format!("{path}.{field} must be a finite number")) }
}

fn parse_color_field(obj: &Map<String, Value>, field: &str, path: &str) -> Result<egui::Color32, String> {
    let text = obj.get(field).and_then(Value::as_str).ok_or_else(|| format!("{path}.{field} must be a hex colour string"))?;
    parse_color(text).ok_or_else(|| format!("{path}.{field} has invalid hex colour {text:?}"))
}

fn parse_stroke_role(value: &Value, path: &str, allow_pattern: bool) -> Result<(Stroke, bool), String> {
    let obj = value.as_object().ok_or_else(|| format!("{path} must be a JSON object"))?;
    for key in obj.keys() {
        let allowed = matches!(key.as_str(), "width" | "color") || (allow_pattern && key == "pattern");
        if !allowed {
            return Err(format!("unknown field {path}.{key}"));
        }
    }
    let width = parse_f32_field(obj, "width", path)?;
    if !(0.0..=4.0).contains(&width) {
        return Err(format!("{path}.width must be between 0 and 4"));
    }
    let color = parse_color_field(obj, "color", path)?;
    let dotted = match obj.get("pattern") {
        None => false,
        Some(v) => match v.as_str() {
            Some("solid") => false,
            Some("dotted") => true,
            _ => return Err(format!("{path}.pattern must be \"solid\" or \"dotted\"")),
        },
    };
    Ok((Stroke::new(width, color), dotted))
}

/// Parses and validates a theme's `borders` map into [`torno_theme::Borders`].
pub fn parse_borders(values: &BTreeMap<String, Value>) -> Result<Borders, String> {
    if values.is_empty() {
        return Ok(Borders::LEGACY);
    }
    let mut borders = Borders::LEGACY;
    for (key, val) in values {
        let path = format!("borders.{key}");
        match key.as_str() {
            "primary" => borders.primary = Some(parse_stroke_role(val, &path, false)?.0),
            "secondary" => {
                let (stroke, dotted) = parse_stroke_role(val, &path, true)?;
                borders.secondary = Some(stroke);
                borders.secondary_dotted = dotted;
            }
            "tertiary" => borders.tertiary = Some(parse_stroke_role(val, &path, false)?.0),
            "container" => borders.container = Some(parse_stroke_role(val, &path, false)?.0),
            "control" => borders.control = Some(parse_stroke_role(val, &path, false)?.0),
            "primary_inset" => {
                let obj = val.as_object().ok_or_else(|| format!("{path} must be a JSON object"))?;
                for field in obj.keys() {
                    if !matches!(field.as_str(), "width" | "color" | "gap") {
                        return Err(format!("unknown field {path}.{field}"));
                    }
                }
                let width = parse_f32_field(obj, "width", &path)?;
                if !(0.0..=4.0).contains(&width) {
                    return Err(format!("{path}.width must be between 0 and 4"));
                }
                let color = parse_color_field(obj, "color", &path)?;
                let gap = parse_f32_field(obj, "gap", &path)?;
                if !(0.0..=12.0).contains(&gap) {
                    return Err(format!("{path}.gap must be between 0 and 12"));
                }
                borders.primary_inset = Some(InsetBorder { stroke: Stroke::new(width, color), gap });
            }
            "bevel" => {
                let obj = val.as_object().ok_or_else(|| format!("{path} must be a JSON object"))?;
                for field in obj.keys() {
                    if !matches!(field.as_str(), "width" | "highlight" | "light" | "shadow" | "dark_shadow") {
                        return Err(format!("unknown field {path}.{field}"));
                    }
                }
                let width = parse_f32_field(obj, "width", &path)?;
                if !(width > 0.0 && width <= 2.0) {
                    return Err(format!("{path}.width must be > 0 and <= 2"));
                }
                let highlight = parse_color_field(obj, "highlight", &path)?;
                let light = parse_color_field(obj, "light", &path)?;
                let shadow = parse_color_field(obj, "shadow", &path)?;
                let dark_shadow = parse_color_field(obj, "dark_shadow", &path)?;
                borders.bevel = Some(Bevel { width, highlight, light, shadow, dark_shadow });
            }
            _ => return Err(format!("unknown key {path}")),
        }
    }
    Ok(borders)
}

fn parse_icon_palette_value(value: &Value) -> Result<BTreeMap<String, Value>, String> {
    let map = value.as_object().ok_or_else(|| "icon_palette must be a JSON object".to_owned())?;
    let entries: BTreeMap<String, Value> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let _ = parse_icon_palette(&entries)?;
    Ok(entries)
}

fn parse_opaque_triple(value: &Value, path: &str) -> Result<[[u8; 3]; 3], String> {
    let items = value.as_array().ok_or_else(|| format!("{path} must be a list of 3 opaque hex colours"))?;
    if items.len() != 3 {
        return Err(format!("{path} must be a list of 3 opaque hex colours, found {}", items.len()));
    }
    let mut rgb = [[0u8; 3]; 3];
    for (slot, item) in rgb.iter_mut().zip(items.iter()) {
        let text = item.as_str().ok_or_else(|| format!("{path} entries must be opaque #rrggbb strings"))?;
        *slot = parse_opaque_rgb(text).ok_or_else(|| format!("{path} requires opaque #rrggbb colours, got {text:?}"))?;
    }
    Ok(rgb)
}

/// Parses and validates a theme's `icon_palette` map against the installed [`icons::IconSet`].
pub fn parse_icon_palette(values: &BTreeMap<String, Value>) -> Result<Option<Palette>, String> {
    if values.is_empty() {
        return Ok(None);
    }
    let data = icons::installed().data();
    let mut palette = Palette::default();

    for (key, val) in values {
        let path = format!("icon_palette.{key}");
        if key == "gap" {
            return Err(format!("{path} is reserved and cannot be overridden"));
        }
        if key == "solid" {
            let triple = parse_opaque_triple(val, &path)?;
            if let Some(slot) = palette.accents.first_mut() {
                *slot = Some(triple);
            }
            continue;
        }
        if let Some(acc_idx) = data.accent_names.iter().position(|&name| name == key)
            && acc_idx < MAX_ACCENTS
        {
            let triple = parse_opaque_triple(val, &path)?;
            if let Some(slot) = palette.accents.get_mut(acc_idx + 1) {
                *slot = Some(triple);
            }
            continue;
        }
        if let Some(role_idx) = data.role_names.iter().position(|&name| name == key)
            && role_idx < MAX_ROLES
        {
            let text = val.as_str().ok_or_else(|| format!("{path} must be an opaque #rrggbb string"))?;
            let rgb = parse_opaque_rgb(text).ok_or_else(|| format!("{path} must be an opaque #rrggbb colour, got {text:?}"))?;
            if let Some(slot) = palette.roles.get_mut(role_idx) {
                *slot = Some(rgb);
            }
            continue;
        }
        return Err(format!("unknown key {path}"));
    }

    Ok(Some(palette))
}

/// Strictly validates the `"tabs"` object from a JSON theme root (used by `ThemeFile::set_tabs`).
pub(super) fn parse_tabs_strict(source: &Value) -> Result<BTreeMap<String, BTreeMap<String, Value>>, String> {
    let root = source.as_object().ok_or_else(|| "theme source must be a JSON object".to_owned())?;
    parse_tabs_value(root.get("tabs"), true)
}

fn parse_tabs_value(maybe_tabs: Option<&Value>, strict: bool) -> Result<BTreeMap<String, BTreeMap<String, Value>>, String> {
    let Some(tabs_val) = maybe_tabs else {
        return Ok(BTreeMap::new());
    };
    let tabs_obj = tabs_val.as_object().ok_or_else(|| "tabs must be a JSON object".to_owned())?;
    let installed = torno_theme::installed_tabs();
    let mut out = BTreeMap::new();

    for (tab_name, tab_entry) in tabs_obj {
        let surface_obj = tab_entry.as_object().ok_or_else(|| format!("tabs.{tab_name} must be a JSON object"))?;
        let mut surfaces = BTreeMap::new();
        for (surface_key, colour_val) in surface_obj {
            if !TAB_SURFACE_KEYS.contains(&surface_key.as_str()) {
                return Err(format!("`tabs.{tab_name}.{surface_key}` is not a tab surface"));
            }
            let _ = colors_of(colour_val, 1).map_err(|err| format!("tabs.{tab_name}.{surface_key}: {err}"))?;
            surfaces.insert(surface_key.clone(), colour_val.clone());
        }
        if installed.contains(tab_name) {
            out.insert(tab_name.clone(), surfaces);
        } else if strict {
            return Err(format!("unknown tab in tabs: {tab_name:?}"));
        }
    }
    Ok(out)
}

/// Validates an in-memory `tabs` map (e.g., from a hand-edited [`ThemeFile`]) against installed tabs.
pub(super) fn validate_tabs_in_memory(tabs: &BTreeMap<String, BTreeMap<String, Value>>) -> bool {
    let installed = torno_theme::installed_tabs();
    for (tab_name, surfaces) in tabs {
        if !installed.contains(tab_name) {
            return false;
        }
        for (surface_key, val) in surfaces {
            if !TAB_SURFACE_KEYS.contains(&surface_key.as_str()) || colors_of(val, 1).is_err() {
                return false;
            }
        }
    }
    true
}

/// Parses and validates `requires`, `options`, and `overlays` from a JSON theme root.
pub(super) fn parse_option_tables(source: &Value) -> Result<(u64, Vec<OptionDef>, Vec<Overlay>), String> {
    let root = source.as_object().ok_or_else(|| "theme source must be a JSON object".to_owned())?;
    let requires = parse_requires(root)?;
    if requires > REQUIREMENTS_LEVEL {
        return Ok((requires, Vec::new(), Vec::new()));
    }
    parse_option_tables_from_map(root, requires)
}

fn parse_option_tables_from_map(root: &Map<String, Value>, requires: u64) -> Result<(u64, Vec<OptionDef>, Vec<Overlay>), String> {
    let options = match root.get("options") {
        None => Vec::new(),
        Some(v) => parse_options_array(v, requires)?,
    };
    let overlays = match root.get("overlays") {
        None => Vec::new(),
        Some(v) => parse_overlays_array(v, &options)?,
    };
    Ok((requires, options, overlays))
}

fn is_valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    bytes.len() <= MAX_ID_LEN && first.is_ascii_lowercase() && bytes.iter().all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn is_valid_lang_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    !bytes.is_empty() && bytes.len() <= MAX_LANG_KEY_LEN && bytes.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn parse_finite_f32(val: &Value, context: &str) -> Result<f32, String> {
    let raw = val.as_f64().ok_or_else(|| format!("{context} must be a number"))?;
    let num = raw as f32;
    if num.is_finite() { Ok(num) } else { Err(format!("{context} must be a finite number")) }
}

fn parse_option_text(val: &Value, field: &str, max_chars: usize) -> Result<OptionText, String> {
    let obj = val.as_object().ok_or_else(|| format!("{field} must be a JSON object"))?;
    if obj.len() > MAX_TEXT_ENTRIES {
        return Err(format!("{field} exceeds maximum of {MAX_TEXT_ENTRIES} entries"));
    }
    let mut out = BTreeMap::new();
    for (lang, text_val) in obj {
        if !is_valid_lang_key(lang) {
            return Err(format!("{field} has invalid language key {lang:?}"));
        }
        let text = text_val.as_str().ok_or_else(|| format!("{field}.{lang} must be a string"))?;
        if text.chars().count() > max_chars {
            return Err(format!("{field}.{lang} exceeds {max_chars} characters"));
        }
        out.insert(lang.clone(), text.to_owned());
    }
    Ok(out)
}

fn parse_options_array(value: &Value, requires: u64) -> Result<Vec<OptionDef>, String> {
    let items = value.as_array().ok_or_else(|| "options must be a JSON array".to_owned())?;
    if items.len() > MAX_OPTIONS {
        return Err(format!("options exceeds maximum of {MAX_OPTIONS}"));
    }

    let mut seen_ids = BTreeSet::new();
    let mut has_brightness_effect = false;
    let mut options = Vec::with_capacity(items.len());

    for (idx, item) in items.iter().enumerate() {
        let obj = item.as_object().ok_or_else(|| format!("options[{}] must be a JSON object", idx + 1))?;
        let id = obj.get("id").and_then(Value::as_str).ok_or_else(|| format!("options[{}] missing valid id", idx + 1))?;
        if !is_valid_id(id) {
            return Err(format!("options[{}] has invalid id {id:?}", idx + 1));
        }
        if !seen_ids.insert(id.to_owned()) {
            return Err(format!("duplicate option id {id:?}"));
        }

        let def = if STANDARD_OPTIONS.contains(&id) {
            parse_standard_option(id, obj)?
        } else {
            parse_custom_option(id, obj, requires, &mut has_brightness_effect)?
        };
        options.push(def);
    }

    validate_parent_graph(&options)?;
    Ok(options)
}

fn parse_standard_range(
    id: &str,
    obj: &Map<String, Value>,
    hard_min: f32,
    hard_max: f32,
    std_default: f32,
    step: f32,
    unit: &'static str,
    parent: Option<&'static str>,
) -> Result<OptionDef, String> {
    let kind_str = obj.get("type").and_then(Value::as_str);
    if kind_str != Some("range") {
        return Err(format!("standard option {id:?} must have type \"range\""));
    }
    let min = match obj.get("min") {
        Some(v) => parse_finite_f32(v, &format!("option {id}.min"))?,
        None => hard_min,
    };
    let max = match obj.get("max") {
        Some(v) => parse_finite_f32(v, &format!("option {id}.max"))?,
        None => hard_max,
    };
    if min < hard_min {
        return Err(format!("option {id}.min must be at least {hard_min}"));
    }
    if max > hard_max {
        return Err(format!("option {id}.max must be at most {hard_max}"));
    }
    if min > max {
        return Err(format!("option {id}.min must be <= max"));
    }
    let raw_default = match obj.get("default") {
        Some(v) => parse_finite_f32(v, &format!("option {id}.default"))?,
        None => std_default,
    };
    let default = raw_default.clamp(min, max);
    Ok(OptionDef {
        id: id.to_owned(),
        effect: None,
        kind: OptionKind::Range { default, min, max, step, unit: Some(unit.to_owned()) },
        label: BTreeMap::new(),
        help: BTreeMap::new(),
        parent: parent.map(str::to_owned),
        advanced: false,
        section: None,
    })
}

fn parse_standard_option(id: &str, obj: &Map<String, Value>) -> Result<OptionDef, String> {
    if obj.contains_key("effect") {
        return Err(format!("standard option {id:?} must not declare an effect"));
    }
    match id {
        "opacity" => parse_standard_range(id, obj, 40.0, 100.0, 100.0, 1.0, "%", None),
        "blur" => parse_standard_range(id, obj, 0.0, 60.0, 0.0, 1.0, "px", None),
        "tab_fade_ms" => parse_standard_range(id, obj, 0.0, 600.0, 240.0, 20.0, "ms", Some("tab_colours")),
        "tab_colours" => {
            if obj.get("type").and_then(Value::as_str) != Some("bool") {
                return Err("standard option \"tab_colours\" must have type \"bool\"".to_owned());
            }
            let default = match obj.get("default") {
                None => false,
                Some(v) => v.as_bool().ok_or_else(|| "option tab_colours.default must be a boolean".to_owned())?,
            };
            Ok(OptionDef {
                id: id.to_owned(),
                effect: None,
                kind: OptionKind::Bool { default },
                label: BTreeMap::new(),
                help: BTreeMap::new(),
                parent: None,
                advanced: false,
                section: None,
            })
        }
        _ => Err(format!("unknown standard option {id:?}")),
    }
}

fn parse_custom_option(id: &str, obj: &Map<String, Value>, requires: u64, has_brightness_effect: &mut bool) -> Result<OptionDef, String> {
    let kind_str = obj.get("type").and_then(Value::as_str).ok_or_else(|| format!("option {id:?} missing valid type"))?;

    let effect = match obj.get("effect") {
        None => None,
        Some(v) => match v.as_str() {
            Some("surface_brightness") => Some(OptionEffect::SurfaceBrightness),
            _ => return Err(format!("option {id:?} has invalid effect")),
        },
    };

    let kind = match kind_str {
        "bool" => {
            let default = obj.get("default").and_then(Value::as_bool).ok_or_else(|| format!("option {id}.default must be a boolean"))?;
            OptionKind::Bool { default }
        }
        "choice" => {
            let values_arr = obj.get("values").and_then(Value::as_array).ok_or_else(|| format!("option {id}.values must be an array"))?;
            if !(MIN_CHOICE_VALUES..=MAX_CHOICE_VALUES).contains(&values_arr.len()) {
                return Err(format!("option {id}.values must have between {MIN_CHOICE_VALUES} and {MAX_CHOICE_VALUES} entries"));
            }
            let mut choice_ids = BTreeSet::new();
            let mut values = Vec::with_capacity(values_arr.len());
            for choice_val in values_arr {
                let c_obj = choice_val.as_object().ok_or_else(|| format!("option {id}.values entries must be objects"))?;
                let c_id = c_obj.get("id").and_then(Value::as_str).ok_or_else(|| format!("option {id}.values.id must be a string"))?;
                if !is_valid_id(c_id) || !choice_ids.insert(c_id.to_owned()) {
                    return Err(format!("option {id}.values.id {c_id:?} is invalid or duplicated"));
                }
                let c_label = match c_obj.get("label") {
                    Some(v) => parse_option_text(v, &format!("option {id}.values.{c_id}.label"), MAX_LABEL_CHARS)?,
                    None => BTreeMap::new(),
                };
                values.push(ChoiceValue { id: c_id.to_owned(), label: c_label });
            }
            let default = obj.get("default").and_then(Value::as_str).ok_or_else(|| format!("option {id}.default must be a string"))?;
            if !choice_ids.contains(default) {
                return Err(format!("option {id}.default {default:?} is not listed in values"));
            }
            OptionKind::Choice { default: default.to_owned(), values }
        }
        "range" => {
            let min = obj
                .get("min")
                .ok_or_else(|| format!("option {id}.min is required"))
                .and_then(|v| parse_finite_f32(v, &format!("option {id}.min")))?;
            let max = obj
                .get("max")
                .ok_or_else(|| format!("option {id}.max is required"))
                .and_then(|v| parse_finite_f32(v, &format!("option {id}.max")))?;
            let step = obj
                .get("step")
                .ok_or_else(|| format!("option {id}.step is required"))
                .and_then(|v| parse_finite_f32(v, &format!("option {id}.step")))?;
            let default = obj
                .get("default")
                .ok_or_else(|| format!("option {id}.default is required"))
                .and_then(|v| parse_finite_f32(v, &format!("option {id}.default")))?;
            if min > max {
                return Err(format!("option {id}.min must be <= max"));
            }
            if step <= 0.0 {
                return Err(format!("option {id}.step must be positive"));
            }
            if default < min || default > max {
                return Err(format!("option {id}.default must lie within [min, max]"));
            }
            let unit = match obj.get("unit") {
                None => None,
                Some(v) => {
                    let s = v.as_str().ok_or_else(|| format!("option {id}.unit must be a string"))?;
                    if s.chars().count() > MAX_UNIT_CHARS {
                        return Err(format!("option {id}.unit exceeds {MAX_UNIT_CHARS} characters"));
                    }
                    Some(s.to_owned())
                }
            };
            OptionKind::Range { default, min, max, step, unit }
        }
        other => return Err(format!("option {id:?} has unknown type {other:?}")),
    };

    if effect == Some(OptionEffect::SurfaceBrightness) {
        if requires < 2 {
            return Err(format!("option {id:?} with effect surface_brightness requires requires >= 2"));
        }
        if *has_brightness_effect {
            return Err("only one option may declare effect surface_brightness".to_owned());
        }
        validate_surface_brightness_kind(id, &kind)?;
        *has_brightness_effect = true;
    }

    let label = match obj.get("label") {
        None => BTreeMap::new(),
        Some(v) => parse_option_text(v, &format!("option {id}.label"), MAX_LABEL_CHARS)?,
    };
    let help = match obj.get("help") {
        None => BTreeMap::new(),
        Some(v) => parse_option_text(v, &format!("option {id}.help"), MAX_HELP_CHARS)?,
    };
    let section = match obj.get("section") {
        None => None,
        Some(v) => {
            let s = v.as_str().ok_or_else(|| format!("option {id}.section must be a string"))?;
            if s.chars().count() > MAX_SECTION_CHARS {
                return Err(format!("option {id}.section exceeds {MAX_SECTION_CHARS} characters"));
            }
            Some(s.to_owned())
        }
    };
    let advanced = match obj.get("advanced") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| format!("option {id}.advanced must be a boolean"))?,
    };
    let parent = match obj.get("parent") {
        None => None,
        Some(v) => {
            let p = v.as_str().ok_or_else(|| format!("option {id}.parent must be a string"))?;
            Some(p.to_owned())
        }
    };

    Ok(OptionDef { id: id.to_owned(), effect, kind, label, help, parent, advanced, section })
}

fn validate_surface_brightness_kind(id: &str, kind: &OptionKind) -> Result<(), String> {
    match kind {
        OptionKind::Range { default, min, max, step, unit } => {
            if *min < 60.0 || *min > 100.0 {
                return Err(format!("surface_brightness option {id}.min must be in 60..=100"));
            }
            if *max < 100.0 || *max > 120.0 {
                return Err(format!("surface_brightness option {id}.max must be in 100..=120"));
            }
            if *default != 100.0 {
                return Err(format!("surface_brightness option {id}.default must be 100"));
            }
            if *step != 1.0 {
                return Err(format!("surface_brightness option {id}.step must be 1"));
            }
            if unit.as_deref() != Some("%") {
                return Err(format!("surface_brightness option {id}.unit must be \"%\""));
            }
            Ok(())
        }
        _ => Err(format!("option {id:?} with effect surface_brightness must have type \"range\"")),
    }
}

pub(super) fn validate_parent_graph(options: &[OptionDef]) -> Result<(), String> {
    let by_id: BTreeMap<&str, &OptionDef> = options.iter().map(|opt| (opt.id.as_str(), opt)).collect();
    let mut children_per_parent: BTreeSet<&str> = BTreeSet::new();

    for opt in options {
        let Some(parent_id) = opt.parent.as_deref() else {
            continue;
        };
        let Some(parent_def) = by_id.get(parent_id) else {
            return Err(format!("option {:?} references unknown parent {parent_id:?}", opt.id));
        };
        if !matches!(parent_def.kind, OptionKind::Bool { .. }) {
            return Err(format!("option {:?} parent {parent_id:?} must be a bool option", opt.id));
        }
        if !children_per_parent.insert(parent_id) {
            return Err(format!("option parent {parent_id:?} cannot have more than one child"));
        }
    }

    for opt in options {
        let mut cursor = opt.parent.as_deref();
        let mut steps = 0usize;
        while let Some(parent_id) = cursor {
            if parent_id == opt.id || steps > options.len() {
                return Err(format!("option {:?} has a parent cycle", opt.id));
            }
            steps += 1;
            cursor = by_id.get(parent_id).and_then(|p| p.parent.as_deref());
        }
    }
    Ok(())
}

fn parse_overlays_array(value: &Value, options: &[OptionDef]) -> Result<Vec<Overlay>, String> {
    let items = value.as_array().ok_or_else(|| "overlays must be a JSON array".to_owned())?;
    if items.len() > MAX_OVERLAYS {
        return Err(format!("overlays exceeds maximum of {MAX_OVERLAYS}"));
    }
    let by_id: BTreeMap<&str, &OptionDef> = options.iter().map(|opt| (opt.id.as_str(), opt)).collect();
    let mut overlays = Vec::with_capacity(items.len());

    for (idx, item) in items.iter().enumerate() {
        let tag = format!("overlays[{}]", idx + 1);
        let obj = item.as_object().ok_or_else(|| format!("{tag} must be a JSON object"))?;
        let when_val = obj.get("when").ok_or_else(|| format!("{tag}.when is required"))?;
        let when = parse_condition(when_val, &by_id, &tag)?;

        let colors = match obj.get("colors") {
            None => BTreeMap::new(),
            Some(v) => parse_colors_value(v).map_err(|err| format!("{tag}: {err}"))?,
        };
        let radii = match obj.get("radii") {
            None => BTreeMap::new(),
            Some(v) => parse_radii_value(v).map_err(|err| format!("{tag}: {err}"))?,
        };
        let borders = match obj.get("borders") {
            None => BTreeMap::new(),
            Some(v) => parse_borders_value(v).map_err(|err| format!("{tag}: {err}"))?,
        };
        let icon_palette = match obj.get("icon_palette") {
            None => BTreeMap::new(),
            Some(v) => parse_icon_palette_value(v).map_err(|err| format!("{tag}: {err}"))?,
        };

        overlays.push(Overlay { when, values: ThemeLayer { colors, radii, borders, icon_palette } });
    }
    Ok(overlays)
}

fn parse_condition(value: &Value, options: &BTreeMap<&str, &OptionDef>, tag: &str) -> Result<Condition, String> {
    let obj = value.as_object().ok_or_else(|| format!("{tag}.when must be a JSON object"))?;
    for key in obj.keys() {
        if !matches!(key.as_str(), "opt" | "eq" | "gte" | "lte") {
            return Err(format!("{tag}.when has unknown key {key:?}"));
        }
    }
    let opt_id = obj.get("opt").and_then(Value::as_str).ok_or_else(|| format!("{tag}.when.opt must be a string"))?;
    let opt_def = options.get(opt_id).ok_or_else(|| format!("{tag}.when.opt {opt_id:?} is not a declared option"))?;

    let eq_val = obj.get("eq");
    let gte_val = obj.get("gte");
    let lte_val = obj.get("lte");

    if eq_val.is_some() && (gte_val.is_some() || lte_val.is_some()) {
        return Err(format!("{tag}.when.eq cannot be combined with gte/lte"));
    }

    if let Some(eq) = eq_val {
        let typed = match &opt_def.kind {
            OptionKind::Bool { .. } => {
                let b = eq.as_bool().ok_or_else(|| format!("{tag}.when.eq must be a boolean"))?;
                OptionValue::Bool(b)
            }
            OptionKind::Choice { values, .. } => {
                let s = eq.as_str().ok_or_else(|| format!("{tag}.when.eq must be a choice id string"))?;
                if !values.iter().any(|c| c.id == s) {
                    return Err(format!("{tag}.when.eq {s:?} is not a declared choice of {opt_id:?}"));
                }
                OptionValue::Choice(s.to_owned())
            }
            OptionKind::Range { .. } => {
                let n = parse_finite_f32(eq, &format!("{tag}.when.eq"))?;
                OptionValue::Num(n)
            }
        };
        return Ok(Condition::Eq { opt: opt_id.to_owned(), eq: typed });
    }

    if gte_val.is_none() && lte_val.is_none() {
        return Err(format!("{tag}.when must specify eq, gte, or lte"));
    }

    if !matches!(opt_def.kind, OptionKind::Range { .. }) {
        let bound_name = if gte_val.is_some() { "gte" } else { "lte" };
        return Err(format!("{tag}.when.{bound_name} requires a range option"));
    }

    let gte = match gte_val {
        None => None,
        Some(v) => Some(parse_finite_f32(v, &format!("{tag}.when.gte"))?),
    };
    let lte = match lte_val {
        None => None,
        Some(v) => Some(parse_finite_f32(v, &format!("{tag}.when.lte"))?),
    };
    if let (Some(lo), Some(hi)) = (gte, lte)
        && lo > hi
    {
        return Err(format!("{tag}.when.gte must be <= lte"));
    }

    Ok(Condition::Range { opt: opt_id.to_owned(), gte, lte })
}

/// Structural integrity check for an in-memory [`ThemeFile`]'s options and overlays.
pub(super) fn options_and_overlays_valid(theme: &ThemeFile) -> bool {
    if theme.needs_newer() || theme.options.len() > MAX_OPTIONS || theme.overlays.len() > MAX_OVERLAYS {
        return false;
    }
    let mut seen_ids = BTreeSet::new();
    let mut brightness_count = 0usize;

    for opt in &theme.options {
        if !is_valid_id(&opt.id) || !seen_ids.insert(opt.id.as_str()) {
            return false;
        }
        if STANDARD_OPTIONS.contains(&opt.id.as_str()) {
            if opt.effect.is_some() {
                return false;
            }
            let ok = match opt.id.as_str() {
                "opacity" => {
                    matches!(
                        &opt.kind,
                        OptionKind::Range { default, min, max, step, unit }
                            if min.is_finite() && max.is_finite() && default.is_finite() && step.is_finite()
                                && *min >= 40.0 && *max <= 100.0 && *min <= *max
                                && *default >= *min && *default <= *max && *step == 1.0 && unit.as_deref() == Some("%")
                    ) && opt.parent.is_none()
                }
                "blur" => {
                    matches!(
                        &opt.kind,
                        OptionKind::Range { default, min, max, step, unit }
                            if min.is_finite() && max.is_finite() && default.is_finite() && step.is_finite()
                                && *min >= 0.0 && *max <= 60.0 && *min <= *max
                                && *default >= *min && *default <= *max && *step == 1.0 && unit.as_deref() == Some("px")
                    ) && opt.parent.is_none()
                }
                "tab_colours" => matches!(&opt.kind, OptionKind::Bool { .. }) && opt.parent.is_none(),
                "tab_fade_ms" => {
                    matches!(
                        &opt.kind,
                        OptionKind::Range { default, min, max, step, unit }
                            if min.is_finite() && max.is_finite() && default.is_finite() && step.is_finite()
                                && *min >= 0.0 && *max <= 600.0 && *min <= *max
                                && *default >= *min && *default <= *max && *step == 20.0 && unit.as_deref() == Some("ms")
                    ) && opt.parent.as_deref() == Some("tab_colours")
                }
                _ => false,
            };
            if !ok {
                return false;
            }
        } else {
            if opt.effect == Some(OptionEffect::SurfaceBrightness) {
                brightness_count += 1;
                if theme.requires < 2 || brightness_count > 1 || validate_surface_brightness_kind(&opt.id, &opt.kind).is_err() {
                    return false;
                }
            }
            match &opt.kind {
                OptionKind::Bool { .. } => {}
                OptionKind::Choice { default, values } => {
                    if !(MIN_CHOICE_VALUES..=MAX_CHOICE_VALUES).contains(&values.len()) {
                        return false;
                    }
                    let mut c_ids = BTreeSet::new();
                    for c in values {
                        if !is_valid_id(&c.id) || !c_ids.insert(c.id.as_str()) {
                            return false;
                        }
                    }
                    if !c_ids.contains(default.as_str()) {
                        return false;
                    }
                }
                OptionKind::Range { default, min, max, step, unit } => {
                    if !min.is_finite()
                        || !max.is_finite()
                        || !step.is_finite()
                        || !default.is_finite()
                        || *min > *max
                        || *step <= 0.0
                        || *default < *min
                        || *default > *max
                    {
                        return false;
                    }
                    if let Some(u) = unit
                        && u.chars().count() > MAX_UNIT_CHARS
                    {
                        return false;
                    }
                }
            }
        }
    }

    if validate_parent_graph(&theme.options).is_err() {
        return false;
    }

    let by_id: BTreeMap<&str, &OptionDef> = theme.options.iter().map(|opt| (opt.id.as_str(), opt)).collect();
    for overlay in &theme.overlays {
        match &overlay.when {
            Condition::Eq { opt, eq } => {
                let Some(def) = by_id.get(opt.as_str()) else {
                    return false;
                };
                let ok = match (&def.kind, eq) {
                    (OptionKind::Bool { .. }, OptionValue::Bool(_)) => true,
                    (OptionKind::Choice { values, .. }, OptionValue::Choice(s)) => values.iter().any(|c| c.id == *s),
                    (OptionKind::Range { .. }, OptionValue::Num(n)) => n.is_finite(),
                    _ => false,
                };
                if !ok {
                    return false;
                }
            }
            Condition::Range { opt, gte, lte } => {
                let Some(def) = by_id.get(opt.as_str()) else {
                    return false;
                };
                if !matches!(def.kind, OptionKind::Range { .. }) || (gte.is_none() && lte.is_none()) {
                    return false;
                }
                if gte.is_some_and(|v| !v.is_finite()) || lte.is_some_and(|v| !v.is_finite()) {
                    return false;
                }
                if let (Some(lo), Some(hi)) = (gte, lte)
                    && lo > hi
                {
                    return false;
                }
            }
        }
    }

    true
}
