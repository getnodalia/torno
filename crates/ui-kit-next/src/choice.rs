// SPDX-License-Identifier: MIT OR Apache-2.0
//! Choices made of check boxes, icon toggles, selectable rows and chips.

use egui::{FontId, Id, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_target, publish_target_as};

use crate::widget::{self, focus_ring, hand};
use crate::{BackingTooltipExt as _, Segments, catalog, checks, form, icons, section, segments, settings_block, settings_search, style, type_face};

/// One cell of a grid of check boxes.
fn grid_cell(ui: &mut Ui, rect: Rect, id: Id, key: &str, shown: &str, value: &mut bool) {
    let t = Tokens::get();
    let mut response = hand(ui.interact(rect, id, Sense::click()));
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let side = t.space_14;
        let square = Rect::from_min_size(pos2(rect.left(), (rect.center().y - side / 2.0).round()), vec2(side, side));
        checks::paint_box(ui, square, &response, *value, false);
        focus_ring(ui.painter(), rect, style::control_radius(&t), &response, &t);
        let words = Rect::from_min_max(pos2(square.right() + t.space_8, rect.top()), rect.max);
        let ink = if response.enabled() { t.form_ink } else { t.form_dim };
        let galley = widget::line(ui, shown, FontId::proportional(t.font_label), ink, words.width());
        widget::paint_left(ui.painter(), words, galley, ink);
    }
    let (enabled, on) = (response.enabled(), *value);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, shown));
    if ui.is_visible() {
        publish_target_as(&format!("dialog:{key}"), &format!("dialog:checkbox:{key}"), rect);
    }
}

/// Check boxes in as many equal columns, up to `columns`, as fit the widest of their words.
pub fn checkbox_grid(ui: &mut Ui, items: &mut [(&str, &mut bool)], columns: usize) {
    if items.is_empty() {
        return;
    }
    let shown: Vec<&str> = items.iter().map(|(label, _)| torno_ui_text::tr_label(label)).collect();
    let mut texts = shown.clone();
    texts.extend(items.iter().map(|(label, _)| *label));
    if widget::left_out(ui, &texts) {
        return;
    }
    let t = Tokens::get();
    let font = FontId::proportional(t.font_label);
    let widest = shown.iter().map(|s| widget::unwrapped(ui, s, font.clone(), t.form_ink).size().x).fold(0.0, f32::max);
    let need = (t.space_14 + t.space_8 + widest).ceil();
    let width = widget::available(ui);
    let gap = t.space_8;
    let fitting = ((width + gap) / (need + gap)).floor().max(1.0) as usize;
    let columns = columns.clamp(1, fitting.max(1)).min(items.len());
    let cell = ((width - gap * (columns as f32 - 1.0)) / columns as f32).max(0.0);
    let height = t.form_checkbox_height;
    let rows = items.len().div_ceil(columns);
    let spacing = ui.spacing().item_spacing.y;
    let total = rows as f32 * height + rows.saturating_sub(1) as f32 * spacing;
    let (area, _) = ui.allocate_exact_size(vec2(width, total), Sense::hover());
    let base = Id::unique(("torno-kit/check-grid", ui.scope_id(), items.first().map(|(label, _)| *label)));
    for (i, ((key, value), shown)) in items.iter_mut().zip(&shown).enumerate() {
        let at = area.min + vec2((cell + gap) * (i % columns) as f32, (height + spacing) * (i / columns) as f32);
        grid_cell(ui, Rect::from_min_size(at, vec2(cell, height)), base.with(i), key, shown, value);
    }
    widget::remember(ui, items.first().map_or("", |(label, _)| label), area);
}

/// A section titled "Options" with the check boxes in two columns.
pub fn options(ui: &mut Ui, id: &str, items: &mut [(&str, &mut bool)]) {
    section::section(ui, id, "Options", true, |ui| checkbox_grid(ui, items, 2));
}

/// A whole row that switches something, with its box at the right. The caller owns the value.
pub fn checkbox_row(ui: &mut Ui, key: &str, label: &str, on: bool) -> bool {
    let shown = torno_ui_text::tr_label(label);
    if widget::left_out(ui, &[label, shown]) {
        return false;
    }
    let t = Tokens::get();
    let width = widget::available(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.control_height), Sense::click());
    let response = hand(response);
    if ui.is_rect_visible(rect) {
        if response.enabled() && (response.hovered() || response.has_focus()) {
            ui.painter().rect_filled(rect, style::control_radius(&t), t.hover);
        }
        focus_ring(ui.painter(), rect, style::control_radius(&t), &response, &t);
        let side = t.space_14;
        let square = Rect::from_min_size(pos2(rect.right() - t.space_8 - side, (rect.center().y - side / 2.0).round()), vec2(side, side));
        checks::paint_box(ui, square, &response, on, false);
        let words = Rect::from_min_max(pos2(rect.left() + t.space_8, rect.top()), pos2(square.left() - t.space_8, rect.bottom()));
        let ink = if response.enabled() { t.form_ink } else { t.form_dim };
        let galley = widget::line(ui, shown, FontId::proportional(t.font_label), ink, words.width());
        widget::paint_left(ui.painter(), words, galley, ink);
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, shown));
    if ui.is_visible() {
        publish_target(&format!("sketch_palette:toggle:{key}"), rect);
    }
    widget::remember(ui, label, rect);
    response.clicked()
}

pub struct EmphasisLabels<'a> {
    pub bold: &'a str,
    pub italic: &'a str,
    pub no_bold: &'a str,
}

/// A square toggle with a letter.
fn letter_toggle(ui: &mut Ui, letter: &str, strong: bool, on: bool, enabled: bool, name: &str, key: &str, tip: &str) -> bool {
    let t = Tokens::get();
    let side = t.control_height;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let enabled = enabled && ui.is_enabled();
    let response = ui.interact(rect, ui.scope_id().with(("emphasis", key)), if enabled { Sense::click() } else { Sense::hover() });
    let mut response = if enabled { hand(response) } else { response };
    response.flags.set(egui::response::Flags::ENABLED, enabled);
    if ui.is_rect_visible(rect) {
        let fill = if on {
            t.selected_bg
        } else if response.hovered() && enabled {
            t.hover
        } else {
            style::surface(&t)
        };
        ui.painter().rect_filled(rect, style::control_radius(&t), fill);
        t.button_bevel(ui, &response, on);
        focus_ring(ui.painter(), rect, style::control_radius(&t), &response, &t);
        let ink = if !enabled { t.form_dim } else { widget::readable(&t, fill, if on { t.selected_ink } else { t.form_ink }) };
        let font = if strong { type_face::bold(t.font_button) } else { type_face::medium(t.font_button) };
        let mut job = egui::text::LayoutJob::default();
        job.append(letter, 0.0, egui::text::TextFormat { font_id: font, color: ink, italics: !strong, ..Default::default() });
        let galley = ui.painter().layout_job(job);
        widget::paint_centred(ui.painter(), rect, galley, ink);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, name));
    if ui.is_visible() {
        publish_target_as(&format!("dialog:{key}"), &format!("dialog:emphasis:{key}"), rect);
    }
    let clicked = response.clicked();
    response.on_backed_text(tip.to_owned());
    clicked
}

/// Bold and italic. Without a bold face, bold is off and cannot be switched on.
pub fn text_emphasis(ui: &mut Ui, bold: &mut bool, italic: &mut bool, bold_enabled: bool, labels: &EmphasisLabels<'_>) {
    if !bold_enabled {
        *bold = false;
    }
    if widget::left_out(ui, &[labels.bold, labels.italic]) {
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = Tokens::get().space_4;
        let tip = if bold_enabled { labels.bold } else { labels.no_bold };
        if letter_toggle(ui, "B", true, *bold, bold_enabled, labels.bold, "Bold", tip) {
            *bold = !*bold;
        }
        if letter_toggle(ui, "I", false, *italic, true, labels.italic, "Italic", labels.italic) {
            *italic = !*italic;
        }
    });
}

pub struct ToolChoice<'a> {
    pub key: &'a str,
    pub icon: &'a str,
    pub label: &'a str,
    pub enabled: bool,
}

/// A heading and a row of icon toggles of which one is down. Returns the key clicked.
pub fn tool_choices<'a>(ui: &mut Ui, label: &str, current: &str, choices: &[ToolChoice<'a>]) -> Option<&'a str> {
    let mut texts: Vec<&str> = vec![label];
    texts.extend(choices.iter().map(|c| c.label));
    if widget::left_out(ui, &texts) {
        return None;
    }
    let t = Tokens::get();
    let mut picked = None;
    let base = Id::unique(("torno-kit/tool-choices", ui.scope_id(), label));
    ui.label(egui::RichText::new(torno_ui_text::tr_label(label)).font(type_face::semibold(t.font_small)).color(t.form_dim));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(t.space_4, t.space_4);
        for (i, choice) in choices.iter().enumerate() {
            let side = t.sketch_mode_size;
            let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
            let enabled = choice.enabled && ui.is_enabled();
            let response = ui.interact(rect, base.with(i), if enabled { Sense::click() } else { Sense::hover() });
            let mut response = if enabled { hand(response) } else { response };
            response.flags.set(egui::response::Flags::ENABLED, enabled);
            let down = choice.key == current;
            let name = torno_ui_text::tr_label(choice.label);
            if ui.is_rect_visible(rect) {
                let radius = egui::CornerRadius::same(t.sketch_mode_radius);
                let fill = if down { Some(t.selected_bg) } else { (enabled && response.hovered()).then_some(t.hover) };
                if let Some(fill) = fill {
                    ui.painter().rect_filled(rect, radius, fill);
                }
                t.button_bevel(ui, &response, down);
                focus_ring(ui.painter(), rect, radius, &response, &t);
                let ink = if !enabled {
                    t.form_dim.gamma_multiply(0.6)
                } else if down {
                    t.selected_ink
                } else {
                    t.form_ink
                };
                icons::paint_ink(ui.painter(), rect.shrink(t.space_6), choice.icon, ink);
            }
            response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, down, name));
            if ui.is_visible() {
                publish_target(&format!("sketch_palette:feature:{}", choice.key), rect);
            }
            if response.clicked() {
                picked = Some(choice.key);
            }
            response.on_backed_text(name.to_owned());
        }
    });
    picked
}

/// A small icon toggle beside a value field; the keyboard passes it by.
pub fn toggle_icon(ui: &mut Ui, row: &str, label: &str, selected: &mut bool, icon: &str) -> Response {
    let shown = torno_ui_text::tr_label(label);
    if widget::left_out(ui, &[label, shown]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let side = t.control_height;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let id = ui.scope_id().with(("toggle-icon", row, label));
    let mut response = hand(ui.interact(rect, id, Sense::CLICK));
    if response.clicked() {
        *selected = !*selected;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let fill = if *selected { Some(t.selected_bg) } else { (response.enabled() && response.hovered()).then_some(t.hover) };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, style::control_radius(&t), fill);
        }
        t.button_bevel(ui, &response, *selected);
        let ink = if *selected { t.selected_ink } else { t.form_dim };
        icons::paint_ink(ui.painter(), rect.shrink(t.space_4), icon, ink);
    }
    let (enabled, on) = (response.enabled(), *selected);
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, shown));
    if ui.is_visible() {
        publish_target(&format!("dialog:{row}:{label}"), rect);
    }
    response.on_backed_text(shown.to_owned())
}

/// A selectable row over the whole width.
pub fn list_picker(ui: &mut Ui, key: &str, text: &str, selected: bool) -> Response {
    if widget::left_out(ui, &[text]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    // A popup measures itself first: ask for the words' room then, so the list is as wide as its
    // entries and not as wide as a popup may be.
    let width = if ui.is_sizing_pass() {
        let words = widget::unwrapped(ui, text, FontId::proportional(t.font_label), t.form_ink).size().x.ceil();
        (words + 2.0 * t.space_8).min(widget::available(ui))
    } else {
        widget::available(ui)
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.control_height), Sense::click());
    let response = hand(response);
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        let fill = if selected { Some(t.selected_bg) } else { (response.enabled() && response.hovered()).then_some(t.hover) };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, radius, fill);
        }
        focus_ring(ui.painter(), rect, radius, &response, &t);
        let ink = if selected { t.selected_ink } else { t.form_ink };
        let words = rect.shrink2(vec2(t.space_8, 0.0));
        let galley = widget::line(ui, text, FontId::proportional(t.font_label), ink, words.width());
        widget::paint_left(ui.painter(), words, galley, ink);
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, text));
    if ui.is_visible() {
        publish_target(&format!("dialog:list:{key}"), rect);
    }
    widget::remember(ui, text, rect);
    response
}

/// A pill to pick by; as wide selected as not.
pub fn choice_chip(ui: &mut Ui, key: &str, text: &str, selected: bool) -> Response {
    if widget::left_out(ui, &[text]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let page = settings_block::settings_page_active(ui);
    let compact = catalog::in_catalog(ui);
    let size = if page || compact { t.font_small } else { t.font_label };
    let strong = widget::unwrapped(ui, text, type_face::semibold(size), t.form_ink).size();
    let height = if page {
        strong.y + 2.0 * t.space_4
    } else if compact {
        strong.y + 2.0 * t.space_3
    } else {
        t.control_height
    };
    let mut width = strong.x + 2.0 * t.space_10;
    if !page && !compact {
        width = width.max(2.0 * t.control_height).min(t.form_card_width);
    }
    let width = width.min(widget::available(ui).max(2.0 * t.control_height));
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let response = hand(response);
    if ui.is_rect_visible(rect) {
        let radius = if page { style::pill(height) } else { style::control_radius(&t) };
        let (fill, ink) = match (selected, compact) {
            (true, true) => (t.accent_soft, t.accent),
            (true, false) => (t.selected_bg, t.selected_ink),
            (false, _) if response.enabled() && response.hovered() => (t.hover, t.form_ink),
            (false, _) => (style::surface(&t), t.form_ink),
        };
        ui.painter().rect_filled(rect, radius, fill);
        t.button_bevel(ui, &response, selected);
        focus_ring(ui.painter(), rect, radius, &response, &t);
        let ink = widget::readable(&t, fill, ink);
        let font = if selected { type_face::semibold(size) } else { FontId::proportional(size) };
        let galley = widget::line(ui, text, font, ink, width - t.space_8);
        widget::paint_centred(ui.painter(), rect, galley, ink);
    }
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, text));
    if ui.is_visible() {
        publish_target(&format!("dialog:list:{key}"), rect);
    }
    widget::remember(ui, text, rect);
    response
}

/// The switch of one toolbar tab in the preferences: a row holding a one-part segmented value.
/// A toggleable toolbar tab chip inside preferences.
pub fn settings_tab_chip(ui: &mut Ui, key: &str, text: &str, icon: &str, on: bool) -> bool {
    let t = Tokens::get();
    let own = crate::ContentWidth::name(ui, text) + t.space_16 + t.space_14 + t.space_6 + t.space_4;
    let width = own.min(crate::dimension(ui.available_width()));
    let target = format!("prefs:toolbar_tab:{key}");
    ui.allocate_ui_with_layout(vec2(width, t.control_height), egui::Layout::top_down(egui::Align::Min), |ui| {
        form::settings_form(ui, 0.0, |ui| {
            form::row(ui, text, |ui| {
                let mut picked = 0;
                let targets = [target.as_str()];
                let icons = [icon];
                let states = [on];
                let config = Segments { targets: &targets, icons: &icons, states: &states, intrinsic: true, compact: true, ..Default::default() };
                segments::segmented(ui, &mut picked, &[text], config)
            })
        })
    })
    .inner
}
