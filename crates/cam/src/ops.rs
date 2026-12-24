// SPDX-License-Identifier: MIT OR Apache-2.0
//! The operations: facing, contour, pocket and drill.

use crate::offset::{self, Chain, area};
use crate::{CamError, Cut, CycleKind, Move, P, Tool, Toolpath, check_moves, invalid};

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

/// How a closed path goes down to its depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    /// Straight down at its start point, at the plunge feed.
    Plunge,
    /// Down along the path itself at this angle to the horizontal, in degrees, round and round the
    /// path as often as it takes; the plunge feed is used on the way down.
    Ramp(f64),
}

/// Smallest and largest ramp angle accepted, degrees.
pub const RAMP_RANGE: (f64, f64) = (0.5, 45.0);
/// Most laps a ramp may take round one path.
const MAX_RAMP_LAPS: f64 = 100.0;

impl Entry {
    pub(crate) fn check(&self) -> Result<(), CamError> {
        match self {
            Entry::Plunge => Ok(()),
            Entry::Ramp(a) if a.is_finite() && *a >= RAMP_RANGE.0 && *a <= RAMP_RANGE.1 => Ok(()),
            Entry::Ramp(_) => Err(CamError::Unsupported(format!("The ramp angle must be between {} and {} degrees.", RAMP_RANGE.0, RAMP_RANGE.1))),
        }
    }
}

/// Cuts one chain at `z`: plunge from the safe height, follow it, retract.
pub(crate) fn run_chain(tp: &mut Toolpath, c: &Chain, z: f64, tool: &Tool, safe_z: f64) {
    run_chain_from(tp, c, 0.0, z, tool, safe_z, Entry::Plunge);
}

/// Cuts one chain at `z`, going down from `from` (the stock top, or the depth of the pass before,
/// where the tool has already cut this same path) as `entry` says, then retracts.
pub(crate) fn run_chain_from(tp: &mut Toolpath, c: &Chain, from: f64, z: f64, tool: &Tool, safe_z: f64, entry: Entry) {
    if let Entry::Ramp(angle) = entry {
        // A closed path is ramped round and round; an open one (the line a narrow pocket ends in)
        // is walked out and back (so is a closed path of two points), which is a closed path of its own.
        let cycle: Vec<P> = match (c.closed, c.points.len()) {
            (true, n) if n >= 3 => c.points.clone(),
            (_, n) if n >= 2 => c.points.iter().chain(c.points[1..n - 1].iter().rev()).copied().collect(),
            _ => Vec::new(),
        };
        if cycle.len() >= 2 && ramp_chain(tp, &cycle, from, z, tool, safe_z, angle) {
            return;
        }
    }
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

/// The ramped entry: down to `from` at the path's start, then along the path (round and round) at
/// `angle` until `z`, then once round the whole path at `z`. False, with nothing written, when
/// the path is too short to ramp along (the caller plunges instead). `cycle` is a closed path.
fn ramp_chain(tp: &mut Toolpath, cycle: &[P], from: f64, z: f64, tool: &Tool, safe_z: f64, angle: f64) -> bool {
    let n = cycle.len();
    let seg = |i: usize| -> (P, P, f64) {
        let (a, b) = (cycle[i % n], cycle[(i + 1) % n]);
        (a, b, (b[0] - a[0]).hypot(b[1] - a[1]))
    };
    let perimeter: f64 = (0..n).map(|i| seg(i).2).sum();
    let drop = from - z;
    let need = drop / angle.to_radians().tan();
    if !(perimeter.is_finite() && perimeter > 1e-9 && need.is_finite()) || need > perimeter * MAX_RAMP_LAPS {
        return false;
    }
    let first = cycle[0];
    tp.rapid([first[0], first[1], safe_z]);
    tp.feed([first[0], first[1], from], tool.plunge_feed);
    let (mut walked, mut i) = (0.0, 0usize);
    // The point where the ramp reaches `z`, and the segment index it lies on.
    let end = loop {
        let (a, b, len) = seg(i);
        if walked + len >= need - 1e-12 {
            let t = if len > 1e-12 { ((need - walked) / len).clamp(0.0, 1.0) } else { 1.0 };
            break ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], i);
        }
        walked += len;
        tp.feed([b[0], b[1], from - drop * walked / need], tool.plunge_feed);
        i += 1;
    };
    tp.feed([end.0[0], end.0[1], z], tool.plunge_feed);
    // The rest of this segment and a whole lap at the final depth, ending where it began.
    let k = end.1;
    for j in 1..=n {
        let b = cycle[(k + j) % n];
        tp.feed([b[0], b[1], z], tool.feed);
    }
    tp.feed([end.0[0], end.0[1], z], tool.feed);
    tp.rapid([end.0[0], end.0[1], safe_z]);
    true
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
    let levels = cut.levels();
    check_moves(lines as f64 * levels.len() as f64 * 4.0)?;
    let mut tp = Toolpath::default();
    for z in levels {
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
    contour_with(tool, cut, outline, side, Entry::Plunge)
}

/// [`contour`] going down as `entry` says.
pub fn contour_with(tool: &Tool, cut: &Cut, outline: &[P], side: Side, entry: Entry) -> Result<Toolpath, CamError> {
    entry.check()?;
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
    let mut from = 0.0;
    for z in cut.levels() {
        for c in &chains {
            run_chain_from(&mut tp, c, from, z, tool, cut.safe_z, entry);
            // A ramp's laps are only known once written; one path adds a bounded number.
            check_moves(tp.moves.len() as f64)?;
        }
        from = z;
    }
    Ok(tp)
}

/// Clears the inside of `outline` less the `islands`, in concentric rings from the wall inward.
pub fn pocket(tool: &Tool, cut: &Cut, outline: &[P], islands: &[Vec<P>]) -> Result<Toolpath, CamError> {
    pocket_with(tool, cut, outline, islands, Entry::Plunge)
}

/// [`pocket`] going down as `entry` says: every ring goes down on its own path, so a ramp never
/// leaves the area the ring cuts.
pub fn pocket_with(tool: &Tool, cut: &Cut, outline: &[P], islands: &[Vec<P>], entry: Entry) -> Result<Toolpath, CamError> {
    pocket_within(tool, cut, outline, islands, entry, offset::MAX_WORK)
}

/// [`pocket_with`] with the segment comparisons its rings may take between them.
pub(crate) fn pocket_within(tool: &Tool, cut: &Cut, outline: &[P], islands: &[Vec<P>], entry: Entry, mut work: f64) -> Result<Toolpath, CamError> {
    entry.check()?;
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
    in_rings(tool, cut, entry, |further| offset::offset_within(&loops, r + further, true, &mut work))
}

/// Cuts the rings that `at` gives for how much further in than the first each one is, a stepover
/// apart, until there are none left.
pub(crate) fn in_rings(tool: &Tool, cut: &Cut, entry: Entry, mut at: impl FnMut(f64) -> Result<Vec<Chain>, CamError>) -> Result<Toolpath, CamError> {
    let pitch = tool.diameter * cut.stepover;
    let mut rings: Vec<Chain> = Vec::new();
    let mut k = 0usize;
    loop {
        let found = at(pitch * k as f64)?;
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
    let mut from = 0.0;
    for z in cut.levels() {
        for c in &rings {
            run_chain_from(&mut tp, c, from, z, tool, cut.safe_z, entry);
            // A ramp's laps are only known once written; one path adds a bounded number.
            check_moves(tp.moves.len() as f64)?;
        }
        from = z;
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
    // Per peck: the feed down, the way out and the way back in.
    check_moves(points.len() as f64 * drill_cut.levels().len() as f64 * 3.0)?;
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
        tp.moves.push(Move::Cycle { kind: CycleKind::Drill, at: *p, retract: cut.safe_z, bottom: -cut.depth, pecks, feed: tool.plunge_feed });
    }
    Ok(tp)
}

/// Largest and smallest thread pitch a tap may have, mm.
pub const PITCH_RANGE: (f64, f64) = (0.05, 10.0);

fn cycle_each(kind: CycleKind, cut: &Cut, points: &[P], feed: f64) -> Toolpath {
    let mut tp = Toolpath::default();
    for p in points {
        tp.moves.push(Move::Cycle { kind, at: *p, retract: cut.safe_z, bottom: -cut.depth, pecks: 1, feed });
    }
    tp
}

/// Taps each point, one G84 cycle per hole: down to the depth and back out at the feed that
/// matches the thread, `pitch` times the spindle speed. The tool's diameter is the thread's
/// nominal one; its feeds are not used. The control must be able to tap rigidly: nothing here
/// has run on one.
pub fn tap(tool: &Tool, cut: &Cut, points: &[P], pitch: f64) -> Result<Toolpath, CamError> {
    let tap_cut = drill_check(tool, cut, points, cut.depth)?;
    if !(pitch.is_finite() && (PITCH_RANGE.0..=PITCH_RANGE.1).contains(&pitch)) {
        return Err(invalid("The thread pitch must be between 0.05 and 10 mm."));
    }
    if pitch >= tool.diameter {
        return Err(CamError::Unsupported("The pitch is not smaller than the tap's diameter.".to_string()));
    }
    let feed = pitch * tool.spindle_rpm;
    if !(feed.is_finite() && feed > 0.0 && feed <= 100_000.0) {
        return Err(CamError::Unsupported("The pitch times the spindle speed is not a usable feed.".to_string()));
    }
    Ok(cycle_each(CycleKind::Tap, &tap_cut, points, feed))
}

/// Bores each point with one G85 cycle: in at the tool's plunge feed and out at the same feed,
/// for a hole that already exists. The tool's diameter is the bar's cutting diameter.
pub fn bore_cycles(tool: &Tool, cut: &Cut, points: &[P]) -> Result<Toolpath, CamError> {
    let bore_cut = drill_check(tool, cut, points, cut.depth)?;
    Ok(cycle_each(CycleKind::Bore, &bore_cut, points, tool.plunge_feed))
}
