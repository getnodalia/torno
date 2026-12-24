// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where the 3D controls sit: a column down one side of the view, or a row along its top or bottom
//! edge. The host says which slots its canvas allows and how wide each label is;
//! [`super::nav_bar`] draws the result.
//!
//! A column holds square buttons only. A row may also show labels and menu values. Either way the
//! bar gives up text first, and then folds the slots that don't fit into More.
use super::navigation_bar::{self, Labels, MenuDisplay, NavigationBar, Position, Slot};
use super::{
    NAV_BORDER, NAV_BOTTOM, NAV_CHEVRON, NAV_EDGE, NAV_GAP, NAV_LABEL_GAP, NAV_LABEL_PADDING, NAV_MENU_GAP, NAV_MENU_LEFT, NAV_MENU_RIGHT,
    NAV_PADDING, NAV_SEPARATOR, NAV_STAGE_INSET, NavigationEdge, NavigationKind, NavigationMetrics,
};
use egui::{Pos2, Rect, Vec2, pos2, vec2};

/// Between the bar's outline and its first button.
const INSET: f32 = NAV_BORDER + NAV_PADDING;
/// Room a column on the right leaves above it for the view compass and the OK and Cancel pair.
pub const COMPASS_ROOM: f32 = 172.0;
/// A column shorter than this many buttons is not worth having: the bar lies along the bottom.
const LEAST_COLUMN: usize = 3;

/// A measured bar: its outline and the edge it ended up on, the slots on it with their buttons,
/// the slots folded into More and More's button, and whether labels and menu values are shown.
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

    /// The bar takes no room and shows nothing.
    pub fn clear(&mut self) {
        *self = Self::empty(self.edge);
    }

    /// The same bar with its top left corner at `min`.
    pub fn moved_to(mut self, min: Pos2) -> Self {
        let by = min - self.rect.min;
        self.rect = self.rect.translate(by);
        for (_, rect) in &mut self.slots {
            *rect = rect.translate(by);
        }
        if self.more.is_positive() {
            self.more = self.more.translate(by);
        }
        self
    }
}

/// How many of the `lengths` fit in `room` with the end insets and the gaps between them, and the
/// length they take. When not all of them do, More's button is counted too.
fn fold(lengths: &[f32], button: f32, room: f32) -> (usize, f32) {
    let whole = lengths.iter().sum::<f32>() + NAV_GAP * lengths.len().saturating_sub(1) as f32 + 2.0 * INSET;
    if whole <= room {
        return (lengths.len(), whole);
    }
    let mut taken = button + 2.0 * INSET;
    let mut count = 0;
    for length in lengths {
        let next = taken + length + NAV_GAP;
        if next > room {
            break;
        }
        taken = next;
        count += 1;
    }
    (count, taken)
}

/// The stretch of the view's height a column may use, from its top to its bottom.
fn column_span(content: Rect, edge: NavigationEdge) -> (f32, f32) {
    let above = if edge == NavigationEdge::Right { COMPASS_ROOM } else { NAV_EDGE };
    (content.top() + above, content.bottom() - NAV_EDGE)
}

/// `content` cut to the height that leaves a column on `edge` exactly `room` to use.
pub fn content_for_column(content: Rect, edge: NavigationEdge, room: f32) -> Rect {
    let (top, bottom) = column_span(content, edge);
    let taken = content.height() - (bottom - top);
    Rect::from_min_size(content.min, vec2(content.width(), (room + taken).max(0.0)))
}

/// The bar `prefs` on `content`, with the stored slots `shown` keeps (those the canvas allows) and
/// each slot's label or menu value `label_width` wide. All rectangles are in interface points.
pub fn measure(content: Rect, prefs: &NavigationBar, shown: impl Fn(&Slot) -> bool, label_width: impl Fn(&Slot) -> f32) -> BarLayout {
    let slots: Vec<&'static Slot> =
        prefs.slots.iter().take(navigation_bar::MAX_SLOTS).filter_map(|id| navigation_bar::find(id)).filter(|slot| shown(slot)).collect();
    if slots.is_empty() || !content.is_finite() {
        return BarLayout::empty(prefs.edge);
    }
    if prefs.edge.is_side() {
        if let Some(column) = column(content, prefs, &slots) {
            return column;
        }
        return row(content, prefs, NavigationEdge::Bottom, &slots, label_width);
    }
    row(content, prefs, prefs.edge, &slots, label_width)
}

/// A column centred on the view's height, lowered where the compass needs the room above it.
fn column(content: Rect, prefs: &NavigationBar, slots: &[&'static Slot]) -> Option<BarLayout> {
    let metrics = NavigationMetrics::for_size(prefs.size);
    let (top, bottom) = column_span(content, prefs.edge);
    if content.width() < metrics.height() + 2.0 * NAV_EDGE {
        return None;
    }
    let lengths: Vec<f32> = slots.iter().map(|slot| if slot.kind == NavigationKind::Separator { NAV_SEPARATOR } else { metrics.button }).collect();
    let (count, length) = fold(&lengths, metrics.button, bottom - top);
    if count < LEAST_COLUMN.min(slots.len()) {
        return None;
    }
    let x = match prefs.edge {
        NavigationEdge::Left => content.left() + NAV_EDGE,
        _ => content.right() - NAV_EDGE - metrics.height(),
    };
    let y = (content.center().y - length / 2.0).min(bottom - length).max(top);
    let mut bar = BarLayout::empty(prefs.edge);
    bar.rect = Rect::from_min_size(pos2(x, y), vec2(metrics.height(), length));
    let mut at = bar.rect.min + Vec2::splat(INSET);
    for (slot, length) in slots.iter().zip(&lengths).take(count) {
        bar.slots.push((slot, Rect::from_min_size(at, vec2(metrics.button, *length))));
        at.y += length + NAV_GAP;
    }
    bar.finish(slots, count, at, metrics);
    Some(bar)
}

/// A row on the top or bottom edge, at the side of the view the position names.
fn row(content: Rect, prefs: &NavigationBar, edge: NavigationEdge, slots: &[&'static Slot], label_width: impl Fn(&Slot) -> f32) -> BarLayout {
    let metrics = NavigationMetrics::for_size(prefs.size);
    let mut bar = BarLayout::empty(edge);
    let room = content.width() - 2.0 * NAV_EDGE;
    if room < metrics.height() || content.height() < metrics.height() + NAV_BOTTOM {
        return bar;
    }
    let text = |slot: &Slot| label_width(slot).max(0.0);
    let lengths = |labels: bool, values: bool| -> Vec<f32> {
        slots
            .iter()
            .map(|slot| match slot.kind {
                NavigationKind::Separator => NAV_SEPARATOR,
                NavigationKind::Menu => {
                    let value = values && prefs.menu_display(slot.id) == MenuDisplay::IconAndValue;
                    metrics.menu_width() + if value { text(slot) + NAV_MENU_GAP } else { 0.0 }
                }
                _ if labels => (metrics.icon + NAV_LABEL_GAP + text(slot) + 2.0 * NAV_LABEL_PADDING).max(metrics.button),
                _ => metrics.button,
            })
            .collect()
    };
    let wanted = prefs.labels == Labels::Labels;
    // The fullest version that fits whole, else the plainest one, folded.
    let versions = [(wanted, true), (wanted, false), (false, false)];
    let fits = |(labels, values): &(bool, bool)| fold(&lengths(*labels, *values), metrics.button, room).0 == slots.len();
    (bar.labels, bar.values) = versions.into_iter().find(fits).unwrap_or((false, false));
    let lengths = lengths(bar.labels, bar.values);
    let (count, length) = fold(&lengths, metrics.button, room);
    let x = match prefs.position {
        Position::Left => content.left() + NAV_EDGE,
        Position::Centre => content.center().x - length / 2.0,
        Position::Right => content.right() - NAV_EDGE - length,
    };
    let y = if edge == NavigationEdge::Top { content.top() + NAV_BOTTOM } else { content.bottom() - NAV_BOTTOM - metrics.height() };
    bar.rect = Rect::from_min_size(pos2(x, y), vec2(length, metrics.height()));
    let mut at = bar.rect.min + Vec2::splat(INSET);
    for (slot, length) in slots.iter().zip(&lengths).take(count) {
        bar.slots.push((slot, Rect::from_min_size(at, vec2(*length, metrics.button))));
        at.x += length + NAV_GAP;
    }
    bar.finish(slots, count, at, metrics);
    bar
}

impl BarLayout {
    /// Fold the slots after the first `count` into More, whose button goes at `at`.
    fn finish(&mut self, slots: &[&'static Slot], count: usize, at: Pos2, metrics: NavigationMetrics) {
        self.overflow = slots.iter().skip(count).copied().collect();
        if !self.overflow.is_empty() {
            self.more = Rect::from_min_size(at, Vec2::splat(metrics.button));
        }
    }
}

impl NavigationMetrics {
    /// A menu's button in a row, with its arrow and without its value.
    pub fn menu_width(self) -> f32 {
        NAV_MENU_LEFT + self.icon + NAV_MENU_GAP + NAV_CHEVRON + NAV_MENU_RIGHT
    }
}

/// The bar `prefs` in the customiser's `stage`, with every stored slot, the ones the canvas would
/// hide too. The stage is wide and low, so a column is laid down in it as a row, on the side of
/// the stage it takes in the view: the slots keep their order, first to last.
pub fn editor_layout(stage: Rect, prefs: &NavigationBar, label_width: impl Fn(&Slot) -> f32) -> BarLayout {
    let mut prefs = prefs.clone();
    match prefs.edge {
        NavigationEdge::Left => prefs.position = Position::Left,
        NavigationEdge::Right => prefs.position = Position::Right,
        NavigationEdge::Top | NavigationEdge::Bottom => {}
    }
    if prefs.edge.is_side() {
        prefs.edge = NavigationEdge::Bottom;
        prefs.labels = Labels::Icons;
    }
    // Room for any list, so that nothing folds while it is edited.
    let mut bar = measure(Rect::from_min_size(stage.min, vec2(8192.0, stage.height().max(256.0))), &prefs, |_| true, label_width);
    if !bar.rect.is_positive() {
        bar.rect = Rect::from_min_size(stage.min, Vec2::splat(NavigationMetrics::for_size(prefs.size).height()));
    }
    let inside = stage.shrink(NAV_BORDER + NAV_STAGE_INSET);
    let x = match prefs.position {
        Position::Left => inside.left(),
        Position::Centre => inside.center().x - bar.rect.width() / 2.0,
        Position::Right => inside.right() - bar.rect.width(),
    };
    let y = if prefs.edge == NavigationEdge::Top { inside.top() } else { inside.bottom() - bar.rect.height() };
    bar.moved_to(pos2(x, y))
}
