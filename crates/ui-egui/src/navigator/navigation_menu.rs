// SPDX-License-Identifier: MIT OR Apache-2.0
//! Navigation bar popup surfaces, context menus, menu rows, and delayed tooltips.

use std::time::Duration;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align, Align2, FontId, Frame, Layout, Margin, Order, Rect, Response, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};
use nodalia_theme::engineering::{layout, menu::metric, size};
use torno_ui_kit::{BackingTooltipExt as _, Container, Surface};

use super::{NAV_BORDER, NAV_TEXT, NavigationEdge};
use crate::ink::Ink;

pub const NAV_POPUP_WIDTH: f32 = 248.0;
pub const NAV_CONTEXT_WIDTH: f32 = 232.0;
pub const NAV_MORE_WIDTH: f32 = metric::MIN_WIDTH;
pub const NAV_POPUP_GAP: f32 = 8.0;
pub const NAV_POPUP_PADDING: i8 = metric::MARGIN;
pub const NAV_MENU_ROW: f32 = metric::ROW;
pub const NAV_MENU_ICON: f32 = metric::ICON;
pub const NAV_MENU_INSET: f32 = metric::ROW_PAD;
pub const NAV_MENU_TAIL: f32 = 14.0;
pub const NAV_TOOLTIP_DELAY: f64 = 0.8;

const TAIL_GAP: f32 = 6.0;
const HEADING_HEIGHT: f32 = 24.0;

pub(super) fn inner_width(width: f32) -> f32 {
    (width - 2.0 * (f32::from(NAV_POPUP_PADDING) + NAV_BORDER)).max(0.0)
}

/// Shared popup frame used by navigation menus, context menus, and submenus.
pub fn navigation_popup_frame() -> Frame {
    let ink = Ink::get();
    Container::menu_frame()
        .fill(ink.dialog_body)
        .stroke(Stroke::new(NAV_BORDER, ink.dialog_border))
        .corner_radius(metric::RADIUS)
        .inner_margin(Margin::same(NAV_POPUP_PADDING))
}

fn menu_rows<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.set_width(inner_width(width));
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.with_layout(Layout::top_down(Align::Min), add).inner
}

/// Renders a navigation popup frame sized to exact outer `width`.
pub fn navigation_menu<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    Container::new(ui.ctx(), Surface::Popup).show_frame(ui, navigation_popup_frame(), ui.max_rect(), |ui| menu_rows(ui, width, add)).inner
}

/// Attaches a right-click navigation context menu to `response`.
pub fn navigation_context<R>(response: &Response, add: impl FnOnce(&mut Ui) -> R) {
    Container::new(&response.ctx, Surface::Popup)
        .context_menu(response)
        .frame(navigation_popup_frame())
        .show(|ui| menu_rows(ui, NAV_CONTEXT_WIDTH, add));
}

pub(super) fn navigation_submenu<R>(ui: &Ui, response: &Response, add: impl FnOnce(&mut Ui) -> R) {
    Container::new(ui.ctx(), Surface::Popup).menu(response).frame(navigation_popup_frame()).show(|ui| menu_rows(ui, NAV_POPUP_WIDTH, add));
}

/// Paints a non-interactive section heading inside a navigation menu.
pub fn navigation_menu_heading(ui: &mut Ui, title: &str) {
    let ink = Ink::get();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), HEADING_HEIGHT), Sense::hover());
    ui.painter().text(
        pos2(rect.left() + NAV_MENU_INSET, rect.bottom() - metric::SECTION),
        Align2::LEFT_BOTTOM,
        title,
        torno_ui_kit::type_face::semibold(size::CAPTION),
        ink.form_dim,
    );
}

/// Paints a horizontal rule separating groups inside a navigation menu.
pub fn navigation_menu_separator(ui: &mut Ui) {
    let ink = Ink::get();
    let height = 2.0 * metric::SECTION + NAV_BORDER;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), height), Sense::hover());
    let span = rect.shrink2(vec2(NAV_MENU_INSET, 0.0)).x_range();
    ui.painter().hline(span, rect.center().y, Stroke::new(NAV_BORDER, ink.dialog_rule));
}

/// Descriptor for one clickable row inside a navigation popup or context menu.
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
    /// Creates an enabled, unselected menu row.
    pub fn new(id: &'a str, label: &'a str, icon: &'a str) -> Self {
        Self { id, label, icon, selected: false, enabled: true, detail: None, submenu: false }
    }

    /// Allocates, interacts, and paints the row inside `ui`.
    pub fn show(self, ui: &mut Ui) -> Response {
        let ink = Ink::get();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), NAV_MENU_ROW), Sense::hover());
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let response = ui.interact(rect, ui.scope_id().with(self.id), sense);

        let painter = ui.painter();
        if self.enabled && (response.hovered() || response.has_focus()) {
            painter.rect_filled(rect, layout::ROW_RADIUS, ink.nav_hover);
        }

        let (label_ink, side_ink) = if self.enabled { (ink.form_ink, ink.form_dim) } else { (ink.nav_dim, ink.nav_dim) };
        let mark_ink = if self.selected && self.enabled { ink.form_primary } else { side_ink };

        let inside = rect.shrink2(vec2(NAV_MENU_INSET, 0.0));
        let y = rect.center().y;

        if !self.icon.is_empty() {
            let icon_rect = Rect::from_center_size(pos2(inside.left() + NAV_MENU_ICON / 2.0, y), Vec2::splat(NAV_MENU_ICON));
            torno_ui_kit::icons::paint_ink(painter, icon_rect, self.icon, mark_ink);
        }

        let mut end = inside.right();
        if self.selected || self.submenu {
            let tail = Rect::from_center_size(pos2(end - NAV_MENU_TAIL / 2.0, y), Vec2::splat(NAV_MENU_TAIL));
            if self.submenu {
                torno_ui_kit::disclosure(painter, tail.center(), true, side_ink);
            } else {
                torno_ui_kit::checks::paint_check_glyph(painter, tail, false, mark_ink);
            }
            end = tail.left() - TAIL_GAP;
        }

        if let Some(detail) = self.detail {
            let drawn = painter.text(pos2(end, y), Align2::RIGHT_CENTER, detail, FontId::proportional(size::CAPTION), side_ink);
            end = drawn.left() - TAIL_GAP;
        }

        let left = inside.left() + metric::GUTTER + TAIL_GAP;
        let font = if self.selected { torno_ui_kit::type_face::medium(NAV_TEXT) } else { FontId::proportional(NAV_TEXT) };
        let mut job = LayoutJob::single_section(self.label.to_owned(), TextFormat { font_id: font, color: label_ink, ..Default::default() });
        job.wrap = TextWrapping::truncate_at_width((end - left).max(0.0));
        let galley = painter.layout_job(job);
        let elided = galley.elided;
        let text_pos = pos2(left, y - galley.size().y / 2.0);
        painter.galley(text_pos, galley, label_ink);

        let active = self.enabled && ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, active, self.selected, self.label));
        if elided { response.backing_on_hover_text(self.label) } else { response }
    }
}

/// Shows a delayed floating tooltip anchored beside `along` for a hovered navigation bar slot.
pub fn navigation_tooltip(response: &Response, along: Rect, edge: NavigationEdge, label: &str, shortcut: Option<&str>) {
    let ctx = &response.ctx;
    let since_key = response.id.with("nav_tip_since");
    if !response.hovered() {
        ctx.data_mut(|d| d.remove::<f64>(since_key));
        return;
    }

    let now = ctx.input(|i| i.time);
    let since = ctx.data_mut(|d| {
        if let Some(prev) = d.get_temp::<f64>(since_key) {
            prev
        } else {
            d.insert_temp(since_key, now);
            now
        }
    });

    let remaining = (since + NAV_TOOLTIP_DELAY - now).clamp(0.0, NAV_TOOLTIP_DELAY);
    if remaining > 0.0 {
        ctx.request_repaint_after(Duration::from_secs_f64(remaining));
        return;
    }

    let slot = response.rect.center();
    let (pivot, at) = match edge {
        NavigationEdge::Bottom => (Align2::CENTER_BOTTOM, pos2(slot.x, along.top() - NAV_POPUP_GAP)),
        NavigationEdge::Top => (Align2::CENTER_TOP, pos2(slot.x, along.bottom() + NAV_POPUP_GAP)),
        NavigationEdge::Left => (Align2::LEFT_CENTER, pos2(along.right() + NAV_POPUP_GAP, slot.y)),
        NavigationEdge::Right => (Align2::RIGHT_CENTER, pos2(along.left() - NAV_POPUP_GAP, slot.y)),
    };

    let ink = Ink::get();
    let frame = Frame::NONE.fill(ink.nav_tip).corner_radius(layout::ROW_RADIUS).inner_margin(Margin::symmetric(10, 6));
    Container::new(ctx, Surface::Popup)
        .area(response.id.with("nav_tooltip"))
        .order(Order::Tooltip)
        .interactable(false)
        .pivot(pivot)
        .fixed_pos(at)
        .show(ctx, |ui| {
            Container::new(ui.ctx(), Surface::Popup).show_frame(ui, frame, ui.max_rect(), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.spacing_mut().interact_size.y = 0.0;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(label).font(torno_ui_kit::type_face::medium(NAV_TEXT)).color(ink.nav_tip_ink));
                    if let Some(keys) = shortcut {
                        ui.label(egui::RichText::new(keys).font(FontId::monospace(size::CAPTION)).color(ink.nav_tip_ink.gamma_multiply(0.7)));
                    }
                });
            });
        });
}
