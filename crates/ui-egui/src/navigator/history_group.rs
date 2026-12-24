// SPDX-License-Identifier: MIT OR Apache-2.0
//! Several steps behind one chip of the History bar: a folder, the joints, the features of one
//! component. The chip has an icon, a name, how many steps it holds and an arrow. Open, its steps
//! follow it in a tray, a tinted ground from the chip to its last step.
use crate::ink::Ink;
use egui::{Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use nodalia_theme::engineering::{layout, size};
use torno_theme::TabAccent;
use torno_ui_kit::icons;

/// The height of the bar's chips, and the side of a step's.
pub const HISTORY_CHIP: f32 = 28.0;
/// How far the chips sit below the top of the bar: the rail runs under them.
pub const HISTORY_CHIP_TOP: f32 = 3.0;
/// The arrow's square at the chip's end.
pub const GROUP_ARROW_WELL: f32 = 20.0;
/// A longer name is cut here; the tooltip has it whole.
pub const NAME_MAX: f32 = 96.0;
/// What a step after the marker keeps of its strength.
pub const DIM_OPACITY: f32 = 0.42;
/// How far a tray reaches past its chip and its last step.
pub const HISTORY_TRAY_PAD: f32 = 4.0;
/// The space between two parts of a chip.
const GAP: f32 = 5.0;
const ICON: f32 = 20.0;

/// The ground behind an open group, from `left` to `right`, under chips whose tops are at
/// `chip_top`. A tray inside another (`depth`) is the bar's colour again, and a little lower, so
/// the levels alternate.
pub fn history_tray(left: f32, right: f32, chip_top: f32, depth: usize, accent: TabAccent) -> egui::Shape {
    let reach = (2.0 - depth as f32).max(0.0);
    let rect = Rect::from_min_max(pos2(left, chip_top - reach), pos2(right.max(left), chip_top + HISTORY_CHIP + reach));
    let fill = if depth.is_multiple_of(2) { accent.soft } else { Ink::get().timeline };
    egui::Shape::rect_filled(rect, layout::ROW_RADIUS + reach, fill)
}

/// The arrow between two parts of the path over the bar, from `at` (its left middle). Returns
/// where it ends.
pub fn history_crumb_arrow(p: &Painter, at: Pos2) -> f32 {
    let width = Ink::get().form_section_icon_size;
    torno_ui_kit::disclosure(p, at + vec2(width / 2.0, 0.0), false, Ink::get().text_dim);
    at.x + width
}

pub struct HistoryGroupChip<'a> {
    pub icon: &'a str,
    /// Shown before the count; empty for none.
    pub name: &'a str,
    pub count: usize,
    /// Its steps are shown after it.
    pub open: bool,
    /// Something in the folded group is selected.
    pub selected: bool,
    /// Something in it is under the pointer elsewhere (in the 3D view).
    pub hovered: bool,
    /// All of it is after the marker.
    pub dim: bool,
    pub error: bool,
    pub warning: bool,
    pub accent: TabAccent,
}

impl HistoryGroupChip<'_> {
    fn text(p: &Painter, text: String, max: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
        let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(size::CAPTION), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max);
        p.layout_job(job)
    }

    fn name_text(&self, p: &Painter) -> Option<std::sync::Arc<egui::Galley>> {
        (!self.name.is_empty()).then(|| Self::text(p, self.name.to_owned(), NAME_MAX, Ink::get().text))
    }

    pub fn count_text(&self, p: &Painter) -> std::sync::Arc<egui::Galley> {
        let ink = Ink::get();
        Self::text(p, self.count.to_string(), f32::INFINITY, if self.name.is_empty() { ink.text } else { ink.text_dim })
    }

    pub fn size(&self, p: &Painter) -> Vec2 {
        let name = self.name_text(p).map_or(0.0, |name| name.size().x + GAP);
        vec2(4.0 + ICON + GAP + name + self.count_text(p).size().x + GAP + GROUP_ARROW_WELL + 4.0, HISTORY_CHIP)
    }

    /// The arrow's square in a chip drawn at `rect`.
    pub fn well(rect: Rect) -> Rect {
        Rect::from_center_size(pos2(rect.right() - 4.0 - GROUP_ARROW_WELL / 2.0, rect.center().y), Vec2::splat(GROUP_ARROW_WELL))
    }

    /// Whether `pointer` is on the arrow.
    pub fn on_arrow(rect: Rect, pointer: Option<Pos2>) -> bool {
        pointer.is_some_and(|p| p.x >= Self::well(rect).left() - 2.0)
    }

    /// Paints the chip at `rect`; `pointer` is where the pointer is while it is over the chip.
    pub fn paint(&self, painter: &Painter, rect: Rect, pointer: Option<Pos2>) {
        let ink = Ink::get();
        let mut p = painter.clone();
        if self.dim {
            p.multiply_opacity(DIM_OPACITY);
        }
        // Closed it stands for several steps, so unlike a step it keeps a ground at rest.
        let (fill, edge) = if self.error {
            (ink.form_error_fill, Stroke::new(1.0, ink.form_error))
        } else if self.open || self.selected {
            (self.accent.soft, Stroke::NONE)
        } else if self.hovered || pointer.is_some() {
            (ink.hover, Stroke::NONE)
        } else {
            (ink.timeline_item, Stroke::NONE)
        };
        p.rect(rect, layout::ROW_RADIUS, fill, edge, egui::StrokeKind::Inside);
        let middle = rect.center().y;
        let icon = Rect::from_min_size(pos2(rect.left() + 4.0, middle - ICON / 2.0), Vec2::splat(ICON));
        icons::paint_icon(&p, icon, self.icon, 1.0);
        if self.error || self.warning {
            let at = Rect::from_min_size(pos2(icon.right() - 6.0, rect.top()), Vec2::splat(11.0));
            icons::paint_icon(&p, at, if self.error { "error" } else { "warning" }, 1.0);
        }
        let lit = self.open || self.selected;
        let mut x = icon.right() + GAP;
        for text in self.name_text(&p).into_iter().chain([self.count_text(&p)]) {
            let (at, width) = (pos2(x, middle - text.size().y / 2.0), text.size().x);
            if lit {
                p.galley_with_override_text_color(at, text, self.accent.ink);
            } else {
                p.galley(at, text, ink.text);
            }
            x += width + GAP;
        }
        let well = Self::well(rect);
        let on_arrow = Self::on_arrow(rect, pointer);
        if on_arrow {
            p.rect_filled(well, layout::ROW_RADIUS - 2.0, if lit { self.accent.color.gamma_multiply(0.25) } else { ink.nav_press });
        }
        let arrow = match (lit, on_arrow) {
            (true, _) => self.accent.ink,
            (false, true) => ink.text,
            (false, false) => ink.text_dim,
        };
        torno_ui_kit::disclosure(&p, well.center(), self.open, arrow);
    }
}
