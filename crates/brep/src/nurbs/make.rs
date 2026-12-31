// SPDX-License-Identifier: MIT OR Apache-2.0
//! Curves and surfaces made from other things: Bézier curves, exact arcs, splines through points, parts of curves,
//! and surfaces extruded, ruled and revolved from curves.

use super::{MAX_CONTROL_POINTS, NurbsCurve, NurbsSurface};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Transform, Vec3};
use std::f64::consts::{FRAC_PI_2, TAU};

/// The degree-two arc pieces of a turn: `(turn, weight of the middle control point)` for every piece, at most a quarter turn each.
fn quarters(sweep: f64) -> (usize, f64) {
    let n = ((sweep.abs() / FRAC_PI_2 - 1.0e-9).ceil() as usize).clamp(1, 4);
    (n, sweep / n as f64)
}

/// The control points `(cos, sin)`, already divided by their weights, the weights and the knots of a turn of the unit circle.
fn unit_arc(from: f64, sweep: f64) -> (Vec<(f64, f64)>, Vec<f64>, Vec<f64>) {
    let (n, step) = quarters(sweep);
    let half = (0.5 * step).cos();
    let (mut points, mut weights, mut knots) = (Vec::new(), Vec::new(), vec![0.0; 3]);
    for i in 0..n {
        let a = from + step * i as f64;
        points.extend([(a.cos(), a.sin()), ((a + 0.5 * step).cos() / half, (a + 0.5 * step).sin() / half)]);
        weights.extend([1.0, half]);
        knots.extend([(i + 1) as f64 / n as f64; 2]);
    }
    let end = if sweep.abs() == TAU { from } else { from + sweep };
    points.push((end.cos(), end.sin()));
    weights.push(1.0);
    knots.push(1.0);
    (points, weights, knots)
}

fn turn(sweep: f64) -> Result<f64> {
    if !sweep.is_finite() {
        return Err(BrepError::non_finite("angle of an arc"));
    }
    if sweep == 0.0 || sweep.abs() > TAU + 1.0e-12 {
        return Err(BrepError::OutOfRange(format!("angle of an arc {sweep} must be non-zero and at most 2π")));
    }
    Ok(sweep.clamp(-TAU, TAU))
}

/// Solve `a[i]·x[i−1] + b[i]·x[i] + c[i]·x[i+1] = r[i]`, `a[0]` and `c[n−1]` left out, for a matrix that needs no pivoting.
fn tridiagonal(a: &[f64], b: &[f64], c: &[f64], r: &[Vec3]) -> Vec<Vec3> {
    let n = b.len();
    let (mut cp, mut x) = (vec![0.0; n], r.to_vec());
    let mut d = b[0];
    x[0] = r[0] / d;
    for i in 1..n {
        cp[i - 1] = c[i - 1] / d;
        d = b[i] - a[i] * cp[i - 1];
        x[i] = (r[i] - x[i - 1] * a[i]) / d;
    }
    for i in (0..n - 1).rev() {
        x[i] = x[i] - x[i + 1] * cp[i];
    }
    x
}

impl NurbsCurve {
    /// The Bézier curve with these control points, over `[0, 1]`.
    pub fn bezier(points: Vec<Point3>) -> Result<NurbsCurve> {
        let n = points.len();
        if n < 2 {
            return Err(BrepError::invalid("a Bézier curve needs at least two control points"));
        }
        let mut knots = vec![0.0; n];
        knots.extend(vec![1.0; n]);
        NurbsCurve::new(n - 1, knots, points, vec![1.0; n])
    }

    /// The arc of a circle in the `xy` plane of `frame` from the angle `from` by `sweep` (at most a full turn), exact
    /// (degree two, rational), over `[0, 1]`.
    pub fn arc(frame: &Frame, radius: f64, from: f64, sweep: f64) -> Result<NurbsCurve> {
        frame.validate()?;
        if !(radius.is_finite() && radius > 0.0 && from.is_finite()) {
            return Err(BrepError::OutOfRange(format!("arc of radius {radius} from {from}")));
        }
        let (points, weights, knots) = unit_arc(from, turn(sweep)?);
        let points = points.into_iter().map(|(c, s)| frame.to_world(Vec3::new(radius * c, radius * s, 0.0))).collect();
        NurbsCurve::new(2, knots, points, weights)
    }

    /// The cubic spline through the points with continuous curvature, its parameter the length of the polyline through
    /// them. A closed one runs on from the last point to the first and is as smooth there as elsewhere; an open one has
    /// no curvature at its ends (a natural spline).
    pub fn through(points: &[Point3], closed: bool) -> Result<NurbsCurve> {
        let mut p = points.to_vec();
        if closed {
            p.extend(points.first());
        }
        if points.len() < if closed { 3 } else { 2 } || p.len() > MAX_CONTROL_POINTS / 2 {
            return Err(BrepError::invalid(format!("a spline through {} points", points.len())));
        }
        if p.iter().any(|p| !p.is_finite()) {
            return Err(BrepError::non_finite("point of a spline"));
        }
        let h: Vec<f64> = p.windows(2).map(|w| w[0].distance(w[1])).collect();
        if h.iter().any(|&h| h <= crate::tol::Tolerance::DEFAULT.linear) {
            return Err(BrepError::degenerate("a spline through the same point twice in a row"));
        }
        let chord: Vec<Vec3> = p.windows(2).zip(&h).map(|(w, h)| (w[1] - w[0]) / *h).collect();
        let slopes = if closed { cyclic_slopes(&h, &chord) } else { natural_slopes(&h, &chord) };
        // The spline as cubic pieces, and from their blossoms its control points as one curve of simple knots.
        let mut t = vec![0.0];
        for h in &h {
            t.push(t[t.len() - 1] + h);
        }
        let n = h.len();
        let mut knots = vec![0.0; 3];
        knots.extend(&t);
        knots.extend(vec![t[n]; 3]);
        let mut control = Vec::with_capacity(n + 3);
        for j in 0..n + 3 {
            // Control point j is the blossom at the three knots after knot j, of any piece it bears on.
            let k = j.saturating_sub(1).min(n - 1);
            let step = h[k] / 3.0;
            let mut d = [p[k], p[k] + slopes[k] * step, p[k + 1] - slopes[k + 1] * step, p[k + 1]];
            for r in 0..3 {
                let f = (knots[j + 1 + r] - t[k]) / h[k];
                for i in 0..3 - r {
                    d[i] = d[i] * (1.0 - f) + d[i + 1] * f;
                }
            }
            control.push(d[0]);
        }
        let weights = vec![1.0; control.len()];
        NurbsCurve::new(3, knots, control, weights)
    }

    /// The same points in the opposite order, over the same parameters.
    pub fn reversed(&self) -> Result<NurbsCurve> {
        let (lo, hi) = self.domain;
        let turned = |v: &[f64]| v.iter().rev().copied().collect::<Vec<_>>();
        let knots = self
            .knots
            .iter()
            .rev()
            .map(|k| {
                if *k == hi {
                    lo
                } else if *k == lo {
                    hi
                } else {
                    lo + (hi - k)
                }
            })
            .collect();
        NurbsCurve::new(self.degree, knots, self.points.iter().rev().copied().collect(), turned(&self.weights))
    }

    /// The part from `a` to `b`, over the same parameters.
    pub fn part(&self, a: f64, b: f64) -> Result<NurbsCurve> {
        if !(self.domain.0 <= a && a < b && b <= self.domain.1) {
            return Err(BrepError::OutOfRange(format!("the part {a} to {b} of a curve over {:?}", self.domain)));
        }
        let p = self.degree;
        let curve = self.with_breaks(&[a, b])?;
        // The first control point is the last that knot a leaves alone, and the last the first that b does.
        let first = curve.knots.partition_point(|&k| k <= a) - p - 1;
        let last = curve.knots.partition_point(|&k| k < b) - 1;
        let mut knots = vec![a; p + 1];
        knots.extend(curve.knots.iter().filter(|&&k| k > a && k < b));
        knots.extend(vec![b; p + 1]);
        NurbsCurve::new(p, knots, curve.points[first..=last].to_vec(), curve.weights[first..=last].to_vec())
    }

    /// The curve with a full set of knots at every one of `breaks` inside its domain, so that it goes from one piece to the next there.
    pub fn with_breaks(&self, breaks: &[f64]) -> Result<NurbsCurve> {
        let mut curve = self.clone();
        for &t in breaks {
            while t > curve.domain.0 && t < curve.domain.1 && curve.knots.iter().filter(|&&k| k == t).count() < self.degree {
                curve = curve.insert_knot(t)?;
            }
        }
        Ok(curve)
    }

    /// The curve moved.
    pub fn moved(&self, by: &Transform) -> Result<NurbsCurve> {
        NurbsCurve::new(self.degree, self.knots.clone(), self.points.iter().map(|&p| by.point(p)).collect(), self.weights.clone())
    }
}

/// The slopes at the points of the natural spline: `h[i]·m[i−1] + 2(h[i−1] + h[i])·m[i] + h[i−1]·m[i+1] = 3(h[i]·δ[i−1] + h[i−1]·δ[i])`.
fn natural_slopes(h: &[f64], chord: &[Vec3]) -> Vec<Vec3> {
    let n = h.len();
    let (mut a, mut b, mut c, mut r) = (vec![1.0; n + 1], vec![2.0; n + 1], vec![1.0; n + 1], vec![Vec3::ZERO; n + 1]);
    (r[0], r[n]) = (chord[0] * 3.0, chord[n - 1] * 3.0);
    for i in 1..n {
        (a[i], b[i], c[i]) = (h[i], 2.0 * (h[i - 1] + h[i]), h[i - 1]);
        r[i] = (chord[i - 1] * h[i] + chord[i] * h[i - 1]) * 3.0;
    }
    tridiagonal(&a, &b, &c, &r)
}

/// The same for a closed spline, whose first and last row have an entry in the opposite corner (Sherman–Morrison).
fn cyclic_slopes(h: &[f64], chord: &[Vec3]) -> Vec<Vec3> {
    let n = h.len();
    let before = |i: usize| (i + n - 1) % n;
    let a: Vec<f64> = h.to_vec();
    let mut b: Vec<f64> = (0..n).map(|i| 2.0 * (h[before(i)] + h[i])).collect();
    let c: Vec<f64> = (0..n).map(|i| h[before(i)]).collect();
    let r: Vec<Vec3> = (0..n).map(|i| (chord[before(i)] * h[i] + chord[i] * h[before(i)]) * 3.0).collect();
    // The corners are a[0] (x of the last) and c[n−1] (x of the first).
    let g = -b[0];
    b[0] -= g;
    b[n - 1] -= a[0] * c[n - 1] / g;
    let y = tridiagonal(&a, &b, &c, &r);
    let mut u = vec![Vec3::ZERO; n];
    (u[0].x, u[n - 1].x) = (g, c[n - 1]);
    let q = tridiagonal(&a, &b, &c, &u);
    let f = (y[0] + y[n - 1] * (a[0] / g)) / (1.0 + q[0].x + q[n - 1].x * a[0] / g);
    let mut m: Vec<Vec3> = y.iter().zip(&q).map(|(y, q)| *y - f * q.x).collect();
    m.extend(m.first().copied());
    m
}

impl NurbsSurface {
    /// The surface a curve sweeps along a vector: `u` along the curve, `v` in `[0, 1]` along the vector.
    pub fn extruded(curve: &NurbsCurve, by: Vec3) -> Result<NurbsSurface> {
        if !by.is_finite() || by.norm() == 0.0 {
            return Err(BrepError::degenerate("an extrusion that does not move"));
        }
        let above = NurbsCurve::new(curve.degree, curve.knots.clone(), curve.points.iter().map(|&p| p + by).collect(), curve.weights.clone())?;
        NurbsSurface::ruled(curve, &above)
    }

    /// The lines between the points of two curves at the same parameter: `u` along the curves, `v` in `[0, 1]` from the
    /// first to the second. The curves need the same degree and the same knots.
    pub fn ruled(a: &NurbsCurve, b: &NurbsCurve) -> Result<NurbsSurface> {
        if a.degree != b.degree || a.knots != b.knots {
            return Err(BrepError::unsupported("a ruled surface between curves of different degrees or knots"));
        }
        let points = a.points.iter().zip(&b.points).flat_map(|(p, q)| [*p, *q]).collect();
        let weights = a.weights.iter().zip(&b.weights).flat_map(|(p, q)| [*p, *q]).collect();
        NurbsSurface::new(a.degree, 1, a.knots.clone(), vec![0.0, 0.0, 1.0, 1.0], a.points.len(), 2, points, weights)
    }

    /// The surface a curve sweeps when turned about the `z` axis of `axis` by `angle` (at most a full turn), exact: `u` in
    /// `[0, 1]` round the axis, `v` along the curve.
    pub fn revolved(curve: &NurbsCurve, axis: &Frame, angle: f64) -> Result<NurbsSurface> {
        axis.validate()?;
        let (round, around, knots) = unit_arc(0.0, turn(angle)?);
        let (mut points, mut weights) = (Vec::new(), Vec::new());
        for (&(c, s), &w) in round.iter().zip(&around) {
            for (&p, &wp) in curve.points.iter().zip(&curve.weights) {
                let q = axis.to_local(p);
                points.push(axis.to_world(Vec3::new(q.x * c - q.y * s, q.x * s + q.y * c, q.z)));
                weights.push(w * wp);
            }
        }
        NurbsSurface::new(2, curve.degree, knots, curve.knots.clone(), round.len(), curve.points.len(), points, weights)
    }

    /// The curve along `u` at a value of `v`.
    pub fn along_u(&self, v: f64) -> Result<NurbsCurve> {
        let across: Vec<NurbsCurve> = (0..self.nu)
            .map(|i| {
                let row = i * self.nv..(i + 1) * self.nv;
                NurbsCurve::new(self.degree_v, self.knots_v.clone(), self.points[row.clone()].to_vec(), self.weights[row].to_vec())
            })
            .collect::<Result<_>>()?;
        self.iso(self.degree_u, &self.knots_u, &across, v)
    }

    /// The curve along `v` at a value of `u`.
    pub fn along_v(&self, u: f64) -> Result<NurbsCurve> {
        let across: Vec<NurbsCurve> = (0..self.nv)
            .map(|j| {
                let column = (0..self.nu).map(|i| i * self.nv + j);
                let points = column.clone().map(|k| self.points[k]).collect();
                NurbsCurve::new(self.degree_u, self.knots_u.clone(), points, column.map(|k| self.weights[k]).collect())
            })
            .collect::<Result<_>>()?;
        self.iso(self.degree_v, &self.knots_v, &across, u)
    }

    /// The curve whose control points are those of `across` at `t`.
    fn iso(&self, degree: usize, knots: &[f64], across: &[NurbsCurve], t: f64) -> Result<NurbsCurve> {
        let (points, weights) = across.iter().map(|c| c.homogeneous(t)).map(|(p, w)| (p / w, w)).unzip();
        NurbsCurve::new(degree, knots.to_vec(), points, weights)
    }
}

impl NurbsCurve {
    /// The point at `t` times its weight, and its weight.
    fn homogeneous(&self, t: f64) -> (Vec3, f64) {
        let t = self.clamp_t(t);
        let span = super::find_span(self.points.len(), self.degree, t, &self.knots);
        let basis = super::basis_derivatives(span, t, self.degree, 0, &self.knots);
        let mut out = (Vec3::ZERO, 0.0);
        for (j, n) in basis[0].iter().enumerate() {
            let i = span - self.degree + j;
            out.0 += self.points[i] * (n * self.weights[i]);
            out.1 += n * self.weights[i];
        }
        out
    }
}
