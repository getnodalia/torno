// SPDX-License-Identifier: MIT OR Apache-2.0
//! Text buttons in their tones.

use egui::{
    Align2, Color32, FontId, Id, InnerResponse, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, WidgetText, pos2, vec2,
};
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
        Tone::Primary => (t.accent, toward(t.accent, 0.12), toward(t.accent, 0.24), t.on_accent),
        Tone::Danger => (t.error, toward(t.error, 0.12), toward(t.error, 0.24), t.on_accent),
        Tone::Selected => (t.selected_bg, toward(t.selected_bg, 0.08), toward(t.selected_bg, 0.16), t.selected_ink),
        Tone::Normal | Tone::QuietDanger | Tone::Bare => {
            let rest = if tone == Tone::Bare { Color32::TRANSPARENT } else { style::surface(t) };
            // A theme may hover in the colour of the control: then step toward the ink instead.
            let hover = if t.hover == t.control_fill { toward(t.control_fill, 0.08) } else { t.hover };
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
    let font = type_face::medium(t.font_button);
    let padding = vec2(if small { t.space_6 } else { t.space_12 }, if small { 0.0 } else { t.space_4 });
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
    let face = Face {
        text: label,
        font: type_face::medium(t.font_button),
        tone: Tone::Bare,
        padding: vec2(t.space_6, 0.0),
        min: vec2(0.0, t.control_height),
    };
    let size = face.size(ui);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let response = if enabled { hand(response) } else { disabled(response) };
    face.paint(ui, rect, &response);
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
    let margin = egui::Margin::symmetric(t.space_10 as i8, t.space_6 as i8);
    egui::Frame::NONE
        .inner_margin(margin)
        .show(ui, |ui| wide(ui, label, torno_ui_text::tr_label(label), Tone::Primary, t.form_button_height, true))
        .inner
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
    let [a, b] = equal_row(ui, key, states, buttons);
    (a, b)
}

/// Buttons sharing the width of a card, none of them on.
pub fn button_row_in_card<const N: usize>(ui: &mut Ui, key: &str, buttons: [PairButton<'_>; N]) -> [bool; N] {
    equal_row(ui, key, [false; N], buttons)
}

/// What a custom-painted toggle adds to show that it is on (and focused).
pub fn persistent_button_shape(_ui: &Ui, response: &Response, rect: Rect) -> Shape {
    let t = Tokens::get();
    let radius = style::control_radius(&t);
    let mut shapes = vec![
        Shape::rect_filled(rect, radius, t.selected_bg),
        Shape::line_segment(
            [pos2(rect.left(), rect.bottom() - style::RING), pos2(rect.right(), rect.bottom() - style::RING)],
            Stroke::new(style::RING, t.accent),
        ),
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
    let out = crate::container::menu_button(ui, shown, add);
    if ui.is_visible() {
        publish_target(&format!("dialog:menu:{label}"), out.response.rect);
    }
    out
}

/// One command of a menu: icon, name and shortcut.
///
/// Provisional until the menus package: it becomes one of its menu rows.
pub fn command_menu_button(ui: &mut Ui, id: &str, label: &str, icon: &str, shortcut: &str, enabled: bool) -> Response {
    let t = Tokens::get();
    let shown = torno_ui_text::tr_label(label);
    let font = FontId::proportional(t.font_label);
    let keys = widget::unwrapped(ui, shortcut, FontId::proportional(t.font_small), t.form_dim);
    let words = widget::unwrapped(ui, shown, font.clone(), t.form_ink).size().x;
    let icon_room = style::ICON + style::ICON_GAP;
    let wanted = t.space_8 + icon_room + words + t.space_24 + keys.size().x + t.space_8;
    let width = widget::available(ui).max(wanted);
    let (rect, _) = ui.allocate_exact_size(vec2(width, t.control_height), Sense::hover());
    let enabled = enabled && ui.is_enabled();
    let response = ui.interact(rect, ui.scope_id().with(("command", id)), if enabled { Sense::click() } else { Sense::hover() });
    let response = if enabled { hand(response) } else { disabled(response) };
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if enabled && (response.hovered() || response.has_focus()) {
            painter.rect_filled(rect, style::control_radius(&t), t.hover);
        }
        focus_ring(painter, rect, style::control_radius(&t), &response, &t);
        let ink = if enabled { t.form_ink } else { t.form_dim };
        let square = Rect::from_min_size(pos2(rect.left() + t.space_8, rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
        if !icon.is_empty() {
            icons::paint_ink(painter, square, icon, ink);
        }
        painter.text(pos2(rect.left() + t.space_8 + icon_room, rect.center().y), Align2::LEFT_CENTER, shown, font, ink);
        let at = pos2(rect.right() - t.space_8 - keys.size().x, rect.center().y - keys.size().y / 2.0);
        painter.galley(at, keys, t.form_dim);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, enabled, shown));
    response
}
