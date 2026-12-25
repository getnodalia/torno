// SPDX-License-Identifier: MIT OR Apache-2.0
//! The 3D view as the blur's source: marked in the paint list so its picture can be kept.

use egui::{Color32, Painter, Rect};
use torno_viewport_egui::ViewportCallback;

/// Paints the view's background on `ground` and the view in `rect` over it.
pub fn viewport(painter: &Painter, rect: Rect, view: ViewportCallback, ground: Rect, colours: [Color32; 2]) {
    #[cfg(not(target_arch = "wasm32"))]
    let marks = super::native::source_markers(painter, rect, &view.0, ground, colours);
    #[cfg(not(target_arch = "wasm32"))]
    let marks = marks.map(|(start, end)| {
        painter.add(start);
        end
    });
    let [top, bottom] = colours;
    torno_viewport_egui::paint_background(painter, ground, top, bottom);
    painter.add(egui_wgpu::Callback::new_paint_callback(rect, view));
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(end) = marks {
        painter.add(end);
    }
}
