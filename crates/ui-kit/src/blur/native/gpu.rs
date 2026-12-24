//! The pictures, buffers and pipelines the effect holds on the device.

use std::num::NonZeroU64;

use egui_wgpu::wgpu;
use wgpu::util::DeviceExt as _;

use crate::blur::Counters;

/// The filtered pictures hold light, not sRGB values, with room for it in the dark.
pub(super) const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(super) const USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING).union(wgpu::TextureUsages::COPY_SRC);

/// The most memory the pictures may take.
const MOST_BYTES: u64 = 256 * 1024 * 1024;

/// `Settings` in the shader.
const SETTINGS_FLOATS: usize = 24;
const SETTINGS_BYTES: usize = 4 * SETTINGS_FLOATS;

/// What a pass is told; `blur.wgsl` says what each pass reads.
#[derive(Clone, Copy, Default)]
pub(super) struct Settings {
    pub reach: f32,
    pub decode: bool,
    pub encodes: bool,
    pub opacity: f32,
    pub area: [f32; 4],
    pub bounds: [f32; 4],
    pub colours: [[f32; 4]; 3],
}

impl Settings {
    fn floats(&self) -> impl Iterator<Item = f32> {
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        let switches = [self.reach, flag(self.decode), flag(self.encodes), self.opacity];
        [switches, self.area, self.bounds].into_iter().chain(self.colours).flatten()
    }

    /// The settings, unless a number in them is not one.
    pub fn finite(self) -> Option<Self> {
        self.floats().all(f32::is_finite).then_some(self)
    }

    pub fn bytes(&self) -> [u8; SETTINGS_BYTES] {
        let mut bytes = [0; SETTINGS_BYTES];
        for (place, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(self.floats()) {
            place.copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }
}

/// The sizes of the picture as it is halved `levels` times, from the target's own.
fn halvings(size: [u32; 2], levels: usize) -> Vec<[u32; 2]> {
    std::iter::successors(Some(size), |size| Some(size.map(|side| side.div_ceil(2)))).take(levels + 1).collect()
}

/// The bytes of the pictures for a target of `size`; `None` when it has no area, is larger than
/// the device takes (`most_side`) or would take too much memory.
pub(super) fn picture_bytes(size: [u32; 2], levels: usize, most_side: u32) -> Option<u64> {
    if size.iter().any(|side| *side == 0 || *side > most_side) {
        return None;
    }
    let area = |[width, height]: [u32; 2]| u64::from(width).saturating_mul(u64::from(height));
    // Two pictures of the target at 4 bytes a pixel, and each filtered one at 8: every size once
    // going down but the first, and once coming up but the last.
    let sizes = halvings(size, levels);
    let (down, up) = (sizes.iter().skip(1), sizes.iter().take(levels));
    let pixels = down.chain(up).fold(area(size), |sum, size| sum.saturating_add(area(*size)));
    Some(pixels.saturating_mul(8)).filter(|bytes| *bytes <= MOST_BYTES)
}

/// A texture and its view.
pub(super) struct Picture {
    #[cfg_attr(not(any(test, feature = "test-support")), expect(dead_code, reason = "read back by the GPU tests"))]
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

/// What a pass reads: its settings and, but for the ground, a picture.
#[derive(Clone)]
pub(super) struct Input {
    pub settings: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Input {
    /// Cover the pass's target with `pipeline`.
    pub fn cover(&self, pass: &mut wgpu::RenderPass<'static>, pipeline: &wgpu::RenderPipeline) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// One pass of the filter.
pub(super) struct Step {
    pub from: Input,
    pub into: Picture,
    pub shrinks: bool,
}

/// A pipeline for each thing the shader draws.
pub(super) struct Pipelines {
    pub ground: wgpu::RenderPipeline,
    pub shrink: wgpu::RenderPipeline,
    pub grow: wgpu::RenderPipeline,
    pub backing: wgpu::RenderPipeline,
    pub show: wgpu::RenderPipeline,
}

/// Everything held for a target of one size, at one quality.
pub(super) struct Held {
    pub size: [u32; 2],
    pub levels: usize,
    pub draw: Pipelines,
    /// The 3D view alone, over its ground.
    pub view: Picture,
    pub ground: Input,
    /// The frame, painted here before it is shown.
    pub frame: Picture,
    pub shown: Input,
    /// The filter: the first step reads `frame`, each other the one before it.
    pub steps: Vec<Step>,
    /// The last step's picture, for each backing.
    pub backings: Vec<Input>,
    reads: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// What `view` shows ([`super::scene`]'s fingerprint), and what it will once submitted.
    pub contents: Option<u64>,
    pub drawing: Option<u64>,
    /// The effect's frame this was last made ready for.
    pub turn: u64,
}

impl Held {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, size: [u32; 2], (levels, reach): (usize, f32), counts: &mut Counters) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("blur sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // The ground reads no picture, so the view's own can't end up reading the interface.
        let settings_only = layout(device, "blur settings", &[SETTINGS]);
        let reads = layout(device, "blur picture and settings", &[PICTURE, SAMPLER, SETTINGS]);
        let draw = Pipelines::new(device, format, &settings_only, &reads, counts);

        let view = Picture::new(device, size, format, counts);
        let frame = Picture::new(device, size, format, counts);
        let ground = input(device, &settings_only, Settings::default(), &[], counts);
        let read = |picture: &Picture, settings, counts: &mut Counters| reading(device, &reads, &sampler, picture, settings, counts);
        let shown = read(&frame, Settings::default(), counts);

        let sizes = halvings(size, levels);
        let down = sizes.iter().skip(1).map(|size| (*size, true));
        let up = sizes.iter().take(levels).rev().map(|size| (*size, false));
        let mut steps: Vec<Step> = Vec::with_capacity(2 * levels);
        for (size, shrinks) in down.chain(up) {
            // The frame holds sRGB values. Where its format says so, the sampler decodes them.
            let decode = steps.is_empty() && !format.is_srgb();
            let from = steps.last().map_or(&frame, |step| &step.into);
            let from = read(from, Settings { reach, decode, ..Settings::default() }, counts);
            steps.push(Step { from, into: Picture::new(device, size, LIGHT, counts), shrinks });
        }
        Self { size, levels, draw, view, ground, frame, shown, steps, backings: Vec::new(), reads, sampler, contents: None, drawing: None, turn: 0 }
    }

    /// Have an input for each of `count` backings. They are kept for the frames after.
    pub fn back(&mut self, device: &wgpu::Device, count: usize, counts: &mut Counters) {
        let Some(filtered) = self.steps.last() else { return };
        for _ in self.backings.len()..count {
            self.backings.push(reading(device, &self.reads, &self.sampler, &filtered.into, Settings::default(), counts));
        }
    }
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        settings_only: &wgpu::BindGroupLayout,
        reads: &wgpu::BindGroupLayout,
        counts: &mut Counters,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("blur.wgsl"));
        let mut make = |draws: &str, group: &wgpu::BindGroupLayout, format, blend| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(draws),
                bind_group_layouts: &[Some(group)],
                immediate_size: 0,
            });
            counts.pipelines_created += 1;
            counts.live_pipelines += 1;
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(draws),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("cover"), buffers: &[], compilation_options: Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(draws),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            ground: make("ground", settings_only, format, None),
            shrink: make("shrink", reads, LIGHT, None),
            grow: make("grow", reads, LIGHT, None),
            backing: make("backing", reads, format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            show: make("show", reads, format, None),
        }
    }
}

impl Picture {
    fn new(device: &wgpu::Device, [width, height]: [u32; 2], format: wgpu::TextureFormat, counts: &mut Counters) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("blur picture"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: USAGE,
            view_formats: &[],
        });
        counts.textures_created += 1;
        counts.live_textures += 1;
        let view = texture.create_view(&Default::default());
        Self { texture, view }
    }
}

const PICTURE: (u32, wgpu::BindingType) = (
    0,
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    },
);
const SAMPLER: (u32, wgpu::BindingType) = (1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering));
const SETTINGS: (u32, wgpu::BindingType) = (
    2,
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: NonZeroU64::new(SETTINGS_BYTES as u64),
    },
);

fn layout(device: &wgpu::Device, label: &str, bindings: &[(u32, wgpu::BindingType)]) -> wgpu::BindGroupLayout {
    let entry = |(binding, ty): &(u32, wgpu::BindingType)| wgpu::BindGroupLayoutEntry {
        binding: *binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: *ty,
        count: None,
    };
    let entries: Vec<_> = bindings.iter().map(entry).collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries: &entries })
}

/// An input with `settings` in a buffer of its own, after the bindings in `picture`.
fn input(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    settings: Settings,
    picture: &[wgpu::BindGroupEntry<'_>],
    counts: &mut Counters,
) -> Input {
    let settings = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("blur settings"),
        contents: &settings.bytes(),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let mut entries = picture.to_vec();
    entries.push(wgpu::BindGroupEntry { binding: 2, resource: settings.as_entire_binding() });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("blur input"), layout, entries: &entries });
    counts.buffers_created += 1;
    counts.live_buffers += 1;
    counts.live_bytes += SETTINGS_BYTES as u64;
    counts.bind_groups_created += 1;
    counts.live_bind_groups += 1;
    Input { settings, group }
}

/// An input that reads `picture`.
fn reading(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    picture: &Picture,
    settings: Settings,
    counts: &mut Counters,
) -> Input {
    let entries = [
        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&picture.view) },
        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
    ];
    input(device, layout, settings, &entries, counts)
}

/// A pass that starts from `colour`.
pub(super) fn clear_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    into: &wgpu::TextureView,
    colour: wgpu::Color,
) -> wgpu::RenderPass<'static> {
    pass(encoder, label, into, wgpu::LoadOp::Clear(colour))
}

/// A pass that paints over what is there.
pub(super) fn over_pass(encoder: &mut wgpu::CommandEncoder, label: &str, into: &wgpu::TextureView) -> wgpu::RenderPass<'static> {
    pass(encoder, label, into, wgpu::LoadOp::Load)
}

fn pass(encoder: &mut wgpu::CommandEncoder, label: &str, into: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'static> {
    let target = wgpu::RenderPassColorAttachment {
        view: into,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
    };
    let descriptor = wgpu::RenderPassDescriptor { label: Some(label), color_attachments: &[Some(target)], ..Default::default() };
    encoder.begin_render_pass(&descriptor).forget_lifetime()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_written_in_the_shaders_order() {
        let settings = Settings {
            reach: 1.0,
            decode: true,
            encodes: false,
            opacity: 4.0,
            area: [5.0, 6.0, 7.0, 8.0],
            bounds: [9.0, 10.0, 11.0, 12.0],
            colours: [[13.0, 14.0, 15.0, 16.0], [17.0, 18.0, 19.0, 20.0], [21.0, 22.0, 23.0, 24.0]],
        };
        assert_eq!(settings.floats().count(), SETTINGS_FLOATS);
        let read: Vec<f32> = settings.bytes().as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let mut expected: Vec<f32> = (1..=24).map(|n| n as f32).collect();
        (expected[1], expected[2]) = (1.0, 0.0);
        assert_eq!(read, expected);
        assert!(Settings { opacity: f32::NAN, ..settings }.finite().is_none());
    }

    #[test]
    fn the_pictures_halve_and_their_memory_is_counted() {
        assert_eq!(halvings([5, 1], 2), [[5, 1], [3, 1], [2, 1]]);
        // Two of 4x4 at 4 bytes; 2x2 and 1x1 going down, 2x2 and 4x4 coming up at 8.
        assert_eq!(picture_bytes([4, 4], 2, 16), Some(2 * 16 * 4 + (4 + 1 + 4 + 16) * 8));
        assert_eq!(picture_bytes([17, 4], 2, 16), None, "larger than the device takes");
        assert_eq!(picture_bytes([0, 4], 2, 16), None);
        assert_eq!(picture_bytes([u32::MAX, u32::MAX], 5, u32::MAX), None, "the count does not wrap around");
    }
}
