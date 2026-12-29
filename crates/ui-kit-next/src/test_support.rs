// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fixtures for tests of hosts and of the kit: a context, events, shapes and a CPU rasteriser.

use std::collections::HashMap;
use std::sync::{Arc, Once};

use egui::epaint::{ClippedShape, Primitive, TextShape, Vertex};
use egui::{
    Color32, ColorImage, Context, CornerRadius, CursorIcon, Event, Frame, FullOutput, Key, Modifiers, PaintCallback, Painter, Pos2, RawInput, Rect,
    Shape, TextureId, TexturesDelta, Ui, pos2, vec2,
};
use torno_theme::Tokens;

/// The most pixels [`raster`] makes.
const MAX_PIXELS: usize = 1 << 24;

static CATALOGS: [torno_ui_text::Catalog; 2] = [
    torno_ui_text::Catalog::new(
        "en",
        "English",
        r#"{"prefs.sketch.state_icons":"State icons","prefs.sketch_state_icons":"Sketch state icons","ui.cancel":"Cancel","ui.don_t_save":"Don't save","ui.expand":"Expand","ui.save":"Save","ui.view_compass_tip":"Click a face to look from it","ui.view_compass_tip_snap":"Click a face to look from it; drag to turn"}"#,
    ),
    torno_ui_text::Catalog::new(
        "de",
        "Deutsch",
        r#"{"prefs.sketch.state_icons":"Statussymbole","prefs.sketch_state_icons":"Statussymbole der Skizze","ui.cancel":"Abbrechen","ui.don_t_save":"Nicht speichern","ui.expand":"Ausklappen","ui.save":"Speichern","ui.view_compass_tip":"Fläche anklicken, um von ihr zu schauen","ui.view_compass_tip_snap":"Fläche anklicken, um von ihr zu schauen; ziehen zum Drehen"}"#,
    ),
];
static LANGUAGES: [&torno_ui_text::Catalog; 2] = [&CATALOGS[0], &CATALOGS[1]];

pub fn install_catalog() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| torno_ui_text::install(&LANGUAGES));
}

/// A context with the catalogs, egui's faces and the weight families, after its first frames.
pub fn context() -> Context {
    install_catalog();
    let ctx = Context::default();
    let _ = raw_frame(&ctx, screen(Vec::new()), |_| {});
    crate::type_face::install_weight_families(&ctx);
    let _ = raw_frame(&ctx, screen(Vec::new()), |_| {});
    ctx
}

fn screen(events: Vec<Event>) -> RawInput {
    RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), focused: true, events, ..RawInput::default() }
}

pub fn raw_frame(ctx: &Context, input: RawInput, draw: impl FnMut(&mut Ui)) -> FullOutput {
    let mut out = ctx.run_ui(input, draw);
    out.textures_delta.clear();
    out
}

/// Runs a headless frame inside [`crate::form::scope`], clearing registry handles first.
pub fn frame(ctx: &Context, events: Vec<Event>, mut draw: impl FnMut(&mut Ui)) {
    torno_ui_registry::clear_handles();
    let _ = raw_frame(ctx, screen(events), |ui| {
        ui.set_width(320.0);
        crate::form::scope(ui, |ui| draw(ui));
    });
}

/// Runs a frame with the pointer at `pos` and returns the requested cursor icon.
pub fn frame_cursor(ctx: &Context, pos: Pos2, draw: impl FnMut(&mut Ui)) -> CursorIcon {
    torno_ui_registry::clear_handles();
    let out = raw_frame(ctx, screen(vec![Event::PointerMoved(pos)]), draw);
    out.platform_output.cursor_icon
}

/// Marker payload recorded by [`host_marker`] inside an egui [`PaintCallback`] shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostMarker {
    pub rect: Rect,
    pub radius: CornerRadius,
}

/// Test background hook that records the outer frame rectangle and corner radius in a callback shape.
pub fn host_marker(_painter: &Painter, frame: Frame, content: Rect, _shape: Shape) -> Shape {
    let rect = content + frame.inner_margin;
    Shape::Callback(PaintCallback { rect, callback: Arc::new(HostMarker { rect, radius: frame.corner_radius }) })
}

/// Extracts every painted checkbox square and its accompanying tick/bar shapes from a frame's output.
pub fn checkbox_shapes(output: &FullOutput) -> Vec<(Rect, Vec<ClippedShape>)> {
    let side = Tokens::get().space_14;
    let mut flat: Vec<ClippedShape> = Vec::new();
    for clipped in &output.shapes {
        each_shape(&clipped.shape, &mut |shape| {
            flat.push(ClippedShape {
                clip_rect: clipped.clip_rect,
                shape: shape.clone(),
                transform_after_tessellation: clipped.transform_after_tessellation,
            });
        });
    }

    let mut groups: Vec<(Rect, Vec<ClippedShape>)> = Vec::new();
    let mut i = 0usize;
    while i < flat.len() {
        if let Some(entry) = flat.get(i)
            && let Shape::Rect(rect_shape) = &entry.shape
            && (rect_shape.rect.width() - side).abs() <= 0.5
            && (rect_shape.rect.height() - side).abs() <= 0.5
            && rect_shape.fill.a() > 0
        {
            let square = rect_shape.rect;
            let mut shapes = vec![entry.clone()];
            let mut j = i + 1;
            while let Some(next) = flat.get(j) {
                let is_mark = matches!(&next.shape, Shape::Path(_) | Shape::LineSegment { .. })
                    && square.expand(1.5).contains_rect(next.shape.visual_bounding_rect());
                if is_mark {
                    shapes.push(next.clone());
                    j += 1;
                } else {
                    break;
                }
            }
            groups.push((square, shapes));
            i = j;
        } else {
            i += 1;
        }
    }
    groups
}

/// The pointer moved to `pos` with the primary button pressed or released.
pub fn pointer(pos: Pos2, pressed: bool) -> Vec<Event> {
    let button = egui::PointerButton::Primary;
    vec![Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]
}

/// The press of a key.
pub fn key(key: Key) -> Vec<Event> {
    vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]
}

/// Calls `each` for `shape` and every shape inside it.
pub fn each_shape<'a>(shape: &'a Shape, each: &mut dyn FnMut(&'a Shape)) {
    match shape {
        Shape::Vec(list) => list.iter().for_each(|s| each_shape(s, each)),
        other => each(other),
    }
}

/// The lines of text of a frame.
pub fn text_shapes(output: &FullOutput) -> impl Iterator<Item = &TextShape> {
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        each_shape(&clipped.shape, &mut |shape| {
            if let Shape::Text(text) = shape {
                texts.push(text);
            }
        });
    }
    texts.into_iter()
}

/// Keeps a copy of the textures egui asked for.
pub fn textures_update(textures: &mut HashMap<TextureId, ColorImage>, delta: &TexturesDelta) {
    for (id, patches) in &delta.set {
        for patch in patches {
            let egui::ImageData::Color(image) = &patch.image;
            match patch.pos {
                None => {
                    textures.insert(*id, image.as_ref().clone());
                }
                Some([left, top]) => {
                    let Some(target) = textures.get_mut(id) else { continue };
                    let [width, _] = target.size;
                    for (row, line) in image.pixels.chunks(image.size[0].max(1)).enumerate() {
                        let start = (top + row) * width + left;
                        if let Some(slot) = target.pixels.get_mut(start..start + line.len()) {
                            slot.copy_from_slice(line);
                        }
                    }
                }
            }
        }
    }
    for id in &delta.free {
        textures.remove(id);
    }
}

/// Draws the part of `shapes` inside `bounds` into pixels.
pub fn raster(
    ctx: &Context,
    shapes: Vec<ClippedShape>,
    pixels_per_point: f32,
    bounds: Rect,
    textures: &HashMap<TextureId, ColorImage>,
) -> image::RgbaImage {
    let side = |points: f32| crate::dimension(points * pixels_per_point).ceil().min(16_384.0) as usize;
    let (width, height) = (side(bounds.width()), side(bounds.height()));
    let (width, height) = if width.saturating_mul(height) <= MAX_PIXELS { (width, height) } else { (0, 0) };
    let mut pixels = vec![[0.0_f32; 4]; width * height];
    for clipped in ctx.tessellate(shapes, pixels_per_point) {
        let Primitive::Mesh(mesh) = clipped.primitive else { continue };
        let texture = textures.get(&mesh.texture_id);
        let clip = clipped.clip_rect.intersect(bounds);
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let corners: Vec<&Vertex> = triangle.iter().filter_map(|i| mesh.vertices.get(*i as usize)).collect();
            let [a, b, c] = corners[..] else { continue };
            let area = edge(a.pos, b.pos, c.pos);
            if area == 0.0 || !area.is_finite() {
                continue;
            }
            let cover = Rect::from_points(&[a.pos, b.pos, c.pos]).intersect(clip);
            if !cover.is_positive() {
                continue;
            }
            let span = |low: f32, high: f32, limit: usize| {
                let pixel = |v: f32| (crate::dimension(v * pixels_per_point) as usize).min(limit);
                pixel(low)..pixel(high + 1.0 / pixels_per_point)
            };
            for y in span(cover.top() - bounds.top(), cover.bottom() - bounds.top(), height) {
                for x in span(cover.left() - bounds.left(), cover.right() - bounds.left(), width) {
                    let at = bounds.min + vec2(x as f32 + 0.5, y as f32 + 0.5) / pixels_per_point;
                    let weights = [edge(b.pos, c.pos, at) / area, edge(c.pos, a.pos, at) / area, edge(a.pos, b.pos, at) / area];
                    if weights.iter().any(|w| *w < -1.0e-4) || !clip.contains(at) {
                        continue;
                    }
                    let mix = |f: &dyn Fn(&Vertex) -> f32| weights[0] * f(a) + weights[1] * f(b) + weights[2] * f(c);
                    let texel = texture.map_or(Color32::WHITE, |t| sample(t, pos2(mix(&|v| v.uv.x), mix(&|v| v.uv.y))));
                    // Premultiplied, over what is there.
                    let source: [f32; 4] = std::array::from_fn(|i| mix(&|v| f32::from(v.color[i]) / 255.0) * f32::from(texel[i]) / 255.0);
                    if let Some(pixel) = pixels.get_mut(y * width + x) {
                        for (out, new) in pixel.iter_mut().zip(source) {
                            *out = new + *out * (1.0 - source[3]);
                        }
                    }
                }
            }
        }
    }
    image::RgbaImage::from_fn(width as u32, height as u32, |x, y| {
        let [r, g, b, a] = pixels.get(y as usize * width + x as usize).copied().unwrap_or_default();
        let straight = |v: f32| if a > 0.0 { (v / a * 255.0).clamp(0.0, 255.0).round() as u8 } else { 0 };
        image::Rgba([straight(r), straight(g), straight(b), (a.clamp(0.0, 1.0) * 255.0).round() as u8])
    })
}

/// Twice the signed area of a triangle.
fn edge(a: Pos2, b: Pos2, c: Pos2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn sample(texture: &ColorImage, uv: Pos2) -> Color32 {
    let [width, height] = texture.size;
    let index = |v: f32, size: usize| (crate::dimension(v * size as f32) as usize).min(size.saturating_sub(1));
    texture.pixels.get(index(uv.y, height) * width + index(uv.x, width)).copied().unwrap_or(Color32::TRANSPARENT)
}
