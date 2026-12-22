// SPDX-License-Identifier: MIT OR Apache-2.0
//! A theme shown as a small window: bars, a model and one accent control, in that theme's colours.
use egui::{Color32, CornerRadius, Painter, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use torno_theme::Tokens;

/// The colours of a theme its miniature window is drawn with.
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
    /// The sample of the theme whose tokens these are.
    pub fn from_tokens(t: &Tokens) -> ThemeSample {
        ThemeSample {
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

/// The miniature window of `sample`, filling `rect` with corners of `radius`.
pub fn paint_theme_sample(p: &Painter, rect: Rect, sample: &ThemeSample, radius: f32) {
    let size = rect.size();
    if !rect.is_finite() || !size.is_finite() || size.min_elem() < 4.0 || size.max_elem() > 4096.0 || !radius.is_finite() {
        return;
    }
    let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let at = |x: f32, y: f32| pos2(rect.left() + size.x * x, rect.top() + size.y * y);
    let corner = CornerRadius::same(radius.clamp(0.0, 40.0) as u8);
    p.rect_filled(rect, corner, sample.view);
    let mark = sample.mark.gamma_multiply(0.6);
    let pill = |r: Rect, fill: Color32| p.rect_filled(r, r.height().min(r.width()) * 0.3, fill);
    // The islands: a bar across the top and the tree at the left.
    let bar = Rect::from_min_max(at(0.05, 0.08), at(0.95, 0.26));
    let tree = Rect::from_min_max(at(0.05, 0.34), at(0.31, 0.92));
    for island in [bar, tree] {
        p.rect(island, size.y * 0.04, sample.panel, Stroke::new(0.75, sample.border), StrokeKind::Inside);
    }
    let tool = vec2(size.x * 0.06, bar.height() * 0.42);
    for i in 0..6 {
        let x = bar.left() + size.x * (0.08 + 0.11 * i as f32);
        pill(Rect::from_center_size(pos2(x, bar.center().y), tool), if i == 0 { sample.accent } else { mark });
    }
    for (i, w) in [0.62, 0.45, 0.55].into_iter().enumerate() {
        let y = tree.top() + tree.height() * (0.24 + 0.26 * i as f32);
        let row = Rect::from_min_size(pos2(tree.left() + tree.width() * 0.16, y - size.y * 0.02), vec2(tree.width() * w, size.y * 0.04));
        pill(row, mark);
    }
    // The model: a turned disc seen from above, its wall under its face.
    let (c, rx) = (at(0.64, 0.56), size.x.min(size.y * 1.6) * 0.20);
    let (ry, wall) = (rx * 0.42, size.y * 0.15);
    let ring = |dy: f32, k: f32| -> Vec<egui::Pos2> {
        (0..32)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 32.0;
                c + vec2(a.cos() * rx * k, a.sin() * ry * k + dy)
            })
            .collect()
    };
    p.add(Shape::convex_polygon(ring(wall, 1.0), sample.body_shade, Stroke::NONE));
    p.rect_filled(Rect::from_min_max(pos2(c.x - rx, c.y), pos2(c.x + rx, c.y + wall)), 0.0, sample.body_shade);
    p.add(Shape::convex_polygon(ring(0.0, 1.0), sample.body, Stroke::NONE));
    p.add(Shape::convex_polygon(ring(0.0, 0.42), sample.body_shade, Stroke::NONE));
    p.rect_stroke(rect, corner, Stroke::new(1.0, sample.border), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_paints_its_theme_inside_any_room() {
        let (light, dark) = (ThemeSample::from_tokens(&Tokens::light()), ThemeSample::from_tokens(&Tokens::dark()));
        assert_ne!(light, dark);
        let ctx = crate::test_support::context();
        for rect in [Rect::from_min_size(pos2(4.0, 4.0), vec2(124.0, 76.0)), Rect::NOTHING, Rect::NAN, Rect::EVERYTHING] {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| paint_theme_sample(ui.painter(), rect, &light, 7.0));
            out.textures_delta.clear();
            for shape in out.shapes {
                let seen = shape.shape.visual_bounding_rect().intersect(shape.clip_rect);
                assert!(!seen.is_positive() || rect.expand(1.0).contains_rect(seen), "{seen:?}");
            }
        }
    }
}
