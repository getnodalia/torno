// SPDX-License-Identifier: MIT OR Apache-2.0
//! Live viewport navigation bar component: slot rendering, idle fade, overflow More menu,
//! slot popup menus, submenus, and bar/slot context menus.

use egui::{Key, Order, Rect, Response, Role, Sense, Ui, WidgetInfo};
use torno_ui_kit::{BackingTooltipExt as _, Container, Surface};

use super::navigation_menu::{inner_width, navigation_submenu};
use super::{
    NAV_FADE_SECONDS, NAV_HIDDEN_OPACITY, NAV_MORE_WIDTH, NAV_POPUP_GAP, NAV_POPUP_WIDTH, NavigationButton, NavigationEdge, NavigationIdle,
    NavigationKind, NavigationMenuRow, NavigationSize, navigation_button, navigation_button_editable, navigation_context, navigation_edit_outline,
    navigation_menu, navigation_menu_heading, navigation_menu_separator, navigation_opacity, navigation_separator, navigation_surface,
    navigation_tooltip,
};

/// Rendered view model for one slot in the live bar or Preferences customiser.
#[derive(Clone, Debug)]
pub struct SlotView<'a> {
    pub index: usize,
    pub id: &'a str,
    pub kind: NavigationKind,
    pub icon: &'a str,
    pub text: String,
    pub name: String,
    pub tip: String,
    pub key: Option<String>,
    pub selected: bool,
    pub enabled: bool,
    pub hidden: bool,
    pub show_text: bool,
    pub rect: Rect,
    pub alias: Option<&'a str>,
}

/// Localized labels for the overflow More button and bar/slot context menu entries.
#[derive(Clone, Debug, Default)]
pub struct BarLabels {
    pub more: String,
    pub customise: String,
    pub hide: String,
    pub reset: String,
    pub remove: String,
}

/// Complete frame description of the live navigation bar.
#[derive(Clone, Debug)]
pub struct Bar<'a> {
    pub rect: Rect,
    pub size: NavigationSize,
    pub edge: NavigationEdge,
    pub idle: NavigationIdle,
    pub active: bool,
    pub slots: Vec<SlotView<'a>>,
    pub overflow: Vec<SlotView<'a>>,
    pub more: Rect,
    pub labels: BarLabels,
}

/// Popup menu definition returned on demand when a menu slot is open.
#[derive(Clone, Debug, Default)]
pub struct Menu {
    pub entries: Vec<MenuEntry>,
    pub close_on_pick: bool,
}

/// One item inside a slot's popup [`Menu`].
#[derive(Clone, Debug)]
pub enum MenuEntry {
    Heading(String),
    Separator,
    Row(MenuRow),
    Percent { value: u32, label: String, target: String },
}

/// Clickable row inside a slot's popup [`Menu`] or submenu.
#[derive(Clone, Debug, Default)]
pub struct MenuRow {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub selected: bool,
    pub enabled: bool,
    pub detail: Option<String>,
    pub tip: Option<String>,
    pub target: String,
    pub submenu: Vec<MenuRow>,
}

impl MenuRow {
    /// Creates an enabled menu row with default optional metadata.
    pub fn new(id: impl Into<String>, label: impl Into<String>, icon: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: icon.into(),
            selected: false,
            enabled: true,
            detail: None,
            tip: None,
            target: target.into(),
            submenu: Vec::new(),
        }
    }
}

/// Context-menu action emitted from right-clicking the navigation bar or one of its slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextItem {
    Customise,
    Hide,
    Reset,
    Remove(usize),
}

/// User action emitted by [`show`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavAction {
    Slot(String),
    Item { menu: String, item: String },
    Percent { menu: String, tenths: u32 },
    Context(ContextItem),
}

/// Paints the pill surface and all `slots`, shared by the live bar (`editing: None`)
/// and Preferences preview (`editing: Some(selected_index)`).
pub fn paint_slots(
    ui: &mut Ui,
    rect: Rect,
    size: NavigationSize,
    edge: NavigationEdge,
    slots: &[SlotView<'_>],
    editing: Option<Option<usize>>,
) -> Vec<Response> {
    navigation_surface(ui, rect, size);
    let menu_open = slots.iter().any(|s| s.kind == NavigationKind::Menu && s.selected);
    let is_editing = editing.is_some();

    let mut responses = Vec::with_capacity(slots.len());
    for slot in slots {
        let response = ui
            .push_id(slot.index, |ui| {
                ui.scope(|ui| {
                    if slot.hidden {
                        ui.multiply_opacity(NAV_HIDDEN_OPACITY);
                    } else if !slot.enabled {
                        ui.multiply_opacity(ui.visuals().disabled_alpha);
                    }

                    let response = if slot.kind == NavigationKind::Separator {
                        navigation_separator(ui, slot.rect);
                        let sense = if is_editing { Sense::click_and_drag() } else { Sense::click() };
                        ui.interact(slot.rect, ui.scope_id().with("separator"), sense)
                    } else {
                        navigation_button_editable(
                            ui,
                            slot.rect,
                            NavigationButton {
                                id: slot.id,
                                label: &slot.text,
                                icon: slot.icon,
                                selected: slot.selected,
                                kind: slot.kind,
                                labels: slot.show_text,
                                menu: slot.kind == NavigationKind::Menu,
                            },
                            is_editing,
                        )
                    };

                    let chosen = editing.map_or(slot.selected, |selected| selected == Some(slot.index));
                    let enabled = ui.is_enabled();
                    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, chosen, &slot.name));
                    if is_editing {
                        navigation_edit_outline(ui, slot.rect, slot.hidden, chosen);
                    }
                    if !menu_open {
                        navigation_tooltip(&response, rect, edge, &slot.tip, slot.key.as_deref());
                    }
                    response
                })
                .inner
            })
            .inner;
        responses.push(response);
    }
    responses
}

fn attach_bar_context(response: &Response, labels: &BarLabels, action: &mut Option<NavAction>) {
    navigation_context(response, |ui| {
        for (id, text, item) in [
            ("customise", labels.customise.as_str(), ContextItem::Customise),
            ("hide", labels.hide.as_str(), ContextItem::Hide),
            ("reset", labels.reset.as_str(), ContextItem::Reset),
        ] {
            let row = NavigationMenuRow::new(id, text, "").show(ui);
            torno_ui_registry::publish_target(&format!("nav:context:{id}"), row.rect);
            if row.clicked() {
                *action = Some(NavAction::Context(item));
                ui.close();
            }
        }
    });
}

fn attach_slot_context(response: &Response, index: usize, labels: &BarLabels, action: &mut Option<NavAction>) {
    if index == usize::MAX {
        attach_bar_context(response, labels, action);
        return;
    }
    navigation_context(response, |ui| {
        let row = NavigationMenuRow::new("remove", &labels.remove, "").show(ui);
        torno_ui_registry::publish_target("nav:context:remove", row.rect);
        if row.clicked() {
            *action = Some(NavAction::Context(ContextItem::Remove(index)));
            ui.close();
        }
    });
}

fn publish_slot_handle(slot: &SlotView<'_>, rect: Rect) {
    torno_ui_registry::publish_target(&format!("nav:slot:{}", slot.id), rect);
    if let Some(alias) = slot.alias {
        torno_ui_registry::publish_handle(alias, rect.center());
    }
}

fn span_anchor(bar_rect: Rect, edge: NavigationEdge, item_rect: Rect) -> Rect {
    if edge.is_side() {
        Rect::from_x_y_ranges(bar_rect.x_range(), item_rect.y_range())
    } else {
        Rect::from_x_y_ranges(item_rect.x_range(), bar_rect.y_range())
    }
}

fn render_menu_row(ui: &mut Ui, row: &MenuRow, picked: &mut Option<String>) {
    let mut response = NavigationMenuRow {
        id: &row.id,
        label: &row.label,
        icon: &row.icon,
        selected: row.selected,
        enabled: row.enabled,
        detail: row.detail.as_deref(),
        submenu: !row.submenu.is_empty(),
    }
    .show(ui);
    if let Some(tip) = &row.tip {
        response = response.backing_on_hover_text(tip);
    }
    if !row.target.is_empty() {
        torno_ui_registry::publish_target(&row.target, response.rect);
    }

    if row.submenu.is_empty() {
        if response.clicked() && row.enabled {
            *picked = Some(row.id.clone());
        }
    } else {
        navigation_submenu(ui, &response, |ui| {
            for sub in &row.submenu {
                let mut sub_resp = NavigationMenuRow {
                    id: &sub.id,
                    label: &sub.label,
                    icon: &sub.icon,
                    selected: sub.selected,
                    enabled: sub.enabled,
                    detail: sub.detail.as_deref(),
                    submenu: false,
                }
                .show(ui);
                if let Some(tip) = &sub.tip {
                    sub_resp = sub_resp.backing_on_hover_text(tip);
                }
                if !sub.target.is_empty() {
                    torno_ui_registry::publish_target(&sub.target, sub_resp.rect);
                }
                if sub_resp.clicked() && sub.enabled {
                    *picked = Some(sub.id.clone());
                    ui.close();
                }
            }
        });
    }
}

/// Renders the live navigation bar, manages its open popup/overflow/context menus,
/// and returns any user action triggered on this frame.
pub fn show(ui: &mut Ui, bar: &Bar<'_>, menu: impl FnOnce(&str) -> Menu) -> Option<NavAction> {
    if !bar.rect.is_positive() {
        return None;
    }

    torno_ui_registry::publish_rect("nav:outer", bar.rect);
    let state_id = ui.scope_id().with("navigation_bar_menu");
    let mut open: String = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();

    let awake = bar.active || !open.is_empty() || ui.rect_contains_pointer(bar.rect);
    let target_opacity = navigation_opacity(bar.idle, awake);
    let opacity = if bar.idle == NavigationIdle::Hide {
        let time = if awake { NAV_FADE_SECONDS } else { 0.0 };
        ui.ctx().animate_value_with_time(state_id.with("opacity"), target_opacity, time)
    } else {
        target_opacity
    };

    let mut action: Option<NavAction> = None;
    let background = ui.interact(bar.rect, state_id.with("background"), Sense::click());
    attach_bar_context(&background, &bar.labels, &mut action);

    let mut anchor = Rect::NOTHING;

    ui.scope(|ui| {
        ui.set_opacity(opacity);

        let decorated: Vec<SlotView<'_>> = bar
            .slots
            .iter()
            .map(|slot| {
                let mut view = slot.clone();
                view.selected = slot.selected || open == slot.id;
                view
            })
            .collect();

        let responses = paint_slots(ui, bar.rect, bar.size, bar.edge, &decorated, None);
        for (slot, response) in decorated.iter().zip(responses) {
            publish_slot_handle(slot, response.rect);
            attach_slot_context(&response, slot.index, &bar.labels, &mut action);

            if response.clicked() {
                match slot.kind {
                    NavigationKind::Separator => {}
                    NavigationKind::Menu => {
                        if open == slot.id {
                            open.clear();
                        } else {
                            open = slot.id.to_owned();
                        }
                    }
                    _ => {
                        action = Some(NavAction::Slot(slot.id.to_owned()));
                    }
                }
            }
            if open == slot.id {
                anchor = span_anchor(bar.rect, bar.edge, response.rect);
            }
        }

        if bar.more.is_positive() {
            let more_selected = open == "more" || bar.overflow.iter().any(|slot| slot.id == open);
            let more_resp = navigation_button(
                ui,
                bar.more,
                NavigationButton {
                    id: "more",
                    label: &bar.labels.more,
                    icon: "dots",
                    selected: more_selected,
                    kind: NavigationKind::Menu,
                    labels: false,
                    menu: false,
                },
            );
            if open.is_empty() {
                navigation_tooltip(&more_resp, bar.rect, bar.edge, &bar.labels.more, None);
            }
            torno_ui_registry::publish_target("nav:more", more_resp.rect);
            attach_bar_context(&more_resp, &bar.labels, &mut action);
            if more_resp.clicked() {
                if open == "more" {
                    open.clear();
                } else {
                    open = "more".to_owned();
                }
            }
            if open == "more" || bar.overflow.iter().any(|slot| slot.id == open) {
                anchor = span_anchor(bar.rect, bar.edge, more_resp.rect);
            }
        }
    });

    if !open.is_empty() && anchor.is_positive() {
        let ctx = ui.ctx().clone();
        let nested_open = egui::Popup::is_any_open(&ctx);
        let (pivot, at) = bar.edge.popup(anchor, NAV_POPUP_GAP);

        if open == "more" {
            let shown = Container::new(&ctx, Surface::Popup).area(state_id.with("popup")).order(Order::Foreground).pivot(pivot).fixed_pos(at).show(
                &ctx,
                |ui| {
                    navigation_menu(ui, NAV_MORE_WIDTH, |ui| {
                        for slot in &bar.overflow {
                            if slot.kind == NavigationKind::Separator {
                                let sep = ui.scope(navigation_menu_separator).response;
                                publish_slot_handle(slot, sep.rect);
                            } else {
                                let row_resp = NavigationMenuRow {
                                    id: slot.id,
                                    label: &slot.name,
                                    icon: slot.icon,
                                    selected: slot.selected && slot.kind != NavigationKind::Action,
                                    enabled: slot.enabled,
                                    detail: None,
                                    submenu: slot.kind == NavigationKind::Menu,
                                }
                                .show(ui);
                                publish_slot_handle(slot, row_resp.rect);
                                attach_slot_context(&row_resp, slot.index, &bar.labels, &mut action);
                                if row_resp.clicked() {
                                    if slot.kind == NavigationKind::Menu {
                                        open = slot.id.to_owned();
                                    } else {
                                        action = Some(NavAction::Slot(slot.id.to_owned()));
                                        open.clear();
                                    }
                                }
                            }
                        }
                    });
                },
            );

            let dismissed = ctx.input(|i| {
                i.key_pressed(Key::Escape)
                    || (!nested_open
                        && i.pointer.any_pressed()
                        && i.pointer.press_origin().is_some_and(|p| !shown.response.rect.contains(p) && !bar.rect.contains(p)))
            });
            if dismissed {
                open.clear();
            }
        } else {
            let slot_id = open.clone();
            let contents = menu(&slot_id);
            if contents.entries.is_empty() {
                open.clear();
            } else {
                let mut picked: Option<String> = None;
                let shown =
                    Container::new(&ctx, Surface::Popup).area(state_id.with("popup")).order(Order::Foreground).pivot(pivot).fixed_pos(at).show(
                        &ctx,
                        |ui| {
                            navigation_menu(ui, NAV_POPUP_WIDTH, |ui| {
                                let _ = inner_width(NAV_POPUP_WIDTH);
                                for entry in &contents.entries {
                                    match entry {
                                        MenuEntry::Heading(title) => navigation_menu_heading(ui, title),
                                        MenuEntry::Separator => navigation_menu_separator(ui),
                                        MenuEntry::Percent { value, label, target } => {
                                            let mut percent = *value as f32 / 10.0;
                                            let field =
                                                torno_ui_kit::number_field(ui, &mut percent, 5.0..=3200.0, 1.0, " %").backing_on_hover_text(label);
                                            torno_ui_registry::publish_target(target, field.rect);
                                            if field.changed() {
                                                action = Some(NavAction::Percent { menu: slot_id.clone(), tenths: (percent * 10.0).round() as u32 });
                                            }
                                        }
                                        MenuEntry::Row(row) => render_menu_row(ui, row, &mut picked),
                                    }
                                }
                            });
                        },
                    );

                if let Some(item) = picked {
                    action = Some(NavAction::Item { menu: slot_id, item });
                    if contents.close_on_pick {
                        open.clear();
                    }
                } else {
                    let dismissed = ctx.input(|i| {
                        i.key_pressed(Key::Escape)
                            || (!nested_open
                                && i.pointer.any_pressed()
                                && i.pointer.press_origin().is_some_and(|p| !shown.response.rect.contains(p) && !bar.rect.contains(p)))
                    });
                    if dismissed {
                        open.clear();
                    }
                }
            }
        }
    }

    if open.is_empty() {
        ui.data_mut(|d| d.remove::<String>(state_id));
    } else {
        ui.data_mut(|d| d.insert_temp(state_id, open));
    }

    action
}

#[cfg(test)]
#[path = "nav_bar_tests.rs"]
mod tests;
