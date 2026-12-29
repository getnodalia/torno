// SPDX-License-Identifier: MIT OR Apache-2.0
//! Viewport status pills, key/details popover card, and overflow summary menu.

mod presentation;
mod summary;

use egui::{
    Align, Align2, Color32, Context, FontId, Id, Layout, Margin, Order, Pos2, Rect, RichText, Role, Sense, Stroke, StrokeKind, TextWrapMode, Ui,
    WidgetInfo, pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect, publish_target};

pub use presentation::StatusPresentation;
pub use summary::viewport_status_summary;

use crate::frame::Side;
use crate::{BackingTooltipExt as _, Button, Container, Surface, icons, type_face};

/// Visual category for an active viewport status indicator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    Mode,
    Result,
    Attention,
}

impl StatusKind {
    /// Icon name rendered inside the status kind disc.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Mode => "eye",
            Self::Result => "status_pin",
            Self::Attention => "warning",
        }
    }
}

/// Plain-data description of one active viewport status pill.
pub struct StatusItem {
    pub id: String,
    pub kind: StatusKind,
    pub name: String,
    pub setting: String,
    pub has_key: bool,
    pub editable: bool,
}

impl StatusItem {
    fn target(&self, part: &str) -> String {
        format!("viewport_status:{}:{part}", self.id)
    }
}

/// Action emitted by viewport status pills or the overflow summary popup.
#[derive(Debug, PartialEq, Eq)]
pub enum StatusAction {
    Clear(String),
    ClearAll,
    Edit(String),
}

struct DrawnParts {
    key: Option<(Id, bool)>,
    action: Option<StatusAction>,
}

fn line_height(ui: &Ui) -> f32 {
    ui.spacing().interact_size.y.max(Tokens::get().control_height)
}

fn paint_kind_disc(painter: &egui::Painter, rect: Rect, kind: StatusKind) {
    let t = Tokens::get();
    let ground = match kind {
        StatusKind::Mode => t.accent_soft,
        StatusKind::Result => t.text_dim.gamma_multiply(0.1),
        StatusKind::Attention => t.warning.gamma_multiply(0.12),
    };
    painter.circle_filled(rect.center(), rect.width() / 2.0, ground);
    icons::paint_icon(painter, rect.shrink(t.space_3), kind.icon(), 1.0);
}

fn pill_frame(ctx: &Context, margin: Margin) -> egui::Frame {
    let t = Tokens::get();
    Container::new(ctx, Surface::ViewportStatus).frame(ctx, t.overlay, Side::Left).stroke(Stroke::NONE).inner_margin(margin)
}

fn status_area(ctx: &Context, id: &str, free: Rect) -> crate::container::Area {
    let t = Tokens::get();
    Container::new(ctx, Surface::ViewportStatus)
        .area(Id::unique(id))
        .movable(false)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(pos2(free.center().x, free.top() + t.space_8))
}

fn icon_button(ui: &mut Ui, item: &StatusItem, part: &str, icon: &str, flipped: bool, name: &str, hint: &str) -> egui::Response {
    let t = Tokens::get();
    let target = item.target(part);
    let (rect, _) = ui.allocate_exact_size(vec2(t.space_24, line_height(ui)), Sense::hover());
    let response = crate::button_at(ui, &target, rect, "", Button::Ghost);
    if response.clicked() {
        response.request_focus();
    }
    if response.hovered() {
        ui.painter().rect_filled(response.rect, t.control_radius, t.hover);
    }
    let glyph = Rect::from_center_size(response.rect.center(), vec2(t.space_16, t.space_16));
    if flipped {
        icons::paint_ink_flipped(ui.painter(), glyph, icon, t.text_dim);
    } else {
        icons::paint_icon(ui.painter(), glyph, icon, 1.0);
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    publish_target(&target, response.rect);
    publish_target(&item.target(&format!("{part}_glyph")), glyph);
    response.backing_on_hover_text(hint)
}

fn parts(ui: &mut Ui, item: &StatusItem, state: &mut StatusPresentation) -> DrawnParts {
    let t = Tokens::get();
    ui.spacing_mut().item_spacing.x = t.space_6;
    ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);

    let disc = t.space_24 - t.space_4;
    let (icon_rect, _) = ui.allocate_exact_size(vec2(disc, disc), Sense::hover());
    paint_kind_disc(ui.painter(), icon_rect, item.kind);
    publish_target(&item.target("icon"), icon_rect);

    let name_resp = ui.label(RichText::new(&item.name).font(type_face::semibold(t.font_label)).color(t.text));
    publish_target(&item.target("name"), name_resp.rect);

    let mut action = None;
    if !item.setting.is_empty() {
        let words = RichText::new(&item.setting).font(FontId::monospace(t.font_small)).color(t.text_dim);
        let setting_resp = if item.editable {
            let resp = crate::button(ui, words, Button::Ghost);
            state.owns(resp.id);
            if resp.clicked() {
                action = Some(StatusAction::Edit(item.id.clone()));
            }
            resp
        } else {
            ui.label(words)
        };
        publish_target(&item.target("setting"), setting_resp.rect);
    }

    let key = if item.has_key {
        let label = torno_ui_text::format("ui.viewport_status_key", &[("name", item.name.as_str())]);
        let resp = icon_button(ui, item, "key", "chevron", state.shows(item), &label, &label);
        state.owns(resp.id);
        Some((resp.id, resp.clicked()))
    } else {
        None
    };

    let clear_name = torno_ui_text::format("ui.viewport_status_clear", &[("name", item.name.as_str())]);
    let clear_hint = torno_ui_text::format("ui.viewport_status_clear_hint", &[("name", item.name.as_str())]);
    let close = icon_button(ui, item, "close", "close", false, &clear_name, &clear_hint);
    state.owns(close.id);
    if close.clicked() {
        action = Some(StatusAction::Clear(item.id.clone()));
    }

    DrawnParts { key, action }
}

/// Renders one viewport status pill and returns its bounding rect and any triggered action.
pub fn viewport_status_item(ui: &mut Ui, item: &StatusItem, state: &mut StatusPresentation) -> (Rect, Option<StatusAction>) {
    let t = Tokens::get();
    let margin = Margin::symmetric(t.space_8 as i8, t.space_4 as i8);
    let frame = pill_frame(ui.ctx(), margin);

    let font_height = |font: FontId| ui.painter().layout_no_wrap(" ".to_owned(), font, Color32::PLACEHOLDER).size().y;
    let height = line_height(ui).max(font_height(type_face::semibold(t.font_label))).max(font_height(FontId::monospace(t.font_small)));

    let shown = Container::show_backing(ui, frame, |ui| {
        ui.spacing_mut().interact_size.y = height;
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| parts(ui, item, state)).inner
    });

    let rect = shown.response.rect;
    let used = shown.inner;

    if let Some((key_id, pressed)) = used.key {
        let edit_action = matches!(used.action, Some(StatusAction::Edit(_)));
        if pressed || edit_action || state.shows(item) {
            state.return_to(key_id);
        }
        state.give_back(ui.ctx(), key_id);
        if pressed {
            if state.shows(item) {
                state.open_key = None;
            } else {
                state.open_key = Some(item.id.clone());
            }
        }
    }

    let whole = ui.interact(rect, Id::unique(item.target("item")), Sense::focusable_noninteractive());
    state.owns(whole.id);
    let enabled = ui.is_enabled();
    whole.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, format!("{} {}", item.name, item.setting)));
    if whole.has_focus() {
        ui.painter().rect_stroke(rect.expand(t.space_3), frame.corner_radius, ui.visuals().selection.stroke, StrokeKind::Outside);
    }
    publish_target(&item.target("item"), rect);

    (rect, used.action)
}

/// Renders a horizontal row of viewport status pills anchored at top-center of `free`, plus any open details card.
pub fn viewport_status_row(
    ctx: &Context,
    free: Rect,
    items: &[StatusItem],
    state: &mut StatusPresentation,
    mut key_contents: impl FnMut(&mut Ui, &str),
) -> Vec<StatusAction> {
    state.begin(items);
    if items.is_empty() {
        return Vec::new();
    }

    let t = Tokens::get();
    let mut actions = Vec::new();
    let mut open_item: Option<(String, Rect)> = None;

    let area = status_area(ctx, "viewport_status_row", free).show(ctx, |ui| {
        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = t.space_8;
            for item in items {
                let (rect, action) = viewport_status_item(ui, item, state);
                if state.shows(item) {
                    open_item = Some((item.id.clone(), rect));
                }
                if let Some(act) = action {
                    actions.push(act);
                }
            }
        });
    });

    let row_rect = area.response.rect;
    publish_rect("viewport_status:row", row_rect);
    publish_count("viewport_status:count", items.len() as f64);
    state.forget_lost_return();

    if let Some((id, item_rect)) = open_item {
        show_card(ctx, free, item_rect.left_bottom(), row_rect, &id, state, &mut key_contents);
    } else {
        state.card_closed();
    }

    actions
}

/// Displays the anchored key/details popover card beneath `anchor`, dismissing on outside clicks.
pub fn show_card(
    ctx: &Context,
    free: Rect,
    anchor: Pos2,
    owner: Rect,
    id: &str,
    state: &mut StatusPresentation,
    contents: &mut impl FnMut(&mut Ui, &str),
) {
    if state.live_details && state.suspended() {
        return;
    }

    let t = Tokens::get();
    let just_opened = state.card_opened(ctx, id);
    let menu_open = egui::Popup::is_any_open(ctx);

    let container = Container::new(ctx, Surface::Popup);
    let frame = container.frame(ctx, t.overlay, Side::Left).inner_margin(t.space_12);
    let shown = container
        .area(Id::unique("viewport_status_key"))
        .order(Order::Background)
        .movable(false)
        .fixed_pos(anchor + vec2(0.0, t.space_6))
        .show(ctx, |ui| container.show_frame(ui, frame, free, |ui| contents(ui, id)));

    let card = shown.inner.response.rect;
    publish_target("viewport_status:card", card);

    if !just_opened && !menu_open && !egui::Popup::is_any_open(ctx) {
        let clicked_outside =
            ctx.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|pos| !card.contains(pos) && !owner.contains(pos)));
        if clicked_outside {
            state.close_details();
        }
    }
}
