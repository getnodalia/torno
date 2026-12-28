// SPDX-License-Identifier: MIT OR Apache-2.0
//! Host-supplied expression language hooks, viewport scale, and single-owner drag scrubbing state.

use std::sync::Arc;

use egui::{Context, Id, Response, Ui};

const MIN_STEP: f64 = 1.0e-9;

fn expressions_key() -> Id {
    Id::unique("torno-kit-next/fields/expressions-hook")
}

fn half_height_key() -> Id {
    Id::unique("torno-kit-next/fields/viewport-half-height")
}

fn scrub_owner_key() -> Id {
    Id::unique("torno-kit-next/fields/active-scrub-owner")
}

/// Expression parsing, unit formatting, and completion callbacks provided by the host application.
pub trait Expressions: Send + Sync {
    /// Returns whether `text` is a plain numeric literal rather than a symbolic formula.
    fn is_literal(&self, text: &str) -> bool;

    /// Returns whether `unit` names a unit recognized by the host language.
    fn is_unit(&self, unit: &str) -> bool;

    /// Displays and applies expression completions for an active field, returning true when `text` changed.
    fn complete(&self, ui: &mut Ui, response: &Response, text: &mut String) -> bool;

    /// Scale factor from millimeters and canonical display suffix for the requested unit system.
    fn unit_scale(&self, units: &str) -> (f64, &'static str);

    /// Formats a length stored in millimeters using `unit` and `decimals`.
    fn length_number(&self, mm: f64, unit: &str, decimals: u8) -> String;

    /// Evaluates a length expression into millimeters given a fallback unit `scale`.
    fn parse_length_mm(&self, text: &str, scale: f64) -> Option<f64>;

    /// Chooses the drag-scrub increment for a value in `unit`.
    fn scrub_step(&self, _unit: &str, _half_height_mm: Option<f64>, current_value: f64) -> f64 {
        super::scrub_step(current_value)
    }
}

/// Attaches the host's expression language to `ctx`.
pub fn install_expressions(ctx: &Context, expressions: Arc<dyn Expressions>) {
    ctx.data_mut(|store| {
        store.insert_temp(expressions_key(), expressions);
    });
}

/// Fetches the currently installed expression language, if any.
pub fn expressions(ctx: &Context) -> Option<Arc<dyn Expressions>> {
    ctx.data(|store| store.get_temp::<Arc<dyn Expressions>>(expressions_key()))
}

/// Records the active viewport's half-height in millimeters when finite and positive.
pub fn set_viewport_half_height(ctx: &Context, half_height: f64) {
    if !half_height.is_finite() || half_height <= 0.0 {
        return;
    }
    ctx.data_mut(|store| {
        store.insert_temp(half_height_key(), half_height);
    });
}

/// Reads the recorded viewport half-height in millimeters, if one has been published.
pub(crate) fn viewport_half_height(ctx: &Context) -> Option<f64> {
    ctx.data(|store| store.get_temp::<f64>(half_height_key()))
}

/// Claims or releases single-owner drag-scrubbing status for `id`.
///
/// Releasing only clears ownership when `id` is the current owner.
pub fn set_scrubbing(ctx: &Context, id: Id, active: bool) {
    let key = scrub_owner_key();
    ctx.data_mut(|store| {
        if active {
            store.insert_temp(key, id);
        } else if store.get_temp::<Id>(key) == Some(id) {
            store.remove::<Id>(key);
        }
    });
}

/// Returns whether any value field currently owns an active scrub drag.
pub fn is_scrubbing(ctx: &Context) -> bool {
    ctx.data(|store| store.get_temp::<Id>(scrub_owner_key()).is_some())
}

/// Rounds a positive step size to the nearest `1`, `2`, or `5` multiple in its decimal decade.
pub fn snap_to_125(raw: f64) -> f64 {
    let clamped = if raw.is_finite() && raw > MIN_STEP { raw } else { MIN_STEP };
    let decade = 10.0_f64.powf(clamped.log10().floor());
    let mantissa = clamped / decade;
    let factor = if mantissa < 1.5 {
        1.0
    } else if mantissa < 3.5 {
        2.0
    } else if mantissa < 7.5 {
        5.0
    } else {
        10.0
    };
    factor * decade
}
