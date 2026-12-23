//! The blur without a window, for GPU tests.

use std::sync::{Arc, OnceLock};

use egui::Rect;
use egui_wgpu::wgpu;

use super::{Setup, State, gpu};

/// Whether a fixture turns down a software adapter as the app does, or draws on it anyway.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FixturePolicy {
    Production,
    Rendering,
}

pub fn fixture_state(
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &Arc<egui::epaint::mutex::RwLock<egui_wgpu::Renderer>>,
    format: wgpu::TextureFormat,
    policy: FixturePolicy,
) -> State {
    let setup = Setup {
        adapter: adapter.clone(),
        device: device.clone(),
        queue: queue.clone(),
        lost: egui_wgpu::DeviceLost::watch(device),
        renderer: Arc::downgrade(renderer),
        format,
        software: adapter.get_info().device_type == wgpu::DeviceType::Cpu,
        plain_target: true,
        support: OnceLock::new(),
    };
    if policy == FixturePolicy::Rendering {
        let answer = setup.can_draw();
        setup.support.get_or_init(|| answer);
    }
    let mut state = State::default();
    state.setup = Some(setup);
    state
}

/// The bytes of the pictures for a target of `size`, or `None` when it is refused.
pub fn fixture_budget(size: [u32; 2], levels: usize) -> Option<u64> {
    gpu::picture_bytes(size, levels, 16384)
}

impl State {
    /// The 3D view's own picture.
    pub fn source_texture(&self) -> Option<wgpu::Texture> {
        self.look(|live| live.held.as_ref().map(|held| held.view.texture.clone())).flatten()
    }

    /// Where the view, its clip and its ground were last drawn, in points.
    pub fn source_geometry(&self) -> Option<[Rect; 3]> {
        self.look(|live| live.place).flatten()
    }
}
