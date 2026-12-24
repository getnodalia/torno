//! The heading of a card or window: what it is on the left, what closes it on the right.
//!
//! The icon sits on a tile tinted with the workspace accent and the controls are round and quiet
//! until the pointer reaches them. No rule separates the heading from the body: the body draws
//! one only while it is scrolled under it ([`super::scroll_edges`]).
use crate::BackingTooltipExt as _;
use crate::metrics::{dimension, header_height};
use crate::{Action, HeaderActions, paint_text, type_face};
use egui::{Align, CursorIcon, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_handle, publish_rect};
use torno_ui_text::tr_label;

use super::ComputeStatus;

/// Side of the tile behind a card's icon.
const TILE: f32 = 26.0;
const TILE_RADIUS: f32 = 7.0;
/// Side of the icon on that tile.
const TILE_ICON: f32 = 18.0;

/// What stands before the title.
#[derive(Clone, Copy)]
pub(super) enum Mark<'a> {
    /// The command's own icon, in its colours.
    Icon(&'a str),
    /// Nothing: the title starts at the margin.
    Bare,
}

/// The band being filled from its right end: each control takes its place and moves `right`.
struct Band {
    rect: Rect,
    right: f32,
}

impl Band {
    fn new(ui: &mut Ui) -> Self {
        let size = vec2(dimension(ui.available_width()), header_height());
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        publish_rect("dialog:header", rect);
        Self { rect, right: (rect.right() - Tokens::get().space_8).max(rect.left()) }
    }

    /// The place of the next control of `width`, `gap` away from what comes after it.
    fn take(&mut self, width: f32, height: f32, gap: f32) -> Rect {
        let width = width.min(dimension(self.right - self.rect.left()));
        let place = Rect::from_center_size(pos2(self.right - width / 2.0, self.rect.center().y), vec2(width, height));
        self.right = (place.left() - gap).max(self.rect.left());
        place
    }

    fn tile(&self) -> Rect {
        Rect::from_center_size(pos2(self.rect.left() + Tokens::get().space_8 + TILE / 2.0, self.rect.center().y), vec2(TILE, TILE))
    }

    /// The room left for the title after `mark`.
    fn title(&self, mark: Mark<'_>) -> Rect {
        let t = Tokens::get();
        let left = match mark {
            Mark::Bare => self.rect.left() + t.space_16,
            Mark::Icon(_) => self.tile().right() + t.space_10,
        }
        .min(self.right);
        Rect::from_x_y_ranges(left..=self.right, self.rect.y_range())
    }
}

/// A round control of the heading: only its glyph at rest, a disc under the pointer or the focus.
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
    crate::icons::paint_ink(ui.painter(), rect.shrink(t.form_icon_inset + 1.0), icon, if lit { t.form_ink } else { t.form_dim });
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tr_label(label)));
    if response.enabled() { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// The control that folds a card to its heading and back.
fn fold_button(ui: &mut Ui, rect: Rect, collapsed: &mut bool) {
    let label = tr_label(if *collapsed { "Expand" } else { "Collapse" });
    let response = crate::disclosure_button_at(ui, rect, !*collapsed, label);
    publish_handle("dialog:collapse", response.rect.center());
    if response.clicked() {
        *collapsed = !*collapsed;
    }
}

fn paint_mark(ui: &Ui, tile: Rect, mark: Mark<'_>) {
    let accent = TabAccent::current(ui.ctx());
    let glyph = Rect::from_center_size(tile.center(), vec2(TILE_ICON, TILE_ICON));
    let painter = ui.painter();
    match mark {
        Mark::Bare => {}
        // A docked card without an icon of its own keeps a dot in the workspace's colour.
        Mark::Icon("") => {
            painter.circle_filled(tile.center(), Tokens::get().space_4, accent.ink);
        }
        Mark::Icon(name) => {
            painter.rect_filled(tile, TILE_RADIUS, accent.soft);
            crate::icons::paint_icon(painter, glyph, name, 1.0);
        }
    }
}

/// The title's text, and its place in the accessibility tree.
fn title_label(ui: &Ui, rect: Rect, title: &str) -> Response {
    let response = ui.interact(rect, ui.make_persistent_id("heading_title"), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), title));
    response
}

fn paint_title(ui: &Ui, rect: Rect, title: &str) {
    let t = Tokens::get();
    paint_text(ui, rect, title, type_face::semibold(t.font_heading), t.form_ink, false);
}

/// What the caller adds between the title and the close control.
pub(super) struct Accessory<'a> {
    pub width: f32,
    pub height: f32,
    pub add: &'a mut dyn FnMut(&mut Ui),
}

/// A heading: mark, title, then an accessory, a fold control and a close control when asked for.
/// Returns whether the close control was pressed.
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
    if let Some(collapsed) = collapsed {
        let place = band.take(t.form_close_size, t.form_close_size, t.space_4);
        fold_button(ui, place, collapsed);
    }
    if let Some(Accessory { width, height, add }) = accessory {
        // The title keeps room for a few words before the accessory takes the rest.
        let room = dimension(band.right - band.tile().right() - t.space_24 * 4.0);
        let place = band.take(if closeable { width.min(room) } else { width }, height, t.space_8);
        let builder = UiBuilder::new().max_rect(place).layout(Layout::left_to_right(Align::Center));
        let mut inner = ui.new_child(builder);
        inner.set_clip_rect(ui.clip_rect().intersect(place));
        add(&mut inner);
        publish_rect("dialog:header:accessory", place);
    }
    paint_mark(ui, band.tile(), mark);
    let place = band.title(mark);
    paint_title(ui, place, title);
    title_label(ui, place, title);
    closed
}

/// The heading of a command card: its icon, its title and the control that closes it.
pub fn header(ui: &mut Ui, icon: &str, title: &str, on_close: impl FnOnce()) {
    if heading(ui, Mark::Icon(icon), title, true, None, None) {
        on_close();
    }
}

/// [`header`] for a manager that folds to its heading without losing what was typed in it.
pub fn collapsible_header(ui: &mut Ui, icon: &str, title: &str, collapsed: &mut bool, on_close: impl FnOnce()) {
    if heading(ui, Mark::Icon(icon), title, true, Some(collapsed), None) {
        on_close();
    }
}

/// The heading of a command card whose OK, Apply and Cancel sit in it.
///
/// Its controls take their places before the body is drawn, so they stay put whatever the body
/// does, and it is painted after the body, when the state of the preview is known.
pub(super) struct ActionHeading<'a> {
    tile: Rect,
    title: Rect,
    actions: HeaderActions<'a>,
    /// The close control was pressed (there is one only when there is no Cancel).
    pub closed: bool,
}

impl<'a> ActionHeading<'a> {
    pub fn new(ui: &mut Ui, ok: &'a str, apply: Option<&'a str>, cancel: &'a str, collapsed: Option<&mut bool>) -> Self {
        let t = Tokens::get();
        let mut band = Band::new(ui);
        // The buttons line up with the end of the fields below.
        let end = (band.rect.right() - t.space_12).max(band.rect.left());
        let actions = HeaderActions::new(ui, band.rect, end, ok, apply, cancel);
        let start = actions.left(end);
        if start < end {
            band.right = (start - t.space_4).max(band.rect.left());
        }
        let mut closed = false;
        // Closing and cancelling are the same thing in every command, so Cancel takes the place
        // of the close control and answers to its handle.
        if let Some(cancel) = actions.rect(Action::Cancel) {
            publish_handle("dialog:close", cancel.center());
        } else {
            let place = band.take(t.form_close_size, t.form_close_size, t.space_4);
            let close = round_button(ui, place, "close", "Close");
            publish_handle("dialog:close", close.rect.center());
            closed = close.clicked();
        }
        if let Some(collapsed) = collapsed {
            let place = band.take(t.form_close_size, t.form_close_size, t.space_4);
            fold_button(ui, place, collapsed);
        }
        let title = band.title(Mark::Icon(""));
        // Where automation takes the card by its title: clear of the buttons.
        publish_handle("dialog:title", title.center());
        Self { tile: band.tile(), title, actions, closed }
    }

    /// Paints the heading and answers its buttons. While a preview is being computed the spinner
    /// stands for the icon, and what it is doing for the title.
    pub fn finish(&mut self, ui: &mut Ui, icon: &str, title: &str, state: &ComputeStatus, ok_enabled: bool) -> Action {
        let t = Tokens::get();
        if state.busy {
            super::spinner(ui, self.tile, state);
        } else {
            paint_mark(ui, self.tile, Mark::Icon(icon));
        }
        match state.text.as_deref() {
            Some(status) => paint_text(ui, self.title, status, type_face::medium(t.font_label), t.form_dim, false),
            None => paint_title(ui, self.title, title),
        }
        let label = title_label(ui, self.title, title);
        let whole = ui.painter().layout_no_wrap(title.to_owned(), type_face::semibold(t.font_heading), t.form_ink).size().x;
        if whole > self.title.width() {
            label.backing_on_hover_text(title);
        }
        self.actions.show(ui, ok_enabled)
    }
}
