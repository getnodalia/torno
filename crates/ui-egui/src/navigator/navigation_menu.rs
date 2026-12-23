// SPDX-License-Identifier: MIT OR Apache-2.0
//! The menus of the 3D controls and their hover tips, with the measurements of NDL's menus
//! (`engineering::menu`). A row shows Torno's own icons, which NDL's menu rows cannot.
use super::navigation::*;
use crate::ink::Ink;
use egui::{Align2, FontId, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};
use nodalia_theme::engineering::{layout::ROW_RADIUS, menu::metric, size::CAPTION};
use torno_ui_kit::{BackingTooltipExt as _, Container, Surface, icons};

/// The widths of a slot's menu, of the bar's own menu and of More.
pub const NAV_POPUP_WIDTH: f32 = 248.0;
pub const NAV_CONTEXT_WIDTH: f32 = 232.0;
pub const NAV_MORE_WIDTH: f32 = metric::MIN_WIDTH;
/// Between a slot and what it opens, and inside the menu around its rows.
pub const NAV_POPUP_GAP: f32 = 8.0;
pub const NAV_POPUP_PADDING: i8 = metric::MARGIN;
/// A row, its icon and the room at its ends.
pub const NAV_MENU_ROW: f32 = metric::ROW;
pub const NAV_MENU_ICON: f32 = metric::ICON;
pub const NAV_MENU_INSET: f32 = metric::ROW_PAD;
/// The check or arrow at a row's end, and the space before it.
pub const NAV_MENU_TAIL: f32 = 14.0;
const TAIL_GAP: f32 = 6.0;
const HEADING: f32 = 24.0;
/// How long the pointer rests on a slot before its tip shows.
pub const NAV_TOOLTIP_DELAY: f64 = 0.8;

/// The width inside the menu's outline and padding.
pub(super) fn inner_width(width: f32) -> f32 {
    (width - 2.0 * (f32::from(NAV_POPUP_PADDING) + NAV_BORDER)).max(0.0)
}

pub fn navigation_popup_frame() -> egui::Frame {
    let t = Ink::get();
    Container::menu_frame()
        .fill(t.dialog_body)
        .stroke(Stroke::new(NAV_BORDER, t.dialog_border))
        .corner_radius(metric::RADIUS)
        .inner_margin(egui::Margin::same(NAV_POPUP_PADDING))
}

fn rows<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.set_width(inner_width(width));
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), add).inner
}

/// A menu `width` wide over all, drawn in `ui`.
pub fn navigation_menu<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bounds = ui.max_rect();
    Container::new(ui.ctx(), Surface::Popup).show_frame(ui, navigation_popup_frame(), bounds, |ui| rows(ui, width, add)).inner
}

/// The menu a right click on `response` opens.
pub fn navigation_context<R>(response: &Response, add: impl FnOnce(&mut Ui) -> R) {
    Container::new(&response.ctx, Surface::Popup).context_menu(response).frame(navigation_popup_frame()).show(|ui| rows(ui, NAV_CONTEXT_WIDTH, add));
}

/// The menu the row `response` opens beside it.
pub(super) fn navigation_submenu<R>(ui: &Ui, response: &Response, add: impl FnOnce(&mut Ui) -> R) {
    Container::new(ui.ctx(), Surface::Popup).menu(response).frame(navigation_popup_frame()).show(|ui| rows(ui, NAV_POPUP_WIDTH, add));
}

/// A row: icon, label, a value at its end, and a check (chosen) or an arrow (opens a menu).
pub struct NavigationMenuRow<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub selected: bool,
    pub enabled: bool,
    pub detail: Option<&'a str>,
    pub submenu: bool,
}

impl<'a> NavigationMenuRow<'a> {
    pub fn new(id: &'a str, label: &'a str, icon: &'a str) -> Self {
        Self { id, label, icon, selected: false, enabled: true, detail: None, submenu: false }
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let t = Ink::get();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), NAV_MENU_ROW), Sense::hover());
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let response = ui.interact(rect, ui.scope_id().with(self.id), sense);
        let lit = self.enabled && (response.hovered() || response.has_focus());
        if lit {
            ui.painter().rect_filled(rect, ROW_RADIUS, t.nav_hover);
        }
        let (label_ink, side_ink) = if self.enabled { (t.form_ink, t.form_dim) } else { (t.nav_dim, t.nav_dim) };
        // What is chosen is said by the accent and the check, not by a filled row.
        let mark_ink = if self.selected && self.enabled { t.form_primary } else { side_ink };
        let y = rect.center().y;
        let inside = rect.shrink2(vec2(NAV_MENU_INSET, 0.0));
        if !self.icon.is_empty() {
            let place = Rect::from_center_size(pos2(inside.left() + NAV_MENU_ICON / 2.0, y), Vec2::splat(NAV_MENU_ICON));
            icons::paint_ink(ui.painter(), place, self.icon, mark_ink);
        }
        let mut end = inside.right();
        if self.selected || self.submenu {
            let tail = Rect::from_center_size(pos2(end - NAV_MENU_TAIL / 2.0, y), Vec2::splat(NAV_MENU_TAIL));
            if self.submenu {
                torno_ui_kit::disclosure(ui.painter(), tail.center(), true, side_ink);
            } else {
                torno_ui_kit::checks::paint_check_glyph(ui.painter(), tail, false, mark_ink);
            }
            end = tail.left() - TAIL_GAP;
        }
        if let Some(detail) = self.detail {
            let drawn = ui.painter().text(pos2(end, y), Align2::RIGHT_CENTER, detail, FontId::proportional(CAPTION), side_ink);
            end = drawn.left() - TAIL_GAP;
        }
        // A label that doesn't fit is cut and shown whole on hover (#8700).
        let left = inside.left() + metric::GUTTER + TAIL_GAP;
        let font = if self.selected { torno_ui_kit::type_face::medium(NAV_TEXT) } else { FontId::proportional(NAV_TEXT) };
        let mut job = egui::text::LayoutJob::simple_singleline(self.label.to_owned(), font, label_ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width((end - left).max(0.0));
        let label = ui.painter().layout_job(job);
        let cut = label.elided;
        ui.painter().galley(pos2(left, y - label.size().y / 2.0), label, label_ink);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, self.enabled && ui.is_enabled(), self.selected, self.label));
        if cut { response.backing_on_hover_text(self.label) } else { response }
    }
}

/// The name of the rows under it.
pub fn navigation_menu_heading(ui: &mut Ui, title: &str) {
    let t = Ink::get();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), HEADING), Sense::hover());
    let at = pos2(rect.left() + NAV_MENU_INSET, rect.bottom() - metric::SECTION);
    ui.painter().text(at, Align2::LEFT_BOTTOM, title, torno_ui_kit::type_face::semibold(CAPTION), t.form_dim);
}

pub fn navigation_menu_separator(ui: &mut Ui) {
    let t = Ink::get();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), 2.0 * metric::SECTION + NAV_BORDER), Sense::hover());
    ui.painter().hline(rect.shrink2(vec2(NAV_MENU_INSET, 0.0)).x_range(), rect.center().y, Stroke::new(NAV_BORDER, t.dialog_rule));
}

/// Whether the pointer has rested on `response` long enough for its tip; asks for the frame that
/// will show it.
fn rested(response: &Response) -> bool {
    let id = response.id.with("nav_tip_since");
    if !response.hovered() {
        response.ctx.data_mut(|data| data.remove::<f64>(id));
        return false;
    }
    let now = response.ctx.input(|input| input.time);
    let since = response.ctx.data_mut(|data| *data.get_temp_mut_or_insert_with(id, || now));
    let left = (since + NAV_TOOLTIP_DELAY - now).clamp(0.0, NAV_TOOLTIP_DELAY);
    if left > 0.0 {
        response.ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    left <= 0.0
}

/// The name of the slot `response` and its shortcut, beside the bar (`along`) on the side the view
/// is on.
pub fn navigation_tooltip(response: &Response, along: Rect, edge: NavigationEdge, label: &str, shortcut: Option<&str>) {
    if !rested(response) {
        return;
    }
    let slot = response.rect.center();
    let (pivot, at) = match edge {
        NavigationEdge::Bottom => (Align2::CENTER_BOTTOM, pos2(slot.x, along.top() - NAV_POPUP_GAP)),
        NavigationEdge::Top => (Align2::CENTER_TOP, pos2(slot.x, along.bottom() + NAV_POPUP_GAP)),
        NavigationEdge::Left => (Align2::LEFT_CENTER, pos2(along.right() + NAV_POPUP_GAP, slot.y)),
        NavigationEdge::Right => (Align2::RIGHT_CENTER, pos2(along.left() - NAV_POPUP_GAP, slot.y)),
    };
    let t = Ink::get();
    let ctx = &response.ctx;
    let frame = egui::Frame::NONE.fill(t.nav_tip).corner_radius(ROW_RADIUS).inner_margin(egui::Margin::symmetric(10, 6));
    let area = Container::new(ctx, Surface::Popup).area(response.id.with("nav_tooltip")).order(egui::Order::Tooltip);
    area.interactable(false).pivot(pivot).fixed_pos(at).show(ctx, |ui| {
        let bounds = ui.max_rect();
        Container::new(ctx, Surface::Popup).show_frame(ui, frame, bounds, |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.spacing_mut().interact_size.y = 0.0;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(label).font(torno_ui_kit::type_face::medium(NAV_TEXT)).color(t.nav_tip_ink));
                if let Some(key) = shortcut {
                    ui.label(egui::RichText::new(key).font(FontId::monospace(CAPTION)).color(t.nav_tip_ink.gamma_multiply(0.7)));
                }
            });
        });
    });
}
