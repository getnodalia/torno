// SPDX-License-Identifier: MIT OR Apache-2.0
//! Navigation bar measurement, progressive text degradation, overflow folding, and Preferences editor layout.

use egui::{Pos2, Rect, Vec2, pos2, vec2};

use super::navigation_bar::{self, Labels, MAX_SLOTS, MenuDisplay, NavigationBar, Position, Slot};
use super::{
    NAV_BORDER, NAV_BOTTOM, NAV_CHEVRON, NAV_EDGE, NAV_GAP, NAV_LABEL_GAP, NAV_LABEL_PADDING, NAV_MENU_GAP, NAV_MENU_LEFT, NAV_MENU_RIGHT,
    NAV_PADDING, NAV_SEPARATOR, NAV_STAGE_INSET, NavigationEdge, NavigationKind, NavigationMetrics,
};

/// Vertical headroom reserved above a right-docked navigation bar for the view compass.
pub const COMPASS_ROOM: f32 = 172.0;

const INSET: f32 = NAV_BORDER + NAV_PADDING;
const LEAST_COLUMN: usize = 3;

impl NavigationMetrics {
    /// Base width of a horizontal menu trigger button without its value label.
    pub fn menu_width(self) -> f32 {
        NAV_MENU_LEFT + self.icon + NAV_MENU_GAP + NAV_CHEVRON + NAV_MENU_RIGHT
    }
}

/// Measured geometry of the navigation bar and its visible/overflow slots.
#[derive(Clone, Debug, PartialEq)]
pub struct BarLayout {
    pub rect: Rect,
    pub edge: NavigationEdge,
    pub slots: Vec<(&'static Slot, Rect)>,
    pub overflow: Vec<&'static Slot>,
    pub more: Rect,
    pub labels: bool,
    pub values: bool,
}

impl BarLayout {
    fn empty(edge: NavigationEdge) -> Self {
        Self { rect: Rect::NOTHING, edge, slots: Vec::new(), overflow: Vec::new(), more: Rect::NOTHING, labels: false, values: false }
    }

    /// Resets the layout to empty while retaining its edge orientation.
    pub fn clear(&mut self) {
        *self = Self::empty(self.edge);
    }

    /// Translates the bar rectangle, every slot rectangle, and the More button so `rect.min == min`.
    pub fn moved_to(mut self, min: Pos2) -> Self {
        let delta = min - self.rect.min;
        self.rect = self.rect.translate(delta);
        for (_, slot_rect) in &mut self.slots {
            *slot_rect = slot_rect.translate(delta);
        }
        if self.more.is_positive() {
            self.more = self.more.translate(delta);
        }
        self
    }
}

/// Adjusts `content` height so a vertical column on `edge` has exactly `room` usable points.
pub fn content_for_column(content: Rect, edge: NavigationEdge, room: f32) -> Rect {
    let above = if edge == NavigationEdge::Right { COMPASS_ROOM } else { NAV_EDGE };
    let top = content.top() + above;
    let bottom = content.bottom() - NAV_EDGE;
    let taken = content.height() - (bottom - top);
    Rect::from_min_size(content.min, vec2(content.width(), (room + taken).max(0.0)))
}

fn fold(lengths: &[f32], button: f32, room: f32) -> (usize, f32) {
    let sum: f32 = lengths.iter().copied().sum();
    let whole = sum + NAV_GAP * lengths.len().saturating_sub(1) as f32 + 2.0 * INSET;
    if whole <= room {
        return (lengths.len(), whole);
    }
    let mut taken = button + 2.0 * INSET;
    let mut count = 0usize;
    for &len in lengths {
        let next = taken + len + NAV_GAP;
        if next <= room {
            taken = next;
            count += 1;
        } else {
            break;
        }
    }
    (count, taken)
}

fn layout_column(content: Rect, prefs: &NavigationBar, edge: NavigationEdge, slots: &[&'static Slot]) -> Option<BarLayout> {
    let metrics = NavigationMetrics::for_size(prefs.size);
    let thickness = metrics.height();
    if content.width() < thickness + 2.0 * NAV_EDGE {
        return None;
    }

    let above = if edge == NavigationEdge::Right { COMPASS_ROOM } else { NAV_EDGE };
    let top = content.top() + above;
    let bottom = content.bottom() - NAV_EDGE;
    let room = bottom - top;
    if room < thickness {
        return None;
    }

    let lengths: Vec<f32> = slots.iter().map(|slot| if slot.kind == NavigationKind::Separator { NAV_SEPARATOR } else { metrics.button }).collect();
    let (visible, length) = fold(&lengths, metrics.button, room);
    if visible < LEAST_COLUMN.min(slots.len()) {
        return None;
    }

    let x = match edge {
        NavigationEdge::Left => content.left() + NAV_EDGE,
        _ => content.right() - NAV_EDGE - thickness,
    };
    let y = (content.center().y - length / 2.0).min(bottom - length).max(top);
    let rect = Rect::from_min_size(pos2(x, y), vec2(thickness, length));

    let mut placed = Vec::with_capacity(visible);
    let mut cursor = rect.top() + INSET;
    for (&slot, &len) in slots.iter().zip(&lengths).take(visible) {
        let slot_rect = Rect::from_min_size(pos2(rect.left() + INSET, cursor), vec2(metrics.button, len));
        placed.push((slot, slot_rect));
        cursor += len + NAV_GAP;
    }

    let overflow: Vec<&'static Slot> = slots.get(visible..).unwrap_or_default().to_vec();
    let more = if overflow.is_empty() { Rect::NOTHING } else { Rect::from_min_size(pos2(rect.left() + INSET, cursor), Vec2::splat(metrics.button)) };

    Some(BarLayout { rect, edge, slots: placed, overflow, more, labels: false, values: false })
}

fn slot_row_width(prefs: &NavigationBar, metrics: NavigationMetrics, slot: &Slot, text_w: f32, labels: bool, values: bool) -> f32 {
    match slot.kind {
        NavigationKind::Separator => NAV_SEPARATOR,
        NavigationKind::Menu => {
            let extra = if values && prefs.menu_display(slot.id) == MenuDisplay::IconAndValue { text_w + NAV_MENU_GAP } else { 0.0 };
            metrics.menu_width() + extra
        }
        _ if labels => (metrics.icon + NAV_LABEL_GAP + text_w + 2.0 * NAV_LABEL_PADDING).max(metrics.button),
        _ => metrics.button,
    }
}

fn layout_row(content: Rect, prefs: &NavigationBar, edge: NavigationEdge, slots: &[&'static Slot], label_width: impl Fn(&Slot) -> f32) -> BarLayout {
    let metrics = NavigationMetrics::for_size(prefs.size);
    let thickness = metrics.height();
    let room = content.width() - 2.0 * NAV_EDGE;
    if room < thickness || content.height() < thickness + NAV_BOTTOM {
        return BarLayout::empty(edge);
    }

    let text_widths: Vec<f32> = slots.iter().map(|slot| label_width(slot).max(0.0)).collect();
    let want_labels = prefs.labels == Labels::Labels;
    let attempts = [(want_labels, true), (want_labels, false), (false, false)];

    let mut chosen = None;
    for (labels, values) in attempts {
        let widths: Vec<f32> = slots.iter().zip(&text_widths).map(|(slot, &tw)| slot_row_width(prefs, metrics, slot, tw, labels, values)).collect();
        let (visible, length) = fold(&widths, metrics.button, room);
        if visible == slots.len() || (!labels && !values) {
            chosen = Some((labels, values, widths, visible, length));
            break;
        }
    }

    let Some((labels, values, widths, visible, length)) = chosen else {
        return BarLayout::empty(edge);
    };

    let x = match prefs.position {
        Position::Left => content.left() + NAV_EDGE,
        Position::Centre => content.center().x - length / 2.0,
        Position::Right => content.right() - NAV_EDGE - length,
    };
    let y = match edge {
        NavigationEdge::Top => content.top() + NAV_BOTTOM,
        _ => content.bottom() - NAV_BOTTOM - thickness,
    };
    let rect = Rect::from_min_size(pos2(x, y), vec2(length, thickness));

    let mut placed = Vec::with_capacity(visible);
    let mut cursor = rect.left() + INSET;
    for (&slot, &w) in slots.iter().zip(&widths).take(visible) {
        let slot_rect = Rect::from_min_size(pos2(cursor, rect.top() + INSET), vec2(w, metrics.button));
        placed.push((slot, slot_rect));
        cursor += w + NAV_GAP;
    }

    let overflow: Vec<&'static Slot> = slots.get(visible..).unwrap_or_default().to_vec();
    let more = if overflow.is_empty() { Rect::NOTHING } else { Rect::from_min_size(pos2(cursor, rect.top() + INSET), Vec2::splat(metrics.button)) };

    BarLayout { rect, edge, slots: placed, overflow, more, labels, values }
}

/// Measures the navigation bar within `content` using `prefs`, filtering slots with `shown`.
pub fn measure(content: Rect, prefs: &NavigationBar, shown: impl Fn(&Slot) -> bool, label_width: impl Fn(&Slot) -> f32) -> BarLayout {
    if !content.is_finite() {
        return BarLayout::empty(prefs.edge);
    }
    let slots: Vec<&'static Slot> = prefs.slots.iter().take(MAX_SLOTS).filter_map(|id| navigation_bar::find(id)).filter(|slot| shown(slot)).collect();
    if slots.is_empty() {
        return BarLayout::empty(prefs.edge);
    }

    if prefs.edge.is_side() {
        if let Some(column) = layout_column(content, prefs, prefs.edge, &slots) {
            return column;
        }
        return layout_row(content, prefs, NavigationEdge::Bottom, &slots, label_width);
    }

    layout_row(content, prefs, prefs.edge, &slots, label_width)
}

/// Measures a non-folding horizontal preview bar positioned inside the Preferences editor `stage`.
pub fn editor_layout(stage: Rect, prefs: &NavigationBar, label_width: impl Fn(&Slot) -> f32) -> BarLayout {
    let mut preview = prefs.clone();
    match preview.edge {
        NavigationEdge::Left => {
            preview.position = Position::Left;
            preview.edge = NavigationEdge::Bottom;
            preview.labels = Labels::Icons;
        }
        NavigationEdge::Right => {
            preview.position = Position::Right;
            preview.edge = NavigationEdge::Bottom;
            preview.labels = Labels::Icons;
        }
        NavigationEdge::Top | NavigationEdge::Bottom => {}
    }

    let synthetic = Rect::from_min_size(stage.min, vec2(8192.0, stage.height().max(256.0)));
    let mut bar = measure(synthetic, &preview, |_| true, label_width);
    if !bar.rect.is_positive() {
        bar.rect = Rect::from_min_size(stage.min, Vec2::splat(NavigationMetrics::for_size(preview.size).height()));
    }

    let inside = stage.shrink(NAV_BORDER + NAV_STAGE_INSET);
    let w = bar.rect.width();
    let h = bar.rect.height();
    let x = match preview.position {
        Position::Left => inside.left(),
        Position::Centre => inside.center().x - w / 2.0,
        Position::Right => inside.right() - w,
    };
    let y = match preview.edge {
        NavigationEdge::Top => inside.top(),
        _ => inside.bottom() - h,
    };
    bar.moved_to(pos2(x, y))
}
