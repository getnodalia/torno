//! The 3D view, drawn a second time for the blur.
//!
//! The view on screen is drawn by its own callback as always. While it is prepared, this one also
//! draws it, over its ground, into the effect's picture. That picture is kept until something in
//! it changes, and it never has the interface in it.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use egui::emath::TSTransform;
use egui::{Color32, Painter, Rect};
use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor, wgpu};
use torno_viewport_egui::ViewportCallback;
use torno_viewport_gpu::view::Renderer as ViewRenderer;

use super::gpu::{Held, Settings, clear_pass, picture_bytes};
use super::{CURRENT, Effect, Live};
use crate::blur::schedule_capped;

/// Draw the 3D view, and its picture for the blur when the frame is blurred. The view's ground
/// fades from the first of `colours` to the second over `ground`.
pub fn viewport(painter: &Painter, rect: Rect, view: ViewportCallback, ground: Rect, colours: [Color32; 2]) {
    let Some(effect) = CURRENT.with_borrow(Option::clone) else {
        painter.add(egui_wgpu::Callback::new_paint_callback(rect, view));
        return;
    };
    if let Ok(mut live) = effect.live.lock() {
        live.views += 1;
    }
    let scene = Scene {
        view,
        place: [rect, painter.clip_rect(), ground],
        colours: [colours[0], colours[1], torno_theme::Tokens::get().app_bar],
        ctx: painter.ctx().clone(),
        layer: painter.layer_id(),
        effect,
    };
    painter.add(egui_wgpu::Callback::new_paint_callback(rect, scene));
}

struct Scene {
    view: ViewportCallback,
    /// The view, what it may paint and its ground, where they were laid out.
    place: [Rect; 3],
    /// The ground's top and bottom, and what is around it.
    colours: [Color32; 3],
    ctx: egui::Context,
    layer: egui::LayerId,
    effect: Arc<Effect>,
}

impl CallbackTrait for Scene {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        self.view.prepare(device, queue, screen, encoder, resources)
    }

    fn finish_prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(view) = resources.get::<ViewRenderer>()
            && self.effect.on_main_window()
            && !self.effect.setup.lost.is_lost()
            && let Ok(mut live) = self.effect.live.lock()
            && live.refused.is_none()
            && let Err(why) = self.draw(&mut live, view, device, queue, encoder)
        {
            live.refuse(why);
        }
        Vec::new()
    }

    fn paint(&self, info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &CallbackResources) {
        self.view.paint(info, pass, resources);
    }
}

impl Scene {
    /// Bring the view's picture up to date, or say why it can't be drawn.
    fn draw(
        &self,
        live: &mut Live,
        view: &ViewRenderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), &'static str> {
        // The renderer's own measure of the target: the window may be larger than it can be.
        let Some((size, scale)) = live.target else { return Ok(()) };
        let place = self.place_on_screen().ok_or("invalid viewport source geometry")?;
        #[cfg(any(test, feature = "test-support"))]
        {
            live.place = Some(place);
        }
        if self.colours.iter().any(|colour| colour.a() < 255) {
            return Err("translucent viewport/background source unsupported");
        }
        if size.contains(&0) || !scale.is_finite() || scale <= 0.0 {
            live.release();
            return Ok(());
        }
        if live.views != 1 || std::mem::replace(&mut live.view_drawn, true) {
            return Err("multiple viewport sources in one frame");
        }

        self.hold(live, device, size)?;
        let contents = self.fingerprint(size, scale, place);
        let Live { held: Some(held), counts, turn, .. } = live else { return Ok(()) };
        held.turn = *turn;
        if held.contents == Some(contents) {
            counts.cache_hits += 1;
            return Ok(());
        }
        let settings = self.ground(place, scale).ok_or("invalid physical viewport source geometry")?;
        queue.write_buffer(&held.ground.settings, 0, &settings.bytes());
        let mut pass = clear_pass(encoder, "blur_source", &held.view.view, wgpu::Color::BLACK);
        held.ground.cover(&mut pass, &held.draw.ground);
        let [rect, clip, _] = place;
        if let Some(area) = pixels(rect, scale, size)
            && let Some([x, y, width, height]) = pixels(rect.intersect(clip), scale, size)
        {
            pass.set_scissor_rect(x, y, width, height);
            view.paint(&self.view.0, &mut pass, area.map(|side| side as f32));
        }
        counts.source_passes += 1;
        // Not until the frame is submitted: it may still be dropped.
        held.drawing = Some(contents);
        Ok(())
    }

    /// Have the pictures for a target of `size`, and a buffer for every backing.
    fn hold(&self, live: &mut Live, device: &wgpu::Device, size: [u32; 2]) -> Result<(), &'static str> {
        let Some((levels, reach)) = schedule_capped(self.effect.radius, self.effect.quality) else { return Ok(()) };
        let bytes = picture_bytes(size, levels, self.effect.setup.device.limits().max_texture_dimension_2d)
            .ok_or("blur target is empty, exceeds device limits or memory budget")?;
        if live.held.as_ref().is_none_or(|held| held.size != size || held.levels != levels) {
            live.release();
            let format = self.effect.setup.format;
            let (held, error) = egui_wgpu::capture_errors(device, || Held::new(device, format, size, (levels, reach), &mut live.counts));
            if let Some(error) = error {
                log::warn!("blur resources refused: {error}");
                return Err("GPU refused blur resources");
            }
            live.held = Some(held);
            live.counts.live_bytes += bytes;
        }
        let Live { held: Some(held), counts, backings, .. } = live else { return Ok(()) };
        let ((), error) = egui_wgpu::capture_errors(device, || held.back(device, backings.len(), counts));
        if let Some(error) = error {
            log::warn!("blur marker resources refused: {error}");
            return Err("GPU refused blur marker resources");
        }
        Ok(())
    }

    /// Where the view, its clip and its ground are drawn. A layer may be moved or scaled after it
    /// was laid out, so this is asked when the frame is drawn.
    fn place_on_screen(&self) -> Option<[Rect; 3]> {
        let moved = self.ctx.layer_transform_to_global(self.layer).unwrap_or(TSTransform::IDENTITY);
        if !moved.translation.is_finite() || !moved.scaling.is_finite() || moved.scaling <= 0.0 {
            return None;
        }
        let place = self.place.map(|rect| moved.mul_rect(rect));
        (place.iter().all(|rect| rect.is_finite()) && place[0].is_positive()).then_some(place)
    }

    fn ground(&self, [_, clip, ground]: [Rect; 3], scale: f32) -> Option<Settings> {
        let pixels = |rect: Rect| [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(|points| points * scale);
        Settings {
            encodes: self.effect.setup.format.is_srgb(),
            area: pixels(ground),
            bounds: pixels(clip),
            colours: self.colours.map(|colour| colour.to_normalized_gamma_f32()),
            ..Settings::default()
        }
        .finite()
    }

    /// Everything the picture depends on.
    fn fingerprint(&self, size: [u32; 2], scale: f32, place: [Rect; 3]) -> u64 {
        let mut hasher = DefaultHasher::new();
        torno_viewport_gpu::view::frame_key(&self.view.0).hash(&mut hasher);
        self.colours.hash(&mut hasher);
        (size, scale.to_bits()).hash(&mut hasher);
        for Rect { min, max } in place {
            [min.x, min.y, max.x, max.y].map(f32::to_bits).hash(&mut hasher);
        }
        hasher.finish()
    }
}

/// `rect` in whole pixels of a target of `size`: left, top, width and height. `None` when none of
/// it is on the target.
fn pixels(rect: Rect, scale: f32, size: [u32; 2]) -> Option<[u32; 4]> {
    let within = |points: f32, side: u32| (points * scale).round().clamp(0.0, side as f32) as u32;
    let (left, right) = (within(rect.min.x, size[0]), within(rect.max.x, size[0]));
    let (top, bottom) = (within(rect.min.y, size[1]), within(rect.max.y, size[1]));
    (left < right && top < bottom).then(|| [left, top, right - left, bottom - top])
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn a_rect_becomes_the_whole_pixels_it_has_on_the_target() {
        let rect = |x0, y0, x1, y1| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        assert_eq!(pixels(rect(1.0, 2.0, 3.0, 5.0), 2.0, [100, 100]), Some([2, 4, 4, 6]));
        assert_eq!(pixels(rect(-10.0, 90.0, 10.0, 500.0), 1.0, [100, 100]), Some([0, 90, 10, 10]), "cut to the target");
        assert_eq!(pixels(rect(200.0, 0.0, 300.0, 10.0), 1.0, [100, 100]), None, "off the target");
        assert_eq!(pixels(rect(5.0, 5.0, 1.0, 1.0), 1.0, [100, 100]), None, "inside out");
        assert_eq!(pixels(Rect::NAN, 1.0, [100, 100]), None);
    }
}
