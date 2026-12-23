//! Choices drawn as cards, each with a short text of its own, and one-line notes.
use crate::settings_search as search;
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, ContentWidth, dimension, icons};
use egui::{Color32, CursorIcon, FontId, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_rect, publish_target};

/// A choice: its title, a few words about it and, for the tooltip and screen readers, the rest.
pub struct SettingsChoice<'a> {
    pub key: &'a str,
    pub icon: Option<&'a str>,
    pub title: &'a str,
    pub summary: &'a str,
    pub detail: &'a str,
}

/// Cards of the same width side by side, as many to a row as fit. Returns whether one was picked.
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
    for row in shown.chunks(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (index, choice) in row {
                if card(ui, width, choice, *index == *selected).clicked() {
                    picked = Some(*index);
                }
            }
        });
    }
    if let Some(index) = picked {
        *selected = index;
    }
    picked.is_some()
}

/// A choice in one line, its short text at the right.
pub fn settings_choice_row(ui: &mut Ui, choice: &SettingsChoice<'_>, selected: bool) -> Response {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx());
    let size = vec2(dimension(ui.available_width()), t.space_24 + t.space_16);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let ink = if selected { accent.ink } else { t.form_ink };
    ground(ui, rect, &response, selected.then_some(accent.soft));
    let dot = pos2(rect.left() + t.space_16, rect.center().y);
    radio(ui, dot, selected.then_some(accent.color));

    let font = FontId::proportional(t.font_small);
    let inner = rect.with_min_x(dot.x + t.space_12).with_max_x(rect.right() - t.space_8);
    let words = ui.painter().layout_no_wrap(choice.summary.to_owned(), font.clone(), t.form_dim).size().x;
    let split = inner.right() - words;
    paint_text(ui, inner.with_max_x(split - t.space_8), choice.title, semibold(t.font_label), ink, false);
    paint_text(ui, inner.with_min_x(split), choice.summary, font, t.form_dim, false);
    finish(ui, choice, rect, response, selected)
}

/// A choice as a card: the title beside its radio button and the short text under both.
fn card(ui: &mut Ui, width: f32, choice: &SettingsChoice<'_>, selected: bool) -> Response {
    let t = Tokens::get();
    let ink = if selected { t.selected_ink } else { t.form_ink };
    let lead = t.space_16 + t.space_12;
    let icon = if choice.icon.is_some() { t.space_14 + t.space_6 } else { 0.0 };
    let title_room = (width - lead - icon - t.space_12).max(1.0);
    let title = ui.painter().layout(choice.title.to_owned(), semibold(t.font_label), ink, title_room);
    let text_room = (width - 2.0 * t.space_12).max(1.0);
    let text = ui.painter().layout(choice.summary.to_owned(), FontId::proportional(t.font_small), t.form_dim, text_room);
    let height = 2.0 * t.space_12 + title.size().y + t.space_6 + text.size().y;
    // Cards of a row with one or two lines of text are as tall as each other.
    let (rect, response) = ui.allocate_exact_size(vec2(width, height.max(3.0 * t.space_24)), Sense::click());
    ground(ui, rect, &response, selected.then_some(t.selected_bg));

    let mut at = rect.min + vec2(lead, t.space_12);
    let first_line = at.y + title.rows.first().map_or(title.size().y, |row| row.height()) / 2.0;
    radio(ui, pos2(rect.left() + t.space_16, first_line), selected.then_some(t.form_primary));
    if let Some(name) = choice.icon {
        let place = Rect::from_center_size(pos2(at.x + t.space_14 / 2.0, first_line), Vec2::splat(t.space_14));
        icons::paint_icon(ui.painter(), place, name, 1.0);
        publish_rect(&format!("{}:icon", choice.key), place);
        at.x += icon;
    }
    let below = at.y + title.size().y + t.space_6;
    ui.painter().galley(at, title, ink);
    ui.painter().galley(pos2(rect.left() + t.space_12, below), text, t.form_dim);
    finish(ui, choice, rect, response, selected)
}

/// The card itself: only a fill, and a ring for the keyboard.
fn ground(ui: &Ui, rect: Rect, response: &Response, chosen: Option<Color32>) {
    let t = Tokens::get();
    let fill = chosen.unwrap_or(if response.hovered() { t.hover } else { t.control_fill });
    let ring = if response.has_focus() { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
    ui.painter().rect(rect, t.radius_lg, fill, ring, StrokeKind::Inside);
}

/// A radio button, filled with `chosen` when it is the one.
fn radio(ui: &Ui, center: egui::Pos2, chosen: Option<Color32>) {
    let t = Tokens::get();
    match chosen {
        Some(color) => {
            ui.painter().circle_filled(center, t.space_6, color);
            ui.painter().circle_filled(center, t.space_2, t.on_accent);
        }
        None => {
            ui.painter().circle(center, t.space_6 - 0.5, t.input_fill(), Stroke::new(1.0, t.control_border));
        }
    }
}

fn finish(ui: &mut Ui, choice: &SettingsChoice<'_>, rect: Rect, response: Response, selected: bool) -> Response {
    let words = [choice.title, choice.summary];
    if let Some(found) = words.into_iter().find(|word| search::texts_hit(ui, &[*word])) {
        search::remember(ui, found, rect);
    }
    words.into_iter().for_each(|word| search::follow(ui, word, rect));
    publish_target(choice.key, rect);
    let name = format!("{}: {}", choice.title, choice.detail);
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), selected, name.as_str()));
    response.backing_on_hover_text(choice.detail).on_hover_cursor(CursorIcon::PointingHand)
}

/// A quiet line that is cut when it does not fit, with all of it in its tooltip.
pub fn settings_short_note(ui: &mut Ui, text: &str) -> Response {
    let t = Tokens::get();
    let size = vec2(dimension(ui.available_width()), t.space_16);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    paint_text(ui, rect, text, FontId::proportional(t.font_small), t.form_dim, false);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), text));
    response.backing_on_hover_text(text)
}
