// SPDX-License-Identifier: MIT OR Apache-2.0
//! Slots, chamfers and bores: the 2D milling operations that are not an outline walk.

use std::f64::consts::PI;

use crate::offset;
use crate::ops::{Side, pocket};
use crate::{CamError, Cut, P, Tool, Toolpath, invalid};

fn point_ok(p: P) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[0].abs() < 1e7 && p[1].abs() < 1e7
}

/// Cuts a straight slot between two centre points, `width` wide, in as many depth passes as `cut`
/// needs. A slot as wide as the tool is one line (back and forth, a pass at each depth); a wider
/// one is a rounded-end pocket cleared in rings.
pub fn slot(tool: &Tool, cut: &Cut, from: P, to: P, width: f64) -> Result<Toolpath, CamError> {
    tool.check()?;
    cut.check()?;
    if !(point_ok(from) && point_ok(to)) {
        return Err(invalid("A slot end is not a usable number."));
    }
    let length = (to[0] - from[0]).hypot(to[1] - from[1]);
    if length < 1e-6 {
        return Err(invalid("The slot has no length: give two different end points."));
    }
    if !(width.is_finite() && width > 0.0 && width <= 1000.0) {
        return Err(invalid("The slot's width must be a positive number."));
    }
    if width < tool.diameter * (1.0 - 1e-9) {
        return Err(CamError::Unsupported("The slot is narrower than the tool.".to_string()));
    }
    if width <= tool.diameter * 1.0001 {
        let mut tp = Toolpath::default();
        tp.rapid([from[0], from[1], cut.safe_z]);
        let mut here = from;
        for (i, z) in cut.levels().into_iter().enumerate() {
            let there = if i % 2 == 0 { to } else { from };
            tp.feed([here[0], here[1], z], tool.plunge_feed);
            tp.feed([there[0], there[1], z], tool.feed);
            here = there;
        }
        tp.rapid([here[0], here[1], cut.safe_z]);
        return Ok(tp);
    }
    // The outline: two parallel walls and a half circle at each end.
    let (ux, uy) = ((to[0] - from[0]) / length, (to[1] - from[1]) / length);
    let r = width / 2.0;
    let base = uy.atan2(ux);
    let steps = 24;
    let mut outline: Vec<P> = Vec::with_capacity(2 * steps + 2);
    for k in 0..=steps {
        let a = base - PI / 2.0 + PI * k as f64 / steps as f64;
        outline.push([to[0] + r * a.cos(), to[1] + r * a.sin()]);
    }
    for k in 0..=steps {
        let a = base + PI / 2.0 + PI * k as f64 / steps as f64;
        outline.push([from[0] + r * a.cos(), from[1] + r * a.sin()]);
    }
    pocket(tool, cut, &outline, &[])
}

/// Breaks the edge of an outline with a V cutter. `angle` is the cutter's included angle in
/// degrees (90 for the usual one), `tip` the diameter of its flat tip (0 for a sharp point) and
/// `tool.diameter` its widest diameter. `width` is how far the chamfer reaches across the top
/// face; the cut goes in one pass `width / tan(angle / 2)` deep, which is also the chamfer's
/// depth down the wall. `Side::Outside` runs round a part's edge, `Side::Inside` round a hole's.
pub fn chamfer(tool: &Tool, safe_z: f64, outline: &[P], side: Side, width: f64, angle: f64, tip: f64) -> Result<Toolpath, CamError> {
    tool.check()?;
    if !(safe_z.is_finite() && safe_z > 0.0 && safe_z <= crate::MAX_HEIGHT) {
        return Err(invalid("The safe height must be a positive number of at most 10000 mm."));
    }
    if side == Side::On {
        return Err(CamError::Unsupported("A chamfer runs on the \"inside\" or the \"outside\" of an outline.".to_string()));
    }
    if !(width.is_finite() && width > 0.0 && width <= 100.0) {
        return Err(invalid("The chamfer's width must be a positive number."));
    }
    if !(angle.is_finite() && angle > 0.0 && angle < 180.0) {
        return Err(invalid("The cutter's angle must be between 0 and 180 degrees."));
    }
    if !(tip.is_finite() && tip >= 0.0 && tip < tool.diameter) {
        return Err(invalid("The cutter's flat tip must be at least 0 and narrower than the cutter."));
    }
    let tan_half = (angle.to_radians() / 2.0).tan();
    let depth = width / tan_half;
    if !(depth.is_finite() && depth > 1e-6 && depth <= 1000.0) {
        return Err(invalid("The chamfer would be too deep or too shallow for this angle."));
    }
    // The cone is `tip / 2 + width` wide at the stock top; it must fit the cutter.
    if tip + 2.0 * width > tool.diameter * (1.0 + 1e-9) {
        return Err(CamError::Unsupported("The cutter is too small for this chamfer width: its body would have to be wider.".to_string()));
    }
    crate::ops::check_outline(outline)?;
    let c = tip / 2.0;
    let chains = if c < 1e-9 {
        vec![offset::Chain { points: crate::ops::ccw(outline), closed: true }]
    } else if side == Side::Inside {
        offset::offset(&[crate::ops::ccw(outline)], c, true)?
    } else {
        offset::offset(&[crate::ops::cw(outline)], c, false)?
    };
    if chains.is_empty() {
        return Err(CamError::Unsupported("The cutter does not fit: no path is left once its tip is allowed for.".to_string()));
    }
    let mut tp = Toolpath::default();
    for ch in &chains {
        crate::ops::run_chain(&mut tp, ch, -depth, tool, safe_z);
    }
    Ok(tp)
}

/// Mills a round hole wider than the tool by spiralling down in helical arcs, then one flat turn
/// at the bottom. One ring is cut, so the hole must be wider than the tool and at most twice as
/// wide (a wider one leaves a core: use a pocket). The step down is the depth of one full turn.
pub fn bore(tool: &Tool, cut: &Cut, center: P, diameter: f64) -> Result<Toolpath, CamError> {
    tool.check()?;
    cut.check()?;
    if !point_ok(center) {
        return Err(invalid("The hole's centre is not a usable number."));
    }
    if !(diameter.is_finite() && diameter > 0.0 && diameter <= 1000.0) {
        return Err(invalid("The hole's diameter must be a positive number."));
    }
    if diameter <= tool.diameter * (1.0 + 1e-6) {
        return Err(CamError::Unsupported("A hole that is not wider than the tool is drilled, not bored.".to_string()));
    }
    if diameter > tool.diameter * 2.0 * (1.0 + 1e-9) {
        return Err(CamError::Unsupported("The hole is over twice the tool's diameter and would leave a core: cut it as a pocket.".to_string()));
    }
    let rc = (diameter - tool.diameter) / 2.0;
    let turns = (cut.depth / cut.step_down).ceil().max(1.0) as usize;
    let halves = turns * 2;
    let start = [center[0] + rc, center[1]];
    let opposite = [center[0] - rc, center[1]];
    let mut tp = Toolpath::default();
    tp.rapid([start[0], start[1], cut.safe_z]);
    tp.feed([start[0], start[1], 0.0], tool.plunge_feed);
    for k in 1..=halves {
        let z = -cut.depth * k as f64 / halves as f64;
        let to = if k % 2 == 1 { opposite } else { start };
        tp.arc([to[0], to[1], z], center, true, tool.feed);
    }
    // One flat turn at the full depth takes off the last of the ramp.
    tp.arc([opposite[0], opposite[1], -cut.depth], center, true, tool.feed);
    tp.arc([start[0], start[1], -cut.depth], center, true, tool.feed);
    tp.feed([center[0], center[1], -cut.depth], tool.feed);
    tp.rapid([center[0], center[1], cut.safe_z]);
    Ok(tp)
}
