//! Colours as text.

use egui::Color32;
use serde_json::{Value, json};

/// The colour `#rrggbb` or `#rrggbbaa` is, its alpha not multiplied into the rest.
pub fn parse_color(text: &str) -> Option<Color32> {
    let digits = text.trim().strip_prefix('#')?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [r, g, b, a] = match digits.len() {
        6 => (number << 8 | 0xff).to_be_bytes(),
        8 => number.to_be_bytes(),
        _ => return None,
    };
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

/// `color` as [`parse_color`] reads it. The alpha of an opaque one is left out.
pub(super) fn text(color: Color32) -> String {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let mut text = format!("#{r:02x}{g:02x}{b:02x}");
    if a < u8::MAX {
        text.push_str(&format!("{a:02x}"));
    }
    text
}

/// The colours of a token as a file writes them: one alone, or a list.
pub(super) fn value(colors: &[Color32]) -> Value {
    match colors {
        [one] => json!(text(*one)),
        many => many.iter().map(|color| text(*color)).collect(),
    }
}

/// The `len` colours a value has, or what is wrong with it.
pub fn colors_of(value: &Value, len: usize) -> Result<Vec<Color32>, String> {
    let items = match value {
        Value::Array(items) => items.as_slice(),
        one => std::slice::from_ref(one),
    };
    if items.len() != len || (len == 1 && !matches!(value, Value::String(_) | Value::Array(_))) {
        return Err(if len == 1 { "must be a colour such as \"#282828\"".into() } else { format!("must be a list of {len} colours") });
    }
    items.iter().map(|item| item.as_str().and_then(parse_color).ok_or_else(|| format!("`{item}` is not a colour such as \"#282828\""))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_read_as_it_is_written() {
        for good in ["#010203", "#abcdef", "#ffffff"] {
            assert_eq!(parse_color(good).map(text).as_deref(), Some(good));
        }
        assert_eq!(parse_color(" #00000080 ").map(|color| color.a()), Some(0x80));
        for bad in ["", "#", "#fff", "#12345", "#1234567", "#123456789", "123456", "#+12345", "#12345g", "#ñññ"] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
    }
}
