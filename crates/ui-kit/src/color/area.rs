//! Areas where each point is a color, to pick one by its place.
use crate::swatch::sample_edge;
use egui::{Color32, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2};
use std::f32::consts::FRAC_PI_2;
use torno_theme::Tokens;

/// The area of `size` where `color` tells the color of a place, from 0 to 1 on each side. Gives
/// the place that was picked in this frame.
pub(super) fn show(ui: &mut Ui, size: Vec2, color: impl Fn(Vec2) -> Color32) -> (Response, Option<Vec2>) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    paint(ui, rect, color);
    let used = response.clicked() || response.dragged();
    let at = used.then(|| response.interact_pointer_pos()).flatten();
    let picked = at.map(|at| ((at - rect.min) / rect.size()).clamp(Vec2::ZERO, Vec2::splat(1.0)));
    (response, picked)
}

/// Marks the color in use, with a ring that is seen on light and on dark.
pub(super) fn mark(ui: &Ui, at: Pos2, radius: f32) {
    let t = Tokens::get();
    for ring in [Stroke::new(t.space_3, Color32::from_black_alpha(90)), Stroke::new(1.5, Color32::WHITE)] {
        ui.painter().circle_stroke(at, radius, ring);
    }
}

/// How far the side of a rounded area is from that of its box, `y` from an end of it.
fn inset(radius: f32, y: f32) -> f32 {
    let up = (radius - y).max(0.0);
    radius - (radius * radius - up * up).max(0.0).sqrt()
}

fn paint(ui: &Ui, rect: Rect, color: impl Fn(Vec2) -> Color32) {
    /// The changes are not even from color to color: this many steps hide it.
    const STEPS: u16 = 32;
    const CORNER_STEPS: u8 = 8;
    let radius = f32::from(Tokens::get().control_radius).min(rect.size().min_elem() / 2.0);
    let along = |step: u16| f32::from(step) / f32::from(STEPS);

    // The lines of the mesh: evenly over the height, and closer where the corners turn.
    let mut lines: Vec<f32> = (0..=STEPS).map(|step| rect.height() * along(step)).collect();
    for step in 0..=CORNER_STEPS {
        let y = radius * (1.0 - (FRAC_PI_2 * f32::from(step) / f32::from(CORNER_STEPS)).cos());
        lines.extend([y, rect.height() - y]);
    }
    lines.sort_by(f32::total_cmp);
    lines.dedup();

    let mut mesh = Mesh::default();
    let across = u32::from(STEPS) + 1;
    for (line, y) in (0_u32..).zip(lines) {
        let side = inset(radius, y.min(rect.height() - y));
        for step in 0..=STEPS {
            let at = Vec2::new(egui::lerp(side..=rect.width() - side, along(step)), y);
            let corner = line * across + u32::from(step);
            mesh.colored_vertex(rect.min + at, color(at / rect.size()));
            if line > 0 && step > 0 {
                let above = corner - across;
                mesh.add_triangle(above - 1, above, corner - 1);
                mesh.add_triangle(above, corner, corner - 1);
            }
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.painter().rect_stroke(rect, radius, sample_edge(), StrokeKind::Inside);
}

/// The point of `rect` at `place`, from 0 to 1 on each side.
pub(super) fn point(rect: Rect, place: Vec2) -> Pos2 {
    pos2(rect.left() + place.x * rect.width(), rect.top() + place.y * rect.height())
}
