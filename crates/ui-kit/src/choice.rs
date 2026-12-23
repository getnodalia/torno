//! Things to switch on or pick: boxes in columns, chips, rows of a list and icons.
use crate::checks::{box_at, paint_box};
use crate::metrics::{dimension, row_height};
use crate::settings_search as search;
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, ContentWidth, Segments};
use egui::{Align, Button, Color32, FontId, Layout, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_handle, publish_rect, publish_target, publish_target_as};
use torno_ui_text::tr_label;

/// How many of the columns `wanted` leave room for the widest label, which has `lead` before it.
/// One, at least.
fn fitting_columns(label_widths: &[f32], lead: f32, available: f32, gap: f32, wanted: usize) -> usize {
    /// What rounding may take from a label that just fits.
    const SLACK: f32 = 1e-3;
    let need = lead + label_widths.iter().copied().fold(0.0, f32::max);
    let fits = |columns: &usize| crate::card_width(available, *columns, gap) + SLACK >= need;
    (2..=wanted).rev().find(fits).unwrap_or(1)
}

/// Boxes to tick, in `columns` or in fewer if a label would be cut.
pub fn checkbox_grid(ui: &mut Ui, items: &mut [(&str, &mut bool)], columns: usize) {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_body);
    let widths: Vec<f32> =
        items.iter().map(|(label, _)| ui.painter().layout_no_wrap(tr_label(label).to_owned(), font.clone(), t.form_ink).size().x).collect();
    let room = dimension(ui.available_width());
    let columns = fitting_columns(&widths, t.space_14 + t.space_6, room, t.space_8, columns.min(items.len()));
    let size = vec2(crate::card_width(room, columns, t.space_8), t.form_checkbox_height);
    for line in items.chunks_mut(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(t.space_8, 0.0);
            for (label, on) in line {
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                if response.clicked() {
                    **on = !**on;
                }
                let square = box_at(ui, pos2(rect.left() + t.space_14 / 2.0, rect.center().y));
                paint_box(ui, square, &response, **on, false);
                let words = rect.with_min_x((square.right() + t.space_6).min(rect.right()));
                paint_text(ui, words, tr_label(label), font.clone(), t.form_ink, false);
                response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), **on, tr_label(label)));
                publish_target_as(&format!("dialog:{label}"), &format!("dialog:checkbox:{label}"), rect);
            }
        });
    }
}

/// The options of a command, in a section of their own.
pub fn options(ui: &mut Ui, id: &str, items: &mut [(&str, &mut bool)]) {
    crate::section(ui, id, "Options", true, |ui| checkbox_grid(ui, items, 2));
}

/// A row to switch on and off, its box at the end. Returns whether it was clicked.
pub fn checkbox_row(ui: &mut Ui, key: &str, label: &str, on: bool) -> bool {
    let t = Tokens::get();
    let label = tr_label(label);
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.control_height), Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, t.control_radius, t.hover);
    }
    let square = box_at(ui, pos2(rect.right() - t.space_14 / 2.0, rect.center().y));
    paint_box(ui, square, &response, on, false);
    let words = rect.with_max_x((square.left() - t.space_6).max(rect.left()));
    paint_text(ui, words, label, FontId::proportional(t.font_label), t.form_ink, false);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), on, label));
    publish_target(&format!("sketch_palette:toggle:{key}"), rect);
    response.backing_on_hover_text(label).clicked()
}

/// A small button that stays down, as wide as `size`. Returns it with the ink for its mark.
fn toggle(ui: &mut Ui, size: Vec2, on: bool) -> (Response, Color32) {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (fill, ink) = match (on, response.hovered()) {
        (true, _) => (t.selected_bg, t.selected_ink),
        (false, true) => (t.hover, t.form_ink),
        (false, false) => (t.control_fill, t.form_ink),
    };
    let ring = if response.has_focus() { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
    ui.painter().rect(rect, t.control_radius, fill, ring, StrokeKind::Inside);
    t.button_bevel(ui, &response, on);
    (response, if ui.is_enabled() { ink } else { t.form_dim })
}

fn paint_toggle_icon(ui: &Ui, rect: Rect, icon: &str) {
    crate::icons::paint_icon(ui.painter(), rect, icon, f32::from(Tokens::get().icon.a()) / 255.0);
}

/// The names of the two styles, and why there is no bold.
pub struct EmphasisLabels<'a> {
    pub bold: &'a str,
    pub italic: &'a str,
    pub no_bold: &'a str,
}

/// The bold and the italic of a text. A font without bold cannot have it on.
pub fn text_emphasis(ui: &mut Ui, bold: &mut bool, italic: &mut bool, bold_enabled: bool, labels: &EmphasisLabels<'_>) {
    let t = Tokens::get();
    *bold &= bold_enabled;
    let letters = [
        ("Bold", egui::RichText::new("B").font(semibold(t.font_body)), bold, labels.bold, bold_enabled),
        ("Italic", egui::RichText::new("I").size(t.font_body).italics(), italic, labels.italic, true),
    ];
    for (key, letter, on, name, usable) in letters {
        let response = ui
            .add_enabled_ui(usable, |ui| {
                let (mut response, ink) = toggle(ui, Vec2::splat(t.control_height), *on);
                if response.clicked() {
                    *on = !*on;
                    response.mark_changed();
                }
                let galley = egui::WidgetText::from(letter).into_galley(ui, None, f32::INFINITY, egui::TextStyle::Body);
                ui.painter().galley(response.rect.center() - galley.size() / 2.0, galley, ink);
                response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), *on, name));
                response
            })
            .inner;
        publish_target_as(&format!("dialog:{key}"), &format!("dialog:emphasis:{key}"), response.rect);
        response.backing_on_hover_text(name).backing_on_disabled_hover_text(labels.no_bold);
    }
}

/// A way to draw with a tool.
pub struct ToolChoice<'a> {
    pub key: &'a str,
    pub icon: &'a str,
    pub label: &'a str,
    pub enabled: bool,
}

/// The ways to draw with a tool, as icons that wrap. Returns the one clicked.
pub fn tool_choices<'a>(ui: &mut Ui, label: &str, current: &str, choices: &[ToolChoice<'a>]) -> Option<&'a str> {
    let t = Tokens::get();
    let mut clicked = None;
    ui.label(label);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(t.space_4);
        for choice in choices {
            let on = choice.key == current;
            let size = Vec2::splat(t.sketch_mode_size);
            let response = ui
                .add_enabled_ui(choice.enabled, |ui| {
                    let (response, _) = toggle(ui, size, on);
                    paint_toggle_icon(ui, response.rect.shrink(t.space_6), choice.icon);
                    response
                })
                .inner;
            publish_target(&format!("sketch_palette:feature:{}", choice.key), response.rect);
            response.widget_info(|| WidgetInfo::selected(Role::Button, choice.enabled, on, choice.label));
            if response.backing_on_hover_text(choice.label).clicked() {
                clicked = Some(choice.key);
            }
        }
    });
    clicked
}

/// An icon to switch on and off beside a value. It is not in the way of Tab, which goes from
/// value to value.
pub fn toggle_icon(ui: &mut Ui, row: &str, label: &str, selected: &mut bool, icon: &str) -> Response {
    let t = Tokens::get();
    let name = tr_label(label);
    let (rect, _) = ui.allocate_exact_size(vec2(t.space_24 + t.space_4, t.control_height), Sense::hover());
    let response = ui.interact(rect, ui.make_persistent_id(("toggle_icon", row, label)), Sense::CLICK);
    let fill = match (*selected, response.hovered()) {
        (true, _) => t.selected_bg,
        (false, true) => t.hover,
        (false, false) => t.control_fill,
    };
    ui.painter().rect_filled(rect, t.control_radius, fill);
    t.button_bevel(ui, &response, *selected);
    paint_toggle_icon(ui, rect.shrink(t.space_4), icon);
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), *selected, name));
    let target = format!("dialog:{row}:{label}");
    publish_handle(&target, rect.center());
    publish_rect(&target, rect);
    let response = response.backing_on_hover_text(name);
    if response.clicked() {
        *selected = !*selected;
    }
    response
}

/// A row of a list to choose from, as wide as the room.
pub fn list_picker(ui: &mut Ui, key: &str, text: &str, selected: bool) -> Response {
    let size = vec2(dimension(ui.available_width()), row_height());
    let response = ui.add_sized(size, Button::selectable(selected, text));
    publish_target(&format!("dialog:list:{key}"), response.rect);
    response
}

/// A word to choose, as wide as itself.
pub fn choice_chip(ui: &mut Ui, key: &str, text: &str, selected: bool) -> Response {
    search::note_unlabelled(ui, &[text]);
    if search::querying(ui) && !search::visible(ui, &[text]) {
        return search::hidden_response(ui);
    }
    let t = Tokens::get();
    let page = crate::settings_page_active(ui);
    let catalog = crate::catalog::in_catalog(ui);
    let (size, height, radius) = match (page, catalog) {
        (true, _) => (t.font_small, t.space_24 - t.space_2, t.radius_xl),
        (_, true) => (t.font_small, t.space_16 + t.space_4, t.radius_xl),
        _ => (t.font_label, row_height(), t.control_radius),
    };
    // Measured in the weight it has when chosen, so that choosing moves nothing.
    let words = ui.painter().layout_no_wrap(text.to_owned(), semibold(size), t.form_ink).size().x;
    let width = match (page, catalog) {
        (true, _) => (words + t.space_16).min(dimension(ui.max_rect().width())),
        (_, true) => words + t.space_16,
        _ => (words + t.space_24).clamp(2.0 * t.control_height, t.form_card_width),
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let chosen = if catalog && !page {
        let accent = TabAccent::current(ui.ctx());
        (accent.soft, accent.ink)
    } else {
        (t.selected_bg, t.selected_ink)
    };
    let (fill, ink) = match (selected, response.hovered()) {
        (true, _) => chosen,
        (false, true) => (t.hover, t.form_ink),
        (false, false) => (t.control_fill, t.form_ink),
    };
    let ring = if response.has_focus() { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
    ui.painter().rect(rect, radius, fill, ring, StrokeKind::Inside);
    let font = if selected { semibold(size) } else { FontId::proportional(size) };
    let ink = if ui.is_enabled() { ink } else { t.form_dim };
    crate::preferences::centred_text(ui.painter(), rect.shrink2(vec2(t.space_4, 0.0)), text, font, ink);
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), selected, text));
    if page {
        search::remember(ui, text, rect);
        search::follow(ui, text, rect);
    }
    publish_target(&format!("dialog:list:{key}"), rect);
    response
}

/// Whether a tab of the bar shows, as a chip the search finds by itself. Returns whether it was
/// clicked.
pub fn settings_tab_chip(ui: &mut Ui, key: &str, text: &str, icon: &str, on: bool) -> bool {
    let t = Tokens::get();
    let own = ContentWidth::name(ui, text) + t.space_16 + t.space_14 + t.space_6 + t.space_4;
    let size = vec2(own.min(dimension(ui.available_width())), t.control_height);
    let target = format!("prefs:toolbar_tab:{key}");
    let chip = |ui: &mut Ui| {
        let config = Segments { states: &[on], icons: &[icon], targets: &[&target], compact: true, intrinsic: true, ..Default::default() };
        crate::segmented(ui, &mut 0, &[text], config)
    };
    let form = |ui: &mut Ui| crate::settings_form(ui, 0.0, |ui| crate::row(ui, text, chip));
    ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), form).inner
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
