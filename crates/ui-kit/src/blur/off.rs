//! The blur where there is no compositor to hook into: every call answers and nothing is drawn.

use egui::{Color32, Frame, Painter, Rect, Shape};

use super::{Capability, Counters, PaintedFrame, validate_radius};

/// Keeps the radius asked for, so settings read back what was set.
#[derive(Default)]
pub struct State {
    radius: f32,
}

/// A frame's blur; here there is nothing to end.
pub struct Scope;

impl State {
    pub fn install(&mut self, _: &egui_wgpu::RenderState, _: bool) {}

    pub fn set_radius(&mut self, radius: f32) -> Result<(), &'static str> {
        self.radius = validate_radius(radius)?;
        Ok(())
    }

    pub fn radius(&self) -> f32 {
        self.radius
    }

    pub fn capability(&self) -> Capability {
        Capability::Unavailable("web compositor integration unavailable")
    }

    pub fn capability_for(&self, _: egui::ViewportId) -> Capability {
        self.capability()
    }

    pub fn counters(&self) -> Counters {
        Counters::default()
    }

    pub fn painted_frame(&self) -> Option<PaintedFrame> {
        None
    }

    pub fn software_adapter(&self) -> bool {
        false
    }

    pub fn set_surface_alpha(&mut self, _: Option<u8>) {}

    pub fn set_available(&mut self, _: bool) {}

    pub fn set_tier_cap(&mut self, _: usize) {}

    pub fn begin(&mut self, _: &egui::Context, _: bool) -> Scope {
        Scope
    }
}

pub fn enabled() -> bool {
    false
}

pub fn panel_fill(fill: Color32) -> Color32 {
    fill
}

pub fn decorate(_: &Painter, _: Frame, _: Rect, shape: Shape) -> Shape {
    shape
}

pub fn viewport(painter: &Painter, rect: Rect, view: torno_viewport_egui::ViewportCallback, _: Rect, _: [Color32; 2]) {
    painter.add(egui_wgpu::Callback::new_paint_callback(rect, view));
}
