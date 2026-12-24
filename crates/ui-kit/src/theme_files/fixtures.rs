//! Theme files the tests of the kit and of the app read.

use super::FORMAT;
use super::inventory::{RADII, radius};
use serde_json::{Value, json};
use torno_theme::Tokens;

/// A file with those options and overlays.
pub fn option_theme(options: Value, overlays: Value) -> Value {
    json!({"format": FORMAT, "name": "Options", "base": "dark", "options": options, "overlays": overlays})
}

/// An option of each kind: a switch, a choice under it, and a range.
pub fn sample_options() -> Value {
    let choice = |id: &str, label: &str| json!({"id": id, "label": {"en": label}});
    json!([
        {"id": "enabled", "type": "bool", "default": true, "label": {"en": "Enable", "da": "Aktivér"}, "help": {"en": "Theme-owned help"}},
        {
            "id": "style", "type": "choice", "default": "warm", "parent": "enabled", "advanced": true, "section": "Appearance",
            "values": [choice("warm", "Warm"), choice("cool", "Cool")]
        },
        {"id": "amount", "type": "range", "default": 5, "min": 0, "max": 10, "step": 0.5, "unit": "pt"}
    ])
}

/// A file whose option lights and darkens the grounds.
pub fn brightness_fixture() -> Value {
    let exposure = json!({
        "id": "exposure", "type": "range", "effect": "surface_brightness", "default": 100, "min": 60, "max": 120, "step": 1, "unit": "%"
    });
    json!({
        "format": FORMAT, "name": "Brightness", "base": "dark", "requires": 2, "options": [exposure],
        "colors": {"panel": "#505050", "viewport_top": "#646464", "axis_x": "#12345678"}
    })
}

/// The corner radii of `tokens`, in the order a file can set them.
pub fn radius_values(mut tokens: Tokens) -> Vec<u8> {
    RADII.iter().filter_map(|name| radius(&mut tokens, name).copied()).collect()
}
