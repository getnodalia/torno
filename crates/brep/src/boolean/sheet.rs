// SPDX-License-Identifier: MIT OR Apache-2.0
//! The faces of the result as cycles of sides, and the changes made to them before they become a
//! B-rep: runs along one curve become one side, and sides can be split.

use super::arcs::Arcs;
use super::cells::{Region, Sets, Uses};
use super::scene::Scene;
use super::shape::Span;
use crate::curve::{Curve, Line};
use crate::error::{BrepError, Result};
use crate::math::{Point3, nearest_periodic};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// One side of one face: a directed curve with the face on its left, seen from outside.
#[derive(Debug, Clone)]
pub(super) struct Side {
    pub face: usize,
    pub span: Span,
    /// Whether the side runs with its span.
    pub forward: bool,
    pub from: usize,
    pub to: usize,
    pub next: usize,
    pub prev: usize,
    /// The side of the neighbouring face that runs the other way along the same span.
    pub mate: usize,
    pub alive: bool,
}

#[derive(Debug)]
pub(super) struct Sheet {
    pub points: Vec<Point3>,
    pub sides: Vec<Side>,
    /// The sides of every face, in the order they were made.
    of: Vec<Vec<usize>>,
    tol: f64,
}

impl Sheet {
    /// Every boundary of every face, seen from outside.
    pub fn new(scene: &Scene, arcs: &Arcs, faces: &[Region], uses: &Uses) -> Result<Sheet> {
        let mut sides = Vec::new();
        let mut side_of: HashMap<usize, usize> = HashMap::new();
        let mut names = Vec::new();
        for (face, region) in faces.iter().enumerate() {
            for ring in &region.rings {
                let (base, n) = (sides.len(), ring.len());
                for i in 0..n {
                    // A face that looks against the natural normal is seen from the other side: its boundary runs backwards.
                    let u = if region.up { ring[i] } else { ring[n - 1 - i] };
                    let forward = u.is_multiple_of(2) == region.up;
                    let arc = &arcs.list[uses.arcs[u / 2]];
                    let (from, to) = if forward { (arc.from, arc.to) } else { (arc.to, arc.from) };
                    let (next, prev) = (base + (i + 1) % n, base + (i + n - 1) % n);
                    side_of.insert(u, sides.len());
                    names.push(u);
                    sides.push(Side { face, span: arc.span.clone(), forward, from, to, next, prev, mate: 0, alive: true });
                }
            }
        }
        for (s, u) in sides.iter_mut().zip(names) {
            s.mate = *side_of.get(&uses.mates[u]).ok_or_else(|| BrepError::topology("a side of the result has no neighbour"))?;
        }
        let points = (0..scene.pool.len()).map(|i| scene.pool.at(i)).collect();
        let mut of = vec![Vec::new(); faces.len()];
        for (i, s) in sides.iter().enumerate() {
            of[s.face].push(i);
        }
        Ok(Sheet { points, sides, of, tol: scene.tol })
    }

    /// Add a side, and return its number.
    pub fn push(&mut self, side: Side) -> usize {
        let number = self.sides.len();
        self.of[side.face].push(number);
        self.sides.push(side);
        number
    }

    /// For every side, the vertex it starts at. The sides that start at one point share a vertex only
    /// when their faces are joined through edges around it, so each vertex has one fan of faces.
    pub fn corners(&self) -> Vec<usize> {
        let mut sets = Sets::new(self.sides.len());
        for (i, s) in self.sides.iter().enumerate().filter(|(_, s)| s.alive) {
            // This side starts where its mate ends.
            sets.join(i, self.sides[s.mate].next);
        }
        (0..self.sides.len()).map(|i| sets.find(i)).collect()
    }

    /// The boundaries of a face, as cycles of sides.
    pub fn rings(&self, face: usize) -> Vec<Vec<usize>> {
        let mut done = HashSet::new();
        let mut out = Vec::new();
        for &start in self.of[face].iter().filter(|&&i| self.sides[i].alive) {
            let mut ring = Vec::new();
            let mut i = start;
            while done.insert(i) {
                ring.push(i);
                i = self.sides[i].next;
            }
            if !ring.is_empty() {
                out.push(ring);
            }
        }
        out
    }

    /// Whether the side has the same face on both sides.
    pub fn is_seam(&self, i: usize) -> bool {
        self.sides[self.sides[i].mate].face == self.sides[i].face
    }

    /// Remove the vertices where just two edges meet and go on along one curve.
    pub fn merge_runs(&mut self) {
        let corner = self.corners();
        let mut degree = vec![0usize; self.sides.len()];
        // How often a face passes a point, counting every loop.
        let mut passes: HashMap<(usize, usize), usize> = HashMap::new();
        for (i, s) in self.sides.iter().enumerate() {
            degree[corner[i]] += 1;
            *passes.entry((s.face, s.from)).or_insert(0) += 1;
        }
        // The points merged out of the middle of each side.
        let mut merged: Vec<Vec<usize>> = vec![Vec::new(); self.sides.len()];
        for i in 0..self.sides.len() {
            let mate = self.sides[i].mate;
            let (before, after) = (self.sides[i].prev, self.sides[mate].next);
            // `before` then `i` on one face; `mate` then `after` on the other.
            if !self.sides[i].alive || degree[corner[i]] != 2 || self.sides[before].mate != after || before == i {
                continue;
            }
            // Where a face touches itself, its boundary has to keep the point on both passes.
            if [i, mate].iter().any(|&k| passes.get(&(self.sides[k].face, self.sides[i].from)) != Some(&1)) {
                continue;
            }
            let middle: Vec<usize> = [&merged[before][..], &[self.sides[i].from], &merged[i]].concat();
            let Some((span, forward)) = self.joined(before, i, &middle) else { continue };
            // `before` and `after` take over the whole run.
            let (next, prev, to) = (self.sides[i].next, self.sides[mate].prev, self.sides[i].to);
            let s = &mut self.sides;
            (s[before].to, s[after].from) = (to, to);
            (s[before].forward, s[after].forward) = (forward, !forward);
            (s[before].span, s[after].span) = (span.clone(), span);
            if next == before {
                (s[before].next, s[before].prev) = (before, before);
            } else {
                (s[before].next, s[next].prev) = (next, before);
            }
            if prev == after {
                (s[after].next, s[after].prev) = (after, after);
            } else {
                (s[after].prev, s[prev].next) = (prev, after);
            }
            (merged[before], merged[after]) = (middle.clone(), middle);
            (s[i].alive, s[mate].alive) = (false, false);
        }
    }

    /// Side `a` and the side `b` after it as one, when they run along one curve.
    fn joined(&self, a: usize, b: usize, middle: &[usize]) -> Option<(Span, bool)> {
        let (a, b) = (&self.sides[a], &self.sides[b]);
        let (p, q) = (self.points[a.from], self.points[b.to]);
        match (&a.span.curve, &b.span.curve) {
            (Curve::Line(_), Curve::Line(_)) => {
                let (line, length) = Line::through(p, q).ok()?;
                let mut span = Span { curve: Curve::Line(line), t0: 0.0, t1: length };
                let on = |m: &usize| {
                    let (t, d) = span.closest(self.points[*m]);
                    d <= self.tol && t > 0.0 && t < length
                };
                if !middle.iter().all(on) {
                    return None;
                }
                span.t1 = length;
                Some((span, true))
            }
            (Curve::Line(_), _) | (_, Curve::Line(_)) => None,
            (Curve::Nurbs(_), Curve::Nurbs(_)) => self.joined_spline(a, b),
            (Curve::Nurbs(_), _) | (_, Curve::Nurbs(_)) => None,
            _ => {
                // The longer one is the better determined; it is drawn out to the far end of the other.
                let sweep = |s: &Side| s.span.t1 - s.span.t0;
                let first = sweep(a) >= sweep(b);
                let (base, more, far) = if first { (a, b, q) } else { (b, a, p) };
                let whole = Span { curve: base.span.curve.clone(), t0: 0.0, t1: TAU };
                let near = |f: f64| whole.closest(more.span.point(more.span.at(f))).1 <= self.tol;
                if ![0.0, 0.2, 0.4, 0.6, 0.8, 1.0].into_iter().all(near) {
                    return None;
                }
                let mut span = base.span.clone();
                let expected = if first == base.forward { span.t1 + sweep(more) } else { span.t0 - sweep(more) };
                let t = nearest_periodic(whole.closest(far).0, expected, TAU);
                if (t - expected).abs() > 0.1 {
                    return None;
                }
                if first == base.forward {
                    span.t1 = t
                } else {
                    span.t0 = t
                }
                let whole_turn = a.from == b.to;
                if whole_turn {
                    if (span.t1 - span.t0 - TAU).abs() > 0.1 {
                        return None;
                    }
                    if first == base.forward { span.t1 = span.t0 + TAU } else { span.t0 = span.t1 - TAU }
                }
                (span.t0 < span.t1 && span.t1 - span.t0 <= TAU + 1.0e-12).then_some((span, base.forward))
            }
        }
    }

    /// [`Sheet::joined`] for splines. One that is closed keeps the point where it starts.
    fn joined_spline(&self, a: &Side, b: &Side) -> Option<(Span, bool)> {
        let sweep = |s: &Side| s.span.t1 - s.span.t0;
        let first = sweep(a) >= sweep(b);
        let (base, more, far) = if first { (a, b, self.points[b.to]) } else { (b, a, self.points[a.from]) };
        let Curve::Nurbs(n) = &base.span.curve else { return None };
        let (lo, hi) = n.domain();
        let onwards = first == base.forward;
        let mut span = base.span.clone();
        // What is left of the curve on the side where the other one goes on.
        let rest = if onwards { Span { t0: span.t1, t1: hi, ..span.clone() } } else { Span { t0: lo, t1: span.t0, ..span.clone() } };
        if !(rest.t1 - rest.t0 > 0.0) {
            return None;
        }
        let near = |f: f64| rest.closest(more.span.point(more.span.at(f))).1 <= self.tol;
        if ![0.0, 0.2, 0.4, 0.6, 0.8, 1.0].into_iter().all(near) {
            return None;
        }
        let end = if onwards { hi } else { lo };
        let t = if n.point(end).distance(far) <= self.tol { end } else { rest.closest(far).0 };
        *(if onwards { &mut span.t1 } else { &mut span.t0 }) = t;
        (span.t0 < base.span.t0 || span.t1 > base.span.t1).then_some((span, base.forward))
    }

    /// Cut a side and its mate in two at parameter `t` of their span. The side keeps its first part; the number
    /// of the second is returned.
    pub fn split(&mut self, i: usize, t: f64) -> usize {
        let j = self.sides[i].mate;
        let v = self.points.len();
        self.points.push(self.sides[i].span.point(t));
        let (i2, j2) = (self.sides.len(), self.sides.len() + 1);
        for (k, k2, mate) in [(i, i2, j2), (j, j2, i2)] {
            let mut second = self.sides[k].clone();
            second.from = v;
            second.prev = k;
            second.mate = if k == i { j } else { i };
            let s = &mut self.sides[k];
            if s.forward {
                (s.span.t1, second.span.t0) = (t, t);
            } else {
                (s.span.t0, second.span.t1) = (t, t);
            }
            (s.to, s.mate) = (v, mate);
            if s.next == k {
                second.next = k;
            }
            s.next = k2;
            let after = second.next;
            self.push(second);
            self.sides[after].prev = k2;
        }
        i2
    }
}
