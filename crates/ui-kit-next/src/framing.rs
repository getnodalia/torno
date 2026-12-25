// SPDX-License-Identifier: MIT OR Apache-2.0
//! Choosing a picture's shape, and the guides of its frame.

use egui::{Align2, CursorIcon, FontId, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::publish_target;

use crate::{dash, dimension, style, text};

pub struct AspectTile<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub aspect: f64,
    pub selected: bool,
}

/// Three columns of shapes; returns the one clicked.
pub fn aspect_grid(ui: &mut Ui, tiles: &[AspectTile<'_>]) -> Option<usize> {
    grid(ui, tiles, None, 3)
}

pub fn aspect_grid_with_captions(ui: &mut Ui, tiles: &[AspectTile<'_>], captions: &[String], columns: usize) -> Option<usize> {
    grid(ui, tiles, Some(captions), columns)
}

fn grid(ui: &mut Ui, tiles: &[AspectTile<'_>], captions: Option<&[String]>, columns: usize) -> Option<usize> {
    let t = Tokens::get();
    let columns = columns.clamp(1, 64);
    let gap = t.space_2 * 2.0;
    let width = dimension((dimension(ui.available_width()) - gap * (columns - 1) as f32) / columns as f32);
    let caption = if captions.is_some() { caption_height(&t) } else { 0.0 };
    let size = vec2(width, 2.0 * t.control_height + t.space_8 + caption);
    let mut picked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for (row, chunk) in tiles.chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                for (column, tile) in chunk.iter().enumerate() {
                    let index = row * columns + column;
                    let words = captions.map(|c| c.get(index).map_or("", String::as_str));
                    if draw_tile(ui, tile, size, words).clicked() {
                        picked = Some(index);
                    }
                }
            });
        }
    });
    picked
}

fn draw_tile(ui: &mut Ui, tile: &AspectTile<'_>, size: Vec2, caption: Option<&str>) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, tile.selected, tile.label));
    publish_target(tile.id, rect);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let accent = TabAccent::current(ui.ctx());
    let (fill, ink) = if tile.selected {
        (accent.soft, accent.ink)
    } else if response.hovered() {
        (t.hover, t.form_ink)
    } else {
        (if caption.is_some() { egui::Color32::TRANSPARENT } else { t.control_fill }, t.form_dim)
    };
    let radius = style::control_radius(&t);
    ui.painter().rect_filled(rect, radius, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, radius, style::focus_ring(&t), StrokeKind::Inside);
    }
    let text_height = caption_height(&t);
    let mut body = rect.shrink(t.space_6);
    let lines = if caption.is_some() { 2.0 } else { 1.0 };
    body.max.y = (body.max.y - text_height * lines).max(body.min.y);
    let sheet = sheet(body, tile.aspect);
    ui.painter().rect_stroke(sheet, style::LINE, Stroke::new(style::LINE, ink), StrokeKind::Inside);
    if caption.is_some() {
        ui.painter().rect_stroke(sheet.shrink(t.space_3), 0.0, Stroke::new(style::LINE, ink.gamma_multiply(style::GUIDE)), StrokeKind::Inside);
    }
    let label_at = pos2(rect.center().x, body.bottom() + text_height / 2.0);
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(
        label_at,
        Align2::CENTER_CENTER,
        torno_ui_text::tr_label(tile.label),
        FontId::proportional(t.font_caption),
        ink,
    );
    if let Some(words) = caption {
        let line = Rect::from_min_max(pos2(rect.left(), rect.bottom() - caption_height(&t)), rect.max);
        text::paint_text(ui, line, words, FontId::proportional(t.font_caption), t.form_dim, true);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn caption_height(t: &Tokens) -> f32 {
    t.font_caption + t.space_8
}

/// The biggest rect of the given shape inside `room`.
fn sheet(room: Rect, aspect: f64) -> Rect {
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect.clamp(0.02, 50.0) as f32 } else { 1.0 };
    let width = dimension(room.width()).min(dimension(room.height()) * aspect);
    Rect::from_center_size(room.center(), vec2(width, width / aspect))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameGuides {
    pub thirds: bool,
    pub safe_area: bool,
    pub centre_mark: bool,
}

/// Darkens what is outside the frame and draws the guides over it.
pub fn frame_guides(ui: &Ui, viewport: Rect, frame: Rect, guides: FrameGuides) {
    let usable = |r: Rect| r.is_finite() && r.is_positive();
    if !usable(viewport) || !usable(frame) {
        return;
    }
    let t = Tokens::get();
    let painter = ui.painter().with_clip_rect(viewport.intersect(ui.clip_rect()));
    let shade = t.app_bar.gamma_multiply(style::LETTERBOX);
    let inner = frame.intersect(viewport);
    let outside = [
        Rect::from_min_max(viewport.min, pos2(viewport.right(), inner.top())),
        Rect::from_min_max(pos2(viewport.left(), inner.bottom()), viewport.max),
        Rect::from_min_max(pos2(viewport.left(), inner.top()), pos2(inner.left(), inner.bottom())),
        Rect::from_min_max(pos2(inner.right(), inner.top()), pos2(viewport.right(), inner.bottom())),
    ];
    for part in outside.into_iter().filter(|r| r.is_positive()) {
        painter.rect_filled(part, 0.0, shade);
    }
    painter.rect_stroke(frame, 0.0, Stroke::new(style::LINE, t.form_ink.gamma_multiply(style::FRAME_EDGE)), StrokeKind::Outside);
    let guide = Stroke::new(style::LINE, t.form_ink.gamma_multiply(style::GUIDE));
    if guides.thirds {
        for step in [1.0 / 3.0, 2.0 / 3.0] {
            painter.vline(frame.left() + frame.width() * step, frame.y_range(), guide);
            painter.hline(frame.x_range(), frame.top() + frame.height() * step, guide);
        }
    }
    if guides.safe_area {
        let safe = Rect::from_center_size(frame.center(), frame.size() * style::SAFE_AREA);
        let dash = t.space_4.max(frame.width().max(frame.height()) / 256.0);
        let corners = [safe.left_top(), safe.right_top(), safe.right_bottom(), safe.left_bottom(), safe.left_top()];
        painter.extend(dash::dashed_line(&corners, painter.clip_rect(), guide, dash, dash));
    }
    if guides.centre_mark {
        let c = frame.center();
        painter.hline((c.x - t.space_8)..=(c.x + t.space_8), c.y, guide);
        painter.vline(c.x, (c.y - t.space_8)..=(c.y + t.space_8), guide);
    }
}
