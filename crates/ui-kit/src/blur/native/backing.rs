//! The filtered picture under a panel.

use std::sync::Arc;

use egui::{CornerRadius, Frame, PaintCallbackInfo, Painter, Rect, Shape, ViewportId};
use egui_wgpu::{CallbackResources, CallbackTrait, wgpu};

use super::gpu::Settings;
use super::{CURRENT, Effect, Live};

/// The most panels blurred in a frame.
const MOST_BACKINGS: usize = 256;

#[derive(Clone, Copy)]
pub(super) struct Backing {
    /// The panel's width in points where it was laid out: a layer drawn larger rounds its
    /// corners larger too.
    width: f32,
    corners: CornerRadius,
    opacity: f32,
    /// The interface rounds its rectangles to whole pixels.
    whole_pixels: bool,
    /// Which paint callback this is, to find it in the frame's shapes. An address and not the
    /// callback, which holds the effect: the two would keep each other alive.
    pub callback: usize,
}

/// The address of a paint callback, which stays the same while the frame holds it.
pub(super) fn identity(callback: &egui::PaintCallback) -> usize {
    Arc::as_ptr(&callback.callback).cast::<()>() as usize
}

/// `shape` (a panel's own chrome) with a backing before it, when the panel can be seen through
/// and the frame is blurred. Otherwise `shape` as it was.
pub fn decorate(painter: &Painter, frame: Frame, content: Rect, shape: Shape) -> Shape {
    match backed(painter, frame, content) {
        Some(backing) => Shape::Vec(vec![backing, shape]),
        None => shape,
    }
}

fn backed(painter: &Painter, frame: Frame, content: Rect) -> Option<Shape> {
    let opacity = painter.opacity();
    let see_through = frame.fill.a() > 0 && (frame.fill.a() < 255 || opacity < 1.0);
    // A comparison with NaN is false.
    let shown = painter.is_visible() && opacity > 0.0 && opacity.is_finite();
    if !see_through || !shown || painter.ctx().viewport_id() != ViewportId::ROOT {
        return None;
    }
    let area = frame.widget_rect(content);
    if !area.is_finite() || !area.is_positive() {
        return None;
    }
    let effect = CURRENT.with_borrow(Option::clone)?;
    let mut live = effect.live.lock().ok()?;
    let index = live.backings.len();
    if index >= MOST_BACKINGS {
        live.refuse("blur panel limit exceeded");
        return None;
    }
    let callback = egui_wgpu::Callback::new_paint_callback(area, Paint { effect: effect.clone(), index });
    live.backings.push(Backing {
        width: area.width(),
        corners: frame.corner_radius,
        opacity,
        whole_pixels: painter.ctx().tessellation_options(|options| options.round_rects_to_pixels),
        callback: identity(&callback),
    });
    live.counts.markers_emitted += 1;
    Some(Shape::Callback(callback))
}

/// Paints one backing.
struct Paint {
    effect: Arc<Effect>,
    index: usize,
}

impl CallbackTrait for Paint {
    fn paint(&self, info: PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, _: &CallbackResources) {
        if !self.effect.on_main_window() || self.effect.setup.lost.is_lost() {
            return;
        }
        let Ok(mut live) = self.effect.live.lock() else { return };
        if self.draw(&live, &info, pass).is_some() {
            live.counts.markers_drawn += 1;
        }
    }
}

impl Paint {
    fn draw(&self, live: &Live, info: &PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>) -> Option<()> {
        if live.refused.is_some() || !live.view_drawn {
            return None;
        }
        let held = live.held.as_ref().filter(|held| held.turn == live.turn)?;
        let settings = live.backings.get(self.index)?.settings(info, self.effect.setup.format.is_srgb())?;
        // Each backing has a buffer of its own: they are all written before any is drawn.
        let input = held.backings.get(self.index)?;
        self.effect.setup.queue.write_buffer(&input.settings, 0, &settings.bytes());
        // The renderer left the pass on the panel; the backing measures in the whole target.
        let [width, height] = held.size.map(|side| side as f32);
        pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
        input.cover(pass, &held.draw.backing);
        Some(())
    }
}

impl Backing {
    /// What the shader needs, in pixels; `None` when the panel has no place on the target.
    fn settings(&self, info: &PaintCallbackInfo, encodes: bool) -> Option<Settings> {
        let panel = info.viewport;
        if !panel.is_finite() || !panel.is_positive() {
            return None;
        }
        let pixel = |points: f32| {
            let pixels = points * info.pixels_per_point;
            if self.whole_pixels { pixels.round() } else { pixels }
        };
        let grown = info.pixels_per_point * panel.width() / self.width;
        let CornerRadius { nw, ne, sw, se } = self.corners;
        Settings {
            encodes,
            opacity: self.opacity,
            area: [panel.min.x, panel.min.y, panel.max.x, panel.max.y].map(pixel),
            bounds: [nw, ne, sw, se].map(|radius| f32::from(radius) * grown),
            ..Settings::default()
        }
        .finite()
    }
}
