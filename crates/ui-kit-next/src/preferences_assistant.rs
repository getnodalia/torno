// SPDX-License-Identifier: MIT OR Apache-2.0
//! Radio-style preference choice cards, workspace-accented choice rows, and ellipsized short notes.

use egui::{Color32, CursorIcon, FontId, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_rect, publish_target};

use crate::{BackingTooltipExt as _, ContentWidth, dimension, icons, paint_text, settings_search as search, type_face};

/// Descriptor for one radio-style preference choice card or row.
pub struct SettingsChoice<'a> {
    pub key: &'a str,
    pub icon: Option<&'a str>,
    pub title: &'a str,
    pub summary: &'a str,
    pub detail: &'a str,
}

fn paint_ground(ui: &Ui, rect: Rect, response: &Response, selected_fill: Color32, selected: bool) {
    let t = Tokens::get();
    let fill = if selected {
        selected_fill
    } else if response.hovered() {
        t.hover
    } else {
        t.control_fill
    };
    let stroke = if response.has_focus() { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
    ui.painter().rect(rect, t.radius_lg, fill, stroke, StrokeKind::Inside);
}

fn paint_radio(ui: &Ui, center: Pos2, selected_color: Option<Color32>) {
    let t = Tokens::get();
    if let Some(color) = selected_color {
        ui.painter().circle_filled(center, t.space_6, color);
        ui.painter().circle_filled(center, t.space_2, t.on_accent);
    } else {
        ui.painter().circle(center, t.space_6 - 0.5, t.input_fill(), Stroke::new(1.0, t.control_border));
    }
}

fn finish_choice(ui: &mut Ui, response: Response, choice: &SettingsChoice<'_>, selected: bool) -> Response {
    let rect = response.rect;
    for word in [choice.title, choice.summary] {
        if search::texts_hit(ui, &[word]) {
            search::remember(ui, word, rect);
            break;
        }
    }
    search::follow(ui, choice.title, rect);
    search::follow(ui, choice.summary, rect);
    publish_target(choice.key, rect);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, format!("{}: {}", choice.title, choice.detail)));
    response.backing_on_hover_text(choice.detail).on_hover_cursor(CursorIcon::PointingHand)
}

fn choice_card(ui: &mut Ui, width: f32, choice: &SettingsChoice<'_>, selected: bool) -> Response {
    let t = Tokens::get();
    let ink = if selected { t.selected_ink } else { t.form_ink };
    let lead = t.space_16 + t.space_12;
    let icon_w = if choice.icon.is_some() { t.space_14 + t.space_6 } else { 0.0 };
    let title = ui.painter().layout(choice.title.to_owned(), type_face::semibold(t.font_label), ink, (width - lead - icon_w - t.space_12).max(1.0));
    let summary = ui.painter().layout(choice.summary.to_owned(), FontId::proportional(t.font_small), t.form_dim, (width - 2.0 * t.space_12).max(1.0));
    let height = (2.0 * t.space_12 + title.size().y + t.space_6 + summary.size().y).max(3.0 * t.space_24);

    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    paint_ground(ui, rect, &response, t.selected_bg, selected);

    let mut at = rect.min + vec2(lead, t.space_12);
    let first_line_h = title.rows.first().map_or(title.size().y, |row| row.size.y);
    let first_line = at.y + first_line_h / 2.0;
    paint_radio(ui, pos2(rect.left() + t.space_16, first_line), selected.then_some(t.form_primary));

    if let Some(icon_name) = choice.icon {
        let place = Rect::from_center_size(pos2(at.x + t.space_14 / 2.0, first_line), Vec2::splat(t.space_14));
        icons::paint_icon(ui.painter(), place, icon_name, 1.0);
        publish_rect(&format!("{}:icon", choice.key), place);
        at.x += icon_w;
    }

    let title_height = title.size().y;
    ui.painter().galley(at, title, ink);
    ui.painter().galley(pos2(rect.left() + t.space_12, at.y + title_height + t.space_6), summary, t.form_dim);
    finish_choice(ui, response, choice, selected)
}

/// Renders a responsive multi-column radio grid of preference choice cards.
pub fn settings_choices(ui: &mut Ui, choices: &[SettingsChoice<'_>], selected: &mut usize) -> bool {
    let searching = search::querying(ui) && !search::shows_all(ui);
    let shown: Vec<(usize, &SettingsChoice<'_>)> =
        choices.iter().enumerate().filter(|(_, choice)| !searching || search::texts_hit(ui, &[choice.title, choice.summary])).collect();
    if shown.is_empty() {
        return false;
    }
    if searching {
        search::reveal(ui);
    }

    let t = Tokens::get();
    let gap = t.space_8;
    let room = dimension(ui.available_width());
    let least = shown.iter().map(|(_, choice)| ContentWidth::name(ui, choice.title) + 2.0 * t.space_24).fold(2.0 * t.form_label_width, f32::max);
    let columns = (((room + gap) / (least + gap)) as usize).clamp(1, shown.len());
    let width = ((room + gap) / columns as f32 - gap).floor().max(0.0);

    let mut picked = None;
    for chunk in shown.chunks(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &(index, choice) in chunk {
                if choice_card(ui, width, choice, index == *selected).clicked() {
                    picked = Some(index);
                }
            }
        });
    }

    if let Some(index) = picked {
        *selected = index;
        true
    } else {
        false
    }
}

/// Renders a single full-width workspace-accented radio choice row.
pub fn settings_choice_row(ui: &mut Ui, choice: &SettingsChoice<'_>, selected: bool) -> Response {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.space_24 + t.space_16), Sense::click());
    let ink = if selected { accent.ink } else { t.form_ink };
    paint_ground(ui, rect, &response, accent.soft, selected);

    let dot = pos2(rect.left() + t.space_16, rect.center().y);
    paint_radio(ui, dot, selected.then_some(accent.color));

    let inner = rect.with_min_x(dot.x + t.space_12).with_max_x(rect.right() - t.space_8);
    let summary_width = ui.painter().layout_no_wrap(choice.summary.to_owned(), FontId::proportional(t.font_small), t.form_dim).size().x;
    let split = (inner.right() - summary_width).max(inner.left());
    paint_text(ui, inner.with_max_x((split - t.space_8).max(inner.left())), choice.title, type_face::semibold(t.font_label), ink, false);
    paint_text(ui, inner.with_min_x(split), choice.summary, FontId::proportional(t.font_small), t.form_dim, false);
    finish_choice(ui, response, choice, selected)
}

/// Renders a single-line ellipsized muted note with the full text on hover.
pub fn settings_short_note(ui: &mut Ui, text: &str) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(dimension(ui.available_width()), t.space_16), Sense::hover());
    paint_text(ui, rect, text, FontId::proportional(t.font_small), t.form_dim, false);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, text));
    response.backing_on_hover_text(text)
}
