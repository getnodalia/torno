//! The menu that opens round the pointer: eight sectors and a hub that names the one in hand.
//!
//! A sector is the same on both sides of its direction, so its shape is only how wide it is at
//! each distance from the middle ([`Sector::reach`]). Its sides are straight and parallel to those
//! of its neighbours, and its corners are arcs that touch the side and the rim.
use super::Item;
use egui::epaint::Mesh;
use egui::{Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, vec2};
use std::f32::consts::{FRAC_PI_2, TAU};
use torno_theme::{TabAccent, Tokens};
use torno_ui_text::tr_label;

pub const RADIAL_RADIUS: f32 = 150.0;
/// Where the sectors start.
const INNER: f32 = 56.0;
/// The air between two of them.
const GAP: f32 = 4.0;
const SECTORS: usize = 8;
/// How far from the middle the icon and the words of a sector are.
const MIDDLE: f32 = 104.0;

/// The direction of a sector: the first is at the top and the rest follow the clock.
fn direction(index: usize) -> f32 {
    TAU * index as f32 / SECTORS as f32 - FRAC_PI_2
}

#[derive(Clone, Copy)]
struct Sector {
    corner: f32,
}

impl Sector {
    fn of(t: &Tokens) -> Self {
        // More would leave the narrow end without a rim.
        Self { corner: f32::from(t.radius_xl.saturating_sub(1)).min(12.0) }
    }

    /// The angle from the middle of the sector to a line parallel to its side, `inset` inside it,
    /// at `distance`.
    fn side(distance: f32, inset: f32) -> f32 {
        TAU / (2.0 * SECTORS as f32) - ((GAP / 2.0 + inset) / distance).clamp(-1.0, 1.0).asin()
    }

    /// Half the angle the sector takes at `distance`, or nothing out of it.
    fn reach(self, distance: f32) -> Option<f32> {
        if !(INNER..=RADIAL_RADIUS).contains(&distance) {
            return None;
        }
        let side = Self::side(distance, 0.0);
        for center in [INNER + self.corner, RADIAL_RADIUS - self.corner] {
            // From where the corner touches the side to where it touches the rim.
            let touches = (center * center - (GAP / 2.0 + self.corner).powi(2)).max(0.0).sqrt();
            let rounded = if center < MIDDLE { distance < touches } else { distance > touches };
            if rounded && self.corner > 0.0 {
                // The triangle of the middle, the centre of the corner and its edge.
                let cos = (center * center + distance * distance - self.corner * self.corner) / (2.0 * center * distance);
                return Some(Self::side(center, self.corner) + cos.clamp(-1.0, 1.0).acos());
            }
        }
        Some(side)
    }

    /// The distances its shape is drawn at, closer together where the corners turn.
    fn distances(self) -> Vec<f32> {
        const TURN: usize = 14;
        let ease = |step: usize| 1.0 - (FRAC_PI_2 * step as f32 / TURN as f32).cos();
        // A corner ends a little further than its radius, since the side is not square to the rim.
        let depth = self.corner * 1.5;
        let start = (0..=TURN).map(|step| INNER + depth * ease(step));
        let end = (0..=TURN).rev().map(|step| RADIAL_RADIUS - depth * ease(step));
        start.chain(end).collect()
    }

    /// The points of the shape by rows, each an arc from one side to the other, with the middle of
    /// the menu at the origin.
    fn rows(self, index: usize) -> Vec<Vec<Vec2>> {
        const ACROSS: usize = 20;
        let row = |distance: f32| {
            let reach = self.reach(distance).unwrap_or_default();
            (0..=ACROSS).map(|step| Vec2::angled(direction(index) + reach * (2.0 * step as f32 / ACROSS as f32 - 1.0)) * distance).collect()
        };
        self.distances().into_iter().map(row).collect()
    }

    fn contains(self, index: usize, at: Vec2) -> bool {
        let away = (at.angle() - direction(index) + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
        self.reach(at.length()).is_some_and(|reach| away.abs() <= reach)
    }

    fn paint(self, painter: &Painter, center: Pos2, index: usize, fill: Color32, edge: Stroke) {
        let rows = self.rows(index);
        let mut mesh = Mesh::default();
        for point in rows.iter().flatten() {
            mesh.colored_vertex(center + *point, fill);
        }
        let width = rows.first().map_or(0, Vec::len);
        for row in 1..rows.len() {
            for column in 1..width {
                let [above, here] = [row - 1, row].map(|row| (row * width + column) as u32);
                mesh.add_triangle(above - 1, above, here);
                mesh.add_triangle(above - 1, here, here - 1);
            }
        }
        painter.add(mesh);
        // Round it: one side out, the rim, the other side back and the inner arc.
        let out = rows.iter().filter_map(|row| row.first());
        let back = rows.iter().rev().filter_map(|row| row.last());
        let rim = rows.last().into_iter().flatten();
        let inner = rows.first().into_iter().flat_map(|row| row.iter().rev());
        let outline = out.chain(rim).chain(back).chain(inner).map(|point| center + *point);
        painter.add(Shape::closed_line(outline.collect(), edge));
    }
}

/// Draws the menu round `center` with the sector `hot` in hand. Returns the one clicked.
pub fn radial_menu(ui: &mut Ui, center: Pos2, items: &[Item], hot: Option<usize>) -> Option<Item> {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx());
    let shape = Sector::of(&t);
    let clicked = ui.input(|input| input.pointer.button_clicked(PointerButton::Primary).then(|| input.pointer.interact_pos()).flatten());
    let mut picked = None;
    for (index, item) in items.iter().take(SECTORS).enumerate() {
        let enabled = item.enabled && ui.is_enabled();
        let lit = enabled && hot == Some(index);
        let (fill, edge, ink) = if lit { (accent.soft, accent.soft, accent.ink) } else { (t.dialog_body, t.dialog_border, t.form_ink) };
        let mut painter = ui.painter().clone();
        if !enabled {
            painter.multiply_opacity(0.4);
        }
        shape.paint(&painter, center, index, fill, Stroke::new(1.0, edge));

        let middle = center + Vec2::angled(direction(index)) * MIDDLE;
        let target = Rect::from_center_size(middle, vec2(2.5 * t.space_24, t.space_24 + t.space_16 + t.space_2));
        let response = ui.interact(target, ui.scope_id().with(("torno_radial", index)), Sense::hover());
        torno_ui_registry::publish_target(&format!("radial:{}", item.id), target);
        let icon = Rect::from_center_size(middle - vec2(0.0, t.space_6), Vec2::splat(t.space_24));
        crate::icons::paint_accented(&painter, icon, &item.icon, TabAccent::current_icon_accent(ui.ctx()), 1.0);
        let label = tr_label(&item.label);
        let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), FontId::proportional(t.font_small), ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(74.0);
        let words = painter.layout_job(job);
        painter.galley(middle + vec2(-words.size().x / 2.0, t.space_10), words, ink);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
        if lit && clicked.is_some_and(|at| shape.contains(index, at - center)) {
            picked = Some(item.clone());
        }
    }
    hub(ui, center, hot.and_then(|index| items.get(index)));
    picked
}

/// The middle: the name in full of the command in hand and its keys.
fn hub(ui: &Ui, center: Pos2, item: Option<&Item>) {
    let t = Tokens::get();
    let painter = ui.painter();
    painter.circle(center, INNER - t.space_6, t.dialog_body, Stroke::new(1.0, t.dialog_border));
    let Some(item) = item else { return };
    let line = |down: f32, words: &str, font: FontId, ink: Color32| {
        painter.text(center + vec2(0.0, down), Align2::CENTER_CENTER, tr_label(words), font, ink);
    };
    // Without keys the name has the middle to itself.
    let up = if item.shortcut.is_empty() { 0.0 } else { t.space_8 };
    line(-up, &item.label, FontId::proportional(t.font_label), t.form_ink);
    line(t.space_12, &item.shortcut, FontId::monospace(t.font_small), t.form_dim);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Sector = Sector { corner: 12.0 };
    /// Half the angle of a sector with its gaps.
    const HALF: f32 = TAU / 16.0;

    #[test]
    fn radial_clicks_ignore_the_disc_gaps_outside_and_nonfinite_positions() {
        for index in 0..SECTORS {
            let toward = direction(index);
            assert!(SHAPE.contains(index, Vec2::angled(toward) * MIDDLE));
            let between = Vec2::angled(toward + HALF) * MIDDLE;
            for at in [Vec2::ZERO, Vec2::angled(toward) * 200.0, vec2(f32::NAN, 0.0), vec2(f32::INFINITY, 0.0), between] {
                assert!(!SHAPE.contains(index, at), "sector {index}: {at:?}");
            }
            // The corner of the wedge is cut round.
            let corner = Vec2::angled(toward + Sector::side(RADIAL_RADIUS - 0.5, 0.5)) * (RADIAL_RADIUS - 0.5);
            assert!(!SHAPE.contains(index, corner), "sector {index}: the corner");
        }
    }

    #[test]
    fn neighbouring_sectors_have_parallel_four_point_gaps_and_four_round_corners() {
        // The distance from the side of a sector to the line between it and the next.
        for distance in [80.0, 100.0, 120.0] {
            let reach = SHAPE.reach(distance).unwrap();
            assert!((distance * (HALF - reach).sin() - GAP / 2.0).abs() < 0.01, "{distance}");
        }
        for index in 0..SECTORS {
            let side: Vec<Vec2> = SHAPE.rows(index).iter().filter_map(|row| row.last().copied()).collect();
            let mut turned = 0.0;
            for points in side.windows(3) {
                let [a, b, c] = points else { continue };
                let angle = (*b - *a).normalized().dot((*c - *b).normalized()).clamp(-1.0, 1.0).acos();
                assert!(angle < 0.35, "sector {index}: a sharp corner of {angle}");
                turned += angle;
            }
            assert!(turned > 2.0, "sector {index}: both corners are arcs, {turned}");
        }
    }

    #[test]
    fn theme_corner_extremes_keep_radial_geometry_finite_and_clicks_in_their_sectors() {
        for radius in [0, 1, 2, 16, 32] {
            let shape = Sector::of(&Tokens { radius_xl: radius, ..Tokens::dark() });
            for index in 0..SECTORS {
                assert!(shape.rows(index).iter().flatten().all(|point| point.is_finite() && point.length() < RADIAL_RADIUS + 0.1));
                assert!(shape.distances().windows(2).all(|pair| pair[0] <= pair[1]), "the rows go outwards");
                assert!(shape.contains(index, Vec2::angled(direction(index)) * MIDDLE));
                assert!(!shape.contains(index, Vec2::angled(direction(index) + HALF) * MIDDLE));
            }
        }
    }
}
