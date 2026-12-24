// SPDX-License-Identifier: MIT OR Apache-2.0
//! Torno's view toast: an NDL island over the free part of the 3D view. A round badge says what it
//! is (a result, a refusal, work in progress), the message sits beside it, the actions are pills
//! below, and a toast that leaves by itself shows its time as a ring round its ×. It takes the
//! caller's plain data and returns what was clicked and where it drew.

use crate::ink::Ink;
use crate::ui_kit::{BackingTooltipExt as _, Container, Surface};
use egui::{Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};
use nodalia_theme::engineering::layout;

/// Every toast's width in the corner column: three buttons fit on one row, longer text wraps.
pub const WIDTH: f32 = 360.0;
/// The widest text a centred toast lays out.
const CENTRE_TEXT: f32 = 440.0;
/// The lead badge and the ×.
const BADGE: f32 = 24.0;
const CLOSE: f32 = 20.0;
const PILL: f32 = 28.0;
const GAP: f32 = 8.0;
const PAD: f32 = 12.0;

/// Where a toast goes in the free part it is given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// At the bottom right, [`WIDTH`] wide, its buttons right-aligned with the main one right-most.
    #[default]
    Corner,
    /// At the bottom centre, as wide as its text.
    Centre,
}

/// What a button is for: the main action, an alternative, or a quiet dismissal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Primary,
    Secondary,
    Dismiss,
}

/// What the badge shows: a dot (red when `true`, for an error) or a spinner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    Dot(bool),
    Spinner,
}

/// What a toast has besides its text and buttons.
#[derive(Clone, Copy, Default)]
pub struct Extras<'a> {
    /// A × at the top right, published as this control-channel handle.
    pub close: Option<&'a str>,
    /// For a toast that leaves by itself: the share of time left (1 to 0) and its whole time in
    /// seconds, drawn as a ring round the ×.
    pub countdown: Option<(f32, f64)>,
    /// Hover texts of the buttons, by index; an empty one has none.
    pub tips: &'a [&'a str],
    /// The whole card answers a click, under its buttons and ×, with this hover text.
    pub card_hint: Option<&'a str>,
}

/// A toast as drawn, and what was clicked.
pub struct Shown {
    pub rect: Rect,
    pub clicked: Option<usize>,
    pub buttons: Vec<Rect>,
    pub close: Option<Rect>,
    pub closed: bool,
    pub card_clicked: bool,
}

/// Places for the centred toast's buttons, left to right in rows no wider than `row_width`: the
/// main and alternative actions form one group and the dismissals another, and a group moves to a
/// new row whole when it would fit there.
pub fn action_spots(buttons: &[(f32, Action)], row_width: f32, gap: f32, height: f32) -> Vec<Rect> {
    let mut spots = vec![Rect::NOTHING; buttons.len()];
    let mut at = pos2(0.0, 0.0);
    for dismissals in [false, true] {
        let group = || buttons.iter().enumerate().filter(move |(_, b)| (b.1 == Action::Dismiss) == dismissals);
        let count = group().count();
        let whole: f32 = group().map(|(_, b)| b.0).sum::<f32>() + gap * count.saturating_sub(1) as f32;
        if whole <= row_width && at.x > 0.0 && at.x + whole > row_width {
            at = pos2(0.0, at.y + height + gap);
        }
        for (i, (width, _)) in group() {
            if at.x > 0.0 && at.x + width > row_width {
                at = pos2(0.0, at.y + height + gap);
            }
            if let Some(spot) = spots.get_mut(i) {
                *spot = Rect::from_min_size(at, vec2(*width, height));
            }
            at.x += width + gap;
        }
    }
    spots
}

/// Places for the corner toast's buttons: right-aligned as in a dialog, dismissals first and the
/// main action right-most; rows fill from the main action, so it stays on the bottom row.
pub fn action_spots_trailing(buttons: &[(f32, Action)], row_width: f32, gap: f32, height: f32) -> Vec<Rect> {
    let mut order: Vec<usize> = (0..buttons.len()).collect();
    order.sort_by_key(|&i| match buttons.get(i).map(|b| b.1) {
        Some(Action::Primary) => 0,
        Some(Action::Secondary) => 1,
        _ => 2,
    });
    // Each button's (row counted from the bottom, distance from the right edge).
    let mut placed = vec![(0usize, 0.0_f32); buttons.len()];
    let (mut row, mut used) = (0usize, 0.0_f32);
    for i in order {
        let width = buttons.get(i).map_or(0.0, |b| b.0);
        if used > 0.0 && used + gap + width > row_width {
            (row, used) = (row + 1, 0.0);
        }
        let right = if used > 0.0 { used + gap } else { 0.0 };
        if let Some(slot) = placed.get_mut(i) {
            *slot = (row, right);
        }
        used = right + width;
    }
    buttons
        .iter()
        .zip(placed)
        .map(|((width, _), (from_bottom, right))| {
            let min = pos2(row_width - right - width, (row - from_bottom) as f32 * (height + gap));
            Rect::from_min_size(min, vec2(*width, height))
        })
        .collect()
}

/// The share left of a countdown of `lifetime` seconds that started at `since`, at `now`; 1 for
/// times no clock gives.
pub fn countdown_left(since: f64, now: f64, lifetime: f64) -> f32 {
    let left = 1.0 - (now - since) / lifetime;
    if left.is_finite() { left.clamp(0.0, 1.0) as f32 } else { 1.0 }
}

/// The ring's points: `left` of a turn from twelve o'clock, clockwise.
pub fn countdown_arc(centre: Pos2, radius: f32, left: f32) -> Vec<Pos2> {
    if !(left > 0.0) || !(radius > 0.0) || !radius.is_finite() {
        return Vec::new();
    }
    let left = left.min(1.0);
    let steps = (left * 48.0).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|i| {
            let angle = std::f32::consts::TAU * (left * i as f32 / steps as f32 - 0.25);
            centre + radius * egui::Vec2::angled(angle)
        })
        .collect()
}

/// A pill button with no outline: the accent for the main action, a filled neutral for an
/// alternative, and only a hover fill for a dismissal.
fn pill(ui: &egui::Ui, rect: Rect, id: Id, label: &str, kind: Action, sense: Sense, ink: &Ink) -> egui::Response {
    let response = ui.interact(rect, id, sense);
    let lit = sense.senses_click() && (response.hovered() || response.has_focus());
    let painter = ui.painter();
    let radius = CornerRadius::same(layout::ROW_RADIUS as u8);
    let (fill, text) = match kind {
        Action::Primary => (ink.accent, ink.on_accent),
        Action::Secondary => (ink.field, ink.text),
        Action::Dismiss => (Color32::TRANSPARENT, ink.text_dim),
    };
    painter.rect_filled(rect, radius, fill);
    if lit {
        let wash = if kind == Action::Primary { ink.on_accent.gamma_multiply(0.12) } else { ink.hover };
        painter.rect_filled(rect, radius, wash);
    }
    if response.has_focus() {
        painter.rect_stroke(rect.expand(2.0), radius, Stroke::new(1.0, ink.form_primary), egui::StrokeKind::Outside);
    }
    let galley = painter.layout_no_wrap(label.to_owned(), crate::ui_kit::type_face::medium(ink.font_label), text);
    let origin = rect.center() - galley.size() / 2.0;
    painter.with_clip_rect(rect).galley(origin, galley, text);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, sense.senses_click(), label));
    if lit {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// The × with its countdown ring.
fn close_button(ui: &egui::Ui, rect: Rect, id: Id, left: Option<f32>, sense: Sense, ink: &Ink) -> egui::Response {
    let response = ui.interact(rect, id, sense);
    let lit = sense.senses_click() && (response.hovered() || response.has_focus());
    let painter = ui.painter();
    let (centre, radius) = (rect.center(), rect.width() / 2.0);
    if lit {
        painter.circle_filled(centre, radius, ink.hover);
    }
    if response.has_focus() {
        painter.circle_stroke(centre, radius + 2.0, Stroke::new(1.0, ink.form_primary));
    }
    let arc = left.map(|left| countdown_arc(centre, radius - 0.75, left)).unwrap_or_default();
    if arc.len() >= 2 {
        painter.add(egui::Shape::line(arc, Stroke::new(1.5, ink.text_dim)));
    }
    let cross = Stroke::new(1.5, if lit { ink.text } else { ink.text_dim });
    let arm = 3.5;
    for slope in [vec2(arm, arm), vec2(arm, -arm)] {
        painter.line_segment([centre - slope, centre + slope], cross);
    }
    let label = torno_ui_text::tr("ui.close");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, sense.senses_click(), label));
    if lit {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.backing_on_hover_text(label)
}

fn badge(ui: &egui::Ui, painter: &egui::Painter, centre: Pos2, lead: Lead, ink: &Ink) {
    let fill = match lead {
        Lead::Dot(true) => ink.form_error_fill,
        _ => ink.selected_bg,
    };
    painter.circle_filled(centre, BADGE / 2.0, fill);
    match lead {
        Lead::Spinner => {
            let side = torno_theme::Tokens::get().space_12;
            egui::Spinner::new().size(side).color(ink.form_primary).paint_at(ui, Rect::from_center_size(centre, Vec2::splat(side)));
        }
        Lead::Dot(error) => {
            painter.circle_filled(centre, 3.5, if error { ink.form_error } else { ink.form_primary });
        }
    }
}

/// Draw the toast at the bottom of `free`; `None` where `free` has no room for it. Its buttons and
/// × are dead while input is blocked, and none is laid outside the card.
pub fn show(ui: &egui::Ui, free: Rect, place: Place, text: String, lead: Lead, actions: &[(&str, Action)], extras: Extras<'_>) -> Option<Shown> {
    // Rects no screen has are rejected too: the corner layout anchors to `free`'s right edge.
    if !free.is_finite() || !free.is_positive() || free.width() <= 40.0 || free.max.x.abs().max(free.max.y.abs()) > 1.0e7 {
        return None;
    }
    let ink = Ink::get();
    let corner = place == Place::Corner;
    let painter = ui.painter().with_clip_rect(free);
    let font = crate::ui_kit::type_face::medium(ink.font_label);
    let lead_column = BADGE + GAP;
    let close_column = if extras.close.is_some() { CLOSE + GAP } else { 0.0 };
    // In the corner every toast is `WIDTH` wide (or the room there is).
    let inner = if corner { WIDTH.min(free.width()) - 2.0 * PAD } else { (free.width() - 2.0 * PAD).min(CENTRE_TEXT + lead_column) };
    let inner = inner.max(0.0);
    let galley = painter.layout(text, font.clone(), ink.text, (inner - lead_column - close_column).max(0.0));
    let sizes: Vec<(f32, Action)> = actions
        .iter()
        .map(|(label, kind)| {
            let text = painter.layout_no_wrap((*label).to_owned(), font.clone(), ink.text).size().x;
            let side = if *kind == Action::Dismiss { PAD - 2.0 } else { PAD + 2.0 };
            ((text + 2.0 * side).ceil().min(inner), *kind)
        })
        .collect();
    let spots = if corner { action_spots_trailing(&sizes, inner, GAP, PILL) } else { action_spots(&sizes, inner, GAP, PILL) };
    let spread = spots.iter().map(|spot| spot.right()).fold(0.0, f32::max);
    let rows_height = if spots.is_empty() { 0.0 } else { spots.iter().map(|spot| spot.bottom()).fold(0.0, f32::max) + GAP };
    let line_height = galley.size().y.max(BADGE);
    let width = if corner { inner } else { (lead_column + galley.size().x + close_column).max(spread) } + 2.0 * PAD;
    let size = vec2(width, line_height + rows_height + 2.0 * PAD - 4.0);
    if !size.is_finite() || size.x > free.width() || size.y > free.height() {
        return None;
    }
    let x = if corner { free.right() - size.x / 2.0 } else { free.center().x };
    let r = Rect::from_center_size(pos2(x, free.bottom() - size.y / 2.0), size);
    if !r.is_finite() {
        return None;
    }
    let mut frame = Container::new(ui.ctx(), Surface::Toast).frame(ui.ctx(), ink.panel, crate::ui_kit::frame::Side::Left);
    frame.corner_radius = CornerRadius::same(layout::ISLAND_RADIUS as u8);
    Container::paint_frame(ui.painter(), frame, r.shrink(frame.stroke.width));
    let top = r.top() + PAD - 2.0;
    let left = r.left() + PAD;
    badge(ui, &painter, pos2(left + BADGE / 2.0, top + BADGE / 2.0), lead, &ink);
    // A one-line message sits level with the badge's middle.
    let text_top = top + ((BADGE - galley.size().y) / 2.0).max(0.0);
    painter.galley(pos2(left + lead_column, text_top), galley, ink.text);

    // A UI of its own on the caller's layer, so the toast needs no `&mut Ui`. The card's click goes
    // first: its buttons and × are added after it and take theirs.
    let id = Id::unique(("torno_toast", extras.close));
    let mut child = egui::Ui::new(ui.ctx().clone(), id, egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(r));
    child.set_clip_rect(ui.clip_rect().intersect(r.expand(4.0)));
    let blocked = crate::ui_kit::input_blocked();
    let sense = if blocked { Sense::hover() } else { Sense::click() };
    let card_clicked = extras.card_hint.is_some_and(|hint| child.interact(r, id.with("card"), sense).backing_on_hover_text(hint).clicked());

    let origin = pos2(left, top + line_height + GAP);
    let mut clicked = None;
    let mut buttons = Vec::with_capacity(actions.len());
    for (index, ((label, kind), spot)) in actions.iter().zip(&spots).enumerate() {
        let response = pill(&child, spot.translate(origin.to_vec2()), id.with((label, index)), label, *kind, sense, &ink);
        buttons.push(response.rect);
        let response = match extras.tips.get(index).filter(|tip| !tip.is_empty()) {
            Some(tip) => response.backing_on_hover_text(*tip),
            None => response,
        };
        if response.clicked() {
            clicked = Some(index);
        }
    }
    let mut close = None;
    let mut closed = false;
    if let Some(handle) = extras.close {
        let centre = pos2(r.right() - PAD + 4.0 - CLOSE / 2.0, top + BADGE / 2.0);
        let at = Rect::from_center_size(centre, vec2(CLOSE, CLOSE));
        let left = extras.countdown.map(|(left, _)| left);
        closed = close_button(&child, at, id.with("close"), left, sense, &ink).clicked();
        torno_ui_registry::publish_handle(handle, centre);
        close = Some(at);
        // A frame each time the ring's end moves about a point, not one per display refresh.
        if let Some((_, lifetime)) = extras.countdown {
            let every = lifetime / (std::f64::consts::TAU * f64::from(CLOSE / 2.0));
            let every = if every.is_finite() { every.clamp(0.05, 1.0) } else { 1.0 };
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(every));
        }
    }
    Some(Shown { rect: r, clicked, buttons, close, closed, card_clicked })
}

#[cfg(test)]
#[path = "toast_tests.rs"]
mod tests;
