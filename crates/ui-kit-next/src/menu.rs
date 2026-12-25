// SPDX-License-Identifier: MIT OR Apache-2.0
//! Menus: rows, the buttons that open them, flyouts, long lists and the menus built on them.

mod build;
mod flyout;
mod item;
mod naming;
mod row;
mod scroll;
mod workspaces;

use egui::{Context, Frame, InnerResponse, Key, Layout, Modifiers, Response, Sense, Stroke, Ui, vec2};
use torno_theme::{BorderRole, Tokens};

pub use flyout::SUBMENU_CLOSE_DELAY;
pub use item::{Item, ItemIcon};
pub use naming::rename_menu;
pub use row::MenuItem;
pub use scroll::scroll_rows;
pub use workspaces::{WorkspaceMenu, WorkspaceStyle, workspace_menu};

use crate::container::{BackingPopup, BackingTooltipExt as _, Container, Surface};
use crate::{dimension, style, type_face, widget};

/// The width of a menu that lists commands.
pub const LIST_W: f32 = 250.0;

/// Building menus.
pub struct Menu;

/// What every menu does to its contents: rows touch and fill the width.
pub(crate) fn rows<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.with_layout(Layout::top_down_justified(egui::Align::Min), add).inner
}

impl Menu {
    pub fn frame() -> Frame {
        Container::menu_frame()
    }

    /// The menu a right click on `response` opens.
    pub fn context<R>(response: &Response, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        Container::new(&response.ctx, Surface::Popup).context_menu(response).frame(Self::frame()).show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
    }

    /// A menu drawn in place, in `frame`.
    pub fn show_frame<R>(ui: &mut Ui, frame: Frame, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        Container::show_backing(ui, frame, |ui| rows(ui, add))
    }

    /// A menu of `width` drawn in place.
    pub fn show<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
        Self::show_frame(ui, Self::frame(), |ui| {
            ui.set_width(dimension(width));
            add(ui)
        })
        .inner
    }

    pub fn separator(ui: &mut Ui) {
        let t = Tokens::get();
        let (rect, _) = ui.allocate_at_least(vec2(0.0, t.space_10 + 1.0), Sense::hover());
        let line = t.borders.stroke(BorderRole::Secondary, Stroke::new(style::LINE, t.dialog_rule));
        ui.painter().hline(rect.x_range(), rect.center().y, line);
    }

    pub fn heading(ui: &mut Ui, label: &str) {
        let t = Tokens::get();
        let (rect, _) = ui.allocate_at_least(vec2(0.0, t.space_24), Sense::hover());
        let shown = torno_ui_text::tr_label(label);
        let room = dimension(rect.width() - 2.0 * t.space_8);
        let galley = widget::line(ui, shown, type_face::semibold(t.font_small), t.dialog_label, room);
        let at = egui::pos2(rect.left() + t.space_8, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, t.dialog_label);
    }

    /// Arrow keys move `selected` through the rows that are `enabled`, wrapping; true when
    /// Enter picks the selected one.
    pub fn navigate(ctx: &Context, enabled: &[bool], selected: &mut Option<usize>) -> bool {
        let (down, up, enter) = ctx.input_mut(|i| {
            (
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown),
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        let usable: Vec<usize> = enabled.iter().enumerate().filter_map(|(k, on)| on.then_some(k)).collect();
        if usable.is_empty() {
            *selected = None;
            return false;
        }
        for _ in 0..down.min(usable.len()) {
            let after = selected.and_then(|now| usable.iter().find(|k| **k > now));
            *selected = after.or_else(|| usable.first()).copied();
        }
        for _ in 0..up.min(usable.len()) {
            let before = selected.and_then(|now| usable.iter().rev().find(|k| **k < now));
            *selected = before.or_else(|| usable.last()).copied();
        }
        enter && selected.is_some_and(|k| usable.contains(&k))
    }
}

/// A menu in the menu frame, drawn in place.
pub fn menu_frame<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Menu::show_frame(ui, Menu::frame(), add).inner
}

/// A plain row.
pub fn button(ui: &mut Ui, label: &str, icon: &str) -> Response {
    button_enabled(ui, label, icon, true)
}

pub fn button_enabled(ui: &mut Ui, label: &str, icon: &str, enabled: bool) -> Response {
    let mut row = MenuItem::new(label, label, icon);
    row.enabled = enabled;
    row.show(ui)
}

/// Draws one item of a list (heading, separator or action) and returns it when picked.
pub fn list_row(ui: &mut Ui, item: &Item) -> Option<Item> {
    list_row_lit(ui, item, false)
}

/// [`list_row`], highlighted when `lit`.
pub fn list_row_lit(ui: &mut Ui, item: &Item, lit: bool) -> Option<Item> {
    if item.is_sep() {
        Menu::separator(ui);
        return None;
    }
    if item.is_heading() {
        Menu::heading(ui, item.label.strip_prefix('#').unwrap_or(&item.label));
        return None;
    }
    let mut response = MenuItem::from_item(item, lit).show(ui);
    if let Some(tip) = &item.tip {
        response = response.on_backed_text(torno_ui_text::tr_label(tip));
    }
    (item.enabled && response.clicked()).then(|| item.clone())
}

/// The popup of `response` as a menu.
fn popup_of<'a>(response: &Response) -> BackingPopup<'a> {
    Container::new(&response.ctx, Surface::Popup).menu(response).frame(Menu::frame())
}
