//! The frame of a picture: its proportions, and the guides to compose it in the view.
use crate::metrics::dimension;
use crate::type_face;
use egui::{Align2, Color32, FontId, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::publish_target;

/// The proportions of a picture, to choose.
pub struct AspectTile<'a> {
    pub id: &'a str,
    pub label: &'a str,
    /// Width over height.
    pub aspect: f64,
    pub selected: bool,
}

/// The choices three to a row. Returns the one clicked.
pub fn aspect_grid(ui: &mut Ui, tiles: &[AspectTile<'_>]) -> Option<usize> {
    aspect_grid_with_captions(ui, tiles, &[], 3)
}

/// The choices `columns` to a row, each with its caption under its name.
pub fn aspect_grid_with_captions(ui: &mut Ui, tiles: &[AspectTile<'_>], captions: &[String], columns: usize) -> Option<usize> {
    let count = columns.max(1);
    let mut chosen = None;
    let mut rest = tiles.iter().enumerate().peekable();
    while rest.peek().is_some() {
        ui.columns(count, |columns| {
            for (ui, (index, tile)) in columns.iter_mut().zip(&mut rest) {
                if aspect_tile(ui, tile, captions.get(index)).clicked() {
                    chosen = Some(index);
                }
            }
        });
    }
    chosen
}

fn aspect_tile(ui: &mut Ui, tile: &AspectTile<'_>, caption: Option<&String>) -> Response {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx());
    let under = caption.map_or(0.0, |_| t.font_caption + t.space_8);
    let size = vec2(dimension(ui.available_width()), 2.0 * t.control_height + t.space_8 + under);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (fill, ink) = match (tile.selected, response.hovered()) {
        (true, _) => (accent.soft, accent.ink),
        (false, true) => (t.hover, t.form_ink),
        (false, false) => (if caption.is_some() { Color32::TRANSPARENT } else { t.control_fill }, t.form_ink),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, t.control_radius, fill);

    let room = Rect::from_min_size(rect.min + vec2(t.space_8, t.space_8), vec2(dimension(rect.width() - t.space_16), t.control_height));
    let sheet = fitted(tile.aspect, room);
    let edge = Stroke::new(1.0, if caption.is_some() && !tile.selected { t.form_dim } else { ink });
    painter.rect_stroke(sheet, 0, edge, StrokeKind::Inside);
    if caption.is_some() && sheet.size().min_elem() > t.space_8 {
        // A drawing sheet has a margin line.
        painter.rect_stroke(sheet.shrink(t.space_4), 0, Stroke::new(1.0, t.control_border), StrokeKind::Inside);
    }

    let foot = pos2(rect.center().x, rect.bottom() - t.space_8);
    let font = if caption.is_some() { type_face::semibold(t.font_label) } else { FontId::proportional(t.font_small) };
    painter.text(foot - vec2(0.0, under), Align2::CENTER_BOTTOM, tile.label, font, ink);
    if let Some(caption) = caption {
        painter.text(foot, Align2::CENTER_BOTTOM, caption, FontId::proportional(t.font_caption), t.form_dim);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), tile.selected, tile.label));
    publish_target(tile.id, rect);
    response
}

/// The largest rectangle of these proportions in the middle of `room`.
fn fitted(aspect: f64, room: Rect) -> Rect {
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect as f32 } else { 1.0 };
    let width = room.width().min(room.height() * aspect);
    Rect::from_center_size(room.center(), vec2(width, width / aspect))
}

/// What [`frame_guides`] draws over the picture.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameGuides {
    pub thirds: bool,
    pub safe_area: bool,
    pub centre_mark: bool,
}

/// Shows what of the view the picture takes: the rest darkens. It is only on screen, never in
/// the picture.
pub fn frame_guides(ui: &Ui, viewport: Rect, frame: Rect, guides: FrameGuides) {
    let drawable = |rect: Rect| rect.is_finite() && rect.is_positive();
    if !drawable(viewport) || !drawable(frame) {
        return;
    }
    let t = Tokens::get();
    let painter = ui.painter().with_clip_rect(viewport);
    let (above, rest) = viewport.split_top_bottom_at_y(frame.top());
    let (middle, below) = rest.split_top_bottom_at_y(frame.bottom());
    let (left, _) = middle.split_left_right_at_x(frame.left());
    let (_, right) = middle.split_left_right_at_x(frame.right());
    for outside in [above, below, left, right].into_iter().filter(Rect::is_positive) {
        painter.rect_filled(outside, 0, t.app_bar.gamma_multiply(0.45));
    }
    let strong = Stroke::new(1.0, t.form_ink.gamma_multiply(0.65));
    let faint = Stroke::new(1.0, t.form_ink.gamma_multiply(0.3));
    painter.rect_stroke(frame, 0, strong, StrokeKind::Inside);
    if guides.thirds {
        for part in [1.0 / 3.0, 2.0 / 3.0] {
            let at = frame.lerp_inside(vec2(part, part));
            painter.vline(at.x, frame.y_range(), faint);
            painter.hline(frame.x_range(), at.y, faint);
        }
    }
    if guides.safe_area {
        let safe = frame.scale_from_center(0.9);
        let corners = [safe.left_top(), safe.right_top(), safe.right_bottom(), safe.left_bottom(), safe.left_top()];
        // Longer dashes on a huge frame, so that their number has a limit.
        let dash = t.space_4.max(safe.size().max_elem() / 256.0);
        painter.extend(Shape::dashed_line(&corners, faint, dash, dash));
    }
    if guides.centre_mark {
        let (center, arm) = (frame.center(), t.space_8);
        painter.hline(center.x - arm..=center.x + arm, center.y, strong);
        painter.vline(center.x, center.y - arm..=center.y + arm, strong);
    }
}
