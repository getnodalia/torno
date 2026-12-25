// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reordering strips by dragging.

use egui::{Color32, CornerRadius, Painter, Rect, Vec2, pos2};
use torno_theme::Tokens;

use crate::style;

/// What a reorderable strip drags.
#[derive(Clone, Copy, Debug)]
pub struct ReorderPayload<T> {
    pub id: T,
    pub from_menu: bool,
}

/// The accent bar showing where a dragged item would go.
pub fn insertion_marker(painter: &Painter, x: f32, top: f32, bottom: f32) -> Rect {
    insertion_marker_with_ink(painter, x, top, bottom, Tokens::get().accent)
}

pub fn insertion_marker_with_ink(painter: &Painter, x: f32, top: f32, bottom: f32, ink: Color32) -> Rect {
    let half = Vec2::new(style::RING / 2.0, 0.0);
    let rect = Rect::from_min_max(pos2(x, top) - half, pos2(x, bottom) + half);
    if rect.is_finite() {
        painter.rect_filled(rect, CornerRadius::same((style::RING / 2.0) as u8), ink);
    }
    rect
}

/// How many of `centres` the point `x` has passed before the first it is before. NaN is never
/// before anything.
pub fn drop_index(x: f32, centres: impl IntoIterator<Item = f32>) -> usize {
    centres.into_iter().take_while(|centre| !matches!(x.partial_cmp(centre), Some(std::cmp::Ordering::Less))).count()
}
