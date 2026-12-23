//! Writing a theme file.

use super::FORMAT;
use super::colour::{text, value};
use super::inventory::{RADII, keys, radius, slot};
use super::model::{Base, ThemeFile, is_first_level};
use super::read::accents;
use crate::icons::Palette;
use egui::{Color32, Stroke};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use torno_theme::{Borders, Tokens};

/// A file with every setting of `tokens`, for a person to start a theme of their own from.
pub fn export(name: &str, base: Base, tokens: &Tokens, icons: Option<Palette>) -> Value {
    let mut tokens = *tokens;
    let colors: Map<String, Value> = keys().into_iter().filter_map(|key| Some((key.to_owned(), value(slot(&mut tokens, key)?)))).collect();
    let radii: Map<String, Value> = RADII.iter().filter_map(|key| Some(((*key).to_owned(), json!(radius(&mut tokens, key)?)))).collect();
    json!({
        "format": FORMAT,
        "name": name,
        "base": base,
        "colors": colors,
        "radii": radii,
        "borders": borders(&tokens.borders),
        "icon_palette": export_icon_palette(icons),
    })
}

fn borders(borders: &Borders) -> Map<String, Value> {
    let line = |stroke: Stroke| json!({"width": stroke.width, "color": text(stroke.color)});
    let mut written = Map::new();
    let roles = [
        ("primary", borders.primary),
        ("secondary", borders.secondary),
        ("tertiary", borders.tertiary),
        ("container", borders.container),
        ("control", borders.control),
    ];
    for (role, stroke) in roles {
        if let Some(stroke) = stroke {
            let mut border = line(stroke);
            if role == "secondary" && borders.secondary_dotted {
                border["pattern"] = json!("dotted");
            }
            written.insert(role.into(), border);
        }
    }
    if let Some(inset) = borders.primary_inset {
        let mut border = line(inset.stroke);
        border["gap"] = json!(inset.gap);
        written.insert("primary_inset".into(), border);
    }
    if let Some(bevel) = borders.bevel {
        let edges = [("highlight", bevel.highlight), ("light", bevel.light), ("shadow", bevel.shadow), ("dark_shadow", bevel.dark_shadow)];
        let mut border: Map<String, Value> = edges.into_iter().map(|(edge, colour)| (edge.to_owned(), json!(text(colour)))).collect();
        border.insert("width".into(), json!(bevel.width));
        written.insert("bevel".into(), border.into());
    }
    written
}

/// The colours of the icons as a file has them.
pub fn export_icon_palette(palette: Option<Palette>) -> BTreeMap<String, Value> {
    let Some(palette) = palette else { return BTreeMap::new() };
    let colour = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let roles = crate::icons::installed().data().role_names.iter().zip(palette.roles);
    let roles = roles.filter_map(|(name, role)| Some(((*name).to_owned(), value(&[colour(role?)]))));
    let accents = accents().zip(palette.accents).filter_map(|(name, accent)| Some((name.to_owned(), value(&accent?.map(colour)))));
    roles.chain(accents).collect()
}

/// A theme as the file it was read from: its options and overlays are kept, not worked out.
pub fn export_file(theme: &ThemeFile) -> Value {
    let mut file = json!({"format": FORMAT, "name": theme.name, "base": theme.base, "colors": theme.colors});
    let optional = [
        ("radii", json!(theme.radii), theme.radii.is_empty()),
        ("borders", json!(theme.borders), theme.borders.is_empty()),
        ("icon_palette", json!(theme.icon_palette), theme.icon_palette.is_empty()),
        ("tabs", json!(theme.tabs), theme.tabs.is_empty()),
        ("options", json!(theme.options), theme.options.is_empty()),
        ("overlays", json!(theme.overlays), theme.overlays.is_empty()),
        ("requires", json!(theme.requires), is_first_level(&theme.requires)),
    ];
    for (name, table, missing) in optional {
        if !missing {
            file[name] = table;
        }
    }
    file
}
