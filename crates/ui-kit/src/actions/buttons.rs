//! Buttons with words.
use crate::BackingTooltipExt as _;
use crate::metrics::dimension;
use crate::settings_search::{hidden_response, suppress_chrome, texts_hit};
use crate::type_face::RichTextExt as _;
use egui::{
    Direction, FontId, Frame, InnerResponse, Layout, Margin, Rect, Response, RichText, Role, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo, WidgetText, pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;
use torno_ui_text::tr_label;

use super::pointing_hand;
use super::tone::{self, Tone};

/// The kinds of button a form uses.
#[derive(Clone, Copy)]
pub enum Button {
    /// It destroys something: red words on a quiet fill.
    DangerOutlined,
    Normal,
    /// What the form is for.
    Primary,
    Small,
    /// A normal one that may not be available; its words are translated here.
    Enabled(bool),
    /// Words alone.
    Ghost,
    /// The small one in force among several.
    SmallSelected,
}

impl Button {
    fn tone(self) -> Tone {
        match self {
            Self::DangerOutlined => Tone::DangerQuiet,
            Self::Primary => Tone::Primary,
            Self::Ghost => Tone::Bare,
            Self::SmallSelected => Tone::Selected,
            Self::Normal | Self::Small | Self::Enabled(_) => Tone::Normal,
        }
    }

    fn enabled(self) -> Option<bool> {
        if let Self::Enabled(enabled) = self { Some(enabled) } else { None }
    }

    fn widget(self, label: WidgetText) -> impl egui::Widget {
        move |ui: &mut Ui| {
            let t = Tokens::get();
            let plain = tone::widget(ui, label, self.tone());
            ui.add(match self {
                Self::Small | Self::SmallSelected => plain.small(),
                Self::Ghost => plain.frame(false),
                Self::DangerOutlined => plain.corner_radius(t.control_radius).min_size(vec2(0.0, t.control_height)),
                Self::Normal | Self::Primary | Self::Enabled(_) => plain,
            })
        }
    }

    /// What every one of them needs once drawn.
    fn finish(self, ui: &Ui, response: &Response) {
        if self.tone() != Tone::Bare {
            Tokens::get().button_bevel(ui, response, self.tone() == Tone::Selected);
        }
        pointing_hand(ui, response);
    }
}

/// A button of a form, or of a page of settings (where a search can hide it).
pub fn button(ui: &mut Ui, label: impl Into<WidgetText>, options: Button) -> Response {
    let label = label.into();
    let words = label.text().to_owned();
    if suppress_chrome(ui) && !texts_hit(ui, &[&words]) {
        return hidden_response(ui);
    }
    let Some(enabled) = options.enabled() else {
        let response = ui.add(options.widget(label));
        options.finish(ui, &response);
        publish_button(ui, &response, &words);
        return response;
    };
    let words = tr_label(&words);
    let widget = options.widget(words.into());
    let response =
        if crate::settings_page_active(ui) { ui.add_enabled(enabled, widget) } else { ui.add_enabled_ui(enabled, |ui| ui.add(widget)).inner };
    options.finish(ui, &response);
    publish_button(ui, &response, words);
    response
}

/// [`button`] in a place of the caller's, with an id that does not depend on what is before it.
pub fn button_at(ui: &mut Ui, id: &str, rect: Rect, label: impl Into<WidgetText>, options: Button) -> Response {
    let label = label.into();
    let words = label.text().to_owned();
    let builder = UiBuilder::new().id_salt(id).max_rect(rect).layout(Layout::centered_and_justified(Direction::LeftToRight));
    let draw = |ui: &mut Ui| {
        crate::scope(ui, |ui| match options.enabled() {
            Some(enabled) => {
                let widget = options.widget(tr_label(&words).into());
                ui.add_enabled_ui(enabled, |ui| ui.add_sized(rect.size(), widget)).inner
            }
            None => ui.add_sized(rect.size(), options.widget(label)),
        })
    };
    let response = ui.scope_builder(builder, draw).inner;
    options.finish(ui, &response);
    publish_button(ui, &response, &words);
    response
}

/// The button a form is for, outside its foot.
pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let response = button(ui, tr_label(label), Button::Primary);
    publish_target(&format!("dialog:button:{label}"), response.rect);
    response
}

/// Names a button after its row, so that two rows with the same button can be told apart.
pub(super) fn publish_button(ui: &Ui, response: &Response, label: &str) {
    publish_target(&format!("dialog:button:{}:{label}", crate::form::label(ui)), response.rect);
}

/// Words that act, without a button around them.
pub fn text_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let t = Tokens::get();
    let words = RichText::new(label).size(t.font_label).color(t.form_ink);
    let response = ui.add_enabled(enabled, egui::Button::new(words).frame(false).min_size(vec2(0.0, t.control_height)));
    publish_target(&format!("dialog:action:{label}"), response.rect);
    response
}

/// The button of a form's foot and of an entry card: its words never wrap.
pub(super) fn form_widget(ui: &Ui, words: RichText, tone: Tone, least: Vec2) -> egui::Button<'static> {
    let wide = tone::widget(ui, words.into(), tone).wrap_mode(egui::TextWrapMode::Extend);
    wide.corner_radius(Tokens::get().control_radius).min_size(least)
}

/// A tall button across an entry card.
pub fn wide_form_button(ui: &mut Ui, label: &str, primary: bool, enabled: bool) -> Response {
    let t = Tokens::get();
    let size = vec2(dimension(ui.available_width()), t.form_button_height + t.space_8);
    let lead = primary && enabled;
    let draw = |ui: &mut Ui| {
        ui.spacing_mut().button_padding = vec2(t.space_12, 0.0);
        ui.add_enabled(enabled, |ui: &mut Ui| {
            let words = RichText::new(label).size(t.font_button);
            let (words, tone) = if lead { (words.semibold(), Tone::Primary) } else { (words, Tone::Normal) };
            ui.add(form_widget(ui, words, tone, size))
        })
    };
    let response = ui.allocate_ui_with_layout(size, Layout::centered_and_justified(Direction::LeftToRight), draw).inner;
    t.button_bevel(ui, &response, false);
    pointing_hand(ui, &response);
    response
}

/// The margin of what goes across the foot of a palette.
fn foot_margin() -> Margin {
    let t = Tokens::get();
    Margin::symmetric(t.space_10 as i8, t.space_6 as i8)
}

/// The button a palette is for, across its foot.
pub fn wide_primary_button(ui: &mut Ui, label: &str) -> Response {
    let t = Tokens::get();
    let draw = |ui: &mut Ui| {
        let words = RichText::new(tr_label(label)).size(t.font_label).bold_face();
        let widget = tone::widget(ui, words.into(), Tone::Primary).corner_radius(t.control_radius);
        ui.add_sized(vec2(dimension(ui.available_width()), t.form_button_height), widget)
    };
    let response = Frame::NONE.inner_margin(foot_margin()).show(ui, draw).inner;
    t.button_bevel(ui, &response, false);
    pointing_hand(ui, &response);
    response
}

/// One of a row of buttons of the same width.
pub struct PairButton<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub icon: Option<&'a str>,
}

/// Two buttons that share the foot of a palette; each can be on.
pub fn button_pair(ui: &mut Ui, key: &str, states: [bool; 2], buttons: [PairButton<'_>; 2]) -> (bool, bool) {
    let [first, second] = button_row(ui, key, states, buttons);
    (first, second)
}

/// Buttons that share the width of a card.
pub fn button_row_in_card<const N: usize>(ui: &mut Ui, key: &str, buttons: [PairButton<'_>; N]) -> [bool; N] {
    button_row(ui, key, [false; N], buttons)
}

fn button_row<const N: usize>(ui: &mut Ui, key: &str, states: [bool; N], buttons: [PairButton<'_>; N]) -> [bool; N] {
    let gap = Tokens::get().space_6;
    let mut pressed = [false; N];
    Frame::NONE.inner_margin(foot_margin()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let width = dimension((ui.available_width() - gap * N.saturating_sub(1) as f32) / N.max(1) as f32);
            for ((button, on), pressed) in buttons.iter().zip(states).zip(&mut pressed) {
                *pressed = shared_button(ui, key, button, on, width);
            }
        });
    });
    pressed
}

fn shared_button(ui: &mut Ui, key: &str, button: &PairButton<'_>, on: bool, width: f32) -> bool {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.form_button_height), Sense::click());
    let look = tone::look(ui, Some(&response), if on { Tone::Selected } else { Tone::Normal });
    ui.painter().rect(rect, t.control_radius, look.fill, look.stroke, StrokeKind::Inside);
    let label = tr_label(button.label);
    let words = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(t.font_label), look.ink);
    let icon = t.sketch_footer_icon_size;
    let lead = if button.icon.is_some() { icon + t.space_4 } else { 0.0 };
    // The icon and the words are centred as one; a label too long for the button is cut by it.
    let left = rect.center().x - (lead + words.size().x) / 2.0;
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    if let Some(name) = button.icon {
        let place = Rect::from_center_size(pos2(left + icon / 2.0, rect.center().y), vec2(icon, icon));
        crate::icons::paint_icon(&painter, place, name, f32::from(t.icon.a()) / 255.0);
    }
    painter.galley(pos2(left + lead, rect.center().y - words.size().y / 2.0), words, look.ink);
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, label));
    t.button_bevel(ui, &response, on);
    pointing_hand(ui, &response);
    publish_target(&format!("{key}:{}", button.key), rect);
    response.backing_on_hover_text(label).clicked()
}

/// The surface of a button that stays pressed, for one painted by its caller: the selection's
/// fill with a line of the accent under the label.
pub fn persistent_button_shape(ui: &Ui, response: &Response, rect: Rect) -> Shape {
    let t = Tokens::get();
    let inset = t.space_8.min(rect.width() / 4.0);
    let y = rect.bottom() - t.space_4;
    let line = [pos2(rect.left() + inset, y), pos2(rect.right() - inset, y)];
    let mut shapes = vec![Shape::rect_filled(rect, t.radius_sm, tone::selected(&t).0), Shape::line_segment(line, Stroke::new(2.0, t.accent))];
    if response.has_focus() {
        shapes.push(native_button_focus(ui, response, rect));
    }
    Shape::Vec(shapes)
}

/// The ring egui draws around a focused button, for one painted by its caller.
pub fn native_button_focus(ui: &Ui, response: &Response, rect: Rect) -> Shape {
    let ring = ui.style().interact(response).bg_stroke;
    Shape::rect_stroke(rect, Tokens::get().radius_sm, ring, StrokeKind::Inside)
}

/// A button that opens a list of actions, inside a table.
pub fn action_menu<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    let shown = crate::Menu::button(ui, tr_label(label), |ui| crate::scope(ui, add));
    publish_target(&format!("dialog:menu:{label}"), shown.response.rect);
    shown
}

/// A command of the ribbon that did not fit in it, as a row of the menu that holds the rest.
pub fn command_menu_button(ui: &mut Ui, id: &str, label: &str, icon: &str, shortcut: &str, enabled: bool) -> Response {
    crate::MenuItem { shortcut, enabled, ..crate::MenuItem::new(id, label, icon) }.show(ui)
}
