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
