// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pockets with open sides: a step, a floor open to the outside, the ground round a boss.
//!
//! The outline is only what has to be cleared. What stands ([`section`] reads it from a part) is
//! what the tool keeps its radius from, wherever it is, and past an edge where nothing stands the
//! tool runs on, so the floor is cleared right up to it.

use crate::offset::{self, area, inside, key};
use crate::ops::{ccw, check_outline, cw, in_rings};
use crate::{CamError, Cut, Entry, P, Surface, Tool, Toolpath, invalid};

/// How far short of leaving the outline the tool's edge stays where a side is open, at most, mm: a
/// ledge narrower than about this is not cut.
const HOLD: f64 = 0.1;
/// How far inside the furthest the centre may go the first ring runs, mm: over the offset's own tolerance.
const INSET: f64 = 0.01;
/// Most points that what stands may have.
const MAX_STANDING: usize = 50_000;

/// Clears all of `outline` that `standing` leaves free, in concentric rings from outside inward. The
/// tool keeps its radius from what stands, which may lie across the outline or outside it (a loop
/// wholly within another is a hollow in it; loops that cross stand together), and goes past the outline by up to its own radius
/// where nothing does.
pub fn open_pocket(tool: &Tool, cut: &Cut, outline: &[P], standing: &[Vec<P>], entry: Entry) -> Result<Toolpath, CamError> {
    entry.check()?;
    tool.check()?;
    cut.check()?;
    check_outline(outline)?;
    let r = tool.diameter / 2.0;
    let mut work = offset::MAX_WORK;

    // Any point nearer the outline than the radius reaches into it, unless something stands between.
    let past = r - HOLD.min(r / 10.0);
    let around = offset::offset_within(&[cw(outline)], past, false, &mut work)?;
    let reach: Vec<Vec<P>> = around.into_iter().filter(|c| c.closed).map(|c| c.points.into_iter().rev().collect()).collect();
    let walls = near(outline, standing, tool.diameter + 1.0)?;

    // A clockwise loop is something that stands, the other way round a hollow in it.
    let sides: Vec<i32> = walls.iter().map(|l| if area(l) < 0.0 { 1 } else { -1 }).collect();
    let stands = |p: P| walls.iter().zip(&sides).filter(|(l, _)| inside(std::slice::from_ref(l), p)).map(|(_, s)| s).sum::<i32>() > 0;
    let free = |p: P| inside(&reach, p) && !stands(p);
    in_rings(tool, cut, entry, |further| {
        let ends = reach.iter().map(|l| (l.as_slice(), INSET + further));
        let kept: Vec<(&[P], f64)> = ends.chain(walls.iter().map(|l| (l.as_slice(), r + further))).collect();
        offset::offset_each(&kept, &free, &mut work)
    })
}

/// The part of the loops of `standing` within `margin` of the box round `outline`, with free space on
/// their left. The edges this makes along that box are further from where the tool may go than it
/// ever keeps from a wall.
fn near(outline: &[P], standing: &[Vec<P>], margin: f64) -> Result<Vec<Vec<P>>, CamError> {
    if standing.iter().map(Vec::len).sum::<usize>() > MAX_STANDING {
        return Err(CamError::TooLarge(format!("What stands round the pocket has more than {MAX_STANDING} points.")));
    }
    if standing.iter().flatten().flatten().any(|v| !(v.abs() < 1e7)) {
        return Err(invalid("A point of what stands round the pocket is not a usable number."));
    }
    let [lo, hi] = reach_of(outline);
    let boxes: Vec<[P; 2]> = standing.iter().map(|l| reach_of(l)).collect();
    let mut out = Vec::new();
    for (n, l) in standing.iter().enumerate() {
        let Some([a, b]) = boxes.get(n) else { continue };
        if (0..2).any(|k| b[k] < lo[k] - margin || a[k] > hi[k] + margin) {
            continue;
        }
        let round_it = |(m, other): (usize, &Vec<P>)| {
            let round = boxes.get(m).is_some_and(|[c, d]| (0..2).all(|k| c[k] <= a[k] && d[k] >= b[k]));
            m != n && round && holds(other, l)
        };
        let hollow = standing.iter().enumerate().filter(|o| round_it(*o)).count() % 2 == 1;
        let mut l = if hollow { ccw(l) } else { cw(l) };
        for k in 0..2 {
            l = kept_side(&l, k, lo[k] - margin, 1.0);
            l = kept_side(&l, k, hi[k] + margin, -1.0);
        }
        if l.len() >= 3 && area(&l).abs() > 1e-9 {
            out.push(l);
        }
    }
    Ok(out)
}

/// Whether all of `inner` is within `outer`.
fn holds(outer: &Vec<P>, inner: &[P]) -> bool {
    let crosses = |(a, b): (&P, &P)| edges(outer).any(|(c, d)| offset::crossing(*a, *b, *c, *d).is_some());
    inner.iter().all(|p| inside(std::slice::from_ref(outer), *p)) && !edges(inner).any(crosses)
}

/// A loop's edges, each from one point to the next.
fn edges(l: &[P]) -> impl Iterator<Item = (&P, &P)> {
    l.iter().zip(l.iter().cycle().skip(1))
}

pub(crate) fn reach_of(l: &[P]) -> [P; 2] {
    let ends = |k: usize| l.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[k]), hi.max(p[k])));
    let (x, y) = (ends(0), ends(1));
    [[x.0, y.0], [x.1, y.1]]
}

/// What a loop has above `at` along axis `k`, or below it when `sign` is negative.
fn kept_side(l: &[P], k: usize, at: f64, sign: f64) -> Vec<P> {
    let over = |p: &P| (p[k] - at) * sign >= 0.0;
    let mut out = Vec::with_capacity(l.len() + 2);
    for (a, b) in edges(l) {
        if over(a) {
            out.push(*a);
        }
        if over(a) != over(b) {
            let t = (at - a[k]) / (b[k] - a[k]);
            let mut p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            p[k] = at;
            out.push(p);
        }
    }
    out
}

/// The outlines of the material of `part` just above height `z`; one within another is a hollow in it.
pub fn section(part: &Surface, z: f64) -> Result<Vec<Vec<P>>, CamError> {
    if !z.is_finite() || part.points.iter().flatten().any(|v| !v.is_finite()) {
        return Err(invalid("A point of the part is not a number."));
    }
    let mut pieces: Vec<(P, P)> = Vec::new();
    for triangle in part.triangles {
        let corner = |k: usize| part.points.get(triangle[k % 3] as usize).copied();
        // Where the surface goes up through the height and where it comes back down.
        let (mut up, mut down) = (None, None);
        for k in 0..3 {
            let (Some(a), Some(b)) = (corner(k), corner(k + 1)) else {
                return Err(invalid("A triangle of the part names a point it does not have."));
            };
            match (a[2] > z, b[2] > z) {
                (false, true) => up = Some(through(a, b, z)),
                (true, false) => down = Some(through(b, a, z)),
                _ => {}
            }
        }
        if let (Some(a), Some(b)) = (up, down)
            && key(a) != key(b)
        {
            pieces.push((a, b));
        }
    }
    let loops = offset::chain(&pieces);
    if loops.iter().any(|l| !l.closed) {
        return Err(invalid("The part is not a closed solid, so what stands at that height can't be told."));
    }
    Ok(loops.into_iter().map(|l| corners(&l.points)).filter(|l| l.len() >= 3).collect())
}

/// Where the edge from `low` up to `high` passes `z`: the same number for both triangles on it.
fn through(low: [f64; 3], high: [f64; 3], z: f64) -> P {
    let t = (z - low[2]) / (high[2] - low[2]);
    [low[0] + (high[0] - low[0]) * t, low[1] + (high[1] - low[1]) * t]
}

/// A loop without the points in the middle of its straight edges.
fn corners(l: &[P]) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(l.len());
    for (n, p) in l.iter().enumerate() {
        let (Some(a), Some(c)) = (out.last().or(l.last()), l.get((n + 1) % l.len())) else { continue };
        let (u, v) = ([p[0] - a[0], p[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
        let straight = (u[0] * v[1] - u[1] * v[0]).abs() <= 1e-7 * v[0].hypot(v[1]) && u[0] * (c[0] - p[0]) + u[1] * (c[1] - p[1]) > 0.0;
        if !straight {
            out.push(*p);
        }
    }
    out
}

#[cfg(test)]
#[path = "open_tests.rs"]
mod tests;
