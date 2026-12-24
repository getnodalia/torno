//! Dragging a row's label to change the value beside it.
use super::language::{Expressions, expressions, set_scrubbing, viewport_half_height};
use egui::{CursorIcon, Id, Response, Ui};

/// Values past this are neither read nor written by a drag.
const LARGEST: f64 = 1e12;

/// A value a drag can change: a number and perhaps a unit ("20 mm", "1,5 in", "45°").
#[derive(Clone, Debug, PartialEq)]
pub struct Literal {
    pub number: f64,
    /// What follows the number, exactly as written (" mm").
    pub unit: String,
    /// Written with a decimal comma.
    pub comma: bool,
}

/// `text` as a [`Literal`], or None for a parameter, a formula or nothing: a drag never takes the
/// place of what drives a value.
pub fn literal(expressions: &dyn Expressions, text: &str) -> Option<Literal> {
    let text = text.trim();
    if !expressions.is_literal(text) {
        return None;
    }
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let unit = digits.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ','));
    // What is left of "1e3" is no unit either, and stays as it is.
    if !expressions.is_unit(unit) {
        return None;
    }
    let written = text.strip_suffix(unit)?;
    let number: f64 = written.replace(',', ".").parse().ok()?;
    (number.abs() < LARGEST).then(|| Literal { number, unit: unit.to_owned(), comma: written.contains(',') })
}

/// What a point of drag changes a value of this size by: a power of ten near its hundredth, so
/// 20 mm moves by 0.1 and 250 mm by 1.
pub fn scrub_step(number: f64) -> f64 {
    let decade = number.abs().max(1.0).log10().floor();
    10f64.powf(decade.clamp(0.0, 8.0) - 2.0)
}

/// `anchor` after a drag of `points`, `step` each, on a multiple of the step. With
/// `clamp_positive` what was not negative does not become it.
pub fn scrubbed(anchor: f64, points: f32, step: f64, clamp_positive: bool) -> f64 {
    let floor = if clamp_positive && anchor >= 0.0 { 0.0 } else { f64::NEG_INFINITY };
    let steps = (anchor / step + f64::from(points)).round();
    let moved = (steps * step).max(floor);
    if moved.abs() < LARGEST { moved } else { anchor }
}

/// `number` as `literal` was written: its unit and decimal mark, and the decimals `step` needs.
pub fn scrub_text(number: f64, step: f64, literal: &Literal) -> String {
    let decimals = (-step.log10()).ceil().clamp(0.0, 6.0) as usize;
    let written = format!("{number:.decimals$}");
    // Rounded to nothing, a negative number has no sign to show.
    let nothing = written.bytes().all(|b| matches!(b, b'-' | b'0' | b'.'));
    let written = if nothing { written.trim_start_matches('-') } else { &written };
    let written = if literal.comma { written.replace('.', ",") } else { written.to_owned() };
    written + &literal.unit
}

/// A drag under way. It is measured from where it began, so a slow frame loses nothing.
#[derive(Clone, Copy)]
struct Drag {
    number: f64,
    x: f32,
    step: f64,
}

/// What `value` becomes with its row's `label` where it is dragged to, or None when it is not.
fn drag_value(ui: &Ui, label: &Response, value: &str, clamp_positive: bool) -> Option<String> {
    let id = label.id.with("torno_label_drag");
    let ctx = ui.ctx();
    let read = expressions(ctx).filter(|_| ui.is_enabled()).and_then(|language| {
        let now = literal(language.as_ref(), value)?;
        Some((language, now))
    });
    if read.is_some() && (label.hovered() || label.dragged()) {
        ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    let Some((language, now)) = read.filter(|_| label.dragged()) else {
        set_scrubbing(ctx, id, false);
        ctx.data_mut(|data| data.remove::<Drag>(id));
        return None;
    };
    set_scrubbing(ctx, id, true);
    let step = language.scrub_step(&now.unit, viewport_half_height(ctx), now.number) * speed(ui);
    let (x, pressed) = ui.input(|i| Some((i.pointer.latest_pos()?.x, i.pointer.press_origin()?.x)))?;
    let drag = match under_way(ui, id) {
        Some(drag) if (drag.step - step).abs() <= drag.step * 1e-9 => drag,
        // Another speed starts over from here, a new drag from where it was pressed.
        Some(_) => Drag { number: now.number, x, step },
        None => Drag { number: now.number, x: pressed, step },
    };
    ctx.data_mut(|data| data.insert_temp(id, drag));
    let points = Some(x - drag.x).filter(|points| points.is_finite()).unwrap_or(0.0);
    Some(scrub_text(scrubbed(drag.number, points, drag.step, clamp_positive), drag.step, &now))
}

/// Changes `value` as its row's `label` is dragged sideways: Shift for a tenth of the speed, the
/// command key for ten times it. The text changes as if it were typed, so previews follow and the
/// form still makes one change. Returns whether it did.
pub(crate) fn scrub(ui: &Ui, label: &Response, value: &mut String, clamp_positive: bool) -> bool {
    match drag_value(ui, label, value, clamp_positive) {
        Some(text) if text != *value => {
            *value = text;
            true
        }
        _ => false,
    }
}

fn under_way(ui: &Ui, id: Id) -> Option<Drag> {
    ui.data(|data| data.get_temp(id))
}

fn speed(ui: &Ui) -> f64 {
    let keys = ui.input(|i| i.modifiers);
    match (keys.shift, keys.command) {
        (true, _) => 0.1,
        (_, true) => 10.0,
        _ => 1.0,
    }
}
