// SPDX-License-Identifier: MIT OR Apache-2.0
//! Buttons that open a menu. Inside a menu they open a submenu beside it.
//!
//! A press on the button and a release over a row picks nothing: a row takes only clicks that
//! began on it.

use egui::containers::menu::{MenuConfig, SubMenu, SubMenuButton, is_in_menu, menu_style};
use egui::style::StyleModifier;
use egui::{Button, Color32, InnerResponse, Response, Stroke, Ui, WidgetText};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use super::{Menu, MenuItem, popup_of, rows};
use crate::container::Container;

/// The submenu's popup in the menu's clothes. With blur on it is left bare and the surface is
/// painted inside, over the backing.
fn submenu_config(blur: bool) -> MenuConfig {
    MenuConfig::new().style(StyleModifier::new(move |style| {
        menu_style(style);
        let t = Tokens::get();
        let frame = Menu::frame();
        let visuals = &mut style.visuals;
        visuals.menu_corner_radius = frame.corner_radius;
        if blur {
            visuals.window_fill = Color32::TRANSPARENT;
            visuals.window_stroke = Stroke::NONE;
            visuals.popup_shadow = egui::Shadow::NONE;
            style.spacing.menu_margin = egui::Margin::ZERO;
        } else {
            visuals.window_fill = t.dialog_body;
            visuals.window_stroke = frame.stroke;
            visuals.popup_shadow = frame.shadow;
            style.spacing.menu_margin = frame.inner_margin;
        }
    }))
}

impl Menu {
    /// A button that opens a menu.
    pub fn button<R>(ui: &mut Ui, label: impl Into<WidgetText>, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        let label: WidgetText = label.into();
        Self::button_with(
            ui,
            |ui, open| {
                if is_in_menu(ui) {
                    // As narrow as its words, not a full row: a narrow window then has room for
                    // the submenu beside it.
                    let words = label.text().to_owned();
                    let response = ui.add(Button::new(label).selected(open).right_text(SubMenuButton::arrow_atom(None)));
                    if ui.is_visible() {
                        publish_target(&format!("menu:{words}"), response.rect);
                    }
                    response
                } else {
                    ui.add(Button::new(label).selected(open))
                }
            },
            add,
        )
    }

    /// [`Self::button`] with a translated text.
    pub fn text<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        Self::button(ui, torno_ui_text::tr_label(label), add)
    }

    /// Opens a menu from whatever `button` draws; it is told whether the menu is open.
    pub fn button_with<R>(ui: &mut Ui, button: impl FnOnce(&mut Ui, bool) -> Response, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        let key = ui.next_auto_id().with("kit-menu-open");
        let was_open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
        let response = button(ui, was_open);
        let shown = if is_in_menu(ui) {
            let blur = crate::blur::enabled();
            let shown = SubMenu::new()
                .config(submenu_config(blur))
                .show(ui, &response, |ui| if blur { Container::show_backing(ui, Menu::frame(), |ui| rows(ui, add)).inner } else { rows(ui, add) });
            // A narrow window has no room beside the menu, so the two overlap. A submenu opened by
            // hovering stays behind, so the menu's rows can still be pressed; pressing its button
            // brings it forward.
            let front = key.with("front");
            let pressed = response.clicked() || response.is_pointer_button_down_on();
            let forward = pressed || (was_open && ui.data(|d| d.get_temp::<bool>(front)).unwrap_or(false));
            ui.data_mut(|d| d.insert_temp(front, forward && shown.is_some()));
            if let Some(shown) = &shown
                && !forward
            {
                ui.ctx().set_sublayer(shown.response.layer_id, ui.layer_id());
            }
            shown
        } else {
            popup_of(&response).show(|ui| rows(ui, add))
        };
        ui.data_mut(|d| d.insert_temp(key, shown.is_some()));
        InnerResponse::new(shown.map(|shown| shown.inner), response)
    }

    /// A row of `item` that opens a submenu.
    pub fn item_button<R>(ui: &mut Ui, item: &MenuItem<'_>, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        let mut row = *item;
        row.submenu = true;
        Self::button_with(
            ui,
            |ui, open| {
                row.highlighted |= open;
                row.show(ui)
            },
            add,
        )
    }
}
