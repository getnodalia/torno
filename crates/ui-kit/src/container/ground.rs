//! The blur behind translucent surfaces. It has to be painted before a surface whose size is
//! only known once its content is drawn, so a place is kept for it.
use egui::layers::ShapeIdx;
use egui::{Context, Frame, LayerId, Painter, Rect, Shape, Ui, ViewportId};

/// Makes the shape to paint under `frame` around the content, given the shape there already.
pub type Background = fn(&Painter, Frame, Rect, Shape) -> Shape;

/// Blur is on, and in the only window that has it.
fn blurred(ctx: &Context) -> bool {
    crate::blur::enabled() && ctx.viewport_id() == ViewportId::ROOT
}

/// What goes under `frame`; nothing, and no cost, without blur.
pub(super) fn background(ctx: &Context, frame: Frame) -> Option<Background> {
    (blurred(ctx) && frame.fill.a() > 0).then_some(crate::blur::decorate)
}

/// Whether anything of `rect` can be seen through `painter`.
pub(super) fn shows(painter: &Painter, rect: Rect) -> bool {
    painter.is_visible() && painter.clip_rect().intersects(rect)
}

/// A place kept for the blur, or nothing when there is no need of one.
pub(super) struct Ground(Option<(Painter, ShapeIdx)>);

impl Ground {
    const NONE: Self = Self(None);

    fn keep(painter: Painter) -> Self {
        let slot = painter.add(Shape::Noop);
        Self(Some((painter, slot)))
    }

    /// Under all that `layer` will have.
    pub(super) fn on_layer(ctx: &Context, layer: LayerId) -> Self {
        if blurred(ctx) { Self::keep(ctx.layer_painter(layer)) } else { Self::NONE }
    }

    /// Under `frame`, about to be shown in `ui`.
    pub(super) fn for_frame(ui: &Ui, frame: Frame) -> Self {
        let solid = frame.fill.a() == 255 && ui.painter().opacity() >= 1.0;
        if frame.fill.a() == 0 || solid || !blurred(ui.ctx()) { Self::NONE } else { Self::keep(ui.painter().clone()) }
    }

    /// Paints what goes under `frame`, drawn around `content` with `painter`.
    pub(super) fn fill(self, painter: &Painter, frame: Frame, content: Rect) {
        if let Some((kept, slot)) = self.0 {
            kept.set(slot, crate::blur::decorate(painter, frame, content, Shape::Noop));
        }
    }

    /// Runs `body` in `ui`, the inside of a surface egui made, and fills the place under it.
    pub(super) fn under<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
        let (painter, frame) = (ui.painter().clone(), *ui.stack().frame());
        let inner = body(ui);
        self.fill(&painter, frame, ui.min_rect());
        inner
    }

    pub(super) fn is_kept(&self) -> bool {
        self.0.is_some()
    }
}
