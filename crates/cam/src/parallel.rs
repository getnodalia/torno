// SPDX-License-Identifier: MIT OR Apache-2.0
//! Milling a surface of any shape with passes side by side: the tool goes to and fro over the part,
//! rising and falling with it.

use crate::drop::{Drop, round_rise};
use crate::{CamError, Cut, MAX_MOVES, P, Surface, Tool, Toolpath, check_moves, invalid};

/// How far the straight moves may stray from the path that touches the surface, mm.
pub(crate) const TOLERANCE: f64 = 0.005;
/// A cutter whose edge is rounded by less than this, mm, is let down closer together on slopes.
const SHARP: f64 = 0.5;
/// Most places the cutter is let down at.
const MAX_DROPS: usize = 20_000_000;

/// How the passes go over the part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Parallel {
    /// Which way the passes go, degrees round from x.
    pub direction: f64,
    /// Material to leave all over the part, mm.
    pub leave: f64,
    /// Where the tool's axis may go, `[min_x, min_y, max_x, max_y]`; without it, over all the part.
    pub area: Option<[f64; 4]>,
}

/// The height of the ridges between passes `pitch` apart on a level floor, mm.
pub fn scallop(tool: &Tool, pitch: f64) -> f64 {
    let height = round_rise(tool.diameter / 2.0, tool.corner, pitch / 2.0);
    if height.is_finite() { height } else { 0.0 }
}

/// Mills `part` (its coordinates the program's, the stock's top at `z = 0`) from above, down to
/// `cut.depth` where nothing of it stands, in steps of `cut.step_down`: each goes only where the
/// one before did not reach the part. Given up with [`CamError::Stopped`] soon after `wanted` says no.
pub fn parallel(tool: &Tool, cut: &Cut, how: &Parallel, part: &Surface, wanted: &dyn Fn() -> bool) -> Result<Toolpath, CamError> {
    tool.check()?;
    cut.check()?;
    let radius = tool.diameter / 2.0;
    if !(how.leave >= 0.0 && how.leave <= 100.0) {
        return Err(invalid("The material to leave must be between 0 and 100 mm."));
    }
    if !(how.direction.is_finite() && how.direction.abs() <= 360.0) {
        return Err(invalid("The direction of the passes is an angle of at most 360 degrees."));
    }
    // A cutter larger all round by what is to be left rests that much further out: its tip is then
    // that much lower than the tool's.
    let drop = Drop::new(part, radius + how.leave, tool.corner.min(radius) + how.leave, wanted)?;
    if drop.high[2] + how.leave > cut.safe_z {
        return Err(CamError::Unsupported("The part stands higher than the tool travels; raise the safe height.".to_string()));
    }
    let area = how.area.unwrap_or([drop.low[0], drop.low[1], drop.high[0], drop.high[1]]);
    if area.iter().any(|v| !(v.is_finite() && v.abs() < 1e7)) || area[0] >= area[2] || area[1] >= area[3] {
        return Err(invalid("The area to mill needs its lower corner first, and some size."));
    }
    let floor = -cut.depth;
    let mut walk = Walk { drop: &drop, floor, leave: how.leave, wanted, drops: 0 };
    let line = walk.over(&lines(area, how.direction, tool.diameter * cut.stepover)?, radius)?;

    let mut tp = Toolpath::default();
    let mut above = 0.0;
    for level in cut.levels() {
        for run in clipped(&line, above, level) {
            let Some(first) = run.first() else { continue };
            check_moves((tp.moves.len() + run.len()) as f64 + 3.0)?;
            tp.rapid([first[0], first[1], cut.safe_z]);
            tp.feed(*first, tool.plunge_feed);
            let mut at = *first;
            for p in run.iter().skip(1) {
                let along = (p[0] - at[0]).hypot(p[1] - at[1]);
                // Down a wall the tool cuts with its end, as in a plunge.
                tp.feed(*p, if at[2] - p[2] > along { tool.plunge_feed } else { tool.feed });
                at = *p;
            }
            tp.rapid([at[0], at[1], cut.safe_z]);
        }
        above = level;
        if !wanted() {
            return Err(CamError::Stopped);
        }
    }
    if tp.moves.is_empty() {
        return Err(CamError::Unsupported("There is nothing to mill there: the part is as high as the stock.".to_string()));
    }
    Ok(tp)
}

/// The corners of a zigzag over `area`: lines at most `pitch` apart, the first and the last on its edges.
fn lines(area: [f64; 4], direction: f64, pitch: f64) -> Result<Vec<P>, CamError> {
    let (sin, cos) = direction.to_radians().sin_cos();
    let corners = [[area[0], area[1]], [area[2], area[1]], [area[2], area[3]], [area[0], area[3]]];
    let across = |p: P| p[1] * cos - p[0] * sin;
    let (lo, hi) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(across(*p)), hi.max(across(*p))));
    let count = ((hi - lo) / pitch - 1e-9).ceil().max(1.0);
    check_moves(2.0 * count)?;
    let mut out = Vec::with_capacity(2 * count as usize + 2);
    for n in 0..=count as usize {
        let v = lo + (hi - lo) * n as f64 / count;
        // The stretch of this line within the area; at a corner it may be no more than a point.
        let base = [-sin * v, cos * v];
        let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
        for (k, way) in [cos, sin].into_iter().enumerate() {
            if way.abs() > 1e-9 {
                let ends = [(area[k] - base[k]) / way, (area[k + 2] - base[k]) / way];
                from = from.max(ends[0].min(ends[1]));
                to = to.min(ends[0].max(ends[1]));
            }
        }
        if from > to {
            // Rounding, at a corner.
            (from, to) = ((from + to) / 2.0, (from + to) / 2.0);
        }
        if n % 2 == 1 {
            std::mem::swap(&mut from, &mut to);
        }
        let keep = |v: f64, k: usize| v.clamp(area[k], area[k + 2]);
        out.extend([from, to].map(|t| [keep(base[0] + cos * t, 0), keep(base[1] + sin * t, 1)]));
    }
    Ok(out)
}

/// Lets the cutter down along a path.
struct Walk<'a> {
    drop: &'a Drop,
    floor: f64,
    leave: f64,
    wanted: &'a dyn Fn() -> bool,
    drops: usize,
}

impl Walk<'_> {
    fn down(&mut self, p: P) -> Result<[f64; 3], CamError> {
        self.drops += 1;
        if self.drops > MAX_DROPS {
            return Err(CamError::TooLarge("The passes would take too long to work out; raise the stepover or mill a smaller area.".to_string()));
        }
        if self.drops.is_multiple_of(4096) && !(self.wanted)() {
            return Err(CamError::Stopped);
        }
        let z = self.drop.at(p).map_or(self.floor, |z| (z + self.leave).max(self.floor));
        Ok([p[0], p[1], z])
    }

    /// The tool's tip along the corners given, on the surface all the way.
    fn over(&mut self, corners: &[P], radius: f64) -> Result<Vec<[f64; 3]>, CamError> {
        // What the cutter passes over between two places this far apart reaches no more than the
        // tolerance into its side.
        let step = (8.0 * radius * TOLERANCE).sqrt();
        let mut out: Vec<[f64; 3]> = Vec::new();
        for pair in corners.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len < 1e-9 {
                continue;
            }
            let n = (len / step).ceil().max(1.0);
            if n > MAX_DROPS as f64 {
                return Err(CamError::TooLarge("The passes would take too long to work out; mill a smaller area.".to_string()));
            }
            let place = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            // Along the line: how far, and how high.
            let mut line = vec![(0.0, self.down(a)?[2])];
            for i in 1..=n as usize {
                let t = i as f64 / n;
                let z = self.down(place(t))?[2];
                self.between(&place, len, t, z, &mut line)?;
            }
            thinned(&line, len, |t, z| {
                let p = place(t);
                out.push([p[0], p[1], z]);
            });
            if out.len() > MAX_MOVES {
                check_moves(out.len() as f64)?;
            }
        }
        Ok(out)
    }

    /// Adds the way from the last place of `line` to `t`, with places between while a straight
    /// move would stray from the surface.
    fn between(&mut self, place: &dyn Fn(f64) -> P, len: f64, t: f64, z: f64, line: &mut Vec<(f64, f64)>) -> Result<(), CamError> {
        let mut todo = vec![(t, z)];
        while let Some((t, z)) = todo.pop() {
            let Some(&(t0, z0)) = line.last() else { return Ok(()) };
            let mid = (t0 + t) / 2.0;
            if (t - t0) * len > TOLERANCE {
                let m = self.down(place(mid))?[2];
                let mut strays = (m - (z0 + z) / 2.0).abs() > TOLERANCE;
                // Something sharp to one side of the middle may leave the middle where it was. A sharp
                // edge going down a slope is held up by a point for no longer than it takes to pass it.
                let (run, fall) = ((t - t0) * len, (z - z0).abs());
                let sharp = self.drop.corner < SHARP;
                let n = if sharp { (run * fall / run.hypot(fall) / (2.0 * TOLERANCE)).ceil().max(4.0) } else { 4.0 };
                for i in (1..n as usize).filter(|i| 2 * i != n as usize) {
                    if strays {
                        break;
                    }
                    let part = i as f64 / n;
                    strays = (self.down(place(t0 + (t - t0) * part))?[2] - (z0 + (z - z0) * part)).abs() > TOLERANCE;
                }
                if strays {
                    todo.push((t, z));
                    todo.push((mid, m));
                    continue;
                }
            } else if (z - z0).abs() > TOLERANCE {
                // A wall: straight up or down on the side where the tool is clear of it.
                line.push(if z > z0 { (t0, z) } else { (t, z0) });
            }
            line.push((t, z));
        }
        Ok(())
    }
}

/// Gives the places of a line that straight moves need to stay within the tolerance of all of them.
fn thinned(line: &[(f64, f64)], len: f64, mut give: impl FnMut(f64, f64)) {
    let mut rest = line;
    while let Some((&(t0, z0), after)) = rest.split_first() {
        give(t0, z0);
        // The slopes that pass near enough to every place so far.
        let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut last = 0;
        for (n, (t, z)) in after.iter().enumerate() {
            let along = (t - t0) * len;
            if along <= 0.0 {
                // Straight up or down.
                last = if n == 0 { 1 } else { last };
                break;
            }
            let slope = (z - z0) / along;
            if slope >= low && slope <= high {
                last = n + 1;
            } else if n > 0 {
                break;
            }
            low = low.max((z - TOLERANCE - z0) / along);
            high = high.min((z + TOLERANCE - z0) / along);
        }
        if last == 0 {
            return;
        }
        rest = rest.get(last..).unwrap_or(&[]);
    }
}

/// The stretches of `line` that lie under `above`, brought up to `level` where they go under it.
fn clipped(line: &[[f64; 3]], above: f64, level: f64) -> Vec<Vec<[f64; 3]>> {
    // What is that near the height before is already cut.
    let above = above - TOLERANCE;
    let cross = |a: [f64; 3], b: [f64; 3], z: f64| {
        let t = (z - a[2]) / (b[2] - a[2]);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, z]
    };
    let mut runs: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut run: Vec<[f64; 3]> = Vec::new();
    let put = |run: &mut Vec<[f64; 3]>, p: [f64; 3]| {
        let p = [p[0], p[1], p[2].max(level)];
        // Along the level only the ends of a straight stretch are needed.
        if let [.., a, b] = run.as_slice() {
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - b[0], p[1] - b[1]]);
            let on = a[2] == b[2] && b[2] == p[2];
            if on && (u[0] * v[1] - u[1] * v[0]).abs() < 1e-9 && u[0] * v[0] + u[1] * v[1] >= 0.0 {
                run.pop();
            }
        }
        if run.last() != Some(&p) {
            run.push(p);
        }
    };
    if let Some(p) = line.first().filter(|p| p[2] < above) {
        put(&mut run, *p);
    }
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        // Where the way passes each height, in the order it does.
        let mut heights = [above, level];
        if b[2] > a[2] {
            heights.reverse();
        }
        for z in heights {
            if (a[2] < z) != (b[2] < z) {
                let p = cross(a, b, z);
                put(&mut run, p);
                if z == above && b[2] >= z {
                    runs.push(std::mem::take(&mut run));
                }
            }
        }
        if b[2] < above {
            put(&mut run, b);
        }
    }
    runs.push(run);
    runs.retain(|r| !r.is_empty());
    runs
}

#[cfg(test)]
#[path = "parallel_tests.rs"]
mod tests;
