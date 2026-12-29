// SPDX-License-Identifier: MIT OR Apache-2.0
//! Miniature CAD window preview used on theme cards and slots.

use std::f32::consts::TAU;

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use torno_theme::Tokens;

/// Color palette extracted from a theme for miniature preview rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeSample {
    pub view: Color32,
    pub panel: Color32,
    pub mark: Color32,
    pub accent: Color32,
    pub body: Color32,
    pub body_shade: Color32,
    pub border: Color32,
}

impl ThemeSample {
    /// Extracts miniature preview colors from a resolved `Tokens` set.
    pub fn from_tokens(t: &Tokens) -> Self {
        Self {
            view: t.viewport_top,
            panel: t.panel,
            mark: t.form_dim,
            accent: t.form_primary,
            body: t.body,
            body_shade: t.body.lerp_to_gamma(t.body_edge, 0.35),
            border: t.dialog_border,
        }
    }
}

/// Paints a miniature CAD window with top ribbon, tree island, and turned disc inside `rect`.
pub fn paint_theme_sample(p: &Painter, rect: Rect, sample: &ThemeSample, radius: f32) {
    if !rect.is_finite() || !rect.size().is_finite() || rect.size().min_elem() < 4.0 || rect.size().max_elem() > 4096.0 || !radius.is_finite() {
        return;
    }

    let painter = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let size = rect.size();
    let at = |nx: f32, ny: f32| pos2(rect.left() + size.x * nx, rect.top() + size.y * ny);
    let corner = CornerRadius::same(radius.clamp(0.0, 40.0) as u8);
    let mark_fill = sample.mark.gamma_multiply(0.6);

    // 1. Viewport ground
    painter.rect_filled(rect, corner, sample.view);

    // 2. Top bar and left tree floating islands
    let bar = Rect::from_min_max(at(0.05, 0.08), at(0.95, 0.26));
    let tree = Rect::from_min_max(at(0.05, 0.34), at(0.31, 0.92));
    let island_radius = size.y * 0.04;
    let island_stroke = Stroke::new(0.75, sample.border);
    for island in [bar, tree] {
        painter.rect(island, island_radius, sample.panel, island_stroke, StrokeKind::Inside);
    }

    // 3. Six top-bar tool pills (first accented)
    let pill_size = vec2(size.x * 0.06, bar.height() * 0.42);
    let pill_radius = pill_size.y.min(pill_size.x) * 0.3;
    for index in 0..6 {
        let center = pos2(bar.left() + size.x * (0.08 + 0.11 * index as f32), bar.center().y);
        let fill = if index == 0 { sample.accent } else { mark_fill };
        painter.rect_filled(Rect::from_center_size(center, pill_size), pill_radius, fill);
    }

    // 4. Three tree row pills
    for (index, width_share) in [0.62_f32, 0.45, 0.55].into_iter().enumerate() {
        let y = tree.top() + tree.height() * (0.24 + 0.26 * index as f32);
        let row = Rect::from_min_size(pos2(tree.left() + tree.width() * 0.16, y - size.y * 0.02), vec2(tree.width() * width_share, size.y * 0.04));
        let row_radius = row.height().min(row.width()) * 0.3;
        painter.rect_filled(row, row_radius, mark_fill);
    }

    // 5. Miniature turned disc model
    let center = at(0.64, 0.56);
    let rx = size.x.min(size.y * 1.6) * 0.20;
    let ry = rx * 0.42;
    let wall = size.y * 0.15;
    let ellipse = |dy: f32, scale: f32, fill: Color32| {
        let points: Vec<Pos2> = (0..32)
            .map(|step| {
                let angle = TAU * step as f32 / 32.0;
                center + vec2(angle.cos() * rx * scale, angle.sin() * ry * scale + dy)
            })
            .collect();
        Shape::convex_polygon(points, fill, Stroke::NONE)
    };
    painter.add(ellipse(wall, 1.0, sample.body_shade));
    painter.rect_filled(Rect::from_min_max(pos2(center.x - rx, center.y), pos2(center.x + rx, center.y + wall)), 0.0, sample.body_shade);
    painter.add(ellipse(0.0, 1.0, sample.body));
    painter.add(ellipse(0.0, 0.42, sample.body_shade));

    // 6. Outer border
    painter.rect_stroke(rect, corner, Stroke::new(1.0, sample.border), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use egui::{CentralPanel, Context, RawInput, Shape};

    use super::*;

    #[test]
    fn sample_differs_between_themes_and_stays_in_bounds() {
        let light = ThemeSample::from_tokens(&Tokens::light());
        let dark = ThemeSample::from_tokens(&Tokens::dark());
        assert_ne!(light, dark);

        let ctx = Context::default();
        let rect = Rect::from_min_size(pos2(4.0, 4.0), vec2(124.0, 76.0));
        let mut output =
            ctx.run_ui(RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 160.0))), ..Default::default() }, |ui| {
                CentralPanel::default().show(ui, |ui| {
                    let painter = ui.painter();
                    paint_theme_sample(painter, rect, &light, 6.0);
                    paint_theme_sample(painter, Rect::NOTHING, &light, 6.0);
                    paint_theme_sample(painter, Rect::NAN, &light, 6.0);
                    paint_theme_sample(painter, Rect::EVERYTHING, &light, 6.0);
                    paint_theme_sample(painter, rect, &dark, f32::NAN);
                });
            });
        output.textures_delta.clear();

        let allowed = rect.expand(1.0);
        for clipped in output.shapes {
            if matches!(clipped.shape, Shape::Noop) {
                continue;
            }
            let bounds = clipped.shape.visual_bounding_rect().intersect(clipped.clip_rect);
            if bounds.is_positive() && clipped.clip_rect.intersects(rect) && clipped.clip_rect.size().max_elem() < 190.0 {
                assert!(allowed.contains_rect(bounds), "painted {bounds:?} exceeded {allowed:?}");
            }
        }
    }
}
