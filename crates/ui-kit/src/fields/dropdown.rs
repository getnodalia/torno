//! The list that drops from its current choice.
use crate::{Container, container, dimension, form, icons, label, row_height, settings_search};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, AsIdSalt, Color32, ComboBox, FontId, IdSalt, Key, Layout, Modifiers, PointerButton, PopupCloseBehavior, Rect, Response, Role,
    TextWrapMode, Ui, WidgetText, pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};
use torno_ui_text::tr_label;

/// How wide a dropdown is.
#[derive(Clone, Copy)]
enum Width {
    /// The room there is.
    Row,
    /// Its current choice.
    Text,
    /// This much; longer choices are cut, in the list too.
    Exactly(f32),
}

/// A dropdown before it is drawn.
struct Dropdown<'a> {
    current: &'a str,
    /// Drawn before the current choice.
    icon: Option<&'a str>,
    width: Width,
    close: PopupCloseBehavior,
}

impl<'a> Dropdown<'a> {
    fn new(current: &'a str) -> Self {
        Self { current, icon: None, width: Width::Row, close: PopupCloseBehavior::CloseOnClick }
    }

    fn show(self, ui: &mut Ui, id: impl AsIdSalt, list: impl FnOnce(&mut Ui)) -> Response {
        if let Some(hidden) = left_out(ui, self.current) {
            return hidden;
        }
        let response = match self.width {
            Width::Exactly(width) => {
                let width = dimension(width);
                let place = |ui: &mut Ui| {
                    ui.set_width(width);
                    self.place(ui, id, width, |ui| {
                        ui.set_max_width(width);
                        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                        list(ui);
                    })
                };
                ui.allocate_ui_with_layout(vec2(width, row_height()), Layout::left_to_right(Align::Center), place).inner
            }
            Width::Row => {
                let width = dimension(ui.available_width());
                self.place(ui, id, width, list)
            }
            Width::Text => {
                let width = self.text_width(ui);
                self.place(ui, id, width, list)
            }
        };
        if let Some(icon) = self.icon {
            paint_icon(ui, response.rect, icon);
        }
        form::publish(ui, &response, Role::ComboBox);
        self.announce(ui, &response);
        response
    }

    fn place(&self, ui: &mut Ui, id: impl AsIdSalt, width: f32, list: impl FnOnce(&mut Ui)) -> Response {
        let widget = ui.make_persistent_id(IdSalt::new(&id));
        let text = if self.icon.is_some() { WidgetText::from(after_icon(self.current)) } else { self.current.into() };
        let mut combo = drop_box(ComboBox::from_id_salt(id), width).selected_text(text).close_behavior(self.close);
        if matches!(self.width, Width::Exactly(_)) {
            combo = combo.truncate();
        }
        let shown = container::show_combo(ui, widget, combo, list);
        if shown.inner.is_some() {
            keep_escape(ui, &shown.response);
        }
        shown.response
    }

    /// The current choice with the arrow after it.
    fn text_width(&self, ui: &Ui) -> f32 {
        let t = Tokens::get();
        let text = ui.painter().layout_no_wrap(self.current.to_owned(), FontId::proportional(t.font_label), Color32::PLACEHOLDER);
        text.size().x + t.space_24 + t.space_8
    }

    /// The row's name and the whole current choice, however little of it shows. Without a row the
    /// choice is the name.
    fn announce(&self, ui: &Ui, response: &Response) {
        let name = Some(label(ui)).filter(|row| !row.trim().is_empty()).map_or(self.current, tr_label);
        super::announce(ui, response, Role::ComboBox, name, self.current);
    }
}

/// A stand-in while a search of the preferences goes over a control that it does not show. A dialog
/// that is measured before it shows is not that: without its controls it would come out too small.
pub(super) fn left_out(ui: &mut Ui, current: &str) -> Option<Response> {
    settings_search::note_current(ui, current);
    let no_hit = |ui: &Ui| settings_search::suppress_chrome(ui) && !settings_search::texts_hit(ui, &[current]);
    let out = settings_search::querying(ui) && (!ui.is_visible() || no_hit(ui));
    out.then(|| settings_search::hidden_response(ui))
}

/// The size and arrow every list drops from.
pub(super) fn drop_box(combo: ComboBox, width: f32) -> ComboBox {
    let t = Tokens::get();
    let arrow = move |ui: &Ui, rect: Rect, _: &egui::style::WidgetVisuals, _: bool| crate::dropdown_indicator(ui.painter(), rect, t.text_dim);
    combo.width(width).height(t.space_24 * 14.0).icon(arrow)
}

/// Escape closed the list of `response`: it goes no further, and the keyboard is back at the box.
pub(super) fn keep_escape(ui: &Ui, response: &Response) {
    if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        response.request_focus();
    }
}

/// `text` with room before it for an icon.
fn after_icon(text: &str) -> LayoutJob {
    let t = Tokens::get();
    let mut job = LayoutJob::default();
    job.append(text, t.space_16 + t.space_6, TextFormat::simple(FontId::proportional(t.font_label), t.form_ink));
    job
}

fn paint_icon(ui: &Ui, choice: Rect, icon: &str) {
    let t = Tokens::get();
    let left = pos2(choice.left() + ui.spacing().button_padding.x, choice.center().y - t.space_8);
    let place = Rect::from_min_size(left, vec2(t.space_16, t.space_16));
    icons::paint_ink(ui.painter(), place, icon, t.form_ink);
    publish_rect(&format!("dialog:dropdown_icon:{icon}"), place);
}

/// Draws `options` as the choices of a list, and calls `each` with the response of every one.
fn choices(ui: &mut Ui, row: &str, selected: &mut usize, options: &[&str], mut each: impl FnMut(&mut Ui, usize, &Response)) {
    for (index, option) in options.iter().enumerate() {
        let response = ui.selectable_value(selected, index, tr_label(option));
        publish_target(&format!("dialog:{row}:{option}"), response.rect);
        each(ui, index, &response);
    }
}

/// A list of `options` in which one is `selected`.
pub fn dropdown(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str]) -> Response {
    listed(ui, id, selected, options, |_, _, _| {})
}

fn listed(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str], each: impl FnMut(&mut Ui, usize, &Response)) -> Response {
    let current = options.get(*selected).map_or("", |option| tr_label(option));
    let row = label(ui).to_owned();
    Dropdown::new(current).show(ui, id, |ui| choices(ui, &row, selected, options, each))
}

/// [`dropdown`] that also closes when the choice is made with the keyboard or a screen reader. The
/// keyboard goes back to the box, and that Enter does not submit the form.
pub fn dropdown_with_keyboard_close(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str]) -> Response {
    let mut without_pointer = false;
    let response = listed(ui, id, selected, options, |ui, _, response| {
        // egui closes the list only on a click.
        if response.clicked() && !response.clicked_by(PointerButton::Primary) {
            without_pointer = true;
            ui.close();
        }
    });
    if without_pointer {
        response.request_focus();
        ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
    }
    response
}

/// [`dropdown`] that shows a picture of the choice under the pointer, which `preview` draws from its
/// index.
pub fn dropdown_previews(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str], preview: impl Fn(&mut Ui, usize)) -> Response {
    let row = label(ui).to_owned();
    listed(ui, id, selected, options, |_, index, response| {
        let option = options.get(index).copied().unwrap_or("");
        Container::tooltip_ui(response, |ui| {
            preview(ui, index);
            publish_rect(&format!("dialog:preview:{row}:{option}"), ui.min_rect());
        });
    })
}

/// [`dropdown`] that answers whether a choice was made, even the one it had.
pub fn dropdown_picked(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str]) -> bool {
    let mut picked = false;
    listed(ui, id, selected, options, |_, _, response| picked |= response.clicked());
    picked
}

/// [`dropdown`] whose `options` are a text and an icon each.
pub fn dropdown_icons(ui: &mut Ui, id: &str, selected: &mut usize, options: &[(&str, &str)]) -> Response {
    let (current, icon) = options.get(*selected).copied().unwrap_or(("", ""));
    let row = label(ui).to_owned();
    let list = |ui: &mut Ui| {
        for (index, (text, icon)) in options.iter().enumerate() {
            let response = ui.selectable_value(selected, index, after_icon(text));
            paint_icon(ui, response.rect, icon);
            publish_target(&format!("dialog:{row}:{text}"), response.rect);
        }
    };
    Dropdown { icon: Some(icon), ..Dropdown::new(current) }.show(ui, id, list)
}

/// A dropdown whose list the caller draws.
pub fn dropdown_menu(ui: &mut Ui, id: impl AsIdSalt, current: &str, add: impl FnOnce(&mut Ui)) -> Response {
    Dropdown::new(current).show(ui, id, add)
}

/// [`dropdown_menu`] `width` wide, for a toolbar. What does not fit is cut, and the caller can say it
/// in a tooltip.
pub fn bounded_dropdown_menu(ui: &mut Ui, id: impl AsIdSalt, current: &str, width: f32, add: impl FnOnce(&mut Ui)) -> Response {
    Dropdown { width: Width::Exactly(width), ..Dropdown::new(current) }.show(ui, id, add)
}

/// [`dropdown_menu`] that closes as `close_behavior` says. A list with a field in it stays open
/// until a click outside.
pub fn dropdown_menu_with_close_behavior(
    ui: &mut Ui,
    id: impl AsIdSalt,
    current: &str,
    close_behavior: PopupCloseBehavior,
    add: impl FnOnce(&mut Ui),
) -> Response {
    Dropdown { close: close_behavior, ..Dropdown::new(current) }.show(ui, id, add)
}

/// [`dropdown_menu`] as wide as its current choice.
pub fn compact_dropdown_menu(ui: &mut Ui, id: impl AsIdSalt, current: &str, add: impl FnOnce(&mut Ui)) -> Response {
    Dropdown { width: Width::Text, ..Dropdown::new(current) }.show(ui, id, add)
}
