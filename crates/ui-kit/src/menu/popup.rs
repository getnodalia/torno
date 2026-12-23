//! Buttons that open a menu.
use super::{Menu, MenuItem, flyout};
use crate::{Container, Surface};
use egui::menu::{MenuConfig, SubMenu, SubMenuButton, is_in_menu};
use egui::{Id, InnerResponse, Popup, PopupCloseBehavior, RectAlign, Response, Ui, WidgetText};

/// Where a menu opens from its button.
#[derive(Clone, Copy, PartialEq)]
enum From {
    /// Under it, or as a submenu when the button is itself in a menu.
    Button,
    /// At the side of a row of a menu drawn by hand.
    Row,
}

impl Menu {
    pub fn button<R>(ui: &mut Ui, label: impl Into<WidgetText>, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        let label = label.into();
        Self::button_with(
            ui,
            |ui, in_menu| {
                let mut button = egui::Button::new(label);
                if in_menu {
                    button = button.right_text(SubMenuButton::arrow_atom(None));
                }
                ui.add(button)
            },
            add,
        )
    }

    /// A button without a ground, for the middle of a line of text.
    pub fn text<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        Self::button_with(ui, |ui, _| crate::text_button(ui, label, true), add)
    }

    /// Any control as the button. It is told whether it is in a menu already.
    pub fn button_with<R>(ui: &mut Ui, button: impl FnOnce(&mut Ui, bool) -> Response, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        open(ui, From::Button, button, add)
    }

    /// A menu row that opens a flyout when it is pointed at.
    pub fn item_button<R>(ui: &mut Ui, item: &MenuItem<'_>, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        open(ui, From::Row, |ui, _| item.show(ui), add)
    }
}

/// The press that opens a menu is the button's until it is let go. A narrow menu can come up
/// under the pointer, and the release would pick whatever row is there.
struct Press {
    key: Id,
    opening: bool,
    held: bool,
}

impl Press {
    fn new(ui: &Ui, button: &Response, popup: Id) -> Self {
        let ctx = ui.ctx();
        let key = popup.with("opening_press");
        let just_opened = ctx.read_response(popup).is_none() || ctx.data(|data| data.get_temp(key)).unwrap_or(true);
        let (at, down, released) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.press_origin().or(pointer.interact_pos()), pointer.any_down(), pointer.any_released())
        });
        let on_button = at.is_some_and(|at| button.rect.contains(at));
        Self { key, opening: just_opened && !released, held: just_opened && on_button && (down || released) }
    }

    /// Notes, from inside the open menu, whether the next frame still belongs to the press.
    fn keep(&self, ui: &Ui) {
        ui.ctx().data_mut(|data| data.insert_temp(self.key, self.opening));
    }
}

fn open<R>(ui: &mut Ui, from: From, button: impl FnOnce(&mut Ui, bool) -> Response, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    let frame = Menu::frame();
    let outside = ui.style().clone();
    // egui makes a submenu's surface from the style, not from a frame.
    let style = ui.style_mut();
    style.spacing.menu_margin = frame.inner_margin;
    let visuals = &mut style.visuals;
    (visuals.window_fill, visuals.window_stroke) = (frame.fill, frame.stroke);
    (visuals.menu_corner_radius, visuals.popup_shadow) = (frame.corner_radius, frame.shadow);

    let in_menu = is_in_menu(ui);
    let response = button(ui, in_menu);
    let id = if in_menu { SubMenu::id_from_widget_id(response.id) } else { Popup::default_response_id(&response) };
    let press = Press::new(ui, &response, id);
    let rows = |ui: &mut Ui| {
        press.keep(ui);
        ui.spacing_mut().item_spacing.y = 0.0;
        let picked = ui.add_enabled_ui(!press.held, add).inner;
        Container::finish_content(ui, frame);
        picked
    };
    let host = Container::new(ui.ctx(), Surface::Popup);
    let inner = if in_menu {
        let mut submenu = host.submenu();
        if press.held {
            submenu = submenu.config(MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside));
        }
        let rows = Container::submenu_rows(ui.ctx(), id, rows);
        let shown = submenu.show(ui, &response, rows);
        shown.map(|shown| shown.inner)
    } else {
        let mut popup = host.menu(&response).frame(frame);
        if from == From::Row {
            popup = popup.open(flyout::is_open(ui, &response, id));
            // Until it has been measured it is taken to fit at the right.
            let size = popup.get_expected_size().unwrap_or_default();
            let at = Menu::flyout_at(ui.ctx().content_rect(), response.interact_rect, size, false);
            popup = popup.anchor(at).gap(0.0).align(RectAlign::BOTTOM_START).align_alternatives(&[]);
        }
        popup.show(rows).map(|shown| shown.inner)
    };
    ui.set_style(outside);
    InnerResponse { response, inner }
}
