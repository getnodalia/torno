// SPDX-License-Identifier: MIT OR Apache-2.0
//! The blur drawn on a real device (a software one will do). Skipped without one unless
//! `TORNO_REQUIRE_GPU` is set.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use egui::epaint::mutex::RwLock;
use egui::{Color32, Context, Pos2, Rect, pos2, vec2};
use egui_wgpu::wgpu;
use torno_viewport_egui::ViewportCallback;
use torno_viewport_gpu::view;

use super::{Capability, Counters, FixturePolicy, State, fixture_budget, fixture_state, viewport};
use crate::container::Container;

const SIZE: [u32; 2] = [400, 300];
const PANEL: Rect = Rect::from_min_max(pos2(100.0, 80.0), pos2(260.0, 220.0));

struct Device {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn device() -> Option<Device> {
    let mut wanted = wgpu::InstanceDescriptor::new_without_display_handle();
    wanted.backends = wgpu::Backends::VULKAN | wgpu::Backends::METAL | wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(wanted);
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok();
    let found = adapter.and_then(|adapter| {
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).ok()?;
        Some(Device { adapter, device, queue })
    });
    if found.is_none() {
        assert!(std::env::var_os("TORNO_REQUIRE_GPU").is_none(), "a GPU adapter is required");
        eprintln!("skipped: no GPU adapter");
    }
    found
}

/// What the window shows in one frame of the fixture.
#[derive(Clone, Copy)]
struct Scene {
    ground: Color32,
    sources: usize,
    panels: usize,
    fill: Color32,
}

impl Default for Scene {
    fn default() -> Self {
        Self { ground: Color32::from_rgb(30, 60, 120), sources: 1, panels: 1, fill: Color32::from_black_alpha(20) }
    }
}

struct Window {
    gpu: Device,
    ctx: Context,
    renderer: Arc<RwLock<egui_wgpu::Renderer>>,
    output: wgpu::Texture,
    state: State,
    time: f64,
}

fn view_frame() -> view::Frame {
    let slot = || Arc::new(Mutex::new(None));
    view::Frame {
        product_lights: None,
        product: false,
        upload_error: None,
        key: 1,
        slot: slot(),
        sketch_key: 0,
        sketch_slot: slot(),
        hl_key: 0,
        hl_slot: slot(),
        pv_key: 0,
        pv_slot: slot(),
        pv_hide: false,
        preview_bounds: None,
        view_proj: [[0.0; 4]; 4],
        turned_depth: None,
        back: [0.0; 3],
        size_px: [SIZE[0] as f32, SIZE[1] as f32],
        clip: [[0.0; 4]; view::MAX_SECTION_PLANES],
        clip_hatch: [0; view::MAX_SECTION_PLANES],
        cap: [0.0; 4],
        images: Vec::new(),
        clouds: Vec::new(),
        analysis: [0.0; 8],
        analysis_colors: [0.0; 36],
        access: None,
        outline: false,
        eye: [0.0; 4],
        ao_radius: 0.0,
        ao_samples: view::AO_SAMPLES,
        ssaa: 1.0,
        hover_tint: [0.0; 3],
        selection_tint: [0.0; 3],
        hatch: Default::default(),
        sky: [0.0; 4],
        moving: None,
    }
}

impl Window {
    fn new(srgb: bool, policy: FixturePolicy) -> Option<Self> {
        let gpu = device()?;
        let format = if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm };
        let renderer = Arc::new(RwLock::new(egui_wgpu::Renderer::new(&gpu.device, format, Default::default())));
        let state = fixture_state(&gpu.adapter, &gpu.device, &gpu.queue, &renderer, format, policy);
        let output = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("window"),
            size: wgpu::Extent3d { width: SIZE[0], height: SIZE[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let ctx = Context::default();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        Some(Self { gpu, ctx, renderer, output, state, time: 0.0 })
    }

    /// Draws one frame the way the window does.
    fn frame(&mut self, scene: Scene) {
        self.time += 0.016;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0] as f32, SIZE[1] as f32))),
            time: Some(self.time),
            focused: true,
            ..Default::default()
        };
        let state = &mut self.state;
        let mut out = self.ctx.run_ui(input, |ui| {
            let _scope = state.begin(ui.ctx(), true);
            let screen = ui.ctx().content_rect();
            let painter = ui.ctx().layer_painter(egui::LayerId::background());
            for _ in 0..scene.sources {
                viewport(&painter, screen, ViewportCallback(view_frame()), screen, [scene.ground; 2]);
            }
            // Sharp stripes across the window, which a backing smooths.
            for k in 0..(SIZE[0] / 8) {
                let x = (k * 8) as f32;
                painter.rect_filled(Rect::from_min_size(pos2(x, 0.0), vec2(4.0, SIZE[1] as f32)), 0, Color32::WHITE);
            }
            let frame = egui::Frame::new().fill(scene.fill);
            for _ in 0..scene.panels {
                Container::paint_frame(&painter, frame, PANEL);
            }
        });
        let jobs = self.ctx.tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: SIZE, pixels_per_point: out.pixels_per_point };
        let Device { device, queue, .. } = &self.gpu;
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut renderer = self.renderer.write();
        for (id, deltas) in out.textures_delta.set.drain() {
            for delta in deltas {
                renderer.update_texture(device, queue, id, &delta);
            }
        }
        if let Some(effect) = &renderer.frame_compositor {
            effect.begin_viewport(egui::ViewportId::ROOT.0.value());
        }
        let extra = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        let target = self.output.create_view(&Default::default());
        let composed = renderer
            .frame_compositor
            .as_ref()
            .is_some_and(|effect| effect.render(&renderer, &mut encoder, &target, &jobs, &screen, [0.0, 0.0, 0.0, 1.0]));
        if !composed {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ordinary"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            renderer.render(&mut pass, &jobs, &screen);
        }
        queue.submit(extra.into_iter().chain([encoder.finish()]));
        if let Some(effect) = &renderer.frame_compositor {
            effect.submitted();
        }
        for id in out.textures_delta.free.drain() {
            renderer.free_texture(&id);
        }
        drop(renderer);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }

    fn frames(&mut self, scene: Scene, n: usize) {
        for _ in 0..n {
            self.frame(scene);
        }
    }

    fn pixels(&self, texture: &wgpu::Texture) -> Vec<u8> {
        let Device { device, queue, .. } = &self.gpu;
        let stride = (SIZE[0] * 4).next_multiple_of(256);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read back"),
            size: u64::from(stride * SIZE[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
            },
            texture.size(),
        );
        queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let mapped = buffer.get_mapped_range(..).unwrap();
        mapped.chunks(stride as usize).flat_map(|row| row[..(SIZE[0] * 4) as usize].to_vec()).collect()
    }

    fn shown(&self) -> Vec<u8> {
        self.pixels(&self.output)
    }

    fn counters(&self) -> Counters {
        self.state.counters()
    }
}

fn red(pixels: &[u8], x: u32, y: u32) -> i32 {
    i32::from(pixels[((y * SIZE[0] + x) * 4) as usize])
}

/// The difference between a white stripe and the ground beside it, along a row at `y`.
fn contrast(pixels: &[u8], x: u32, y: u32) -> i32 {
    let row: Vec<i32> = (x..x + 16).map(|x| red(pixels, x, y)).collect();
    row.iter().max().unwrap() - row.iter().min().unwrap()
}

fn assert_nothing_alive(c: Counters) {
    assert_eq!((c.live_textures, c.live_buffers, c.live_bind_groups, c.live_pipelines, c.live_bytes), (0, 0, 0, 0, 0), "{c:?}");
}

#[test]
fn a_translucent_surface_gets_what_is_under_it_blurred_and_nothing_else_changes() {
    for srgb in [false, true] {
        let Some(mut w) = Window::new(srgb, FixturePolicy::Rendering) else { return };
        let scene = Scene::default();
        assert_eq!(w.state.capability(), Capability::Available);
        w.frames(scene, 3);
        let plain = w.shown();
        assert_eq!(w.counters().textures_created, 0);
        assert_eq!(w.counters().markers_emitted, 0);
        assert!(w.renderer.read().frame_compositor.is_none());

        w.state.set_radius(18.0).unwrap();
        w.frames(scene, 3);
        let blurred = w.shown();
        assert!(contrast(&plain, 160, 150) > 80, "sharp without the blur: {}", contrast(&plain, 160, 150));
        assert!(contrast(&blurred, 160, 150) < 20, "srgb {srgb}: {}", contrast(&blurred, 160, 150));
        // The average stays that of the stripes and the ground, taken in linear light.
        let inside = red(&blurred, 180, 150);
        assert!((120..200).contains(&inside), "srgb {srgb}: {inside}");
        for (x, y) in [(20, 20), (300, 150), (180, 40), (180, 250), (90, 150), (270, 150)] {
            for x in x..x + 8 {
                assert_eq!(red(&plain, x, y), red(&blurred, x, y), "outside the surface at {x},{y}");
            }
        }
        assert!(w.state.painted_frame().is_some_and(|f| f.continuous && f.interval_ms.is_some()));

        // Still: the view is not drawn again, and no object is made.
        let before = w.counters();
        w.frames(scene, 5);
        let after = w.counters();
        assert_eq!(after.source_passes, before.source_passes);
        assert_eq!(after.cache_hits, before.cache_hits + 5);
        assert_eq!(after.markers_drawn, before.markers_drawn + 5);
        assert_eq!(after.blur_passes - before.blur_passes, 2 * 3 * 5, "three steps down and up for each backing");
        assert_eq!(
            (after.textures_created, after.buffers_created, after.bind_groups_created, after.pipelines_created),
            (before.textures_created, before.buffers_created, before.bind_groups_created, before.pipelines_created)
        );
        assert_eq!(w.shown(), blurred, "a still picture stays the same");

        // The kept picture is the view's own, without what was painted over it.
        let source = w.state.source_texture().unwrap();
        // Flat but for egui's dithering.
        assert!(contrast(&w.pixels(&source), 160, 150) <= 2);
        assert!(w.state.source_geometry().is_some_and(|[view, _, ground]| view == ground));

        // A change of the view's colours, or of quality, draws it once more.
        let changed = Scene { ground: Color32::from_rgb(90, 20, 20), ..scene };
        w.frames(changed, 3);
        assert_eq!(w.counters().source_passes, after.source_passes + 1);
        w.state.set_tier_cap(2);
        let before = w.counters();
        w.frames(changed, 3);
        assert_eq!(w.counters().source_passes, before.source_passes + 1);
        assert_eq!(w.counters().blur_passes - before.blur_passes, 2 * 2 * 3);
        assert_eq!(w.counters().textures_created, before.textures_created);
        w.state.set_tier_cap(5);

        // Every radius draws.
        for radius in [0.5, 8.0, 30.0, 60.0] {
            w.state.set_radius(radius).unwrap();
            w.frames(scene, 2);
            assert_eq!(w.state.capability(), Capability::Available, "{radius}");
        }

        w.state.set_radius(0.0).unwrap();
        assert_nothing_alive(w.counters());
        assert!(w.renderer.read().frame_compositor.is_none());
        assert!(w.state.source_texture().is_none() && w.state.painted_frame().is_none());
        w.frames(scene, 2);
        assert_eq!(w.shown(), plain, "off restores the picture");
    }
}

#[test]
fn an_opaque_surface_and_a_blocked_host_get_no_backing() {
    let Some(mut w) = Window::new(false, FixturePolicy::Rendering) else { return };
    w.state.set_radius(18.0).unwrap();
    w.frames(Scene { fill: Color32::from_rgb(9, 9, 9), ..Scene::default() }, 3);
    assert_eq!(w.counters().markers_emitted, 0);
    assert_eq!(w.counters().textures_created, 0);
    w.state.set_available(false);
    w.frames(Scene::default(), 3);
    assert_eq!(w.counters().markers_emitted, 0);
    assert_eq!(w.state.capability(), Capability::Available, "the host's own refusal is not the device's");
    w.state.set_available(true);
    w.frames(Scene::default(), 3);
    assert!(w.counters().markers_drawn > 0);
}

#[test]
fn a_frame_whose_source_cannot_be_used_says_why_and_recovers() {
    let Some(mut w) = Window::new(false, FixturePolicy::Rendering) else { return };
    w.state.set_radius(18.0).unwrap();
    let good = Scene::default();
    for (scene, reason) in [
        (Scene { sources: 0, ..good }, "no viewport source in the last painted frame"),
        (Scene { sources: 2, ..good }, "multiple viewport sources in one frame"),
        (Scene { ground: Color32::from_black_alpha(100), ..good }, "translucent viewport/background source unsupported"),
    ] {
        w.frames(good, 2);
        assert_eq!(w.state.capability(), Capability::Available);
        let drawn = w.counters().markers_drawn;
        w.frames(scene, 2);
        assert_eq!(w.state.capability(), Capability::Unavailable(reason));
        assert_eq!(w.counters().markers_drawn, drawn, "{reason}");
    }
    w.frames(good, 2);
    assert_eq!(w.state.capability(), Capability::Available);
}

#[test]
fn too_many_backings_are_refused_until_something_changes() {
    let Some(mut w) = Window::new(false, FixturePolicy::Rendering) else { return };
    w.state.set_radius(8.0).unwrap();
    w.frames(Scene { panels: 256, ..Scene::default() }, 2);
    assert_eq!(w.state.capability(), Capability::Available);
    let many = Scene { panels: 257, ..Scene::default() };
    w.frames(many, 3);
    assert_eq!(w.state.capability(), Capability::Unavailable("blur panel limit exceeded"));
    let before = w.counters();
    w.frames(many, 3);
    assert_eq!(w.counters().markers_emitted, before.markers_emitted, "no more backings are asked for");
    w.frames(Scene { ground: Color32::from_rgb(1, 2, 3), ..Scene::default() }, 3);
    assert_eq!(w.state.capability(), Capability::Available);
}

#[test]
fn suspending_lets_go_and_the_next_frame_builds_again() {
    let Some(mut w) = Window::new(false, FixturePolicy::Rendering) else { return };
    w.state.set_radius(18.0).unwrap();
    w.frames(Scene::default(), 3);
    assert!(w.counters().live_textures > 0 && w.counters().live_bytes > 0);
    let effect = w.renderer.read().frame_compositor.clone().unwrap();
    effect.suspend();
    assert_nothing_alive(w.counters());
    let passes = w.counters().source_passes;
    w.frames(Scene::default(), 2);
    assert!(w.counters().live_textures > 0);
    assert_eq!(w.counters().source_passes, passes + 1);
    let renderer = w.renderer.clone();
    drop(w);
    assert!(renderer.read().frame_compositor.is_none(), "dropping the state takes the compositor along");
}

#[test]
fn the_app_refuses_a_software_adapter() {
    let Some(mut w) = Window::new(false, FixturePolicy::Production) else { return };
    if !w.state.software_adapter() {
        eprintln!("skipped: the adapter is not a software one");
        return;
    }
    let refused = Capability::Unavailable("software adapter (gpu-software)");
    w.state.set_radius(18.0).unwrap();
    w.frames(Scene::default(), 4);
    assert_eq!(w.state.capability(), refused);
    assert_eq!(w.state.radius(), 18.0);
    let c = w.counters();
    assert_eq!((c.textures_created, c.buffers_created, c.pipelines_created, c.markers_emitted), (0, 0, 0, 0));
}

#[test]
fn the_textures_have_a_budget() {
    for levels in 2..=5 {
        for size in [[1, 1], [800, 600], [3840, 2160]] {
            assert!(fixture_budget(size, levels).is_some(), "{size:?}");
        }
        for size in [[0, 1], [1, 0], [u32::MAX, 2], [u32::MAX, u32::MAX], [16384, 16384]] {
            assert_eq!(fixture_budget(size, levels), None, "{size:?}");
        }
    }
    assert!(fixture_budget([800, 600], usize::MAX).is_some());
}

#[test]
#[ignore = "benchmark"]
fn bench_blur() {
    let Some(mut w) = Window::new(false, FixturePolicy::Rendering) else { return };
    let scene = Scene::default();
    for radius in [0.0, 8.0, 18.0, 60.0] {
        w.state.set_radius(radius).unwrap();
        w.frames(scene, 3);
        let frames = 100;
        let started = std::time::Instant::now();
        w.frames(scene, frames);
        eprintln!("radius {radius}: {:.3} ms per frame at {SIZE:?}", started.elapsed().as_secs_f64() * 1000.0 / frames as f64);
    }
}
