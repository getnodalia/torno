// SPDX-License-Identifier: MIT OR Apache-2.0
//! What faces on a NURBS surface need of it: fast evaluation, the nearest point, whether it closes on itself, which of its sides
//! are one point, and sections at one `u` for the inner integral of the mass properties.
//!
//! A surface whose two ends in a direction are the same curve is **closed** there and is read as periodic: parameters outside
//! the domain are taken round. A side that is one point is a **pole**, like those of a ball.

use super::{MAX_DEGREE, NurbsCurve, NurbsSurface, find_span};
use crate::math::{Point3, Vec2, Vec3, nearest_periodic};
use crate::tol::Tolerance;
use std::sync::{Arc, OnceLock};

/// Most samples in which two sides are compared, or a side is held against one point.
const MAX_SIDE_SAMPLES: usize = 256;
/// Cells of the grid of points per knot span and degree, and the most in one direction.
const MAX_CELLS: usize = 160;
/// Most places of the grid from which the nearest point is looked for.
const STARTS: usize = 6;
const NEWTON_STEPS: usize = 60;
/// A foot found from a hint is taken without looking elsewhere when the point is this near (mm) to it.
const ON_SURFACE: f64 = 1.0e-7;
const WIDTH: usize = MAX_DEGREE + 1;

/// The position and the partial derivatives up to the second order at one point.
#[derive(Debug, Clone, Copy)]
pub struct Jet {
    pub p: Point3,
    pub u: Vec3,
    pub v: Vec3,
    pub uu: Vec3,
    pub uv: Vec3,
    pub vv: Vec3,
}

/// What is worked out once for a surface.
#[derive(Debug)]
struct Shape {
    closed: [bool; 2],
    /// Whether the sides `u` first, `u` last, `v` first and `v` last are one point.
    poles: [Option<Point3>; 4],
    us: Vec<f64>,
    vs: Vec<f64>,
    /// Row by row, one row for every `us`.
    points: Vec<Point3>,
}

/// The [`Shape`] when it has been asked for. It follows from the surface and is no part of what makes two surfaces equal.
#[derive(Debug, Clone, Default)]
pub(super) struct Known(OnceLock<Arc<Shape>>);

impl PartialEq for Known {
    fn eq(&self, _: &Known) -> bool {
        true
    }
}

/// The basis functions that are not zero in a span and their first two derivatives.
type Basis = [[f64; WIDTH]; 3];

/// The derivatives of the functions of degree `q` from the values of those of degree `q − 1`.
fn raise(lower: &[f64; WIDTH], q: usize, span: usize, knots: &[f64]) -> [f64; WIDTH] {
    let mut out = [0.0; WIDTH];
    for (j, slot) in out.iter_mut().enumerate().take(q + 1) {
        let i = span + j - q;
        let part = |x: f64, a: usize| {
            let width = knots[a + q] - knots[a];
            if width > 0.0 { x / width } else { 0.0 }
        };
        let before = if j > 0 { part(lower[j - 1], i) } else { 0.0 };
        let after = if j < q { part(lower[j], i + 1) } else { 0.0 };
        *slot = q as f64 * (before - after);
    }
    out
}

fn basis(span: usize, t: f64, p: usize, knots: &[f64]) -> Basis {
    let mut degrees = [[0.0; WIDTH]; 3];
    let mut now = [0.0; WIDTH];
    now[0] = 1.0;
    // `degrees` ends with the values for the degrees p, p − 1 and p − 2.
    degrees[0] = now;
    for q in 1..=p {
        let mut next = [0.0; WIDTH];
        for r in 0..q {
            let (lo, hi) = (knots[span + r + 1 - q], knots[span + r + 1]);
            let part = if hi > lo { now[r] / (hi - lo) } else { 0.0 };
            next[r] += (hi - t) * part;
            next[r + 1] += (t - lo) * part;
        }
        now = next;
        degrees = [now, degrees[0], degrees[1]];
    }
    let first = raise(&degrees[1], p, span, knots);
    let second = if p >= 2 { raise(&raise(&degrees[2], p - 1, span, knots), p, span, knots) } else { [0.0; WIDTH] };
    [now, first, second]
}

/// The section of a surface at one `u`: its points and its derivatives by `u`, along `v`.
pub(crate) struct Section<'a> {
    surface: &'a NurbsSurface,
    /// For every column of control points, `(w·p, w)` and its derivative by `u`.
    rows: Vec<(Vec3, f64, Vec3, f64)>,
}

impl Section<'_> {
    /// `(S, Sᵤ, Sᵥ)`.
    pub(crate) fn at(&self, v: f64) -> (Point3, Vec3, Vec3) {
        let s = self.surface;
        let v = s.inside(v, 1);
        let span = find_span(s.nv, s.degree_v, v, &s.knots_v);
        let b = basis(span, v, s.degree_v, &s.knots_v);
        let (mut a, mut w, mut au, mut wu, mut av, mut wv) = (Vec3::ZERO, 0.0, Vec3::ZERO, 0.0, Vec3::ZERO, 0.0);
        for (j, row) in self.rows[span - s.degree_v..=span].iter().enumerate() {
            let (n, d) = (b[0][j], b[1][j]);
            a += row.0 * n;
            w += row.1 * n;
            au += row.2 * n;
            wu += row.3 * n;
            av += row.0 * d;
            wv += row.1 * d;
        }
        let p = a / w;
        (p, (au - p * wu) / w, (av - p * wv) / w)
    }
}

impl NurbsSurface {
    /// The parameter in direction `k` within the domain: round to it where the surface is closed, at its end otherwise.
    fn inside(&self, x: f64, k: usize) -> f64 {
        let (lo, hi) = if k == 0 { self.domain_u } else { self.domain_v };
        if x >= lo && x <= hi {
            return x;
        }
        if !x.is_finite() {
            return lo;
        }
        if self.shape().closed[k] { (x - (hi - lo) * ((x - lo) / (hi - lo)).floor()).clamp(lo, hi) } else { x.clamp(lo, hi) }
    }

    /// The point and the first two derivatives at `(u, v)`.
    pub fn jet(&self, u: f64, v: f64) -> Jet {
        self.jet_inside(self.inside(u, 0), self.inside(v, 1))
    }

    fn jet_inside(&self, u: f64, v: f64) -> Jet {
        let (pu, pv) = (self.degree_u, self.degree_v);
        let (su, sv) = (find_span(self.nu, pu, u, &self.knots_u), find_span(self.nv, pv, v, &self.knots_v));
        let (bu, bv) = (basis(su, u, pu, &self.knots_u), basis(sv, v, pv, &self.knots_v));
        // Of (w·p, w): value, u, v, uu, uv, vv.
        const ORDERS: [(usize, usize); 6] = [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (0, 2)];
        let (mut a, mut w) = ([Vec3::ZERO; 6], [0.0; 6]);
        for (i, bu) in (0..=pu).map(|i| (i, [bu[0][i], bu[1][i], bu[2][i]])) {
            let from = (su - pu + i) * self.nv + sv - pv;
            let (points, weights) = (&self.points[from..=from + pv], &self.weights[from..=from + pv]);
            let (mut row, mut row_w) = ([Vec3::ZERO; 3], [0.0; 3]);
            for (j, (p, wj)) in points.iter().zip(weights).enumerate() {
                for l in 0..3 {
                    let f = bv[l][j] * wj;
                    row[l] += *p * f;
                    row_w[l] += f;
                }
            }
            for (slot, (k, l)) in ORDERS.into_iter().enumerate() {
                a[slot] += row[l] * bu[k];
                w[slot] += row_w[l] * bu[k];
            }
        }
        let p = a[0] / w[0];
        let u = (a[1] - p * w[1]) / w[0];
        let v = (a[2] - p * w[2]) / w[0];
        Jet {
            p,
            u,
            v,
            uu: (a[3] - p * w[3] - u * (2.0 * w[1])) / w[0],
            uv: (a[4] - p * w[4] - u * w[2] - v * w[1]) / w[0],
            vv: (a[5] - p * w[5] - v * (2.0 * w[2])) / w[0],
        }
    }

    pub(crate) fn section(&self, u: f64) -> Section<'_> {
        let u = self.inside(u, 0);
        let (p, nv) = (self.degree_u, self.nv);
        let span = find_span(self.nu, p, u, &self.knots_u);
        let b = basis(span, u, p, &self.knots_u);
        let mut rows = vec![(Vec3::ZERO, 0.0, Vec3::ZERO, 0.0); nv];
        for (i, value, slope) in (0..=p).map(|i| (i, b[0][i], b[1][i])) {
            let from = (span - p + i) * nv;
            for (row, (q, w)) in rows.iter_mut().zip(self.points[from..from + nv].iter().zip(&self.weights[from..from + nv])) {
                let (n, d) = (value * w, slope * w);
                row.0 += *q * n;
                row.1 += n;
                row.2 += *q * d;
                row.3 += d;
            }
        }
        Section { surface: self, rows }
    }

    /// The knots strictly between `a` and `b` (which may lie outside the domain of a closed surface), from `a` to `b`.
    pub(crate) fn breaks(&self, k: usize, a: f64, b: f64) -> Vec<f64> {
        let ((lo, hi), knots) = if k == 0 { (self.domain_u, &self.knots_u) } else { (self.domain_v, &self.knots_v) };
        let period = hi - lo;
        let (from, to) = (a.min(b), a.max(b));
        let mut own: Vec<f64> = knots.iter().copied().filter(|x| *x >= lo && *x <= hi).collect();
        own.dedup();
        let turns = if self.shape().closed[k] { ((from - lo) / period).floor() as i64..=((to - lo) / period).floor() as i64 } else { 0..=0 };
        let mut out: Vec<f64> =
            turns.take(16).flat_map(|n| own.iter().map(move |x| x + n as f64 * period)).filter(|x| *x > from && *x < to).collect();
        out.sort_by(f64::total_cmp);
        out.dedup();
        if a > b {
            out.reverse();
        }
        out
    }

    /// Whether it is rational, so that sums over its control points are not polynomials.
    pub(crate) fn is_rational(&self) -> bool {
        self.weights.iter().any(|w| *w != self.weights[0])
    }

    /// The lengths of its domain in the directions in which it is closed.
    pub fn periods(&self) -> (Option<f64>, Option<f64>) {
        let closed = self.shape().closed;
        let length = |d: (f64, f64)| d.1 - d.0;
        (closed[0].then(|| length(self.domain_u)), closed[1].then(|| length(self.domain_v)))
    }

    /// The sides that are one point, as the value of `v` there.
    pub fn poles_v(&self) -> Vec<f64> {
        let p = &self.shape().poles;
        [(p[2], self.domain_v.0), (p[3], self.domain_v.1)].into_iter().filter(|x| x.0.is_some()).map(|x| x.1).collect()
    }

    /// The sides that are one point, as the value of `u` there.
    pub fn poles_u(&self) -> Vec<f64> {
        let p = &self.shape().poles;
        [(p[0], self.domain_u.0), (p[1], self.domain_u.1)].into_iter().filter(|x| x.0.is_some()).map(|x| x.1).collect()
    }

    /// The same surface with `u` and `v` changed over, so that its natural normal is turned round.
    pub fn transposed(&self) -> NurbsSurface {
        let order = |j: usize| (0..self.nu).map(move |i| i * self.nv + j);
        NurbsSurface {
            degree_u: self.degree_v,
            degree_v: self.degree_u,
            knots_u: self.knots_v.clone(),
            knots_v: self.knots_u.clone(),
            nu: self.nv,
            nv: self.nu,
            points: (0..self.nv).flat_map(|j| order(j).map(|k| self.points[k])).collect(),
            weights: (0..self.nv).flat_map(|j| order(j).map(|k| self.weights[k])).collect(),
            domain_u: self.domain_v,
            domain_v: self.domain_u,
            known: Known::default(),
        }
    }

    /// The steps in `u` and `v` whose chords stay within about `chord` of the surface, from its second derivatives on a grid.
    pub fn steps(&self, chord: f64) -> Vec2 {
        let shape = self.shape();
        let (mut most_u, mut most_v) = (0.0f64, 0.0f64);
        let step = |list: &[f64]| list.len().div_ceil(40).max(1);
        for &u in shape.us.iter().step_by(step(&shape.us)) {
            for &v in shape.vs.iter().step_by(step(&shape.vs)) {
                let j = self.jet_inside(u, v);
                (most_u, most_v) = (most_u.max(j.uu.norm() + j.uv.norm()), most_v.max(j.vv.norm() + j.uv.norm()));
            }
        }
        let size = |bend: f64, (lo, hi): (f64, f64)| (8.0 * chord / bend.max(1.0e-300)).sqrt().min(0.25 * (hi - lo));
        Vec2::new(size(most_u, self.domain_u), size(most_v, self.domain_v))
    }

    fn shape(&self) -> &Shape {
        self.known.0.get_or_init(|| Arc::new(self.look()))
    }

    fn look(&self) -> Shape {
        let near = Tolerance::DEFAULT.linear;
        let along = |k: usize, i: usize, n: usize| {
            let (lo, hi) = if k == 0 { self.domain_u } else { self.domain_v };
            if i == n { hi } else { lo + (hi - lo) * i as f64 / n as f64 }
        };
        // The point at `x` along the side on which the other parameter, that of direction `k`, is first or last.
        let side = |k: usize, last: bool, i: usize, n: usize| {
            let end = if last { 1 } else { 0 };
            if k == 0 { self.jet_inside(along(0, end, 1), along(1, i, n)).p } else { self.jet_inside(along(0, i, n), along(1, end, 1)).p }
        };
        let (mut closed, mut poles) = ([false; 2], [None; 4]);
        for k in 0..2 {
            let n = (2 * if k == 0 { self.nv * self.degree_v } else { self.nu * self.degree_u }).clamp(8, MAX_SIDE_SAMPLES);
            for last in [false, true] {
                let first = side(k, last, 0, n);
                if (1..=n).all(|i| side(k, last, i, n).distance(first) <= near) {
                    poles[2 * k + usize::from(last)] = Some(first);
                }
            }
            closed[k] = poles[2 * k].is_none() && (0..=n).all(|i| side(k, false, i, n).distance(side(k, true, i, n)) <= near);
        }
        // Every knot span in parts, as fine as the degree asks for.
        let cells = |knots: &[f64], p: usize, (lo, hi): (f64, f64)| {
            let mut own: Vec<f64> = knots.iter().copied().filter(|x| *x >= lo && *x <= hi).collect();
            own.dedup();
            let parts = if p == 1 { 2 } else { p + 1 };
            let parts = parts.max(8usize.div_ceil(own.len().max(2) - 1)).min((MAX_CELLS / own.len().max(1)).max(1));
            let mut out: Vec<f64> =
                own.windows(2).flat_map(|w| (0..parts).map(move |i| w[0] + (w[1] - w[0]) * i as f64 / parts as f64)).chain([hi]).collect();
            if out.len() > 4 * MAX_CELLS {
                let step = out.len().div_ceil(4 * MAX_CELLS);
                out = out.into_iter().step_by(step).chain([hi]).collect();
            }
            out.dedup();
            out
        };
        let (us, vs) = (cells(&self.knots_u, self.degree_u, self.domain_u), cells(&self.knots_v, self.degree_v, self.domain_v));
        let points = us.iter().flat_map(|&u| vs.iter().map(move |&v| (u, v))).map(|(u, v)| self.jet_inside(u, v).p).collect();
        Shape { closed, poles, us, vs, points }
    }

    /// The nearest point from `(u, v)` downhill, and whether it was reached.
    fn descend(&self, p: Point3, from: Vec2) -> (Vec2, f64, bool) {
        let shape = self.shape();
        let (du, dv) = (self.domain_u, self.domain_v);
        // Within the domain, or round it.
        let limit = |x: f64, k: usize, d: (f64, f64)| if shape.closed[k] { x } else { x.clamp(d.0, d.1) };
        let mut at = Vec2::new(limit(from.x, 0, du), limit(from.y, 1, dv));
        let mut j = self.jet(at.x, at.y);
        let mut away = (j.p - p).norm_sq();
        for _ in 0..NEWTON_STEPS {
            let r = j.p - p;
            let g = Vec2::new(r.dot(j.u), r.dot(j.v));
            // At the end of the domain, only what leads back into it.
            let stuck = |x: f64, slope: f64, k: usize, d: (f64, f64)| !shape.closed[k] && ((x <= d.0 && slope > 0.0) || (x >= d.1 && slope < 0.0));
            let (fixed_u, fixed_v) = (stuck(at.x, g.x, 0, du), stuck(at.y, g.y, 1, dv));
            let (e, f, h) = (j.u.dot(j.u), j.u.dot(j.v), j.v.dot(j.v));
            let (a, b, c) = (e + r.dot(j.uu), f + r.dot(j.uv), h + r.dot(j.vv));
            let step = match (fixed_u, fixed_v) {
                (true, true) => return (at, away.sqrt(), true),
                (true, false) => Vec2::new(0.0, -g.y / if c > 0.1 * h { c } else { h }),
                (false, true) => Vec2::new(-g.x / if a > 0.1 * e { a } else { e }, 0.0),
                _ => {
                    let (full, flat) = (a * c - b * b, e * h - f * f);
                    let (a, b, c, det) = if a > 0.0 && full > 0.05 * flat.abs() { (a, b, c, full) } else { (e, f, h, flat) };
                    if det > 1.0e-14 * a * c {
                        Vec2::new((b * g.y - c * g.x) / det, (b * g.x - a * g.y) / det)
                    } else {
                        // Next to a pole: along the direction that still leads somewhere.
                        Vec2::new(if e > h { -g.x / e } else { 0.0 }, if e > h { 0.0 } else { -g.y / h })
                    }
                }
            };
            if !step.x.is_finite() || !step.y.is_finite() {
                return (at, away.sqrt(), false);
            }
            // The whole step, or as much of it as leads nearer. Held up by an end of the domain it may not: then one parameter at a time.
            let alone = [
                step,
                Vec2::new(if fixed_u { 0.0 } else { -g.x / if a > 0.1 * e { a } else { e } }, 0.0),
                Vec2::new(0.0, if fixed_v { 0.0 } else { -g.y / if c > 0.1 * h { c } else { h } }),
            ];
            let mut moved = 0.0f64;
            for step in alone.into_iter().filter(|s| s.x.is_finite() && s.y.is_finite()) {
                // Next to a pole a step can be many times round it.
                let most = |x: f64, d: (f64, f64)| x.clamp(-0.25 * (d.1 - d.0), 0.25 * (d.1 - d.0));
                let step = Vec2::new(most(step.x, du), most(step.y, dv));
                let mut share = 1.0;
                while share > 1.0e-6 {
                    let to = Vec2::new(limit(at.x + share * step.x, 0, du), limit(at.y + share * step.y, 1, dv));
                    let next = self.jet(to.x, to.y);
                    let d = (next.p - p).norm_sq();
                    if d < away {
                        moved = (to.x - at.x).abs() / (du.1 - du.0) + (to.y - at.y).abs() / (dv.1 - dv.0);
                        (at, j, away) = (to, next, d);
                        break;
                    }
                    share *= 0.25;
                }
                if moved > 0.0 {
                    break;
                }
            }
            if moved < 1.0e-13 {
                return (at, away.sqrt(), true);
            }
        }
        (at, away.sqrt(), false)
    }

    /// The parameters of the point nearest to `p`, how far it is, and whether the search for it came to an end. It is the
    /// nearest of the feet reached from the nearest places of a grid. With a hint, a foot next to it on which `p` lies is taken.
    pub fn nearest(&self, p: Point3, hint: Option<Vec2>) -> (Vec2, f64, bool) {
        let round = |uv: Vec2| match (hint, self.periods()) {
            (Some(h), (pu, pv)) => {
                Vec2::new(pu.map_or(uv.x, |q| nearest_periodic(uv.x, h.x, q)), pv.map_or(uv.y, |q| nearest_periodic(uv.y, h.y, q)))
            }
            _ => Vec2::new(self.inside(uv.x, 0), self.inside(uv.y, 1)),
        };
        if let Some(h) = hint {
            let (at, away, done) = self.descend(p, h);
            if done && away <= ON_SURFACE {
                return (round(at), away, true);
            }
        }
        let shape = self.shape();
        let columns = shape.vs.len();
        let mut d: Vec<f64> = shape.points.iter().map(|q| (*q - p).norm_sq()).collect();
        // At a pole the grid does not say which way to go: it is looked at by itself, and what lies round it from outside.
        let mut best = (Vec2::new(self.domain_u.0, self.domain_v.0), f64::INFINITY, false);
        for (side, pole) in shape.poles.iter().enumerate() {
            let Some(q) = pole else { continue };
            let last = side % 2 == 1;
            for (i, x) in d.iter_mut().enumerate() {
                let (at, end) = if side < 2 { (i / columns, shape.us.len() - 1) } else { (i % columns, columns - 1) };
                if at == if last { end } else { 0 } {
                    *x = f64::INFINITY;
                }
            }
            let away = q.distance(p);
            if away < best.1 {
                let (mut u, mut v) = hint.map_or((self.domain_u.0, self.domain_v.0), |h| (h.x, h.y));
                let end = |d: (f64, f64)| if last { d.1 } else { d.0 };
                if side < 2 {
                    u = end(self.domain_u)
                } else {
                    v = end(self.domain_v)
                }
                best = (Vec2::new(u, v), away, true);
            }
        }
        // The places nearer than those beside them.
        let mut starts: Vec<(f64, usize)> = Vec::new();
        for (i, &x) in d.iter().enumerate() {
            let (r, c) = (i / columns, i % columns);
            let least = (r.saturating_sub(1)..=(r + 1).min(shape.us.len() - 1))
                .flat_map(|a| (c.saturating_sub(1)..=(c + 1).min(columns - 1)).map(move |b| a * columns + b))
                .all(|k| d[k] >= x);
            if least && x.is_finite() {
                starts.push((x, i));
            }
        }
        starts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, i) in starts.into_iter().take(STARTS) {
            let found = self.descend(p, Vec2::new(shape.us[i / columns], shape.vs[i % columns]));
            if found.1 < best.1 {
                best = found;
            }
            if found.1 <= ON_SURFACE && found.2 {
                break;
            }
        }
        (round(best.0), best.1, best.2)
    }

    /// The curve on which `u` (`k = 0`) or `v` (`k = 1`) is `at`, with the other parameter as its own.
    pub fn line(&self, k: usize, at: f64) -> crate::error::Result<NurbsCurve> {
        let at = self.inside(at, k);
        if k == 0 { self.along_v(at) } else { self.along_u(at) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Frame;
    use std::f64::consts::{PI, TAU};

    fn ball(r: f64) -> NurbsSurface {
        let side = Frame::from_xy(Vec3::ZERO, Vec3::X, Vec3::Z).unwrap();
        let half = NurbsCurve::arc(&side, r, -PI / 2.0, PI).unwrap();
        NurbsSurface::revolved(&half, &Frame::WORLD, TAU).unwrap()
    }

    fn random(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*seed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn wavy(seed: &mut u64) -> NurbsSurface {
        let (nu, nv) = (7, 6);
        let knots = |n: usize, p: usize| {
            let mut k = vec![0.0; p + 1];
            k.extend((1..n - p).map(|i| i as f64 / (n - p) as f64));
            k.extend(vec![1.0; p + 1]);
            k
        };
        let points = (0..nu * nv).map(|i| Vec3::new((i / nv) as f64, (i % nv) as f64, 2.0 * random(seed))).collect();
        NurbsSurface::new(3, 2, knots(nu, 3), knots(nv, 2), nu, nv, points, (0..nu * nv).map(|_| 0.5 + random(seed)).collect()).unwrap()
    }

    #[test]
    fn the_jet_agrees_with_the_textbook_derivatives() {
        let mut seed = 3;
        for s in [wavy(&mut seed), ball(2.0)] {
            for i in 0..200 {
                let ((a, b), (c, d)) = (s.domain_u(), s.domain_v());
                let (u, v) = if i == 0 { (b, d) } else { (a + (b - a) * random(&mut seed), c + (d - c) * random(&mut seed)) };
                let (j, want) = (s.jet(u, v), s.derivatives(u, v, 2));
                for (got, want) in
                    [(j.p, want[0][0]), (j.u, want[1][0]), (j.v, want[0][1]), (j.uu, want[2][0]), (j.uv, want[1][1]), (j.vv, want[0][2])]
                {
                    assert!(got.distance(want) < 1.0e-9 * (1.0 + want.norm()), "{got:?} against {want:?}");
                }
                let (p, pu, pv) = s.section(u).at(v);
                assert!(p.distance(j.p) < 1e-12 && pu.distance(j.u) < 1e-9 && pv.distance(j.v) < 1e-9);
            }
        }
    }

    #[test]
    fn a_ball_is_closed_with_two_poles_and_its_parameters_go_round() {
        let s = ball(2.0);
        let (pu, pv) = s.periods();
        assert!(pu.is_some() && pv.is_none());
        assert_eq!((s.poles_v().len(), s.poles_u().len()), (2, 0));
        let (u, v) = (s.domain_u().0 + 0.3 * pu.unwrap(), 0.5 * (s.domain_v().0 + s.domain_v().1));
        assert!(s.jet(u + 3.0 * pu.unwrap(), v).p.distance(s.jet(u, v).p) < 1e-12);
        let t = s.transposed();
        assert_eq!((t.poles_v().len(), t.poles_u().len(), t.periods().1.is_some()), (0, 2, true));
        assert!(t.jet(v, u).p.distance(s.jet(u, v).p) < 1e-14);
        assert_eq!(wavy(&mut 9).periods(), (None, None));
    }

    #[test]
    fn no_point_of_a_grid_is_nearer_than_the_nearest() {
        let mut seed = 11;
        for _ in 0..6 {
            let s = wavy(&mut seed);
            for _ in 0..12 {
                let p = Vec3::new(8.0 * random(&mut seed) - 1.0, 7.0 * random(&mut seed) - 1.0, 5.0 * random(&mut seed) - 1.5);
                let (uv, away, _) = s.nearest(p, None);
                assert!((s.jet(uv.x, uv.y).p.distance(p) - away).abs() < 1e-12);
                let grid =
                    (0..=200 * 200).map(|k| s.jet(f64::from(k / 201) / 200.0, f64::from(k % 201) / 200.0).p.distance(p)).fold(f64::MAX, f64::min);
                assert!(away <= grid + 1e-9, "{away} against {grid}");
                // A point on the surface comes back to its parameters, from a hint as well.
                let on = Vec2::new(random(&mut seed), random(&mut seed));
                for hint in [None, Some(on + Vec2::new(0.02, -0.02))] {
                    assert!((s.nearest(s.jet(on.x, on.y).p, hint).0 - on).norm() < 1e-9);
                }
            }
        }
    }
}
