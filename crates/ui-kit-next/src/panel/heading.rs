// SPDX-License-Identifier: MIT OR Apache-2.0
//! Panel and window heading bands, icon tiles, fold/close buttons, accessories, and top-action bars.

use egui::{Align, Color32, CursorIcon, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_handle, publish_rect};

use super::{ComputeStatus, spinner};
use crate::actions::{Action, HeaderActions};
use crate::{BackingTooltipExt as _, dimension, disclosure_button_at, header_height, icons, paint_text, type_face};

const TILE: f32 = 26.0;
const TILE_RADIUS: f32 = 7.0;
const TILE_ICON: f32 = 18.0;

#[derive(Clone, Copy)]
pub(super) enum Mark<'a> {
    Bare,
    Icon(&'a str),
}

pub(super) struct Accessory<'a> {
    pub width: f32,
    pub height: f32,
    pub add: &'a mut dyn FnMut(&mut Ui),
}

struct Band {
    rect: Rect,
    right: f32,
}

impl Band {
    fn new(ui: &mut Ui) -> Self {
        let t = Tokens::get();
        let (rect, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), header_height()), Sense::hover());
        publish_rect("dialog:header", rect);
        let right = (rect.right() - t.space_8).max(rect.left());
        Self { rect, right }
    }

    fn take(&mut self, width: f32, height: f32, gap: f32) -> Rect {
        let w = width.min(dimension(self.right - self.rect.left()));
        let place = Rect::from_center_size(pos2(self.right - w / 2.0, self.rect.center().y), vec2(w, height));
        self.right = (place.left() - gap).max(self.rect.left());
        place
    }

    fn tile(&self) -> Rect {
        let t = Tokens::get();
        Rect::from_center_size(pos2(self.rect.left() + t.space_8 + TILE / 2.0, self.rect.center().y), vec2(TILE, TILE))
    }

    fn title(&self, mark: Mark<'_>) -> Rect {
        let t = Tokens::get();
        let left = match mark {
            Mark::Bare => self.rect.left() + t.space_12,
            Mark::Icon(_) => self.tile().right() + t.space_10,
        };
        Rect::from_x_y_ranges(left.min(self.right)..=self.right, self.rect.y_range())
    }
}

fn round_button(ui: &mut Ui, rect: Rect, icon: &str, label: &str) -> Response {
    let t = Tokens::get();
    let response = ui.interact(rect, ui.make_persistent_id(("heading_control", icon)), Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter().circle_filled(rect.center(), rect.height() / 2.0, t.hover);
    }
    let ink = if lit { t.form_ink } else { t.form_dim };
    icons::paint_ink(ui.painter(), rect.shrink(t.form_icon_inset + 1.0), icon, ink);
    let enabled = ui.is_enabled();
    let shown = torno_ui_text::tr_label(label);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, shown));
    if response.enabled() { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

fn fold_button(ui: &mut Ui, place: Rect, collapsed: &mut bool) {
    let label = torno_ui_text::tr_label(if *collapsed { "Expand" } else { "Collapse" });
    let response = disclosure_button_at(ui, place, !*collapsed, label);
    publish_handle("dialog:collapse", response.rect.center());
    if response.clicked() {
        *collapsed = !*collapsed;
    }
}

fn paint_mark(ui: &Ui, tile: Rect, mark: Mark<'_>) {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx());
    match mark {
        Mark::Bare => {}
        Mark::Icon("") => {
            ui.painter().circle_filled(tile.center(), t.space_4, accent.ink);
        }
        Mark::Icon(name) => {
            ui.painter().rect_filled(tile, TILE_RADIUS, accent.soft);
            let icon_rect = Rect::from_center_size(tile.center(), vec2(TILE_ICON, TILE_ICON));
            icons::paint_icon(ui.painter(), icon_rect, name, 1.0);
        }
    }
}

fn title_label(ui: &mut Ui, rect: Rect, title: &str) -> Response {
    let response = ui.interact(rect, ui.make_persistent_id("heading_title"), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, title));
    response
}

pub(super) fn heading(
    ui: &mut Ui,
    mark: Mark<'_>,
    title: &str,
    closeable: bool,
    collapsed: Option<&mut bool>,
    accessory: Option<Accessory<'_>>,
) -> bool {
    let t = Tokens::get();
    let mut band = Band::new(ui);
    let mut closed = false;

    if closeable {
        let place = band.take(t.form_close_size, t.form_close_size, t.space_4);
        let close = round_button(ui, place, "close", "Close");
        publish_handle("dialog:close", close.rect.center());
        closed = close.clicked();
    }

    if let Some(flag) = collapsed {
        let place = band.take(t.form_close_size, t.form_close_size, t.space_4);
        fold_button(ui, place, flag);
    }

    if let Some(acc) = accessory {
        let room = dimension(band.right - band.tile().right() - t.space_24 * 4.0);
        let width = if closeable { acc.width.min(room) } else { acc.width };
        let place = band.take(width, acc.height, t.space_8);
        let mut inner = ui.new_child(UiBuilder::new().max_rect(place).layout(Layout::left_to_right(Align::Center)));
        inner.set_clip_rect(ui.clip_rect().intersect(place));
        (acc.add)(&mut inner);
        publish_rect("dialog:header:accessory", place);
    }

    paint_mark(ui, band.tile(), mark);
    let title_rect = band.title(mark);
    paint_text(ui, title_rect, title, type_face::semibold(t.font_heading), t.form_ink, false);
    title_label(ui, title_rect, title);
    t.secondary_hline(ui.painter(), band.rect.x_range(), band.rect.bottom() - 0.5, t.border);

    closed
}

/// Renders a standard panel heading: the title, as every panel's is, and a close button.
pub fn header(ui: &mut Ui, title: &str, on_close: impl FnOnce()) {
    if heading(ui, Mark::Bare, title, true, None, None) {
        on_close();
    }
}

/// Renders a collapsible panel heading with a title, fold chevron, and close button.
pub fn collapsible_header(ui: &mut Ui, title: &str, collapsed: &mut bool, on_close: impl FnOnce()) {
    if heading(ui, Mark::Bare, title, true, Some(collapsed), None) {
        on_close();
    }
}

/// Heading band hosting top-placed OK / Apply / Cancel actions for [`super::DialogButtons::Top`].
pub(super) struct ActionHeading<'a> {
    tile: Rect,
    title: Rect,
    actions: HeaderActions<'a>,
    pub closed: bool,
}

impl<'a> ActionHeading<'a> {
    pub(super) fn new(ui: &mut Ui, ok: &'a str, apply: Option<&'a str>, cancel: &'a str, collapsed: Option<&mut bool>) -> Self {
        let t = Tokens::get();
        let mut band = Band::new(ui);
        let end = (band.rect.right() - t.space_12).max(band.rect.left());
        let actions = HeaderActions::new(ui, band.rect, end, ok, apply, cancel);
        let start = actions.left(end);
        if start < end {
            band.right = (start - t.space_4).max(band.rect.left());
        }

        let mut closed = false;
        if let Some(cancel_rect) = actions.rect(Action::Cancel) {
            publish_handle("dialog:close", cancel_rect.center());
        } else {
            let place = band.take(t.form_close_size, t.form_close_size, t.space_4);
            let close = round_button(ui, place, "close", "Close");
            publish_handle("dialog:close", close.rect.center());
            closed = close.clicked();
        }

        if let Some(flag) = collapsed {
            let place = band.take(t.form_close_size, t.form_close_size, t.space_4);
            fold_button(ui, place, flag);
        }

        let tile = band.tile();
        let title = band.title(Mark::Icon(""));
        publish_handle("dialog:title", title.center());

        Self { tile, title, actions, closed }
    }

    pub(super) fn finish(&mut self, ui: &mut Ui, icon: &str, title: &str, state: &ComputeStatus, ok_enabled: bool) -> Action {
        let t = Tokens::get();
        if state.busy {
            spinner(ui, self.tile, state);
        } else {
            paint_mark(ui, self.tile, Mark::Icon(icon));
        }

        if let Some(status) = state.text.as_deref() {
            paint_text(ui, self.title, status, type_face::medium(t.font_label), t.form_dim, false);
        } else {
            paint_text(ui, self.title, title, type_face::semibold(t.font_heading), t.form_ink, false);
        }

        let resp = title_label(ui, self.title, title);
        let wide = ui.painter().layout_no_wrap(title.to_owned(), type_face::semibold(t.font_heading), Color32::PLACEHOLDER).size().x;
        if wide > self.title.width() {
            resp.backing_on_hover_text(title);
        }

        self.actions.show(ui, ok_enabled)
    }
}
