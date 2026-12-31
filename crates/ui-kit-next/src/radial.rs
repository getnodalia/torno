// SPDX-License-Identifier: MIT OR Apache-2.0
//! The radial menu: up to eight items as sectors of a ring, the first at the top, clockwise.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use egui::epaint::{Mesh, PathShape, PathStroke, Shape};
use egui::{Color32, FontId, Id, Painter, Pos2, Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use crate::menu::Item;
use crate::{style, widget};

/// The outer radius of the ring.
pub const RADIAL_RADIUS: f32 = 150.0;

const SLOTS: usize = 8;
const INNER: f32 = 56.0;
const GAP: f32 = 4.0;
const HUB: f32 = 50.0;
const CONTENT: f32 = 104.0;
const LABEL_WIDTH: f32 = 74.0;
const TARGET_HEIGHT: f32 = 40.0;
const MAX_CORNER: f32 = 12.0;
const DISABLED_OPACITY: f32 = 0.4;
/// Straight pieces an arc and a rounded corner are drawn with.
const ARC_STEPS: u8 = 12;
const CORNER_STEPS: u8 = 5;

/// The direction of the middle of slot `k`, measured clockwise from the top.
fn middle(k: usize) -> f32 {
    TAU * k as f32 / SLOTS as f32 - FRAC_PI_2
}

fn polar(angle: f32) -> Vec2 {
    vec2(angle.cos(), angle.sin())
}

/// A rounded corner between an arc of radius `arc` and a side of the sector.
#[derive(Clone, Copy)]
struct Corner {
    /// Its circle's centre, in polar terms: distance and angle away from the side.
    distance: f32,
    turn: f32,
    /// The distance along the side where the circle touches it.
    along: f32,
}

fn corner(arc_centre: f32, rounding: f32) -> Corner {
    let off = GAP / 2.0 + rounding;
    Corner { distance: arc_centre, turn: (off / arc_centre).asin(), along: (arc_centre * arc_centre - off * off).max(0.0).sqrt() }
}

fn rounding(t: &Tokens) -> f32 {
    f32::from(t.radius_xl.saturating_sub(1)).min(MAX_CORNER)
}

/// Whether `from_centre` is inside sector `k`.
fn inside(from_centre: Vec2, k: usize, rounding: f32) -> bool {
    let r = from_centre.length();
    if !(INNER..=RADIAL_RADIUS).contains(&r) {
        return false;
    }
    let half = TAU / SLOTS as f32 / 2.0;
    let angle = (from_centre.y.atan2(from_centre.x) - middle(k) + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
    let edge = half - angle.abs();
    // How far the point is from the nearer side, along the perpendicular.
    let across = r * edge.sin();
    if edge < 0.0 || across < GAP / 2.0 {
        return false;
    }
    let along = r * edge.cos();
    for (arc, outward) in [(RADIAL_RADIUS - rounding, true), (INNER + rounding, false)] {
        let c = corner(arc, rounding);
        let past = if outward { along > c.along } else { along < c.along };
        if past && across < GAP / 2.0 + rounding {
            let centre = vec2(c.along, GAP / 2.0 + rounding);
            if (vec2(along, across) - centre).length() > rounding {
                return false;
            }
        }
    }
    true
}

/// The two boundaries of a sector from one side to the other, point for point.
struct Sector {
    outer: Vec<Pos2>,
    inner: Vec<Pos2>,
}

fn boundary(center: Pos2, k: usize, arc: f32, outward: bool, rounding: f32) -> Vec<Pos2> {
    let half = TAU / SLOTS as f32 / 2.0;
    let (first, last) = (middle(k) - half, middle(k) + half);
    let radius = if outward { RADIAL_RADIUS - rounding } else { INNER + rounding };
    let c = corner(radius, rounding);
    let mut points = Vec::new();
    // The corner at one side: from the point on the side to the point on the arc.
    let corner_points = |side: f32, turn_sign: f32| -> Vec<Pos2> {
        let centre = center + polar(side + turn_sign * c.turn) * c.distance;
        let from = side - turn_sign * FRAC_PI_2;
        let to_arc = if outward { side + turn_sign * c.turn } else { side + turn_sign * c.turn + std::f32::consts::PI };
        let sweep = (to_arc - from + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
        (0..=CORNER_STEPS).map(|i| centre + polar(from + sweep * f32::from(i) / f32::from(CORNER_STEPS)) * rounding).collect()
    };
    points.extend(corner_points(first, 1.0));
    let (start, end) = (first + c.turn, last - c.turn);
    points.extend((1..ARC_STEPS).map(|i| center + polar(start + (end - start) * f32::from(i) / f32::from(ARC_STEPS)) * arc));
    points.extend(corner_points(last, -1.0).into_iter().rev());
    points
}

fn sectors(ui: &Ui, center: Pos2, rounding: f32) -> Arc<Vec<Sector>> {
    type Kept = (Pos2, f32, Arc<Vec<Sector>>);
    let key = Id::unique("torno-kit/radial");
    if let Some((at, r, kept)) = ui.data(|d| d.get_temp::<Kept>(key))
        && at == center
        && r == rounding
    {
        return kept;
    }
    let made: Arc<Vec<Sector>> = Arc::new(
        (0..SLOTS)
            .map(|k| Sector { outer: boundary(center, k, RADIAL_RADIUS, true, rounding), inner: boundary(center, k, INNER, false, rounding) })
            .collect(),
    );
    ui.data_mut(|d| d.insert_temp::<Kept>(key, (center, rounding, made.clone())));
    made
}

fn paint_sector(painter: &Painter, sector: &Sector, fill: Color32, outline: Stroke) {
    let mut mesh = Mesh::default();
    for (outer, inner) in sector.outer.iter().zip(&sector.inner) {
        mesh.colored_vertex(*outer, fill);
        mesh.colored_vertex(*inner, fill);
    }
    let pairs = sector.outer.len().min(sector.inner.len());
    for i in 1..pairs {
        let base = (i as u32 - 1) * 2;
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base + 1, base + 3, base + 2);
    }
    painter.add(Shape::mesh(mesh));
    let mut path = sector.outer.clone();
    path.extend(sector.inner.iter().rev());
    painter.add(Shape::Path(PathShape::closed_line(path, PathStroke::new(outline.width, outline.color))));
}

/// The ring of `items` around `center`, `hot` lit. Returns the item a click picked.
pub fn radial_menu(ui: &mut Ui, center: Pos2, items: &[Item], hot: Option<usize>) -> Option<Item> {
    if !(center.x.is_finite() && center.y.is_finite()) {
        return None;
    }
    let t = Tokens::get();
    let round = rounding(&t);
    let shapes = sectors(ui, center, round);
    let bounds = Rect::from_center_size(center, Vec2::splat(2.0 * RADIAL_RADIUS));
    let response = ui.interact(bounds, ui.scope_id().with("radial"), Sense::click());
    let outline = Stroke::new(style::LINE, t.dialog_border);
    let font = FontId::proportional(t.font_small);
    for (k, (item, sector)) in items.iter().zip(shapes.iter()).enumerate() {
        let lit = hot == Some(k) && item.enabled;
        let fill = if lit { t.selected_bg } else { t.dialog_body };
        let ink = if lit { widget::readable(&t, fill, t.selected_ink) } else { t.form_ink };
        let mut painter = ui.painter().clone();
        if !item.enabled {
            painter.multiply_opacity(DISABLED_OPACITY);
        }
        paint_sector(&painter, sector, fill, outline);
        let at = center + polar(middle(k)) * CONTENT;
        let icon = Rect::from_center_size(at - vec2(0.0, style::ICON_GAP + 4.0), Vec2::splat(t.space_24));
        let shown = torno_ui_text::tr_label(&item.label);
        if !item.icon.is_empty() {
            crate::icons::paint_accented(&painter, icon, &item.icon, torno_theme::TabAccent::current_icon_accent(ui.ctx()), 1.0);
        }
        let words = widget::line(ui, shown, font.clone(), ink, LABEL_WIDTH);
        painter.galley(pos2(at.x - words.size().x / 2.0, at.y + 4.0), words, ink);
        let target = Rect::from_center_size(at, vec2(LABEL_WIDTH, TARGET_HEIGHT));
        if ui.is_visible() {
            publish_target(&format!("radial:{}", item.id), target);
        }
        let node = ui.interact(target, ui.scope_id().with(("radial", k)), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Button, item.enabled, shown));
    }
    hub(ui, center, hot.and_then(|k| items.get(k)), &t);
    let k = hot.filter(|k| *k < SLOTS)?;
    let item = items.get(k).filter(|item| item.enabled)?;
    // Clicks on the sector's own label are taken by its node, which only hovers.
    let at = ui.input(|i| if i.pointer.primary_clicked() { i.pointer.interact_pos() } else { None })?;
    (inside(at - center, k, round) && response.contains_pointer()).then(|| item.clone())
}

fn hub(ui: &Ui, center: Pos2, item: Option<&Item>, t: &Tokens) {
    let painter = ui.painter();
    painter.circle(center, HUB, t.dialog_body, Stroke::new(style::LINE, t.dialog_border));
    let Some(item) = item else { return };
    let ink = if item.enabled { t.form_ink } else { t.form_dim };
    let room = 2.0 * HUB - 2.0 * t.space_8;
    let name = widget::line(ui, torno_ui_text::tr_label(&item.label), FontId::proportional(t.font_label), ink, room);
    let keys = (!item.shortcut.is_empty() && item.shortcut != "current")
        .then(|| widget::line(ui, &item.shortcut, FontId::proportional(t.font_small), t.form_dim, room));
    let tall = name.size().y + keys.as_ref().map_or(0.0, |k| k.size().y);
    let mut y = center.y - tall / 2.0;
    let height = name.size().y;
    painter.galley(pos2(center.x - name.size().x / 2.0, y), name, ink);
    y += height;
    if let Some(keys) = keys {
        painter.galley(pos2(center.x - keys.size().x / 2.0, y), keys, t.form_dim);
    }
}
