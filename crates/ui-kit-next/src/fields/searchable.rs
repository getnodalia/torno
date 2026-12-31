// SPDX-License-Identifier: MIT OR Apache-2.0
//! A list with a search box over it.

use egui::{Id, PopupCloseBehavior, Response, Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use super::cells::searching;
use super::dropdown::{combo, entry, publish_both};
use super::text::Ground;
use crate::actions::{Tone, paint_button};
use crate::container::value_hosts::{self, Menu};
use crate::{BackingTooltipExt as _, icons, style, widget};

/// The height of the list, in steps of `space_24`.
const LIST_STEPS: f32 = 10.0;

pub struct SearchOption<'a> {
    pub value: &'a str,
    pub label: &'a str,
    /// The name it is published under, if not that of its row and label.
    pub handle: Option<&'a str>,
}

struct List<'a> {
    current: &'a str,
    options: &'a [SearchOption<'a>],
    custom: Option<&'a str>,
    pending: Option<&'a str>,
}

fn contents(ui: &mut Ui, trigger: &Response, row: &str, filter: &mut String, list: &List<'_>) -> Option<String> {
    let t = Tokens::get();
    let search = trigger.id.with("search");
    let asked = search.with("focused");
    let hint = torno_ui_text::tr_label("Search");
    let found = searching(ui, search, filter, hint, widget::available(ui), Ground::Input, None);
    if !ui.data(|d| d.get_temp::<bool>(asked)).unwrap_or(false) {
        found.request_focus();
        if found.has_focus() {
            ui.data_mut(|d| d.insert_temp(asked, true));
        }
    }
    if ui.is_visible() {
        publish_both(&format!("dialog:{row} search"), found.rect);
    }
    let needle = filter.trim().to_lowercase();
    let mut picked = None;
    let height = LIST_STEPS * t.space_24;
    ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(ui, |ui| {
        for option in list.options.iter().filter(|o| needle.is_empty() || o.label.to_lowercase().contains(&needle)) {
            let chosen = option.value == list.current || option.label == list.current;
            let response = entry(ui, option.label, None, chosen);
            if ui.is_visible() {
                let name = option.handle.map_or_else(|| format!("dialog:{row}:{}", option.label), str::to_owned);
                publish_both(&name, response.rect);
            }
            if response.clicked() {
                picked = Some(option.value.to_owned());
            }
        }
        if let Some(custom) = list.custom {
            let response = entry(ui, custom, None, false);
            if ui.is_visible() {
                publish_both(&format!("dialog:{row} file"), response.rect);
            }
            if response.clicked() {
                picked = Some(filter.trim().to_owned());
            }
        }
        if let Some(pending) = list.pending {
            ui.label(egui::RichText::new(pending).size(t.font_small).color(t.form_dim));
        }
    });
    if picked.is_some() {
        trigger.request_focus();
        ui.close();
    }
    picked
}

fn open_list(trigger: &Response, row: &str, filter: &mut String, list: &List<'_>) -> Option<String> {
    let t = Tokens::get();
    let popup = trigger.id.with("list");
    let width = trigger.rect.width().max(t.form_card_width);
    let menu = Menu { width: Some(width), behaviour: PopupCloseBehavior::CloseOnClickOutside, ..Menu::panel(popup) };
    let picked = value_hosts::menu(trigger, menu, |ui| contents(ui, trigger, row, filter, list)).flatten();
    if !value_hosts::is_open(&trigger.ctx, popup) {
        trigger.ctx.data_mut(|d| d.remove::<bool>(trigger.id.with("search").with("focused")));
    }
    picked
}

/// A box showing `current`, with a searched list under it. Returns the value picked.
pub fn searchable_dropdown(
    ui: &mut Ui,
    id: &str,
    current: &str,
    filter: &mut String,
    options: &[SearchOption<'_>],
    custom: Option<&str>,
    pending: Option<&str>,
) -> Option<String> {
    let box_id = ui.make_persistent_id(("kit-searchable", id));
    let width = widget::available(ui);
    let response = combo(ui, box_id, width, current);
    widget::publish_value(ui, &response);
    let row = widget::row_label(ui).to_owned();
    open_list(&response, &row, filter, &List { current, options, custom, pending })
}

/// A square button with an icon that opens a searched list. Its id is fixed: one for each `Ui`.
pub fn searchable_icon_dropdown(ui: &mut Ui, icon: &'static str, label: &str, filter: &mut String, options: &[SearchOption<'_>]) -> Option<String> {
    let t = Tokens::get();
    let box_id: Id = ui.scope_id().with("kit-searchable-icon");
    let (rect, _) = ui.allocate_exact_size(vec2(t.control_height, t.control_height), Sense::hover());
    let response = widget::hand(ui.interact(rect, box_id, Sense::click()));
    let name = torno_ui_text::tr_label(label);
    if ui.is_rect_visible(rect) {
        let ink = paint_button(ui, rect, &response, Tone::Normal);
        let square =
            egui::Rect::from_min_size(pos2(rect.center().x - style::ICON / 2.0, rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
        icons::paint_ink(ui.painter(), square, icon, ink);
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    if ui.is_visible() {
        publish_rect(&format!("dialog:button:{label}"), rect);
        torno_ui_registry::publish_handle(&format!("dialog:button:{label}"), rect.center());
    }
    let row = widget::row_label(ui).to_owned();
    let picked = open_list(&response, &row, filter, &List { current: "", options, custom: None, pending: None });
    response.on_backed_text(name.to_owned());
    picked
}
