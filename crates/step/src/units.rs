// SPDX-License-Identifier: MIT OR Apache-2.0
//! Units: what a length and an angle of a representation context are in millimetres and radians.

use crate::model::{MAX_CHAIN, Model, Res, attributes, is, list, number, record, reference};
use crate::part21::{Instance, Value};

/// The scale of the numbers of one representation context.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Units {
    /// Millimetres in a unit of length.
    pub length: f64,
    /// Radians in a unit of plane angle.
    pub angle: f64,
    /// The distance (mm) within which the writer says points agree, when it says so.
    pub uncertainty: Option<f64>,
}

impl Units {
    pub const DEFAULT: Units = Units { length: 1.0, angle: 1.0, uncertainty: None };
}

fn prefix(v: Option<&Value>) -> Res<f64> {
    let Some(Value::Enum(name)) = v else { return Ok(1.0) };
    let power = match name.as_str() {
        "EXA" => 18,
        "PETA" => 15,
        "TERA" => 12,
        "GIGA" => 9,
        "MEGA" => 6,
        "KILO" => 3,
        "HECTO" => 2,
        "DECA" => 1,
        "DECI" => -1,
        "CENTI" => -2,
        "MILLI" => -3,
        "MICRO" => -6,
        "NANO" => -9,
        "PICO" => -12,
        "FEMTO" => -15,
        "ATTO" => -18,
        _ => return Err(format!("the SI prefix {name} is not known")),
    };
    Ok(10f64.powi(power))
}

/// How much of the SI unit without a prefix (metre, radian) the unit is.
fn in_si(m: &Model, id: u64, depth: usize) -> Res<f64> {
    if depth > MAX_CHAIN {
        return Err("units defined in terms of each other without an end".into());
    }
    let i = m.get(id)?;
    if let Some(a) = record(i, "SI_UNIT") {
        // As a simple instance it has the attribute of NAMED_UNIT first.
        let first = usize::from(i.records.len() == 1 && a.len() > 2);
        return prefix(a.get(first));
    }
    let Some(a) = record(i, "CONVERSION_BASED_UNIT") else {
        return Err(format!("#{id} is a unit of a kind that is not read"));
    };
    // (name, conversion_factor), after the dimensions when simple.
    let factor = m.get(reference(a.last())?)?;
    let values = attributes(factor, &[("MEASURE_WITH_UNIT", 2)]);
    let scale = number(values.first().copied())? * in_si(m, reference(values.get(1).copied())?, depth + 1)?;
    if scale.is_finite() && scale > 0.0 { Ok(scale) } else { Err(format!("a unit of size {scale}")) }
}

fn is_length(i: &Instance) -> bool {
    is(i, "LENGTH_UNIT") || record(i, "SI_UNIT").is_some_and(|a| a.last() == Some(&Value::Enum("METRE".into())))
}

fn is_angle(i: &Instance) -> bool {
    is(i, "PLANE_ANGLE_UNIT") || record(i, "SI_UNIT").is_some_and(|a| a.last() == Some(&Value::Enum("RADIAN".into())))
}

/// The units of a representation context, and what is missing or not read in them.
pub fn of_context(m: &Model, id: u64) -> (Units, Vec<String>) {
    let (mut out, mut notes) = (Units::DEFAULT, Vec::new());
    let context = match m.get(id) {
        Ok(c) => c,
        Err(e) => return (out, vec![format!("the representation context is missing ({e}): millimetres and radians are assumed")]),
    };
    let (mut length, mut angle) = (false, false);
    let assigned = record(context, "GLOBAL_UNIT_ASSIGNED_CONTEXT").and_then(|a| list(a.last()).ok()).unwrap_or_default();
    for v in assigned {
        let Ok(unit) = reference(Some(v)) else { continue };
        let Ok(i) = m.get(unit) else { continue };
        let what = if is_length(i) {
            0
        } else if is_angle(i) {
            1
        } else {
            continue;
        };
        match in_si(m, unit, 0) {
            Ok(scale) if what == 0 => (out.length, length) = (scale * 1000.0, true),
            Ok(scale) => (out.angle, angle) = (scale, true),
            Err(e) => notes.push(format!("the unit #{unit}: {e}")),
        }
    }
    if !length {
        notes.push(format!("the context #{id} has no unit of length that can be read: millimetres are assumed"));
    }
    if !angle {
        notes.push(format!("the context #{id} has no unit of plane angle that can be read: radians are assumed"));
    }
    if let Some(Ok(all)) = record(context, "GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT").map(|a| list(a.last())) {
        for v in all {
            let Ok(i) = reference(Some(v)).and_then(|id| m.get(id)) else { continue };
            // (value, unit, name, description)
            let a = attributes(i, &[("MEASURE_WITH_UNIT", 2), ("UNCERTAINTY_MEASURE_WITH_UNIT", 2)]);
            let is_distance = matches!(a.first(), Some(Value::Typed(t, _)) if t == "LENGTH_MEASURE" || t == "POSITIVE_LENGTH_MEASURE");
            let value = number(a.first().copied()).and_then(|x| Ok(x * in_si(m, reference(a.get(1).copied())?, 0)? * 1000.0));
            if let (true, Ok(x)) = (is_distance, value)
                && x > 0.0
            {
                out.uncertainty = Some(out.uncertainty.map_or(x, |u: f64| u.max(x)));
            }
        }
    }
    (out, notes)
}
