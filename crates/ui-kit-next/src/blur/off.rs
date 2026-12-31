// SPDX-License-Identifier: MIT OR Apache-2.0
//! WebAssembly fallback for backdrop blur: keeps the host API intact without GPU work.

use egui::{Color32, Context, ViewportId};

use super::{Capability, Counters, PaintedFrame, validate_radius};

const WEB_REASON: &str = "web compositor integration unavailable";

/// Placeholder frame guard returned while running on the web target.
pub struct Scope;

/// Backdrop blur handle for WebAssembly builds where native compositing is absent.
#[derive(Default)]
pub struct State {
    stored_radius: f32,
}

impl State {
    /// Records the renderer handle on native targets; ignored on WebAssembly.
    pub fn install(&mut self, _render: &egui_wgpu::RenderState, _split: bool) {}

    /// Validates and remembers the requested blur radius.
    pub fn set_radius(&mut self, radius: f32) -> Result<(), &'static str> {
        let checked = validate_radius(radius)?;
        self.stored_radius = checked;
        Ok(())
    }

    /// Last validated blur radius.
    pub fn radius(&self) -> f32 {
        self.stored_radius
    }

    /// Reports why backdrop blur cannot run on the web backend.
    pub fn capability(&self) -> Capability {
        Capability::Unavailable(WEB_REASON)
    }

    /// Reports viewport capability; always unavailable on the web backend.
    pub fn capability_for(&self, _viewport: ViewportId) -> Capability {
        Capability::Unavailable(WEB_REASON)
    }

    /// Zeroed counters because no blur passes execute on WebAssembly.
    pub fn counters(&self) -> Counters {
        Counters::default()
    }

    /// No composited frame exists on WebAssembly.
    pub fn painted_frame(&self) -> Option<PaintedFrame> {
        None
    }

    /// WebAssembly does not inspect native GPU adapter types.
    pub fn software_adapter(&self) -> bool {
        false
    }

    /// Panel surface alpha override (unused on WebAssembly).
    pub fn set_surface_alpha(&mut self, _alpha: Option<u8>) {}

    /// Host availability toggle (unused on WebAssembly).
    pub fn set_available(&mut self, _allowed: bool) {}

    /// Blur pyramid tier cap (unused on WebAssembly).
    pub fn set_tier_cap(&mut self, _quality: usize) {}

    /// Enters a no-op blur scope for the current frame.
    pub fn begin(&mut self, _ctx: &Context, _has_view: bool) -> Scope {
        Scope
    }
}

/// Backdrop blur is never active on WebAssembly.
pub fn enabled() -> bool {
    false
}

/// Leaves panel fills unchanged when backdrop blur is absent.
pub fn panel_fill(fill: Color32) -> Color32 {
    fill
}
