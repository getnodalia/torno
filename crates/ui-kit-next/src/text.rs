// SPDX-License-Identifier: MIT OR Apache-2.0
//! One-line text: measuring, middle elision and painting clipped to a rect.

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, FontId, Rect, Ui, pos2};
use torno_theme::Tokens;

/// The longest text a single elision lays out; anything longer cannot be on screen.
const MAX_CHARS: usize = 4096;

pub(crate) fn width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER).size().x
}

fn joined(chars: &[char], each: usize) -> String {
    let mut out: String = chars.iter().take(each).collect();
    out.push('…');
    out.extend(chars.iter().skip(chars.len().saturating_sub(each)));
    out
}

/// The text unchanged if it fits, else its two ends around an ellipsis, the same number of
/// characters at each. Empty if `max_width` is not a positive number.
pub fn ellipsize_middle(ui: &Ui, text: &str, font: FontId, max_width: f32) -> String {
    if !(max_width.is_finite() && max_width > 0.0) {
        return String::new();
    }
    let short = text.char_indices().nth(MAX_CHARS).is_none();
    if short && width(ui, text, font.clone()) <= max_width + 0.5 {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    // Binary search for the most characters that can be kept at each end.
    let (mut low, mut high) = (0_usize, (chars.len().saturating_sub(1) / 2).min(MAX_CHARS / 2));
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if width(ui, &joined(&chars, mid), font.clone()) <= max_width + 0.5 {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    joined(&chars, low)
}

fn job(text: &str, font: FontId, ink: Color32, max_width: f32, spacing: f32) -> LayoutJob {
    let line: String = text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).take(MAX_CHARS).collect();
    let mut job = LayoutJob::single_section(line, TextFormat { font_id: font, color: ink, extra_letter_spacing: spacing, ..Default::default() });
    job.wrap = TextWrapping { max_width, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    job
}

/// One line, left aligned and vertically centred in `rect`, cut with an ellipsis and clipped to
/// it. `spaced` adds the letter spacing of section captions.
pub fn paint_text(ui: &Ui, rect: Rect, text: &str, font: FontId, ink: Color32, spaced: bool) {
    if !rect.is_finite() || !rect.is_positive() {
        return;
    }
    let spacing = if spaced { font.size * Tokens::get().font_section_tracking } else { 0.0 };
    paint_job(ui, rect, job(text, font, ink, rect.width(), spacing), ink);
}

/// [`paint_text`] that keeps both ends of a long name.
#[allow(dead_code, reason = "used by the tables and panels packages")]
pub(crate) fn paint_text_middle(ui: &Ui, rect: Rect, text: &str, font: FontId, ink: Color32) {
    if !rect.is_finite() || !rect.is_positive() {
        return;
    }
    let short = ellipsize_middle(ui, text, font.clone(), rect.width());
    paint_job(ui, rect, job(&short, font, ink, f32::INFINITY, 0.0), ink);
}

/// Snaps `value` to the nearest physical pixel coordinate for `ui`.
pub fn on_pixel(ui: &Ui, value: f32) -> f32 {
    let ppp = ui.ctx().pixels_per_point().max(0.1);
    (value * ppp).round() / ppp
}

fn paint_job(ui: &Ui, rect: Rect, job: LayoutJob, ink: Color32) {
    let painter = ui.painter();
    let galley = painter.layout_job(job);
    let at = pos2(on_pixel(ui, rect.left()), on_pixel(ui, rect.center().y - galley.size().y / 2.0));
    painter.with_clip_rect(rect.intersect(painter.clip_rect())).galley(at, galley, ink);
}
