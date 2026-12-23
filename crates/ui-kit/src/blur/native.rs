//! The blur on a native GPU.
//!
//! [`State`] belongs to the app and lives across frames. While a radius is set and the GPU can
//! do it, it holds one [`Effect`], which three parties share for a frame: the 3D view
//! ([`scene`]) draws itself a second time into a picture of its own, each panel ([`backing`])
//! asks for the filtered picture under it, and the renderer hands the whole frame to the
//! [`compositor`]. [`gpu`] is what the effect holds on the device.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Instant;

#[cfg(any(test, feature = "test-support"))]
use egui::Rect;
use egui::{Color32, ViewportId};
use egui_wgpu::wgpu;

use super::{Capability, Counters, PaintedFrame, validate_radius};
use Capability::{Available, Unavailable};

mod backing;
mod compositor;
#[cfg(any(test, feature = "test-support"))]
mod fixture;
mod gpu;
mod scene;

pub use backing::decorate;
#[cfg(any(test, feature = "test-support"))]
pub use fixture::{FixturePolicy, fixture_budget, fixture_state};
pub use scene::viewport;

/// The most halvings; [`State::set_tier_cap`] lowers it.
const FULL_QUALITY: usize = 5;

thread_local! {
    /// The effect of the frame being laid out, which the panels and the view add themselves to.
    static CURRENT: RefCell<Option<Arc<Effect>>> = const { RefCell::new(None) };
    /// The opacity that replaces the panels' own, for captures.
    static PANEL_ALPHA: Cell<Option<u8>> = const { Cell::new(None) };
}

/// The device the effect runs on, and whether it can.
#[derive(Clone)]
struct Setup {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    lost: egui_wgpu::DeviceLost,
    renderer: Weak<egui::epaint::mutex::RwLock<egui_wgpu::Renderer>>,
    format: wgpu::TextureFormat,
    software: bool,
    /// The 3D view is drawn by callbacks into a plain target, which the effect needs.
    plain_target: bool,
    /// Asked of the adapter once.
    support: OnceLock<Capability>,
}

impl Setup {
    fn support(&self) -> Capability {
        *self.support.get_or_init(|| if self.software { Unavailable("software adapter (gpu-software)") } else { self.can_draw() })
    }

    /// Whether the formats and the target allow the effect, whatever the adapter's speed.
    fn can_draw(&self) -> Capability {
        use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb};
        if !self.plain_target {
            return Unavailable("requires a native split scene and 1x UI without depth");
        }
        let filtered = |format| {
            let features = self.adapter.get_texture_format_features(format);
            features.allowed_usages.contains(gpu::USAGE) && features.flags.contains(wgpu::TextureFormatFeatureFlags::FILTERABLE)
        };
        let known = matches!(self.format, Rgba8Unorm | Bgra8Unorm | Rgba8UnormSrgb | Bgra8UnormSrgb);
        if known && filtered(self.format) && filtered(gpu::LIGHT) {
            Available
        } else {
            Unavailable("required renderable filterable formats unavailable")
        }
    }
}

/// The app's blur.
pub struct State {
    radius: f32,
    /// The app allows the effect (its preferences, safe graphics…).
    allowed: bool,
    quality: usize,
    panel_alpha: Option<u8>,
    setup: Option<Setup>,
    running: Option<Arc<Effect>>,
    /// The workspace on screen has a 3D view to blur.
    has_view: bool,
    /// Why the last effect gave up. Cleared when what it depended on changes.
    refused: Option<&'static str>,
    /// The counters of the effects before this one.
    totals: Counters,
    window: Option<[u32; 2]>,
    ground: Option<[Color32; 3]>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            radius: 0.0,
            allowed: true,
            quality: FULL_QUALITY,
            panel_alpha: None,
            setup: None,
            running: None,
            has_view: true,
            refused: None,
            totals: Counters::default(),
            window: None,
            ground: None,
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.stop();
    }
}

impl State {
    /// Run on `render`'s device from now on. `split`: the 3D view draws through callbacks.
    pub fn install(&mut self, render: &egui_wgpu::RenderState, split: bool) {
        self.start_over();
        self.setup = Some(Setup {
            adapter: render.adapter.clone(),
            device: render.device.clone(),
            queue: render.queue.clone(),
            lost: render.device_lost.clone(),
            renderer: Arc::downgrade(&render.renderer),
            format: render.target_format,
            software: render.adapter.get_info().device_type == wgpu::DeviceType::Cpu,
            plain_target: split && render.msaa_samples == 1,
            support: OnceLock::new(),
        });
    }

    /// Release everything the effect holds. The reason it gave up, if it did, is kept.
    fn stop(&mut self) {
        let Some(effect) = self.running.take() else { return };
        if let Ok(mut live) = effect.live.lock() {
            live.release();
            self.totals = live.counts;
            self.refused = live.refused.or(self.refused);
        }
        if let Some(renderer) = self.setup.as_ref().and_then(|setup| setup.renderer.upgrade()) {
            renderer.write().frame_compositor = None;
        }
    }

    /// [`State::stop`], and give the effect another chance.
    fn start_over(&mut self) {
        self.stop();
        self.refused = None;
    }

    pub fn radius(&self) -> f32 {
        self.radius
    }

    pub fn set_radius(&mut self, radius: f32) -> Result<(), &'static str> {
        let radius = validate_radius(radius)?;
        if self.radius != radius {
            self.start_over();
            self.radius = radius;
        }
        Ok(())
    }

    /// Whether the app allows the effect.
    pub fn set_available(&mut self, allowed: bool) {
        self.allowed = allowed;
        if !allowed {
            self.stop();
        }
    }

    /// The most halvings a radius may take ([`super::Guard`]).
    pub fn set_tier_cap(&mut self, quality: usize) {
        let quality = quality.clamp(2, FULL_QUALITY);
        if self.quality != quality {
            self.stop();
            self.quality = quality;
        }
    }

    /// The opacity of every panel, for captures. Not a preference.
    pub fn set_surface_alpha(&mut self, alpha: Option<u8>) {
        self.panel_alpha = alpha;
    }

    pub fn software_adapter(&self) -> bool {
        self.setup.as_ref().is_some_and(|setup| setup.software)
    }

    pub fn capability(&self) -> Capability {
        match self.can_run() {
            Available if self.look(|live| live.view_missing) == Some(true) => Unavailable("no viewport source in the last painted frame"),
            answer => answer,
        }
    }

    pub fn capability_for(&self, viewport: ViewportId) -> Capability {
        if viewport == ViewportId::ROOT { self.capability() } else { Unavailable("native pop-out source integration unavailable") }
    }

    /// Whether a frame could be blurred now, as far as can be told before it is drawn.
    fn can_run(&self) -> Capability {
        let Some(setup) = &self.setup else { return Unavailable("no GPU host") };
        if setup.lost.is_lost() {
            return Unavailable("device lost");
        }
        let refused = || match &self.running {
            Some(_) => self.look(|live| live.refused).unwrap_or(Some("blur state unavailable")),
            None => None,
        };
        match setup.support() {
            Available if !self.has_view => Unavailable("workspace has no viewport source recipe"),
            Available => self.refused.or_else(refused).map_or(Available, Unavailable),
            unsupported => unsupported,
        }
    }

    /// Something of the running effect; `None` when there is none, or it can't be read.
    fn look<T>(&self, read: impl FnOnce(&Live) -> T) -> Option<T> {
        self.running.as_ref()?.live.lock().ok().map(|live| read(&live))
    }

    pub fn counters(&self) -> Counters {
        self.look(|live| live.counts).unwrap_or(self.totals)
    }

    /// The last frame that reached the GPU with a blurred panel in it.
    pub fn painted_frame(&self) -> Option<PaintedFrame> {
        self.look(|live| live.painted).flatten()
    }

    /// Start a frame of the app's interface; the blur is on until the result is dropped.
    /// `has_view`: the workspace on screen has a 3D view to blur.
    pub fn begin(&mut self, ctx: &egui::Context, has_view: bool) -> Scope {
        let scope = Scope { effect: CURRENT.take(), alpha: PANEL_ALPHA.replace(self.panel_alpha) };
        if ctx.viewport_id() == ViewportId::ROOT {
            self.has_view = has_view;
            CURRENT.set(self.frame_effect(ctx));
        }
        scope
    }

    /// The effect for a new frame, made if needed; `None` (and nothing held) when it can't run.
    fn frame_effect(&mut self, ctx: &egui::Context) -> Option<Arc<Effect>> {
        let window = window_pixels(ctx);
        if self.radius > 0.0 {
            self.notice_changes(window);
        }
        if self.radius <= 0.0 || !self.allowed || window.is_none() || self.can_run() != Available {
            self.stop();
            return None;
        }
        let setup = self.setup.as_ref()?;
        let effect = self.running.get_or_insert_with(|| {
            Arc::new(Effect {
                setup: setup.clone(),
                radius: self.radius,
                quality: self.quality,
                main_window: AtomicBool::new(true),
                live: Mutex::new(Live { counts: self.totals, ..Live::default() }),
            })
        });
        if let Ok(mut live) = effect.live.lock() {
            live.start(ctx);
        }
        if let Some(renderer) = setup.renderer.upgrade() {
            renderer.write().frame_compositor = Some(effect.clone());
        }
        Some(effect.clone())
    }

    /// A refusal may have been about the window's size or the colours behind the view: when they
    /// change, try again. Another size needs other pictures anyway.
    fn notice_changes(&mut self, window: Option<[u32; 2]>) {
        let tokens = torno_theme::Tokens::get();
        let ground = Some([tokens.viewport_top, tokens.viewport_bottom, tokens.app_bar]);
        if std::mem::replace(&mut self.ground, ground) != ground && self.refused.or_else(|| self.look(|live| live.refused).flatten()).is_some() {
            self.start_over();
        }
        if window.is_some() && self.window != window {
            self.window = window;
            self.start_over();
        }
    }
}

/// The window in pixels; `None` while it has no area.
fn window_pixels(ctx: &egui::Context) -> Option<[u32; 2]> {
    let size = ctx.content_rect().size() * ctx.pixels_per_point();
    (size.is_finite() && size.min_elem() > 0.0).then(|| [size.x.round() as u32, size.y.round() as u32])
}

/// The blur of the frame being laid out. Dropping it, on any way out of the frame, puts back what
/// was there before.
pub struct Scope {
    effect: Option<Arc<Effect>>,
    alpha: Option<u8>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.set(self.effect.take());
        PANEL_ALPHA.set(self.alpha);
    }
}

/// Whether the frame being laid out blurs behind its panels.
pub fn enabled() -> bool {
    CURRENT.with_borrow(Option::is_some)
}

/// A panel's fill, at the opacity a capture asked for. A panel with no fill stays without one.
pub fn panel_fill(fill: Color32) -> Color32 {
    match PANEL_ALPHA.get() {
        Some(alpha) if fill.a() > 0 => {
            let [r, g, b, _] = fill.to_srgba_unmultiplied();
            Color32::from_rgba_unmultiplied(r, g, b, alpha)
        }
        _ => fill,
    }
}

/// The blur at one radius and quality, shared by the frame's callbacks and the renderer.
struct Effect {
    setup: Setup,
    radius: f32,
    quality: usize,
    /// The renderer is on the app's main window, the only one that is blurred.
    main_window: AtomicBool,
    live: Mutex<Live>,
}

/// What changes from frame to frame.
#[derive(Default)]
struct Live {
    counts: Counters,
    /// Why the effect gave up; it stays given up until the state starts another.
    refused: Option<&'static str>,
    held: Option<gpu::Held>,
    /// The frame, counted by the effect, so work left from the one before is never used.
    turn: u64,
    frame: u64,
    continuous: bool,
    /// The target's size and scale, as the renderer has it.
    target: Option<([u32; 2], f32)>,
    backings: Vec<backing::Backing>,
    /// The 3D views laid out in the frame; one can be blurred.
    views: usize,
    view_drawn: bool,
    /// The last frame reached the renderer with no view drawn.
    view_missing: bool,
    /// Where the view, its clip and its ground were last drawn.
    #[cfg(any(test, feature = "test-support"))]
    place: Option<[Rect; 3]>,
    composed: bool,
    drawn_before: u64,
    painted: Option<PaintedFrame>,
    submitted: Option<Instant>,
}

impl Live {
    fn start(&mut self, ctx: &egui::Context) {
        self.turn = self.turn.wrapping_add(1);
        self.backings.clear();
        self.views = 0;
        self.view_drawn = false;
        self.composed = false;
        self.drawn_before = self.counts.markers_drawn;
        // The interface may lay one frame out more than once; the first pass knows the most.
        let frame = ctx.cumulative_frame_nr();
        if self.frame != frame {
            self.frame = frame;
            self.continuous = ctx.requested_repaint_last_pass();
        }
    }

    fn release(&mut self) {
        self.held = None;
        self.counts.clear_live();
    }

    fn refuse(&mut self, why: &'static str) {
        self.refused = Some(why);
        self.release();
    }
}

impl Effect {
    /// Whether to act on what the renderer is drawing now.
    fn on_main_window(&self) -> bool {
        self.main_window.load(Ordering::Relaxed)
    }
}
