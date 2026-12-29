// SPDX-License-Identifier: MIT OR Apache-2.0
//! One row of a menu.

use std::ops::Range;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Color32, CornerRadius, FontId, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use super::Item;
use crate::container::BackingTooltipExt as _;
use crate::{Icon, dimension, icons, paint_text, style, type_face, widget};

/// Semantic pill style displayed at the trailing edge of a search result row.
#[derive(Clone, Copy)]
pub enum SearchBadge {
    Kind,
    Valid,
    Invalid,
}

/// The width of the column a tick takes at the end of a row that has a picture.
const CHECK_COLUMN: f32 = 24.0;
/// How strongly the picture of a disabled row is drawn.
const DISABLED_PICTURE: f32 = 0.4;
/// The shortcut of the item that is the chosen one.
const CURRENT: &str = "current";

/// One row: picture, label, shortcut.
#[derive(Clone, Copy)]
pub struct MenuItem<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: Icon<'a>,
    pub shortcut: &'a str,
    pub enabled: bool,
    pub highlighted: bool,
    pub checked: Option<bool>,
    pub swatch: Option<Color32>,
    pub danger: bool,
    pub submenu: bool,
}

fn row_height(t: &Tokens) -> f32 {
    t.control_height + 2.0
}

impl<'a> MenuItem<'a> {
    pub fn new(id: &'a str, label: &'a str, icon: impl Into<Icon<'a>>) -> Self {
        Self {
            id,
            label,
            icon: icon.into(),
            shortcut: "",
            enabled: true,
            highlighted: false,
            checked: None,
            swatch: None,
            danger: false,
            submenu: false,
        }
    }

    pub fn from_item(item: &'a Item, lit: bool) -> Self {
        let current = item.shortcut == CURRENT;
        Self {
            shortcut: if current { "" } else { &item.shortcut },
            enabled: item.enabled,
            highlighted: lit,
            checked: current.then_some(true),
            swatch: item.swatch.map(|[r, g, b]| Color32::from_rgb(r, g, b)),
            danger: &*item.icon == "delete",
            submenu: !item.children.is_empty(),
            ..Self::new(&item.id, &item.label, &item.icon)
        }
    }

    /// The room a tick needs of its own at the end of the row: none unless the picture column is
    /// taken.
    pub fn trailing_check_width(icon: Icon<'_>, checkable: bool) -> f32 {
        if checkable && !icon.is_blank() { CHECK_COLUMN } else { 0.0 }
    }

    fn trailing(&self) -> f32 {
        let check = Self::trailing_check_width(self.icon, self.checked.is_some());
        check + if self.submenu { nodalia_theme::size::ICON_SMALL + style::ICON_GAP } else { 0.0 }
    }

    /// The width that shows the whole row.
    fn natural_width(&self, ui: &Ui, t: &Tokens) -> f32 {
        let label = widget::unwrapped(ui, torno_ui_text::tr_label(self.label), egui::FontId::proportional(t.font_label), t.form_ink);
        let keys = widget::unwrapped(ui, self.shortcut, egui::FontId::proportional(t.font_small), t.form_dim);
        let gap = if self.shortcut.is_empty() { 0.0 } else { t.space_24 };
        2.0 * t.space_8 + style::ICON + style::ICON_GAP + label.size().x + gap + keys.size().x + self.trailing()
    }

    pub fn show(&self, ui: &mut Ui) -> Response {
        let t = Tokens::get();
        let available = widget::available(ui);
        let natural = self.natural_width(ui, &t);
        let width = if ui.is_sizing_pass() || available <= 0.0 { natural } else { natural.min(available) };
        let enabled = self.enabled && ui.is_enabled();
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_at_least(vec2(dimension(width), row_height(&t)), sense);
        let shown = torno_ui_text::tr_label(self.label);
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, enabled, shown);
            info.selected = self.checked;
            info
        });
        let response = if enabled { widget::hand(response) } else { response };
        self.paint(ui, rect, &response, 0.0);
        response
    }

    /// Draws the row in `rect`, leaving `trailing` points free at its end.
    pub fn paint(&self, ui: &Ui, rect: Rect, response: &Response, trailing: f32) {
        if ui.is_visible() {
            publish_target(&format!("menu:{}", self.id), rect);
        }
        if !ui.is_rect_visible(rect) {
            return;
        }
        let t = Tokens::get();
        let painter = ui.painter();
        let enabled = self.enabled && ui.is_enabled();
        let lit = self.highlighted || (enabled && (response.hovered() || response.has_focus()));
        let radius: CornerRadius = style::control_radius(&t);
        let fill = if lit { t.selected_bg } else { t.dialog_body };
        if lit {
            painter.rect_filled(rect, radius, fill);
        }
        let ink = if !enabled {
            t.form_dim
        } else if lit {
            widget::readable(&t, fill, t.selected_ink)
        } else if self.danger {
            t.error
        } else {
            t.form_ink
        };
        let side = style::ICON;
        let square = Rect::from_min_size(pos2(rect.left() + t.space_8, rect.center().y - side / 2.0), vec2(side, side));
        let ticked = self.checked == Some(true);
        let tick_in_column = ticked && self.icon.is_blank() && self.swatch.is_none();
        if let Some(swatch) = self.swatch.filter(|_| self.icon.is_blank()) {
            painter.rect_filled(square.shrink(t.space_2), style::control_radius(&t), swatch);
        } else if tick_in_column {
            icons::paint_ink(painter, square, "ndl:check", ink);
        } else if !self.icon.is_blank() {
            let opacity = if enabled { 1.0 } else { DISABLED_PICTURE };
            if self.danger
                && let crate::Icon::Kit(name) = self.icon
            {
                icons::paint_danger(painter, square, name, opacity);
            } else {
                self.icon.paint(painter, square, opacity);
            }
        }
        let mut end = rect.right() - t.space_8 - dimension(trailing);
        let small = nodalia_theme::size::ICON_SMALL;
        let at_end = |right: f32| Rect::from_min_size(pos2(right - small, rect.center().y - small / 2.0), vec2(small, small));
        if self.submenu {
            icons::paint_ink(painter, at_end(end), "ndl:chevron-right", ink);
            end -= small + style::ICON_GAP;
        }
        let check = Self::trailing_check_width(self.icon, self.checked.is_some());
        if check > 0.0 {
            if ticked {
                icons::paint_ink(painter, at_end(end), "ndl:check", ink);
            }
            end -= check;
        }
        let start = square.right() + style::ICON_GAP;
        let room = end - start;
        if room <= 0.0 {
            return;
        }
        let mut label_room = room;
        if !self.shortcut.is_empty() {
            let dim = if lit { ink } else { t.form_dim };
            let keys = widget::line(ui, self.shortcut, egui::FontId::proportional(t.font_small), dim, room / 2.0);
            let cut = keys.elided;
            let width = keys.size().x;
            painter.galley(pos2(end - width, rect.center().y - keys.size().y / 2.0), keys, dim);
            label_room = room - width - style::ICON_GAP;
            if cut {
                response.clone().on_backed_text(self.shortcut);
            }
        }
        if label_room <= 0.0 {
            return;
        }
        let words = widget::line(ui, torno_ui_text::tr_label(self.label), egui::FontId::proportional(t.font_label), ink, label_room);
        painter.galley(pos2(start, rect.center().y - words.size().y / 2.0), words, ink);
    }

    /// Draws a two-line search result row with query highlighting, breadcrumb path, and optional badge or keycap.
    pub fn search_row(&self, ui: &mut Ui, query: &str, path: &str, badge: Option<SearchBadge>) -> Response {
        let t = Tokens::get();
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), t.control_height + t.space_10), sense);
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        if self.enabled && (self.highlighted || response.hovered()) {
            let fill = if self.highlighted { t.selected_bg } else { t.hover };
            painter.rect_filled(rect, t.control_radius, fill);
        }

        let icon_center = pos2(rect.left() + t.space_10 + t.space_8, rect.center().y);
        let icon_rect = Rect::from_center_size(icon_center, vec2(t.space_16, t.space_16));
        let opacity = if self.enabled { 1.0 } else { DISABLED_PICTURE };
        self.icon.paint_plain(&painter, icon_rect, opacity);

        let mut end = pos2(rect.right() - t.space_8, rect.center().y);
        if !self.shortcut.is_empty() {
            let (fill, text_ink, font, pad_x) = match badge {
                Some(SearchBadge::Kind) => (t.dialog_footer, t.form_dim, type_face::semibold(t.font_small), t.space_16),
                Some(SearchBadge::Valid) => (t.form_success_fill, t.form_success, type_face::semibold(t.font_small), t.space_16),
                Some(SearchBadge::Invalid) => (t.form_error_fill, t.form_error, type_face::semibold(t.font_small), t.space_16),
                None => (t.dialog_footer, t.form_dim, FontId::monospace(t.font_small), t.space_10),
            };
            let galley = painter.layout_no_wrap(self.shortcut.to_owned(), font, text_ink);
            let pill_size = galley.size() + vec2(pad_x, t.space_4);
            let pill = Align2::RIGHT_CENTER.anchor_size(end, pill_size);
            painter.rect_filled(pill, t.radius_sm, fill);
            painter.galley(pill.center() - galley.size() / 2.0, galley, text_ink);
            end.x = pill.left() - t.space_10;
        }

        let mut words = rect.shrink2(vec2(0.0, t.space_3));
        words.min.x = icon_rect.right() + t.space_10;
        words.max.x = end.x.max(words.min.x);

        let label_ink = if self.enabled { t.form_ink } else { t.form_dim };
        let job = highlighted_label(self.label, query, label_ink, t.selected_ink, t.font_label, words.width().max(0.0));
        painter.galley(words.min, painter.layout_job(job), label_ink);

        paint_breadcrumb_path(ui, words.with_min_y(rect.center().y + 1.0), path);

        response.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, self.label));
        if ui.is_visible() {
            publish_target(&format!("menu:{}", self.id), rect);
        }
        response
    }
}

/// Case-insensitive Unicode-safe byte range of `query.trim()` within `label`.
pub fn find_query_match(label: &str, query: &str) -> Option<Range<usize>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    let needle: Vec<char> = trimmed.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return None;
    }
    let mut flat: Vec<(char, usize, usize)> = Vec::new();
    for (byte_start, ch) in label.char_indices() {
        let byte_end = byte_start + ch.len_utf8();
        for lower in ch.to_lowercase() {
            flat.push((lower, byte_start, byte_end));
        }
    }
    for window in flat.windows(needle.len()) {
        if window.iter().map(|(c, _, _)| *c).eq(needle.iter().copied())
            && let (Some(&(_, start, _)), Some(&(_, _, end))) = (window.first(), window.last())
        {
            return Some(start..end);
        }
    }
    None
}

fn highlighted_label(label: &str, query: &str, ink: Color32, hit_ink: Color32, font_size: f32, max_width: f32) -> LayoutJob {
    let normal = TextFormat { font_id: FontId::proportional(font_size), color: ink, ..Default::default() };
    let bold = TextFormat { font_id: type_face::bold(font_size), color: hit_ink, ..Default::default() };
    let mut job =
        LayoutJob { wrap: TextWrapping { max_width, max_rows: 1, break_anywhere: true, overflow_character: Some('…') }, ..Default::default() };
    if let Some(hit) = find_query_match(label, query)
        && let (Some(before), Some(matched), Some(after)) = (label.get(..hit.start), label.get(hit.clone()), label.get(hit.end..))
    {
        if !before.is_empty() {
            job.append(before, 0.0, normal.clone());
        }
        job.append(matched, 0.0, bold);
        if !after.is_empty() {
            job.append(after, 0.0, normal);
        }
    } else {
        job.append(label, 0.0, normal);
    }
    job
}

fn paint_breadcrumb_path(ui: &Ui, mut rect: Rect, path: &str) {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_small);
    if let Some((left, right)) = path.split_once('›') {
        let left = left.trim();
        let right = right.trim();
        paint_text(ui, rect, left, font.clone(), t.form_dim, false);
        let tab_width = ui.painter().layout_no_wrap(left.to_owned(), font.clone(), t.form_dim).size().x;
        let mark_x = rect.left() + tab_width + t.space_6;
        let clipped = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        icons::glyphs::breadcrumb(&clipped, pos2(mark_x, rect.center().y), t.form_dim);
        rect.min.x = (mark_x + t.space_6).min(rect.right());
        paint_text(ui, rect, right, font, t.form_dim, false);
    } else {
        paint_text(ui, rect, path, font, t.form_dim, false);
    }
}
