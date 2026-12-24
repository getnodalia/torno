//! The window of a feature's form.
use super::{Background, Container, ground};
use egui::containers::AreaState;
use egui::{Context, Frame, Id, InnerResponse, LayerId, Order, Shape, Ui, Vec2, Window};

/// An egui window without a title bar, scrolling or fades, whose area is `id` and whose surface is
/// `frame`. It notes where it is for [`Container::host_window_regions`].
pub struct FeatureWindow<'a> {
    window: Window<'a>,
    id: Id,
    frame: Frame,
    closed: bool,
}

impl<'a> FeatureWindow<'a> {
    pub fn new(window: Window<'a>, id: Id, frame: Frame) -> Self {
        Self { window, id, frame, closed: false }
    }

    pub fn fixed_size(self, size: Vec2) -> Self {
        Self { window: self.window.fixed_size(size), ..self }
    }

    /// Shows it while `open` holds; the window sets it to false when it is closed.
    pub fn open<'open>(self, open: &'open mut bool) -> FeatureWindow<'open>
    where
        'a: 'open,
    {
        let closed = !*open;
        let window: Window<'open> = self.window;
        FeatureWindow { window: window.open(open), id: self.id, frame: self.frame, closed }
    }

    pub fn show<R>(self, ctx: &Context, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<Option<R>>> {
        let background = ground::background(ctx, self.frame);
        self.show_background(ctx, background, body)
    }

    pub fn show_background<R>(
        self,
        ctx: &Context,
        background: Option<Background>,
        body: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        let layer = LayerId::new(Order::Middle, self.id);
        let under = background.map(|paint| (paint, ctx.layer_painter(layer).add(Shape::Noop)));
        if self.closed {
            // egui would draw it once more, closing.
            Container::record_host_window(ctx, self.id, None);
            return None;
        }
        let mut painter = None;
        let mut drawn = false;
        let shown = self.window.show(ctx, |ui| {
            drawn = ui.is_visible() && !ui.is_sizing_pass();
            // The content is clipped inside the surface, and what goes under it is not.
            let mut whole = ui.painter().clone();
            whole.set_clip_rect(ctx.content_rect());
            painter = Some(whole);
            body(ui)
        });
        let bounds = shown.as_ref().map(|shown| shown.response.rect);
        // A collapsed window has no content and is there all the same.
        let collapsed = || {
            let area = shown.as_ref().filter(|shown| shown.inner.is_none()).map(|shown| shown.response.layer_id.id);
            area.and_then(|area| AreaState::load(ctx, area)).is_some_and(|area| area.interactable)
        };
        Container::record_host_window(ctx, self.id, bounds.filter(|_| drawn || collapsed()));
        if let (Some((paint, slot)), Some(painter), Some(bounds)) = (under, painter, bounds) {
            let content = bounds - self.frame.total_margin();
            if ground::shows(&painter, self.frame.widget_rect(content)) {
                painter.set(slot, paint(&painter, self.frame, content, Shape::Noop));
            }
        }
        shown
    }
}
