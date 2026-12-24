//! Small things among the settings: badges, notes, a line in a font, and controls as wide as what is
//! in them.
use crate::form::LABEL;
use crate::settings_search as search;
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{ContentWidth, Segments, SettingsBadgeTone, below_row_control, dimension, row, segmented, settings_form};
use crate::{settings_page_active, settings_state_badge};
use egui::text::LayoutJob;
use egui::{Align, Color32, FontId, Layout, Painter, Pos2, Rect, Role, Sense, Ui, UiBuilder, UiStackInfo, WidgetInfo, pos2, vec2};
use std::f32::consts::FRAC_PI_2;
use torno_theme::{Tokens, contrast_ratio};

/// The least contrast a text is read with (WCAG AA).
const READABLE: f64 = 4.5;

/// The state of something in a word or two, good or a warning.
pub fn settings_badge(ui: &mut Ui, text: &str, warning: bool) {
    if search::suppress_chrome(ui) && !search::texts_hit(ui, &[text]) {
        return;
    }
    if settings_page_active(ui) {
        settings_state_badge(ui, text, if warning { SettingsBadgeTone::Warning } else { SettingsBadgeTone::Success });
        return;
    }
    let t = Tokens::get();
    let (ink, fill) = match warning {
        false => (t.form_success, t.form_success_fill),
        true if contrast_ratio(t.warning, t.dialog_body) >= READABLE => (t.warning, t.warning.gamma_multiply(0.1)),
        true => (t.form_ink, t.warning.gamma_multiply(0.1)),
    };
    let words = ui.painter().layout_no_wrap(text.to_owned(), semibold(t.font_small), ink);
    let (rect, _) = ui.allocate_exact_size(vec2(words.size().x + 2.0 * t.space_8, t.space_24), Sense::hover());
    ui.painter().rect_filled(rect, t.radius_xl, fill);
    ui.painter().galley(rect.center() - words.size() / 2.0, words, ink);
}

/// A few quiet words beside a control, no wider than they are.
pub fn settings_inline_note(ui: &mut Ui, text: &str) {
    if search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let room = if settings_page_active(ui) && ui.layout().main_wrap() { dimension(ui.max_rect().width()) } else { f32::INFINITY };
    let words = ui.painter().layout(text.to_owned(), FontId::proportional(t.font_body), t.form_dim, room);
    let (rect, response) = ui.allocate_exact_size(words.size(), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), text));
    ui.painter().galley(rect.min, words, t.form_dim);
}

/// A line of text to see how the font of the interface looks.
pub fn font_specimen(ui: &mut Ui, text: &str) {
    if search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.control_height + t.space_10), Sense::hover());
    ui.painter().rect_filled(rect, t.control_radius, t.control_fill);
    paint_text(ui, rect.shrink2(vec2(t.space_12, 0.0)), text, FontId::proportional(t.font_button), t.form_ink, false);
}

/// The setting of a font. `add` draws the list of fonts as part 0 and what goes with it as part 1,
/// which is beside the list or, where the page is narrow, under it.
pub fn settings_font_row(ui: &mut Ui, label: &str, mut add: impl FnMut(&mut Ui, usize)) {
    let t = Tokens::get();
    let beside = 8.0 * t.space_24 + t.space_8;
    let is_narrow = dimension(ui.available_width()) < t.form_label_width + 14.0 * t.space_24;
    settings_form(ui, t.form_label_width, |ui| {
        let shown = row(ui, label, |ui| {
            if is_narrow {
                add(ui, 0);
                return ui.is_visible();
            }
            let list = (dimension(ui.available_width()) - beside - t.space_8).max(t.space_24);
            ui.allocate_ui_with_layout(vec2(list, t.control_height), Layout::left_to_right(Align::Center), |ui| add(ui, 0));
            ui.add_space(t.space_4);
            add(ui, 1);
            false
        });
        if shown {
            below_row_control(ui, label, ui.available_width(), |ui| ui.horizontal_wrapped(|ui| add(ui, 1)));
        }
    });
}

/// Choices side by side, as wide as the longest one needs, for the setting `label`.
pub fn settings_segments(ui: &mut Ui, label: &str, selected: &mut usize, options: &[&str]) -> bool {
    if search::suppress_chrome(ui) && !search::texts_hit(ui, &[label]) && !search::texts_hit(ui, options) {
        return false;
    }
    let t = Tokens::get();
    let width = side_by_side(ui, options).min(dimension(ui.available_width()));
    let named = UiBuilder::new().ui_stack_info(UiStackInfo::default().with_tag_value(LABEL, label.to_owned()));
    let choices = |ui: &mut Ui| segmented(ui, selected, options, Segments { compact: true, ..Default::default() });
    ui.allocate_ui_with_layout(vec2(width, t.control_height), Layout::left_to_right(Align::Center), |ui| ui.scope_builder(named, choices).inner).inner
}

/// How wide `options` are as segments, which are all as wide as the longest.
pub(super) fn side_by_side(ui: &Ui, options: &[impl AsRef<str>]) -> f32 {
    let longest = options.iter().map(|option| ContentWidth::name(ui, option.as_ref())).fold(0.0, f32::max);
    (longest + Tokens::get().space_16) * options.len() as f32
}

/// Writes `label` in the middle of `rect`, in one line and cut to it.
pub fn centred_text(painter: &Painter, rect: Rect, label: &str, font: FontId, ink: Color32) {
    let mut line = LayoutJob::simple(label.to_owned(), font, ink, rect.width());
    line.wrap.max_rows = 1;
    line.halign = Align::Center;
    let line = painter.layout_job(line);
    let middle = rect.center() - line.rect.center().to_vec2();
    painter.with_clip_rect(rect).galley(middle, line, ink);
}

/// The edge of `rect` with its corners rounded, from the top right one on as a clock goes.
pub fn rounded_perimeter(rect: Rect, radius: f32) -> Vec<Pos2> {
    /// The points of a corner after its first.
    const STEPS: u8 = 8;
    let radius = radius.min(rect.width().min(rect.height()) / 2.0).max(0.0);
    let inner = rect.shrink(radius);
    let corners = [inner.right_top(), inner.right_bottom(), inner.left_bottom(), inner.left_top()];
    let around = |(quarter, centre): (usize, Pos2)| {
        (0..=STEPS).map(move |step| {
            let (sin, cos) = (FRAC_PI_2 * (quarter as f32 - 1.0 + f32::from(step) / f32::from(STEPS))).sin_cos();
            pos2(centre.x + radius * cos, centre.y + radius * sin)
        })
    };
    corners.into_iter().enumerate().flat_map(around).collect()
}
