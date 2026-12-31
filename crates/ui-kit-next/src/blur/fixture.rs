// SPDX-License-Identifier: MIT OR Apache-2.0
//! A blur on a device a test made.

use std::sync::Arc;

use egui::epaint::mutex::RwLock;
use egui_wgpu::wgpu;

use super::State;
use super::compositor::budget;
use super::native::Host;

/// Whether a software adapter is refused, as in the app, or draws.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FixturePolicy {
    Production,
    Rendering,
}

pub fn fixture_state(
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &Arc<RwLock<egui_wgpu::Renderer>>,
    format: wgpu::TextureFormat,
    policy: FixturePolicy,
) -> State {
    let mut host = Host::new(adapter, device, queue, format, Arc::default(), true);
    host.on_software = policy == FixturePolicy::Rendering;
    let mut state = State::default();
    state.adopt(host, renderer.clone());
    state
}

/// The bytes the blur's textures take for a window of `size`, or `None` when that is over its
/// budget.
pub fn fixture_budget(size: [u32; 2], levels: usize) -> Option<u64> {
    budget(size, levels, 4)
}
