// SPDX-License-Identifier: MIT OR Apache-2.0
//! The fields that form rows and settings use.
//!
//! Provisional: the fields package (completion, units, dragging a label, the kit's own drop-down)
//! is not written yet. These keep the parts the controls package promises: names, focus reports,
//! the text menu and the published handles.

use egui::{ComboBox, Id, Key, Modifiers, Response, Role, Sense, Stroke, TextEdit, TextStyle, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

use crate::disclosure::disclosure_up;
use crate::widget;
use crate::{disclosure, row_height, settings_search, style, text_menu, value_focus};

pub(crate) struct FieldOut {
    /// Enter accepted: the field gave up the keyboard with Enter this frame.
    pub enter: bool,
    pub response: Response,
}

/// The row's label as the accessible name.
fn name_by_row(ui: &Ui, id: Id) {
    let row = widget::row_label(ui);
    if !row.is_empty() {
        let name = torno_ui_text::tr_label(row).trim_start().to_owned();
        ui.ctx().accesskit_node_builder(id, |node| node.set_label(name));
    }
}

fn text_box(ui: &mut Ui, id: Option<Id>, value: &mut String, hint: &str, font: TextStyle, width: f32) -> FieldOut {
    let mut edit = TextEdit::singleline(value).desired_width(width).font(font);
    if let Some(id) = id {
        edit = edit.id(id);
    }
    if !hint.is_empty() {
        edit = edit.hint_text(torno_ui_text::tr_label(hint));
    }
    let output = edit.show(ui);
    let changed = text_menu::attach(ui, &output, value, text_menu::Field::LINE);
    let mut response = output.response.response;
    if changed {
        response.mark_changed();
    }
    let enter = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    value_focus::report_field(ui.ctx(), response.id, value.chars().count(), response.has_focus());
    if response.has_focus() && settings_search::querying(ui) {
        settings_search::note_key_sink(ui.ctx());
    }
    name_by_row(ui, response.id);
    widget::publish_value(ui, &response);
    FieldOut { enter, response }
}

/// A monospace field for a value or an expression, as wide as its column.
pub(crate) fn expression(ui: &mut Ui, value: &mut String, hint: &str, warning: bool) -> FieldOut {
    let width = widget::available(ui).min(ui.spacing().text_edit_width);
    let out = text_box(ui, None, value, hint, TextStyle::Monospace, width);
    if warning && ui.is_rect_visible(out.response.rect) {
        let t = Tokens::get();
        let stroke = Stroke::new(style::LINE, t.warning);
        ui.painter().rect_stroke(out.response.rect, style::control_radius(&t), stroke, egui::StrokeKind::Outside);
    }
    out
}

/// A field for plain words.
pub(crate) fn line_edit(ui: &mut Ui, value: &mut String, hint: &str) -> FieldOut {
    let width = widget::available(ui).min(ui.spacing().text_edit_width);
    text_box(ui, None, value, hint, TextStyle::Body, width)
}

/// One of `options`, from a list.
pub(crate) fn dropdown(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str]) -> Response {
    let shown: Vec<&str> = options.iter().map(|option| torno_ui_text::tr_label(option)).collect();
    settings_search::note_choices(ui, &shown);
    if let Some(current) = shown.get(*selected) {
        settings_search::note_current(ui, current);
    }
    if widget::left_out(ui, &shown) {
        return settings_search::hidden_response(ui);
    }
    let width = widget::available(ui).min(ui.spacing().text_edit_width);
    let current = shown.get(*selected).copied().unwrap_or("");
    let mut chosen = None;
    let mut response = ComboBox::from_id_salt(("kit-dropdown", id))
        .width(width)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (i, option) in shown.iter().enumerate() {
                if ui.selectable_label(*selected == i, *option).clicked() {
                    chosen = Some(i);
                }
            }
        })
        .response;
    if let Some(i) = chosen.filter(|i| *i != *selected) {
        *selected = i;
        response.mark_changed();
    }
    name_by_row(ui, response.id);
    widget::publish_value(ui, &response);
    response
}

/// The limits of a whole number typed as an expression.
pub struct Count<'a> {
    pub min: i64,
    pub max: i64,
    pub eval: &'a dyn Fn(&str) -> Option<f64>,
}

/// The whole number one step away, within the limits, if it lies in the arrow's direction.
#[allow(clippy::cast_precision_loss)]
fn next_count(value: f64, up: bool, limits: &Count<'_>) -> Option<f64> {
    if !value.is_finite() || limits.min > limits.max {
        return None;
    }
    let step = if up { value.floor() + 1.0 } else { value.ceil() - 1.0 };
    let target = step.clamp(limits.min as f64, limits.max as f64);
    let forward = if up { target > value } else { target < value };
    forward.then_some(target)
}

/// `text` written so that it gives `target`, keeping the parameters it uses.
fn stepped(text: &str, target: f64, limits: &Count<'_>) -> Option<String> {
    let text = text.trim();
    if text.parse::<f64>().is_ok() {
        return Some(format!("{target}"));
    }
    let now = (limits.eval)(text)?;
    let more = target - now;
    let signed = |head: &str, amount: f64| {
        if amount == 0.0 { head.to_owned() } else { format!("{head} {} {}", if amount < 0.0 { '-' } else { '+' }, amount.abs()) }
    };
    let mut forms = Vec::new();
    if let Some(at) = text.rfind(['+', '-'])
        && let (Some(head), Some(tail)) = (text.get(..at), text.get(at + 1..))
        && let Ok(amount) = tail.trim().parse::<f64>()
        && !head.trim().is_empty()
    {
        let amount = if text.get(at..=at) == Some("-") { -amount } else { amount };
        forms.push(signed(head.trim_end(), amount + more));
    }
    forms.push(signed(text, more));
    forms.push(signed(&format!("({text})"), more));
    forms.into_iter().find(|form| (limits.eval)(form).is_some_and(|v| (v - target).abs() < 1e-9))
}

fn step_count(value: &mut String, up: bool, limits: &Count<'_>) -> bool {
    let next = (limits.eval)(value).and_then(|now| next_count(now, up, limits)).and_then(|target| stepped(value, target, limits));
    match next {
        Some(next) => {
            *value = next;
            true
        }
        None => false,
    }
}

/// An expression field for a whole number, with arrows. Returns whether Enter accepted it.
pub fn count_field(ui: &mut Ui, value: &mut String, limits: &Count<'_>) -> bool {
    if widget::left_out(ui, &[]) {
        return false;
    }
    let t = Tokens::get();
    let row = widget::row_label(ui).to_owned();
    let id = ui.make_persistent_id(("count", row.as_str()));
    let can = |up: bool, value: &str| (limits.eval)(value).and_then(|now| next_count(now, up, limits)).is_some();
    if ui.memory(|memory| memory.has_focus(id)) {
        for (key, up) in [(Key::ArrowUp, true), (Key::ArrowDown, false)] {
            // At a limit the key is left to the text cursor.
            if can(up, value) && ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                step_count(value, up, limits);
            }
        }
    }
    let arrows = 0.75 * t.control_height;
    let mut enter = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_2;
        let width = (widget::available(ui).min(ui.spacing().text_edit_width) - arrows - t.space_2).max(0.0);
        enter = text_box(ui, Some(id), value, "", TextStyle::Monospace, width).enter;
        let (column, _) = ui.allocate_exact_size(vec2(arrows, row_height()), Sense::hover());
        for (up, part, spoken) in [(true, "up", "+1"), (false, "down", "−1")] {
            let top = if up { column.top() } else { column.center().y };
            let rect = egui::Rect::from_min_size(pos2(column.left(), top), vec2(arrows, column.height() / 2.0));
            let live = can(up, value);
            let sense = if live { Sense::click() } else { Sense::hover() };
            let response = widget::hand(ui.interact(rect, id.with(part), sense));
            let name = format!("{} {spoken}", torno_ui_text::tr_label(&row));
            response.widget_info(|| WidgetInfo::labeled(Role::Button, live, name.trim()));
            if response.clicked() {
                step_count(value, up, limits);
            }
            let ink = if !live {
                t.form_dim.gamma_multiply(0.5)
            } else if response.hovered() || response.has_focus() {
                t.form_ink
            } else {
                t.form_dim
            };
            if up {
                disclosure_up(ui.painter(), rect.center(), ink);
            } else {
                disclosure(ui.painter(), rect.center(), true, ink);
            }
            if ui.is_visible() {
                publish_handle(&format!("dialog:{row} {part}"), rect.center());
                publish_rect(&format!("dialog:{row} {part}"), rect);
            }
        }
    });
    enter
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_keeps_the_parameters_of_an_expression() {
        // "n" stands for 2.5; sums and differences are all this needs.
        let eval = |text: &str| -> Option<f64> {
            let plain = text.replace(['(', ')'], "").replace("- ", "+ -").replace('n', "2.5");
            plain.split('+').map(|part| part.trim().parse::<f64>().ok()).sum()
        };
        let limits = Count { min: 1, max: 6, eval: &eval };
        let step = |text: &str, up| {
            let mut value = text.to_owned();
            step_count(&mut value, up, &limits).then_some(value)
        };
        assert_eq!(step("3", true).as_deref(), Some("4"));
        assert_eq!(step("n", true).as_deref(), Some("n + 0.5"));
        assert_eq!(step("n + 0.5", true).as_deref(), Some("n + 1.5"));
        assert_eq!(step("n", false).as_deref(), Some("n - 0.5"));
        assert_eq!(step("6", true), None);
        assert_eq!(step("9", true), None, "a value out of range is not pulled in");
        assert_eq!(step("9", false).as_deref(), Some("6"));
        assert_eq!(step("what", true), None);
    }
}
