// SPDX-License-Identifier: MIT OR Apache-2.0
//! Camera aspect-ratio tile selectors and viewport composition guide overlays.

use egui::{Color32, FontId, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::publish_target;

use crate::{dash, dimension, style, text, widget};

const MIN_ASPECT: f64 = 0.02;
const MAX_ASPECT: f64 = 50.0;
const MAX_GRID_COLUMNS: usize = 64;
const DEFAULT_GRID_COLUMNS: usize = 3;

/// Descriptor for one selectable aspect-ratio preview tile.
pub struct AspectTile<'a> {
    /// Registry target identifier published for automated inspection.
    pub id: &'a str,
    /// Display label translated before rendering inside the tile.
    pub label: &'a str,
    /// Width-to-height ratio of the preview rectangle.
    pub aspect: f64,
    /// Whether this tile represents the currently chosen ratio.
    pub selected: bool,
}

/// Toggle flags for viewport composition overlays drawn over a camera frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameGuides {
    /// Rule-of-thirds grid lines dividing the frame into nine equal cells.
    pub thirds: bool,
    /// Action/title safe-area dashed inner boundary.
    pub safe_area: bool,
    /// Small central crosshair at the midpoint of the frame.
    pub centre_mark: bool,
}

/// Draws a 3-column grid of aspect-ratio tiles without secondary captions.
///
/// Returns the index of the tile clicked during this frame, if any.
pub fn aspect_grid(ui: &mut Ui, tiles: &[AspectTile<'_>]) -> Option<usize> {
    render_aspect_grid(ui, tiles, None, DEFAULT_GRID_COLUMNS)
}

/// Draws a configurable grid of aspect-ratio tiles with optional captions along the bottom edge.
///
/// Returns the index of the tile clicked during this frame, if any.
pub fn aspect_grid_with_captions(ui: &mut Ui, tiles: &[AspectTile<'_>], captions: &[String], columns: usize) -> Option<usize> {
    render_aspect_grid(ui, tiles, Some(captions), columns)
}

fn render_aspect_grid(ui: &mut Ui, tiles: &[AspectTile<'_>], captions: Option<&[String]>, columns: usize) -> Option<usize> {
    let tokens = Tokens::get();
    let cols = columns.clamp(1, MAX_GRID_COLUMNS);
    let gutter = tokens.space_2 * 2.0;
    let available = dimension(ui.available_width());
    let total_gutters = gutter * (cols.saturating_sub(1) as f32);
    let cell_width = dimension((available - total_gutters) / cols as f32);
    let caption_band = tokens.font_caption + tokens.space_8;
    let extra_height = if captions.is_some() { caption_band } else { 0.0 };
    let cell_height = 2.0 * tokens.control_height + tokens.space_8 + extra_height;
    let cell_size = vec2(cell_width, cell_height);

    let mut chosen = None;
    let mut index = 0usize;
    while index < tiles.len() {
        let row_end = (index + cols).min(tiles.len());
        let Some(row_slice) = tiles.get(index..row_end) else {
            break;
        };
        ui.horizontal(|row_ui| {
            row_ui.spacing_mut().item_spacing.x = gutter;
            for (offset, tile) in row_slice.iter().enumerate() {
                let tile_idx = index + offset;
                let caption_text = captions.map(|list| list.get(tile_idx).map_or("", String::as_str));
                if draw_aspect_tile(row_ui, tile, caption_text, cell_size, caption_band, &tokens) {
                    chosen = Some(tile_idx);
                }
            }
        });
        index = row_end;
    }
    chosen
}

fn draw_aspect_tile(ui: &mut Ui, tile: &AspectTile<'_>, caption: Option<&str>, size: egui::Vec2, caption_band: f32, tokens: &Tokens) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = widget::hand(response);
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), tile.selected, tile.label));
    publish_target(tile.id, rect);

    if ui.is_rect_visible(rect) {
        let accent = TabAccent::current(ui.ctx());
        let (bg, ink) = if tile.selected {
            (accent.soft, accent.ink)
        } else if response.hovered() {
            (tokens.hover, tokens.form_ink)
        } else {
            let idle_bg = if caption.is_some() { Color32::TRANSPARENT } else { tokens.control_fill };
            (idle_bg, tokens.form_dim)
        };

        let radius = style::control_radius(tokens);
        let painter = ui.painter();
        painter.rect_filled(rect, radius, bg);
        widget::focus_ring(painter, rect, radius, &response, tokens);

        let reserved_bottom = if caption.is_some() { caption_band * 2.0 } else { caption_band };
        let inset = tokens.space_6;
        let preview_bounds = Rect::from_min_max(
            pos2(rect.left() + inset, rect.top() + inset),
            pos2((rect.right() - inset).max(rect.left() + inset), (rect.bottom() - reserved_bottom).max(rect.top() + inset)),
        );
        let preview = fit_aspect_rect(preview_bounds, tile.aspect);
        if preview.is_positive() {
            painter.rect_stroke(preview, 0.0, Stroke::new(style::LINE, ink), StrokeKind::Inside);
            if caption.is_some() {
                let inner = preview.shrink(tokens.space_3);
                if inner.is_positive() {
                    painter.rect_stroke(inner, 0.0, Stroke::new(style::LINE, ink.gamma_multiply(style::GUIDE)), StrokeKind::Inside);
                }
            }
        }

        let label_top = if caption.is_some() { rect.bottom() - caption_band * 2.0 } else { rect.bottom() - caption_band };
        let label_rect = Rect::from_min_max(pos2(rect.left(), label_top), pos2(rect.right(), label_top + caption_band));
        let clipped_label = label_rect.intersect(ui.clip_rect());
        if clipped_label.is_positive() {
            let translated = torno_ui_text::tr_label(tile.label);
            let galley = widget::line(ui, translated, FontId::proportional(tokens.font_caption), ink, dimension(rect.width() - tokens.space_4));
            let label_painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            widget::paint_centred(&label_painter, label_rect, galley, ink);
        }

        if let Some(words) = caption {
            let caption_rect = Rect::from_min_max(pos2(rect.left(), rect.bottom() - caption_band), rect.max);
            text::paint_text(ui, caption_rect, words, FontId::proportional(tokens.font_caption), tokens.form_dim, true);
        }
    }

    response.clicked()
}

fn fit_aspect_rect(bounds: Rect, raw_aspect: f64) -> Rect {
    let width = dimension(bounds.width());
    let height = dimension(bounds.height());
    if width <= 0.0 || height <= 0.0 {
        return Rect::NOTHING;
    }
    let ratio = if raw_aspect.is_finite() && raw_aspect > 0.0 { raw_aspect.clamp(MIN_ASPECT, MAX_ASPECT) as f32 } else { 1.0 };
    let (fit_w, fit_h) = if width / height > ratio { (height * ratio, height) } else { (width, width / ratio) };
    Rect::from_center_size(bounds.center(), vec2(dimension(fit_w), dimension(fit_h)))
}

/// Paints letterbox masking, a frame border, and requested composition guides inside `viewport`.
pub fn frame_guides(ui: &Ui, viewport: Rect, frame: Rect, guides: FrameGuides) {
    if !viewport.is_finite() || !viewport.is_positive() || !frame.is_finite() || !frame.is_positive() {
        return;
    }
    let clip = viewport.intersect(ui.clip_rect());
    if !clip.is_positive() {
        return;
    }

    let tokens = Tokens::get();
    let painter = ui.painter().with_clip_rect(clip);
    let mask_fill = tokens.app_bar.gamma_multiply(style::LETTERBOX);
    paint_letterbox(&painter, viewport, frame, mask_fill);

    let border_stroke = Stroke::new(style::LINE, tokens.form_ink.gamma_multiply(style::FRAME_EDGE));
    painter.rect_stroke(frame, 0.0, border_stroke, StrokeKind::Outside);

    let guide_stroke = Stroke::new(style::LINE, tokens.form_ink.gamma_multiply(style::GUIDE));
    if guides.thirds {
        paint_thirds(&painter, frame, guide_stroke);
    }
    if guides.safe_area {
        paint_safe_area(&painter, frame, clip, guide_stroke, tokens.space_4);
    }
    if guides.centre_mark {
        paint_centre_mark(&painter, frame, guide_stroke, tokens.space_8);
    }
}

fn paint_letterbox(painter: &egui::Painter, viewport: Rect, frame: Rect, fill: Color32) {
    let visible_frame = frame.intersect(viewport);
    if !visible_frame.is_positive() {
        painter.rect_filled(viewport, 0.0, fill);
        return;
    }
    let strips = [
        Rect::from_min_max(viewport.min, pos2(viewport.max.x, visible_frame.min.y)),
        Rect::from_min_max(pos2(viewport.min.x, visible_frame.max.y), viewport.max),
        Rect::from_min_max(pos2(viewport.min.x, visible_frame.min.y), pos2(visible_frame.min.x, visible_frame.max.y)),
        Rect::from_min_max(pos2(visible_frame.max.x, visible_frame.min.y), pos2(viewport.max.x, visible_frame.max.y)),
    ];
    for strip in strips {
        if strip.is_positive() {
            painter.rect_filled(strip, 0.0, fill);
        }
    }
}

fn paint_thirds(painter: &egui::Painter, frame: Rect, stroke: Stroke) {
    for fraction in [1.0_f32 / 3.0, 2.0_f32 / 3.0] {
        let x = frame.left() + frame.width() * fraction;
        let y = frame.top() + frame.height() * fraction;
        painter.line_segment([pos2(x, frame.top()), pos2(x, frame.bottom())], stroke);
        painter.line_segment([pos2(frame.left(), y), pos2(frame.right(), y)], stroke);
    }
}

fn paint_safe_area(painter: &egui::Painter, frame: Rect, clip: Rect, stroke: Stroke, min_dash: f32) {
    let safe = Rect::from_center_size(frame.center(), frame.size() * style::SAFE_AREA);
    if !safe.is_positive() {
        return;
    }
    let dash_len = min_dash.max(frame.width().max(frame.height()) / 256.0);
    let outline = [safe.left_top(), safe.right_top(), safe.right_bottom(), safe.left_bottom(), safe.left_top()];
    painter.extend(dash::dashed_line(&outline, clip, stroke, dash_len, dash_len));
}

fn paint_centre_mark(painter: &egui::Painter, frame: Rect, stroke: Stroke, arm: f32) {
    let mid: Pos2 = frame.center();
    painter.line_segment([pos2(mid.x - arm, mid.y), pos2(mid.x + arm, mid.y)], stroke);
    painter.line_segment([pos2(mid.x, mid.y - arm), pos2(mid.x, mid.y + arm)], stroke);
}
