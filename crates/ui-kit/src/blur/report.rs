//! What the blur reports: whether it can run, what it has done, and when it last painted.

use serde::Serialize;

/// Whether the blur can run here, or why it can't.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Capability {
    Available,
    Unavailable(&'static str),
}

/// Work done since the start, and (`live_*`) what is held on the GPU now.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Counters {
    /// Times the 3D view was drawn again for the blur; a view at rest is not.
    pub source_passes: u64,
    /// Times a view at rest was reused.
    pub cache_hits: u64,
    pub blur_passes: u64,
    pub composition_passes: u64,
    pub present_passes: u64,
    /// Backings put in the interface, and backings that reached the screen.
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
    /// Everything held on the GPU was released.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear_live(&mut self) {
        *self = Self { live_textures: 0, live_buffers: 0, live_bind_groups: 0, live_pipelines: 0, live_bytes: 0, ..*self };
    }
}

/// A frame whose blur was submitted to the GPU, as the compositor saw it.
#[derive(Clone, Copy, Debug)]
pub struct PaintedFrame {
    pub frame: u64,
    /// Time since the painted frame before it, when that one was blurred too.
    pub interval_ms: Option<f64>,
    /// Whether the frame was part of a run (something moving), not a lone repaint.
    pub continuous: bool,
}
