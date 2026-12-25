// SPDX-License-Identifier: MIT OR Apache-2.0
//! Marking where a backing goes: a callback in the paint list, just before the surface it is for.

use egui::{Frame, Painter, Rect, Shape};

/// `shape`, with the backing under it when the blur is on and the surface lets it show.
pub fn decorate(painter: &Painter, frame: Frame, content: Rect, shape: Shape) -> Shape {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(marker) = super::native::backing_marker(painter, frame, content) {
        return Shape::Vec(vec![marker, shape]);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (painter, frame, content);
    shape
}
