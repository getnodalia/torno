// SPDX-License-Identifier: MIT OR Apache-2.0
//! Appearance inheritance chain (Face -> Body -> Component -> Material) rendered with material spheres.

use std::f32::consts::TAU;

use egui::epaint::Shape;
use egui::{Color32, FontId, Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

use crate::sphere::{Sphere, paint_sphere};
use crate::{dimension, paint_text, type_face};

/// Inheritance level in the appearance override chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookStep {
    Face,
    Body,
    Component,
    Material,
}

impl LookStep {
    /// All four levels in inheritance order from most specific to base material.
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

/// Renders the four-step appearance inheritance chain and returns any clicked step.
pub fn look_chain(ui: &mut Ui, id: &str, labels: [&str; 4], looks: [Option<Sphere>; 4], active: LookStep) -> Option<LookStep> {
    let t = Tokens::get();
    let width = dimension(ui.available_width()).clamp(1.0, 2.0 * t.form_card_width);
    let step_width = width / 4.0;
    let ball = (t.control_height + t.space_6).min(step_width);
    let ring = t.space_2.min(ball / 8.0);
    let height = ball + t.font_small + 2.0 * t.space_2;

    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    publish_rect(id, rect);

    let mut chosen = None;
    let mut prev_center: Option<egui::Pos2> = None;

    for (index, ((step, label), look)) in LookStep::ALL.into_iter().zip(labels).zip(looks).enumerate() {
        let cell = Rect::from_min_size(rect.min + vec2(index as f32 * step_width, 0.0), vec2(step_width, rect.height()));
        let center = pos2(cell.center().x, cell.top() + ring + ball / 2.0);
        let radius = (ball / 2.0 - ring).max(0.0);

        if let Some(prev) = prev_center {
            let start = prev + vec2(ball / 2.0 + t.space_8, 0.0);
            let end = center - vec2(ball / 2.0 + t.space_8, 0.0);
            if end.x > start.x {
                ui.painter().line_segment([start, end], Stroke::new(1.0, t.control_border));
            }
        }
        prev_center = Some(center);

        let handle = format!("{id}:{}", step.name());
        let on = step == active;
        let response = ui.interact(cell, ui.make_persistent_id(&handle), Sense::click());
        if response.clicked() {
            chosen = Some(step);
        }
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, label));

        let cell_painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(cell));
        if let Some(sphere) = look {
            paint_sphere(ui, Rect::from_center_size(center, Vec2::splat(2.0 * radius)), sphere);
        } else {
            let stroke = Stroke::new(1.0, t.form_dim);
            for dash in 0..12_u8 {
                let mut points = Vec::with_capacity(5);
                for part in 0..=4_u8 {
                    let angle = (TAU / 12.0) * (f32::from(dash) + f32::from(part) / 16.0);
                    let (sin_a, cos_a) = angle.sin_cos();
                    points.push(center + vec2(radius * cos_a, radius * sin_a));
                }
                cell_painter.add(Shape::line(points, stroke));
            }
            let arm = 0.4 * radius;
            cell_painter.line_segment([center - vec2(arm, 0.0), center + vec2(arm, 0.0)], stroke);
            cell_painter.line_segment([center - vec2(0.0, arm), center + vec2(0.0, arm)], stroke);
        }

        if on {
            cell_painter.circle_stroke(center, radius + ring, Stroke::new(ring, t.render_accent));
        }

        let (font, ink) = if on { (type_face::semibold(t.font_small), t.render_accent) } else { (FontId::proportional(t.font_small), t.form_dim) };
        let text_w = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER).size().x.min(step_width);
        let label_rect = Rect::from_min_max(pos2(center.x - text_w / 2.0, (cell.top() + ball + t.space_2).min(cell.bottom())), cell.max);
        paint_text(ui, label_rect, label, font, ink, false);

        publish_rect(&handle, cell);
        publish_handle(&handle, cell.center());
    }

    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sphere::FinishKind;
    use crate::test_support::{pointer, raw_frame};
    use torno_ui_registry as registry;

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, draw: &mut impl FnMut(&mut Ui)) -> egui::FullOutput {
        raw_frame(ctx, egui::RawInput { events, ..Default::default() }, draw)
    }

    #[test]
    fn chain_has_one_active_ring_and_empty_slots_and_returns_each_click() {
        let ctx = crate::test_support::context();
        let t = Tokens::get();
        let sphere = Sphere { color: t.render_accent, kind: FinishKind::Satin, opacity: None };
        for active in LookStep::ALL {
            for filled in [false, true] {
                let looks = if filled { [Some(sphere); 4] } else { [None; 4] };
                let clicked = std::cell::Cell::new(None);
                let mut draw = |ui: &mut Ui| {
                    clicked.set(look_chain(ui, "chain", ["Face", "Body", "Component", "Material"], looks, active));
                };
                frame(&ctx, vec![], &mut draw);
                assert_eq!(clicked.get(), None);
                for step in LookStep::ALL {
                    let key = format!("chain:{}", step.name());
                    let pos = registry::handle_at(&key).expect("step handle");
                    assert!(registry::rect_of("chain").expect("chain rect").contains(pos));
                    frame(&ctx, pointer(pos, true), &mut draw);
                    frame(&ctx, pointer(pos, false), &mut draw);
                    assert_eq!(clicked.get(), Some(step));
                }
                let output = ctx.run_ui(Default::default(), |ui| {
                    look_chain(ui, "paint", ["Face", "Body", "Component", "Material"], looks, active);
                });
                let rings: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Circle(c) if c.stroke.color == t.render_accent => Some(c),
                        _ => None,
                    })
                    .collect();
                assert_eq!(rings.len(), 1);
                let active_rect = registry::rect_of(&format!("paint:{}", active.name())).expect("active rect");
                assert_eq!(rings.first().expect("ring").center.x, active_rect.center().x);
                let meshes = output.shapes.iter().filter(|s| matches!(s.shape, Shape::Mesh(_))).count();
                let dashes = output.shapes.iter().filter(|s| matches!(s.shape, Shape::Path(_))).count();
                assert_eq!(meshes, if filled { 4 } else { 0 });
                assert_eq!(dashes, if filled { 0 } else { 48 });
            }
        }
    }

    #[test]
    fn disabled_chain_does_not_return_clicks() {
        let ctx = crate::test_support::context();
        let mut clicked = None;
        let mut draw = |ui: &mut Ui| {
            ui.add_enabled_ui(false, |ui| {
                clicked = look_chain(ui, "disabled", ["Face", "Body", "Component", "Material"], [None; 4], LookStep::Body);
            });
        };
        frame(&ctx, vec![], &mut draw);
        let pos = registry::handle_at("disabled:face").expect("face handle");
        frame(&ctx, pointer(pos, true), &mut draw);
        frame(&ctx, pointer(pos, false), &mut draw);
        assert_eq!(clicked, None);
    }
}
