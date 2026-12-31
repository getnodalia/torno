// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drop-down lists.

use egui::{AsIdSalt, Id, Key, Modifiers, PopupCloseBehavior, Rect, Response, Role, ScrollArea, Sense, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

use super::row_name;
use crate::actions::{Tone, paint_button};
use crate::container::value_hosts::{self, Menu};
use crate::preferences::page_card;
use crate::{disclosure, icons, settings_search, style, widget};

/// The tallest list, in steps of `space_24`.
const LIST_STEPS: f32 = 14.0;

pub(crate) fn publish_both(name: &str, rect: Rect) {
    publish_handle(name, rect.center());
    publish_rect(name, rect);
}

/// The closed box of a list: its current words and the arrow.
pub(super) fn combo(ui: &mut Ui, id: Id, width: f32, current: &str) -> Response {
    combo_with_icon(ui, id, width, current, None)
}

fn combo_with_icon(ui: &mut Ui, id: Id, width: f32, current: &str, icon: Option<&str>) -> Response {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(crate::dimension(width), t.control_height), Sense::hover());
    let response = widget::hand(ui.interact(rect, id, Sense::click()));
    if ui.is_rect_visible(rect) {
        let ink = paint_button(ui, rect, &response, Tone::Normal);
        let arrow = Rect::from_center_size(pos2(rect.right() - t.form_inset - style::ICON / 2.0, rect.center().y), vec2(style::ICON, style::ICON));
        let mut left = rect.left() + t.form_inset;
        if let Some(icon) = icon {
            let square = Rect::from_min_size(pos2(left, rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
            icons::paint_ink(ui.painter(), square, icon, ink);
            if ui.is_visible() {
                publish_rect(&format!("dialog:dropdown_icon:{icon}"), square);
            }
            left = square.right() + style::ICON_GAP;
        }
        let room = crate::dimension(arrow.left() - left - t.space_4);
        let galley = widget::line(ui, current, egui::FontId::proportional(t.font_label), ink, room);
        widget::paint_left(ui.painter(), rect.with_min_x(left), galley, ink);
        disclosure::dropdown_indicator(ui.painter(), arrow, ink);
    }
    let name = row_name(ui).unwrap_or_else(|| current.to_owned());
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, enabled, &name));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_value(current.to_owned()));
    response
}

/// One entry of a list.
pub(crate) fn entry(ui: &mut Ui, label: &str, icon: Option<&str>, selected: bool) -> Response {
    let t = Tokens::get();
    let lead = icon.map_or(0.0, |_| style::ICON + style::ICON_GAP);
    let words = widget::unwrapped(ui, label, egui::FontId::proportional(t.font_label), t.form_ink).size().x;
    let width = widget::available(ui).max((words + lead + 2.0 * t.space_8).ceil().min(t.form_card_width));
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.control_height), Sense::click());
    let response = widget::hand(response);
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        let (fill, wanted) = if selected {
            (t.selected_bg, crate::selection_ink(&t))
        } else if response.hovered() || response.has_focus() {
            (t.hover, t.form_ink)
        } else {
            (egui::Color32::TRANSPARENT, t.form_ink)
        };
        ui.painter().rect_filled(rect, radius, fill);
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
        let ink = if response.enabled() { wanted } else { t.form_dim };
        let mut left = rect.left() + t.space_8;
        if let Some(icon) = icon {
            let square = Rect::from_min_size(pos2(left, rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
            icons::paint_ink(ui.painter(), square, icon, ink);
            if ui.is_visible() && !selected {
                publish_rect(&format!("dialog:dropdown_icon:{icon}"), square);
            }
            left = square.right() + style::ICON_GAP;
        }
        let galley = widget::line(ui, label, egui::FontId::proportional(t.font_label), ink, crate::dimension(rect.right() - left - t.space_8));
        widget::paint_left(ui.painter(), rect.with_min_x(left), galley, ink);
        if response.has_focus() {
            ui.painter().rect_stroke(rect, radius, style::focus_ring(&t), StrokeKind::Inside);
        }
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
    response
}

/// How wide a box is: what there is, and in a settings card what its longest option needs.
fn box_width(ui: &Ui, options: &[&str]) -> f32 {
    let room = widget::available(ui);
    if !page_card::inside(ui) {
        return room;
    }
    let t = Tokens::get();
    let most = page_card::field_width(&t);
    let least = 7.0 * t.space_24;
    let font = egui::FontId::proportional(t.font_label);
    let words = options.iter().map(|option| widget::unwrapped(ui, option, font.clone(), t.form_ink).size().x).fold(0.0_f32, f32::max);
    let wanted = if options.is_empty() { most } else { (words + t.space_24 + t.space_16).ceil() };
    wanted.clamp(least, most).min(room)
}

#[derive(Default)]
struct Extras<'a> {
    /// A pick made with the keyboard takes the Enter that made it.
    keyboard_close: bool,
    preview: Option<&'a dyn Fn(&mut Ui, usize)>,
    icons: Option<&'a [(&'a str, &'a str)]>,
    targets: &'a [&'a str],
}

/// The box and its list; whether something was picked, even what was already there.
fn choose(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str], extras: &Extras<'_>) -> (Response, bool) {
    let t = Tokens::get();
    let shown: Vec<&str> = options.iter().map(|option| torno_ui_text::tr_label(option)).collect();
    settings_search::note_choices(ui, &shown);
    if let Some(current) = shown.get(*selected) {
        settings_search::note_current(ui, current);
    }
    if widget::left_out(ui, &shown) {
        return (settings_search::hidden_response(ui), false);
    }
    let width = box_width(ui, &shown);
    let current = shown.get(*selected).copied().unwrap_or("");
    let current_icon = extras.icons.and_then(|icons| icons.get(*selected)).map(|option| option.1);
    let box_id = ui.make_persistent_id(("kit-dropdown", id));
    let mut response = combo_with_icon(ui, box_id, width, current, current_icon);
    widget::publish_value(ui, &response);
    let row = widget::row_label(ui).to_owned();
    let menu = Menu { behaviour: PopupCloseBehavior::CloseOnClickOutside, width: Some(response.rect.width()), ..Menu::list(box_id.with("list")) };
    let trigger = response.clone();
    let chosen = value_hosts::menu(&trigger, menu, |ui| {
        let mut chosen = None;
        ScrollArea::vertical().max_height(LIST_STEPS * t.space_24).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = t.space_2;
            for (i, (label, key)) in shown.iter().zip(options).enumerate() {
                let icon = extras.icons.and_then(|icons| icons.get(i)).map(|option| option.1);
                let option = entry(ui, label, icon, *selected == i);
                let name = format!("dialog:{row}:{key}");
                if ui.is_visible() {
                    publish_both(&name, option.rect);
                    if let Some(target) = extras.targets.get(i).copied().filter(|target| !target.is_empty()) {
                        publish_both(target, option.rect);
                    }
                }
                if option.clicked() {
                    chosen = Some(i);
                    let by_keyboard = !ui.input(|input| input.pointer.any_click());
                    if extras.keyboard_close && by_keyboard {
                        ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
                    }
                    // A keyboard pick stays on the box; a pointer pick lets go, so what is
                    // typed next goes to the window.
                    if by_keyboard {
                        trigger.request_focus();
                    } else {
                        trigger.surrender_focus();
                    }
                    ui.close();
                }
                if let Some(preview) = extras.preview {
                    value_hosts::tip(option, |ui| {
                        preview(ui, i);
                        publish_rect(&format!("dialog:preview:{row}:{key}"), ui.min_rect());
                    });
                }
            }
        });
        chosen
    })
    .flatten();
    if let Some(i) = chosen.filter(|i| *i != *selected) {
        *selected = i;
        response.mark_changed();
    }
    (response, chosen.is_some())
}

/// One of `options`, from a list. The words are translated for display.
pub fn dropdown(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str]) -> Response {
    choose(ui, id, selected, options, &Extras::default()).0
}

pub(crate) fn dropdown_targeted(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str], targets: &[&str]) -> Response {
    choose(ui, id, selected, options, &Extras { targets, ..Extras::default() }).0
}

/// A [`dropdown`] where an Enter that picks goes no further.
pub fn dropdown_with_keyboard_close(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str]) -> Response {
    choose(ui, id, selected, options, &Extras { keyboard_close: true, ..Extras::default() }).0
}

/// A [`dropdown`] that draws `preview` beside the option under the pointer.
pub fn dropdown_previews(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str], preview: impl Fn(&mut Ui, usize)) -> Response {
    choose(ui, id, selected, options, &Extras { preview: Some(&preview), ..Extras::default() }).0
}

/// A [`dropdown`]; true when an option was picked, even the one already picked.
pub fn dropdown_picked(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str]) -> bool {
    choose(ui, id, selected, options, &Extras::default()).1
}

/// A [`dropdown`] of (words, icon name) pairs.
pub fn dropdown_icons(ui: &mut Ui, id: &str, selected: &mut usize, options: &[(&str, &str)]) -> Response {
    let words: Vec<&str> = options.iter().map(|option| option.0).collect();
    choose(ui, id, selected, &words, &Extras { icons: Some(options), ..Extras::default() }).0
}

fn menu_box(ui: &mut Ui, id: impl AsIdSalt, current: &str, width: f32, behaviour: PopupCloseBehavior, add: impl FnOnce(&mut Ui)) -> Response {
    let t = Tokens::get();
    let box_id = ui.make_persistent_id(id);
    settings_search::note_current(ui, current);
    let response = combo(ui, box_id, width, current);
    widget::publish_value(ui, &response);
    let menu = Menu { behaviour, width: Some(response.rect.width()), ..Menu::list(box_id.with("list")) };
    value_hosts::menu(&response, menu, |ui| {
        ScrollArea::vertical().max_height(LIST_STEPS * t.space_24).show(ui, add);
    });
    response
}

/// A box showing `current` with a list the caller fills.
pub fn dropdown_menu(ui: &mut Ui, id: impl AsIdSalt, current: &str, add: impl FnOnce(&mut Ui)) -> Response {
    let width = box_width(ui, &[]);
    menu_box(ui, id, current, width, PopupCloseBehavior::CloseOnClick, add)
}

/// A [`dropdown_menu`] of a given width; long words are cut.
pub fn bounded_dropdown_menu(ui: &mut Ui, id: impl AsIdSalt, current: &str, width: f32, add: impl FnOnce(&mut Ui)) -> Response {
    menu_box(ui, id, current, width, PopupCloseBehavior::CloseOnClick, add)
}

pub fn dropdown_menu_with_close_behavior(
    ui: &mut Ui,
    id: impl AsIdSalt,
    current: &str,
    close_behavior: PopupCloseBehavior,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let width = box_width(ui, &[]);
    menu_box(ui, id, current, width, close_behavior, add)
}

/// A [`dropdown_menu`] only as wide as its current words.
pub fn compact_dropdown_menu(ui: &mut Ui, id: impl AsIdSalt, current: &str, add: impl FnOnce(&mut Ui)) -> Response {
    let t = Tokens::get();
    let words = widget::unwrapped(ui, current, egui::FontId::proportional(t.font_label), t.form_ink).size().x.ceil();
    let width = (words + t.space_24 + t.space_8).min(widget::available(ui));
    menu_box(ui, id, current, width, PopupCloseBehavior::CloseOnClick, add)
}
