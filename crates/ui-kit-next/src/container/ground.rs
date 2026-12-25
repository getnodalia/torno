// SPDX-License-Identifier: MIT OR Apache-2.0
//! Painting a surface behind content whose size is only known once it has been laid out: a shape
//! slot is reserved first and filled afterwards.

use egui::epaint::{Shadow, Shape};
use egui::layers::ShapeIdx;
use egui::{Color32, Frame, InnerResponse, Painter, Rect, Stroke, Ui};

/// A host's replacement for a surface's shape: painter, frame, content and the shape the frame
/// would paint.
pub type Background = fn(&Painter, Frame, Rect, Shape) -> Shape;

/// `frame` with the same margins and nothing painted.
pub(crate) fn hollow(frame: Frame) -> Frame {
    Frame { fill: Color32::TRANSPARENT, stroke: Stroke::new(frame.stroke.width, Color32::TRANSPARENT), shadow: Shadow::NONE, ..frame }
}

/// The shape of `frame` around `content`, with the host's replacement and the blurred backing.
pub(crate) fn surface_shape(painter: &Painter, frame: Frame, content: Rect, background: Option<Background>) -> Shape {
    let mut shape = frame.paint(content);
    if let Some(hook) = background {
        shape = hook(painter, frame, content, shape);
    }
    crate::blur::decorate(painter, frame, content, shape)
}

/// Shows a framed host through `show`, which is given the frame to lay out with. When the frame
/// has to be painted by the kit (blur, or a host's background), `show` gets a hollow one and the
/// surface goes into a slot behind the content.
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
    let shown = show(ui, hollow(frame));
    fill_slot(ui.painter(), slot, frame, shown.response.rect - frame.total_margin(), background);
    shown
}

pub(crate) fn fill_slot(painter: &Painter, slot: ShapeIdx, frame: Frame, content: Rect, background: Option<Background>) {
    if content.is_finite() {
        painter.set(slot, surface_shape(painter, frame, content, background));
    }
}
