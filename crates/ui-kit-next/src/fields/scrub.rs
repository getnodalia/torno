// SPDX-License-Identifier: MIT OR Apache-2.0
//! Changing a number by dragging its label.

use egui::{CursorIcon, Id, Rect, Sense, Ui};

use super::{Expressions, expressions, set_scrubbing, viewport_half_height};
use crate::BackingTooltipExt as _;

/// No dragged value reaches this.
const LIMIT: f64 = 1e12;

/// A plain number as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Literal {
    pub number: f64,
    pub unit: String,
    /// It was written with a decimal comma.
    pub comma: bool,
}

/// `text` as a number with an optional unit, if the language calls it literal.
pub fn literal(expressions: &dyn Expressions, text: &str) -> Option<Literal> {
    let text = text.trim();
    if !expressions.is_literal(text) {
        return None;
    }
    let (negative, unsigned) = match text.strip_prefix(['-', '−']) {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let unsigned = unsigned.trim_start();
    let end = unsigned.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(unsigned.len());
    let (digits, unit) = unsigned.split_at_checked(end)?;
    let unit = unit.trim();
    if !unit.is_empty() && !expressions.is_unit(unit) {
        return None;
    }
    let comma = digits.contains(',');
    let number: f64 = digits.replace(',', ".").parse().ok()?;
    let number = if negative { -number } else { number };
    (number.abs() < LIMIT).then(|| Literal { number, unit: unit.to_owned(), comma })
}

/// How much one point of a drag changes `number`: a hundredth of its order of magnitude.
pub fn scrub_step(number: f64) -> f64 {
    // `max` drops a NaN.
    let order = number.abs().max(1.0).log10().floor().clamp(0.0, 8.0);
    10f64.powi(order as i32 - 2)
}

/// `anchor` after a drag of `points`, on a multiple of `step`.
pub fn scrubbed(anchor: f64, points: f32, step: f64, clamp_positive: bool) -> f64 {
    if !(anchor.is_finite() && step.is_finite() && step > 0.0) {
        return anchor;
    }
    let mut next = (anchor / step + f64::from(points)).round() * step;
    if clamp_positive && anchor >= 0.0 {
        next = next.max(0.0);
    }
    if next.abs() < LIMIT { next } else { anchor }
}

/// `number` written like `literal`, with the decimals `step` calls for.
pub fn scrub_text(number: f64, step: f64, literal: &Literal) -> String {
    let decimals = if step.is_finite() && step > 0.0 { (-step.log10()).ceil().clamp(0.0, 6.0) as usize } else { 0 };
    let mut text = format!("{number:.decimals$}");
    if text.starts_with('-') && text.chars().all(|c| matches!(c, '-' | '0' | '.')) {
        text.remove(0);
    }
    if literal.comma {
        text = text.replace('.', ",");
    }
    if !literal.unit.is_empty() {
        // Words stand apart from the number; marks such as the degree sign do not.
        if literal.unit.starts_with(char::is_alphabetic) {
            text.push(' ');
        }
        text.push_str(&literal.unit);
    }
    text
}

#[derive(Clone)]
struct Drag {
    anchor: Literal,
    from: f32,
    speed: f32,
}

/// Lets the label at `rect` be dragged to change `value`. Returns whether the text changed.
pub(crate) fn drag_label(ui: &mut Ui, id: Id, rect: Rect, value: &mut String, positive: bool, tip: &str) -> bool {
    let Some(language) = expressions(ui.ctx()) else { return false };
    let held: Option<Drag> = ui.data(|d| d.get_temp(id));
    let found = literal(language.as_ref(), value);
    let enabled = ui.is_enabled() && (found.is_some() || held.is_some());
    let response = ui.interact(rect, id, if enabled { Sense::drag() } else { Sense::hover() });
    // The label's own tooltip is under this area, so it is given here.
    let response = if tip.is_empty() {
        response
    } else {
        let out = response.clone();
        response.on_backed_text(tip.to_owned());
        out
    };
    if !enabled {
        return false;
    }
    let response = response.on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
    if response.drag_stopped() || !response.dragged() {
        if held.is_some() {
            ui.data_mut(|d| d.remove::<Drag>(id));
            set_scrubbing(ui.ctx(), id, false);
        }
        return false;
    }
    let (pointer, press, modifiers) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.press_origin(), i.modifiers));
    let Some(pointer) = pointer else { return false };
    let speed = if modifiers.command {
        10.0
    } else if modifiers.shift {
        0.1
    } else {
        1.0
    };
    let mut drag = match held {
        Some(drag) => drag,
        None => {
            let Some(anchor) = found.clone() else { return false };
            Drag { anchor, from: press.map_or(pointer.x, |p| p.x), speed }
        }
    };
    if drag.speed.to_bits() != speed.to_bits() {
        // A change of speed starts again from what is there now.
        let Some(now) = found else { return false };
        drag = Drag { anchor: now, from: pointer.x, speed };
    }
    let step = language.scrub_step(&drag.anchor.unit, viewport_half_height(ui.ctx()), drag.anchor.number);
    let next = scrubbed(drag.anchor.number, (pointer.x - drag.from) * drag.speed, step, positive);
    let text = scrub_text(next, step, &drag.anchor);
    ui.data_mut(|d| d.insert_temp(id, drag));
    set_scrubbing(ui.ctx(), id, true);
    let changed = text != *value;
    if changed {
        *value = text;
    }
    changed
}
