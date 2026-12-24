//! Fields for whole numbers, with an arrow up and one down.
use super::{number_field, text::editor_beside};
use crate::{disclosure, disclosure_up, label};
use egui::emath::Numeric;
use egui::{CursorIcon, Id, Key, Modifiers, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2};
use std::ops::RangeInclusive;
use torno_theme::Tokens;
use torno_ui_registry::publish_handle;
use torno_ui_text::tr_label;

/// The whole numbers a count may be, and what its text comes to. `eval` knows the design's
/// parameters and answers None for what is not a value.
pub struct Count<'a> {
    pub min: i64,
    pub max: i64,
    pub eval: &'a dyn Fn(&str) -> Option<f64>,
}

/// How wide the arrows are.
fn arrows_width() -> f32 {
    (Tokens::get().control_height * 0.75).round()
}

/// A field for how many of something. Its arrows, and Up and Down while it has the keyboard, step
/// it by one: a number is replaced, an expression keeps its parameters and gets a `+ n`. Returns
/// whether Enter accepted it.
pub fn count_field(ui: &mut Ui, value: &mut String, limits: &Count<'_>) -> bool {
    let row = label(ui).to_owned();
    // The field reads the keys when it is drawn, so its id is kept from the frame before.
    let remembered = ui.scope_id().with(("torno_count_field", &row));
    let field: Option<Id> = ui.data(|data| data.get_temp(remembered));
    let has_keyboard = ui.is_enabled() && field.is_some_and(|id| ui.memory(|memory| memory.has_focus(id)));
    let by_key = if has_keyboard { key_step(ui, |delta| step_count(value, delta, limits)) } else { None };

    let width = arrows_width();
    let typed = editor_beside(ui, value, "", true, width);
    ui.data_mut(|data| data.insert_temp(remembered, typed.response.id));
    let stepped = by_key.or_else(|| arrows(ui, typed.response.rect, width, &row, |delta| step_count(value, delta, limits)));
    if let Some(stepped) = stepped {
        *value = stepped;
    }
    typed.enter
}

/// What Up or Down steps to. At a limit the key is left for the text.
fn key_step<V>(ui: &Ui, next: impl Fn(i64) -> Option<V>) -> Option<V> {
    [(Key::ArrowUp, 1), (Key::ArrowDown, -1)].into_iter().find_map(|(key, delta)| {
        let stepped = next(delta)?;
        ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)).then_some(stepped)
    })
}

/// [`number_field`] for a whole number, with the arrows of a count (#11829). It is wider by them,
/// so its text has the room it had.
pub fn whole_number_field<T: Numeric>(ui: &mut Ui, value: &mut T, range: RangeInclusive<T>, suffix: &str) -> Response {
    let width = arrows_width();
    let row = label(ui).to_owned();
    let mut field = ui.scope(|ui| {
        ui.spacing_mut().interact_size.x += width;
        number_field(ui, value, range.clone(), 1.0, suffix)
    });
    let [now, low, high] = [value.to_f64(), range.start().to_f64(), range.end().to_f64()];
    if let Some(stepped) = arrows(ui, field.inner.rect, width, &row, |delta| step_whole(now, low, high, delta)) {
        *value = T::from_f64(stepped);
        field.inner.mark_changed();
    }
    field.inner
}

/// The arrows at the right of `field`, the lower half for down. `next` says what a step of 1 or −1
/// comes to; without an answer that arrow is off. Returns what was stepped to.
fn arrows<V>(ui: &mut Ui, field: Rect, width: f32, row: &str, next: impl Fn(i64) -> Option<V>) -> Option<V> {
    let t = Tokens::get();
    let column = field.with_min_x((field.right() - width).max(field.left()));
    let (upper, lower) = column.split_top_bottom_at_fraction(0.5);
    let painter = ui.painter_at(field);
    let mut chosen = None;
    for (delta, area, name, sign) in [(1, upper, "up", "+1"), (-1, lower, "down", "−1")] {
        let arrow = ui.interact(area, ui.scope_id().with(("torno_count_arrow", row, name)), Sense::click());
        let step = next(delta).filter(|_| ui.is_enabled());
        // The field is under the pointer too, and its cursor is the one for text.
        let pointed = ui.rect_contains_pointer(area);
        if pointed {
            ui.ctx().set_cursor_icon(CursorIcon::Default);
        }
        if pointed && step.is_some() {
            painter.rect_filled(area.shrink(1.0), t.radius_sm, t.hover);
        }
        let ink = if step.is_some() { t.form_ink } else { t.form_dim };
        // A little towards each other, so they read as a pair.
        let center = pos2(area.center().x, area.center().y + delta as f32);
        if delta > 0 {
            disclosure_up(&painter, center, ink)
        } else {
            disclosure(&painter, center, true, ink)
        }
        let enabled = step.is_some();
        arrow.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, format!("{} {sign}", tr_label(row))));
        publish_handle(&format!("dialog:{row} {name}"), area.center());
        if arrow.clicked() && enabled {
            chosen = step;
        }
    }
    chosen
}

/// `text` one step of `delta` on, or None when it has no value or would leave the limits. Between
/// two whole numbers it goes to the next one.
pub(super) fn step_count(text: &str, delta: i64, limits: &Count<'_>) -> Option<String> {
    /// Past this not every whole number is an `f64`.
    const EXACT: f64 = 1e15;
    let text = text.trim();
    let now = (limits.eval)(text).filter(|now| now.abs() < EXACT)?;
    let up = delta > 0;
    let from = if up { now.floor() } else { now.ceil() };
    let target = (from as i64).saturating_add(delta).clamp(limits.min, limits.max);
    let gained = target as f64 - now;
    if gained == 0.0 || (gained > 0.0) != up {
        return None;
    }
    if text.parse::<f64>().is_ok() {
        return Some(target.to_string());
    }
    let by = target.saturating_sub(now.round() as i64);
    let grown = ending(text).map(|(base, number)| plus(base, number.saturating_add(by)));
    // Precedence can turn a `+ n` into something else, so each way of writing it is tried.
    grown
        .into_iter()
        .chain([plus(text, by), plus(&format!("({text})"), by)])
        .find(|written| (limits.eval)(written).is_some_and(|comes_to| (comes_to - target as f64).abs() < 1e-9))
}

/// `base + n`, `base - n`, or only `base`.
fn plus(base: &str, number: i64) -> String {
    match number.signum() {
        0 => base.to_owned(),
        1 => format!("{base} + {number}"),
        _ => format!("{base} - {}", number.unsigned_abs()),
    }
}

/// An expression that ends by adding or taking away a whole number, in two.
fn ending(text: &str) -> Option<(&str, i64)> {
    let at = text.rfind(['+', '-'])?;
    let (base, tail) = text.split_at_checked(at)?;
    let digits = tail.get(1..)?.trim();
    let number: i64 = digits.parse().ok().filter(|_| digits.bytes().all(|b| b.is_ascii_digit()))?;
    let base = base.trim_end();
    let complete = !base.is_empty() && !base.ends_with(['+', '-', '*', '/', '^', '(', ',']);
    complete.then_some((base, if tail.starts_with('-') { -number } else { number }))
}

/// `now` one step on within `low..=high`, or None when that is not the way the arrow points: at a
/// limit, or past one, where a saved value is not pulled back by the arrow away from it.
fn step_whole(now: f64, low: f64, high: f64, delta: i64) -> Option<f64> {
    let step = delta as f64;
    let next = (now.round() + step).clamp(low, high);
    ((next - now) * step > 0.0).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::step_whole;

    #[test]
    fn a_step_moves_one_whole_number_within_the_limits() {
        assert_eq!(step_whole(2.0, 0.0, 6.0, 1), Some(3.0));
        assert_eq!(step_whole(2.0, 0.0, 6.0, -1), Some(1.0));
        assert_eq!(step_whole(6.0, 0.0, 6.0, 1), None);
        assert_eq!(step_whole(0.0, 0.0, 6.0, -1), None);
    }

    /// A value past a limit (#11829) only steps back into range: Up never lowers it, Down never
    /// raises it.
    #[test]
    fn a_value_past_a_limit_is_not_pulled_the_other_way() {
        assert_eq!(step_whole(300.0, 1.0, 200.0, 1), None);
        assert_eq!(step_whole(300.0, 1.0, 200.0, -1), Some(200.0));
        assert_eq!(step_whole(-3.0, 0.0, 6.0, -1), None);
        assert_eq!(step_whole(-3.0, 0.0, 6.0, 1), Some(0.0));
    }
}
