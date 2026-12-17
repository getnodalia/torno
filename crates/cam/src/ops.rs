// SPDX-License-Identifier: MIT OR Apache-2.0
//! The operations: facing, contour, pocket and drill.

use crate::offset::{self, Chain, area};
use crate::{CamError, Cut, Move, P, Tool, Toolpath, invalid};

/// Most outline points accepted.
const MAX_POINTS: usize = 2000;
/// Most drill points accepted.
const MAX_HOLES: usize = 10_000;

/// Which side of the outline the tool runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Cut the outline from inside: the tool stays within it (a hole's wall).
    Inside,
    /// Cut round the outside, as when cutting a part out.
    Outside,
    /// The tool's centre follows the outline.
    On,
}

pub(crate) fn check_outline(pts: &[P]) -> Result<(), CamError> {
    if pts.len() < 3 {
        return Err(invalid("An outline needs at least three points."));
    }
    if pts.len() > MAX_POINTS {
        return Err(CamError::TooLarge(format!("An outline may have at most {MAX_POINTS} points.")));
    }
    if pts.iter().any(|p| !(p[0].is_finite() && p[1].is_finite() && p[0].abs() < 1e7 && p[1].abs() < 1e7)) {
        return Err(invalid("An outline point is not a usable number."));
    }
    if area(pts).abs() < 1e-9 {
        return Err(invalid("The outline has no area."));
    }
    Ok(())
}

/// Counter-clockwise copy of an outline.
pub(crate) fn ccw(pts: &[P]) -> Vec<P> {
    let mut v = pts.to_vec();
    if area(&v) < 0.0 {
        v.reverse();
    }
    v
}

/// Clockwise copy of an outline.
pub(crate) fn cw(pts: &[P]) -> Vec<P> {
    let mut v = ccw(pts);
    v.reverse();
    v
}

/// Cuts one chain at `z`: plunge from the safe height, follow it, retract.
pub(crate) fn run_chain(tp: &mut Toolpath, c: &Chain, z: f64, tool: &Tool, safe_z: f64) {
    let Some(first) = c.points.first() else { return };
    tp.rapid([first[0], first[1], safe_z]);
    tp.feed([first[0], first[1], z], tool.plunge_feed);
    for p in c.points.iter().skip(1) {
        tp.feed([p[0], p[1], z], tool.feed);
    }
    if c.closed {
        tp.feed([first[0], first[1], z], tool.feed);
    }
    if let Some(last) = tp.moves.last().map(|m| m.end()) {
        tp.rapid([last[0], last[1], safe_z]);
    }
}

/// Mills the top of the stock flat: zigzag lines over the rectangle `[min_x, min_y, max_x, max_y]`.
pub fn facing(tool: &Tool, cut: &Cut, rect: [f64; 4]) -> Result<Toolpath, CamError> {
    tool.check()?;
    cut.check()?;
    if rect.iter().any(|v| !v.is_finite() || v.abs() > 1e7) || rect[2] <= rect[0] || rect[3] <= rect[1] {
        return Err(invalid("The facing rectangle must have a positive width and height."));
    }
    let r = tool.diameter / 2.0;
    let pitch = tool.diameter * cut.stepover;
    // Centre lines cover the rectangle; the tool overruns each end by its radius.
    let (y0, y1) = (rect[1] + r.min((rect[3] - rect[1]) / 2.0), rect[3] - r.min((rect[3] - rect[1]) / 2.0));
    let lines = (((y1 - y0) / pitch).ceil() as usize).saturating_add(1);
    if lines > 100_000 {
        return Err(CamError::TooLarge("The facing would take over 100000 lines.".to_string()));
    }
    let mut tp = Toolpath::default();
    for z in cut.levels() {
        let mut left_to_right = true;
        for k in 0..lines {
            let t = if lines > 1 { k as f64 / (lines - 1) as f64 } else { 0.0 };
            let y = y0 + (y1 - y0) * t;
            let (xa, xb) = (rect[0] - r, rect[2] + r);
            let (from, to) = if left_to_right { (xa, xb) } else { (xb, xa) };
            tp.rapid([from, y, cut.safe_z]);
            tp.feed([from, y, z], tool.plunge_feed);
            tp.feed([to, y, z], tool.feed);
            tp.rapid([to, y, cut.safe_z]);
            left_to_right = !left_to_right;
        }
    }
    Ok(tp)
}

/// Cuts along an outline, in as many depth passes as `cut` needs.
pub fn contour(tool: &Tool, cut: &Cut, outline: &[P], side: Side) -> Result<Toolpath, CamError> {
    tool.check()?;
    cut.check()?;
    check_outline(outline)?;
    let r = tool.diameter / 2.0;
    let chains = match side {
        Side::On => vec![Chain { points: ccw(outline), closed: true }],
        Side::Inside => offset::offset(&[ccw(outline)], r, true)?,
        Side::Outside => offset::offset(&[cw(outline)], r, false)?,
    };
    if chains.is_empty() {
        return Err(CamError::Unsupported("The tool does not fit: no path is left once its radius is allowed for.".to_string()));
    }
    let mut tp = Toolpath::default();
    for z in cut.levels() {
        for c in &chains {
            run_chain(&mut tp, c, z, tool, cut.safe_z);
        }
    }
    Ok(tp)
}

/// Clears the inside of `outline` less the `islands`, in concentric rings from the wall inward.
pub fn pocket(tool: &Tool, cut: &Cut, outline: &[P], islands: &[Vec<P>]) -> Result<Toolpath, CamError> {
    tool.check()?;
    cut.check()?;
    check_outline(outline)?;
    for i in islands {
        check_outline(i)?;
    }
    if islands.len() > 200 {
        return Err(CamError::TooLarge("A pocket may have at most 200 islands.".to_string()));
    }
    let mut loops = vec![ccw(outline)];
    loops.extend(islands.iter().map(|i| cw(i)));
    let r = tool.diameter / 2.0;
    let pitch = tool.diameter * cut.stepover;
    let mut rings: Vec<Chain> = Vec::new();
    let mut k = 0usize;
    loop {
        let found = offset::offset(&loops, r + pitch * k as f64, true)?;
        if found.is_empty() {
            break;
        }
        rings.extend(found);
        k += 1;
        if k > 5000 {
            return Err(CamError::TooLarge("The pocket would take over 5000 rings.".to_string()));
        }
    }
    if rings.is_empty() {
        return Err(CamError::Unsupported("The tool does not fit: the pocket is narrower than the tool.".to_string()));
    }
    let mut tp = Toolpath::default();
    for z in cut.levels() {
        for c in &rings {
            run_chain(&mut tp, c, z, tool, cut.safe_z);
        }
    }
    Ok(tp)
}

/// What a drilling call must satisfy, and the cut that spaces its pecks.
fn drill_check(tool: &Tool, cut: &Cut, points: &[P], peck: f64) -> Result<Cut, CamError> {
    tool.check()?;
    let drill_cut = Cut { stepover: 0.5, step_down: peck, ..*cut };
    drill_cut.check()?;
    if points.is_empty() || points.len() > MAX_HOLES {
        return Err(invalid("Give between 1 and 10000 hole positions."));
    }
    if points.iter().any(|p| !(p[0].is_finite() && p[1].is_finite() && p[0].abs() < 1e7 && p[1].abs() < 1e7)) {
        return Err(invalid("A hole position is not a usable number."));
    }
    Ok(drill_cut)
}

/// Drills each point with pecks of `peck` mm (the whole depth in one go when `peck >= depth`).
pub fn drill(tool: &Tool, cut: &Cut, points: &[P], peck: f64) -> Result<Toolpath, CamError> {
    let drill_cut = drill_check(tool, cut, points, peck)?;
    let mut tp = Toolpath::default();
    for p in points {
        tp.rapid([p[0], p[1], cut.safe_z]);
        for z in drill_cut.levels() {
            tp.feed([p[0], p[1], z], tool.plunge_feed);
            // Clear the chips: out to the top, then back down to just above the last depth.
            tp.rapid([p[0], p[1], cut.safe_z]);
            if z > -cut.depth + 1e-9 {
                tp.rapid([p[0], p[1], z + 0.5]);
            }
        }
    }
    Ok(tp)
}

/// The same holes as [`drill`], one canned cycle each (G81, or G83 when it pecks). Its
/// [`Toolpath::expanded`] moves are exactly those of [`drill`].
pub fn drill_cycles(tool: &Tool, cut: &Cut, points: &[P], peck: f64) -> Result<Toolpath, CamError> {
    let drill_cut = drill_check(tool, cut, points, peck)?;
    let pecks = u32::try_from(drill_cut.levels().len()).unwrap_or(u32::MAX).max(1);
    let mut tp = Toolpath::default();
    for p in points {
        tp.moves.push(Move::Cycle { at: *p, retract: cut.safe_z, bottom: -cut.depth, pecks, feed: tool.plunge_feed });
    }
    Ok(tp)
}
