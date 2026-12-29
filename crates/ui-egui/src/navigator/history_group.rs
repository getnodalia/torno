// SPDX-License-Identifier: MIT OR Apache-2.0
//! Grouped history chips, nested tray backdrops, and breadcrumb separators for the timeline bar.

use std::sync::Arc;

use egui::epaint::Shape;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, FontId, Galley, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use nodalia_theme::engineering::{layout, size};
use torno_theme::TabAccent;

use crate::ink::Ink;

/// Height of history chips and side length of a single step chip.
pub const HISTORY_CHIP: f32 = 28.0;
/// Top offset of chips inside the history bar, leaving space for the progress rail below.
pub const HISTORY_CHIP_TOP: f32 = 3.0;
/// Side length of the disclosure arrow hit well at the trailing end of a group chip.
pub const GROUP_ARROW_WELL: f32 = 20.0;
/// Maximum display width of a group chip's title before truncation.
pub const NAME_MAX: f32 = 96.0;
/// Opacity multiplier applied to rolled-back or suppressed history entries.
pub const DIM_OPACITY: f32 = 0.42;
/// Horizontal extension a group tray adds before its opening chip and after its final step.
pub const HISTORY_TRAY_PAD: f32 = 4.0;

const OUTER_PAD: f32 = 4.0;
const PART_GAP: f32 = 5.0;
const ICON_SIDE: f32 = 20.0;
const BADGE_SIDE: f32 = 11.0;

/// Builds the background tray shape enclosing an expanded history group at nesting `depth`.
pub fn history_tray(left: f32, right: f32, chip_top: f32, depth: usize, accent: TabAccent) -> Shape {
    let reach = (2.0 - depth as f32).max(0.0);
    let bounds = Rect::from_min_max(pos2(left, chip_top - reach), pos2(right.max(left), chip_top + HISTORY_CHIP + reach));
    let fill = if depth.is_multiple_of(2) { accent.soft } else { Ink::get().timeline };
    Shape::rect_filled(bounds, layout::ROW_RADIUS + reach, fill)
}

/// Paints a closed breadcrumb separator chevron starting at left-middle point `at`
/// and returns the advancing x coordinate.
pub fn history_crumb_arrow(p: &Painter, at: Pos2) -> f32 {
    let ink = Ink::get();
    let span = ink.form_section_icon_size;
    torno_ui_kit::disclosure(p, at + vec2(span / 2.0, 0.0), false, ink.text_dim);
    at.x + span
}

fn single_line(p: &Painter, text: &str, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job =
        LayoutJob::single_section(text.to_owned(), TextFormat { font_id: FontId::proportional(size::CAPTION), color, ..Default::default() });
    job.wrap = TextWrapping::truncate_at_width(max_width);
    p.layout_job(job)
}

/// Visual descriptor for a foldable group chip in the timeline strip.
pub struct HistoryGroupChip<'a> {
    pub icon: &'a str,
    pub name: &'a str,
    pub count: usize,
    pub open: bool,
    pub selected: bool,
    pub hovered: bool,
    pub dim: bool,
    pub error: bool,
    pub warning: bool,
    pub accent: TabAccent,
}

impl HistoryGroupChip<'_> {
    /// Measures the chip's item count caption.
    pub fn count_text(&self, p: &Painter) -> Arc<Galley> {
        let ink = Ink::get();
        let color = if self.name.is_empty() { ink.text } else { ink.text_dim };
        single_line(p, &self.count.to_string(), color, f32::INFINITY)
    }

    /// Computes the chip's intrinsic size for layout allocation.
    pub fn size(&self, p: &Painter) -> Vec2 {
        let ink = Ink::get();
        let title_span = if self.name.is_empty() { 0.0 } else { single_line(p, self.name, ink.text, NAME_MAX).size().x + PART_GAP };
        let count_width = self.count_text(p).size().x;
        let total_w = OUTER_PAD + ICON_SIDE + PART_GAP + title_span + count_width + PART_GAP + GROUP_ARROW_WELL + OUTER_PAD;
        vec2(total_w, HISTORY_CHIP)
    }

    /// Returns the square well bounding the trailing disclosure arrow inside `rect`.
    pub fn well(rect: Rect) -> Rect {
        let center = pos2(rect.right() - OUTER_PAD - GROUP_ARROW_WELL / 2.0, rect.center().y);
        Rect::from_center_size(center, Vec2::splat(GROUP_ARROW_WELL))
    }

    /// Returns true when `pointer` sits over the trailing disclosure arrow target.
    pub fn on_arrow(rect: Rect, pointer: Option<Pos2>) -> bool {
        pointer.is_some_and(|pt| pt.x >= Self::well(rect).left() - 2.0)
    }

    /// Paints the group chip into `rect` with optional pointer hover state.
    pub fn paint(&self, painter: &Painter, rect: Rect, pointer: Option<Pos2>) {
        let ink = Ink::get();
        let mut p = painter.clone();
        if self.dim {
            p.multiply_opacity(DIM_OPACITY);
        }

        let lit = self.open || self.selected;
        let (fill, stroke) = if self.error {
            (ink.form_error_fill, Stroke::new(1.0, ink.form_error))
        } else if lit {
            (self.accent.soft, Stroke::NONE)
        } else if self.hovered || pointer.is_some() {
            (ink.hover, Stroke::NONE)
        } else {
            (ink.timeline_item, Stroke::NONE)
        };
        p.rect(rect, layout::ROW_RADIUS, fill, stroke, StrokeKind::Inside);

        let icon_rect = Rect::from_min_size(pos2(rect.left() + OUTER_PAD, rect.center().y - ICON_SIDE / 2.0), Vec2::splat(ICON_SIDE));
        torno_ui_kit::icons::paint_icon(&p, icon_rect, self.icon, 1.0);

        if self.error || self.warning {
            let mark = if self.error { "error" } else { "warning" };
            let badge_rect = Rect::from_min_size(pos2(icon_rect.right() - 6.0, rect.top()), Vec2::splat(BADGE_SIDE));
            torno_ui_kit::icons::paint_icon(&p, badge_rect, mark, 1.0);
        }

        let mut cursor_x = icon_rect.right() + PART_GAP;
        let draw_label = |galley: Arc<Galley>, x: &mut f32| {
            let pos = pos2(*x, rect.center().y - galley.size().y / 2.0);
            *x += galley.size().x + PART_GAP;
            if lit {
                p.galley_with_override_text_color(pos, galley, self.accent.ink);
            } else {
                p.galley(pos, galley, ink.text);
            }
        };

        if !self.name.is_empty() {
            draw_label(single_line(&p, self.name, ink.text, NAME_MAX), &mut cursor_x);
        }
        draw_label(self.count_text(&p), &mut cursor_x);

        let well = Self::well(rect);
        let arrow_hot = Self::on_arrow(rect, pointer);
        if arrow_hot {
            let well_fill = if lit { self.accent.color.gamma_multiply(0.25) } else { ink.nav_press };
            p.rect_filled(well, (layout::ROW_RADIUS - 2.0).max(0.0), well_fill);
        }
        let arrow_ink = if lit {
            self.accent.ink
        } else if arrow_hot {
            ink.text
        } else {
            ink.text_dim
        };
        torno_ui_kit::disclosure(&p, well.center(), self.open, arrow_ink);
    }
}
