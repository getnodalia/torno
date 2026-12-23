//! Samples of materials: a ball that shows how a color takes the light, and what lists them.
mod card;
mod tile;

#[cfg(any(test, feature = "test-support"))]
pub use card::sphere_preview;
pub use card::sphere_preview_with_source;
pub use tile::{SphereTile, sphere_grid, sphere_grid_drag};

use egui::epaint::Vertex;
use egui::{Color32, Id, LayerId, Mesh, Order, Pos2, Rect, Response, Sense, Shape, Ui, UiBuilder, Vec2, vec2};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

/// The most points a ball is wide.
const WIDEST: u16 = 96;
/// How many drawn balls are kept to use again.
const KEPT: usize = 64;

/// How a surface gives back the light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishKind {
    Matte,
    Satin,
    Gloss,
    Metal,
    Glass,
}

/// A material to show. The color is of the design, not of the interface.
#[derive(Clone, Copy, Debug)]
pub struct Sphere {
    pub color: Color32,
    pub kind: FinishKind,
    /// From 0 to 1; without it, what is usual for the finish.
    pub opacity: Option<f32>,
}

/// All that changes the drawing of a ball.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    color: Color32,
    kind: FinishKind,
    opacity: u8,
    width: u16,
}

impl Sphere {
    fn look(self, width: f32) -> Look {
        let usual = if self.kind == FinishKind::Glass { 0.35 } else { 1.0 };
        let opacity = self.opacity.filter(|opacity| opacity.is_finite()).unwrap_or(usual);
        let width = if width.is_finite() { width.round().clamp(1.0, f32::from(WIDEST)) } else { 1.0 };
        Look { color: self.color, kind: self.kind, opacity: (opacity.clamp(0.0, 1.0) * 255.0).round() as u8, width: width as u16 }
    }
}

/// How bright a studio is in the direction `up` (from -1, the floor, to 1, the ceiling): the light
/// comes from above, the walls get dark towards the horizon and the floor gives some of it back.
fn studio(up: f32) -> f32 {
    let step = |from: f32, to: f32| {
        let part = ((up - from) / (to - from)).clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
    };
    0.42 - 0.3 * step(-0.35, 0.0) + 0.5 * step(0.0, 0.3) + 0.38 * step(0.55, 0.8)
}

impl Look {
    /// The color of the ball where its surface looks towards (`x`, `y`, `z`): right, down and at
    /// the viewer.
    fn shade(self, x: f32, y: f32, z: f32) -> Color32 {
        // The lamp is over the left shoulder. What faces halfway to it shines.
        let lamp = (0.55 * z - 0.46 * x - 0.7 * y).max(0.0);
        let shine = (0.88 * z - 0.26 * x - 0.4 * y).max(0.0);
        let edge = (1.0 - z).powi(3);
        let (light, white) = match self.kind {
            FinishKind::Matte => (0.34 + 0.66 * lamp, 0.0),
            FinishKind::Satin => (0.28 + 0.72 * lamp, 0.28 * shine.powi(14)),
            FinishKind::Gloss => (0.22 + 0.78 * lamp, 0.9 * shine.powi(70) + 0.12 * edge),
            FinishKind::Glass => (0.62 + 0.38 * lamp, 0.9 * shine.powi(70) + 0.45 * edge),
            // A mirror shows the room behind the viewer, in its own color.
            FinishKind::Metal => {
                let bright = studio(-2.0 * z * y);
                (bright.min(1.0), 0.55 * (bright - 0.75).max(0.0) + 0.6 * shine.powi(24))
            }
        };
        let lit = Color32::BLACK.lerp_to_gamma(self.color, light);
        lit.lerp_to_gamma(Color32::WHITE, white.min(1.0)).gamma_multiply(f32::from(self.opacity) / 255.0)
    }

    /// The ball in a square from the origin: rings around its center, and one more that fades out
    /// so that its edge is smooth.
    fn mesh(self) -> Mesh {
        const RINGS: u16 = 20;
        const SPOKES: u16 = 48;
        let radius = f32::from(self.width) / 2.0;
        let mut mesh = Mesh::default();
        let mut inner = Vec::new();
        for ring in 0..=RINGS + 1 {
            let solid = ring <= RINGS;
            // Closer to each other towards the edge, where the surface turns away the fastest.
            let r = (f32::from(ring.min(RINGS)) / f32::from(RINGS) * TAU / 4.0).sin();
            let reach = if solid { r * (radius - 0.5).max(0.25) } else { radius };
            let first = mesh.vertices.len() as u32;
            for spoke in 0..SPOKES {
                let (y, x) = (TAU * f32::from(spoke) / f32::from(SPOKES)).sin_cos();
                let color = if solid { self.shade(r * x, r * y, (1.0 - r * r).max(0.0).sqrt()) } else { Color32::TRANSPARENT };
                mesh.vertices.push(Vertex { pos: Pos2::new(radius + reach * x, radius + reach * y), uv: egui::epaint::WHITE_UV, color });
            }
            let outer: Vec<u32> = (first..first + u32::from(SPOKES)).collect();
            let next = |line: &[u32]| line.iter().copied().cycle().skip(1).take(line.len()).collect::<Vec<_>>();
            let (inner_next, outer_next) = (next(&inner), next(&outer));
            for (((a, b), c), d) in inner.iter().zip(&inner_next).zip(&outer).zip(&outer_next) {
                mesh.add_triangle(*a, *c, *b);
                mesh.add_triangle(*b, *c, *d);
            }
            inner = outer;
        }
        mesh
    }
}

/// The last balls that were drawn, the oldest first.
#[derive(Clone, Default)]
struct Drawn(VecDeque<(Look, Arc<Mesh>)>);

impl Drawn {
    fn mesh(&mut self, look: Look) -> Arc<Mesh> {
        if let Some((_, mesh)) = self.0.iter().find(|(drawn, _)| *drawn == look) {
            return mesh.clone();
        }
        let mesh = Arc::new(look.mesh());
        self.0.push_back((look, mesh.clone()));
        while self.0.len() > KEPT {
            self.0.pop_front();
        }
        mesh
    }
}

pub(super) fn paint_sphere(ui: &Ui, rect: Rect, sphere: Sphere) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    if sphere.kind == FinishKind::Glass {
        paint_backing(ui, rect);
    }
    let look = sphere.look(rect.width());
    let mesh = ui.data_mut(|data| data.get_temp_mut_or_default::<Drawn>(Id::unique("torno_material_balls")).mesh(look));
    let mut mesh = Arc::unwrap_or_clone(mesh);
    let scale = rect.width() / f32::from(look.width);
    for vertex in &mut mesh.vertices {
        vertex.pos = rect.min + vertex.pos.to_vec2() * scale;
    }
    ui.painter().add(Shape::mesh(mesh));
}

/// Checks behind what lets the light through, or it would look like a paler color.
fn paint_backing(ui: &Ui, rect: Rect) {
    const CHECKS: u8 = 4;
    let t = Tokens::get();
    let side = rect.size() / f32::from(CHECKS);
    for (row, column) in (0..CHECKS).flat_map(|row| (0..CHECKS).map(move |column| (row, column))) {
        let check = Rect::from_min_size(rect.min + vec2(f32::from(column), f32::from(row)) * side, side);
        ui.painter().rect_filled(check, 0.0, if (row + column) % 2 == 0 { t.control_fill } else { t.control_border });
    }
}

/// A ball of `size` points, up to 96. What a click on it does is up to the caller.
pub fn sphere_thumbnail(ui: &mut Ui, id: &str, sphere: Sphere, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(f32::from(sphere.look(size).width)), Sense::hover());
    paint_sphere(ui, rect, sphere);
    publish_rect(id, rect);
    publish_handle(id, rect.center());
    response
}

/// The material that the pointer carries, beside it and over everything.
pub fn sphere_cursor(ui: &mut Ui, sphere: Sphere) {
    let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) else { return };
    let t = Tokens::get();
    let rect = Rect::from_min_size(pointer + Vec2::splat(t.space_12), Vec2::splat(t.control_height));
    let layer = LayerId::new(Order::Tooltip, Id::unique("torno_carried_material"));
    let mut above = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(rect));
    above.set_clip_rect(ui.ctx().content_rect());
    paint_sphere(&above, rect, sphere);
}

#[cfg(test)]
#[path = "sphere_tests.rs"]
mod tests;
