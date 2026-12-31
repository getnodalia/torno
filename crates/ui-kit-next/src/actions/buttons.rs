// SPDX-License-Identifier: MIT OR Apache-2.0
//! Text buttons in their tones.

use egui::{Color32, FontId, Id, InnerResponse, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, WidgetText, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use crate::widget::{self, focus_ring, hand, held, mix, readable, row_label};
use crate::{BackingTooltipExt as _, dimension, icons, settings_search, style, type_face};

#[derive(Clone, Copy)]
pub enum Button {
    DangerOutlined,
    Normal,
    Primary,
    Small,
    Enabled(bool),
    Ghost,
    SmallSelected,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Normal,
    Primary,
    Danger,
    QuietDanger,
    Selected,
    Bare,
}

/// The fill at rest, hovered and pressed, and the ink wanted on it.
fn colours(t: &Tokens, tone: Tone) -> (Color32, Color32, Color32, Color32) {
    let toward = |fill: Color32, share: f32| mix(fill, t.form_ink, share);
    match tone {
        Tone::Primary => (t.form_primary_fill, toward(t.form_primary_fill, 0.12), toward(t.form_primary_fill, 0.24), t.on_accent),
        Tone::Danger => (t.error, toward(t.error, 0.12), toward(t.error, 0.24), t.on_accent),
        Tone::Selected => {
            let rest = if t.borders.bevel.is_some() { t.control_fill } else { t.selected_bg };
            let ink = if t.borders.bevel.is_some() { t.form_ink } else { t.selected_ink };
            (rest, toward(rest, 0.08), toward(rest, 0.16), ink)
        }
        Tone::Normal | Tone::QuietDanger | Tone::Bare => {
            let rest = if tone == Tone::Bare { Color32::TRANSPARENT } else { style::surface(t) };
            // A theme may hover in the colour of the control: then step toward the ink instead.
            let ground = style::surface(t);
            let hover = if t.hover == ground || t.hover == t.panel { toward(ground, 0.08) } else { t.hover };
            let ink = if tone == Tone::QuietDanger { t.error } else { t.form_ink };
            (rest, hover, toward(hover, 0.10), ink)
        }
    }
}

/// Paints a button's face in `rect` and returns the ink for what goes on it.
pub(crate) fn paint_button(ui: &Ui, rect: Rect, response: &Response, tone: Tone) -> Color32 {
    let t = Tokens::get();
    let (rest, hover, press, wanted) = colours(&t, tone);
    let radius = style::control_radius(&t);
    let enabled = response.enabled();
    let fill = if !enabled {
        if matches!(tone, Tone::Bare) { Color32::TRANSPARENT } else { style::surface(&t) }
    } else if held(ui, response) {
        press
    } else if response.hovered() {
        hover
    } else {
        rest
    };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, radius, fill);
    }
    t.button_bevel(ui, response, matches!(tone, Tone::Primary | Tone::Selected));
    focus_ring(painter, rect, radius, response, &t);
    if !enabled {
        return t.form_dim;
    }
    let ground = if fill == Color32::TRANSPARENT { t.panel } else { fill };
    readable(&t, ground, wanted)
}

struct Face<'a> {
    text: &'a str,
    font: FontId,
    tone: Tone,
    padding: egui::Vec2,
    min: egui::Vec2,
}

impl Face<'_> {
    /// The same in every state, so rows of buttons do not move on hover.
    fn size(&self, ui: &Ui) -> egui::Vec2 {
        let words = widget::unwrapped(ui, self.text, self.font.clone(), Color32::PLACEHOLDER).size();
        (words + 2.0 * self.padding).max(self.min).ceil()
    }

    fn paint(&self, ui: &Ui, rect: Rect, response: &Response) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let ink = paint_button(ui, rect, response, self.tone);
        let room = (rect.width() - self.padding.x).max(0.0);
        let galley = widget::line(ui, self.text, self.font.clone(), ink, room);
        widget::paint_centred(ui.painter(), rect, galley, ink);
    }

    fn info(&self, response: &Response, selected: bool) {
        let enabled = response.enabled();
        response.widget_info(|| {
            if selected {
                WidgetInfo::selected(Role::Button, enabled, true, self.text)
            } else {
                WidgetInfo::labeled(Role::Button, enabled, self.text)
            }
        });
    }
}

/// The face of a [`Button`] variant showing `shown`, and whether it can be pressed.
fn face<'a>(ui: &Ui, shown: &'a str, options: Button) -> (Face<'a>, bool) {
    let t = Tokens::get();
    let small = matches!(options, Button::Small | Button::SmallSelected);
    let tone = match options {
        Button::Primary => Tone::Primary,
        Button::Ghost => Tone::Bare,
        Button::DangerOutlined => Tone::QuietDanger,
        Button::SmallSelected => Tone::Selected,
        Button::Normal | Button::Small | Button::Enabled(_) => Tone::Normal,
    };
    let font = if matches!(options, Button::SmallSelected) { FontId::proportional(t.font_button) } else { type_face::medium(t.font_button) };
    // The style's own side padding: owners size their rows with `ContentWidth::button`.
    let padding = vec2(if small { t.space_6 } else { ui.spacing().button_padding.x }, if small { 0.0 } else { t.space_4 });
    let height = match options {
        Button::DangerOutlined => t.control_height,
        Button::Small | Button::SmallSelected => 0.0,
        _ => ui.spacing().interact_size.y,
    };
    let enabled = !matches!(options, Button::Enabled(false));
    (Face { text: shown, font, tone, padding, min: vec2(0.0, height) }, enabled)
}

fn publish_button(ui: &Ui, label: &str, rect: Rect) {
    if ui.is_visible() {
        publish_target(&format!("dialog:button:{}:{label}", row_label(ui)), rect);
    }
}

fn shown_label(label: &str, options: Button) -> &str {
    if matches!(options, Button::Enabled(_)) { torno_ui_text::tr_label(label) } else { label }
}

/// A button. Its label is shown as given, except for [`Button::Enabled`], which translates it.
pub fn button(ui: &mut Ui, label: impl Into<WidgetText>, options: Button) -> Response {
    let label = label.into();
    let label = label.text();
    let shown = shown_label(label, options);
    if widget::left_out(ui, &[label, shown]) {
        return settings_search::hidden_response(ui);
    }
    let (face, enabled) = face(ui, shown, options);
    let mut size = face.size(ui);
    let most = dimension(ui.max_rect().width());
    if most > 0.0 {
        size.x = size.x.min(most);
    }
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let response = if enabled { hand(response) } else { disabled(response) };
    face.paint(ui, rect, &response);
    face.info(&response, matches!(options, Button::SmallSelected));
    publish_button(ui, label, rect);
    widget::remember(ui, label, rect);
    response
}

/// A response that reads as disabled without disabling its `ui`.
fn disabled(mut response: Response) -> Response {
    response.flags.remove(egui::response::Flags::ENABLED);
    response
}

/// [`button`] filling `rect`; its id does not depend on the widgets before it.
pub fn button_at(ui: &mut Ui, id: &str, rect: Rect, label: impl Into<WidgetText>, options: Button) -> Response {
    let label = label.into();
    let label = label.text();
    let shown = shown_label(label, options);
    if widget::left_out(ui, &[label, shown]) || !rect.is_finite() {
        return settings_search::hidden_response(ui);
    }
    let (face, enabled) = face(ui, shown, options);
    let id = Id::unique(("torno-kit/button-at", ui.scope_id(), id));
    let response = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    let response = if enabled { hand(response) } else { disabled(response) };
    face.paint(ui, rect, &response);
    face.info(&response, matches!(options, Button::SmallSelected));
    publish_button(ui, label, rect);
    widget::remember(ui, label, rect);
    response
}

/// The main answer of a view; its label is translated.
pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let shown = torno_ui_text::tr_label(label);
    let response = button(ui, shown.to_owned(), Button::Primary);
    if ui.is_visible() && response.rect.is_positive() {
        publish_target(&format!("dialog:button:{label}"), response.rect);
    }
    response
}

/// Words that act like a button, without a face at rest.
pub fn text_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    if widget::left_out(ui, &[label]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let font = type_face::medium(t.font_button);
    let padding = vec2(t.space_6, t.space_4);
    let wrap = ui.style().wrap_mode == Some(egui::TextWrapMode::Wrap);
    let face = Face { text: label, font: font.clone(), tone: Tone::Bare, padding: vec2(t.space_6, 0.0), min: vec2(0.0, t.control_height) };
    let (size, wrapped) = if wrap {
        let room = (widget::available(ui) - 2.0 * padding.x).max(1.0);
        let unwrapped = widget::unwrapped(ui, label, font.clone(), Color32::PLACEHOLDER).size();
        if unwrapped.x > room {
            let galley = widget::wrapped(ui, label, font.clone(), Color32::PLACEHOLDER, room);
            let width = (galley.size().x + 2.0 * padding.x).min(widget::available(ui)).ceil();
            let height = (galley.size().y + 2.0 * padding.y).max(t.control_height).ceil();
            (vec2(width, height), true)
        } else {
            (face.size(ui), false)
        }
    } else {
        (face.size(ui), false)
    };
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let response = if enabled { hand(response) } else { disabled(response) };
    if wrapped {
        if ui.is_rect_visible(rect) {
            let ink = paint_button(ui, rect, &response, Tone::Bare);
            let room = (rect.width() - 2.0 * padding.x).max(1.0);
            let galley = widget::wrapped(ui, label, font, ink, room);
            widget::paint_centred(ui.painter(), rect, galley, ink);
        }
    } else {
        face.paint(ui, rect, &response);
    }
    face.info(&response, false);
    if ui.is_visible() {
        publish_target(&format!("dialog:action:{label}"), rect);
    }
    widget::remember(ui, label, rect);
    response
}

fn wide(ui: &mut Ui, label: &str, shown: &str, tone: Tone, height: f32, enabled: bool) -> Response {
    let t = Tokens::get();
    let face = Face { text: shown, font: type_face::semibold(t.font_button), tone, padding: vec2(t.space_12, 0.0), min: vec2(0.0, height) };
    let width = widget::available(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let response = if enabled { hand(response) } else { disabled(response) };
    face.paint(ui, rect, &response);
    face.info(&response, false);
    publish_button(ui, label, rect);
    widget::remember(ui, label, rect);
    response
}

/// A button over the whole width, primary only while enabled.
pub fn wide_form_button(ui: &mut Ui, label: &str, primary: bool, enabled: bool) -> Response {
    if widget::left_out(ui, &[label]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let tone = if primary && enabled { Tone::Primary } else { Tone::Normal };
    wide(ui, label, label, tone, t.form_button_height + t.space_8, enabled)
}

/// The primary button of a panel: full width inside a margin.
pub fn wide_primary_button(ui: &mut Ui, label: &str) -> Response {
    if widget::left_out(ui, &[label, torno_ui_text::tr_label(label)]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    footer_margin().show(ui, |ui| wide(ui, label, torno_ui_text::tr_label(label), Tone::Primary, t.form_button_height, true)).inner
}

/// One button of a row of equal ones; `key` names it in handles.
pub struct PairButton<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub icon: Option<&'a str>,
}

fn equal_row<const N: usize>(ui: &mut Ui, key: &str, states: [bool; N], buttons: [PairButton<'_>; N]) -> [bool; N] {
    let t = Tokens::get();
    let labels: Vec<&str> = buttons.iter().map(|b| torno_ui_text::tr_label(b.label)).collect();
    let mut texts = labels.clone();
    texts.extend(buttons.iter().map(|b| b.label));
    let mut clicked = [false; N];
    if N == 0 || widget::left_out(ui, &texts) {
        return clicked;
    }
    let width = widget::available(ui);
    let height = t.form_button_height;
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let gap = t.space_6;
    let each = ((width - gap * (N as f32 - 1.0)) / N as f32).max(0.0);
    let base = Id::unique(("torno-kit/button-row", ui.scope_id(), key));
    for (i, ((button, label), (on, clicked))) in buttons.iter().zip(&labels).zip(states.iter().zip(&mut clicked)).enumerate() {
        let rect = Rect::from_min_size(area.min + vec2((each + gap) * i as f32, 0.0), vec2(each, height));
        let response = hand(ui.interact(rect, base.with(i), Sense::click()));
        let tone = if *on { Tone::Selected } else { Tone::Normal };
        if ui.is_rect_visible(rect) {
            let ink = paint_button(ui, rect, &response, tone);
            let icon_side = if button.icon.is_some() { t.sketch_footer_icon_size } else { 0.0 };
            let icon_gap = if button.icon.is_some() { style::ICON_GAP } else { 0.0 };
            let room = (each - icon_side - icon_gap - t.space_8).max(0.0);
            let galley = widget::line(ui, label, type_face::medium(t.font_button), ink, room);
            let total = icon_side + icon_gap + galley.size().x;
            let mut x = rect.center().x - total / 2.0;
            let painter = ui.painter_at(rect);
            if let Some(icon) = button.icon {
                let square = Rect::from_min_size(pos2(x, rect.center().y - icon_side / 2.0), vec2(icon_side, icon_side));
                icons::paint_ink(&painter, square, icon, ink);
                x += icon_side + icon_gap;
            }
            painter.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
        }
        let enabled = response.enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, *on, label));
        if ui.is_visible() {
            publish_target(&format!("{key}:{}", button.key), rect);
        }
        *clicked = response.clicked();
        response.on_backed_text(label.to_string());
    }
    clicked
}

/// Two buttons sharing the width, each on or off.
pub fn button_pair(ui: &mut Ui, key: &str, states: [bool; 2], buttons: [PairButton<'_>; 2]) -> (bool, bool) {
    // The same margin as a wide button, so the two line up when stacked.
    let [a, b] = footer_margin().show(ui, |ui| equal_row(ui, key, states, buttons)).inner;
    (a, b)
}

fn footer_margin() -> egui::Frame {
    let t = Tokens::get();
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(t.space_10 as i8, t.space_6 as i8))
}

/// Buttons sharing the width of a card, none of them on.
pub fn button_row_in_card<const N: usize>(ui: &mut Ui, key: &str, buttons: [PairButton<'_>; N]) -> [bool; N] {
    equal_row(ui, key, [false; N], buttons)
}

/// What a custom-painted toggle adds to show that it is on (and focused).
pub fn persistent_button_shape(_ui: &Ui, response: &Response, rect: Rect) -> Shape {
    let t = Tokens::get();
    let radius = style::control_radius(&t);
    let y = rect.bottom() - t.space_4;
    let inset = t.space_6.min(rect.width() * 0.25);
    let mut shapes = vec![
        Shape::rect_filled(rect, radius, t.selected_bg),
        Shape::line_segment([pos2(rect.left() + inset, y), pos2(rect.right() - inset, y)], Stroke::new(style::RING, t.accent)),
    ];
    if response.has_focus() {
        shapes.push(Shape::rect_stroke(rect, radius, style::focus_ring(&t), StrokeKind::Inside));
    }
    Shape::Vec(shapes)
}

/// egui's own focus outline, for widgets painted by hand.
pub fn native_button_focus(ui: &Ui, response: &Response, rect: Rect) -> Shape {
    if !response.has_focus() {
        return Shape::Noop;
    }
    let visuals = &ui.visuals().widgets.active;
    Shape::rect_stroke(rect, visuals.corner_radius, visuals.bg_stroke, StrokeKind::Inside)
}

/// A menu button for table cells.
pub fn action_menu<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    let shown = torno_ui_text::tr_label(label);
    let out = crate::menu::Menu::button(ui, shown, add);
    if ui.is_visible() {
        publish_target(&format!("dialog:menu:{label}"), out.response.rect);
    }
    out
}

/// One command of a menu: icon, name and shortcut.
pub fn command_menu_button(ui: &mut Ui, id: &str, label: &str, icon: &str, shortcut: &str, enabled: bool) -> Response {
    let mut row = crate::menu::MenuItem::new(id, label, icon);
    row.shortcut = shortcut;
    row.enabled = enabled;
    row.show(ui)
}
