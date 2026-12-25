//! Fields with an id of the caller's: cells of a table, searches and names in place.
use super::{announce, edit};
use crate::text_menu::{self, Field};
use crate::{BackingTooltipExt as _, Container, Surface, dimension, form, icon_button_at, label, row_height, settings_search, table};
use egui::{
    Align, Align2, Color32, CursorIcon, Event, FontId, Frame, Id, Key, Label, Layout, Margin, Modifiers, Order, Rect, Response, RichText, Role,
    Sense, Stroke, TextEdit, Ui, UiBuilder, pos2, vec2,
};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_handle, publish_rect};
use torno_ui_text::tr_label;

/// Where a cell is, which its colours follow.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Form,
    /// In a box somebody else drew.
    Within,
    /// On the window itself, not a form.
    Window,
}

/// The ground, ink and frame of a cell.
struct Look {
    fill: Color32,
    ink: Color32,
    frame: Option<Frame>,
}

impl Look {
    fn new(t: &Tokens, place: Place, invalid: bool) -> Self {
        let inside = |inset: f32| Frame::NONE.inner_margin(Margin::symmetric(inset as i8, 0));
        if invalid {
            let ring = Stroke::new(1.0, t.form_error);
            let frame = inside(t.form_inset).fill(t.form_error_fill).stroke(ring).corner_radius(t.control_radius);
            return Self { fill: t.form_error_fill, ink: t.form_error, frame: Some(frame) };
        }
        match place {
            Place::Form => Self { fill: t.input_fill(), ink: t.form_ink, frame: None },
            Place::Within => Self { fill: t.input_fill(), ink: t.form_ink, frame: Some(inside(t.space_8)) },
            Place::Window => Self { fill: t.field, ink: t.text, frame: None },
        }
    }
}

/// A field in a table. The caller says what Enter does, so a cell can take it without its panel.
pub fn cell_editor(ui: &mut Ui, id: Id, value: &mut String, hint: &str, invalid: bool) -> Response {
    bounded_cell_editor(ui, id, value, hint, invalid, usize::MAX)
}

/// [`cell_editor`] of at most `limit` characters.
pub fn bounded_cell_editor(ui: &mut Ui, id: Id, value: &mut String, hint: &str, invalid: bool, limit: usize) -> Response {
    cell(ui, id, value, hint, Field::LINE.limited(limit), Place::Form, invalid)
}

fn cell(ui: &mut Ui, id: Id, value: &mut String, hint: &str, field: Field, place: Place, invalid: bool) -> Response {
    let t = Tokens::get();
    let look = Look::new(&t, place, invalid);
    let size = vec2(dimension(ui.available_width()), row_height());
    // Rows of boxes are noise: a cell has its own only where it can be told that it is a field.
    let boxed = invalid || table::field_box_shown(ui, id, Rect::from_min_size(ui.cursor().min, size));
    let fill = if boxed { look.fill } else { Color32::TRANSPARENT };
    let font = if place == Place::Within { FontId::proportional(t.font_label) } else { FontId::monospace(t.font_label) };
    let hint = tr_label(hint).to_owned();
    let response = edit(ui, size, value, field, |edit| {
        let edit = edit.id(id).hint_text(hint).font(font).background_color(fill).text_color(look.ink);
        match look.frame {
            Some(frame) => edit.frame(frame),
            None => edit,
        }
    });
    if place == Place::Within {
        form::publish_geometry(ui, &response);
    } else {
        form::publish(ui, &response, Role::TextInput);
    }
    announce(ui, &response, Role::TextInput, tr_label(label(ui)), value);
    TabAccent::number_focus(ui, &response);
    t.input_bevel(ui, &response);
    response
}

/// [`cell_editor`] that opens over the cells at its right, up to `right`, while it has the keyboard
/// and more text than fits (#9358). The text wraps, and `note` is under it: what it comes to, or
/// with its flag what is wrong. It is still one line, and Enter ends the edit.
pub fn wide_cell_editor(ui: &mut Ui, id: Id, value: &mut String, hint: &str, invalid: bool, right: f32, note: (&str, bool)) -> Response {
    let t = Tokens::get();
    let place = Rect::from_min_size(ui.cursor().min, vec2(dimension(ui.available_width()), row_height()));
    let open = ui.memory(|memory| memory.has_focus(id) || memory.had_focus_last_frame(id)) && ui.is_rect_visible(place) && right > place.right();
    let overflows = |ui: &Ui| {
        let text = ui.painter().layout_no_wrap(value.clone(), FontId::monospace(t.font_label), Color32::PLACEHOLDER);
        text.size().x > place.width() - 2.0 * t.form_inset
    };
    if !open || !overflows(ui) {
        return cell_editor(ui, id, value, hint, invalid);
    }
    let look = Look::new(&t, Place::Form, invalid);
    // The row keeps the cell's place, with its ground in sight at the edges of what is over it.
    ui.allocate_exact_size(place.size(), Sense::hover());
    ui.painter().rect_filled(place, t.control_radius, look.fill);
    let border = t.primary_border(t.dialog_border);
    let (ctx, enabled) = (ui.ctx().clone(), ui.is_enabled());
    let area = Container::new(&ctx, Surface::Popup)
        .area(id.with("wide"))
        .order(Order::Foreground)
        // By the border, so the text does not move when it opens.
        .fixed_pos(place.min - vec2(border.width, border.width))
        .constrain(true);
    let sheet = |ui: &Ui| Container::popup_frame(ui.style()).fill(t.control_fill).stroke(border).corner_radius(t.control_radius).inner_margin(0.0);
    let shown = area.show(&ctx, |ui| {
        let contents = |ui: &mut Ui| {
            ui.set_width(right - place.left());
            let response = wrapped_line(ui, id, value, hint, &look);
            wide_note(ui, note);
            response
        };
        sheet(ui).show(ui, contents).inner
    });
    let name = tr_label(hint);
    shown
        .inner
        .widget_info(|| egui::WidgetInfo { current_text_value: Some(value.clone()), ..egui::WidgetInfo::labeled(Role::TextInput, enabled, name) });
    shown.inner
}

/// One line of text on as many rows as it takes.
fn wrapped_line(ui: &mut Ui, id: Id, value: &mut String, hint: &str, look: &Look) -> Response {
    let t = Tokens::get();
    let field = super::text_input(TextEdit::multiline(value))
        .id(id)
        .return_key(None)
        .desired_rows(1)
        .desired_width(ui.available_width())
        .hint_text(tr_label(hint).to_owned())
        .font(FontId::monospace(t.font_label))
        .background_color(look.fill)
        .text_color(look.ink);
    let mut response = ui.add(field);
    // An area is first drawn disabled, to be measured, and what is disabled loses the keyboard.
    if ui.is_sizing_pass() {
        response.request_focus();
    }
    // As the table reads it, in what came from the window: a suggestion has already taken its Enter
    // from the rest.
    let is_enter = |event: &Event| match event {
        Event::Key { key: Key::Enter, pressed: true, repeat: false, modifiers, .. } => *modifiers == Modifiers::NONE || modifiers.shift_only(),
        _ => false,
    };
    if response.has_focus() && ui.input(|i| i.raw.events.iter().any(is_enter)) {
        response.surrender_focus();
    }
    text_menu::menu(ui, &mut response, value, Field::LINE);
    form::publish(ui, &response, Role::TextInput);
    TabAccent::number_focus(ui, &response);
    response
}

fn wide_note(ui: &mut Ui, (text, wrong): (&str, bool)) {
    if text.is_empty() {
        return;
    }
    let t = Tokens::get();
    let ink = if wrong { t.form_error } else { t.form_dim };
    let margin = Margin::symmetric(t.form_inset as i8, t.space_2 as i8);
    Frame::NONE.inner_margin(margin).show(ui, |ui| ui.add(Label::new(RichText::new(text).size(t.font_small).color(ink)).wrap()));
}

/// Paints the magnifier of a search, `size` big around `x`.
fn magnifier(ui: &Ui, rect: Rect, x: f32, size: f32) {
    let place = Rect::from_center_size(pos2(x, rect.center().y), vec2(size, size));
    crate::icons::paint_ink(ui.painter(), place, "ndl:search", Tokens::get().form_dim);
}

/// A search. In a catalogue it is lower and takes a short text.
pub fn search_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let t = Tokens::get();
    let (height, limit) = if crate::catalog::in_catalog(ui) { (t.space_16 + t.space_2, 128) } else { (t.control_height, usize::MAX) };
    let size = vec2(dimension(ui.available_width()), height);
    let margin = Margin { left: t.space_24 as i8, right: t.space_8 as i8, top: 0, bottom: 0 };
    let response = edit(ui, size, value, Field::LINE.limited(limit), |edit| {
        let edit = edit.id(id).hint_text(hint.to_owned()).min_size(vec2(0.0, height)).margin(margin);
        edit.font(FontId::proportional(t.font_small)).text_color(t.form_ink)
    });
    magnifier(ui, response.rect, response.rect.left() + t.space_12, t.space_12);
    form::publish_geometry(ui, &response);
    announce(ui, &response, Role::TextInput, hint, value);
    if response.has_focus() {
        settings_search::note_key_sink(ui.ctx());
    }
    TabAccent::number_focus(ui, &response);
    t.input_bevel(ui, &response);
    response
}

/// A search on the window itself, in the window's colours and not a form's.
pub fn shell_search_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let t = Tokens::get();
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        visuals.weak_text_color = Some(t.text_dim);
        (visuals.selection.bg_fill, visuals.selection.stroke) = (t.accent_soft, Stroke::new(1.0, t.accent));
        let border = t.control_border_stroke(t.control_border);
        for state in [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active] {
            state.bg_stroke = border;
        }
        cell(ui, id, value, hint, Field::LINE, Place::Window, false)
    })
    .inner
}

/// The search at the top of a long menu. It has no box, and a rule parts it from the entries.
pub fn menu_filter(ui: &mut Ui, id: Id, value: &mut String, hint: &str) -> Response {
    let t = Tokens::get();
    let (row, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), row_height()), Sense::hover());
    // In line with the icons of the entries.
    let icon = row.left() + t.space_16;
    magnifier(ui, row, icon, t.space_16);
    let room = row.with_min_x((icon + t.space_16).min(row.right()));
    let hint = tr_label(hint);
    let response = {
        let ui = &mut inside(ui, room);
        edit(ui, room.size(), value, Field::LINE.limited(256), |edit| {
            let edit = edit.id(id).hint_text(hint.to_owned()).font(FontId::proportional(t.font_label));
            edit.text_color(t.form_ink).frame(Frame::NONE)
        })
    };
    announce(ui, &response, Role::TextInput, hint, value);
    form::publish_geometry(ui, &response);
    if ui.rect_contains_pointer(row) {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }
    crate::Menu::separator(ui);
    response
}

/// A place within what is already laid out, which shows nothing past its edges.
fn inside(ui: &mut Ui, room: Rect) -> Ui {
    let mut place = ui.new_child(UiBuilder::new().max_rect(room).layout(Layout::left_to_right(Align::Center)));
    place.set_clip_rect(ui.clip_rect().intersect(room));
    place
}

/// A cell with a list of the library's at its right, in one box. The caller keeps the draft and
/// says when it counts.
pub fn library_cell(ui: &mut Ui, id: Id, value: &mut String, hint: &str, menu: impl FnOnce(&mut Ui)) -> Response {
    let t = Tokens::get();
    let (whole, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), row_height()), Sense::hover());
    ui.painter().rect(whole, t.control_radius, t.control_fill, t.control_border_stroke(t.control_border), egui::StrokeKind::Inside);
    let (text, button) = whole.split_left_right_at_x((whole.right() - t.space_24).max(whole.left()));
    let response = cell(&mut inside(ui, text), id, value, hint, Field::LINE, Place::Within, false);

    let library = icon_button_at(ui, button, "chevron", "Library");
    publish_handle("dialog:menu:Library", button.center());
    publish_rect("dialog:menu:Library", button);
    let list = Container::new(ui.ctx(), Surface::Popup).menu(&library);
    // Escape closes the list and not the dialog under it.
    let was_open = list.is_open();
    list.show(|ui| crate::scope(ui, menu));
    if was_open {
        ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    }
    if value.is_empty() { response.backing_on_hover_text(tr_label(hint)) } else { response }
}

/// The name of an entry, edited where it is. The caller says when it counts.
pub fn inline_name(ui: &mut Ui, rect: Rect, id: Id, value: &mut String) -> Response {
    let field = TextEdit::singleline(value).id(id).frame(Frame::NONE).align(Align2::LEFT_CENTER).text_color(Tokens::get().text);
    let mut response = ui.put(rect, field);
    text_menu::menu(ui, &mut response, value, Field::LINE);
    response
}
