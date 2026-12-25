// SPDX-License-Identifier: MIT OR Apache-2.0
//! The frame drawn in runs: up to each backing mark, then what is under it is blurred into
//! place, then on. The blur is the down and up pyramid of Bjørge's "dual Kawase" filter
//! (SIGGRAPH 2015) in linear light. The view's picture is kept and copied back while nothing
//! that decides it changes.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::ops::Range;
use std::sync::Arc;

use egui::epaint::{ClippedPrimitive, Primitive};
use egui::{Color32, Rect};
use egui_wgpu::{CallbackTrait, FrameCompositor, Renderer, ScreenDescriptor, wgpu};
use web_time::Instant;

use super::native::{Host, Shared};
use super::{Capability, Counters, PaintedFrame, schedule_capped};

/// The most backings one frame may hold.
pub(super) const MAX_BACKINGS: usize = 256;
/// What the blur's textures may take.
const BUDGET: u64 = 256 * 1024 * 1024;
const LEVELS: usize = 5;
const LEVEL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const LEVEL_BYTES: u64 = 8;
/// One pass's numbers: four vectors.
const PARAMS: u64 = 64;
/// The spacing of the passes' numbers in the buffer: the largest offset alignment there is.
const SLOT: u64 = 256;
const SLOTS: u64 = (MAX_BACKINGS as u64) * 2 * (LEVELS as u64) + 8;

const NO_SOURCE: &str = "no viewport source in the last painted frame";
const REFUSED: &str = "GPU refused blur resources";
const TOO_BIG: &str = "blur target is empty, exceeds device limits or memory budget";

/// A place in the paint list. It draws nothing by itself.
pub(super) enum Marker {
    /// A surface follows that wants what is under it blurred. Corner radii: nw, ne, sw, se.
    Backing {
        corners: [f32; 4],
        opacity: f32,
    },
    /// The view's ground follows.
    SourceStart {
        fingerprint: u64,
        colours: [Color32; 2],
        opaque: bool,
    },
    SourceEnd,
}

impl CallbackTrait for Marker {
    fn paint(&self, _: egui::PaintCallbackInfo, _: &mut wgpu::RenderPass<'static>, _: &egui_wgpu::CallbackResources) {}
}

/// Window size and view colours: a refusal stands until one of them changes.
type Conditions = ([u32; 2], Option<[Color32; 2]>);

/// Everything the blur knows.
#[derive(Default)]
pub(super) struct Data {
    pub host: Option<Host>,
    pub radius: f32,
    /// The host said there is nothing to blur behind for now.
    pub blocked: bool,
    pub no_view: bool,
    pub cap: Option<usize>,
    pub surface_alpha: Option<u8>,
    pub frame: u64,
    pub counters: Counters,
    pub painted: Option<PaintedFrame>,
    pub geometry: Option<[Rect; 3]>,
    other_viewport: bool,
    /// The GPU could not do it.
    refusal: Option<(&'static str, Conditions)>,
    /// The last frame's source could not be used.
    source_refusal: Option<&'static str>,
    colours: Option<[Color32; 2]>,
    gpu: Option<Gpu>,
    /// The fingerprint of the kept picture, and of the one being drawn.
    kept: Option<u64>,
    drawn: Option<u64>,
    composed: bool,
    last: Option<(u64, Instant)>,
}

impl Data {
    fn static_refusal(&self) -> Option<&'static str> {
        self.host.as_ref().map_or(Some("no GPU host"), Host::refusal)
    }

    pub fn wants_compositor(&self) -> bool {
        self.radius > 0.0 && self.static_refusal().is_none()
    }

    pub fn enabled(&self) -> bool {
        self.wants_compositor() && !self.blocked && !self.no_view && self.refusal.is_none()
    }

    pub fn capability(&self) -> Capability {
        self.static_refusal()
            .or_else(|| self.no_view.then_some("workspace has no viewport source recipe"))
            .or_else(|| self.refusal.map(|(why, _)| why))
            .or(self.source_refusal)
            .map_or(Capability::Available, Capability::Unavailable)
    }

    pub fn restart_measuring(&mut self) {
        self.painted = None;
        self.last = None;
    }

    /// Lets go of every GPU object.
    pub fn release(&mut self) {
        self.gpu = None;
        self.kept = None;
        self.drawn = None;
        self.composed = false;
        self.geometry = None;
        self.restart_measuring();
        self.counters.clear_live();
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn source_texture(&self) -> Option<wgpu::Texture> {
        self.kept?;
        self.gpu.as_ref()?.targets.as_ref().map(|t| t.source.clone())
    }
}

/// The bytes of the textures for a window of `size` with `levels` steps and `pixel` bytes a pixel.
pub(super) fn budget(size: [u32; 2], levels: usize, pixel: u64) -> Option<u64> {
    let [w, h] = size;
    if w == 0 || h == 0 {
        return None;
    }
    let mut bytes = u64::from(w).checked_mul(u64::from(h))?.checked_mul(pixel)?.checked_mul(2)?;
    for level in 1..=levels.min(LEVELS) {
        let [w, h] = level_size(size, level);
        bytes = bytes.checked_add(u64::from(w).checked_mul(u64::from(h))?.checked_mul(LEVEL_BYTES)?)?;
    }
    (bytes <= BUDGET).then_some(bytes)
}

fn level_size(size: [u32; 2], level: usize) -> [u32; 2] {
    size.map(|v| (v >> level.min(31)).max(1))
}

/// A rectangle of whole pixels: left, top, right, bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Pixels([u32; 4]);

impl Pixels {
    /// The pixels of `rect` within a target of `size`; `None` when there are none.
    fn new(rect: Rect, size: [u32; 2], snap: fn(f32) -> f32) -> Option<Self> {
        let at = |v: f32, most: u32| {
            let v = snap(v);
            // A NaN lands on nothing.
            if v > 0.0 { (v.min(most as f32)) as u32 } else { 0 }
        };
        let [w, h] = size;
        let out = Self([at(rect.min.x, w), at(rect.min.y, h), at(rect.max.x, w), at(rect.max.y, h)]);
        (!out.is_empty()).then_some(out)
    }

    fn is_empty(self) -> bool {
        self.0[0] >= self.0[2] || self.0[1] >= self.0[3]
    }

    fn and(self, other: Self) -> Option<Self> {
        let [a, b, c, d] = self.0;
        let [e, f, g, h] = other.0;
        let out = Self([a.max(e), b.max(f), c.min(g), d.min(h)]);
        (!out.is_empty()).then_some(out)
    }

    /// Grown by `by` on every side, within `size`.
    fn grown(self, by: u32, size: [u32; 2]) -> Self {
        let [a, b, c, d] = self.0;
        Self([a.saturating_sub(by), b.saturating_sub(by), c.saturating_add(by).min(size[0]), d.saturating_add(by).min(size[1])])
    }

    /// The same area at a smaller step of the pyramid.
    fn at_level(self, level: usize, size: [u32; 2]) -> Self {
        let [a, b, c, d] = self.0;
        let shift = level.min(31);
        let [w, h] = level_size(size, level);
        let out = Self([(a >> shift).min(w - 1), (b >> shift).min(h - 1), (c >> shift).saturating_add(1), (d >> shift).saturating_add(1)]);
        Self([out.0[0], out.0[1], out.0[2].min(w), out.0[3].min(h)])
    }

    fn scissor(self, pass: &mut wgpu::RenderPass<'_>) {
        let [a, b, c, d] = self.0;
        pass.set_scissor_rect(a, b, c - a, d - b);
    }
}

fn times(rect: Rect, ppp: f32) -> Rect {
    Rect::from_min_max((rect.min.to_vec2() * ppp).to_pos2(), (rect.max.to_vec2() * ppp).to_pos2())
}

struct Backing {
    job: usize,
    rect: Rect,
    clip: Rect,
    corners: [f32; 4],
    opacity: f32,
}

struct Start {
    job: usize,
    ground: Rect,
    clip: Rect,
    fingerprint: u64,
    colours: [Color32; 2],
    opaque: bool,
}

#[derive(Default)]
struct Scan {
    /// For each job, the meshes before it (egui's buffers are numbered by mesh).
    meshes: Vec<usize>,
    starts: Vec<Start>,
    ends: Vec<usize>,
    backings: Vec<Backing>,
    view: Option<Rect>,
}

fn scan(jobs: &[ClippedPrimitive]) -> Scan {
    let mut out = Scan { meshes: Vec::with_capacity(jobs.len() + 1), ..Scan::default() };
    let mut meshes = 0;
    for (job, clipped) in jobs.iter().enumerate() {
        out.meshes.push(meshes);
        let paint = match &clipped.primitive {
            Primitive::Mesh(_) => {
                meshes += 1;
                continue;
            }
            Primitive::Callback(paint) => paint,
        };
        let Some(callback) = paint.callback.downcast_ref::<egui_wgpu::Callback>() else { continue };
        match callback.downcast_ref::<Marker>() {
            Some(Marker::Backing { corners, opacity }) => {
                out.backings.push(Backing { job, rect: paint.rect, clip: clipped.clip_rect, corners: *corners, opacity: *opacity });
            }
            Some(Marker::SourceStart { fingerprint, colours, opaque }) => out.starts.push(Start {
                job,
                ground: paint.rect,
                clip: clipped.clip_rect,
                fingerprint: *fingerprint,
                colours: *colours,
                opaque: *opaque,
            }),
            Some(Marker::SourceEnd) => out.ends.push(job),
            None => {
                let open = out.starts.len() > out.ends.len();
                if open && callback.downcast_ref::<torno_viewport_egui::ViewportCallback>().is_some() {
                    out.view = Some(paint.rect);
                }
            }
        }
    }
    out.meshes.push(meshes);
    out
}

/// The view as the blur's source.
struct Source {
    jobs: Range<usize>,
    /// What the ground covers, which is what is kept.
    region: Pixels,
    fingerprint: u64,
}

impl Data {
    /// Reads the frame's source; says why when there is one that cannot be used.
    fn source(&mut self, scan: &Scan, size: [u32; 2], ppp: f32) -> Result<Option<Source>, &'static str> {
        let Some(start) = scan.starts.first() else { return Ok(None) };
        self.colours = Some(start.colours);
        if scan.starts.len() > 1 {
            return Err("multiple viewport sources in one frame");
        }
        if !start.opaque {
            return Err("translucent viewport/background source unsupported");
        }
        let invalid = "invalid viewport source geometry";
        let (Some(&end), Some(view)) = (scan.ends.first(), scan.view) else { return Err(invalid) };
        let within = start.ground.expand(0.5).contains_rect(view);
        if end <= start.job || !start.ground.is_finite() || !view.is_finite() || !view.is_positive() || !within {
            return Err(invalid);
        }
        self.geometry = Some([view, start.clip, start.ground]);
        // The pixels whose centres the ground covers, inside egui's own scissor.
        let covered = Pixels::new(times(start.ground, ppp), size, |v| (v - 0.5).ceil());
        let clip = Pixels::new(times(start.clip, ppp), size, f32::round);
        let region = covered.zip(clip).and_then(|(a, b)| a.and(b)).ok_or(invalid)?;
        let mut hasher = DefaultHasher::new();
        (start.fingerprint, size, ppp.to_bits(), region).hash(&mut hasher);
        Ok(Some(Source { jobs: start.job..end + 1, region, fingerprint: hasher.finish() }))
    }
}

/// Pipelines and the passes' numbers: made once.
struct Kit {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
}

/// Textures of the window's size.
struct Targets {
    size: [u32; 2],
    composed: wgpu::Texture,
    composed_view: wgpu::TextureView,
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
    source: wgpu::Texture,
    levels: Vec<wgpu::TextureView>,
    /// Reads the composed frame.
    from_composed: wgpu::BindGroup,
    /// Reads each level.
    from_level: Vec<wgpu::BindGroup>,
}

struct Gpu {
    kit: Kit,
    targets: Option<Targets>,
}

fn kit(device: &wgpu::Device, format: wgpu::TextureFormat) -> Kit {
    let shader = device.create_shader_module(wgpu::include_wgsl!("blur.wgsl"));
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("torno blur"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(PARAMS),
                },
            ),
            entry(
                1,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("torno blur"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = |entry: &str, format, blend| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("torno blur"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("whole"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let over = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        // The frame's own alpha stays.
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
    };
    Kit {
        down: pipeline("down", LEVEL_FORMAT, None),
        up: pipeline("up", LEVEL_FORMAT, None),
        composite: pipeline("composite", format, Some(over)),
        copy: pipeline("copy", format, None),
        sampler: device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("torno blur"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        }),
        uniforms: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("torno blur passes"),
            size: SLOTS * SLOT,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        layout,
    }
}

fn targets(device: &wgpu::Device, kit: &Kit, size: [u32; 2], format: wgpu::TextureFormat) -> Targets {
    use wgpu::TextureUsages as Use;
    let texture = |label, size: [u32; 2], format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let composed = texture("torno blur frame", size, format, Use::RENDER_ATTACHMENT | Use::TEXTURE_BINDING | Use::COPY_SRC | Use::COPY_DST);
    let source = texture("torno blur source", size, format, Use::TEXTURE_BINDING | Use::COPY_SRC | Use::COPY_DST);
    let composed_view = composed.create_view(&Default::default());
    let levels: Vec<wgpu::TextureView> = (1..=LEVELS)
        .map(|level| {
            texture("torno blur step", level_size(size, level), LEVEL_FORMAT, Use::RENDER_ATTACHMENT | Use::TEXTURE_BINDING)
                .create_view(&Default::default())
        })
        .collect();
    let group = |view: &wgpu::TextureView| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("torno blur"),
            layout: &kit.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &kit.uniforms,
                        offset: 0,
                        size: wgpu::BufferSize::new(PARAMS),
                    }),
                },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&kit.sampler) },
            ],
        })
    };
    let from_composed = group(&composed_view);
    let from_level = levels.iter().map(group).collect();
    Targets { size, composed, composed_view, source, levels, from_composed, from_level }
}

/// Runs `make` and says whether the device took it.
fn checked<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> Result<T, &'static str> {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let valid = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let made = make();
    // Native devices answer at once.
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    let mut failed = false;
    for answer in [Box::pin(valid.pop()), Box::pin(memory.pop())] {
        let mut answer = answer;
        failed |= matches!(std::future::Future::poll(answer.as_mut(), &mut context), std::task::Poll::Ready(Some(_)));
    }
    if failed { Err(REFUSED) } else { Ok(made) }
}

impl Data {
    /// Makes what is missing for a window of `size`.
    fn prepare(&mut self, size: [u32; 2]) -> Result<(), &'static str> {
        let Some(host) = &self.host else { return Err(REFUSED) };
        let pixel = u64::from(host.format.block_copy_size(None).unwrap_or(16));
        let most = host.device.limits().max_texture_dimension_2d;
        let bytes = budget(size, LEVELS, pixel).filter(|_| size.iter().all(|v| *v <= most)).ok_or(TOO_BIG)?;
        if self.gpu.is_none() {
            let kit = checked(&host.device, || kit(&host.device, host.format))?;
            self.gpu = Some(Gpu { kit, targets: None });
            let c = &mut self.counters;
            c.pipelines_created += 4;
            c.live_pipelines += 4;
            c.buffers_created += 1;
            c.live_buffers += 1;
            c.live_bytes += SLOTS * SLOT;
        }
        let Some(gpu) = &mut self.gpu else { return Err(REFUSED) };
        if gpu.targets.as_ref().is_some_and(|t| t.size == size) {
            return Ok(());
        }
        gpu.targets = None;
        self.kept = None;
        let made = checked(&host.device, || targets(&host.device, &gpu.kit, size, host.format))?;
        gpu.targets = Some(made);
        let (textures, groups) = (2 + LEVELS as u64, 1 + LEVELS as u64);
        let c = &mut self.counters;
        c.textures_created += textures;
        c.live_textures = textures;
        c.bind_groups_created += groups;
        c.live_bind_groups = groups;
        c.live_bytes = SLOTS * SLOT + bytes;
        Ok(())
    }
}

/// One frame being put together.
struct Frame<'a> {
    renderer: &'a Renderer,
    screen: &'a ScreenDescriptor,
    jobs: &'a [ClippedPrimitive],
    meshes: &'a [usize],
    kit: &'a Kit,
    targets: &'a Targets,
    clear: [f32; 4],
    srgb: bool,
    /// The passes' numbers, written to the buffer at the end.
    numbers: Vec<u8>,
    drawn: usize,
    started: bool,
    counters: &'a mut Counters,
}

fn pass<'e>(encoder: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("torno blur"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

impl Frame<'_> {
    fn clear_colour(&self) -> wgpu::Color {
        let [r, g, b, a] = self.clear.map(f64::from);
        wgpu::Color { r, g, b, a }
    }

    /// Draws egui's jobs up to `end` onto the composed frame.
    fn draw_to(&mut self, encoder: &mut wgpu::CommandEncoder, end: usize) {
        let range = self.drawn..end.min(self.jobs.len()).max(self.drawn);
        if range.is_empty() && self.started {
            return;
        }
        let load = if self.started { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(self.clear_colour()) };
        let mut draw = pass(encoder, &self.targets.composed_view, load).forget_lifetime();
        let mesh = self.meshes.get(range.start).copied().unwrap_or(0);
        if let Some(jobs) = self.jobs.get(range.clone()) {
            self.renderer.render_with_mesh_offset(&mut draw, jobs, self.screen, mesh);
        }
        self.started = true;
        self.drawn = range.end;
        self.counters.composition_passes += 1;
    }

    /// Notes one pass's numbers and returns where they will be.
    fn numbers(&mut self, values: [[f32; 4]; 4]) -> Option<u32> {
        let at = self.numbers.len();
        if at as u64 >= SLOTS * SLOT {
            return None;
        }
        self.numbers.extend(values.iter().flatten().flat_map(|v| v.to_le_bytes()));
        self.numbers.resize(at + SLOT as usize, 0);
        u32::try_from(at).ok()
    }

    /// Blurs what is composed under `backing` and puts it back inside its rounded rectangle.
    fn blur(&mut self, encoder: &mut wgpu::CommandEncoder, backing: &Backing, levels: usize, reach: f32) {
        let size = self.targets.size;
        let ppp = self.screen.pixels_per_point;
        let shown = Pixels::new(times(backing.rect, ppp), size, f32::round);
        let clip = Pixels::new(times(backing.clip, ppp), size, f32::round);
        let Some(shown) = shown.zip(clip).and_then(|(a, b)| a.and(b)) else { return };
        // Far enough that nothing outside reaches the result.
        let margin = (f32::from(1_u16 << (levels + 2).min(15)) * (1.0 + reach)) as u32 + 2;
        let around = shown.grown(margin, size);
        let step = |from: [u32; 2]| [reach / from[0] as f32, reach / from[1] as f32, 0.0, 0.0];
        let decode = if self.srgb { 0.0 } else { 1.0 };
        for level in 1..=levels {
            let from = level_size(size, level - 1);
            let first = level == 1;
            let group = if first { Some(&self.targets.from_composed) } else { self.targets.from_level.get(level - 2) };
            let flags = [if first { decode } else { 0.0 }, 0.0, 0.0, 0.0];
            let (Some(group), Some(to), Some(at)) =
                (group, self.targets.levels.get(level - 1), self.numbers([step(from), flags, [0.0; 4], [0.0; 4]]))
            else {
                return;
            };
            let mut down = pass(encoder, to, wgpu::LoadOp::Load);
            around.at_level(level, size).scissor(&mut down);
            down.set_pipeline(&self.kit.down);
            down.set_bind_group(0, group, &[at]);
            down.draw(0..3, 0..1);
            drop(down);
            self.counters.blur_passes += 1;
        }
        for level in (1..levels).rev() {
            let from = level_size(size, level + 1);
            let (Some(group), Some(to), Some(at)) =
                (self.targets.from_level.get(level), self.targets.levels.get(level - 1), self.numbers([step(from), [0.0; 4], [0.0; 4], [0.0; 4]]))
            else {
                return;
            };
            let mut up = pass(encoder, to, wgpu::LoadOp::Load);
            around.at_level(level, size).scissor(&mut up);
            up.set_pipeline(&self.kit.up);
            up.set_bind_group(0, group, &[at]);
            up.draw(0..3, 0..1);
            drop(up);
            self.counters.blur_passes += 1;
        }
        let whole = times(backing.rect, ppp);
        let encode = if self.srgb { 0.0 } else { 1.0 };
        let finite = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let half = (whole.width().min(whole.height()) / 2.0).max(0.0);
        let corners = backing.corners.map(|c| finite(c * ppp).min(half));
        let rect = [whole.min.x, whole.min.y, whole.max.x, whole.max.y];
        let flags = [0.0, encode, finite(backing.opacity).min(1.0), 0.0];
        let Some(at) = self.numbers([step(level_size(size, 1)), flags, rect, corners]) else { return };
        let Some(group) = self.targets.from_level.first() else { return };
        let mut last = pass(encoder, &self.targets.composed_view, wgpu::LoadOp::Load);
        shown.scissor(&mut last);
        last.set_pipeline(&self.kit.composite);
        last.set_bind_group(0, group, &[at]);
        last.draw(0..3, 0..1);
        drop(last);
        self.counters.blur_passes += 1;
        self.counters.markers_drawn += 1;
    }

    /// The composed frame onto the window.
    fn present(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let Some(at) = self.numbers([[0.0; 4]; 4]) else { return };
        let load = wgpu::LoadOp::Clear(self.clear_colour());
        let mut out = pass(encoder, target, load);
        out.set_pipeline(&self.kit.copy);
        out.set_bind_group(0, &self.targets.from_composed, &[at]);
        out.draw(0..3, 0..1);
        drop(out);
        self.counters.present_passes += 1;
    }
}

fn copy(encoder: &mut wgpu::CommandEncoder, from: &wgpu::Texture, to: &wgpu::Texture, region: Pixels) {
    let [a, b, c, d] = region.0;
    let at =
        |texture| wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d { x: a, y: b, z: 0 }, aspect: wgpu::TextureAspect::All };
    encoder.copy_texture_to_texture(at(from), at(to), wgpu::Extent3d { width: c - a, height: d - b, depth_or_array_layers: 1 });
}

impl Data {
    fn compose(
        &mut self,
        renderer: &Renderer,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        jobs: &[ClippedPrimitive],
        screen: &ScreenDescriptor,
        clear: [f32; 4],
    ) -> bool {
        if !self.wants_compositor() {
            return false;
        }
        let size = screen.size_in_pixels;
        let ppp = screen.pixels_per_point;
        let found = scan(jobs);
        let source = self.source(&found, size, ppp);
        let conditions = (size, self.colours);
        if self.refusal.is_some_and(|(_, when)| when != conditions) {
            self.refusal = None;
        }
        // A frame with neither a source nor a backing says nothing about the source.
        let source = match source {
            Err(why) => {
                self.source_refusal = Some(why);
                return false;
            }
            Ok(None) if !found.backings.is_empty() => {
                self.source_refusal = Some(NO_SOURCE);
                return false;
            }
            Ok(source) => {
                if source.is_some() {
                    self.source_refusal = None;
                }
                source
            }
        };
        if found.backings.is_empty() || self.refusal.is_some() {
            return false;
        }
        if found.backings.len() > MAX_BACKINGS {
            self.refusal = Some(("blur panel limit exceeded", conditions));
            return false;
        }
        let Some((levels, reach)) = schedule_capped(self.radius, self.cap.unwrap_or(LEVELS)) else { return false };
        if let Err(why) = self.prepare(size) {
            self.release();
            self.refusal = Some((why, conditions));
            return false;
        }
        let kept = self.kept;
        let Data { host: Some(host), gpu: Some(Gpu { kit, targets: Some(targets) }), counters, .. } = self else { return false };
        let mut frame = Frame {
            renderer,
            screen,
            jobs,
            meshes: &found.meshes,
            kit,
            targets,
            clear,
            srgb: host.format.is_srgb(),
            numbers: Vec::new(),
            drawn: 0,
            started: false,
            counters,
        };
        let mut drawn = None;
        let mut backings = found.backings.iter().peekable();
        if let Some(source) = source {
            // The backings painted before the view.
            while let Some(backing) = backings.next_if(|b| b.job < source.jobs.start) {
                frame.draw_to(encoder, backing.job);
                frame.blur(encoder, backing, levels, reach);
            }
            // The levels are part of what is kept: a change of quality draws the view again.
            let mut hasher = DefaultHasher::new();
            (source.fingerprint, levels).hash(&mut hasher);
            let fingerprint = hasher.finish();
            if kept == Some(fingerprint) {
                frame.draw_to(encoder, source.jobs.start);
                copy(encoder, &targets.source, &targets.composed, source.region);
                frame.drawn = source.jobs.end;
                frame.counters.cache_hits += 1;
            } else {
                frame.draw_to(encoder, source.jobs.end);
                copy(encoder, &targets.composed, &targets.source, Pixels([0, 0, size[0], size[1]]));
                frame.counters.source_passes += 1;
            }
            drawn = Some(fingerprint);
        }
        for backing in backings {
            frame.draw_to(encoder, backing.job);
            frame.blur(encoder, backing, levels, reach);
        }
        frame.draw_to(encoder, jobs.len());
        frame.present(encoder, target);
        host.queue.write_buffer(&kit.uniforms, 0, &frame.numbers);
        if drawn != kept {
            // Not to be trusted until the commands have been submitted.
            self.kept = None;
        }
        self.drawn = drawn;
        self.composed = true;
        true
    }
}

/// The blur's place on the renderer.
pub(super) struct Compositor(pub Arc<Shared>);

impl FrameCompositor for Compositor {
    fn begin_viewport(&self, viewport: u64) {
        self.0.data().other_viewport = viewport != egui::ViewportId::ROOT.0.value();
    }

    fn suspend(&self) {
        self.0.data().release();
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
        let mut data = self.0.data();
        if data.other_viewport {
            return false;
        }
        data.composed = false;
        data.drawn = None;
        data.compose(renderer, encoder, target, jobs, screen, clear)
    }

    fn submitted(&self) {
        let mut data = self.0.data();
        if data.other_viewport {
            return;
        }
        if !data.composed {
            data.painted = None;
            return;
        }
        data.kept = data.drawn.take().or(data.kept);
        let now = Instant::now();
        let frame = data.frame;
        data.painted = Some(PaintedFrame {
            frame,
            interval_ms: data.last.map(|(_, then)| now.duration_since(then).as_secs_f64() * 1000.0),
            continuous: data.last.is_some_and(|(last, _)| last.checked_add(1) == Some(frame)),
        });
        data.last = Some((frame, now));
    }
}
