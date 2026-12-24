//! Where the look of a face comes from: its own, its body's, its component's or the material's.
use crate::sphere::paint_sphere;
use crate::{Sphere, paint_text, type_face};
use egui::{FontId, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};
use std::f32::consts::TAU;
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

/// A place that can give a look, from the nearest to the furthest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookStep {
    Face,
    Body,
    Component,
    Material,
}

impl LookStep {
    pub const ALL: [Self; 4] = [Self::Face, Self::Body, Self::Component, Self::Material];

    fn name(self) -> &'static str {
        match self {
            Self::Face => "face",
            Self::Body => "body",
            Self::Component => "component",
            Self::Material => "material",
        }
    }
}

/// Shows the four places with their names and looks, and rings the `active` one. A place with
/// no look is an empty slot. Returns the place clicked.
pub fn look_chain(ui: &mut Ui, id: &str, labels: [&str; 4], looks: [Option<Sphere>; 4], active: LookStep) -> Option<LookStep> {
    let t = Tokens::get();
    let width = ui.available_width().clamp(1.0, 2.0 * t.form_card_width);
    let step_width = width / LookStep::ALL.len() as f32;
    let ball = (t.control_height + t.space_6).min(step_width);
    let ring = t.space_2.min(ball / 8.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, ball + t.font_small + 2.0 * t.space_2), Sense::hover());
    publish_rect(id, rect);
    let mut chosen = None;
    let mut before: Option<Pos2> = None;
    for (index, (step, (label, look))) in LookStep::ALL.into_iter().zip(labels.into_iter().zip(looks)).enumerate() {
        let cell = Rect::from_min_size(rect.min + vec2(index as f32 * step_width, 0.0), vec2(step_width, rect.height()));
        let center = pos2(cell.center().x, cell.top() + ring + ball / 2.0);
        let radius = (ball / 2.0 - ring).max(0.0);
        if let Some(before) = before.replace(center) {
            let clear = vec2(ball / 2.0 + t.space_8, 0.0);
            ui.painter().line_segment([before + clear, center - clear], Stroke::new(1.0, t.control_border));
        }
        let handle = format!("{id}:{}", step.name());
        let on = step == active;
        let response = ui.interact(cell, ui.make_persistent_id(&handle), Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, label));
        if response.clicked() {
            chosen = Some(step);
        }
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(cell));
        match look {
            Some(look) => paint_sphere(ui, Rect::from_center_size(center, Vec2::splat(2.0 * radius)), look),
            None => empty_slot(&painter, center, radius),
        }
        let (font, ink) = if on { (type_face::semibold(t.font_small), t.render_accent) } else { (FontId::proportional(t.font_small), t.form_dim) };
        if on {
            painter.circle_stroke(center, radius + ring, Stroke::new(ring, t.render_accent));
        }
        let words = painter.layout_no_wrap(label.to_owned(), font.clone(), ink).size().x.min(step_width);
        let place = Rect::from_min_max(pos2(center.x - words / 2.0, cell.top() + ball + t.space_2), cell.max);
        paint_text(ui, place, label, font, ink, false);
        publish_rect(&handle, cell);
        publish_handle(&handle, cell.center());
    }
    chosen
}

/// A dashed ring with a plus: nothing gives a look here yet.
fn empty_slot(painter: &Painter, center: Pos2, radius: f32) {
    const DASHES: usize = 12;
    let stroke = Stroke::new(1.0, Tokens::get().form_dim);
    // Each dash is a quarter of its share of the ring.
    let dash = TAU / DASHES as f32;
    for index in 0..DASHES {
        let point = |part: usize| center + radius * Vec2::angled(dash * (index as f32 + part as f32 / 16.0));
        painter.add(Shape::line((0..=4).map(point).collect(), stroke));
    }
    for arm in [vec2(0.4 * radius, 0.0), vec2(0.0, 0.4 * radius)] {
        painter.line_segment([center - arm, center + arm], stroke);
    }
}

#[cfg(test)]
#[path = "look_chain_tests.rs"]
mod tests;
