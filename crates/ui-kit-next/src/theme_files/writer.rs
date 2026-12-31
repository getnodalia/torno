// SPDX-License-Identifier: MIT OR Apache-2.0
//! Exporting resolved tokens and authored [`ThemeFile`] definitions to JSON.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use torno_theme::{Borders, Tokens};

use super::FORMAT;
use super::color_codec::{encode_colors, format_color, format_rgb};
use super::schema::{Base, ThemeFile};
use super::slots::{keys, radius_pairs, slot};
use crate::icons::{self, Palette};

/// Exports an optional icon [`Palette`] into a sorted JSON key-value map.
pub fn export_icon_palette(palette: Option<Palette>) -> BTreeMap<String, Value> {
    let Some(palette) = palette else {
        return BTreeMap::new();
    };
    let data = icons::installed().data();
    let mut out = BTreeMap::new();

    for (idx, &role_name) in data.role_names.iter().enumerate() {
        if role_name == "gap" {
            continue;
        }
        if let Some(Some(rgb)) = palette.roles.get(idx) {
            out.insert(role_name.to_owned(), Value::String(format_rgb(*rgb)));
        }
    }

    if let Some(Some(triple)) = palette.accents.first() {
        let list = triple.iter().map(|rgb| Value::String(format_rgb(*rgb))).collect();
        out.insert("solid".to_owned(), Value::Array(list));
    }

    for (idx, &accent_name) in data.accent_names.iter().enumerate() {
        if let Some(Some(triple)) = palette.accents.get(idx + 1) {
            let list = triple.iter().map(|rgb| Value::String(format_rgb(*rgb))).collect();
            out.insert(accent_name.to_owned(), Value::Array(list));
        }
    }

    out
}

fn export_borders(borders: &Borders) -> Map<String, Value> {
    let mut map = Map::new();
    let stroke_obj = |stroke: egui::Stroke, dotted: bool| {
        let mut obj = Map::new();
        obj.insert("width".to_owned(), json!(stroke.width));
        obj.insert("color".to_owned(), Value::String(format_color(stroke.color)));
        if dotted {
            obj.insert("pattern".to_owned(), Value::String("dotted".to_owned()));
        }
        Value::Object(obj)
    };

    if let Some(s) = borders.primary {
        map.insert("primary".to_owned(), stroke_obj(s, false));
    }
    if let Some(s) = borders.secondary {
        map.insert("secondary".to_owned(), stroke_obj(s, borders.secondary_dotted));
    }
    if let Some(s) = borders.tertiary {
        map.insert("tertiary".to_owned(), stroke_obj(s, false));
    }
    if let Some(s) = borders.container {
        map.insert("container".to_owned(), stroke_obj(s, false));
    }
    if let Some(s) = borders.control {
        map.insert("control".to_owned(), stroke_obj(s, false));
    }
    if let Some(inset) = borders.primary_inset {
        let mut obj = Map::new();
        obj.insert("width".to_owned(), json!(inset.stroke.width));
        obj.insert("color".to_owned(), Value::String(format_color(inset.stroke.color)));
        obj.insert("gap".to_owned(), json!(inset.gap));
        map.insert("primary_inset".to_owned(), Value::Object(obj));
    }
    if let Some(bevel) = borders.bevel {
        let mut obj = Map::new();
        obj.insert("width".to_owned(), json!(bevel.width));
        obj.insert("highlight".to_owned(), Value::String(format_color(bevel.highlight)));
        obj.insert("light".to_owned(), Value::String(format_color(bevel.light)));
        obj.insert("shadow".to_owned(), Value::String(format_color(bevel.shadow)));
        obj.insert("dark_shadow".to_owned(), Value::String(format_color(bevel.dark_shadow)));
        map.insert("bevel".to_owned(), Value::Object(obj));
    }
    map
}

/// Exports a resolved [`Tokens`] snapshot (all 160 active colour slots, radii, borders, and icon palette).
pub fn export(name: &str, base: Base, tokens: &Tokens, icons: Option<Palette>) -> Value {
    let mut copy = *tokens;
    let mut colors = Map::new();
    for key in keys() {
        if let Some(entries) = slot(&mut copy, key) {
            colors.insert(key.to_owned(), encode_colors(entries));
        }
    }

    let mut radii = Map::new();
    for (key, val) in radius_pairs(tokens) {
        radii.insert(key.to_owned(), json!(val));
    }

    let borders = export_borders(&tokens.borders);
    let icon_palette: Map<String, Value> = export_icon_palette(icons).into_iter().collect();

    let mut root = Map::new();
    root.insert("format".to_owned(), Value::String(FORMAT.to_owned()));
    root.insert("name".to_owned(), Value::String(name.to_owned()));
    root.insert("base".to_owned(), Value::String(if base.is_dark() { "dark" } else { "light" }.to_owned()));
    root.insert("colors".to_owned(), Value::Object(colors));
    root.insert("radii".to_owned(), Value::Object(radii));
    root.insert("borders".to_owned(), Value::Object(borders));
    root.insert("icon_palette".to_owned(), Value::Object(icon_palette));
    Value::Object(root)
}

/// Exports an authored [`ThemeFile`] definition, omitting empty optional tables and default `requires = 1`.
pub fn export_file(theme: &ThemeFile) -> Value {
    let mut root = Map::new();
    root.insert("format".to_owned(), Value::String(FORMAT.to_owned()));
    root.insert("name".to_owned(), Value::String(theme.name.clone()));
    root.insert("base".to_owned(), Value::String(if theme.base.is_dark() { "dark" } else { "light" }.to_owned()));
    root.insert("colors".to_owned(), Value::Object(theme.colors.iter().map(|(k, v)| (k.clone(), v.clone())).collect()));

    if !theme.radii.is_empty() {
        root.insert("radii".to_owned(), Value::Object(theme.radii.iter().map(|(k, &v)| (k.clone(), json!(v))).collect()));
    }
    if !theme.borders.is_empty() {
        root.insert("borders".to_owned(), Value::Object(theme.borders.iter().map(|(k, v)| (k.clone(), v.clone())).collect()));
    }
    if !theme.icon_palette.is_empty() {
        root.insert("icon_palette".to_owned(), Value::Object(theme.icon_palette.iter().map(|(k, v)| (k.clone(), v.clone())).collect()));
    }
    if !theme.tabs.is_empty() {
        let tabs_map = theme
            .tabs
            .iter()
            .map(|(tab, surfaces)| {
                let inner: Map<String, Value> = surfaces.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                (tab.clone(), Value::Object(inner))
            })
            .collect();
        root.insert("tabs".to_owned(), Value::Object(tabs_map));
    }
    if !theme.options.is_empty()
        && let Ok(val) = serde_json::to_value(&theme.options)
    {
        root.insert("options".to_owned(), val);
    }
    if !theme.overlays.is_empty()
        && let Ok(val) = serde_json::to_value(&theme.overlays)
    {
        root.insert("overlays".to_owned(), val);
    }
    if theme.requires != 1 {
        root.insert("requires".to_owned(), json!(theme.requires));
    }

    Value::Object(root)
}
