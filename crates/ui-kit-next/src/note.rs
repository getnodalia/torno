// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every kind of text of a dialog. Nothing here is translated: callers pass what is read.

use std::ops::Range;
use std::sync::Arc;

use egui::{FontId, Id, Label, Rect, Response, RichText, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect, publish_target};

use crate::widget::{self, held};
use crate::{BackingTooltipExt as _, catalog, checks, row_height, settings_search, style, type_face};

#[derive(Clone, Copy)]
pub enum Text<'a> {
    Hint(&'a str),
    Note(&'a str),
    MonoNote(&'a str),
    Report(&'a str, bool),
    Error(&'a str),
    Heading(&'a str),
    Inline,
    Cell,
    NameCell(bool),
    SelectedNameCell,
    MonoCell,
    Value(&'a str, bool),
}

fn publish(ui: &Ui, name: &str, rect: Rect) {
    if ui.is_visible() {
        publish_target(name, rect);
    }
}

fn paragraph(ui: &mut Ui, words: RichText) -> Response {
    ui.add(Label::new(words).wrap())
}

/// What a single row of text is like.
struct Line {
    font: FontId,
    ink: egui::Color32,
    /// The width of the whole cell, not only of the words.
    fill: bool,
    clickable: bool,
}

/// One row, cut with `tip` (or the whole text) in a tooltip.
fn line_of(ui: &mut Ui, text: &str, style: Line, tip: Option<&str>) -> Response {
    let room = widget::available(ui);
    let galley = widget::line(ui, text, style.font, style.ink, room);
    let cut = galley.elided;
    let height = if style.fill { row_height() } else { galley.size().y };
    let width = if style.fill { room } else { galley.size().x.min(room) };
    let sense = if style.clickable { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, text));
    if ui.is_rect_visible(rect) {
        widget::paint_left(ui.painter(), rect, galley, style.ink);
        if style.clickable {
            widget::focus_ring(ui.painter(), rect, style::control_radius(&Tokens::get()), &response, &Tokens::get());
        }
    }
    let tip = match tip {
        Some(tip) if cut => Some(format!("{text}\n{tip}")),
        Some(tip) => Some(tip.to_owned()),
        None => cut.then(|| text.to_owned()),
    };
    match tip {
        Some(tip) if !tip.is_empty() => response.on_backed_text(tip),
        _ => response,
    }
}

/// `text` in the given style.
pub fn text(ui: &mut Ui, text: &str, style: Text<'_>) -> Response {
    let t = Tokens::get();
    match style {
        Text::Hint(key) => {
            if settings_search::suppress_chrome(ui) {
                return settings_search::hidden_response(ui);
            }
            let response = paragraph(ui, RichText::new(text).size(t.font_body).color(t.form_dim));
            publish(ui, &format!("dialog:hint:{key}"), response.rect);
            response.on_backed_text(text.to_owned())
        }
        Text::Note(key) | Text::MonoNote(key) => {
            if settings_search::suppress_chrome(ui) {
                return settings_search::hidden_response(ui);
            }
            let words = RichText::new(text).size(t.font_small).color(t.form_dim);
            let words = if matches!(style, Text::MonoNote(_)) { words.monospace() } else { words };
            // In a card a note is right under the row it explains.
            let in_card = crate::preferences::page_card::across(ui).is_some();
            if in_card {
                crate::preferences::page_card::follow_row(ui);
            } else {
                ui.add_space(t.space_4);
            }
            let response = paragraph(ui, words);
            if !in_card {
                ui.add_space(t.space_4);
            }
            if ui.is_visible() {
                publish_rect(&format!("dialog:note:{key}"), response.rect);
            }
            response
        }
        Text::Report(key, is_error) => {
            let ink = if is_error { t.form_error } else { t.form_ink };
            let response = paragraph(ui, RichText::new(text).size(t.font_body).color(ink));
            publish(ui, &format!("dialog:report:{key}"), response.rect);
            response
        }
        Text::Error(key) => {
            let fill = widget::mix(t.panel, t.form_error, 0.12);
            let ink = widget::readable(&t, fill, t.form_error);
            let response = egui::Frame::new()
                .fill(fill)
                .corner_radius(style::control_radius(&t))
                .inner_margin(t.space_8)
                .show(ui, |ui| {
                    ui.set_width((widget::available(ui)).max(0.0));
                    paragraph(ui, RichText::new(text).size(t.font_body).color(ink));
                })
                .response;
            publish(ui, &format!("dialog:report:{key}"), response.rect);
            response
        }
        Text::Heading(key) => {
            if settings_search::querying(ui) {
                settings_search::set_heading_open(ui, false);
                let matched = settings_search::texts_hit(ui, &[text]);
                if !matched && !settings_search::shows_all(ui) {
                    return settings_search::hidden_response(ui);
                }
                settings_search::set_heading_open(ui, matched);
            }
            let words = RichText::new(text).font(type_face::semibold(t.font_button)).color(t.form_ink);
            let response = paragraph(ui, words);
            publish(ui, &format!("dialog:report:{key}"), response.rect);
            response
        }
        Text::Inline => {
            let line = if catalog::in_catalog(ui) {
                Line { font: type_face::semibold(t.font_small), ink: t.form_dim, fill: false, clickable: true }
            } else {
                Line { font: FontId::proportional(t.font_label), ink: t.form_ink, fill: false, clickable: true }
            };
            let response = line_of(ui, text, line, None);
            publish(ui, &format!("dialog:inline:{text}"), response.rect);
            response
        }
        Text::Cell | Text::NameCell(_) | Text::SelectedNameCell | Text::MonoCell => {
            let font = match style {
                Text::NameCell(true) => type_face::semibold(t.font_body),
                // The name on a selected card is a title of that card.
                Text::SelectedNameCell => type_face::semibold(t.font_label),
                Text::MonoCell => FontId::monospace(t.font_body),
                _ => FontId::proportional(t.font_body),
            };
            let ink = if matches!(style, Text::SelectedNameCell) { t.selected_ink } else { t.form_ink };
            let response = line_of(ui, text, Line { font, ink, fill: true, clickable: true }, None);
            publish(ui, &format!("dialog:cell:{text}"), response.rect);
            response
        }
        Text::Value(key, is_error) => {
            let ink = if is_error { t.form_error } else { t.form_ink };
            let line = Line { font: FontId::proportional(t.font_body), ink, fill: true, clickable: false };
            let response = line_of(ui, text, line, None);
            publish(ui, &format!("dialog:report:{key}"), response.rect);
            response
        }
    }
}

/// A name cell whose tooltip explains it.
pub fn name_cell_with_hint(ui: &mut Ui, name: &str, strong: bool, hint: &str) -> Response {
    let t = Tokens::get();
    let font = if strong { type_face::semibold(t.font_body) } else { FontId::proportional(t.font_body) };
    let response = line_of(ui, name, Line { font, ink: t.form_ink, fill: true, clickable: true }, Some(hint));
    publish(ui, &format!("dialog:cell:{name}"), response.rect);
    response
}

/// A value that is copied to the clipboard when clicked. Returns whether it was.
pub fn copy_cell(ui: &mut Ui, value: &str, name: &str, mono: bool, hint: &str) -> bool {
    let t = Tokens::get();
    let font = if mono { FontId::monospace(t.font_body) } else { FontId::proportional(t.font_body) };
    let room = widget::available(ui);
    let galley = widget::line(ui, value, font, t.form_ink, room);
    let cut = galley.elided;
    let (rect, _) = ui.allocate_exact_size(vec2(room, row_height()), Sense::hover());
    let id = ui.make_persistent_id(("copy", name, value));
    let response = widget::hand(ui.interact(rect, id, Sense::click()));
    let enabled = response.enabled();
    // The name says what the value is; the value alone is read back as shown.
    response.widget_info(|| WidgetInfo { current_text_value: Some(value.to_owned()), ..WidgetInfo::labeled(Role::Button, enabled, name) });
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        if response.hovered() || held(ui, &response) {
            ui.painter().rect_filled(rect, radius, style::surface(&t));
        }
        widget::paint_left(ui.painter(), rect, galley, t.form_ink);
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
    }
    publish(ui, &format!("dialog:cell:{value}"), rect);
    let copied = response.clicked();
    if copied {
        ui.ctx().copy_text(value.to_owned());
    }
    let tip = if cut { format!("{value}\n{hint}") } else { hint.to_owned() };
    if !tip.is_empty() {
        response.on_backed_text(tip);
    }
    copied
}

/// The height a note of `text` takes in `ui`.
pub fn note_height(ui: &Ui, text: &str) -> f32 {
    let t = Tokens::get();
    let width = widget::available(ui);
    widget::wrapped(ui, text, FontId::proportional(t.font_small), t.form_dim, width).size().y + 2.0 * t.space_4
}

/// Where each line of a long text is, kept while the text stays the same.
struct Lines {
    text: String,
    at: Vec<Range<usize>>,
}

fn lines_of(ui: &Ui, key: Id, text: &str) -> Arc<Lines> {
    if let Some(lines) = ui.data(|d| d.get_temp::<Arc<Lines>>(key))
        && lines.text == text
    {
        return lines;
    }
    let mut at = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let kept = line.trim_end_matches(['\n', '\r']).len();
        at.push(start..start + kept);
        start += line.len();
    }
    let lines = Arc::new(Lines { text: text.to_owned(), at });
    ui.data_mut(|d| d.insert_temp(key, Arc::clone(&lines)));
    lines
}

/// A long text to read, such as a licence: only the lines in view are laid out.
pub fn text_lines(ui: &mut Ui, id: &str, text: &str) {
    let t = Tokens::get();
    let key = ui.make_persistent_id(("lines", id));
    let lines = lines_of(ui, key, text);
    let font = FontId::monospace(t.font_small);
    let height = ui.ctx().fonts_mut(|fonts| fonts.row_height(&font)).max(1.0);
    let output = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().id_salt(key).max_height(15.0 * t.control_height).auto_shrink([false, true]).show_rows(
                ui,
                height,
                lines.at.len(),
                |ui, range| {
                    for row in range {
                        let Some(line) = lines.at.get(row).and_then(|at| lines.text.get(at.clone())) else { continue };
                        let width = widget::available(ui);
                        let galley = widget::line(ui, line, font.clone(), t.form_ink, width);
                        let cut = galley.elided;
                        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                        ui.painter().galley(rect.min, galley, t.form_ink);
                        // The line is only painted, so say what it reads.
                        if !line.is_empty() {
                            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, line));
                        }
                        if cut {
                            response.on_backed_text(line.to_owned());
                        }
                    }
                },
            )
        })
        .inner;
    if ui.is_visible() {
        publish_rect(&format!("dialog:lines:{id}"), output.inner_rect);
    }
}

/// A line of a list with a button that removes it. The response reads as hovered anywhere on the
/// row, and as clicked when the button is.
pub fn list_row(ui: &mut Ui, key: &str, text: &str) -> Response {
    if widget::left_out(ui, &[text]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let width = widget::available(ui);
    let (rect, row) = ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
    let side = row_height().min(width);
    let button = Rect::from_min_size(pos2(rect.right() - side, rect.top()), vec2(side, rect.height()));
    let id = ui.make_persistent_id(("list-row", key));
    let remove = widget::hand(ui.interact(button, id, Sense::click()));
    let name = torno_ui_text::tr_label("Remove");
    let enabled = remove.enabled();
    remove.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        if row.hovered() || remove.hovered() {
            ui.painter().rect_filled(rect, radius, style::surface(&t));
        }
        let words = Rect::from_min_max(pos2(rect.left() + t.space_6, rect.top()), pos2((button.left() - t.space_4).max(rect.left()), rect.bottom()));
        let galley = widget::line(ui, text, FontId::proportional(t.font_body), t.form_ink, words.width());
        widget::paint_left(ui.painter(), words, galley, t.form_ink);
        let cross = Rect::from_center_size(button.center(), vec2(style::ICON, style::ICON));
        let ink = if remove.hovered() || remove.has_focus() { t.error } else { t.form_dim };
        crate::icons::paint_ink(ui.painter(), cross, "ndl:close", ink);
        widget::focus_ring(ui.painter(), button, radius, &remove, &t);
    }
    if ui.is_visible() {
        publish_rect(&format!("dialog:list:{key}"), rect);
        publish_handle(&format!("dialog:list:{key}:remove"), button.center());
    }
    widget::remember(ui, text, rect);
    row | remove.on_backed_text(name.to_owned())
}

/// A card with a rule: whether it is on, its name and summary, and what can be done with it.
/// Returns whether `enabled` changed.
pub fn summary_row(ui: &mut Ui, name: &str, summary: &str, enabled: &mut bool, actions_width: f32, actions: impl FnOnce(&mut Ui)) -> bool {
    if widget::left_out(ui, &[name, summary]) {
        return false;
    }
    let t = Tokens::get();
    let width = widget::available(ui);
    let height = 2.0 * t.control_height;
    let (card, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect_filled(card, style::control_radius(&t), style::surface(&t));
    let side = row_height();
    let tick = Rect::from_min_size(pos2(card.left() + t.space_4, card.center().y - side / 2.0), vec2(side, side));
    let slot = crate::dimension(actions_width).min(width / 2.0);
    let right = Rect::from_min_max(pos2(card.right() - t.space_8 - slot, card.top()), pos2(card.right() - t.space_8, card.bottom()));
    let start = tick.right() + t.space_6;
    let end = (right.left() - t.space_8).max(start);
    let top = Rect::from_min_max(pos2(start, card.top() + t.space_4), pos2(end, card.center().y));
    let under = Rect::from_min_max(pos2(start, card.center().y), pos2(end, card.bottom() - t.space_4));

    let mut own = ui.new_child(UiBuilder::new().id_salt(("summary", name)).max_rect(card));
    let response = checks::checkbox_at(&mut own, tick, torno_ui_text::tr_label("Enable rule"), enabled);
    let changed = response.changed();
    response.on_backed_text(torno_ui_text::tr_label("Enable rule"));
    if ui.is_rect_visible(card) {
        let title = widget::line(ui, name, type_face::semibold(t.font_label), t.form_ink, top.width());
        let detail = widget::line(ui, summary, FontId::proportional(t.font_small), t.form_dim, under.width());
        widget::paint_left(ui.painter(), top, title, t.form_ink);
        widget::paint_left(ui.painter(), under, detail, t.form_dim);
    }
    let mut side_ui = own.new_child(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)));
    actions(&mut side_ui);
    if ui.is_visible() {
        publish_rect(&format!("dialog:inline:{name}"), top);
        publish_rect("dialog:report:rule_report", under);
    }
    widget::remember(ui, name, card);
    changed
}
