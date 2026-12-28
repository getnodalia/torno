// SPDX-License-Identifier: MIT OR Apache-2.0
//! Code-drawn vector glyphs registered into `torno-ui-kit` (transport controls, status badges,
//! pin icons, breadcrumbs, crosses, and Torno's isometric brand mark).

use egui::epaint::PathShape;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_kit::icons::glyphs::Glyphs;

const BRAND_DEFAULT_HEIGHT: f32 = 18.0;
const HEX_COS_30: f32 = 0.866_025_4;

/// Static glyph painter dispatch table installed into `torno-ui-kit`.
pub static GLYPHS: Glyphs = Glyphs {
    transport: transport_glyph,
    badge,
    pin: pin_icon,
    cross,
    breadcrumb,
    axis_tip: crate::compass::axis_tip_scaled,
    axis_radius: crate::compass::AXIS_RADIUS,
    pointer: crate::pointer::paint,
    brand_mark: brand_mark_silhouette,
};

/// Registers [`GLYPHS`] as the active glyph table in `torno-ui-kit`.
pub fn install() {
    torno_ui_kit::icons::glyphs::install(&GLYPHS);
}

/// Paints a history-bar transport symbol centered at `c` within a 16×16 pt box.
pub fn transport_glyph(p: &Painter, c: Pos2, what: &str, col: Color32) {
    if !c.is_finite() {
        return;
    }
    match what {
        "first" => {
            let bar = Rect::from_min_max(pos2(c.x - 5.5, c.y - 4.5), pos2(c.x - 3.5, c.y + 4.5));
            p.rect_filled(bar, 0.5, col);
            let tri = vec![pos2(c.x - 2.5, c.y), pos2(c.x + 5.0, c.y - 4.5), pos2(c.x + 5.0, c.y + 4.5)];
            p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
        }
        "back" => {
            let pts = vec![pos2(c.x + 2.5, c.y - 4.5), pos2(c.x - 2.5, c.y), pos2(c.x + 2.5, c.y + 4.5)];
            p.add(Shape::line(pts, Stroke::new(1.8, col)));
        }
        "forward" => {
            let pts = vec![pos2(c.x - 2.5, c.y - 4.5), pos2(c.x + 2.5, c.y), pos2(c.x - 2.5, c.y + 4.5)];
            p.add(Shape::line(pts, Stroke::new(1.8, col)));
        }
        "play" => {
            let tri = vec![pos2(c.x - 3.5, c.y - 5.0), pos2(c.x + 5.0, c.y), pos2(c.x - 3.5, c.y + 5.0)];
            p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
        }
        "pause" => {
            let left = Rect::from_min_max(pos2(c.x - 4.5, c.y - 4.5), pos2(c.x - 1.5, c.y + 4.5));
            let right = Rect::from_min_max(pos2(c.x + 1.5, c.y - 4.5), pos2(c.x + 4.5, c.y + 4.5));
            p.rect_filled(left, 0.5, col);
            p.rect_filled(right, 0.5, col);
        }
        _ => {
            let tri = vec![pos2(c.x - 5.0, c.y - 4.5), pos2(c.x + 2.5, c.y), pos2(c.x - 5.0, c.y + 4.5)];
            p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
            let bar = Rect::from_min_max(pos2(c.x + 3.5, c.y - 4.5), pos2(c.x + 5.5, c.y + 4.5));
            p.rect_filled(bar, 0.5, col);
        }
    }
}

/// Paints a compact status badge (`"lock"` or `"pin"`) inside `r`; ignores unknown names.
pub fn badge(p: &Painter, r: Rect, name: &str, c: Color32) {
    if !r.is_finite() || !r.is_positive() {
        return;
    }
    match name {
        "lock" => {
            let w = r.width();
            let h = r.height();
            let body = Rect::from_min_max(pos2(r.left() + w * 0.18, r.top() + h * 0.45), pos2(r.right() - w * 0.18, r.bottom() - h * 0.12));
            p.rect_filled(body, CornerRadius::same(1), c);
            let shackle_pts = vec![
                pos2(r.left() + w * 0.32, r.top() + h * 0.46),
                pos2(r.left() + w * 0.32, r.top() + h * 0.24),
                pos2(r.center().x, r.top() + h * 0.14),
                pos2(r.right() - w * 0.32, r.top() + h * 0.24),
                pos2(r.right() - w * 0.32, r.top() + h * 0.46),
            ];
            let stroke_w = (w.min(h) * 0.12).max(1.0);
            p.add(Shape::line(shackle_pts, Stroke::new(stroke_w, c)));
        }
        "pin" => {
            pin_icon(p, r, true, c);
        }
        _ => {}
    }
}

/// Paints a thumbtack pin glyph inside `r`, upright and solid when `on` and angled/outlined when off.
pub fn pin_icon(p: &Painter, r: Rect, on: bool, col: Color32) {
    if !r.is_finite() || !r.is_positive() {
        return;
    }
    let side = r.width().min(r.height());
    let mid = r.center();
    let stroke_w = (side * 0.12).max(1.0);

    if on {
        let head = vec![
            pos2(mid.x - side * 0.24, mid.y - side * 0.34),
            pos2(mid.x + side * 0.24, mid.y - side * 0.34),
            pos2(mid.x + side * 0.18, mid.y - side * 0.04),
            pos2(mid.x + side * 0.32, mid.y + side * 0.08),
            pos2(mid.x - side * 0.32, mid.y + side * 0.08),
            pos2(mid.x - side * 0.18, mid.y - side * 0.04),
        ];
        p.add(Shape::Path(PathShape::convex_polygon(head, col, Stroke::NONE)));
        p.line_segment([pos2(mid.x, mid.y + side * 0.08), pos2(mid.x, mid.y + side * 0.38)], Stroke::new(stroke_w, col));
    } else {
        let top_right = pos2(mid.x + side * 0.22, mid.y - side * 0.22);
        let rim_a = pos2(mid.x - side * 0.06, mid.y - side * 0.16);
        let rim_b = pos2(mid.x + side * 0.16, mid.y + side * 0.06);
        let tip = pos2(mid.x - side * 0.30, mid.y + side * 0.30);
        p.add(Shape::Path(PathShape::closed_line(vec![top_right, rim_b, rim_a], Stroke::new(stroke_w, col))));
        p.line_segment([pos2(mid.x + side * 0.02, mid.y - side * 0.02), tip], Stroke::new(stroke_w, col));
    }
}

/// Paints a compact breadcrumb chevron centered at `c`.
pub fn breadcrumb(p: &Painter, c: Pos2, col: Color32) {
    if !c.is_finite() {
        return;
    }
    let pts = vec![pos2(c.x - 2.0, c.y - 3.5), pos2(c.x + 2.0, c.y), pos2(c.x - 2.0, c.y + 3.5)];
    p.add(Shape::line(pts, Stroke::new(1.4, col)));
}

/// Paints a diagonal `×` spanning `r` with stroke `s`.
pub fn cross(p: &Painter, r: Rect, s: Stroke) {
    if !r.is_finite() || !r.is_positive() {
        return;
    }
    p.line_segment([r.left_top(), r.right_bottom()], s);
    p.line_segment([r.right_top(), r.left_bottom()], s);
}

/// Paints Torno's three-tone isometric cube brand mark centered at `c`.
pub fn brand_mark(p: &Painter, c: Pos2) {
    if !c.is_finite() {
        return;
    }
    let [top_col, left_col, right_col] = Tokens::get().logo;
    let r = BRAND_DEFAULT_HEIGHT * 0.5;
    let dx = r * HEX_COS_30;
    let dy = r * 0.5;

    let top = c + vec2(0.0, -r);
    let top_right = c + vec2(dx, -dy);
    let bot_right = c + vec2(dx, dy);
    let bottom = c + vec2(0.0, r);
    let bot_left = c + vec2(-dx, dy);
    let top_left = c + vec2(-dx, -dy);

    p.add(Shape::convex_polygon(vec![top, top_right, c, top_left], top_col, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![top_left, c, bottom, bot_left], left_col, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![c, top_right, bot_right, bottom], right_col, Stroke::NONE));
}

/// Paints Torno's brand mark as a solid single-colour silhouette of `height` points centered at `c`.
pub fn brand_mark_silhouette(p: &Painter, c: Pos2, height: f32, ink: Color32) {
    if !c.is_finite() || !height.is_finite() || height <= 0.0 {
        return;
    }
    let r = height * 0.5;
    let dx = r * HEX_COS_30;
    let dy = r * 0.5;

    let hex = vec![c + vec2(0.0, -r), c + vec2(dx, -dy), c + vec2(dx, dy), c + vec2(0.0, r), c + vec2(-dx, dy), c + vec2(-dx, -dy)];
    p.add(Shape::convex_polygon(hex, ink, Stroke::NONE));
}
