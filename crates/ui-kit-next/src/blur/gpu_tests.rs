// SPDX-License-Identifier: MIT OR Apache-2.0
//! End-to-end GPU verification of the backdrop blur compositor across texture formats, caching, and failure modes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;

use egui::epaint::mutex::RwLock;
use egui::{Color32, Context, Frame, Pos2, RawInput, Rect, Shape, pos2, vec2};
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor, wgpu};
use torno_viewport_egui::ViewportCallback;
use torno_viewport_gpu::view;

use super::{Capability, FixturePolicy, State, decorate, fixture_budget, fixture_state, schedule, viewport};

const CANVAS_W: u32 = 256;
const CANVAS_H: u32 = 160;
const PANEL_RECT: Rect = Rect { min: Pos2 { x: 40.0, y: 24.0 }, max: Pos2 { x: 216.0, y: 136.0 } };

struct GpuHarness {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Arc<RwLock<Renderer>>,
    format: wgpu::TextureFormat,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    ctx: Context,
}

impl GpuHarness {
    fn open(format: wgpu::TextureFormat) -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
                apply_limit_buckets: false,
            }))
            .ok()
        });

        let Some(adapter) = adapter else {
            if std::env::var_os("TORNO_REQUIRE_GPU").is_some() {
                panic!("TORNO_REQUIRE_GPU is set but no wgpu adapter is available");
            }
            return None;
        };

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        let renderer = Arc::new(RwLock::new(Renderer::new(&device, format, RendererOptions::default())));
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("blur-test-target"),
            size: wgpu::Extent3d { width: CANVAS_W, height: CANVAS_H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
        Some(Self { adapter, device, queue, renderer, format, target, target_view, ctx: Context::default() })
    }

    fn state(&self, policy: FixturePolicy) -> State {
        fixture_state(&self.adapter, &self.device, &self.queue, &self.renderer, self.format, policy)
    }

    fn render_frame(&self, state: &mut State, has_view: bool, draw: impl FnMut(&mut egui::Ui)) -> Vec<[u8; 4]> {
        let screen_rect = Rect::from_min_size(Pos2::ZERO, vec2(CANVAS_W as f32, CANVAS_H as f32));
        let input = RawInput { screen_rect: Some(screen_rect), ..Default::default() };

        let mut draw = draw;
        let mut output = self.ctx.run_ui(input, |ui| {
            let _scope = state.begin(ui.ctx(), has_view);
            draw(ui);
        });

        let primitives = self.ctx.tessellate(output.shapes, 1.0);
        let screen = ScreenDescriptor { size_in_pixels: [CANVAS_W, CANVAS_H], pixels_per_point: 1.0 };

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("blur-test-frame") });
        let mut guard = self.renderer.write();
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                guard.update_texture(&self.device, &self.queue, *id, delta);
            }
        }
        let extra = guard.update_buffers(&self.device, &self.queue, &mut encoder, &primitives, &screen);

        let compositor = guard.frame_compositor.clone();
        let composed = if let Some(ref compositor) = compositor {
            compositor.begin_viewport(egui::ViewportId::ROOT.0.value());
            compositor.render(&guard, &mut encoder, &self.target_view, &primitives, &screen, [0.0, 0.0, 0.0, 1.0])
        } else {
            false
        };

        if !composed {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("blur-test-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            guard.render(&mut pass, &primitives, &screen);
        }

        for id in &output.textures_delta.free {
            guard.free_texture(id);
        }
        output.textures_delta.clear();
        drop(guard);

        let mut commands = extra;
        commands.push(encoder.finish());
        self.queue.submit(commands);
        if let Some(compositor) = compositor {
            compositor.submitted();
        }
        self.read_texture(&self.target)
    }

    fn read_texture(&self, texture: &wgpu::Texture) -> Vec<[u8; 4]> {
        let width = texture.width();
        let height = texture.height();
        let unpadded = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("blur-readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("blur-copy") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(height) },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().unwrap().unwrap();

        let mapped = slice.get_mapped_range().unwrap();
        let mut out = Vec::with_capacity((width * height) as usize);
        for row in 0..height as usize {
            let row_start = row * padded as usize;
            for col in 0..width as usize {
                let off = row_start + col * 4;
                out.push([mapped[off], mapped[off + 1], mapped[off + 2], mapped[off + 3]]);
            }
        }
        drop(mapped);
        staging.unmap();
        out
    }
}

fn blank_viewport_callback() -> ViewportCallback {
    let empty_slot = view::SceneSlot::default;
    ViewportCallback(view::Frame {
        product_lights: None,
        product: false,
        upload_error: None,
        key: 1,
        slot: empty_slot(),
        sketch_key: 0,
        sketch_slot: empty_slot(),
        hl_key: 0,
        hl_slot: empty_slot(),
        pv_key: 0,
        pv_slot: empty_slot(),
        pv_hide: false,
        preview_bounds: None,
        view_proj: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
        turned_depth: None,
        back: [0.0, 0.0, 1.0],
        size_px: [CANVAS_W as f32, CANVAS_H as f32],
        clip: [[0.0; 4]; view::MAX_SECTION_PLANES],
        clip_hatch: [0; view::MAX_SECTION_PLANES],
        cap: [0.0; 4],
        images: Vec::new(),
        clouds: Vec::new(),
        analysis: [0.0; 8],
        analysis_colors: [0.0; 36],
        access: None,
        outline: false,
        eye: [0.0, 0.0, 10.0, 1.0],
        ao_radius: 0.0,
        ao_samples: 0,
        ssaa: 1.0,
        hover_tint: [0.0; 3],
        selection_tint: [0.0; 3],
        hatch: Default::default(),
        sky: [0.0; 4],
        moving: None,
    })
}

fn paint_striped_scene(ui: &mut egui::Ui, ground: Color32, panel_alpha: u8, panel_count: usize, sources: usize) {
    let full = Rect::from_min_size(Pos2::ZERO, vec2(CANVAS_W as f32, CANVAS_H as f32));
    let painter = ui.painter();
    for _ in 0..sources {
        viewport(painter, full, blank_viewport_callback(), full, [ground, ground]);
    }
    let stripe_w = 8.0;
    let mut x = 0.0;
    let mut idx = 0usize;
    while x < CANVAS_W as f32 {
        let color = if idx.is_multiple_of(2) { Color32::from_rgb(235, 240, 245) } else { Color32::from_rgb(20, 28, 40) };
        painter.rect_filled(Rect::from_min_size(pos2(x, 0.0), vec2(stripe_w, CANVAS_H as f32)), 0.0, color);
        x += stripe_w;
        idx += 1;
    }

    let fill = Color32::from_rgba_unmultiplied(40, 50, 60, panel_alpha);
    let frame = Frame::NONE.fill(fill).corner_radius(6.0);
    for p in 0..panel_count {
        let rect = if panel_count == 1 {
            PANEL_RECT
        } else {
            let col = (p % 16) as f32;
            let row = (p / 16) as f32;
            Rect::from_min_size(pos2(8.0 + col * 12.0, 8.0 + row * 8.0), vec2(10.0, 6.0))
        };
        let shape = Shape::rect_filled(rect, frame.corner_radius, fill);
        painter.add(decorate(painter, frame, rect, shape));
    }
}

fn region_luma_contrast(pixels: &[[u8; 4]], rect: Rect) -> f32 {
    let x0 = (rect.left() as u32 + 4).min(CANVAS_W - 1);
    let x1 = (rect.right() as u32).saturating_sub(4).min(CANVAS_W);
    let y0 = (rect.top() as u32 + 4).min(CANVAS_H - 1);
    let y1 = (rect.bottom() as u32).saturating_sub(4).min(CANVAS_H);
    let mut min_v = 255.0_f32;
    let mut max_v = 0.0_f32;
    for y in y0..y1 {
        for x in x0..x1 {
            let px = pixels[(y * CANVAS_W + x) as usize];
            let luma = 0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]);
            min_v = min_v.min(luma);
            max_v = max_v.max(luma);
        }
    }
    max_v - min_v
}

#[test]
fn blur_compositor_blurs_panels_caches_sources_and_cleans_up() {
    for format in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb] {
        let Some(harness) = GpuHarness::open(format) else {
            return;
        };
        let mut state = harness.state(FixturePolicy::Rendering);
        let ground_a = Color32::from_rgb(36, 44, 58);
        let ground_b = Color32::from_rgb(72, 52, 48);

        // Radius 0 produces no GPU resources and no frame compositor attachment.
        state.set_radius(0.0).unwrap();
        let baseline = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground_a, 140, 1, 1));
        assert_eq!(state.capability(), Capability::Available);
        assert!(harness.renderer.read().frame_compositor.is_none());
        assert_eq!(state.counters().markers_emitted, 0);
        assert_eq!(state.counters().textures_created, 0);

        // Radius 18 blurs inside PANEL_RECT while keeping outer pixels identical.
        state.set_radius(18.0).unwrap();
        let blurred_1 = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground_a, 140, 1, 1));
        assert_eq!(state.capability(), Capability::Available);
        assert!(state.painted_frame().is_some());
        assert!(state.source_texture().is_some());
        if let Some([view_rect, _clip, ground_rect]) = state.source_geometry() {
            assert_eq!(view_rect, ground_rect);
        }

        let base_contrast = region_luma_contrast(&baseline, PANEL_RECT);
        let blur_contrast = region_luma_contrast(&blurred_1, PANEL_RECT);
        assert!(blur_contrast < base_contrast * 0.5, "expected contrast drop: {base_contrast} -> {blur_contrast}");

        // Pixels outside the panel stay untouched.
        for x in 0..20usize {
            assert_eq!(baseline[x], blurred_1[x]);
        }

        // Second identical frame hits the source cache without creating new GPU resources.
        let before = state.counters();
        let blurred_2 = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground_a, 140, 1, 1));
        let after = state.counters();
        assert_eq!(after.source_passes, before.source_passes);
        assert_eq!(after.cache_hits, before.cache_hits + 1);
        assert_eq!(after.textures_created, before.textures_created);
        assert_eq!(after.buffers_created, before.buffers_created);
        assert_eq!(after.bind_groups_created, before.bind_groups_created);
        assert_eq!(after.pipelines_created, before.pipelines_created);
        let (levels, _) = schedule(18.0).unwrap();
        assert_eq!(after.blur_passes, before.blur_passes + 2 * levels as u64);
        assert_eq!(blurred_1, blurred_2);

        // Changing ground invalidates the cache and triggers a fresh source pass.
        let before_ground = state.counters();
        let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground_b, 140, 1, 1));
        assert_eq!(state.counters().source_passes, before_ground.source_passes + 1);

        // Tier cap constrains pyramid passes without reallocating textures.
        state.set_tier_cap(2);
        let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground_b, 140, 1, 1));
        let cap_before = state.counters();
        let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground_b, 140, 1, 1));
        let cap_after = state.counters();
        assert_eq!(cap_after.blur_passes, cap_before.blur_passes + 4);
        assert_eq!(cap_after.textures_created, cap_before.textures_created);

        // Valid radii remain available.
        for r in [0.5_f32, 8.0, 30.0, 60.0] {
            state.set_radius(r).unwrap();
            let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground_b, 140, 1, 1));
            assert_eq!(state.capability(), Capability::Available);
        }

        // Turning radius back to zero releases all live resources and restores baseline pixels.
        state.set_radius(0.0).unwrap();
        let restored = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground_a, 140, 1, 1));
        let c = state.counters();
        assert_eq!((c.live_textures, c.live_buffers, c.live_bind_groups, c.live_pipelines), (0, 0, 0, 0));
        assert!(harness.renderer.read().frame_compositor.is_none());
        assert!(state.source_texture().is_none());
        assert!(state.painted_frame().is_none());
        assert_eq!(restored, baseline);
    }
}

#[test]
fn opaque_panels_and_host_disable_skip_markers() {
    let Some(harness) = GpuHarness::open(wgpu::TextureFormat::Rgba8UnormSrgb) else {
        return;
    };
    let mut state = harness.state(FixturePolicy::Rendering);
    let ground = Color32::from_rgb(30, 40, 50);
    state.set_radius(16.0).unwrap();

    // Opaque panel emits no markers.
    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground, 255, 1, 1));
    assert_eq!(state.counters().markers_emitted, 0);

    // Host disable suppresses markers while preserving capability.
    state.set_available(false);
    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground, 140, 1, 1));
    assert_eq!(state.counters().markers_emitted, 0);
    assert_eq!(state.capability(), Capability::Available);

    state.set_available(true);
    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, ground, 140, 1, 1));
    assert!(state.counters().markers_emitted > 0);
}

#[test]
fn invalid_sources_panel_limit_and_suspend_recover_cleanly() {
    let Some(harness) = GpuHarness::open(wgpu::TextureFormat::Rgba8UnormSrgb) else {
        return;
    };
    let mut state = harness.state(FixturePolicy::Rendering);
    let opaque_ground = Color32::from_rgb(40, 50, 60);
    let translucent_ground = Color32::from_rgba_unmultiplied(40, 50, 60, 180);
    state.set_radius(12.0).unwrap();

    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, opaque_ground, 140, 1, 0));
    assert_eq!(state.capability(), Capability::Unavailable("no viewport source in the last painted frame"));

    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, opaque_ground, 140, 1, 2));
    assert_eq!(state.capability(), Capability::Unavailable("multiple viewport sources in one frame"));

    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, translucent_ground, 140, 1, 1));
    assert_eq!(state.capability(), Capability::Unavailable("translucent viewport/background source unsupported"));

    // Valid source restores availability.
    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, opaque_ground, 140, 1, 1));
    assert_eq!(state.capability(), Capability::Available);

    // Panel limit: 256 succeeds, 257 fails until scene changes.
    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, opaque_ground, 140, 256, 1));
    assert_eq!(state.capability(), Capability::Available);

    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, opaque_ground, 140, 257, 1));
    assert_eq!(state.capability(), Capability::Unavailable("blur panel limit exceeded"));

    let fresh_ground = Color32::from_rgb(80, 90, 100);
    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, fresh_ground, 140, 1, 1));
    assert_eq!(state.capability(), Capability::Available);

    // Suspend drops live GPU objects; next frame rebuilds them.
    let before_suspend = state.counters();
    if let Some(comp) = harness.renderer.read().frame_compositor.clone() {
        comp.suspend();
    }
    let suspended = state.counters();
    assert_eq!((suspended.live_textures, suspended.live_buffers, suspended.live_bind_groups, suspended.live_pipelines), (0, 0, 0, 0));

    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, fresh_ground, 140, 1, 1));
    assert!(state.counters().source_passes > before_suspend.source_passes);

    // Dropping State detaches the compositor from the renderer.
    drop(state);
    assert!(harness.renderer.read().frame_compositor.is_none());
}

#[test]
fn production_policy_refuses_software_adapter() {
    let Some(harness) = GpuHarness::open(wgpu::TextureFormat::Rgba8UnormSrgb) else {
        return;
    };
    let mut state = harness.state(FixturePolicy::Production);
    state.set_radius(14.0).unwrap();
    let _ = harness.render_frame(&mut state, true, |ui| paint_striped_scene(ui, Color32::from_rgb(30, 30, 30), 140, 1, 1));
    if state.software_adapter() {
        assert_eq!(state.capability(), Capability::Unavailable("software adapter (gpu-software)"));
        assert_eq!(state.radius(), 14.0);
        assert_eq!(state.counters().textures_created, 0);
        assert_eq!(state.counters().markers_emitted, 0);
    }
}

#[test]
fn texture_memory_budget_bounds_dimensions() {
    for size in [[1, 1], [800, 600], [3840, 2160]] {
        for levels in [2usize, 3, 4, 5, usize::MAX] {
            assert!(fixture_budget(size, levels).is_some(), "expected budget fit for {size:?} levels={levels}");
        }
    }
    for bad in [[0, 1], [1, 0], [u32::MAX, 2], [u32::MAX, u32::MAX], [16_384, 16_384]] {
        assert!(fixture_budget(bad, 4).is_none(), "expected budget rejection for {bad:?}");
    }
}
