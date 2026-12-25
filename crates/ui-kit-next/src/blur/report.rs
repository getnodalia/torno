// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the blur tells its host.

use serde::Serialize;

/// Whether the blur can draw, and why not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Capability {
    Available,
    Unavailable(&'static str),
}

/// Totals of passes and created objects, and what is alive now.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Counters {
    pub source_passes: u64,
    pub cache_hits: u64,
    pub blur_passes: u64,
    pub composition_passes: u64,
    pub present_passes: u64,
    pub markers_emitted: u64,
    pub markers_drawn: u64,
    pub textures_created: u64,
    pub buffers_created: u64,
    pub bind_groups_created: u64,
    pub pipelines_created: u64,
    pub live_textures: u64,
    pub live_buffers: u64,
    pub live_bind_groups: u64,
    pub live_pipelines: u64,
    pub live_bytes: u64,
}

impl Counters {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear_live(&mut self) {
        self.live_textures = 0;
        self.live_buffers = 0;
        self.live_bind_groups = 0;
        self.live_pipelines = 0;
        self.live_bytes = 0;
    }
}

/// A frame that was painted with the blur.
#[derive(Clone, Copy, Debug)]
pub struct PaintedFrame {
    pub frame: u64,
    /// Since the blurred frame before it.
    pub interval_ms: Option<f64>,
    /// The blurred frame before it was the frame before it.
    pub continuous: bool,
}
