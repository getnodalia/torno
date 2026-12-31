// SPDX-License-Identifier: MIT OR Apache-2.0
//! The basic profiles of the common thread standards, from a diameter and a pitch.
//!
//! The numbers are those of the published standards named at each [`Form`]. Crests and roots are flat: the rounds that the pipe
//! threads and some others have there are not made, and neither are tolerances.

use super::{Section, Taper, Tip};
use crate::error::{BrepError, Result};
use std::f64::consts::FRAC_PI_4;

/// The profile of a thread. Lengths are in mm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// ISO 68-1, and the unified inch threads with the same profile: 60°.
    Metric,
    /// ISO 2904: 30°.
    Trapezoidal,
    /// ASME B1.5 general purpose: 29°.
    Acme,
    /// DIN 513: a flank of 3° and one of 30°.
    Buttress,
    /// ASME B1.9: 7° and 45°.
    ButtressAsme,
    /// ISO 228-1 and the parallel threads of ISO 7-1: 55°.
    Pipe,
    /// The taper threads of ISO 7-1: 55° and 1 in 16. The diameter is that at the start of the thread.
    PipeTaper,
    /// ASME B1.20.1: 60° and 1 in 16. The diameter is that at the start of the thread.
    Npt,
    /// No current standard has one: always refused.
    Square,
}

/// The slope of the taper pipe threads: 1 in 16 on the diameter.
const PIPE_SLOPE: f64 = 1.0 / 32.0;
/// Millimetres in an inch.
const INCH: f64 = 25.4;

/// The clearance at the crest of ISO 2904 for a pitch.
fn crest_clearance(pitch: f64) -> f64 {
    match pitch {
        p if p < 2.0 => 0.15,
        p if p < 6.0 => 0.25,
        p if p < 14.0 => 0.5,
        _ => 1.0,
    }
}

/// The groove of a thread of a `major` diameter in a shaft or in a hole, and its taper if it has one. Where the flanks differ the
/// steeper one is towards the end of the thread.
pub fn groove(form: Form, major: f64, pitch: f64, internal: bool) -> Result<(Section, Option<Taper>)> {
    if !(major.is_finite() && pitch.is_finite()) {
        return Err(BrepError::non_finite("a size of a thread"));
    }
    if !(major > 0.0 && pitch > 0.0) {
        return Err(BrepError::invalid("a thread needs a diameter and a pitch greater than zero"));
    }
    let deg = f64::to_radians;
    let p = pitch;
    // The width of the ridge left at the crest, the depth of the groove from it, and the flanks. The crest of a hole is its bore.
    let (crest, depth, flanks) = match form {
        Form::Metric => {
            let h = p * 0.75f64.sqrt();
            // The internal thread has its flat of an eighth at the root.
            (if internal { p / 4.0 } else { p / 8.0 }, 0.625 * h, [deg(30.0); 2])
        }
        Form::Trapezoidal => (0.5 * p * (1.0 - deg(15.0).tan()), 0.5 * p + crest_clearance(p), [deg(15.0); 2]),
        Form::Acme => {
            let clearance = if p > INCH / 10.0 - 1.0e-9 { 0.020 } else { 0.010 } * INCH;
            (0.3707 * p, 0.5 * (p + clearance), [deg(14.5); 2])
        }
        Form::Buttress | Form::ButtressAsme if internal => {
            return Err(BrepError::unsupported("internal buttress threads"));
        }
        Form::Buttress => (0.5 * (p - 0.75 * p * (deg(3.0).tan() + deg(30.0).tan())), 0.867_77 * p, [deg(30.0), deg(3.0)]),
        Form::ButtressAsme => (0.5 * (p - 0.6 * p * (deg(7.0).tan() + deg(45.0).tan())), 0.6 * p, [deg(45.0), deg(7.0)]),
        Form::Pipe => ((0.960_491 - 0.640_327) * p * deg(27.5).tan(), 0.640_327 * p, [deg(27.5); 2]),
        Form::PipeTaper => ((0.960_237 - 0.640_327) * p * deg(27.5).tan(), 0.640_327 * p, [deg(27.5); 2]),
        Form::Npt => (2.0 * 0.033 * p * deg(30.0).tan(), 0.8 * p, [deg(30.0); 2]),
        Form::Square => {
            return Err(BrepError::invalid(
                "no current standard defines a square thread; trapezoidal (ISO 2904) or ACME (ASME B1.5) are the ones to use",
            ));
        }
    };
    let root_width = p - crest - depth * (flanks[0].tan() + flanks[1].tan());
    // Trapezoidal and ACME nuts have their bore a pitch below the major diameter, the others at the root of the shaft's groove.
    let (crest_radius, root_radius) = if internal {
        let bore = match form {
            Form::Trapezoidal | Form::Acme => 0.5 * (major - p),
            _ => 0.5 * major - depth,
        };
        (bore, bore + depth)
    } else {
        (0.5 * major, 0.5 * major - depth)
    };
    if !(root_radius > 0.0 && crest_radius > 0.0) {
        return Err(BrepError::invalid("the pitch is too large for the diameter of the thread"));
    }
    let slope = if internal { -PIPE_SLOPE } else { PIPE_SLOPE };
    let taper = matches!(form, Form::PipeTaper | Form::Npt).then_some(Taper { slope, crest_radius });
    Ok((Section { root_radius, root_width, flanks }, taper))
}

/// The chamfered end of ISO 4753 for a shaft: 45° down to the minor diameter `d₃` of ISO 724. Only metric threads have one.
pub fn chamfered_end(form: Form, pitch: f64) -> Result<Tip> {
    if form != Form::Metric {
        return Err(BrepError::invalid("ISO 4753's chamfered end is for ISO metric threads; give the depth of the chamfer for others"));
    }
    if !(pitch.is_finite() && pitch > 0.0) {
        return Err(BrepError::invalid("a thread needs a pitch greater than zero"));
    }
    Ok(Tip { depth: 17.0 / 24.0 * 0.75f64.sqrt() * pitch, angle: FRAC_PI_4 })
}
