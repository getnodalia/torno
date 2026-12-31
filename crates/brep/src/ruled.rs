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
        let consider = |best: &mut (f64, Vec2), u: f64, v: f64| {
            let d = (self.point(u, v) - p).norm_sq();
            if d < best.0 {
                *best = (d, Vec2::new(u, v));
            }
        };
        consider(&mut best, self.low.nearest(p, lo, hi), 0.0);
        consider(&mut best, self.high.nearest(p, lo, hi), 1.0);
        let along = |u: f64| {
            let (a, b) = (self.low.point(u), self.high.point(u));
            let d = b - a;
            ((p - a).dot(d) / d.norm_sq()).clamp(0.0, 1.0)
        };
        for u in [lo, hi] {
            consider(&mut best, u, along(u));
        }
        // Between two pieces the surface stays in the box round both, so only the pieces whose box is nearer than the best
        // found can hold a nearer point. The nearest boxes first.
        let mut pieces: Vec<_> = self.low.pieces().iter().zip(self.high.pieces()).map(|(a, b)| (to_box(a, b, p), a, b)).collect();
        pieces.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (gap, a, b) in pieces {
            if gap > best.0 {
                break;
            }
            for s in stationary(a, b, p) {
                let u = a.from + (a.to - a.from) * s;
                consider(&mut best, u, along(u));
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

/// The square of the distance from `p` to the box round two pieces.
fn to_box(a: &Bezier, b: &Bezier, p: Point3) -> f64 {
    let ((a_low, a_high), (b_low, b_high)) = (a.bounds(), b.bounds());
    let (low, high, p) = (a_low.to_array(), a_high.to_array(), p.to_array());
    let (other_low, other_high) = (b_low.to_array(), b_high.to_array());
    (0..3).map(|i| (low[i].min(other_low[i]) - p[i]).max(p[i] - high[i].max(other_high[i])).max(0.0).powi(2)).sum()
}

/// Where the squared distance from `p` to the whole line at `u` has an extremum: with `P = p − A` and `D = B − A`, both times
/// their weights, it is `|P × D|² / |D|²` over the square of a weight.
fn stationary(a: &Bezier, b: &Bezier, p: Point3) -> Vec<f64> {
    let ((a, wa), (b, wb)) = (a.homogeneous(), b.homogeneous());
    let constant = |w: &[f64]| w.windows(2).all(|x| x[0] == x[1]);
    let (from, across, scale): (Poly3, Poly3, _) = if constant(wa) && constant(wb) && wa.len() == wb.len() {
        // Without weights, and of one degree (only then do the two add up), the polynomials are of half the degree.
        let (x, y) = (wa[0], wb[0]);
        let across = [0, 1, 2].map(|i| sum(&[(1.0 / y, &b[i]), (-1.0 / x, &a[i])]));
        let scale = square(&across);
        ([0, 1, 2].map(|i| a[i].iter().map(|c| p.to_array()[i] - c / x).collect()), across, scale)
    } else {
        let across = [0, 1, 2].map(|i| sum(&[(1.0, &product(&b[i], wa)), (-1.0, &product(&a[i], wb))]));
        let scale = product(&square(&across), &product(wa, wa));
        ([0, 1, 2].map(|i| sum(&[(p.to_array()[i], wa), (-1.0, &a[i])])), across, scale)
    };
    let off = square(&cross(&from, &across));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_point_of_many_pieces_is_no_farther_than_any_sample() {
        // Two turns of a screw, in many pieces, with and without weights.
        let turn = |height: f64, radius: f64, heavy: f64| {
            let points: Vec<Point3> = (0..25)
                .map(|i| {
                    let t = i as f64 * std::f64::consts::FRAC_PI_6;
                    Vec3::new(radius * t.cos(), radius * t.sin(), height + 0.3 * t)
                })
                .collect();
            let mut knots = vec![0.0; 4];
            knots.extend((1..22).map(f64::from));
            knots.extend([22.0; 4]);
            let weights = (0..25).map(|i| if i % 3 == 1 { heavy } else { 1.0 }).collect();
            NurbsCurve::new(3, knots, points, weights).unwrap()
        };
        for heavy in [1.0, 1.6] {
            let surface = Ruled::new(&turn(0.0, 5.0, heavy), &turn(1.0, 3.0, heavy)).unwrap();
            for p in [Vec3::new(4.0, 0.5, 1.0), Vec3::new(-1.0, -6.0, 3.0), Vec3::new(0.1, 0.0, 2.0), Vec3::new(9.0, 9.0, -4.0)] {
                let uv = surface.nearest(p);
                let found = surface.point(uv.x, uv.y).distance(p);
                let mut sampled = f64::INFINITY;
                for i in 0..=2200 {
                    let u = 22.0 * f64::from(i) / 2200.0;
                    for k in 0..=50 {
                        sampled = sampled.min(surface.point(u, f64::from(k) / 50.0).distance(p));
                    }
                }
                assert!(found <= sampled + 1.0e-9 && sampled - found < 0.05, "{heavy}, {p:?}: {found} and {sampled}");
            }
        }
    }

    #[test]
    fn the_nearest_point_between_curves_of_two_degrees_is_no_farther_than_any_sample() {
        let low = NurbsCurve::new(1, vec![0.0, 0.0, 6.0, 6.0], vec![Vec3::ZERO, Vec3::new(12.0, 0.0, 0.0)], vec![1.0; 2]).unwrap();
        let points = (0..9).map(|i| Vec3::new(1.5 * f64::from(i), 4.0 + 2.0 * f64::from(i % 2), 3.0 * f64::from(i % 3))).collect();
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 6.0, 6.0, 6.0];
        let high = NurbsCurve::new(3, knots, points, vec![1.0; 9]).unwrap();
        for surface in [Ruled::new(&low, &high).unwrap(), Ruled::new(&high, &low).unwrap()] {
            for p in [Vec3::new(5.0, 2.0, 2.0), Vec3::new(3.0, 3.0, -1.0), Vec3::new(8.0, 1.0, 3.0), Vec3::new(6.0, 7.0, 0.5)] {
                let uv = surface.nearest(p);
                let found = surface.point(uv.x, uv.y).distance(p);
                let mut sampled = f64::INFINITY;
                for i in 0..=600 {
                    for k in 0..=200 {
                        sampled = sampled.min(surface.point(f64::from(i) / 100.0, f64::from(k) / 200.0).distance(p));
                    }
                }
                assert!(found <= sampled + 1.0e-9 && sampled - found < 0.05, "{p:?}: {found} and {sampled}");
            }
        }
    }
}
