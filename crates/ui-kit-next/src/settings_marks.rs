// SPDX-License-Identifier: MIT OR Apache-2.0
//! Badges, chips, key caps and the other small marks of a settings page.

use egui::{FontId, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

use crate::icons::{glyphs, paint_ink};
use crate::widget::{self, held};
use crate::{BackingTooltipExt as _, settings_block, settings_search, style, text, type_face};

#[derive(Clone, Copy)]
pub enum SettingsBadgeTone {
    Neutral,
    Accent,
    Warning,
    Success,
}

const BADGE_HEIGHT: f32 = 18.0;

/// A short state in a pill.
pub fn settings_state_badge(ui: &mut Ui, label: &str, tone: SettingsBadgeTone) -> Response {
    if widget::left_out(ui, &[label]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let (fill, wanted) = match tone {
        SettingsBadgeTone::Neutral => (t.control_fill, t.form_dim),
        SettingsBadgeTone::Accent => (t.accent_soft, t.form_ink),
        SettingsBadgeTone::Warning => (widget::mix(t.panel, t.warning, 0.18), t.warning),
        SettingsBadgeTone::Success => (widget::mix(t.panel, t.form_success, 0.18), t.form_success),
    };
    let font = type_face::medium(t.font_badge);
    let need = text::width(ui, label, font.clone()).ceil();
    // Only a settings page squeezes a badge; elsewhere it is whole.
    let room = if settings_block::settings_page_active(ui) { (widget::available(ui) - 2.0 * t.space_8).max(0.0) } else { f32::INFINITY };
    let ink = widget::readable(&t, fill, wanted);
    let galley = widget::line(ui, label, font, ink, need.min(room) + 0.5);
    let cut = galley.elided;
    let size = vec2(galley.size().x + 2.0 * t.space_8, galley.size().y.max(BADGE_HEIGHT));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, label));
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, style::pill(rect.height()), fill);
        widget::paint_centred(ui.painter(), rect, galley, ink);
    }
    widget::remember(ui, label, rect);
    if cut { response.on_backed_text(label.to_owned()) } else { response }
}

/// A dot that says something here was changed.
pub fn settings_change_dot(ui: &mut Ui, label: &str) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(t.space_8, t.space_8), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, label));
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, t.accent);
    }
    response.on_backed_text(label.to_owned())
}

/// The button that names the profile in use and whether it was changed.
pub fn settings_profile_button(ui: &mut Ui, label: &str, name: &str, edited: bool, changed_hint: &str) -> Response {
    if widget::left_out(ui, &[label, name]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let width = widget::available(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 2.0 * t.space_24), Sense::hover());
    let id = ui.make_persistent_id(("profile", label));
    let response = widget::hand(ui.interact(rect, id, Sense::click()));
    let enabled = response.enabled();
    let spoken = format!("{label}: {name}");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &spoken));

    let pad = t.space_10;
    let side = style::ICON;
    let icon = Rect::from_min_size(pos2(rect.left() + pad, rect.center().y - side / 2.0), vec2(side, side));
    let chevron = Rect::from_min_size(pos2(rect.right() - pad - side, icon.top()), vec2(side, side));
    let start = icon.right() + t.space_8;
    let end = (chevron.left() - t.space_8).max(start);
    let label_galley = widget::line(ui, label, FontId::proportional(t.font_small), t.form_dim, end - start);
    let dot_room = if edited { t.space_8 + t.space_6 } else { 0.0 };
    let name_galley = widget::line(ui, name, type_face::semibold(t.font_label), t.form_ink, (end - start - dot_room).max(0.0));
    let cut = name_galley.elided;
    let half = rect.height() / 2.0;
    let label_rect = Rect::from_min_size(pos2(start, rect.top() + half - label_galley.size().y), vec2(end - start, label_galley.size().y));
    let name_rect = Rect::from_min_size(pos2(start, rect.top() + half), name_galley.size());
    let dot = Rect::from_center_size(pos2(name_rect.right() + t.space_6 + t.space_4, name_rect.center().y), vec2(t.space_8, t.space_8));

    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        let fill = if held(ui, &response) || response.hovered() { widget::mix(style::surface(&t), t.form_ink, 0.06) } else { style::surface(&t) };
        ui.painter().rect_filled(rect, radius, fill);
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
        paint_ink(ui.painter(), icon, "ndl:user", t.form_dim);
        paint_ink(ui.painter(), chevron, "ndl:chevron-down", t.form_dim);
        widget::paint_left(ui.painter(), label_rect, label_galley, t.form_dim);
        widget::paint_left(ui.painter(), name_rect, name_galley, t.form_ink);
        if edited {
            ui.painter().circle_filled(dot.center(), dot.width() / 2.0, t.accent);
        }
    }
    if ui.is_visible() {
        publish_rect("prefs:profile:sidebar_card", rect);
        for (part, at) in [("icon", icon), ("label", label_rect), ("name", name_rect), ("chevron", chevron)] {
            publish_rect(&format!("prefs:profile:{part}"), at);
        }
        if edited {
            publish_target("prefs:profile:edited", dot);
        }
    }
    widget::remember(ui, label, rect);
    let mut hint = String::new();
    if cut {
        hint.push_str(name);
    }
    if edited && !changed_hint.is_empty() {
        if !hint.is_empty() {
            hint.push('\n');
        }
        hint.push_str(changed_hint);
    }
    if hint.is_empty() { response } else { response.on_backed_text(hint) }
}

/// What a chip shows besides its words.
#[derive(Default)]
pub struct SettingsChip<'a> {
    pub key: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub accent: bool,
    pub monospace: bool,
    /// Gives the chip a close button, named by this.
    pub remove: Option<&'a str>,
    pub compact: bool,
}

/// A word in a pill. With `remove`, the response is the close button's.
pub fn settings_chip(ui: &mut Ui, label: &str, chip: SettingsChip<'_>) -> Response {
    if widget::left_out(ui, &[label]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let height = if chip.compact { t.control_height - t.space_6 } else { t.control_height - t.space_4 };
    let pad = if chip.compact { t.space_6 } else { t.space_8 };
    let font = if chip.monospace { FontId::monospace(t.font_small) } else { type_face::medium(t.font_small) };
    let fill = if chip.accent { t.accent_soft } else { style::surface(&t) };
    let ink = widget::readable(&t, fill, t.form_ink);
    let lead = chip.icon.map_or(0.0, |_| style::ICON + style::ICON_GAP);
    let close = chip.remove.map_or(0.0, |_| style::ICON + t.space_4);
    let room = (widget::available(ui) - 2.0 * pad - lead - close).max(0.0);
    let need = text::width(ui, label, font.clone()).ceil();
    // In a wrapped row a chip takes the whole of the next line before it is cut.
    let limit = if ui.layout().main_wrap() { need.min((ui.max_rect().width() - 2.0 * pad - lead - close).max(0.0)) } else { need.min(room) };
    let galley = widget::line(ui, label, font, ink, limit + 0.5);
    let cut = galley.elided;
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 2.0 * pad + lead + close, height), Sense::hover());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, label));
    let visible = ui.is_rect_visible(rect);
    if visible {
        ui.painter().rect_filled(rect, style::pill(rect.height()), fill);
        let mut x = rect.left() + pad;
        if let Some(icon) = chip.icon {
            let square = Rect::from_min_size(pos2(x, rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
            if icon == "lock" {
                glyphs::badge(ui.painter(), square, icon, ink);
            } else {
                paint_ink(ui.painter(), square, icon, ink);
            }
            x += lead;
        }
        widget::paint_left(ui.painter(), Rect::from_min_max(pos2(x, rect.top()), rect.max), galley, ink);
    }
    let response = if cut { response.on_backed_text(label.to_owned()) } else { response };
    if ui.is_visible()
        && let Some(key) = chip.key
    {
        publish_target(&format!("dialog:list:{key}"), rect);
    }
    widget::remember(ui, label, rect);
    let Some(remove) = chip.remove else { return response };

    let square = Rect::from_min_size(pos2(rect.right() - pad - style::ICON, rect.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
    let id = response.id.with("remove");
    let button = widget::hand(ui.interact(square, id, Sense::click()));
    let enabled = button.enabled();
    button.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, remove));
    if visible {
        let hot = button.hovered() || button.has_focus();
        paint_ink(ui.painter(), square, "ndl:close", if hot { t.error } else { t.form_dim });
        widget::focus_ring(ui.painter(), square, style::pill(square.height()), &button, &t);
    }
    button.on_backed_text(remove.to_owned())
}

/// One key on a keyboard.
pub(crate) fn keycap(ui: &mut Ui, key: &str) -> Response {
    let t = Tokens::get();
    let galley = widget::unwrapped(ui, key, type_face::medium(t.font_small), t.form_ink);
    let size = vec2((galley.size().x + 2.0 * t.space_6).max(t.space_24).ceil(), t.control_height - t.space_8);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        ui.painter().rect_filled(rect, radius, style::surface(&t));
        ui.painter().rect_stroke(rect, radius, t.control_border_stroke(t.control_border), egui::StrokeKind::Inside);
        widget::paint_centred(ui.painter(), rect, galley, t.form_ink);
    }
    response
}

/// Keys and what they do: the keys in a column, the action beside them or under them.
pub fn settings_bindings(ui: &mut Ui, bindings: &[(&[&str], &str)]) {
    let t = Tokens::get();
    for (i, (keys, action)) in bindings.iter().enumerate() {
        let chord = keys.join(" + ");
        if widget::left_out(ui, &[action, &chord]) {
            continue;
        }
        let width = widget::available(ui);
        let column = (8.0 * t.space_24).min(width);
        let need = text::width(ui, action, FontId::proportional(t.font_label)).ceil();
        let beside = column + t.space_10 + need <= width;
        let top = ui.cursor().min;
        let mut caps = ui.new_child(UiBuilder::new().id_salt(("binding", i)).max_rect(Rect::from_min_size(top, vec2(column, 0.0))));
        caps.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(t.space_4, t.space_4);
            for key in *keys {
                keycap(ui, key);
            }
        });
        let caps_height = caps.min_rect().height().max(t.control_height);
        let words = if beside {
            Rect::from_min_size(pos2(top.x + column + t.space_10, top.y), vec2((width - column - t.space_10).max(0.0), 0.0))
        } else {
            Rect::from_min_size(pos2(top.x, top.y + caps_height), vec2(width, 0.0))
        };
        let galley = widget::wrapped(ui, action, FontId::proportional(t.font_label), t.form_ink, words.width());
        let line = galley.size().y.max(if beside { t.control_height - t.space_8 } else { 0.0 });
        let height = if beside { caps_height.max(line) } else { caps_height + line };
        let all = Rect::from_min_size(top, vec2(width, height));
        let response = ui.allocate_rect(all, Sense::hover());
        let enabled = ui.is_enabled();
        let spoken = format!("{chord}: {action}");
        response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, &spoken));
        if ui.is_rect_visible(all) {
            let y = if beside { top.y + (t.control_height - t.space_8 - galley.size().y).max(0.0) / 2.0 } else { words.top() };
            ui.painter().galley(pos2(words.left(), y), galley, t.form_ink);
        }
        widget::remember(ui, action, all);
    }
}

/// A sample of how precise numbers are.
pub fn settings_precision_sample(ui: &mut Ui, text: &str) {
    if settings_search::suppress_chrome(ui) {
        return;
    }
    let t = Tokens::get();
    ui.add(egui::Label::new(egui::RichText::new(text).font(FontId::monospace(t.font_small)).color(t.form_dim)).wrap());
}
