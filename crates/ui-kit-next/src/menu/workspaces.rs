// SPDX-License-Identifier: MIT OR Apache-2.0
//! The workspace switcher: a large menu with a tile, a description and the tabs of each.

use egui::{FontId, Id, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::{AccentRamp, TabAccent, Tokens};
use torno_ui_registry::publish_target;

use super::{Item, Menu, scroll_rows};
use crate::{Icon, dimension, style, type_face, widget};

const WIDTH: f32 = 450.0;
const ROW: f32 = 72.0;
const PLANNED_ROW: f32 = 60.0;
const TILE: f32 = 44.0;
const TITLE_SIZE: f32 = 14.0;
const CURRENT: &str = "current";

/// What the host says about one workspace. `description` and `tabs` are message ids.
#[derive(Clone, Copy)]
pub struct WorkspaceStyle {
    pub slug: &'static str,
    pub description: &'static str,
    /// The names of its tabs in one message, separated by "·".
    pub tabs: Option<&'static str>,
    pub ramp: Option<AccentRamp>,
}

pub struct WorkspaceMenu<'a> {
    pub items: &'a [Item],
    pub style: &'a dyn Fn(&Item) -> Option<WorkspaceStyle>,
    /// A line under the list, already translated.
    pub footer: &'a str,
}

fn row_height(item: &Item) -> f32 {
    if item.enabled || item.shortcut == CURRENT { ROW } else { PLANNED_ROW }
}

/// The tabs message `id`, each name translated by itself: a language without the message still
/// has the names of the tabs.
fn tab_names(id: &str) -> String {
    torno_ui_text::tr(id).split('·').map(|name| torno_ui_text::tr_label(name.trim()).to_string()).collect::<Vec<_>>().join(" · ")
}

fn row(ui: &mut Ui, item: &Item, look: Option<WorkspaceStyle>, lit: bool) -> bool {
    let t = Tokens::get();
    let current = item.shortcut == CURRENT;
    let planned = !item.enabled && !current;
    let sense = if item.enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, row_height(item)), sense);
    let title = torno_ui_text::tr_label(&item.label);
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::Button, item.enabled, title);
        info.selected = Some(current);
        info
    });
    if ui.is_visible() {
        publish_target(&format!("menu:{}", item.id), rect);
        if let Some(look) = look {
            publish_target(&format!("workspace:menu:{}", look.slug), rect);
        }
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let accent = TabAccent::for_ramp(&t, look.and_then(|l| l.ramp).unwrap_or_default());
        if lit || (item.enabled && (response.hovered() || response.has_focus())) {
            painter.rect_filled(rect, style::control_radius(&t), t.hover);
        }
        let tile = Rect::from_min_size(pos2(rect.left() + t.space_8, rect.center().y - TILE / 2.0), vec2(TILE, TILE));
        painter.rect_filled(tile, t.radius_lg, if planned { t.control_fill } else { accent.soft });
        let glyph = Rect::from_center_size(tile.center(), vec2(nodalia_theme::size::ICON_LARGE, nodalia_theme::size::ICON_LARGE));
        Icon::from(&item.icon).paint(painter, glyph, if planned { 0.4 } else { 1.0 });
        let state = if current {
            Some("ui.workspace_current")
        } else if planned {
            Some("ui.workspace_planned")
        } else {
            None
        };
        let left = tile.right() + t.space_12;
        let mut right = rect.right() - t.space_8;
        if let Some(state) = state {
            let ink = if current { accent.color } else { t.form_dim };
            let words = widget::unwrapped(ui, torno_ui_text::tr(state), FontId::proportional(t.font_small), ink);
            let at = pos2(right - words.size().x, rect.center().y - words.size().y / 2.0);
            right = at.x - t.space_8;
            painter.galley(at, words, ink);
        }
        let room = dimension(right - left);
        let small = FontId::proportional(t.font_small);
        let ink = if planned { t.form_dim } else { t.form_ink };
        let mut lines = vec![(widget::line(ui, title, type_face::semibold(TITLE_SIZE), ink, room), ink)];
        if let Some(look) = look {
            if !look.description.is_empty() {
                lines.push((widget::line(ui, torno_ui_text::tr(look.description), small.clone(), t.form_dim, room), t.form_dim));
            }
            if let Some(tabs) = look.tabs.filter(|_| !planned) {
                lines.push((widget::line(ui, &tab_names(tabs), small, t.form_dim, room), t.form_dim));
            }
        }
        let tall: f32 = lines.iter().map(|(galley, _)| galley.size().y).sum();
        let mut y = rect.center().y - tall / 2.0;
        for (galley, ink) in lines {
            let height = galley.size().y;
            painter.galley(pos2(left, y), galley, ink);
            y += height;
        }
    }
    item.enabled && response.clicked()
}

/// The workspace switcher, at most `height` tall. `key_row` is the row the keyboard is on.
pub fn workspace_menu(ui: &mut Ui, menu: &WorkspaceMenu<'_>, key_row: Option<usize>, height: f32) -> Option<Item> {
    let t = Tokens::get();
    let mut picked = None;
    Menu::show(ui, WIDTH, |ui| {
        Menu::heading(ui, torno_ui_text::tr("ui.ribbon_workspace"));
        let footer = if menu.footer.is_empty() { 0.0 } else { t.space_10 + 1.0 + t.space_24 };
        let chrome = t.space_24 + footer + Menu::frame().total_margin().sum().y;
        let room = dimension(height - chrome);
        let estimate = menu.items.iter().map(row_height).sum();
        scroll_rows(ui, Id::unique("torno-kit/workspaces"), room, estimate, |ui| {
            for (k, item) in menu.items.iter().enumerate() {
                if row(ui, item, (menu.style)(item), key_row == Some(k)) {
                    picked = Some(item.clone());
                }
            }
        });
        if !menu.footer.is_empty() {
            Menu::separator(ui);
            let (rect, _) = ui.allocate_at_least(vec2(0.0, t.space_24), Sense::hover());
            let words = widget::line(ui, menu.footer, FontId::proportional(t.font_small), t.form_dim, dimension(rect.width() - 2.0 * t.space_8));
            ui.painter().galley(pos2(rect.left() + t.space_8, rect.center().y - words.size().y / 2.0), words, t.form_dim);
        }
    });
    picked
}
