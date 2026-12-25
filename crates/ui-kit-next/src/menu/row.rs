// SPDX-License-Identifier: MIT OR Apache-2.0
//! One row of a menu.

use egui::{Color32, CornerRadius, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use super::Item;
use crate::container::BackingTooltipExt as _;
use crate::{Icon, dimension, icons, style, widget};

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
        if ui.is_visible() {
            publish_target(&format!("menu:{}", self.id), rect);
        }
        let response = if enabled { widget::hand(response) } else { response };
        self.paint(ui, rect, &response, 0.0);
        response
    }

    /// Draws the row in `rect`, leaving `trailing` points free at its end.
    pub fn paint(&self, ui: &Ui, rect: Rect, response: &Response, trailing: f32) {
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
            painter.rect_filled(square.shrink(2.0), style::control_radius(&t), swatch);
        } else if tick_in_column {
            icons::paint_ink(painter, square, "ndl:check", ink);
        } else if !self.icon.is_blank() {
            self.icon.paint(painter, square, if enabled { 1.0 } else { DISABLED_PICTURE });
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
}
