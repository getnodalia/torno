// SPDX-License-Identifier: MIT OR Apache-2.0
//! Row heights and widths measured from the words.

use egui::{FontId, Ui};
use torno_theme::Tokens;

use crate::{text, type_face};

pub fn row_height() -> f32 {
    Tokens::get().control_height
}

pub fn header_height() -> f32 {
    Tokens::get().form_header_height
}

pub fn table_row_height() -> f32 {
    row_height() + Tokens::get().space_8
}

/// A size derived from available space: never negative, and 0 for a number that is not one.
pub fn dimension(value: f32) -> f32 {
    if value.is_finite() { value.max(0.0) } else { 0.0 }
}

/// Widths of translated words, rounded up to whole points.
pub struct ContentWidth;

impl ContentWidth {
    /// A form label; a leading indent in the source survives translation.
    pub fn label(ui: &Ui, text: &str) -> f32 {
        let shown = translated_label(text);
        text::width(ui, &shown, FontId::proportional(Tokens::get().font_label)).ceil()
    }

    /// A name, in semibold.
    pub fn name(ui: &Ui, text: &str) -> f32 {
        text::width(ui, torno_ui_text::tr_label(text), type_face::semibold(Tokens::get().font_label)).ceil()
    }

    pub fn button(ui: &Ui, label: &str) -> f32 {
        (Self::label(ui, label) + 2.0 * ui.spacing().button_padding.x).ceil()
    }

    /// Wide enough for the widest option and the arrow.
    pub fn dropdown(ui: &Ui, options: &[&str]) -> f32 {
        let widest = options.iter().map(|o| Self::button(ui, o)).fold(2.0 * ui.spacing().button_padding.x, f32::max);
        (widest + ui.spacing().icon_width + ui.spacing().icon_spacing).ceil()
    }
}

/// `text` translated, keeping its leading spaces.
pub(crate) fn translated_label(text: &str) -> String {
    let words = text.trim_start_matches(' ');
    let indent = &text[..text.len() - words.len()];
    format!("{indent}{}", torno_ui_text::tr_label(words))
}
