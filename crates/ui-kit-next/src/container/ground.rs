// SPDX-License-Identifier: MIT OR Apache-2.0
//! Painting a surface behind content whose size is only known once it has been laid out: a shape
//! slot is reserved first and filled afterwards.

use egui::epaint::Shape;
use egui::layers::ShapeIdx;
use egui::{Frame, InnerResponse, Painter, Rect, Ui};

/// A host's replacement for a surface's shape: painter, frame, content and the shape the frame
/// would paint.
pub type Background = fn(&Painter, Frame, Rect, Shape) -> Shape;

/// The shape of `frame` around `content`, with the host's replacement and the blurred backing.
pub(crate) fn surface_shape(painter: &Painter, frame: Frame, content: Rect, background: Option<Background>) -> Shape {
    let mut shape = frame.paint(content);
    if let Some(hook) = background {
        shape = hook(painter, frame, content, shape);
    }
    crate::blur::decorate(painter, frame, content, shape)
}

/// Fills a reserved marker slot immediately before a host that paints its own `frame`.
pub(crate) fn marker_slot(painter: &Painter, slot: ShapeIdx, frame: Frame, content: Rect, background: Option<Background>) {
    if !content.is_finite() {
        return;
    }
    let mut shape = Shape::Noop;
    if let Some(hook) = background {
        shape = hook(painter, frame, content, shape);
    }
    painter.set(slot, crate::blur::decorate(painter, frame, content, shape));
}

/// Shows a framed host through `show`, which is given the frame to lay out and paint with. When a
/// backing marker is active (blur, or a host's background), a marker slot is placed directly behind
/// the host while keeping the host's own frame, stack metadata and clip intact.
pub(crate) fn backed<R>(
    ui: &mut Ui,
    frame: Frame,
    background: Option<Background>,
    show: impl FnOnce(&mut Ui, Frame) -> InnerResponse<R>,
) -> InnerResponse<R> {
    if background.is_none() && !crate::blur::enabled() {
        return show(ui, frame);
    }
    let slot = ui.painter().add(Shape::Noop);
    let shown = show(ui, frame);
    marker_slot(ui.painter(), slot, frame, shown.response.rect - frame.total_margin(), background);
    shown
}

pub(crate) fn fill_slot(painter: &Painter, slot: ShapeIdx, frame: Frame, content: Rect, background: Option<Background>) {
    if content.is_finite() {
        painter.set(slot, surface_shape(painter, frame, content, background));
    }
}
