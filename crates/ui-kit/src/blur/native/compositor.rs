//! The frame, painted in runs with the filter between them.

use std::sync::atomic::Ordering;
use std::time::Instant;

use egui::ClippedPrimitive;
use egui::epaint::Primitive;
use egui_wgpu::{CallbackResources, FrameCompositor, Renderer, ScreenDescriptor, wgpu};

use super::gpu::{Input, clear_pass, over_pass};
use super::{Effect, PaintedFrame, backing};

/// What painting a frame needs, taken out of the lock: the backings lock it as they are painted.
struct Plan {
    /// The picture the interface is painted into.
    frame: wgpu::TextureView,
    show: wgpu::RenderPipeline,
    shown: Input,
    /// The backings' callbacks, sorted.
    backings: Vec<usize>,
}

impl Effect {
    /// The plan for this frame, or `None` to let the renderer paint it as always.
    fn plan(&self, size: [u32; 2]) -> Option<Plan> {
        let mut live = self.live.lock().ok()?;
        live.view_missing = !live.view_drawn;
        if live.view_missing {
            live.release();
            return None;
        }
        if live.refused.is_some() {
            return None;
        }
        let mut backings: Vec<usize> = live.backings.iter().map(|backing| backing.callback).collect();
        backings.sort_unstable();
        let held = live.held.as_ref().filter(|held| held.turn == live.turn && held.size == size)?;
        Some(Plan { frame: held.frame.view.clone(), show: held.draw.show.clone(), shown: held.shown.clone(), backings })
    }

    /// Filter what the frame has so far, for the next backing.
    fn filter(&self, encoder: &mut wgpu::CommandEncoder) {
        let Ok(mut live) = self.live.lock() else { return };
        let Some(held) = &live.held else { return };
        for step in &held.steps {
            let mut pass = clear_pass(encoder, "blur_backdrop", &step.into.view, wgpu::Color::TRANSPARENT);
            step.from.cover(&mut pass, if step.shrinks { &held.draw.shrink } else { &held.draw.grow });
        }
        let passes = held.steps.len() as u64;
        live.counts.blur_passes += passes;
    }
}

impl FrameCompositor for Effect {
    fn begin_viewport(&self, viewport: u64) {
        self.main_window.store(viewport == egui::ViewportId::ROOT.0.value(), Ordering::Relaxed);
    }

    fn screen(&self, screen: &ScreenDescriptor, _: &mut CallbackResources) {
        if self.on_main_window()
            && let Ok(mut live) = self.live.lock()
        {
            live.target = Some((screen.size_in_pixels, screen.pixels_per_point));
        }
    }

    fn suspend(&self) {
        // Another window closing says nothing about this one; a lost device does.
        if (self.on_main_window() || self.setup.lost.is_lost())
            && let Ok(mut live) = self.live.lock()
        {
            live.release();
            live.view_drawn = false;
        }
    }

    fn render(
        &self,
        renderer: &Renderer,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        jobs: &[ClippedPrimitive],
        screen: &ScreenDescriptor,
        clear: [f32; 4],
    ) -> bool {
        if !self.on_main_window() || self.setup.lost.is_lost() {
            return false;
        }
        let Some(plan) = self.plan(screen.size_in_pixels) else { return false };
        let is_backing = |job: &ClippedPrimitive| match &job.primitive {
            Primitive::Callback(callback) => plan.backings.binary_search(&backing::identity(callback)).is_ok(),
            Primitive::Mesh(_) => false,
        };

        let [r, g, b, a] = clear.map(f64::from);
        drop(clear_pass(encoder, "blur_ui_composition", &plan.frame, wgpu::Color { r, g, b, a }));
        let mut passes = 1;
        // The renderer keeps the meshes of the whole frame in a row: a run starts where the runs
        // before it ended.
        let mut meshes = 0;
        // A backing starts a run, so it sees all that was painted under it.
        for run in jobs.chunk_by(|_, next| !is_backing(next)) {
            if run.first().is_some_and(is_backing) {
                self.filter(encoder);
            }
            let mut pass = over_pass(encoder, "blur_ui_segment", &plan.frame);
            renderer.render_with_mesh_offset(&mut pass, run, screen, meshes);
            meshes += run.iter().filter(|job| matches!(job.primitive, Primitive::Mesh(_))).count();
            passes += 1;
        }
        plan.shown.cover(&mut clear_pass(encoder, "blur_present", target, wgpu::Color::TRANSPARENT), &plan.show);

        if let Ok(mut live) = self.live.lock() {
            live.counts.composition_passes += passes;
            live.counts.present_passes += 1;
            live.composed = true;
        }
        true
    }

    fn submitted(&self) {
        if !self.on_main_window() {
            return;
        }
        let Ok(mut live) = self.live.lock() else { return };
        if self.setup.lost.is_lost() {
            (live.painted, live.submitted) = (None, None);
            live.refuse("device lost");
            return;
        }
        // Only a frame with a blurred panel on screen says how long the blur takes.
        let blurred = std::mem::take(&mut live.composed) && live.counts.markers_drawn > live.drawn_before;
        let now = blurred.then(Instant::now);
        let before = std::mem::replace(&mut live.submitted, now);
        live.painted = now.map(|now| PaintedFrame {
            frame: live.frame,
            interval_ms: before.map(|before| now.duration_since(before).as_secs_f64() * 1000.0),
            continuous: live.continuous,
        });
        if let Some(held) = &mut live.held
            && let Some(contents) = held.drawing.take()
        {
            held.contents = Some(contents);
        }
    }
}
