//! Buttons that are an icon, or an icon with a word beside it.
use crate::BackingTooltipExt as _;
use crate::{paint_text, type_face};
use egui::{Align2, Color32, FontId, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::publish_target;
use torno_ui_text::tr_label;

use super::buttons::publish_button;
use super::pointing_hand;
use super::tone::{self, Tone};

/// Moving something in a list goes somewhere: these are not disclosures.
pub const MOVE_UP: &str = "▲";
pub const MOVE_DOWN: &str = "▼";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Glyph {
    Full,
    /// A small and faint one, with the hit target of the others.
    Quiet,
    /// The other hand of an icon that has a direction.
    Mirrored,
}

/// An icon button that fills `rect`.
pub fn icon_button_at(ui: &mut Ui, rect: Rect, icon: &str, label: &str) -> Response {
    glyph_button(ui, rect, icon, label, None, Glyph::Full)
}

/// [`icon_button_at`] with less weight, for what is seldom needed.
pub fn quiet_icon_button_at(ui: &mut Ui, rect: Rect, icon: &str, label: &str) -> Response {
    glyph_button(ui, rect, icon, label, None, Glyph::Quiet)
}

/// [`icon_button_at`] with its icon turned left to right.
pub fn mirrored_icon_button_at(ui: &mut Ui, rect: Rect, icon: &str, label: &str) -> Response {
    glyph_button(ui, rect, icon, label, None, Glyph::Mirrored)
}

/// [`icon_button_at`] in an ink of the caller's.
pub fn icon_button_colored(ui: &mut Ui, rect: Rect, icon: &str, label: &str, ink: Option<Color32>) -> Response {
    glyph_button(ui, rect, icon, label, ink, Glyph::Full)
}

fn glyph_button(ui: &mut Ui, rect: Rect, icon: &str, label: &str, ink: Option<Color32>, glyph: Glyph) -> Response {
    let t = Tokens::get();
    let response = ui.interact(rect, ui.make_persistent_id(("icon_button", icon, label)), Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    if response.hovered() {
        ui.painter().rect_filled(rect, t.control_radius, t.hover);
    }
    let own = match (response.hovered() || response.has_focus(), glyph) {
        (true, _) => t.form_ink,
        (false, Glyph::Quiet) => t.form_dim.lerp_to_gamma(t.control_fill, 0.35),
        (false, _) => t.form_dim,
    };
    let ink = ink.unwrap_or(own);
    let place = match glyph {
        Glyph::Quiet => Rect::from_center_size(rect.center(), vec2(t.space_12, t.space_12)),
        Glyph::Full | Glyph::Mirrored => rect.shrink(t.form_icon_inset),
    };
    if glyph == Glyph::Mirrored {
        crate::icons::paint_ink_mirrored(ui.painter(), place, icon, ink);
    } else {
        crate::icons::paint_ink(ui.painter(), place, icon, ink);
    }
    let name = tr_label(label);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    pointing_hand(ui, &response);
    response.backing_on_hover_text(name)
}

/// What a filter button drew, and what its open list returned.
pub struct FilterButton<R> {
    pub response: Response,
    pub badge: Option<Rect>,
    pub inner: Option<R>,
}

/// The button of a filter: it opens a list that stays open while its choices are ticked, and a
/// badge on its corner counts the ones that are.
pub fn filter_button_at<R>(ui: &mut Ui, rect: Rect, icon: &str, label: &str, picked: usize, add: impl FnOnce(&mut Ui) -> R) -> FilterButton<R> {
    let response = icon_button_at(ui, rect, icon, label);
    let badge = (picked > 0).then(|| count_badge(ui, rect, picked));
    let list = crate::Container::new(ui.ctx(), crate::Surface::Popup).menu(&response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let open = list.is_open();
    let inner = list.show(|ui| crate::scope(ui, add)).map(|shown| shown.inner);
    if open {
        // Esc closed the list: it is not for the card below too.
        ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }
    FilterButton { response, badge, inner }
}

fn count_badge(ui: &Ui, button: Rect, count: usize) -> Rect {
    let t = Tokens::get();
    let digits = ui.painter().layout_no_wrap(count.to_string(), FontId::proportional(t.font_small), t.on_accent);
    let height = digits.size().y;
    let width = (digits.size().x + t.space_4).max(height);
    let badge = Align2::RIGHT_TOP.anchor_size(button.right_top(), vec2(width, height));
    ui.painter().rect_filled(badge, height / 2.0, t.accent);
    ui.painter().galley(badge.center() - digits.size() / 2.0, digits, t.on_accent);
    badge
}

/// The small actions of a table's row. The arrows are icons, whatever the font has.
pub fn compact_button(ui: &mut Ui, glyph: &str, tooltip: &str, enabled: bool, selected: bool) -> Response {
    let t = Tokens::get();
    let arrow = [MOVE_UP, MOVE_DOWN].contains(&glyph);
    let width = t.form_close_size - if arrow { t.space_4 } else { 0.0 };
    let draw = |ui: &mut Ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(width, t.form_close_size), Sense::click());
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, t.control_radius, t.selected_bg);
        } else if response.hovered() {
            painter.rect_filled(rect, t.control_radius, t.hover);
        }
        let ink = match (enabled, selected) {
            (false, _) => t.form_dim.gamma_multiply(0.35),
            (true, true) => t.form_primary,
            (true, false) => t.form_dim,
        };
        let place = rect.shrink(t.form_icon_inset);
        match glyph {
            MOVE_UP => crate::icons::paint_ink_flipped(painter, place, "chevron", ink),
            MOVE_DOWN => crate::icons::paint_ink(painter, place, "chevron", ink),
            _ => {
                painter.text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(t.font_label), ink);
            }
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), glyph));
        response
    };
    let response = ui.add_enabled_ui(enabled, draw).inner;
    publish_button(ui, &response, glyph);
    pointing_hand(ui, &response);
    response.backing_on_hover_text(tr_label(tooltip))
}

/// How a button with an icon and a word is built.
#[derive(Clone, Copy)]
struct Labelled<'a> {
    label: &'a str,
    icon: Option<&'a str>,
    tone: Tone,
    dense: bool,
}

impl Labelled<'_> {
    fn primary(&self) -> bool {
        self.tone == Tone::Primary
    }

    fn font(&self) -> FontId {
        let t = Tokens::get();
        if self.primary() { type_face::semibold(t.font_button) } else { FontId::proportional(t.font_label) }
    }

    /// The room at each side of the contents.
    fn side(&self) -> f32 {
        let t = Tokens::get();
        match (self.primary(), self.icon) {
            (true, _) => t.space_16,
            (false, Some(_)) => t.space_10,
            (false, None) => t.space_12,
        }
    }

    /// The icon and the gap after it.
    fn lead(&self) -> f32 {
        let t = Tokens::get();
        if self.icon.is_some() { t.space_14 + t.space_6 } else { 0.0 }
    }

    fn width(&self, ui: &Ui) -> f32 {
        let words = ui.painter().layout_no_wrap(self.label.to_owned(), self.font(), Tokens::get().form_ink);
        words.size().x.ceil() + self.lead() + 2.0 * self.side()
    }

    fn show(&self, ui: &mut Ui, enabled: bool) -> Response {
        let width = self.width(ui);
        let draw = |ui: &mut Ui| self.draw(ui, width);
        // In a page of settings the button is a widget of the row; elsewhere it stands in its own
        // scope. A scope can't tell a wrapping row how wide it wants to be.
        let response = if crate::settings_page_active(ui) { ui.add_enabled(enabled, draw) } else { ui.add_enabled_ui(enabled, draw).inner };
        publish_button(ui, &response, self.label);
        response
    }

    fn draw(&self, ui: &mut Ui, width: f32) -> Response {
        let t = Tokens::get();
        let height = if self.dense { t.control_height - t.space_2 } else { t.control_height };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let look = tone::look(ui, Some(&response), self.tone);
        ui.painter().rect(rect, t.control_radius, look.fill, look.stroke, egui::StrokeKind::Inside);
        let left = rect.left() + self.side();
        if let Some(icon) = self.icon {
            let place = Rect::from_center_size(pos2(left + t.space_14 / 2.0, rect.center().y), vec2(t.space_14, t.space_14));
            crate::icons::paint_ink(ui.painter(), place, icon, look.ink);
        }
        let words = Rect::from_min_max(pos2(left + self.lead(), rect.top()), rect.max);
        paint_text(ui, words, self.label, self.font(), look.ink, false);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), self.label));
        pointing_hand(ui, &response);
        response
    }
}

fn plain_or_danger(danger: bool) -> Tone {
    if danger { Tone::DangerQuiet } else { Tone::Normal }
}

/// An action with its icon before its words.
pub fn icon_label_button(ui: &mut Ui, label: &str, icon: &str, enabled: bool, danger: bool) -> Response {
    Labelled { label: tr_label(label), icon: Some(icon), tone: plain_or_danger(danger), dense: false }.show(ui, enabled)
}

/// [`icon_label_button`] a little lower, for a crowded strip.
pub fn compact_icon_label_button(ui: &mut Ui, label: &str, icon: &str, enabled: bool) -> Response {
    Labelled { label, icon: Some(icon), tone: Tone::Normal, dense: true }.show(ui, enabled)
}

/// An action that is only an icon, with its name for the tooltip and assistive tools.
pub fn icon_action(ui: &mut Ui, label: &str, icon: &str, enabled: bool, danger: bool) -> Response {
    let response = icon_label_button(ui, "", icon, enabled, danger).backing_on_hover_text(label);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled && ui.is_enabled(), label));
    response
}

fn stage_action<'a>(label: &'a str, icon: Option<&'a str>, primary: bool) -> Labelled<'a> {
    Labelled { label, icon, tone: if primary { Tone::Primary } else { Tone::Normal }, dense: false }
}

/// An action of a stage's bar; one of them can be the one the stage is for.
pub fn icon_label_action(ui: &mut Ui, label: &str, icon: Option<&str>, enabled: bool, primary: bool) -> Response {
    stage_action(label, icon, primary).show(ui, enabled)
}

/// The width [`icon_label_action`] takes.
pub fn icon_label_width(ui: &Ui, label: &str, icon: Option<&str>, primary: bool) -> f32 {
    stage_action(label, icon, primary).width(ui)
}

/// What is selected, by name, and what can be done with it. Returns the action pressed, or the
/// number of actions when it was the name.
pub fn selection_actions(ui: &mut Ui, name: &str, actions: &[crate::StageAction<'_>]) -> Option<usize> {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx()).ink;
    let side = t.control_height - t.space_2;
    ui.spacing_mut().interact_size.y = side;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_2;
        let font = type_face::semibold(t.font_small);
        let words = ui.painter().layout_no_wrap(name.to_owned(), font.clone(), accent).size().x;
        let (rect, chip) = ui.allocate_exact_size(vec2(words.min(t.form_label_width) + t.space_12, side), Sense::click());
        chip.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
        paint_text(ui, rect.shrink2(vec2(t.space_6, 0.0)), name, font, accent, false);
        publish_target("selection:name", rect);
        let mut pressed = chip.clicked().then_some(actions.len());
        for (index, action) in actions.iter().enumerate() {
            let draw = |ui: &mut Ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                icon_button_colored(ui, rect, action.icon.unwrap_or("inspect"), action.label, action.primary.then_some(accent))
            };
            let response = ui.add_enabled_ui(action.enabled, draw).inner;
            publish_target(&format!("selection:action:{index}"), response.rect);
            if response.clicked() {
                pressed = Some(index);
            }
            if let Some(reason) = action.reason {
                response.backing_on_disabled_hover_text(reason);
            }
        }
        pressed
    })
    .inner
}
