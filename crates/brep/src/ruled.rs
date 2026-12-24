// SPDX-License-Identifier: MIT OR Apache-2.0
//! The surface of the lines between two curves at equal parameters: `S(u, v) = (1 − v)·A(u) + v·B(u)` for `u` in the domain
//! of both curves and `v` in `[0, 1]`.

use crate::bernstein::{derivative, product, sum, zeros};
use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec2, Vec3};
use crate::nurbs::NurbsCurve;
use crate::nurbs::bezier::Bezier;

/// Rows and columns, on every piece of the curves, at which the surface is asked for a normal.
const NORMAL_SAMPLES: usize = 8;
/// The least normal of a regular surface, as a share of what perpendicular directions would give.
const LEAST_NORMAL: f64 = 1.0e-6;

type Poly3 = [Vec<f64>; 3];

/// See the [module documentation](self).
#[derive(Debug, Clone, PartialEq)]
pub struct Ruled {
    low: NurbsCurve,
    high: NurbsCurve,
}

fn cross(a: &Poly3, b: &Poly3) -> Poly3 {
    let minor = |i: usize, j: usize| sum(&[(1.0, &product(&a[i], &b[j])), (-1.0, &product(&a[j], &b[i]))]);
    [minor(1, 2), minor(2, 0), minor(0, 1)]
}

fn square(a: &Poly3) -> Vec<f64> {
    let [x, y, z] = [&a[0], &a[1], &a[2]].map(|c| product(c, c));
    sum(&[(1.0, &x), (1.0, &y), (1.0, &z)])
}

impl Ruled {
    /// The surface from `low` to `high`, open curves over the same parameters. A curve gets the knots of the other, so that
    /// their pieces match.
    pub fn new(low: &NurbsCurve, high: &NurbsCurve) -> Result<Ruled> {
        if low.domain() != high.domain() {
            return Err(BrepError::invalid("the curves of a ruled surface need the same parameters"));
        }
        if low.is_closed() || high.is_closed() {
            return Err(BrepError::unsupported("a ruled surface between closed curves"));
        }
        let breaks = |c: &NurbsCurve| c.pieces().iter().skip(1).map(|b| b.from).collect::<Vec<_>>();
        let out = Ruled { low: low.with_breaks(&breaks(high))?, high: high.with_breaks(&breaks(low))? };
        for (i, b) in out.low.pieces().iter().enumerate() {
            for j in usize::from(i > 0)..=NORMAL_SAMPLES {
                let u = b.from + (b.to - b.from) * j as f64 / NORMAL_SAMPLES as f64;
                for k in 0..=NORMAL_SAMPLES {
                    let (su, sv) = out.partials(u, k as f64 / NORMAL_SAMPLES as f64);
                    if !(su.cross(sv).norm() > LEAST_NORMAL * su.norm() * sv.norm()) {
                        return Err(BrepError::unsupported("a ruled surface without a normal at some point"));
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn low(&self) -> &NurbsCurve {
        &self.low
    }

    pub fn high(&self) -> &NurbsCurve {
        &self.high
    }

    pub fn domain(&self) -> (f64, f64) {
        self.low.domain()
    }

    pub fn point(&self, u: f64, v: f64) -> Point3 {
        self.low.point(u) * (1.0 - v) + self.high.point(u) * v
    }

    pub fn partials(&self, u: f64, v: f64) -> (Vec3, Vec3) {
        let (a, b) = (self.low.derivatives(u, 1), self.high.derivatives(u, 1));
        (a[1] * (1.0 - v) + b[1] * v, b[0] - a[0])
    }

    /// The parameters of the point nearest to `p`, of all. It is in the middle, where the distance to the lines has an
    /// extremum (a zero of a polynomial), or on the border.
    pub fn nearest(&self, p: Point3) -> Vec2 {
        let (lo, hi) = self.domain();
        let mut best = (f64::INFINITY, Vec2::ZERO);
        let mut consider = |u: f64, v: f64| {
            let d = (self.point(u, v) - p).norm_sq();
            if d < best.0 {
                best = (d, Vec2::new(u, v));
            }
        };
        consider(self.low.nearest(p, lo, hi), 0.0);
        consider(self.high.nearest(p, lo, hi), 1.0);
        let along = |u: f64| {
            let (a, b) = (self.low.point(u), self.high.point(u));
            let d = b - a;
            ((p - a).dot(d) / d.norm_sq()).clamp(0.0, 1.0)
        };
        for u in [lo, hi] {
            consider(u, along(u));
        }
        for (a, b) in self.low.pieces().iter().zip(self.high.pieces()) {
            for s in stationary(a, b, p) {
                let u = a.from + (a.to - a.from) * s;
                consider(u, along(u));
            }
        }
        best.1
    }

    /// Steps of `u` and `v` for triangles within `chord` of the surface: over a longer one of `u` either curve leaves its
    /// chord, and over longer ones of both the middle of a twisted cell is farther from its diagonals (a quarter of `|Sᵤᵥ|`).
    pub fn steps(&self, chord: f64) -> Vec2 {
        let (lo, hi) = self.domain();
        let (mut step, mut twist) = (hi - lo, 0.0f64);
        for b in self.low.pieces() {
            for i in 0..=NORMAL_SAMPLES {
                let u = b.from + (b.to - b.from) * i as f64 / NORMAL_SAMPLES as f64;
                let (x, y) = (self.low.derivatives(u, 2), self.high.derivatives(u, 2));
                for d in [&x, &y] {
                    let bend = d[1].cross(d[2]).norm() / d[1].norm();
                    if bend > 0.0 {
                        step = step.min((8.0 * chord / bend).sqrt());
                    }
                }
                twist = twist.max((y[1] - x[1]).norm());
            }
        }
        let cell = if twist > 0.0 { (4.0 * chord / twist).sqrt() } else { 1.0 };
        let (su, sv) = self.partials(0.5 * (lo + hi), 0.5);
        let square = step * su.norm() / sv.norm();
        Vec2::new(step.min(cell), square.min(cell).clamp(1.0e-4, 1.0))
    }
}

/// Where the squared distance from `p` to the whole line at `u` has an extremum: with `P = p − A` and `D = B − A`, both times
/// their weights, it is `|P × D|² / |D|²` over the square of a weight.
fn stationary(a: &Bezier, b: &Bezier, p: Point3) -> Vec<f64> {
    let ((a, wa), (b, wb)) = (a.homogeneous(), b.homogeneous());
    let from: Poly3 = [0, 1, 2].map(|i| sum(&[(p.to_array()[i], wa), (-1.0, &a[i])]));
    let across: Poly3 = [0, 1, 2].map(|i| sum(&[(1.0, &product(&b[i], wa)), (-1.0, &product(&a[i], wb))]));
    let off = square(&cross(&from, &across));
    let scale = product(&square(&across), &product(wa, wa));
    zeros(&sum(&[(1.0, &product(&derivative(&off), &scale)), (-1.0, &product(&off, &derivative(&scale)))]))
}

/// Whether the loops between two loops at different heights, made of the points between those of `low` and `high` at equal
/// parameters, all wind once round a point between `inside.0` and `inside.1` without ever turning back, so that none of them
/// meets itself. `false` when that is not so or could not be shown.
pub fn winds_once(pairs: &[(NurbsCurve, NurbsCurve)], inside: (Vec2, Vec2)) -> bool {
    // With a and b from the points inside, the turn (a + (b − a)·v) × (a + (b − a)·v)′ is (1 − v)²·a×a′ + v(1 − v)·(a×b′ + b×a′) + v²·b×b′.
    pairs.iter().all(|(low, high)| {
        low.pieces().iter().zip(high.pieces()).all(|(a, b)| {
            let from = |c: &Bezier, o: Vec2| {
                let (x, w) = c.homogeneous();
                (sum(&[(1.0, &x[0]), (-o.x, w)]), sum(&[(1.0, &x[1]), (-o.y, w)]), w.to_vec())
            };
            let ((ax, ay, aw), (bx, by, bw)) = (from(a, inside.0), from(b, inside.1));
            // x′ of x/w, times w².
            let slope = |x: &[f64], w: &[f64]| sum(&[(1.0, &product(&derivative(x), w)), (-1.0, &product(x, &derivative(w)))]);
            let turn =
                |x: &[f64], y: &[f64], u: &[f64], v: &[f64], w: &[f64]| sum(&[(1.0, &product(x, &slope(v, w))), (-1.0, &product(y, &slope(u, w)))]);
            // a×b′ has the weight aw·bw², and b×a′ the weight bw·aw².
            let mixed = sum(&[(1.0, &product(&turn(&ax, &ay, &bx, &by, &bw), &aw)), (1.0, &product(&turn(&bx, &by, &ax, &ay, &aw), &bw))]);
            [turn(&ax, &ay, &ax, &ay, &aw), turn(&bx, &by, &bx, &by, &bw), mixed].iter().all(|c| crate::bernstein::is_positive(c))
        })
    })
}
