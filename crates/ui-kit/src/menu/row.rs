//! A menu's row.
use super::{Item, chevron};
use crate::{BackingTooltipExt as _, Icon, checks::paint_check_glyph, icons};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, CursorIcon, FontId, Galley, Painter, Rect, Response, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};
use std::sync::Arc;
use torno_theme::Tokens;
use torno_ui_text::tr_label;

/// The shortcut at the right may not take more than this part of the row: beside a file name as
/// long as the row, the label would have no room.
const NOTE_SHARE: f32 = 0.5;

pub struct MenuItem<'a> {
    /// Published as `menu:<id>`.
    pub id: &'a str,
    pub label: &'a str,
    pub icon: Icon<'a>,
    pub shortcut: &'a str,
    pub enabled: bool,
    /// Drawn as if pointed at.
    pub highlighted: bool,
    /// `Some` for a row that can be ticked. The tick takes the icon's place, or goes to the right
    /// of the row when there is an icon.
    pub checked: Option<bool>,
    /// A colour of the document's, shown where the icon would be.
    pub swatch: Option<Color32>,
    /// It deletes something.
    pub danger: bool,
    /// It opens a flyout.
    pub submenu: bool,
}

impl<'a> MenuItem<'a> {
    pub fn new(id: &'a str, label: &'a str, icon: impl Into<Icon<'a>>) -> Self {
        MenuItem {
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

    /// The row of a host's item.
    pub fn from_item(item: &'a Item, lit: bool) -> Self {
        let in_use = item.shortcut == "current";
        MenuItem {
            shortcut: if in_use { "" } else { &item.shortcut },
            checked: in_use.then_some(true),
            enabled: item.enabled,
            highlighted: lit,
            swatch: item.swatch.map(|[r, g, b]| Color32::from_rgb(r, g, b)),
            danger: item.icon == "delete",
            submenu: !item.children.is_empty(),
            ..MenuItem::new(&item.id, &item.label, item.icon.as_icon())
        }
    }

    /// The room at the right of a row for a tick that cannot go where the icon is.
    pub fn trailing_check_width(icon: Icon<'_>, checkable: bool) -> f32 {
        if checkable && !icon.is_blank() { 24.0 } else { 0.0 }
    }

    pub fn show(&self, ui: &mut Ui) -> Response {
        let height = lead_width();
        // A popup being measured asks for what its rows need. Were they to ask for all there is,
        // it would open too wide, over the row or button that opened it.
        let width = if ui.is_sizing_pass() { self.wanted(ui.painter()).min(ui.available_width()) } else { ui.available_width() };
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
        self.paint(ui, rect, &response, 0.0);
        response
    }

    fn wanted(&self, painter: &Painter) -> f32 {
        let t = Tokens::get();
        let measure = |text: &str, font| painter.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER).size().x;
        let words = measure(tr_label(self.label), FontId::proportional(t.font_label)) + measure(self.shortcut, FontId::monospace(t.font_small));
        let marks = Self::trailing_check_width(self.icon, self.checked.is_some()) + if self.submenu { 16.0 } else { 0.0 };
        lead_width() + words + marks + 24.0
    }

    /// Draws the row in `rect` for a caller that made its own `response`, leaving `trailing`
    /// points at the right for something of the caller's.
    pub fn paint(&self, ui: &Ui, rect: Rect, response: &Response, trailing: f32) {
        let t = Tokens::get();
        let label = tr_label(self.label);
        let usable = self.enabled && ui.is_enabled();
        let lit = usable && (self.highlighted || response.hovered() || response.has_focus());
        let ink = |rest| {
            if self.danger {
                t.form_error
            } else if lit {
                t.form_primary
            } else {
                rest
            }
        };
        let mut painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if !usable {
            painter.multiply_opacity(0.4);
        }
        if lit {
            painter.rect_filled(rect, t.control_radius, t.accent_soft);
        }
        let middle = rect.center().y;
        let lead = Rect::from_center_size(pos2(rect.left() + t.control_height / 2.0, middle), Vec2::splat(16.0));
        self.paint_lead(&painter, lead, lit, ink(t.form_dim));

        // From here the row is filled from its right end, and the label takes what is left.
        let mut end = rect.right() - t.space_8 - trailing;
        if self.submenu {
            chevron(&painter, pos2(end - 4.0, middle), vec2(t.space_4, t.space_8), true, Stroke::new(1.0, ink(t.form_dim)));
            end -= 16.0;
        }
        let tick = Self::trailing_check_width(self.icon, self.checked.is_some());
        if tick > 0.0 && self.checked == Some(true) {
            paint_check_glyph(&painter, Rect::from_center_size(pos2(end - 8.0, middle), lead.size()), false, t.form_primary);
        }
        end -= tick;
        if !self.shortcut.is_empty() {
            let whole = tr_label(self.shortcut);
            let note = one_line(&painter, whole, FontId::monospace(t.font_small), ink(t.form_dim), rect.width() * NOTE_SHARE);
            end -= note.size().x;
            painter.galley(pos2(end, middle - note.size().y / 2.0), note.clone(), Color32::PLACEHOLDER);
            end -= t.space_8;
            // Two files can differ only in what was cut.
            if note.elided && usable {
                response.clone().backing_on_hover_text(whole.to_string());
            }
        }
        let start = rect.left() + lead_width();
        let words = one_line(&painter, label, FontId::proportional(t.font_label), ink(t.form_ink), end - start);
        painter.galley(pos2(start, middle - words.size().y / 2.0), words, Color32::PLACEHOLDER);

        response.widget_info(|| WidgetInfo::labeled(Role::Button, usable, label));
        torno_ui_registry::publish_target(&format!("menu:{}", self.id), rect);
        if usable && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    /// The tick, the colour or the picture at the start of the row.
    fn paint_lead(&self, painter: &Painter, at: Rect, lit: bool, ink: Color32) {
        let t = Tokens::get();
        match (self.checked, self.swatch, self.icon) {
            (Some(on), _, icon) if icon.is_blank() => {
                if on {
                    paint_check_glyph(painter, at, false, t.form_primary);
                }
            }
            (_, Some(color), _) => {
                painter.rect(at, t.radius_sm, color, crate::swatch::sample_edge(), egui::StrokeKind::Inside);
            }
            (_, _, icon) if icon.is_blank() => {}
            (_, _, Icon::Kit(name)) if self.danger => icons::paint_danger(painter, at, name, 1.0),
            (_, _, Icon::Kit(name)) if lit => icons::paint_ink(painter, at, name, ink),
            (_, _, icon) => icon.paint_plain(painter, at, 1.0),
        }
    }
}

/// Where a row's label starts, which is also how tall the row is.
fn lead_width() -> f32 {
    Tokens::get().control_height + 2.0
}

/// `text` on one line at most `room` wide, ending in an ellipsis when it had to be cut.
pub(super) fn one_line(painter: &Painter, text: &str, font: FontId, ink: Color32, room: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, TextFormat { font_id: font, color: ink, valign: Align::Center, ..Default::default() });
    job.break_on_newline = false;
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.0));
    painter.layout_job(job)
}
