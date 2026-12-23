//! Moving the entries of a bar by dragging them.
use egui::{Color32, Painter, Rangef, Rect};
use torno_theme::Tokens;

/// What is being dragged.
#[derive(Clone, Copy, Debug)]
pub struct ReorderPayload<T> {
    pub id: T,
    /// It comes from the menu of what is not in the bar.
    pub from_menu: bool,
}

/// The mark of where it would land, at `x`.
pub fn insertion_marker(painter: &Painter, x: f32, top: f32, bottom: f32) -> Rect {
    insertion_marker_with_ink(painter, x, top, bottom, Tokens::get().accent)
}

/// [`insertion_marker`] in a colour of the caller's.
pub fn insertion_marker_with_ink(painter: &Painter, x: f32, top: f32, bottom: f32, ink: Color32) -> Rect {
    let mark = Rect::from_x_y_ranges(Rangef::point(x).expand(1.0), top..=bottom);
    painter.rect_filled(mark, 1.0, ink);
    mark
}

/// Where in the bar something dropped at `x` goes: before the first entry whose `centres` is
/// further right, or at the end.
pub fn drop_index(x: f32, centres: impl IntoIterator<Item = f32>) -> usize {
    // Written so that a NaN on either side is never "before".
    centres.into_iter().take_while(|centre| !(x.is_finite() && centre.is_finite() && x < *centre)).count()
}
