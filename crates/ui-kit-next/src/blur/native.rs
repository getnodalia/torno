// SPDX-License-Identifier: MIT OR Apache-2.0
//! The blur's settings, the compositor's place on the renderer, and the marks left in a pass.

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use egui::epaint::mutex::RwLock;
use egui::{Color32, Context, Frame, Painter, Rect, Shape, ViewportId};
use egui_wgpu::{FrameCompositor, wgpu};
use torno_viewport_gpu::view;

use super::compositor::{Compositor, Data, Marker};
use super::{Capability, Counters, PaintedFrame, validate_radius};

pub(super) struct Shared(Mutex<Data>);

impl Shared {
    pub(super) fn data(&self) -> MutexGuard<'_, Data> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
}

fn current<T>(read: impl FnOnce(&Shared) -> Option<T>) -> Option<T> {
    CURRENT.with(|c| c.try_borrow().ok().and_then(|c| c.as_deref().and_then(read)))
}

/// The device the host draws with.
pub(super) struct Host {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub format: wgpu::TextureFormat,
    pub software: bool,
    pub lost: Arc<AtomicBool>,
    /// The scene is drawn apart from the window, whose pass has no depth or multisampling.
    pub split: bool,
    pub formats: bool,
    /// Draw on a software adapter too (test fixtures).
    pub on_software: bool,
}

impl Host {
    pub fn new(
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        lost: Arc<AtomicBool>,
        split: bool,
    ) -> Self {
        let usable = |format| {
            let features = adapter.get_texture_format_features(format);
            features.flags.contains(wgpu::TextureFormatFeatureFlags::FILTERABLE)
                && features.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING)
        };
        Self {
            device: device.clone(),
            queue: queue.clone(),
            format,
            software: adapter.get_info().device_type == wgpu::DeviceType::Cpu,
            lost,
            split,
            formats: usable(wgpu::TextureFormat::Rgba16Float) && usable(format),
            on_software: false,
        }
    }

    pub fn refusal(&self) -> Option<&'static str> {
        if self.lost.load(Ordering::Acquire) {
            Some("device lost")
        } else if self.software && !self.on_software {
            Some("software adapter (gpu-software)")
        } else if !self.split {
            Some("requires a native split scene and 1x UI without depth")
        } else if !self.formats {
            Some("required renderable filterable formats unavailable")
        } else {
            None
        }
    }
}

/// The blur, owned by the host.
#[derive(Default)]
pub struct State {
    shared: Arc<Shared>,
    renderer: Option<Arc<RwLock<egui_wgpu::Renderer>>>,
    installed: Option<Arc<dyn FrameCompositor>>,
}

impl Default for Shared {
    fn default() -> Self {
        Self(Mutex::new(Data::default()))
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.uninstall();
    }
}

/// The blur is current while this lives.
pub struct Scope {
    previous: Option<Arc<Shared>>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        CURRENT.with(|c| {
            if let Ok(mut c) = c.try_borrow_mut() {
                *c = previous;
            }
        });
    }
}

impl State {
    pub fn install(&mut self, render: &egui_wgpu::RenderState, split: bool) {
        let host = Host::new(&render.adapter, &render.device, &render.queue, render.target_format, render.device_lost.flag(), split);
        self.adopt(host, render.renderer.clone());
    }

    pub(super) fn adopt(&mut self, host: Host, renderer: Arc<RwLock<egui_wgpu::Renderer>>) {
        self.uninstall();
        self.shared.data().host = Some(host);
        self.renderer = Some(renderer);
    }

    pub fn radius(&self) -> f32 {
        self.shared.data().radius
    }

    pub fn set_radius(&mut self, radius: f32) -> Result<(), &'static str> {
        let radius = validate_radius(radius)?;
        let off = {
            let mut data = self.shared.data();
            if data.radius != radius {
                data.radius = radius;
                data.restart_measuring();
            }
            radius <= 0.0
        };
        if off {
            self.uninstall();
        }
        Ok(())
    }

    pub fn set_available(&mut self, allowed: bool) {
        self.shared.data().blocked = !allowed;
    }

    pub fn set_tier_cap(&mut self, quality: usize) {
        self.shared.data().cap = Some(quality.clamp(2, 5));
    }

    pub fn set_surface_alpha(&mut self, alpha: Option<u8>) {
        self.shared.data().surface_alpha = alpha;
    }

    pub fn software_adapter(&self) -> bool {
        self.shared.data().host.as_ref().is_some_and(|h| h.software)
    }

    pub fn capability(&self) -> Capability {
        self.shared.data().capability()
    }

    pub fn capability_for(&self, viewport: ViewportId) -> Capability {
        if viewport == ViewportId::ROOT { self.capability() } else { Capability::Unavailable("native pop-out source integration unavailable") }
    }

    pub fn counters(&self) -> Counters {
        self.shared.data().counters
    }

    pub fn painted_frame(&self) -> Option<PaintedFrame> {
        self.shared.data().painted
    }

    /// Makes the blur current for the pass. `has_view`: the workspace shows a view to blur.
    pub fn begin(&mut self, ctx: &Context, has_view: bool) -> Scope {
        let root = ctx.viewport_id() == ViewportId::ROOT;
        if root {
            let wanted = {
                let mut data = self.shared.data();
                data.no_view = !has_view;
                data.frame = ctx.cumulative_frame_nr();
                data.wants_compositor()
            };
            if wanted {
                self.attach();
            } else {
                self.uninstall();
            }
        }
        let next = root.then(|| self.shared.clone());
        let previous = CURRENT.with(|c| c.try_borrow_mut().ok().and_then(|mut c| std::mem::replace(&mut *c, next)));
        Scope { previous }
    }

    fn attach(&mut self) {
        if self.installed.is_some() {
            return;
        }
        let Some(renderer) = &self.renderer else { return };
        let effect: Arc<dyn FrameCompositor> = Arc::new(Compositor(self.shared.clone()));
        renderer.write().frame_compositor = Some(effect.clone());
        self.installed = Some(effect);
    }

    /// Takes the compositor off the renderer and lets go of its resources.
    fn uninstall(&mut self) {
        if let (Some(mine), Some(renderer)) = (self.installed.take(), &self.renderer) {
            let mut renderer = renderer.write();
            let ours = renderer.frame_compositor.as_ref().is_some_and(|c| std::ptr::addr_eq(Arc::as_ptr(c), Arc::as_ptr(&mine)));
            if ours {
                renderer.frame_compositor = None;
            }
        }
        self.shared.data().release();
    }

    /// The kept picture of the view.
    #[cfg(any(test, feature = "test-support"))]
    pub fn source_texture(&self) -> Option<wgpu::Texture> {
        self.shared.data().source_texture()
    }

    /// Where the view, its clip and its ground were in the last frame, in points.
    #[cfg(any(test, feature = "test-support"))]
    pub fn source_geometry(&self) -> Option<[Rect; 3]> {
        self.shared.data().geometry
    }
}

/// Whether the surfaces of this pass get a backing.
pub fn enabled() -> bool {
    current(|s| Some(s.data().enabled())).unwrap_or(false)
}

/// The fill a panel takes so that its backing shows through.
pub fn panel_fill(fill: Color32) -> Color32 {
    current(|s| {
        let data = s.data();
        data.surface_alpha.filter(|_| data.enabled())
    })
    .map_or(fill, |alpha| {
        let [r, g, b, _] = fill.to_srgba_unmultiplied();
        Color32::from_rgba_unmultiplied(r, g, b, alpha)
    })
}

fn finite_area(rect: Rect) -> bool {
    rect.is_finite() && rect.is_positive()
}

/// The mark under a surface, when it wants a backing.
pub(super) fn backing_marker(painter: &Painter, frame: Frame, content: Rect) -> Option<Shape> {
    let translucent = frame.fill.a() < 255 || painter.opacity() < 1.0;
    let rect = frame.widget_rect(content);
    if !translucent || !finite_area(rect) || painter.ctx().viewport_id() != ViewportId::ROOT {
        return None;
    }
    current(|s| {
        let mut data = s.data();
        if !data.enabled() {
            return None;
        }
        data.counters.markers_emitted = data.counters.markers_emitted.saturating_add(1);
        let c = frame.corner_radius;
        let marker = Marker::Backing { corners: [c.nw, c.ne, c.sw, c.se].map(f32::from), opacity: painter.opacity() };
        Some(Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, marker)))
    })
}

/// The marks before and after the view, when its picture is wanted.
pub(super) fn source_markers(painter: &Painter, rect: Rect, view: &view::Frame, ground: Rect, colours: [Color32; 2]) -> Option<(Shape, Shape)> {
    if painter.ctx().viewport_id() != ViewportId::ROOT {
        return None;
    }
    current(|s| s.data().wants_compositor().then_some(()))?;
    let mut hasher = DefaultHasher::new();
    hash_frame(&mut hasher, view);
    colours.map(|c| c.to_array()).hash(&mut hasher);
    for r in [rect, ground] {
        hash_floats(&mut hasher, &[r.min.x, r.min.y, r.max.x, r.max.y]);
    }
    let opaque = colours.iter().all(|c| c.a() == 255) && painter.opacity() >= 1.0;
    let start = Marker::SourceStart { fingerprint: hasher.finish(), colours, opaque };
    // The mark's rect is the ground: it moves with whatever transform moves the layer.
    let mark = |marker| Shape::Callback(egui_wgpu::Callback::new_paint_callback(ground, marker));
    Some((mark(start), mark(Marker::SourceEnd)))
}

fn hash_floats(hasher: &mut DefaultHasher, values: &[f32]) {
    for v in values {
        v.to_bits().hash(hasher);
    }
}

/// What decides the pixels of a view. Every field is named so that a new one has to be placed.
fn hash_frame(h: &mut DefaultHasher, frame: &view::Frame) {
    let view::Frame {
        product_lights,
        product,
        upload_error: _,
        key,
        slot: _,
        sketch_key,
        sketch_slot: _,
        hl_key,
        hl_slot: _,
        pv_key,
        pv_slot: _,
        pv_hide,
        preview_bounds,
        view_proj,
        turned_depth,
        back,
        size_px,
        clip,
        clip_hatch,
        cap,
        images,
        clouds,
        analysis,
        analysis_colors,
        access,
        outline,
        eye,
        ao_radius,
        ao_samples,
        ssaa,
        hover_tint,
        selection_tint,
        hatch,
        sky,
        moving,
    } = frame;
    (product, key, sketch_key, hl_key, pv_key, pv_hide, outline, ao_samples, clip_hatch).hash(h);
    for light in product_lights.iter().flatten() {
        hash_floats(h, light);
    }
    product_lights.as_ref().map(Vec::len).hash(h);
    format!("{preview_bounds:?}").hash(h);
    for column in view_proj.iter().chain(clip) {
        hash_floats(h, column);
    }
    turned_depth.map(|d| d.map(f32::to_bits)).hash(h);
    for values in [&back[..], size_px, cap, analysis, analysis_colors, eye, hover_tint, selection_tint, sky, &[*ao_radius, *ssaa]] {
        hash_floats(h, values);
    }
    for colour in hatch {
        hash_floats(h, colour);
    }
    images.len().hash(h);
    for image in images {
        (image.id, image.version, image.size).hash(h);
        for corner in &image.corners {
            hash_floats(h, corner);
        }
        hash_floats(h, &[image.opacity]);
    }
    clouds.len().hash(h);
    for cloud in clouds {
        (cloud.id, cloud.version).hash(h);
        format!("{:?}", cloud.style).hash(h);
    }
    access.as_ref().map(|a| (a.version, a.size)).hash(h);
    if let Some(moving) = moving {
        moving.key.hash(h);
        for column in &moving.transform {
            hash_floats(h, column);
        }
    }
}
