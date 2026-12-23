//! Drawing a line of text sharply in the room it has.
use egui::emath::GuiRounding as _;
use egui::text::LayoutJob;
use egui::{Color32, FontId, Rect, TextFormat, Ui, pos2};
use torno_theme::Tokens;

/// The nearest whole pixel of the screen to `value`. Text that starts between two is blurred.
pub(super) fn on_pixel(ui: &Ui, value: f32) -> f32 {
    value.round_to_pixels(ui.ctx().pixels_per_point().max(0.5))
}

/// `text` as it is, or its two ends with an ellipsis between them when it is wider than
/// `max_width`. So the name of a file shows at the end of a long path.
pub fn ellipsize_middle(ui: &Ui, text: &str, font: FontId, max_width: f32) -> String {
    if !max_width.is_finite() || max_width <= 0.0 {
        return String::new();
    }
    let fits = |text: &str| {
        let line = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER);
        line.size().x <= max_width + 0.5
    };
    if fits(text) {
        return text.to_owned();
    }
    let letters: Vec<char> = text.chars().collect();
    let ends = |kept: usize| {
        let mut shown: String = letters.iter().take(kept).collect();
        shown.push('…');
        shown.extend(letters.iter().skip(letters.len() - kept));
        shown
    };
    // The most letters to keep at each end lies between one that fits and one that doesn't.
    let (mut fitting, mut over) = (0, letters.len() / 2 + 1);
    while fitting + 1 < over {
        let middle = fitting.midpoint(over);
        if fits(&ends(middle)) { fitting = middle } else { over = middle }
    }
    ends(fitting)
}

/// One line of text at the left of `rect`, in the middle of its height, cut with an ellipsis
/// where the room ends. `spaced` sets its letters further apart.
pub fn paint_text(ui: &Ui, rect: Rect, text: &str, font: FontId, ink: Color32, spaced: bool) {
    paint_text_aligned(ui, rect, text, font, ink, spaced, false);
}

/// [`paint_text`]; with `middle`, the cut is in the middle of the text.
pub(super) fn paint_text_aligned(ui: &Ui, rect: Rect, text: &str, font: FontId, ink: Color32, spaced: bool, middle: bool) {
    let room = crate::dimension(rect.width());
    let shown = if middle { ellipsize_middle(ui, text, font.clone(), room) } else { text.to_owned() };
    let extra_letter_spacing = if spaced { font.size * Tokens::get().font_section_tracking } else { 0.0 };
    let format = TextFormat { extra_letter_spacing, ..TextFormat::simple(font, ink) };
    let mut line = LayoutJob::single_section(shown, format);
    (line.wrap.max_width, line.wrap.max_rows) = (room, 1);
    let line = ui.fonts_mut(|fonts| fonts.layout_job(line));
    let at = pos2(on_pixel(ui, rect.left()), on_pixel(ui, rect.center().y - line.size().y / 2.0));
    ui.painter().with_clip_rect(ui.clip_rect().intersect(rect)).galley(at, line, ink);
}
