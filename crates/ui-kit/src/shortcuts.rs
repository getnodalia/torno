//! Key chords drawn as keys, and the search box Preferences and the browser share.
use crate::command_search::paint_key;
use crate::text_menu::{self, Field};
use crate::{ContentWidth, dimension, fields, form, icons, quiet_icon_button_at};
use egui::{CornerRadius, FontId, Frame, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};
use torno_ui_text::tr_label;

/// The keys of `chord`, where a `+` at the end is the plus key and not a separator.
fn keys(chord: &str) -> impl Iterator<Item = &str> {
    let (held, plus) = match chord.strip_suffix('+') {
        Some(held) => (held, Some("+")),
        None => (chord, None),
    };
    held.split('+').filter(|key| !key.is_empty()).chain(plus)
}

/// The width of the key `name` is drawn as.
fn key_width(ui: &Ui, name: &str) -> f32 {
    let t = Tokens::get();
    ui.painter().layout_no_wrap(name.to_owned(), FontId::monospace(t.font_small), t.form_dim).size().x + t.space_10
}

/// The width [`shortcut_binding`] takes.
pub fn shortcut_binding_width(ui: &Ui, chord: &str, unassigned: &str) -> f32 {
    let t = Tokens::get();
    if chord.is_empty() {
        return ContentWidth::label(ui, unassigned) + t.space_8;
    }
    keys(chord).map(|key| key_width(ui, key) + t.space_4).sum::<f32>() - t.space_4
}

/// A chord, a key at a time, or `unassigned` when there is none. One that can be changed takes
/// the keyboard when it is clicked.
pub fn shortcut_binding(ui: &mut Ui, chord: &str, unassigned: &str, editable: bool) -> Response {
    let t = Tokens::get();
    let size = vec2(shortcut_binding_width(ui, chord, unassigned), t.control_height);
    let (sense, role) = if editable { (Sense::click(), Role::Button) } else { (Sense::hover(), Role::Label) };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if editable && response.clicked() {
        response.request_focus();
    }
    if chord.is_empty() {
        let place = rect.with_min_x(rect.left() + t.space_4);
        crate::text::paint_text(ui, place, unassigned, FontId::proportional(t.font_label), t.form_dim, false);
    }
    let mut right = rect.left();
    for key in keys(chord) {
        right += key_width(ui, key);
        paint_key(ui.painter(), pos2(right, rect.center().y), key, t.space_10);
        right += t.space_4;
    }
    if response.has_focus() || (editable && response.hovered()) {
        ui.painter().rect_stroke(rect, t.radius_sm, Stroke::new(1.0, t.form_primary), StrokeKind::Outside);
    }
    let name = if chord.is_empty() { unassigned } else { chord };
    response.widget_info(|| WidgetInfo::labeled(role, ui.is_enabled(), name));
    response
}

/// The search of Preferences: at its end the keys that reach it or, once it has words, the button
/// that clears them.
pub fn preferences_search_field(ui: &mut Ui, id: Id, value: &mut String, hint: &str, prefix: &str) -> Response {
    let t = Tokens::get();
    let height = t.form_close_size;
    let (rect, _) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), height), Sense::hover());
    let field = SearchBox::frame(ui, rect, id, t.control_radius, None, prefix);
    if value.is_empty() {
        let keys = paint_key(ui.painter(), pos2(rect.right() - t.space_6, rect.center().y), "Ctrl F", t.space_10);
        return field.editor(ui, value, hint, usize::MAX, rect.right() - keys + t.space_6);
    }
    let response = field.editor(ui, value, hint, usize::MAX, height);
    let place = rect.with_min_x(rect.right() - height);
    publish_handle(&format!("{prefix}:search:clear"), place.center());
    if ui.push_id(id.with("clear"), |ui| quiet_icon_button_at(ui, place, "close", "Clear")).inner.clicked() {
        value.clear();
    }
    response
}

/// The box of a search: a fill with the magnifier at its start and the words after it.
pub struct SearchBox {
    rect: Rect,
    id: Id,
    ground: Response,
    /// The magnifier, when it is a button that ends the search.
    pub magnifier: Option<Response>,
}

impl SearchBox {
    /// Draws the box in `rect`. `id` is its text field, and `end` the name of the magnifier when
    /// it is a button.
    pub fn frame(ui: &mut Ui, rect: Rect, id: Id, radius: impl Into<CornerRadius>, end: Option<&str>, prefix: &str) -> Self {
        let t = Tokens::get();
        let ground = ui.interact(rect, id.with("ground"), Sense::click());
        let typing = ui.memory(|memory| memory.has_focus(id));
        // Like every field, it only has an edge while it has the keyboard.
        let edge = if typing { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
        let fill = if ground.hovered() && !typing { t.hover } else { t.control_fill };
        ui.painter().rect(rect, radius, fill, edge, StrokeKind::Inside);
        publish_rect(&format!("{prefix}:search:frame"), rect);

        let place = Rect::from_center_size(pos2(rect.left() + t.space_8 + t.space_14 / 2.0, rect.center().y), Vec2::splat(t.space_14));
        let magnifier = end.map(|name| {
            let button = Rect::from_center_size(place.center(), Vec2::splat(rect.height() - t.space_8));
            ui.push_id(id.with("magnifier"), |ui| quiet_icon_button_at(ui, button, "ndl:search", name)).inner
        });
        if magnifier.is_none() {
            icons::paint_ink(ui.painter(), place, "ndl:search", t.form_dim);
        }
        Self { rect, id, ground, magnifier }
    }

    /// The words, at most `limit` characters, `trailing` short of the end of the box.
    pub fn editor(&self, ui: &mut Ui, value: &mut String, hint: &str, limit: usize, trailing: f32) -> Response {
        let t = Tokens::get();
        let left = (self.rect.left() + t.space_8 + t.space_14 + t.space_6).min(self.rect.right());
        let place = self.rect.with_min_x(left).with_max_x((self.rect.right() - trailing).max(left));
        let hint = tr_label(hint);
        let field = fields::text_input(TextEdit::singleline(value))
            .id(self.id)
            .hint_text(hint)
            .char_limit(limit)
            .font(FontId::proportional(t.font_label))
            .text_color(t.form_ink)
            .frame(Frame::NONE)
            .margin(vec2(t.space_4, 0.0))
            .min_size(vec2(0.0, place.height()))
            .clip_text(true);
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(place));
        inside.shrink_clip_rect(place);
        let mut response = inside.add_sized(place.size(), field);
        text_menu::menu(&inside, &mut response, value, Field::LINE.limited(limit));
        if self.ground.clicked() {
            response.request_focus();
        }
        form::publish(ui, &response, Role::TextInput);
        response
            .widget_info(|| WidgetInfo { current_text_value: Some(value.clone()), ..WidgetInfo::labeled(Role::TextInput, ui.is_enabled(), hint) });
        response
    }
}

/// A chord with the names its keys have on this computer.
pub fn chord_label(key: &str) -> String {
    chord_label_for_platform(key, cfg!(target_os = "macos"))
}

/// Chords are kept with the names of a PC. On a Mac the main key is Command, unless the chord has
/// both it and Control.
pub fn chord_label_for_platform(key: &str, mac: bool) -> String {
    if !mac {
        return key.to_owned();
    }
    let control = key.starts_with("Ctrl+Cmd+");
    let named = key.split('+').map(|part| match part {
        "Alt" => "Option",
        "Ctrl" if !control => "Cmd",
        _ => part,
    });
    named.collect::<Vec<_>>().join("+")
}
