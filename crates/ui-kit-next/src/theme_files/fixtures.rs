// SPDX-License-Identifier: MIT OR Apache-2.0
//! Test fixtures for theme options, overlays, surface brightness, and radii.

use serde_json::{Value, json};
use torno_theme::Tokens;

use super::FORMAT;

/// Builds a minimal valid `solidcraft-theme/1` dark theme JSON object carrying `options` and `overlays`.
pub fn option_theme(options: Value, overlays: Value) -> Value {
    json!({
        "format": FORMAT,
        "name": "Option Fixture",
        "base": "dark",
        "colors": {},
        "options": options,
        "overlays": overlays
    })
}

/// Returns a three-entry sample options array covering `bool`, child `choice`, and `range`.
pub fn sample_options() -> Value {
    json!([
        {
            "id": "enabled",
            "type": "bool",
            "default": true,
            "label": { "en": "Enabled" }
        },
        {
            "id": "style",
            "type": "choice",
            "default": "warm",
            "parent": "enabled",
            "label": { "en": "Style" },
            "values": [
                { "id": "warm", "label": { "en": "Warm" } },
                { "id": "cool", "label": { "en": "Cool" } }
            ]
        },
        {
            "id": "amount",
            "type": "range",
            "default": 5,
            "min": 0,
            "max": 10,
            "step": 1,
            "label": { "en": "Amount" }
        }
    ])
}

/// Builds a valid `requires: 2` dark theme JSON object with a `surface_brightness` range option.
pub fn brightness_fixture() -> Value {
    json!({
        "format": FORMAT,
        "name": "Brightness Fixture",
        "base": "dark",
        "requires": 2,
        "colors": {
            "viewport_top": "#646464",
            "panel": "#1a1a1a",
            "text": "#f5f5f5",
            "form_ink": "#f5f5f5",
            "dialog_label": "#f5f5f5"
        },
        "options": [
            {
                "id": "exposure",
                "type": "range",
                "effect": "surface_brightness",
                "default": 100,
                "min": 60,
                "max": 120,
                "step": 1,
                "unit": "%",
                "label": { "en": "Exposure" }
            }
        ]
    })
}

/// Returns the six themeable corner radii of `tokens` in canonical order.
pub fn radius_values(tokens: Tokens) -> Vec<u8> {
    vec![tokens.radius_sm, tokens.radius_md, tokens.radius_lg, tokens.radius_xl, tokens.control_radius, tokens.sketch_mode_radius]
}
