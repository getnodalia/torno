// SPDX-License-Identifier: MIT OR Apache-2.0
//! A NURBS curve as its rational Bézier pieces, and what is exact on them: the nearest point as the zeros
//! of a polynomial, the area under a planar curve, and proofs that planar curves keep apart.

use super::NurbsCurve;
use crate::bernstein::{derivative, product, sum, value, zeros};
use crate::math::{Point3, Vec2, Vec3, angle_between};
use crate::quad::rule8;
use crate::tol::Tolerance;
use std::f64::consts::PI;

/// Panels of the Gauss–Legendre rule on a rational piece.
const RATIONAL_PANELS: usize = 8;
/// Pieces up to this degree are evaluated without memory from the heap.
const MOST_QUICK: usize = 7;
/// The change of direction at a knot that is a corner (rad).
const CORNER: f64 = 1.0e-6;
/// How often the pieces of a pair are halved to tell two curves apart.
const MAX_DEPTH: u32 = 90;
/// Most pairs of pieces compared for two curves; curves that run side by side within the tolerance meet it.
const MAX_COMPARED: usize = 200_000;

/// One polynomial (or rational) piece of a curve over the parameters `from..to`, in homogeneous coordinates
/// `(wx, wy, wz, w)`, each a polynomial over `[0, 1]` in Bernstein form.
#[derive(Debug, Clone, PartialEq)]
pub struct Bezier {
    pub from: f64,
    pub to: f64,
    axes: [Vec<f64>; 3],
    w: Vec<f64>,
    /// Whether the weights differ.
    rational: bool,
}

impl Bezier {
    /// The coordinates times the weight, and the weight.
    pub(crate) fn homogeneous(&self) -> (&[Vec<f64>; 3], &[f64]) {
        (&self.axes, &self.w)
    }

    /// The point at fraction `s` of the piece.
    pub(crate) fn at(&self, s: f64) -> Point3 {
        let w = value(&self.w, s);
        Vec3::new(value(&self.axes[0], s), value(&self.axes[1], s), value(&self.axes[2], s)) / w
    }

    /// The point at fraction `s` of the piece and the first two derivatives by the parameter of the curve; `None` for a degree
    /// above [`MOST_QUICK`]. By de Casteljau's scheme, whose last rows hold the derivatives.
    fn jet(&self, s: f64) -> Option<[Vec3; 3]> {
        let n = self.w.len().checked_sub(1).filter(|&n| n <= MOST_QUICK)?;
        let [x, y, z] = &self.axes;
        let mut b = [(Vec3::ZERO, 0.0); MOST_QUICK + 1];
        for (i, slot) in b.iter_mut().enumerate().take(n + 1) {
            *slot = (Vec3::new(x[i], y[i], z[i]), self.w[i]);
        }
        let width = self.to - self.from;
        let (mut first, mut second) = ((Vec3::ZERO, 0.0), (Vec3::ZERO, 0.0));
        for k in (0..=n).rev() {
            // `b[0..=k]` are left.
            if k == 2 {
                let f = (n * (n - 1)) as f64 / (width * width);
                second = ((b[2].0 - b[1].0 * 2.0 + b[0].0) * f, (b[2].1 - 2.0 * b[1].1 + b[0].1) * f);
            }
            if k == 1 {
                let f = n as f64 / width;
                first = ((b[1].0 - b[0].0) * f, (b[1].1 - b[0].1) * f);
            }
            for i in 0..k {
                b[i] = (b[i].0 * (1.0 - s) + b[i + 1].0 * s, b[i].1 * (1.0 - s) + b[i + 1].1 * s);
            }
        }
        let (a, w) = b[0];
        let c = a / w;
        let d = (first.0 - c * first.1) / w;
        Some([c, d, (second.0 - d * (2.0 * first.1) - c * second.1) / w])
    }

    /// The parameter of the curve at fraction `s` of the piece.
    pub(crate) fn parameter(&self, s: f64) -> f64 {
        if s >= 1.0 { self.to } else { self.from + (self.to - self.from) * s }
    }

    fn control(&self) -> impl Iterator<Item = Point3> {
        (0..self.w.len()).map(|i| Vec3::new(self.axes[0][i], self.axes[1][i], self.axes[2][i]) / self.w[i])
    }

    /// The box round the control points, which the piece does not leave (its weights are positive).
    pub(crate) fn bounds(&self) -> (Vec3, Vec3) {
        let mut b = (Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN));
        for p in self.control() {
            b.0 = Vec3::new(b.0.x.min(p.x), b.0.y.min(p.y), b.0.z.min(p.z));
            b.1 = Vec3::new(b.1.x.max(p.x), b.1.y.max(p.y), b.1.z.max(p.z));
        }
        b
    }

    fn halves(&self) -> (Bezier, Bezier) {
        let mut parts = self.axes.iter().chain([&self.w]).map(|c| crate::bernstein::halves(c));
        let mut next = || parts.next().unwrap_or_default();
        let (x, y, z, w) = (next(), next(), next(), next());
        let m = 0.5 * (self.from + self.to);
        (
            Bezier { from: self.from, to: m, axes: [x.0, y.0, z.0], w: w.0, rational: self.rational },
            Bezier { from: m, to: self.to, axes: [x.1, y.1, z.1], w: w.1, rational: self.rational },
        )
    }

    /// The directions the piece can run in are within those of these vectors (`w²·C′` in Bernstein form).
    fn hodograph(&self) -> [Vec<f64>; 3] {
        let slope = |c: &Vec<f64>| {
            let d = derivative(c);
            if self.rational { sum(&[(1.0, &product(&d, &self.w)), (-1.0, &product(c, &derivative(&self.w)))]) } else { d }
        };
        [slope(&self.axes[0]), slope(&self.axes[1]), slope(&self.axes[2])]
    }

    /// Where the distance to `p` has an extremum: the zeros of `(C − p)·C′`, a polynomial.
    fn stationary(&self, p: Point3) -> Vec<f64> {
        let mut g: Vec<f64> = Vec::new();
        for (c, q) in self.axes.iter().zip(p.to_array()) {
            let d: Vec<f64> = c.iter().zip(&self.w).map(|(c, w)| c - q * w).collect();
            let slope = derivative(&d);
            let term = if self.rational {
                product(&d, &sum(&[(1.0, &product(&slope, &self.w)), (-1.0, &product(&d, &derivative(&self.w)))]))
            } else {
                product(&d, &slope)
            };
            g = if g.is_empty() { term } else { sum(&[(1.0, &g), (1.0, &term)]) };
        }
        zeros(&g)
    }
}

/// The squared distance from `p` to a box.
fn to_box(p: Vec3, b: &(Vec3, Vec3)) -> f64 {
    let out = |p: f64, lo: f64, hi: f64| (lo - p).max(p - hi).max(0.0);
    Vec3::new(out(p.x, b.0.x, b.1.x), out(p.y, b.0.y, b.1.y), out(p.z, b.0.z, b.1.z)).norm_sq()
}

/// Whether the vectors all point to one side of some line through the origin.
fn one_side(vectors: &[Vec2]) -> bool {
    let mut some = vectors.iter().filter(|v| v.norm() > 0.0);
    let Some(&first) = some.next() else { return false };
    let (lo, hi) = some.map(|&v| first.cross(v).atan2(first.dot(v))).fold((0.0f64, 0.0f64), |(lo, hi), a| (lo.min(a), hi.max(a)));
    hi - lo < PI * (1.0 - 1.0e-9)
}

impl NurbsCurve {
    /// The point at `t`, which is in the domain, and the first two derivatives, from the piece that starts at or before `t`.
    pub(super) fn quick(&self, t: f64) -> Option<[Vec3; 3]> {
        let k = self.pieces.partition_point(|b| b.from <= t).max(1) - 1;
        let b = self.pieces.get(k)?;
        b.jet((t - b.from) / (b.to - b.from))
    }

    /// The curve cut at its knots.
    pub fn pieces(&self) -> &[Bezier] {
        &self.pieces
    }

    /// The control points of every piece from its spans: each is the blossom (polar form) of the span at its ends.
    pub(super) fn cut_at_knots(degree: usize, knots: &[f64], points: &[Point3], weights: &[f64]) -> Vec<Bezier> {
        let p = degree;
        let rational = weights.windows(2).any(|w| w[0] != w[1]);
        // Equal weights are as good as none.
        let hom = |i: usize| {
            let w = if rational { weights[i] } else { 1.0 };
            [points[i].x * w, points[i].y * w, points[i].z * w, w]
        };
        let mut out = Vec::new();
        for k in p..points.len() {
            let (a, b) = (knots[k], knots[k + 1]);
            if !(a < b) {
                continue;
            }
            let mut c: [Vec<f64>; 4] = Default::default();
            for i in 0..=p {
                let mut d: Vec<[f64; 4]> = (0..=p).map(|j| hom(k - p + j)).collect();
                for r in 1..=p {
                    let t = if r <= i { b } else { a };
                    for j in (r..=p).rev() {
                        let (lo, hi) = (knots[k - p + j], knots[j + 1 + k - r]);
                        let f = (t - lo) / (hi - lo);
                        let before = d[j - 1];
                        for (x, b) in d[j].iter_mut().zip(before) {
                            *x = b * (1.0 - f) + *x * f;
                        }
                    }
                }
                for (axis, x) in c.iter_mut().zip(d[p]) {
                    axis.push(x);
                }
            }
            let [x, y, z, w] = c;
            out.push(Bezier { from: a, to: b, axes: [x, y, z], w, rational });
        }
        out
    }

    /// The parameter in `t0..=t1` of the point nearest to `p`. Every local minimum is a zero of a polynomial, and all of
    /// those are found, so the answer is the nearest of all and not of those near a guess.
    pub fn nearest(&self, p: Point3, t0: f64, t1: f64) -> f64 {
        let (t0, t1) = (t0.max(self.domain.0), t1.min(self.domain.1));
        let far = |t: f64| (self.point(t) - p).norm_sq();
        let mut best = (far(t0), t0);
        let mut consider = |d: f64, t: f64| {
            if d < best.0 {
                best = (d, t);
            }
            best.0
        };
        let mut least = consider(far(t1), t1);
        let mut order: Vec<(f64, &Bezier)> = self.pieces.iter().filter(|b| b.to > t0 && b.from < t1).map(|b| (to_box(p, &b.bounds()), b)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (bound, piece) in order {
            if bound > least {
                break;
            }
            for (s, t) in piece.stationary(p).into_iter().map(|s| (s, piece.parameter(s))).chain([(0.0, piece.from), (1.0, piece.to)]) {
                if t >= t0 && t <= t1 {
                    least = consider((piece.at(s) - p).norm_sq(), t);
                }
            }
        }
        best.1
    }

    /// `∫ ½ (x dy − y dx)` along a curve in the `xy` plane: exact but for rounding when the weights are equal, and by a
    /// Gauss–Legendre rule otherwise.
    pub fn area_term(&self) -> f64 {
        let mut total = 0.0;
        for b in self.pieces.iter() {
            let [x, y, _] = &b.axes;
            let g = sum(&[(0.5, &product(x, &derivative(y))), (-0.5, &product(y, &derivative(x)))]);
            total += if b.rational {
                rule8().composite(0.0, 1.0, RATIONAL_PANELS, |s| value(&g, s) / value(&b.w, s).powi(2))
            } else {
                g.iter().sum::<f64>() / g.len() as f64
            };
        }
        total
    }

    /// The length of the curve, by a Gauss–Legendre rule on every piece.
    pub fn length(&self) -> f64 {
        let speed = |t: f64| self.derivatives(t, 1)[1].norm();
        self.pieces.iter().map(|b| rule8().composite(b.from, b.to, 2 * RATIONAL_PANELS, speed)).sum()
    }

    /// The least speed `|C′|` over the greatest: `0` for a curve that stops, or that has a corner at a knot.
    pub fn evenness(&self) -> f64 {
        let (mut least, mut most) = (f64::INFINITY, 0.0f64);
        for b in self.pieces.iter() {
            let width = b.to - b.from;
            let h = b.hodograph();
            let square = h.iter().fold(vec![0.0], |acc: Vec<f64>, c| sum(&[(1.0, &acc), (1.0, &product(c, c))]));
            // Between extrema of |w²·C′|² the speed is not less than at both, but for the weights, which are bounded.
            let mut at: Vec<f64> = zeros(&derivative(&square));
            at.extend((0..=8).map(|i| f64::from(i) / 8.0));
            for s in at {
                let speed = value(&square, s).max(0.0).sqrt() / (value(&b.w, s).powi(2) * width);
                least = least.min(speed);
                most = most.max(speed);
            }
        }
        for w in self.pieces.windows(2) {
            let ends = [(&w[0], true), (&w[1], false)].map(|(b, last)| {
                let h = b.hodograph();
                let end = |c: &Vec<f64>| if last { c.last() } else { c.first() }.copied().unwrap_or(0.0);
                Vec3::new(end(&h[0]), end(&h[1]), end(&h[2]))
            });
            if angle_between(ends[0], ends[1]).is_none_or(|a| a > CORNER) {
                return 0.0;
            }
        }
        if most > 0.0 { least / most } else { 0.0 }
    }

    /// Whether a curve in the `xy` plane crosses itself, or comes within `reach` of itself other than by running on. A
    /// closed curve ends where it starts.
    pub fn meets_itself(&self, reach: f64) -> bool {
        let n = self.pieces.len();
        let closed = self.is_closed();
        let mut left = MAX_COMPARED;
        for (i, a) in self.pieces.iter().enumerate() {
            if turns_back(a, reach, 0, &mut left) {
                return true;
            }
            for (j, b) in self.pieces.iter().enumerate().skip(i + 1) {
                let on = j == i + 1;
                let round = closed && i == 0 && j + 1 == n;
                if match (on, round) {
                    (false, false) => near(a, b, reach, 0, &mut left).is_some(),
                    // Two pieces that are the whole of a closed curve are joined at both ends.
                    (true, true) => {
                        let ((a1, a2), (b1, b2)) = (a.halves(), b.halves());
                        [(&a1, &b1), (&a2, &b2)].into_iter().any(|(a, b)| near(a, b, reach, 0, &mut left).is_some())
                            || runs_into(&a2, &b1, reach, 0, &mut left)
                            || runs_into(&b2, &a1, reach, 0, &mut left)
                    }
                    (true, false) => runs_into(a, b, reach, 0, &mut left),
                    (false, true) => runs_into(b, a, reach, 0, &mut left),
                } {
                    return true;
                }
            }
        }
        false
    }

    /// Whether the curve ends where it starts.
    pub fn is_closed(&self) -> bool {
        self.point(self.domain.0).distance(self.point(self.domain.1)) <= Tolerance::DEFAULT.linear
    }

    /// Two points of two curves in the `xy` plane within `reach` of each other, away from every point of `except` by more
    /// than `clear`: `None` proves that there are none.
    pub fn meeting(&self, o: &NurbsCurve, reach: f64, except: &[Point3], clear: f64) -> Option<(Point3, Point3)> {
        let mut left = MAX_COMPARED;
        let mut open: Vec<(Bezier, Bezier, u32)> = Vec::new();
        for a in self.pieces.iter() {
            open.extend(o.pieces.iter().map(|b| (a.clone(), b.clone(), 0)));
        }
        while let Some((a, b, depth)) = open.pop() {
            let (ba, bb) = (a.bounds(), b.bounds());
            if gap(&ba, &bb) > reach {
                continue;
            }
            // All of both boxes is close to a point where the curves are allowed to meet.
            let corner = |q: Point3, bx: &(Vec3, Vec3)| (bx.0 - q).norm().max((bx.1 - q).norm()) <= clear;
            if except.iter().any(|&q| corner(q, &ba) && corner(q, &bb)) {
                continue;
            }
            left = left.saturating_sub(1);
            let size = (ba.1 - ba.0).norm().max((bb.1 - bb.0).norm());
            if size <= 0.25 * reach || depth >= MAX_DEPTH || left == 0 {
                return Some((a.at(0.5), b.at(0.5)));
            }
            if (ba.1 - ba.0).norm() >= (bb.1 - bb.0).norm() {
                let (a1, a2) = a.halves();
                open.extend([(a1, b.clone(), depth + 1), (a2, b, depth + 1)]);
            } else {
                let (b1, b2) = b.halves();
                open.extend([(a.clone(), b1, depth + 1), (a, b2, depth + 1)]);
            }
        }
        None
    }
}

/// The distance between two boxes.
fn gap(a: &(Vec3, Vec3), b: &(Vec3, Vec3)) -> f64 {
    let out = |al: f64, ah: f64, bl: f64, bh: f64| (bl - ah).max(al - bh).max(0.0);
    Vec3::new(out(a.0.x, a.1.x, b.0.x, b.1.x), out(a.0.y, a.1.y, b.0.y, b.1.y), out(a.0.z, a.1.z, b.0.z, b.1.z)).norm()
}

fn directions(b: &Bezier) -> Vec<Vec2> {
    let [x, y, _] = b.hodograph();
    x.into_iter().zip(y).map(|(x, y)| Vec2::new(x, y)).collect()
}

/// Two pieces within `reach` of each other.
fn near(a: &Bezier, b: &Bezier, reach: f64, depth: u32, left: &mut usize) -> Option<()> {
    let (ba, bb) = (a.bounds(), b.bounds());
    if gap(&ba, &bb) > reach {
        return None;
    }
    *left = left.saturating_sub(1);
    let (sa, sb) = ((ba.1 - ba.0).norm(), (bb.1 - bb.0).norm());
    if sa.max(sb) <= 0.25 * reach || depth >= MAX_DEPTH || *left == 0 {
        return Some(());
    }
    if sa >= sb {
        let (a1, a2) = a.halves();
        near(&a1, b, reach, depth + 1, left).or_else(|| near(&a2, b, reach, depth + 1, left))
    } else {
        let (b1, b2) = b.halves();
        near(a, &b1, reach, depth + 1, left).or_else(|| near(a, &b2, reach, depth + 1, left))
    }
}

/// Whether a piece meets itself: one that never turns by half a turn does not.
fn turns_back(b: &Bezier, reach: f64, depth: u32, left: &mut usize) -> bool {
    if one_side(&directions(b)) {
        return false;
    }
    *left = left.saturating_sub(1);
    if depth >= MAX_DEPTH || *left == 0 {
        return true;
    }
    let (one, two) = b.halves();
    let closed = depth == 0 && one.at(0.0).distance(two.at(1.0)) <= reach;
    if turns_back(&one, reach, depth + 1, left) || turns_back(&two, reach, depth + 1, left) {
        return true;
    }
    if closed {
        let ((a1, a2), (b1, b2)) = (one.halves(), two.halves());
        return [(&a1, &b1), (&a2, &b2)].into_iter().any(|(a, b)| near(a, b, reach, 0, left).is_some())
            || runs_into(&a2, &b1, reach, depth + 1, left)
            || runs_into(&b2, &a1, reach, depth + 1, left);
    }
    runs_into(&one, &two, reach, depth + 1, left)
}

/// Whether a piece and the one that runs on from it meet anywhere else.
fn runs_into(a: &Bezier, b: &Bezier, reach: f64, depth: u32, left: &mut usize) -> bool {
    let mut both = directions(a);
    both.extend(directions(b));
    if one_side(&both) {
        return false;
    }
    *left = left.saturating_sub(1);
    if depth >= MAX_DEPTH || *left == 0 {
        return true;
    }
    let ((a1, a2), (b1, b2)) = (a.halves(), b.halves());
    [(&a1, &b1), (&a1, &b2), (&a2, &b2)].into_iter().any(|(a, b)| near(a, b, reach, 0, left).is_some()) || runs_into(&a2, &b1, reach, depth + 1, left)
}
