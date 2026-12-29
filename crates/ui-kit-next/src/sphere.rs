// SPDX-License-Identifier: MIT OR Apache-2.0
//! Material preview spheres: procedural shaded mesh generation, CPU mesh cache, thumbnails,
//! drag cursor, preview cards, and 3-column material tile grids.

mod card;
mod tile;

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use egui::epaint::{Mesh, Shape, Vertex, WHITE_UV};
use egui::{Color32, Id, LayerId, Order, Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

#[cfg(any(test, feature = "test-support"))]
pub use card::sphere_preview;
pub use card::sphere_preview_with_source;
pub use tile::{SphereTile, sphere_grid, sphere_grid_drag};

/// Maximum quantized sphere diameter cached in points.
const WIDEST: u16 = 96;
/// Maximum number of shaded meshes kept in the per-context FIFO cache.
const KEPT: usize = 64;
/// Number of solid radial rings (plus one outer transparent anti-aliasing feather ring).
const RINGS: u16 = 20;
/// Angular subdivisions around each ring.
const SPOKES: u16 = 48;

/// Surface finish shading model for a material preview sphere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishKind {
    Matte,
    Satin,
    Gloss,
    Metal,
    Glass,
}

/// Appearance description for rendering a material preview sphere.
#[derive(Clone, Copy, Debug)]
pub struct Sphere {
    pub color: Color32,
    pub kind: FinishKind,
    pub opacity: Option<f32>,
}

/// Quantized lookup key for caching procedural sphere meshes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    color: Color32,
    kind: FinishKind,
    opacity: u8,
    width: u16,
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn studio_env(up: f32) -> f32 {
    0.42 - 0.30 * smoothstep(-0.35, 0.0, up) + 0.50 * smoothstep(0.0, 0.30, up) + 0.38 * smoothstep(0.55, 0.80, up)
}

impl Sphere {
    fn look(self, width: f32) -> Look {
        let default_opacity = if self.kind == FinishKind::Glass { 0.35 } else { 1.0 };
        let alpha = self.opacity.filter(|v| v.is_finite()).unwrap_or(default_opacity).clamp(0.0, 1.0);
        let quantized_width = if width.is_finite() { width.round().clamp(1.0, f32::from(WIDEST)) as u16 } else { 1 };
        Look { color: self.color, kind: self.kind, opacity: (alpha * 255.0).round() as u8, width: quantized_width }
    }
}

impl Look {
    fn shade(self, x: f32, y: f32, z: f32) -> Color32 {
        let lamp = (0.55 * z - 0.46 * x - 0.70 * y).max(0.0);
        let shine = (0.88 * z - 0.26 * x - 0.40 * y).max(0.0);
        let edge = (1.0 - z).powi(3);

        let (light, white) = match self.kind {
            FinishKind::Matte => (0.34 + 0.66 * lamp, 0.0),
            FinishKind::Satin => (0.28 + 0.72 * lamp, 0.28 * shine.powi(14)),
            FinishKind::Gloss => (0.22 + 0.78 * lamp, 0.90 * shine.powi(70) + 0.12 * edge),
            FinishKind::Glass => (0.62 + 0.38 * lamp, 0.90 * shine.powi(70) + 0.45 * edge),
            FinishKind::Metal => {
                let bright = studio_env(-2.0 * z * y);
                (bright.min(1.0), 0.55 * (bright - 0.75).max(0.0) + 0.60 * shine.powi(24))
            }
        };

        Color32::BLACK.lerp_to_gamma(self.color, light).lerp_to_gamma(Color32::WHITE, white.min(1.0)).gamma_multiply(f32::from(self.opacity) / 255.0)
    }

    fn mesh(self) -> Mesh {
        let total_rings = usize::from(RINGS) + 2;
        let spokes = usize::from(SPOKES);
        let mut mesh = Mesh::default();
        mesh.vertices.reserve(total_rings * spokes);
        mesh.indices.reserve((total_rings - 1) * spokes * 6);

        let radius = f32::from(self.width) / 2.0;
        let inner_radius = (radius - 0.5).max(0.25);

        for ring in 0..=RINGS + 1 {
            let solid = ring <= RINGS;
            let radial = (f32::from(ring.min(RINGS)) / f32::from(RINGS) * FRAC_PI_2).sin();
            let reach = if solid { radial * inner_radius } else { radius };
            let z = (1.0 - radial * radial).max(0.0).sqrt();

            for spoke in 0..SPOKES {
                let theta = TAU * f32::from(spoke) / f32::from(SPOKES);
                let (sin_t, cos_t) = theta.sin_cos();
                let pos = Pos2::new(radius + reach * cos_t, radius + reach * sin_t);
                let color = if solid { self.shade(radial * cos_t, radial * sin_t, z) } else { Color32::TRANSPARENT };
                mesh.vertices.push(Vertex { pos, uv: WHITE_UV, color });
            }

            if ring >= 1 {
                let prev_base = u32::from(ring - 1) * u32::from(SPOKES);
                let curr_base = u32::from(ring) * u32::from(SPOKES);
                for spoke in 0..u32::from(SPOKES) {
                    let next_spoke = (spoke + 1) % u32::from(SPOKES);
                    let a = prev_base + spoke;
                    let b = prev_base + next_spoke;
                    let c = curr_base + spoke;
                    let d = curr_base + next_spoke;
                    mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
                }
            }
        }
        mesh
    }
}

#[derive(Clone, Default)]
struct Drawn(VecDeque<(Look, Arc<Mesh>)>);

impl Drawn {
    fn mesh(&mut self, look: Look) -> Arc<Mesh> {
        if let Some((_, existing)) = self.0.iter().find(|(entry, _)| *entry == look) {
            return Arc::clone(existing);
        }
        let built = Arc::new(look.mesh());
        self.0.push_back((look, Arc::clone(&built)));
        while self.0.len() > KEPT {
            self.0.pop_front();
        }
        built
    }
}

fn cached_mesh(ui: &Ui, look: Look) -> Arc<Mesh> {
    ui.data_mut(|data| {
        let cache = data.get_temp_mut_or_default::<Drawn>(Id::unique("torno_material_balls"));
        cache.mesh(look)
    })
}

/// Paints a shaded material sphere inside `rect`, adding a checkerboard backdrop for glass.
pub fn paint_sphere(ui: &Ui, rect: Rect, sphere: Sphere) {
    if !rect.is_finite() || !rect.is_positive() || !ui.is_rect_visible(rect) {
        return;
    }
    let t = Tokens::get();
    let painter = ui.painter();

    if sphere.kind == FinishKind::Glass {
        let cell = rect.size() / 4.0;
        for row in 0..4_u8 {
            for col in 0..4_u8 {
                let cell_rect = Rect::from_min_size(rect.min + vec2(f32::from(col) * cell.x, f32::from(row) * cell.y), cell);
                let fill = if (row + col) % 2 == 0 { t.control_fill } else { t.control_border };
                painter.rect_filled(cell_rect, 0, fill);
            }
        }
    }

    let look = sphere.look(rect.width());
    let shared = cached_mesh(ui, look);
    let mut mesh = (*shared).clone();
    let scale = rect.width() / f32::from(look.width);
    for vertex in &mut mesh.vertices {
        vertex.pos = rect.min + vertex.pos.to_vec2() * scale;
    }
    painter.add(Shape::mesh(mesh));
}

/// Allocates and paints a square material thumbnail, publishing its rect and center handle under `id`.
pub fn sphere_thumbnail(ui: &mut Ui, id: &str, sphere: Sphere, size: f32) -> Response {
    let side = f32::from(sphere.look(size).width);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    paint_sphere(ui, rect, sphere);
    publish_rect(id, rect);
    publish_handle(id, rect.center());
    response
}

/// Paints a floating material sphere beside the hovered pointer on the tooltip layer.
pub fn sphere_cursor(ui: &mut Ui, sphere: Sphere) {
    let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let t = Tokens::get();
    let rect = Rect::from_min_size(pointer + Vec2::splat(t.space_12), Vec2::splat(t.control_height));
    let mut above = ui.new_child(UiBuilder::new().layer_id(LayerId::new(Order::Tooltip, Id::unique("torno_carried_material"))).max_rect(rect));
    above.set_clip_rect(ui.ctx().content_rect());
    paint_sphere(&above, rect, sphere);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interactive_preview_keeps_source_usage_and_replace_inside_the_card() {
        for dark in [false, true] {
            torno_theme::set_dark(dark);
            for width in [280.0, 305.0, 308.0, 356.0] {
                let ctx = crate::test_support::context();
                crate::test_support::raw_frame(&ctx, egui::RawInput::default(), |ui| {
                    ui.set_width(width);
                    crate::scope(ui, |ui| {
                        sphere_preview_with_source(
                            ui,
                            "preview",
                            Sphere { color: Tokens::get().render_accent, kind: FinishKind::Metal, opacity: None },
                            "Brushed aluminium",
                            "Used by 4",
                            |ui| crate::compact_dropdown_menu(ui, "source", "In Design", |_| {}),
                            |ui| crate::searchable_icon_dropdown(ui, "spin", "Replace…", &mut String::new(), &[]),
                        );
                    });
                });
                let card = torno_ui_registry::rect_of("dialog:list:preview").expect("preview card rect");
                assert!(card.width() <= width + 1.0, "{card:?}");
                for child in ["preview", "preview:replace", "preview:chip:0", "preview:chip:1"] {
                    assert!(card.contains_rect(torno_ui_registry::rect_of(child).expect(child)), "{child}");
                }
            }
        }
    }

    #[test]
    fn preview_keeps_sample_chips_and_replace_inside_the_shared_card() {
        for dark in [false, true] {
            torno_theme::set_dark(dark);
            for width in [280.0, 356.0] {
                let ctx = crate::test_support::context();
                crate::test_support::raw_frame(&ctx, egui::RawInput::default(), |ui| {
                    ui.set_width(width);
                    crate::scope(ui, |ui| {
                        sphere_preview(
                            ui,
                            "preview",
                            Sphere { color: Tokens::get().render_accent, kind: FinishKind::Metal, opacity: None },
                            "A long appearance label that must fit the card",
                            ["Library", "Used by 1000"],
                            |ui| crate::searchable_icon_dropdown(ui, "spin", "Replace…", &mut String::new(), &[]),
                        );
                    });
                });
                let card = torno_ui_registry::rect_of("dialog:list:preview").expect("preview card rect");
                let sample = torno_ui_registry::rect_of("preview").expect("preview rect");
                let replace = torno_ui_registry::rect_of("preview:replace").expect("replace rect");
                assert!(card.width() <= width + 1.0, "{card:?}");
                assert!(card.contains_rect(sample) && card.contains_rect(replace));
                assert!(replace.left() > sample.right());
                for chip in ["preview:chip:0", "preview:chip:1"] {
                    assert!(card.contains_rect(torno_ui_registry::rect_of(chip).expect(chip)));
                }
            }
        }
    }

    #[test]
    fn tiles_keep_three_columns_cell_sphere_badge_and_selection_in_both_themes() {
        for dark in [false, true] {
            torno_theme::set_dark(dark);
            let ctx = crate::test_support::context();
            let t = Tokens::get();
            let output = crate::test_support::raw_frame(
                &ctx,
                egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 400.0))), ..Default::default() },
                |ui| {
                    ui.set_width(240.0);
                    crate::scope(ui, |ui| {
                        let tiles = [
                            ("a", "Aluminum - Anodized"),
                            ("b", "Stainless Steel - Polished"),
                            ("c", "Neutral product studio with a very long descriptive label"),
                        ]
                        .map(|(id, name)| SphereTile {
                            id,
                            name,
                            sphere: Sphere { color: t.render_accent, kind: FinishKind::Satin, opacity: None },
                            selected: id == "b",
                            users: usize::from(id == "a"),
                            tip: "Hover details",
                            badge: Some("native"),
                        });
                        assert!(sphere_grid(ui, &tiles).is_none());
                    });
                },
            );
            assert!(!output.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(text) if text.galley.job.text.contains("Hover details"))));
            let a = torno_ui_registry::rect_of("a").expect("tile a");
            let b = torno_ui_registry::rect_of("b").expect("tile b");
            let c = torno_ui_registry::rect_of("c").expect("tile c");
            assert_eq!(a.top(), b.top());
            assert_eq!(b.top(), c.top());
            assert!(a.right() < b.left() && b.right() < c.left());
            fn meshes(shape: &Shape) -> usize {
                match shape {
                    Shape::Mesh(_) => 1,
                    Shape::Vec(shapes) => shapes.iter().map(meshes).sum(),
                    _ => 0,
                }
            }
            assert_eq!(output.shapes.iter().map(|s| meshes(&s.shape)).sum::<usize>(), 3);
            let ground = |at: Rect, color| {
                output.shapes.iter().any(|s| matches!(&s.shape, Shape::Rect(r) if r.rect == at && r.fill == color && r.stroke.is_empty()))
            };
            assert!(ground(b, t.selected_bg) && ground(a, t.control_fill) && ground(c, t.control_fill));
            for id in ["a", "b", "c"] {
                let tile = torno_ui_registry::rect_of(id).expect(id);
                let label = torno_ui_registry::rect_of(&format!("{id}:label")).expect("label");
                let galley = torno_ui_registry::rect_of(&format!("{id}:galley")).expect("galley");
                assert!(tile.contains_rect(label) && label.expand(0.1).contains_rect(galley));
            }
            let long_caption =
                crate::test_support::text_shapes(&output).find(|text| text.galley.job.text.starts_with("Neutral product")).expect("caption");
            assert_eq!(long_caption.galley.rows.len(), 2);
            assert!(long_caption.galley.elided);
            assert_eq!(long_caption.galley.job.wrap.overflow_character, Some('…'));
            assert!(output.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(text) if text.galley.job.text == "native")));
        }
    }

    #[test]
    fn drawn_balls_are_used_again_and_only_so_many_are_kept() {
        let mut drawn = Drawn::default();
        let first = Sphere { color: Color32::GOLD, kind: FinishKind::Satin, opacity: None }.look(32.0);
        let mesh = drawn.mesh(first);
        assert!(Arc::ptr_eq(&mesh, &drawn.mesh(first)));
        for index in 0..1000_u16 {
            let [high, low] = index.to_be_bytes();
            let look = Sphere { color: Color32::from_rgb(low, high, 100), kind: FinishKind::Gloss, opacity: Some(0.8) }.look(f32::from(index));
            let ball = Rect::from_min_size(Pos2::ZERO, Vec2::splat(f32::from(look.width))).expand(0.01);
            let mesh = drawn.mesh(look);
            assert!(drawn.0.len() <= KEPT && look.width <= WIDEST);
            assert!(mesh.vertices.len() <= 22 * 48 && mesh.is_valid());
            assert!(mesh.vertices.iter().all(|v| ball.contains(v.pos)), "{index}");
        }
        assert_eq!(drawn.0.len(), KEPT);
        assert!(!Arc::ptr_eq(&mesh, &drawn.mesh(first)));
    }

    #[test]
    fn a_ball_has_a_size_and_an_opacity_whatever_is_asked_for() {
        let glass = Sphere { color: Color32::GOLD, kind: FinishKind::Glass, opacity: Some(f32::NAN) };
        for size in [f32::NAN, f32::INFINITY, -2.0, 0.0, f32::MAX] {
            let look = glass.look(size);
            assert!((1..=WIDEST).contains(&look.width));
            assert_eq!(look.opacity, 89);
        }
    }

    #[test]
    fn each_finish_looks_different_and_is_lit_from_above() {
        let mut seen: Vec<Vec<Color32>> = Vec::new();
        for kind in [FinishKind::Matte, FinishKind::Satin, FinishKind::Gloss, FinishKind::Metal, FinishKind::Glass] {
            let look = Sphere { color: Color32::from_rgb(90, 140, 200), kind, opacity: Some(1.0) }.look(32.0);
            let bright = |x, y, z| look.shade(x, y, z).intensity();
            assert!(bright(-0.46, -0.6, 0.65) > bright(0.46, 0.6, 0.65), "{kind:?}");
            let colors: Vec<_> = look.mesh().vertices.iter().map(|v| v.color).collect();
            assert!(!seen.contains(&colors), "{kind:?}");
            seen.push(colors);
        }
    }
}
