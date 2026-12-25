// SPDX-License-Identifier: MIT OR Apache-2.0
//! The only place of the kit that opens a host of its own over the window.
//!
//! Provisional: it holds what the controls need until the containers package is written.

use egui::{Area, Context, Frame, Id, InnerResponse, Order, Popup, PopupCloseBehavior, Pos2, Rect, Response, Ui};

/// A framed popup at `at`, above everything, that does not take the keyboard. Returns what `add`
/// returned and where the popup is.
pub(crate) fn floating<R>(ctx: &Context, id: Id, at: Pos2, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let shown = Area::new(id).order(Order::Tooltip).fixed_pos(at).constrain(true).show(ctx, |ui| Frame::popup(ui.style()).show(ui, add).inner);
    (shown.inner, shown.response.rect)
}

/// A popup the click on `trigger` opens and closes, which stays open while what is inside is
/// used.
pub(crate) fn toggle<R>(trigger: &Response, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    Popup::from_toggle_button_response(trigger).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(add)
}

/// The menu a right click on `target` opens.
pub(crate) fn context_menu<R>(target: &Response, id: Id, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    Popup::context_menu(target).id(id).show(add).map(|shown| shown.inner)
}

/// A button named `words` that opens a menu.
pub(crate) fn menu_button<R>(ui: &mut Ui, words: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    ui.menu_button(words, add)
}

/// The popups of the value fields, the tables and the colour picker.
pub(crate) mod value_hosts {
    use egui::{Area, Context, Frame, Id, Key, Modifiers, Order, Popup, PopupCloseBehavior, Pos2, Rect, Response, Ui};

    /// A popup under the control that opens it.
    pub(crate) struct Menu {
        pub id: Id,
        pub behaviour: PopupCloseBehavior,
        pub width: Option<f32>,
        /// The margin inside the frame, if not the usual one.
        pub margin: Option<f32>,
        /// A list of entries, drawn and walked with the arrows as a menu.
        pub list: bool,
    }

    impl Menu {
        pub(crate) fn list(id: Id) -> Self {
            Self { id, behaviour: PopupCloseBehavior::CloseOnClick, width: None, margin: None, list: true }
        }

        pub(crate) fn panel(id: Id) -> Self {
            Self { id, behaviour: PopupCloseBehavior::CloseOnClickOutside, width: None, margin: None, list: false }
        }
    }

    /// Draws `add` while the popup of `trigger` is open; a click on `trigger` opens and closes it.
    /// Escape closes this popup alone, takes the key and gives the keyboard back to `trigger`.
    pub(crate) fn menu<R>(trigger: &Response, menu: Menu, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let mut popup = if menu.list { Popup::menu(trigger) } else { Popup::from_toggle_button_response(trigger) };
        popup = popup.id(menu.id).close_behavior(menu.behaviour);
        if let Some(width) = menu.width {
            popup = popup.width(width);
        }
        if let Some(margin) = menu.margin {
            popup = popup.frame(Frame::popup(&trigger.ctx.global_style()).inner_margin(margin));
        }
        let width = menu.width;
        popup
            .show(|ui| {
                if let Some(width) = width {
                    ui.set_width(crate::dimension(width));
                }
                let inner = add(ui);
                // After the content, so a menu inside (the text menu) takes its own Escape first.
                if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
                    ui.close();
                    trigger.request_focus();
                }
                inner
            })
            .map(|shown| shown.inner)
    }

    /// Whether the popup `id` is open.
    pub(crate) fn is_open(ctx: &Context, id: Id) -> bool {
        Popup::is_id_open(ctx, id)
    }

    /// Whether any popup is open.
    pub(crate) fn any_open(ctx: &Context) -> bool {
        Popup::is_any_open(ctx)
    }

    /// A framed box at `at`, over everything around it.
    pub(crate) fn float_box<R>(ctx: &Context, id: Id, at: Pos2, add: impl FnOnce(&mut Ui) -> R) -> Rect {
        Area::new(id)
            .order(Order::Foreground)
            .fixed_pos(at)
            .constrain(true)
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, add);
            })
            .response
            .rect
    }

    /// A tooltip drawn by `add` while the pointer rests on `response`.
    pub(crate) fn tip(response: Response, add: impl FnOnce(&mut Ui)) -> Response {
        response.on_hover_ui(|ui| {
            ui.set_max_width(nodalia_theme::size::TOOLTIP_MAX);
            add(ui);
        })
    }
}
