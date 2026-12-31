// SPDX-License-Identifier: MIT OR Apache-2.0
//! Puts icons on the screen: Nodalia Design's line icons for the names it has, else the host's
//! drawings, rasterised and cached as textures.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use egui::{Color32, ColorImage, Context, Id, Painter, Rect, TextureHandle, TextureOptions, pos2, vec2};
use torno_theme::Tokens;

use super::render::{self, Look, Palette};
use super::set::{IconSet, installed};

/// The most pictures kept before the cache starts over.
const MAX_TEXTURES: usize = 4096;

/// Names that are interface symbols, not artwork: Nodalia Design draws them.
fn design_name(name: &str) -> Option<&str> {
    Some(match name {
        "chevron" | "disclosure_open" => "chevron-down",
        "chevron_right" | "disclosure_closed" => "chevron-right",
        "settings_keyboard" | "prefs_shortcuts" => "keyboard",
        "settings_monitor" | "prefs_graphics" | "display" => "monitor",
        "settings_profile" => "user",
        "settings_palette" | "prefs_appearance" => "palette",
        "prefs_general" | "nav_settings" => "settings",
        "import_tray" => "import",
        "export_tray" => "export-image",
        "assistant" | "agent_link" | "prefs_assistant" => "sparkle",
        "eye" => "view",
        "suppress" => "eye-off",
        "bug_report" => "flag",
        "dots" => "more-horizontal",
        "home" | "save" | "undo" | "redo" | "help" | "settings" | "close" | "plus" | "folder" | "zoom" | "pan" | "orbit" | "fit" | "grid"
        | "moon" | "stop" | "send" | "shield" | "search" => name,
        _ => name.strip_prefix("ndl:")?,
    })
}

#[derive(Clone, Copy, Default)]
struct Mirror {
    across: bool,
    down: bool,
}

/// Paints `name` as a Nodalia Design icon in `ink`, if it is one.
fn paint_design(p: &Painter, r: Rect, name: &str, ink: Color32, mirror: Mirror) -> bool {
    let Some(mapped) = design_name(name) else { return false };
    let mapped = match mapped {
        "chevron-down" if mirror.down => "chevron-up",
        "chevron-right" if mirror.across => "chevron-left",
        other => other,
    };
    let Some(icon) = nodalia_theme::icons::get(mapped) else { return false };
    let side = r.width().min(r.height());
    let square = Rect::from_center_size(r.center(), vec2(side, side));
    nodalia_theme::icons::paint(p, square, icon, nodalia_theme::icons::Style::regular(ink))
}

/// A workspace's own drawing: Nodalia Design's unboxed module pieces, one of them in the accent.
fn module_name(name: &str) -> Option<&str> {
    Some(match name {
        "ws_design" => "module-model",
        "ws_render" => "module-render",
        "ws_animate" => "module-animate",
        "ws_drawing" => "module-drawing",
        _ => name.strip_prefix("ndl:").filter(|n| n.starts_with("module-"))?,
    })
}

/// Whether `name` is drawn by Nodalia Design, not by Torno's own set.
pub fn is_design(name: &str) -> bool {
    module_name(name).is_some_and(|n| nodalia_theme::icons::suite::get(n).is_some())
        || design_name(name).is_some_and(|n| nodalia_theme::icons::get(n).is_some())
}

/// Paints `name` as a workspace drawing, if it is one: in colour, or in `one_ink` alone.
fn paint_module(p: &Painter, r: Rect, name: &str, dark: bool, one_ink: Option<Color32>, opacity: f32) -> bool {
    use nodalia_theme::icons::suite;
    let Some(drawing) = module_name(name).and_then(suite::get) else { return false };
    let side = r.width().min(r.height());
    let square = Rect::from_center_size(r.center(), vec2(side, side));
    let mut faded = p.clone();
    faded.multiply_opacity(opacity);
    let (ink, accent) = one_ink.map_or_else(|| (design_ink(dark), torno_theme::ndl::module_gold(dark)), |ink| (ink, ink));
    suite::paint_color_drawing(&faded, square, drawing, ink, accent);
    true
}

fn design_ink(dark: bool) -> Color32 {
    let palette = if dark { &nodalia_theme::DARK } else { &nodalia_theme::LIGHT };
    torno_theme::ndl::c(palette.text_primary)
}

/// How a drawing is coloured.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Finish {
    Plain,
    /// Passive faces take the accent's colours.
    Tinted,
    /// Every role white, to be tinted when painted.
    Silhouette,
    /// The `line` role in this colour.
    Line([u8; 3]),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    /// The set, told apart by address.
    set: usize,
    master: &'static str,
    look: Look,
    px: u32,
    finish: Finish,
}

#[derive(Default)]
struct Textures {
    palette: Option<(bool, Palette)>,
    map: HashMap<Key, TextureHandle>,
}

fn cache_id() -> Id {
    Id::unique("torno-kit/icon-textures")
}

fn cache(ctx: &Context) -> Arc<Mutex<Textures>> {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Textures>>>(cache_id()).clone())
}

/// Forgets the textures: after sleep the GPU's copies may be gone.
pub fn clear_texture_cache(ctx: &Context) {
    cache(ctx).lock().unwrap_or_else(PoisonError::into_inner).map.clear();
}

fn texture(ctx: &Context, set: &'static IconSet, key: Key) -> Option<TextureHandle> {
    let cache = cache(ctx);
    let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
    let palette = render::theme_palette_state();
    if cache.palette != palette || cache.map.len() >= MAX_TEXTURES {
        cache.palette = palette;
        cache.map.clear();
    }
    if let Some(texture) = cache.map.get(&key) {
        return Some(texture.clone());
    }
    let doc = set.doc_for(key.master, key.px)?;
    let line = set.role_index("line");
    let picture = match key.finish {
        Finish::Plain => render::render(doc, key.look, key.px),
        Finish::Tinted => render::render_tinted(doc, key.look, key.px),
        Finish::Silhouette => render::render_with(doc, key.px, &|_| [255, 255, 255]),
        Finish::Line(ink) => render::render_with(doc, key.px, &|role| if Some(role) == line { ink } else { set.role_rgb(key.look, role) }),
    }?;
    let size = [picture.width() as usize, picture.height() as usize];
    let image = ColorImage::from_rgba_premultiplied(size, picture.data());
    let texture = ctx.load_texture(format!("icon:{}", key.master), image, TextureOptions::LINEAR);
    cache.map.insert(key, texture.clone());
    Some(texture)
}

/// What to draw and how.
struct Draw {
    master: &'static str,
    look: Look,
    finish: Finish,
    tint: Color32,
    mirror: Mirror,
}

fn paint_picture(p: &Painter, r: Rect, set: &'static IconSet, draw: Draw) {
    let side = r.width().min(r.height());
    if !(side.is_finite() && side > 0.0 && r.center().x.is_finite() && r.center().y.is_finite()) {
        return;
    }
    let ppp = p.ctx().pixels_per_point();
    let ppp = if ppp.is_finite() && ppp > 0.0 { ppp } else { 1.0 };
    let px = (side * ppp).round().clamp(8.0, 512.0) as u32;
    let key = Key { set: std::ptr::from_ref(set).addr(), master: draw.master, look: draw.look, px, finish: draw.finish };
    let Some(texture) = texture(p.ctx(), set, key) else { return };
    let size = px as f32 / ppp;
    let snap = |v: f32| (v * ppp).round() / ppp;
    let min = pos2(snap(r.center().x - size / 2.0), snap(r.center().y - size / 2.0));
    let mut uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if draw.mirror.across {
        std::mem::swap(&mut uv.min.x, &mut uv.max.x);
    }
    if draw.mirror.down {
        std::mem::swap(&mut uv.min.y, &mut uv.max.y);
    }
    p.image(texture.id(), Rect::from_min_size(min, vec2(size, size)), uv, draw.tint);
}

fn dark_mode(p: &Painter) -> bool {
    p.ctx().global_style().visuals.dark_mode
}

fn fade(opacity: f32) -> f32 {
    if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 0.0 }
}

pub fn paint_icon(p: &Painter, r: Rect, name: &str, opacity: f32) {
    paint_on(p, r, name, None, opacity);
}

/// [`paint_icon`] with the dark or light look forced.
pub fn paint_on(p: &Painter, r: Rect, name: &str, dark: Option<bool>, opacity: f32) {
    let dark = dark.unwrap_or_else(|| dark_mode(p));
    let opacity = fade(opacity);
    if paint_module(p, r, name, dark, None, opacity) || paint_design(p, r, name, design_ink(dark).gamma_multiply(opacity), Mirror::default()) {
        return;
    }
    let set = installed();
    let found = set.resolve(name);
    let look = Look::themed(dark, found.accent, torno_theme::vision());
    let tint = Tokens::get().file_image_tint.gamma_multiply(opacity);
    paint_picture(p, r, set, Draw { master: found.master, look, finish: Finish::Plain, tint, mirror: Mirror::default() });
}

/// The dark look, with its lines in the application bar's ink.
pub fn paint_app_bar(p: &Painter, r: Rect, name: &str, opacity: f32) {
    let ink = Tokens::get().app_bar_text;
    let opacity = fade(opacity);
    if paint_design(p, r, name, ink.gamma_multiply(opacity), Mirror::default()) {
        return;
    }
    let set = installed();
    let found = set.resolve(name);
    let look = Look::themed(true, found.accent, torno_theme::vision());
    let tint = Tokens::get().file_image_tint.gamma_multiply(opacity);
    let finish = Finish::Line([ink.r(), ink.g(), ink.b()]);
    paint_picture(p, r, set, Draw { master: found.master, look, finish, tint, mirror: Mirror::default() });
}

fn paint_silhouette(p: &Painter, r: Rect, name: &str, ink: Color32, mirror: Mirror) {
    if paint_module(p, r, name, dark_mode(p), Some(ink), 1.0) || paint_design(p, r, name, ink, mirror) {
        return;
    }
    let set = installed();
    let found = set.resolve(if name == "sketch" { "select_sketch" } else { name });
    let look = Look::themed(false, None, torno_theme::ColorVision::Off);
    paint_picture(p, r, set, Draw { master: found.master, look, finish: Finish::Silhouette, tint: ink, mirror });
}

/// The whole icon in one ink.
pub fn paint_ink(p: &Painter, r: Rect, name: &str, ink: Color32) {
    paint_silhouette(p, r, name, ink, Mirror::default());
}

pub fn paint_ink_flipped(p: &Painter, r: Rect, name: &str, ink: Color32) {
    paint_silhouette(p, r, name, ink, Mirror { across: false, down: true });
}

pub fn paint_ink_mirrored(p: &Painter, r: Rect, name: &str, ink: Color32) {
    paint_silhouette(p, r, name, ink, Mirror { across: true, down: false });
}

/// With a chosen accent: `None` is the base palette, an unknown name the icon's own.
pub fn paint_accented(p: &Painter, r: Rect, name: &str, accent: Option<&str>, opacity: f32) {
    let dark = dark_mode(p);
    let opacity = fade(opacity);
    if paint_module(p, r, name, dark, None, opacity) || paint_design(p, r, name, design_ink(dark).gamma_multiply(opacity), Mirror::default()) {
        return;
    }
    let set = installed();
    let found = set.resolve(name);
    let accent = accent.and_then(|a| set.accent_index(a).or(found.accent));
    let look = Look::themed(dark, accent, torno_theme::vision());
    let tint = Tokens::get().file_image_tint.gamma_multiply(opacity);
    paint_picture(p, r, set, Draw { master: found.master, look, finish: Finish::Plain, tint, mirror: Mirror::default() });
}

/// In the danger colours, passive faces too.
pub fn paint_danger(p: &Painter, r: Rect, name: &str, opacity: f32) {
    let dark = dark_mode(p);
    let opacity = fade(opacity);
    if paint_design(p, r, name, Tokens::get().error.gamma_multiply(opacity), Mirror::default()) {
        return;
    }
    let set = installed();
    let found = set.resolve(name);
    let look = Look::themed(dark, set.accent_index(set.data().danger_accent), torno_theme::vision());
    let tint = Tokens::get().file_image_tint.gamma_multiply(opacity);
    paint_picture(p, r, set, Draw { master: found.master, look, finish: Finish::Tinted, tint, mirror: Mirror::default() });
}
