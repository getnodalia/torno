// SPDX-License-Identifier: MIT OR Apache-2.0
//! Menu containers, keyboard list navigation, separators, headings, and item rows.

mod build;
mod flyout;
mod item;
mod naming;
mod row;
mod scroll;
mod workspaces;

pub use flyout::SUBMENU_CLOSE_DELAY;
pub use item::{Item, ItemIcon};
pub use naming::rename_menu;
pub use row::{MenuItem, SearchBadge, find_query_match};
pub use scroll::scroll_rows;
pub use workspaces::{WorkspaceMenu, WorkspaceStyle, workspace_menu};

use egui::{Align, Context, Frame, InnerResponse, Key, Layout, Modifiers, Response, Sense, Stroke, Ui, pos2, vec2};
use torno_theme::{BorderRole, Tokens};

use crate::container::{BackingPopup, BackingTooltipExt as _, Container, Surface};
use crate::{dimension, style, type_face, widget};

/// Default width of a list-based popup menu in points.
pub const LIST_W: f32 = 250.0;

/// Entry points for popup menus, menu separators, headings, and keyboard navigation.
pub struct Menu;

impl Menu {
    /// Standard menu surface frame derived from [`Container::menu_frame`].
    pub fn frame() -> Frame {
        Container::menu_frame()
    }

    /// Attaches a context menu to `response` backed by blurred surface chrome.
    pub fn context<R>(response: &Response, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        Container::new(&response.ctx, Surface::Popup).context_menu(response).frame(Self::frame()).show(|ui| rows(ui, add))
    }

    /// Renders menu rows inside an explicit `frame` with backdrop support.
    pub fn show_frame<R>(ui: &mut Ui, frame: Frame, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let shown = Container::show_backing(ui, frame, |inner| rows(inner, add));
        crate::container::inset_line(ui.painter(), shown.response.rect, frame.corner_radius, frame.stroke.width);
        shown
    }

    /// Renders a fixed-width menu block inside the standard menu frame.
    pub fn show<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
        Self::show_frame(ui, Self::frame(), |inner| {
            inner.set_width(dimension(width));
            add(inner)
        })
        .inner
    }

    /// Draws a centered hairline divider between groups of menu items.
    pub fn separator(ui: &mut Ui) {
        let tokens = Tokens::get();
        let width = widget::available(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(width, tokens.space_10 + 1.0), Sense::hover());
        if ui.is_rect_visible(rect) {
            let mid_y = rect.center().y;
            let stroke = tokens.borders.stroke(BorderRole::Secondary, Stroke::new(style::LINE, tokens.dialog_rule));
            ui.painter().line_segment([pos2(rect.left(), mid_y), pos2(rect.right(), mid_y)], stroke);
        }
    }

    /// Draws a compact non-interactive section heading inside a menu.
    pub fn heading(ui: &mut Ui, label: &str) {
        let tokens = Tokens::get();
        let width = widget::available(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(width, tokens.space_24), Sense::hover());
        if ui.is_rect_visible(rect) {
            let inset = tokens.space_8;
            let text_rect = rect.shrink2(vec2(inset, 0.0));
            let translated = torno_ui_text::tr_label(label);
            let galley = widget::line(ui, translated, type_face::semibold(tokens.font_small), tokens.dialog_label, dimension(text_rect.width()));
            widget::paint_left(ui.painter(), text_rect, galley, tokens.dialog_label);
        }
    }

    /// Handles Up/Down/Enter keyboard navigation across a slice of item enabled flags.
    ///
    /// Returns `true` when Enter activated an enabled selection.
    pub fn navigate(ctx: &Context, enabled: &[bool], selected: &mut Option<usize>) -> bool {
        let (down, up, enter) = ctx.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
                input.consume_key(Modifiers::NONE, Key::Enter),
            )
        });

        let total = enabled.len();
        if total == 0 || !enabled.iter().any(|&ok| ok) {
            *selected = None;
            return false;
        }

        if down {
            *selected = step_enabled(enabled, *selected, true);
        } else if up {
            *selected = step_enabled(enabled, *selected, false);
        }

        enter && selected.is_some_and(|idx| enabled.get(idx).copied().unwrap_or(false))
    }
}

fn step_enabled(enabled: &[bool], current: Option<usize>, forward: bool) -> Option<usize> {
    let len = enabled.len();
    if len == 0 {
        return None;
    }
    let start = match current {
        Some(idx) if idx < len => {
            if forward {
                (idx + 1) % len
            } else {
                (idx + len - 1) % len
            }
        }
        _ => {
            if forward {
                0
            } else {
                len - 1
            }
        }
    };
    for offset in 0..len {
        let idx = if forward { (start + offset) % len } else { (start + len - offset) % len };
        if enabled.get(idx).copied().unwrap_or(false) {
            return Some(idx);
        }
    }
    None
}

/// Renders menu contents inside the standard menu frame.
/// The whole menu, frame included, is [`LIST_W`] wide: owners place it by that width.
pub fn menu_frame<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let edge = Menu::frame().total_margin().sum().x;
    Menu::show(ui, LIST_W - edge, add)
}

/// Draws an enabled menu row with a label and icon.
pub fn button(ui: &mut Ui, label: &str, icon: &str) -> Response {
    button_enabled(ui, label, icon, true)
}

/// Draws a menu row with explicit enabled state.
pub fn button_enabled(ui: &mut Ui, label: &str, icon: &str, enabled: bool) -> Response {
    let mut row = MenuItem::new(label, label, icon);
    row.enabled = enabled;
    row.show(ui)
}

/// Draws a data-driven menu [`Item`] in its unhighlighted resting state.
pub fn list_row(ui: &mut Ui, item: &Item) -> Option<Item> {
    list_row_lit(ui, item, false)
}

/// Draws a data-driven menu [`Item`] with optional keyboard highlight, returning a clone when clicked.
pub fn list_row_lit(ui: &mut Ui, item: &Item, lit: bool) -> Option<Item> {
    if item.is_sep() {
        Menu::separator(ui);
        return None;
    }
    if item.is_heading() {
        Menu::heading(ui, &item.label);
        return None;
    }

    let mut response = MenuItem::from_item(item, lit).show(ui);
    if let Some(tip) = item.tip.as_deref().filter(|text| !text.is_empty()) {
        response = response.on_backed_text(torno_ui_text::tr_label(tip));
    }
    if item.enabled && response.clicked() { Some(item.clone()) } else { None }
}

/// Lays out menu rows vertically with zero inter-row spacing and full-width justification.
pub(crate) fn rows<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.with_layout(Layout::top_down_justified(Align::Min), add).inner
}

/// Builds the popup backing used when opening a top-level menu from `response`.
pub(super) fn popup_of<'a>(response: &Response) -> BackingPopup<'a> {
    Container::new(&response.ctx, Surface::Popup).menu(response).frame(Menu::frame())
}
