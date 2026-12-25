// SPDX-License-Identifier: MIT OR Apache-2.0
//! The host's expression language, which the fields use when there is one.

use std::sync::Arc;

use egui::{Context, Id, Response, Ui};

/// What a host's expression language does for the fields.
pub trait Expressions: Send + Sync {
    /// Whether `text` is a plain number, not a formula.
    fn is_literal(&self, text: &str) -> bool;
    fn is_unit(&self, unit: &str) -> bool;
    /// Offers completions for the box; returns whether it used this frame's keys.
    fn complete(&self, ui: &mut Ui, response: &Response, text: &mut String) -> bool;
    /// The units shown per millimetre in `units`, and the name of the unit.
    fn unit_scale(&self, units: &str) -> (f64, &'static str);
    fn length_number(&self, mm: f64, unit: &str, decimals: u8) -> String;
    /// The millimetres `text` stands for.
    fn parse_length_mm(&self, text: &str, scale: f64) -> Option<f64>;
    /// How much one point of a drag changes a value.
    fn scrub_step(&self, _unit: &str, _half_height_mm: Option<f64>, current_value: f64) -> f64 {
        super::scrub_step(current_value)
    }
}

#[derive(Clone)]
struct Installed(Arc<dyn Expressions>);

#[derive(Clone, Copy)]
struct Scrubbing(Id);

fn installed_id() -> Id {
    Id::unique("torno-kit/expressions")
}

fn half_height_id() -> Id {
    Id::unique("torno-kit/half-height")
}

fn scrubbing_id() -> Id {
    Id::unique("torno-kit/scrubbing")
}

pub fn install_expressions(ctx: &Context, expressions: Arc<dyn Expressions>) {
    ctx.data_mut(|d| d.insert_temp(installed_id(), Installed(expressions)));
}

pub fn expressions(ctx: &Context) -> Option<Arc<dyn Expressions>> {
    ctx.data(|d| d.get_temp::<Installed>(installed_id())).map(|installed| installed.0)
}

/// Half the height of the view in millimetres. Anything but a finite positive number is ignored.
pub fn set_viewport_half_height(ctx: &Context, half_height: f64) {
    if half_height.is_finite() && half_height > 0.0 {
        ctx.data_mut(|d| d.insert_temp(half_height_id(), half_height));
    }
}

pub(crate) fn viewport_half_height(ctx: &Context) -> Option<f64> {
    ctx.data(|d| d.get_temp(half_height_id()))
}

/// Says that the value `id` is being dragged, or no longer is. Only the one that started a drag
/// ends it.
pub fn set_scrubbing(ctx: &Context, id: Id, active: bool) {
    ctx.data_mut(|d| {
        if active {
            d.insert_temp(scrubbing_id(), Scrubbing(id));
        } else if d.get_temp::<Scrubbing>(scrubbing_id()).is_some_and(|s| s.0 == id) {
            d.remove::<Scrubbing>(scrubbing_id());
        }
    });
}

pub fn is_scrubbing(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<Scrubbing>(scrubbing_id())).is_some()
}

/// The nearest of 1, 2, 5 or 10 times a power of ten.
pub fn snap_to_125(raw: f64) -> f64 {
    let raw = if raw.is_finite() { raw.max(1e-9) } else { 1e-9 };
    let magnitude = 10f64.powf(raw.log10().floor());
    let part = raw / magnitude;
    let snapped = if part < 1.5 {
        1.0
    } else if part < 3.5 {
        2.0
    } else if part < 7.5 {
        5.0
    } else {
        10.0
    };
    snapped * magnitude
}
