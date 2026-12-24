//! What the host knows about values: its expressions, its units and how close the view is.
use super::scrub_step;
use egui::{Context, Id, Response, Ui};
use std::sync::Arc;

/// The host's language for values. The kit shows and edits the text and asks the host what it means.
///
/// The host installs one per context ([`install_expressions`]). Where there is none nothing is a
/// literal, no field completes, and a length is a plain number of millimetres.
pub trait Expressions: Send + Sync {
    /// Whether `text`, trimmed, is a number with or without a unit ("20 mm", "-1.5 in") and not a
    /// parameter or a formula. Only those change when a label is dragged.
    fn is_literal(&self, text: &str) -> bool;
    /// Whether `unit`, what follows the number of a literal as written (" mm", "in", ""), is one of
    /// the language's. Nothing at all is a number without a unit.
    fn is_unit(&self, unit: &str) -> bool;
    /// Completes and steps `text` in the field `response`. True when either changed it: the Enter of
    /// that frame took a suggestion and must not submit the form.
    fn complete(&self, ui: &mut Ui, response: &Response, text: &mut String) -> bool;
    /// How many of the design's `units` a millimetre is, and the name to show after a length.
    fn unit_scale(&self, units: &str) -> (f64, &'static str);
    /// `mm` as a number of `unit`, which is not written, with `decimals` places or as many more as
    /// the unit needs.
    fn length_number(&self, mm: f64, unit: &str, decimals: u8) -> String;
    /// The millimetres in `text`: of the shown unit (`scale` of them a millimetre) unless it names
    /// its own. None when it is not a length.
    fn parse_length_mm(&self, text: &str, scale: f64) -> Option<f64>;
    /// How much a point of drag changes a value now at `current_value`, in its unit. The view shows
    /// `half_height_mm` above its middle, when that is known.
    fn scrub_step(&self, _unit: &str, _half_height_mm: Option<f64>, current_value: f64) -> f64 {
        scrub_step(current_value)
    }
}

fn language_key() -> Id {
    Id::unique("torno_value_language")
}

fn view_key() -> Id {
    Id::unique("torno_view_half_height")
}

fn dragging_key() -> Id {
    Id::unique("torno_dragged_value")
}

/// Gives the fields of `ctx` the host's language, in place of the one before.
pub fn install_expressions(ctx: &Context, expressions: Arc<dyn Expressions>) {
    ctx.data_mut(|data| data.insert_temp(language_key(), expressions));
}

/// The language installed in `ctx`, if there is one.
pub fn expressions(ctx: &Context) -> Option<Arc<dyn Expressions>> {
    ctx.data(|data| data.get_temp(language_key()))
}

/// Says how many millimetres the view shows above its middle, for drags to suit what is in sight.
pub fn set_viewport_half_height(ctx: &Context, half_height: f64) {
    if half_height > 0.0 && half_height.is_finite() {
        ctx.data_mut(|data| data.insert_temp(view_key(), half_height));
    }
}

pub(super) fn viewport_half_height(ctx: &Context) -> Option<f64> {
    ctx.data(|data| data.get_temp(view_key()))
}

/// Says that the value `id` is being dragged, or no longer is. Only the one that was can stop it.
pub fn set_scrubbing(ctx: &Context, id: Id, active: bool) {
    ctx.data_mut(|data| {
        let current: Option<Id> = data.get_temp(dragging_key());
        if active {
            data.insert_temp(dragging_key(), id);
        } else if current == Some(id) {
            data.remove::<Id>(dragging_key());
        }
    });
}

/// Whether some value is being dragged by its label.
pub fn is_scrubbing(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<Id>(dragging_key()).is_some())
}

/// The nearest of 1, 2, 5 and 10 times a power of ten, for steps that read as round numbers.
pub fn snap_to_125(raw: f64) -> f64 {
    let raw = raw.max(1e-9);
    let decade = 10f64.powf(raw.log10().floor());
    // Each step holds up to about halfway to the next one.
    let round = [(1.5, 1.0), (3.5, 2.0), (7.5, 5.0)].into_iter().find(|&(below, _)| raw / decade < below);
    decade * round.map_or(10.0, |(_, step)| step)
}
