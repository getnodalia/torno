// SPDX-License-Identifier: MIT OR Apache-2.0
//! Whole numbers with a step up and a step down.

use egui::emath::Numeric;
use egui::{Id, Key, Modifiers, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_handle;

use super::numbers::{Drag, drag};
use super::text::{Look, text_box};
use crate::disclosure::{disclosure, disclosure_up};
use crate::{row_height, widget};

/// The limits of a whole number typed as an expression.
pub struct Count<'a> {
    pub min: i64,
    pub max: i64,
    pub eval: &'a dyn Fn(&str) -> Option<f64>,
}

/// The whole number one step away, within the limits, if it lies in the arrow's direction.
#[allow(clippy::cast_precision_loss)]
fn next_count(value: f64, up: bool, min: f64, max: f64) -> Option<f64> {
    if !value.is_finite() || !matches!(min.partial_cmp(&max), Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)) {
        return None;
    }
    let step = if up { value.floor() + 1.0 } else { value.ceil() - 1.0 };
    let target = step.clamp(min, max);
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

#[allow(clippy::cast_precision_loss)]
fn target_of(value: &str, up: bool, limits: &Count<'_>) -> Option<f64> {
    (limits.eval)(value).and_then(|now| next_count(now, up, limits.min as f64, limits.max as f64))
}

fn step_count(value: &mut String, up: bool, limits: &Count<'_>) -> bool {
    match target_of(value, up, limits).and_then(|target| stepped(value, target, limits)) {
        Some(next) => {
            *value = next;
            true
        }
        None => false,
    }
}

fn arrows_width(t: &Tokens) -> f32 {
    0.75 * t.control_height
}

/// The up and down arrows of the row `row`. Returns which was pressed.
fn arrows(ui: &mut Ui, id: Id, row: &str, can: [bool; 2]) -> Option<bool> {
    let t = Tokens::get();
    let width = arrows_width(&t);
    let (column, _) = ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
    let mut pressed = None;
    for ((up, part, spoken), live) in [(true, "up", "+1"), (false, "down", "−1")].into_iter().zip(can) {
        let top = if up { column.top() } else { column.center().y };
        let rect = egui::Rect::from_min_size(pos2(column.left(), top), vec2(width, column.height() / 2.0));
        let sense = if live { Sense::click() } else { Sense::hover() };
        let response = widget::hand(ui.interact(rect, id.with(part), sense));
        let name = format!("{} {spoken}", torno_ui_text::tr_label(row));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, live, name.trim()));
        if live && response.clicked() {
            pressed = Some(up);
        }
        let ink = if !live {
            super::text::faded(t.form_dim)
        } else if response.hovered() || response.has_focus() {
            t.form_ink
        } else {
            t.form_dim
        };
        if ui.is_rect_visible(rect) {
            if up {
                disclosure_up(ui.painter(), rect.center(), ink);
            } else {
                disclosure(ui.painter(), rect.center(), true, ink);
            }
        }
        if ui.is_visible() {
            publish_handle(&format!("dialog:{row} {part}"), rect.center());
        }
    }
    pressed
}

/// The arrow keys pressed in the focused field that can step.
fn arrow_keys(ui: &mut Ui, can: [bool; 2]) -> impl Iterator<Item = bool> {
    let mut taken = [None, None];
    for (slot, ((key, up), live)) in taken.iter_mut().zip([(Key::ArrowUp, true), (Key::ArrowDown, false)].into_iter().zip(can)) {
        // At a limit the key is left to the text cursor.
        if live && ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
            *slot = Some(up);
        }
    }
    taken.into_iter().flatten()
}

/// An expression field for a whole number, with arrows. Returns whether Enter accepted it.
pub fn count_field(ui: &mut Ui, value: &mut String, limits: &Count<'_>) -> bool {
    if widget::left_out(ui, &[]) {
        return false;
    }
    let t = Tokens::get();
    let row = widget::row_label(ui).to_owned();
    let id = ui.make_persistent_id(("count", row.as_str()));
    let can = |value: &str| [target_of(value, true, limits).is_some(), target_of(value, false, limits).is_some()];
    if ui.memory(|memory| memory.has_focus(id)) {
        let live = can(value);
        for up in arrow_keys(ui, live) {
            step_count(value, up, limits);
        }
    }
    let mut enter = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_2;
        let width = crate::dimension(widget::available(ui) - arrows_width(&t) - t.space_2);
        enter = text_box(ui, value, Look::expression(ui, width).id(id)).enter;
        let live = can(value);
        if let Some(up) = arrows(ui, id, &row, live) {
            step_count(value, up, limits);
        }
    });
    enter
}

/// A number field for whole numbers, with arrows. A saved value outside the range is kept until
/// it is edited.
#[allow(clippy::cast_precision_loss)]
pub fn whole_number_field<T: Numeric>(ui: &mut Ui, value: &mut T, range: std::ops::RangeInclusive<T>, suffix: &str) -> Response {
    let t = Tokens::get();
    let row = widget::row_label(ui).to_owned();
    let (min, max) = (range.start().to_f64(), range.end().to_f64());
    let can = |value: &T| [next_count(value.to_f64(), true, min, max).is_some(), next_count(value.to_f64(), false, min, max).is_some()];
    let step = |value: &mut T, up: bool| {
        if let Some(next) = next_count(value.to_f64(), up, min, max) {
            *value = T::from_f64(next);
            true
        } else {
            false
        }
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_2;
        let mut width = crate::dimension(widget::available(ui) - arrows_width(&t) - t.space_2);
        if crate::preferences::page_card::inside(ui) {
            width = width.min(ui.spacing().interact_size.x.max(2.0 * t.space_24));
        }
        let id = ui.next_auto_id();
        let mut changed = false;
        if ui.memory(|memory| memory.has_focus(id)) {
            // Both keys are taken here: left to the box they would move by its drag speed.
            let keys: Vec<bool> = arrow_keys(ui, [true, true]).collect();
            for up in keys {
                changed |= step(value, up);
            }
        }
        let options = Drag { range: Some((min, max)), clamp: false, speed: 0.25, suffix, width, integer: true };
        let mut response = drag(ui, value, options);
        let live = can(value);
        if let Some(up) = arrows(ui, response.id, &row, live) {
            changed |= step(value, up);
        }
        if changed {
            response.mark_changed();
        }
        response
    })
    .inner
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
        let crossed = Count { min: 6, max: 1, eval: &eval };
        let mut value = "3".to_owned();
        assert!(!step_count(&mut value, true, &crossed), "crossed limits step nowhere");
    }
}
