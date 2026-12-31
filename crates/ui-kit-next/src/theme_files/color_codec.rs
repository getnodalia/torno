// SPDX-License-Identifier: MIT OR Apache-2.0
//! Strict hex colour encoding and decoding for theme JSON values.

use egui::Color32;
use serde_json::Value;

/// Decodes a strict `#rrggbb` or `#rrggbbaa` hex string into an egui [`Color32`].
pub fn parse_color(text: &str) -> Option<Color32> {
    let hex = text.strip_prefix('#')?;
    let bytes = hex.as_bytes();
    if (bytes.len() != 6 && bytes.len() != 8) || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let r = u8::from_str_radix(hex.get(0..2)?, 16).ok()?;
    let g = u8::from_str_radix(hex.get(2..4)?, 16).ok()?;
    let b = u8::from_str_radix(hex.get(4..6)?, 16).ok()?;
    if bytes.len() == 6 {
        Some(Color32::from_rgb(r, g, b))
    } else {
        let a = u8::from_str_radix(hex.get(6..8)?, 16).ok()?;
        Some(Color32::from_rgba_unmultiplied(r, g, b, a))
    }
}

/// Decodes a strict 6-digit opaque `#rrggbb` hex string into RGB bytes.
pub(super) fn parse_opaque_rgb(text: &str) -> Option<[u8; 3]> {
    if text.len() != 7 {
        return None;
    }
    let colour = parse_color(text)?;
    let [r, g, b, a] = colour.to_srgba_unmultiplied();
    if a == u8::MAX { Some([r, g, b]) } else { None }
}

/// Parses `len` hex colours from a JSON string (when `len == 1`) or JSON array of strings (`len > 1`).
pub fn colors_of(value: &Value, len: usize) -> Result<Vec<Color32>, String> {
    if len == 1 {
        let text = value.as_str().ok_or_else(|| "expected a hex colour string".to_owned())?;
        let colour = parse_color(text).ok_or_else(|| format!("invalid hex colour {text:?}"))?;
        return Ok(vec![colour]);
    }
    let items = value.as_array().ok_or_else(|| format!("expected a list of {len} colours"))?;
    if items.len() != len {
        return Err(format!("expected a list of {len} colours, found {}", items.len()));
    }
    let mut out = Vec::with_capacity(len);
    for (idx, item) in items.iter().enumerate() {
        let text = item.as_str().ok_or_else(|| format!("entry {} must be a hex colour string", idx + 1))?;
        let colour = parse_color(text).ok_or_else(|| format!("entry {} has invalid hex colour {text:?}", idx + 1))?;
        out.push(colour);
    }
    Ok(out)
}

/// Formats a [`Color32`] as lowercase `#rrggbb` (when opaque) or `#rrggbbaa`.
pub(super) fn format_color(colour: Color32) -> String {
    let [r, g, b, a] = colour.to_srgba_unmultiplied();
    if a == u8::MAX { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// Formats an opaque RGB triple as lowercase `#rrggbb`.
pub(super) fn format_rgb([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Encodes one or more [`Color32`] entries as a JSON string (len 1) or JSON array of strings.
pub(super) fn encode_colors(colours: &[Color32]) -> Value {
    match colours {
        [single] => Value::String(format_color(*single)),
        many => Value::Array(many.iter().map(|c| Value::String(format_color(*c))).collect()),
    }
}
