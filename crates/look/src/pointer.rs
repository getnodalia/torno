// SPDX-License-Identifier: MIT OR Apache-2.0
//! On-screen pointer cursor and tag drawn while an automated agent interacts with the workspace.

use egui::epaint::{PathShape, RectShape, TextShape};
use egui::{Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};
use torno_theme::Tokens;

const TAG_LABEL: &str = "Agent";

/// Accent colour assigned to the agent pointer and tag.
pub fn agent() -> Color32 {
    Tokens::get().icons.agent
}

/// Paints the agent pointer arrow anchored with its tip at `p`, accompanied by an `"Agent"` pill.
pub fn paint(painter: &Painter, p: Pos2) {
    if !p.is_finite() {
        return;
    }
    let tokens = Tokens::get();
    let accent = tokens.icons.agent;
    let halo = tokens.icons.marker_halo;

    let arrow =
        vec![p, p + vec2(0.0, 15.0), p + vec2(3.8, 11.4), p + vec2(6.6, 17.0), p + vec2(9.0, 15.8), p + vec2(6.2, 10.4), p + vec2(11.0, 10.2)];
    painter.add(Shape::Path(PathShape::convex_polygon(arrow, accent, Stroke::new(1.25, halo))));

    let font = FontId::proportional(tokens.font_badge);
    let galley = painter.layout_no_wrap(TAG_LABEL.to_owned(), font, tokens.on_accent);
    let pad_x = 6.0;
    let pad_y = 2.0;
    let pill_origin = p + vec2(12.0, 14.0);
    let pill_size = vec2(galley.size().x + pad_x * 2.0, galley.size().y + pad_y * 2.0);
    let pill_rect = Rect::from_min_size(pill_origin, pill_size);

    let radius = CornerRadius::same((pill_size.y * 0.5).clamp(0.0, 127.0) as u8);
    painter.add(Shape::Rect(RectShape::new(pill_rect, radius, accent, Stroke::new(1.0, halo), StrokeKind::Inside)));
    let text_pos = pill_rect.center() - galley.size() * 0.5;
    painter.add(Shape::Text(TextShape::new(text_pos, galley, tokens.on_accent)));
}
