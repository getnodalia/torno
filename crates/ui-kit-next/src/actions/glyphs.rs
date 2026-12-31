// SPDX-License-Identifier: MIT OR Apache-2.0
//! Icon buttons, alone or with words.

use egui::{Align2, Color32, FontId, Id, Key, Modifiers, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_target;

use super::buttons::{Tone, paint_button};
use crate::widget::{self, focus_ring, hand, row_label};
use crate::{BackingTooltipExt as _, StageAction, container, icons, settings_search, style, type_face};

pub const MOVE_UP: &str = "▲";
pub const MOVE_DOWN: &str = "▼";

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Quiet,
    Mirrored,
}

fn icon_at(ui: &mut Ui, rect: Rect, icon: &str, label: &str, look: Look, ink: Option<Color32>) -> Response {
    let shown = torno_ui_text::tr_label(label);
    if widget::left_out(ui, &[label, shown]) || !rect.is_finite() {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    // The host can hand the keyboard to the button of the next label by naming this id.
    let id = ui.make_persistent_id(("icon_button", icon, label));
    let response = hand(ui.interact(rect, id, Sense::click()));
    if response.clicked() {
        response.request_focus();
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = style::control_radius(&t);
        let lit = response.enabled() && (response.hovered() || response.has_focus());
        if response.enabled() && response.hovered() {
            painter.rect_filled(rect, radius, t.hover);
        }
        focus_ring(painter, rect, radius, &response, &t);
        let mut colour = ink.unwrap_or(if lit { t.form_ink } else { t.form_dim });
        let inner = if look == Look::Quiet {
            colour = colour.gamma_multiply(0.7);
            Rect::from_center_size(rect.center(), vec2(t.space_12, t.space_12))
        } else {
            rect.shrink(t.form_icon_inset.min(rect.width().min(rect.height()) / 2.0).max(0.0))
        };
        if !response.enabled() {
            colour = t.form_dim.gamma_multiply(0.6);
        }
        if look == Look::Mirrored {
            icons::paint_ink_mirrored(painter, inner, icon, colour);
        } else {
            icons::paint_ink(painter, inner, icon, colour);
        }
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, shown));
    widget::remember(ui, label, rect);
    response.on_backed_text(shown.to_owned())
}

/// A square button with an icon in `rect`; `label` is its tooltip and accessible name.
pub fn icon_button_at(ui: &mut Ui, rect: Rect, icon: &str, label: &str) -> Response {
    icon_at(ui, rect, icon, label, Look::Plain, None)
}

/// [`icon_button_at`] with a smaller, fainter icon.
pub fn quiet_icon_button_at(ui: &mut Ui, rect: Rect, icon: &str, label: &str) -> Response {
    icon_at(ui, rect, icon, label, Look::Quiet, None)
}

pub fn mirrored_icon_button_at(ui: &mut Ui, rect: Rect, icon: &str, label: &str) -> Response {
    icon_at(ui, rect, icon, label, Look::Mirrored, None)
}

pub fn icon_button_colored(ui: &mut Ui, rect: Rect, icon: &str, label: &str, ink: Option<Color32>) -> Response {
    icon_at(ui, rect, icon, label, Look::Plain, ink)
}

pub struct FilterButton<R> {
    pub response: Response,
    pub badge: Option<Rect>,
    pub inner: Option<R>,
}

/// An icon button that opens a popup of choices, with how many are picked on a badge.
pub fn filter_button_at<R>(ui: &mut Ui, rect: Rect, icon: &str, label: &str, picked: usize, add: impl FnOnce(&mut Ui) -> R) -> FilterButton<R> {
    let t = Tokens::get();
    let response = icon_button_at(ui, rect, icon, label);
    let popup = egui::Popup::default_response_id(&response);
    if egui::Popup::is_id_open(ui.ctx(), popup) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        egui::Popup::close_id(ui.ctx(), popup);
    }
    let badge = (picked > 0 && rect.is_finite()).then(|| {
        let count = if picked > 99 { "99+".to_owned() } else { picked.to_string() };
        let galley = widget::unwrapped(ui, &count, type_face::semibold(t.font_badge), t.on_accent);
        let size = vec2((galley.size().x + t.space_4).max(galley.size().y), galley.size().y);
        let badge = Rect::from_min_size(pos2(rect.right() - size.x, rect.top()), size);
        ui.painter().rect_filled(badge, style::pill(size.y), t.accent);
        widget::paint_centred(ui.painter(), badge, galley, t.on_accent);
        badge
    });
    let inner = container::toggle(&response, add).map(|shown| shown.inner);
    FilterButton { response, badge, inner }
}

/// A small action of a list row. The two move glyphs are drawn as chevrons.
pub fn compact_button(ui: &mut Ui, glyph: &str, tooltip: &str, enabled: bool, selected: bool) -> Response {
    let tip = torno_ui_text::tr_label(tooltip);
    if widget::left_out(ui, &[tooltip, tip]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let chevron = match glyph {
        MOVE_UP => Some("ndl:chevron-up"),
        MOVE_DOWN => Some("ndl:chevron-down"),
        _ => None,
    };
    let height = t.form_close_size;
    let font = type_face::medium(t.font_small);
    let galley = chevron.is_none().then(|| widget::unwrapped(ui, glyph, font, Color32::PLACEHOLDER));
    let width = galley.as_ref().map_or(height, |g| (g.size().x + t.space_8).max(height));
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let enabled = enabled && ui.is_enabled();
    let mut response = if enabled { hand(response) } else { response };
    response.flags.set(egui::response::Flags::ENABLED, enabled);
    if ui.is_rect_visible(rect) {
        let ink = paint_button(ui, rect, &response, if selected { Tone::Selected } else { Tone::Bare });
        match (chevron, galley) {
            (Some(name), _) => icons::paint_ink(ui.painter(), rect.shrink(t.space_4), name, ink),
            (None, Some(galley)) => widget::paint_centred(ui.painter(), rect, galley, ink),
            (None, None) => {}
        }
    }
    let name = if tip.is_empty() { glyph } else { tip };
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, name));
    if ui.is_visible() {
        publish_target(&format!("dialog:button:{}:{glyph}", row_label(ui)), rect);
    }
    response.on_backed_text(tip.to_owned())
}

struct Labelled<'a> {
    label: &'a str,
    icon: Option<&'a str>,
    icon_size: f32,
    enabled: bool,
    tone: Tone,
    font: FontId,
    padding: f32,
    height: f32,
}

/// The gap between the icon and the words of a button.
const WORD_GAP: f32 = style::ICON_GAP;

impl Labelled<'_> {
    fn icon_room(&self) -> f32 {
        let gap = if self.label.is_empty() { 0.0 } else { WORD_GAP };
        self.icon.map_or(0.0, |_| self.icon_size + gap)
    }

    fn width(&self, ui: &Ui) -> f32 {
        let words = if self.label.is_empty() { 0.0 } else { widget::unwrapped(ui, self.label, self.font.clone(), Color32::PLACEHOLDER).size().x };
        (words + self.icon_room() + 2.0 * self.padding).max(self.height).ceil()
    }

    fn show(&self, ui: &mut Ui, name: &str) -> Response {
        let width = self.width(ui);
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height), if self.enabled { Sense::click() } else { Sense::hover() });
        let enabled = self.enabled && ui.is_enabled();
        let mut response = if enabled { hand(response) } else { response };
        response.flags.set(egui::response::Flags::ENABLED, enabled);
        if ui.is_rect_visible(rect) {
            let ink = paint_button(ui, rect, &response, self.tone);
            let painter = ui.painter_at(rect);
            let galley = (!self.label.is_empty()).then(|| widget::line(ui, self.label, self.font.clone(), ink, rect.width()));
            let total = self.icon_room() + galley.as_ref().map_or(0.0, |g| g.size().x);
            let mut x = rect.center().x - total / 2.0;
            if let Some(icon) = self.icon {
                let square = Rect::from_min_size(pos2(x, rect.center().y - self.icon_size / 2.0), vec2(self.icon_size, self.icon_size));
                icons::paint_ink(&painter, square, icon, ink);
                x += self.icon_room();
            }
            if let Some(galley) = galley {
                painter.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
            }
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
        response
    }
}

fn publish_labelled(ui: &Ui, label: &str, rect: Rect) {
    if ui.is_visible() {
        publish_target(&format!("dialog:button:{}:{label}", row_label(ui)), rect);
    }
}

fn icon_words(ui: &mut Ui, label: &str, shown: &str, icon: &str, enabled: bool, tone: Tone, lower: f32) -> Response {
    if widget::left_out(ui, &[label, shown]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let button = Labelled {
        label: shown,
        icon: (!icon.is_empty()).then_some(icon),
        icon_size: t.space_14,
        enabled,
        tone,
        font: FontId::proportional(t.font_label),
        padding: t.space_10,
        height: (t.control_height - lower).max(style::TARGET),
    };
    let response = button.show(ui, shown);
    publish_labelled(ui, label, response.rect);
    widget::remember(ui, label, response.rect);
    response
}

/// Icon and translated words; `danger` words in the error colour.
pub fn icon_label_button(ui: &mut Ui, label: &str, icon: &str, enabled: bool, danger: bool) -> Response {
    let tone = if danger { Tone::QuietDanger } else { Tone::Normal };
    icon_words(ui, label, torno_ui_text::tr_label(label), icon, enabled, tone, 0.0)
}

/// A lower [`icon_label_button`] whose label is shown as given.
pub fn compact_icon_label_button(ui: &mut Ui, label: &str, icon: &str, enabled: bool) -> Response {
    icon_words(ui, label, label, icon, enabled, Tone::Normal, 2.0)
}

/// An icon alone; `label` is its tooltip and accessible name.
pub fn icon_action(ui: &mut Ui, label: &str, icon: &str, enabled: bool, danger: bool) -> Response {
    if widget::left_out(ui, &[label]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let button = Labelled {
        label: "",
        icon: Some(icon),
        icon_size: style::ICON,
        enabled,
        tone: if danger { Tone::QuietDanger } else { Tone::Normal },
        font: type_face::medium(t.font_button),
        padding: 0.0,
        height: t.control_height,
    };
    let response = button.show(ui, label);
    publish_labelled(ui, label, response.rect);
    widget::remember(ui, label, response.rect);
    response.on_backed_text(label.to_owned())
}

fn action<'a>(t: &Tokens, label: &'a str, icon: Option<&'a str>, enabled: bool, primary: bool) -> Labelled<'a> {
    let padding = if primary {
        t.space_16
    } else if icon.is_some() {
        t.space_10
    } else {
        t.space_12
    };
    Labelled {
        label,
        icon,
        icon_size: style::ICON,
        enabled,
        tone: if primary { Tone::Primary } else { Tone::Normal },
        font: if primary { type_face::semibold(t.font_button) } else { type_face::medium(t.font_button) },
        padding,
        height: t.control_height,
    }
}

pub fn icon_label_action(ui: &mut Ui, label: &str, icon: Option<&str>, enabled: bool, primary: bool) -> Response {
    if widget::left_out(ui, &[label]) {
        return settings_search::hidden_response(ui);
    }
    let response = action(&Tokens::get(), label, icon, enabled, primary).show(ui, label);
    publish_labelled(ui, label, response.rect);
    widget::remember(ui, label, response.rect);
    response
}

/// Exactly the width [`icon_label_action`] takes.
pub fn icon_label_width(ui: &Ui, label: &str, icon: Option<&str>, primary: bool) -> f32 {
    action(&Tokens::get(), label, icon, true, primary).width(ui)
}

/// The selected thing's name as a chip, then a button per action. Returns the action clicked,
/// or `actions.len()` for the name.
pub fn selection_actions(ui: &mut Ui, name: &str, actions: &[StageAction<'_>]) -> Option<usize> {
    let t = Tokens::get();
    let mut picked = None;
    let base = Id::unique(("torno-kit/selection", ui.scope_id()));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_4;
        let font = type_face::semibold(t.font_small);
        let galley = widget::line(ui, name, font, t.form_ink, t.form_label_width);
        // The bar over the model is compact.
        let side = t.control_height - t.space_8;
        let size = vec2(galley.size().x + 2.0 * t.space_8, side);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let response = hand(ui.interact(rect, base.with("name"), Sense::click()));
        let radius = style::pill(rect.height());
        let fill = if response.hovered() { widget::mix(t.accent_soft, t.form_ink, 0.08) } else { t.accent_soft };
        ui.painter().rect_filled(rect, radius, fill);
        focus_ring(ui.painter(), rect, radius, &response, &t);
        let ink = widget::readable(&t, fill, t.form_ink);
        let at = rect.center() - galley.size() / 2.0;
        ui.painter().galley_with_override_text_color(at, galley, ink);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        publish_target("selection:name", rect);
        if response.clicked() {
            picked = Some(actions.len());
        }
        response.on_backed_text(name.to_owned());
        for (i, action) in actions.iter().enumerate() {
            let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
            let enabled = action.enabled && ui.is_enabled();
            let response = ui.interact(rect, base.with(i), if enabled { Sense::click() } else { Sense::hover() });
            let mut response = if enabled { hand(response) } else { response };
            response.flags.set(egui::response::Flags::ENABLED, enabled);
            let tone = if action.primary { Tone::Primary } else { Tone::Normal };
            let ink = paint_button(ui, rect, &response, tone);
            match action.icon {
                Some(icon) => icons::paint_ink(ui.painter(), rect.shrink(t.space_4), icon, ink),
                None => {
                    let first = action.label.chars().next().map(String::from).unwrap_or_default();
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, first, type_face::semibold(t.font_button), ink);
                }
            }
            response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, action.label));
            publish_target(&format!("selection:action:{i}"), rect);
            if response.clicked() {
                picked = Some(i);
            }
            let tip = action.reason.filter(|_| !enabled).unwrap_or(action.label);
            response.on_backed_text(tip.to_owned());
        }
    });
    picked
}
