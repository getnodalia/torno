// SPDX-License-Identifier: MIT OR Apache-2.0
//! The rounded cards a settings page puts each of its sections in, and the hairlines between the
//! rows of one. A search shows the same rows without cards.

use egui::{Align, Layout, Rangef, Rect, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, UiKind, UiStackInfo, pos2, vec2};
use torno_theme::{BorderRole, Tokens};

use crate::{settings_search, style, widget};

const CARD_TAG: &str = "torno-kit/settings-card";

/// How far a row may be from the card's sides and still go across it.
const CLOSE: f32 = 1.5;

/// The inside of a card, or of a column of one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub left: f32,
    pub right: f32,
    top: f32,
    /// From the inside to the card's own edge, where its hairlines end.
    edge: f32,
}

/// Between two rows of a card; the hairline runs in the middle.
pub(crate) fn row_gap(t: &Tokens) -> f32 {
    t.space_14 + t.space_2
}

/// The widest a list, slider or text field of a card's row gets.
pub(crate) fn field_width(t: &Tokens) -> f32 {
    t.form_card_width - t.space_24
}

/// What a field may take: all there is, up to [`field_width`] in a card.
pub(crate) fn field_room(ui: &Ui) -> f32 {
    let room = widget::available(ui);
    if inside(ui) { room.min(field_width(&Tokens::get())) } else { room }
}

fn tag(ui: &Ui) -> Option<Place> {
    if settings_search::querying(ui) {
        return None;
    }
    ui.stack().iter().find_map(|frame| frame.tags().get_downcast::<Place>(CARD_TAG).copied())
}

/// Whether `ui` is anywhere in a card.
pub(crate) fn inside(ui: &Ui) -> bool {
    tag(ui).is_some()
}

/// The card, when what `ui` adds next goes from one side of it to the other.
pub(crate) fn across(ui: &Ui) -> Option<Place> {
    let place = tag(ui)?;
    let room = ui.max_rect();
    let starts = (room.left() - place.left).abs() < CLOSE && (ui.cursor().left() - place.left).abs() < CLOSE;
    (starts && room.right() > place.right - CLOSE).then_some(place)
}

/// The hairline above the row that starts at the cursor, unless it is the card's first.
pub(crate) fn rule(ui: &Ui, place: &Place) {
    let t = Tokens::get();
    let top = ui.cursor().top();
    if top <= place.top + CLOSE {
        return;
    }
    let y = ui.painter().round_to_pixel_center(top - row_gap(&t) / 2.0);
    let stroke = t.borders.stroke(BorderRole::Tertiary, Stroke::new(style::LINE, t.dialog_rule));
    ui.painter().hline(Rangef::new(place.left - place.edge, place.right + place.edge), y, stroke);
}

/// Brings what comes next up to the row it belongs to: a note, a picture of its value.
pub(crate) fn follow_row(ui: &mut Ui) {
    if let Some(place) = across(ui)
        && ui.cursor().top() > place.top + CLOSE
    {
        ui.add_space(-row_gap(&Tokens::get()) + Tokens::get().space_2);
    }
}

fn body<R>(ui: &mut Ui, inner: Rect, edge: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, f32) {
    let place = Place { left: inner.left(), right: inner.right(), top: inner.top(), edge };
    let info = UiStackInfo::new(UiKind::GenericArea).with_tag_value(CARD_TAG, place);
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)).ui_stack_info(info));
    child.spacing_mut().item_spacing.y = row_gap(&Tokens::get());
    let out = add(&mut child);
    (out, child.min_rect().bottom())
}

/// Draws `add` in a card as wide as `ui`. A card nothing was drawn in leaves no mark.
pub(crate) fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = Tokens::get();
    let (side, end) = (t.space_14, t.space_10);
    let width = widget::available(ui);
    let min = ui.next_widget_position();
    let inner = Rect::from_min_max(min + vec2(side, end), pos2(min.x + (width - side).max(side), ui.max_rect().bottom().max(min.y + end)));
    let ground = ui.painter().add(Shape::Noop);
    let (out, bottom) = body(ui, inner, side - style::LINE, add);
    let height = if bottom > inner.top() + 1.0 { bottom + end - min.y } else { 0.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if height > 0.0 {
        let stroke = t.borders.stroke(BorderRole::Secondary, Stroke::new(style::LINE, t.border));
        let shape = egui::epaint::RectShape::new(rect, egui::CornerRadius::same(t.radius_lg), t.dialog_body, stroke, StrokeKind::Inside);
        ui.painter().set(ground, shape);
    }
    out
}

/// A card of its own on a settings page, for a row that is in no section.
pub fn settings_row_box<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    if settings_search::querying(ui) { add(ui) } else { card(ui, add) }
}

/// Draws `add` as a column of the card `ui` is in, with rows and hairlines of its own.
pub fn settings_column<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    if !inside(ui) {
        return add(ui);
    }
    let inner = ui.available_rect_before_wrap();
    let (out, bottom) = body(ui, inner, 0.0, add);
    ui.allocate_exact_size(vec2(inner.width(), (bottom - inner.top()).max(0.0)), Sense::hover());
    out
}
