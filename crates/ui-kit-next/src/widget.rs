// SPDX-License-Identifier: MIT OR Apache-2.0
//! What every control does the same way: the form row it is in, leaving itself out of a settings
//! search, publishing where it is, pointing-hand cursor, focus ring and one-line text.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, CornerRadius, CursorIcon, FontId, Galley, Key, Painter, Rect, Response, StrokeKind, Ui};
use torno_theme::{Tokens, contrast_ratio};
use torno_ui_registry::{publish_handle, publish_rect};

use crate::{settings_search, style};

/// The stack tag of a form row or settings block.
pub(crate) const ROW_TAG: &str = "torno-kit/row";

/// How the labelled group a control sits in takes part in a settings search.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// A form row: the row decided whether it shows.
    Form,
    /// A form row without a label: it is found by the words of its controls.
    Unlabelled,
    /// A settings block: each control decides for itself.
    Block,
}

#[derive(Clone)]
pub(crate) struct RowTag {
    pub label: Arc<str>,
    pub kind: RowKind,
}

pub(crate) fn row_tag(ui: &Ui) -> Option<&RowTag> {
    ui.stack().iter().find_map(|frame| frame.tags().get_downcast::<RowTag>(ROW_TAG))
}

/// The untranslated label of the row `ui` is in, or "".
pub(crate) fn row_label(ui: &Ui) -> &str {
    if let Some(tag) = row_tag(ui) {
        return &tag.label;
    }
    ui.stack().iter().find_map(|frame| frame.tags().get_downcast::<String>(crate::form::LABEL).map(String::as_str)).unwrap_or("")
}

/// The accessible name of a control: its own words, else those of its row.
pub(crate) fn name_of(ui: &Ui, label: &str) -> String {
    if label.is_empty() { torno_ui_text::tr_label(row_label(ui)).to_owned() } else { label.to_owned() }
}

/// Whether a settings search leaves out the control with these words.
pub(crate) fn left_out(ui: &mut Ui, texts: &[&str]) -> bool {
    if !settings_search::querying(ui) {
        return false;
    }
    match row_tag(ui).map(|tag| tag.kind) {
        Some(RowKind::Form) => false,
        Some(RowKind::Unlabelled) => {
            settings_search::note_unlabelled(ui, texts);
            false
        }
        Some(RowKind::Block) | None => !settings_search::visible(ui, texts),
    }
}

/// Makes a control that stands on its own an arrow-key stop of the search results.
pub(crate) fn remember(ui: &mut Ui, label: &str, rect: Rect) {
    if row_tag(ui).is_none_or(|tag| tag.kind == RowKind::Block) {
        if settings_search::querying(ui) {
            settings_search::remember(ui, label, rect);
        }
        settings_search::follow(ui, label, rect);
    }
}

/// Scopes `add` under an anonymous form-row tag so child controls inside a composite
/// card do not register separate settings-search stops when the card owns the stop.
pub(crate) fn in_owned_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let info = egui::UiStackInfo::new(egui::UiKind::GenericArea).with_tag_value(ROW_TAG, RowTag { label: Arc::from(""), kind: RowKind::Form });
    ui.scope_builder(egui::UiBuilder::new().ui_stack_info(info), add).inner
}

/// The names every value control of a form row is published under.
pub(crate) fn publish_value(ui: &Ui, response: &Response) {
    let label = row_label(ui);
    if label.is_empty() || !ui.is_visible() {
        return;
    }
    publish_rect(&format!("dialog:widget:{label}"), response.rect);
    let seen = response.rect.intersect(ui.clip_rect());
    if seen.is_positive() {
        publish_handle(&format!("dialog:{label}"), seen.center());
    }
}

/// The pointing hand, while the control can be used.
pub(crate) fn hand(response: Response) -> Response {
    if response.enabled() { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// Held down by the pointer, or by Space or Enter while focused.
pub(crate) fn held(ui: &Ui, response: &Response) -> bool {
    response.enabled()
        && (response.is_pointer_button_down_on() || (response.has_focus() && ui.input(|i| i.key_down(Key::Space) || i.key_down(Key::Enter))))
}

pub(crate) fn focus_ring(painter: &Painter, rect: Rect, radius: CornerRadius, response: &Response, t: &Tokens) {
    if response.has_focus() {
        painter.rect_stroke(rect, radius, style::focus_ring(t), StrokeKind::Inside);
    }
}

pub(crate) fn mix(a: Color32, b: Color32, share: f32) -> Color32 {
    let share = share.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (f32::from(a) * (1.0 - share) + f32::from(b) * share).round() as u8;
    Color32::from_rgba_premultiplied(channel(a.r(), b.r()), channel(a.g(), b.g()), channel(a.b(), b.b()), channel(a.a(), b.a()))
}

/// `preferred` if it reads on `fill`, else another ink of the theme that reads better.
pub(crate) fn readable(t: &Tokens, fill: Color32, preferred: Color32) -> Color32 {
    let ink = crate::form::ink_on(t, fill, preferred, 4.5);
    if contrast_ratio(ink, fill) >= 4.5 {
        ink
    } else if contrast_ratio(Color32::WHITE, fill) >= contrast_ratio(Color32::BLACK, fill) {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

/// One line, cut with an ellipsis at `max_width`.
pub(crate) fn line(ui: &Ui, text: &str, font: FontId, ink: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: font, color: ink, ..Default::default() });
    job.wrap = TextWrapping { max_width: crate::dimension(max_width), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    job.break_on_newline = false;
    ui.painter().layout_job(job)
}

/// Words wrapped to `width`.
pub(crate) fn wrapped(ui: &Ui, text: &str, font: FontId, ink: Color32, width: f32) -> Arc<Galley> {
    ui.painter().layout(text.to_owned(), font, ink, crate::dimension(width))
}

pub(crate) fn unwrapped(ui: &Ui, text: &str, font: FontId, ink: Color32) -> Arc<Galley> {
    ui.painter().layout_no_wrap(text.to_owned(), font, ink)
}

/// Paints `galley` left aligned and vertically centred in `rect`.
pub(crate) fn paint_left(painter: &Painter, rect: Rect, galley: Arc<Galley>, ink: Color32) {
    let at = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    painter.galley(at, galley, ink);
}

/// Paints `galley` in the middle of `rect`.
pub(crate) fn paint_centred(painter: &Painter, rect: Rect, galley: Arc<Galley>, ink: Color32) {
    let at = rect.center() - galley.size() / 2.0;
    painter.galley(at, galley, ink);
}

/// The width a control may take at most: what is left of the `ui`, never negative.
pub(crate) fn available(ui: &Ui) -> f32 {
    crate::dimension(ui.available_width())
}
