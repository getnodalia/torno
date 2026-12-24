// SPDX-License-Identifier: MIT OR Apache-2.0
//! Offsetting outlines: where the centre of a tool of a given radius may run.
//!
//! Every loop is oriented so that free space is on its left. Each edge is moved to the left by the
//! distance; at a right turn the gap is closed with an arc around the vertex, at a left turn the
//! two moved edges are joined straight (they cross there). The result has loops where the moved
//! edges overlap, so the curve is cut at every crossing and a piece is kept only if it lies in free
//! space at the full distance from every original edge. The kept pieces are chained into loops.
//! Each loop may ask for a distance of its own ([`offset_each`]).

use std::collections::HashMap;

use crate::{CamError, P};

/// Most raw segments one offset may build; bounds the pairwise crossing search.
const MAX_RAW: usize = 8000;
/// Most segment pairs the rings of one pocket may compare between them: a few seconds' work.
pub(crate) const MAX_WORK: f64 = 2e9;
/// How far a flattened arc may stray from the true circle, mm.
pub(crate) const CHORD_TOL: f64 = 0.002;

/// A chain of points; `closed` when its last point meets its first.
#[derive(Clone, Debug)]
pub(crate) struct Chain {
    pub points: Vec<P>,
    pub closed: bool,
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}

/// Signed area, positive counter-clockwise.
pub(crate) fn area(pts: &[P]) -> f64 {
    let n = pts.len();
    let mut s = 0.0;
    for i in 0..n {
        if let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % n)) {
            s += cross(*a, *b);
        }
    }
    s / 2.0
}

/// Distance from a point to a segment.
pub(crate) fn seg_dist(p: P, a: P, b: P) -> f64 {
    let ab = sub(b, a);
    let l2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if l2 > 0.0 { (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    len(sub(p, [a[0] + ab[0] * t, a[1] + ab[1] * t]))
}

/// Even-odd containment over all loops.
pub(crate) fn inside(loops: &[Vec<P>], p: P) -> bool {
    let mut hit = false;
    for l in loops {
        let n = l.len();
        for i in 0..n {
            let (Some(a), Some(b)) = (l.get(i), l.get((i + 1) % n)) else { continue };
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if x > p[0] {
                    hit = !hit;
                }
            }
        }
    }
    hit
}

/// Intersection of two segments strictly inside both: the point and the parameters.
pub(crate) fn crossing(a: P, b: P, c: P, d: P) -> Option<(P, f64, f64)> {
    let r = sub(b, a);
    let s = sub(d, c);
    let den = cross(r, s);
    if den.abs() < 1e-15 {
        return None;
    }
    let ac = sub(c, a);
    let t = cross(ac, s) / den;
    let u = cross(ac, r) / den;
    let e = 1e-9;
    if t > e && t < 1.0 - e && u > e && u < 1.0 - e { Some(([a[0] + r[0] * t, a[1] + r[1] * t], t, u)) } else { None }
}

pub(crate) fn key(p: P) -> (i64, i64) {
    ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64)
}

/// The raw offset of the loops, each at its distance: one closed polyline per loop.
fn raw_offset(loops: &[(&[P], f64)]) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    for &(l, d) in loops {
        let step = if d > CHORD_TOL { (2.0 * (1.0 - CHORD_TOL / d).clamp(-1.0, 1.0).acos()).max(0.02) } else { std::f64::consts::FRAC_PI_2 };
        let n = l.len();
        let mut pts: Vec<P> = Vec::new();
        for i in 0..n {
            let (Some(&a), Some(&b), Some(&c)) = (l.get(i), l.get((i + 1) % n), l.get((i + 2) % n)) else { continue };
            let e = sub(b, a);
            let el = len(e);
            if el < 1e-12 {
                continue;
            }
            let nrm = [-e[1] / el, e[0] / el];
            let na = [a[0] + nrm[0] * d, a[1] + nrm[1] * d];
            let nb = [b[0] + nrm[0] * d, b[1] + nrm[1] * d];
            pts.push(na);
            pts.push(nb);
            let f = sub(c, b);
            let fl = len(f);
            if fl < 1e-12 {
                continue;
            }
            if cross(e, f) < 0.0 {
                // A right turn: the gap around the vertex is an arc of radius d, turning clockwise.
                let a0 = nrm[1].atan2(nrm[0]);
                let a1 = (f[0] / fl).atan2(-f[1] / fl);
                let mut sweep = a1 - a0;
                while sweep > 0.0 {
                    sweep -= std::f64::consts::TAU;
                }
                while sweep < -std::f64::consts::TAU {
                    sweep += std::f64::consts::TAU;
                }
                let k = (sweep.abs() / step).ceil() as usize;
                for j in 1..k {
                    let ang = a0 + sweep * j as f64 / k as f64;
                    pts.push([b[0] + d * ang.cos(), b[1] + d * ang.sin()]);
                }
            }
        }
        if pts.len() >= 3 {
            out.push(pts);
        }
    }
    out
}

/// The centre lines at distance `d` inside free space. `free_inside` says whether free space is
/// the inside of the even-odd region the loops bound (a pocket) or its outside (round a part).
pub(crate) fn offset(loops: &[Vec<P>], d: f64, free_inside: bool) -> Result<Vec<Chain>, CamError> {
    offset_within(loops, d, free_inside, &mut { MAX_WORK })
}

/// [`offset`], taking the pairs it compares from `work`; an error once that runs out.
pub(crate) fn offset_within(loops: &[Vec<P>], d: f64, free_inside: bool, work: &mut f64) -> Result<Vec<Chain>, CamError> {
    let kept: Vec<(&[P], f64)> = loops.iter().map(|l| (l.as_slice(), d)).collect();
    offset_each(&kept, &|p| inside(loops, p) == free_inside, work)
}

/// The centre lines at its own distance from each of `loops`, where `free` says yes.
pub(crate) fn offset_each(loops: &[(&[P], f64)], free: &dyn Fn(P) -> bool, work: &mut f64) -> Result<Vec<Chain>, CamError> {
    let raws = raw_offset(loops);
    let total: usize = raws.iter().map(Vec::len).sum();
    if total > MAX_RAW {
        return Err(CamError::TooLarge("The outline has too many segments to offset.".to_string()));
    }
    *work -= (total as f64).powi(2);
    if *work < 0.0 {
        return Err(CamError::TooLarge("The outline has too many points for so many rings; raise the stepover or use fewer points.".to_string()));
    }
    // Every raw segment, tagged with where it started.
    let mut segs: Vec<(P, P)> = Vec::with_capacity(total);
    for r in &raws {
        let n = r.len();
        for i in 0..n {
            if let (Some(&a), Some(&b)) = (r.get(i), r.get((i + 1) % n)) {
                segs.push((a, b));
            }
        }
    }
    let mut cuts: Vec<Vec<(f64, P)>> = vec![Vec::new(); segs.len()];
    let bbox = |s: &(P, P)| [s.0[0].min(s.1[0]), s.0[1].min(s.1[1]), s.0[0].max(s.1[0]), s.0[1].max(s.1[1])];
    let boxes: Vec<[f64; 4]> = segs.iter().map(bbox).collect();
    // From left to right, so a segment is only compared with those that start before it ends.
    let mut order: Vec<(usize, [f64; 4])> = boxes.into_iter().enumerate().collect();
    order.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    for (k, &(i, bi)) in order.iter().enumerate() {
        for &(j, bj) in order.iter().skip(k + 1).take_while(|(_, bj)| bj[0] <= bi[2]) {
            if bi[1] > bj[3] || bj[1] > bi[3] {
                continue;
            }
            let (Some(si), Some(sj)) = (segs.get(i), segs.get(j)) else { continue };
            if let Some((p, t, u)) = crossing(si.0, si.1, sj.0, sj.1) {
                if let Some(c) = cuts.get_mut(i) {
                    c.push((t, p));
                }
                if let Some(c) = cuts.get_mut(j) {
                    c.push((u, p));
                }
            }
        }
    }
    // Pieces in free space at the full distance from every original edge.
    let tol = 1.5 * CHORD_TOL + 1e-7;
    let mut pieces: Vec<(P, P)> = Vec::new();
    for (s, c) in segs.iter().zip(cuts.iter_mut()) {
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut at = s.0;
        let mut ends: Vec<P> = c.iter().map(|x| x.1).collect();
        ends.push(s.1);
        for e in ends {
            let mid = [(at[0] + e[0]) / 2.0, (at[1] + e[1]) / 2.0];
            if len(sub(e, at)) > 1e-9 && free(mid) && is_clear(loops, mid, tol) {
                pieces.push((at, e));
            }
            at = e;
        }
    }
    Ok(chain(&pieces))
}

/// Whether `p` is at its distance from every loop.
fn is_clear(loops: &[(&[P], f64)], p: P, tol: f64) -> bool {
    for &(l, d) in loops {
        let n = l.len();
        for i in 0..n {
            let (Some(&a), Some(&b)) = (l.get(i), l.get((i + 1) % n)) else { continue };
            // An edge whose box is too far away to matter needs no exact distance.
            let near = |k: usize| p[k] > a[k].min(b[k]) - d && p[k] < a[k].max(b[k]) + d;
            if near(0) && near(1) && seg_dist(p, a, b) < d - tol {
                return false;
            }
        }
    }
    true
}

/// Joins pieces end to start into chains.
pub(crate) fn chain(pieces: &[(P, P)]) -> Vec<Chain> {
    let mut by_start: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in pieces.iter().enumerate() {
        by_start.entry(key(p.0)).or_default().push(i);
    }
    let mut used = vec![false; pieces.len()];
    let mut out = Vec::new();
    for first in 0..pieces.len() {
        if used.get(first).copied().unwrap_or(true) {
            continue;
        }
        let Some(&(start, mut end)) = pieces.get(first) else { continue };
        if let Some(u) = used.get_mut(first) {
            *u = true;
        }
        let mut pts = vec![start, end];
        let mut closed = false;
        loop {
            if key(end) == key(start) {
                closed = true;
                break;
            }
            let next = by_start.get(&key(end)).and_then(|v| v.iter().copied().find(|&j| !used.get(j).copied().unwrap_or(true)));
            let Some(j) = next else { break };
            if let Some(u) = used.get_mut(j) {
                *u = true;
            }
            let Some(&(_, e)) = pieces.get(j) else { break };
            end = e;
            pts.push(e);
        }
        if closed {
            pts.pop();
        }
        if pts.len() >= 2 {
            out.push(Chain { points: pts, closed });
        }
    }
    out
}
