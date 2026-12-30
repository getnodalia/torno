// SPDX-License-Identifier: MIT OR Apache-2.0
//! The boundary integral of a face on a NURBS surface.
//!
//! The parameters of an edge come from the foot of its points on the surface and `u′` from how the foot moves, second
//! derivatives of the surface included, so an edge that is a little off the surface (files are) is followed as exactly as one
//! on it. Neither the edge nor the inner integral is smooth where they cross a knot line, so every piece of an edge is halved
//! until its halves say what the whole said. Where two edges meet at different parameters, for the same reason or because the
//! corner is a side of the surface that is one point, the way from one to the other is part of the boundary.

use super::{Gauge, N, OUTLINE_CHORD, integrand};
use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::math::{Vec2, nearest_periodic};
use crate::nurbs::NurbsSurface;
use crate::quad::rule8;
use crate::surface::Surface;
use crate::topology::{Brep, LoopId};
use crate::uv::{loop_points, loop_uv};

/// How well the halves of a piece have to agree with the whole, as a part of the size of the integral.
const AGREEMENT: f64 = 1.0e-12;
const MAX_HALVINGS: usize = 12;
/// Most pieces of one loop that are looked at.
const MAX_PIECES: usize = 20_000;
/// How far an edge may be from its surface, as a part of the size of its loop. From further away the feet of its points jump.
const FARTHEST: f64 = 1.0e-2;
/// How far from a pole, as a part of its length, an edge is asked where it is going.
const APPROACH: f64 = 1.0e-3;

struct Loop<'a> {
    surface: &'a Surface,
    patch: &'a NurbsSurface,
    gauge: &'a Gauge,
    /// Where the inner integral starts.
    v0: f64,
    /// What is a small error of every component.
    small: [f64; N],
    /// How far an edge may be from the surface.
    farthest: f64,
    pieces: usize,
}

fn add(total: &mut [f64; N], part: &[f64; N], times: f64) {
    for (slot, p) in total.iter_mut().zip(part) {
        *slot += p * times;
    }
}

impl Loop<'_> {
    /// `−∫ g ds` from `v0` to `v` at `u`, span by span.
    fn inner(&self, u: f64, v: f64) -> [f64; N] {
        let section = self.patch.section(u);
        let parts = if self.patch.is_rational() || self.patch.degrees().1 > 3 { 2 } else { 1 };
        let mut out = [0.0; N];
        let mut from = self.v0;
        for to in self.patch.breaks(1, self.v0, v).into_iter().chain([v]) {
            for k in 0..parts {
                let at = |k: usize| from + (to - from) * k as f64 / parts as f64;
                let (half, mid) = (0.5 * (at(k + 1) - at(k)), 0.5 * (at(k) + at(k + 1)));
                for (x, w) in rule8().nodes.iter().zip(&rule8().weights) {
                    let (p, su, sv) = section.at(mid + half * x);
                    integrand(&mut out, -w * half, p, su.cross(sv), self.gauge);
                }
            }
            from = to;
        }
        out
    }

    /// `P·u′` at a point of an edge, and its parameters.
    fn outer(&self, curve: &Curve, t: f64, hint: Vec2) -> Result<([f64; N], Vec2)> {
        let (p, d) = (curve.point(t), curve.derivative(t));
        let at = self.surface.parameters(p, Some(hint))?;
        let j = self.patch.jet(at.x, at.y);
        let r = j.p - p;
        if !(r.norm() <= self.farthest) {
            return Err(BrepError::invalid(format!("an edge is {:.3e} away from the surface it bounds", r.norm())));
        }
        let (e, f, g) = (j.u.dot(j.u), j.u.dot(j.v), j.v.dot(j.v));
        let (a, b, c) = (e + r.dot(j.uu), f + r.dot(j.uv), g + r.dot(j.vv));
        let flat = e * g - f * f;
        if !(flat > 1.0e-20 * e * g) || !flat.is_finite() {
            return Err(BrepError::degenerate("an edge passes through a singular point of its surface"));
        }
        // An edge a little beyond an end of the surface has its foot on that end.
        let held = |x: f64, slope: f64, length: f64, (lo, hi): (f64, f64), closed: bool| {
            !closed && (x <= lo || x >= hi) && slope.abs() > 1.0e-9 * length * r.norm() && r.norm() > 1.0e-10
        };
        let (pu, pv) = self.patch.periods();
        let held_u = held(at.x, r.dot(j.u), e.sqrt(), self.patch.domain_u(), pu.is_some());
        let held_v = held(at.y, r.dot(j.v), g.sqrt(), self.patch.domain_v(), pv.is_some());
        let det = a * c - b * b;
        let du = if held_u {
            0.0
        } else if held_v {
            j.u.dot(d) / if a > 0.1 * e { a } else { e }
        } else if a > 0.0 && det > 0.1 * flat {
            (c * j.u.dot(d) - b * j.v.dot(d)) / det
        } else {
            (g * j.u.dot(d) - f * j.v.dot(d)) / flat
        };
        let mut out = self.inner(at.x, at.y);
        out.iter_mut().for_each(|x| *x *= du);
        Ok((out, at))
    }

    fn rule(&self, curve: &Curve, a: f64, b: f64, hint: Vec2) -> Result<([f64; N], Vec2)> {
        let (half, mid) = (0.5 * (b - a), 0.5 * (a + b));
        let (mut out, mut last) = ([0.0; N], hint);
        for (x, w) in rule8().nodes.iter().zip(&rule8().weights) {
            let (g, at) = self.outer(curve, mid + half * x, last)?;
            last = at;
            add(&mut out, &g, w * half);
        }
        Ok((out, last))
    }

    /// The integral over an edge from `a` to `b`, near `hint` at `a`.
    fn stretch(&mut self, curve: &Curve, a: f64, b: f64, hint: Vec2, total: &mut [f64; N]) -> Result<()> {
        let mut open = vec![(a, b, hint, self.rule(curve, a, b, hint)?.0, 0)];
        while let Some((a, b, hint, whole, depth)) = open.pop() {
            self.pieces += 1;
            if self.pieces > MAX_PIECES {
                return Err(BrepError::OutOfRange("a boundary on a NURBS surface that takes too many pieces to integrate".into()));
            }
            let mid = 0.5 * (a + b);
            let (left, there) = self.rule(curve, a, mid, hint)?;
            let (right, _) = self.rule(curve, mid, b, there)?;
            let share = 0.5f64.powi(depth);
            let agree = (0..N).all(|k| (left[k] + right[k] - whole[k]).abs() <= self.small[k] * share.max(1.0e-3));
            if agree || depth as usize >= MAX_HALVINGS {
                add(total, &left, 1.0);
                add(total, &right, 1.0);
            } else {
                open.push((a, mid, hint, left, depth + 1));
                open.push((mid, b, there, right, depth + 1));
            }
        }
        Ok(())
    }

    /// The integral straight from one place of the parameter plane to another.
    fn across(&self, from: Vec2, to: Vec2, total: &mut [f64; N]) {
        let du = to.x - from.x;
        if du.abs() <= 1.0e-9 * (self.patch.domain_u().1 - self.patch.domain_u().0) {
            if du != 0.0 {
                add(total, &self.inner(0.5 * (from.x + to.x), 0.5 * (from.y + to.y)), du);
            }
            return;
        }
        let mut a = from.x;
        for b in self.patch.breaks(0, from.x, to.x).into_iter().chain([to.x]) {
            for (x, w) in
                (0..2).flat_map(|k| rule8().nodes.iter().zip(&rule8().weights).map(move |(x, w)| (0.25 * (2.0 * f64::from(k) + 1.0 + x), w)))
            {
                let u = a + (b - a) * x;
                let v = from.y + (to.y - from.y) * (u - from.x) / du;
                add(total, &self.inner(u, v), 0.25 * w * (b - a));
            }
            a = b;
        }
    }

    /// The parameters at the end `t` of an edge that comes there from `other`. Next to a pole they are where it is heading.
    fn end(&self, curve: &Curve, t: f64, other: f64, pole: Option<f64>, hint: Vec2) -> Result<Vec2> {
        let Some(v) = pole else { return self.surface.parameters(curve.point(t), Some(hint)) };
        let mut x = [0.0; 3];
        let mut last = hint;
        for (k, slot) in x.iter_mut().enumerate().rev() {
            last = self.surface.parameters(curve.point(t + (other - t) * APPROACH * (k + 1) as f64), Some(last))?;
            *slot = last.x;
        }
        Ok(Vec2::new(3.0 * x[0] - 3.0 * x[1] + x[2], v))
    }
}

pub(super) fn loop_integral(brep: &Brep, surface: &Surface, patch: &NurbsSurface, l: LoopId, same_sense: bool, gauge: &Gauge) -> Result<[f64; N]> {
    let points = loop_points(brep, l, OUTLINE_CHORD)?;
    let outline = loop_uv(surface, &points, same_sense)?;
    let first = *outline.points.first().ok_or_else(|| BrepError::degenerate("empty loop"))?;
    // Where the loop reaches and leaves every sample.
    let mut places: Vec<Option<(Vec2, Vec2)>> = vec![None; points.len()];
    let (mut low, mut high) = (first.y, first.y);
    for (&uv, &i) in outline.points.iter().zip(&outline.source) {
        (low, high) = (low.min(uv.y), high.max(uv.y));
        if let Some(slot) = places.get_mut(i) {
            *slot = Some((slot.map_or(uv, |s| s.0), uv));
        }
    }
    let far = points.iter().map(|p| p.distance(gauge.about)).fold(0.0, f64::max);
    let start = points.first().copied().unwrap_or(gauge.about);
    let wide = 2.0 * points.iter().map(|p| p.distance(start)).fold(0.0, f64::max);
    let mut small = [0.0; N];
    for (k, slot) in small.iter_mut().enumerate() {
        *slot = AGREEMENT * wide * wide * far.max(wide).powi([1, 0, 2, 2, 2, 3, 3, 3, 3, 3, 3][k]);
    }
    let mut run = Loop {
        surface,
        patch,
        gauge,
        v0: 0.5 * (low + high),
        small,
        farthest: (FARTHEST * wide).max(crate::tol::Tolerance::DEFAULT.linear),
        pieces: 0,
    };
    let poles: Vec<_> = patch.poles_v().into_iter().map(|v| (v, patch.jet(patch.domain_u().0, v).p)).collect();
    let pole_of = |p: crate::math::Point3| poles.iter().find(|q| q.1.distance(p) <= crate::tol::Tolerance::DEFAULT.linear).map(|q| q.0);
    let place = |i: usize| places.get(i % places.len()).copied().flatten().ok_or_else(|| BrepError::topology("a loop and its samples do not match"));

    let mut total = [0.0; N];
    // The two ends of every edge, as the loop runs, and whether they are at a pole.
    let mut ends: Vec<(Vec2, Vec2, bool)> = Vec::new();
    let mut sample = 0;
    for &c in &brep.loop_(l)?.coedges {
        let co = brep.coedge(c)?;
        let edge = brep.edge(co.edge)?;
        let mut ts = edge.curve.sample_params(edge.t0, edge.t1, OUTLINE_CHORD)?;
        if co.reversed {
            ts.reverse();
        }
        let (Some(&from), Some(&to)) = (ts.first(), ts.last()) else { continue };
        let (pole_from, pole_to) = (pole_of(edge.curve.point(from)), pole_of(edge.curve.point(to)));
        let begin = run.end(&edge.curve, from, to, pole_from, place(sample)?.1)?;
        for (k, w) in ts.windows(2).enumerate() {
            let hint = if k == 0 { begin } else { place(sample + k)?.1 };
            run.stretch(&edge.curve, w[0], w[1], hint, &mut total)?;
        }
        let near = place(sample + ts.len().saturating_sub(2))?.1;
        ends.push((begin, run.end(&edge.curve, to, from, pole_to, near)?, pole_from.is_some()));
        sample += ts.len() - 1;
    }
    let (pu, _) = patch.periods();
    for (k, &(_, from, _)) in ends.iter().enumerate() {
        let Some(&(mut to, _, at_pole)) = ends.get((k + 1) % ends.len()) else { continue };
        if !at_pole && let Some(per) = pu {
            to.x = nearest_periodic(to.x, from.x, per);
        }
        run.across(from, to, &mut total);
    }
    if let Some(c) = outline.closure {
        run.across(Vec2::new(c.first_unwrapped.x, c.v_pole), Vec2::new(first.x, c.v_pole), &mut total);
    }
    Ok(total)
}
