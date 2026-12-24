// SPDX-License-Identifier: MIT OR Apache-2.0
//! Surfaces swept by a planar spline: along a straight line ([`Extrusion`]) and round an axis ([`Revolution`]).
//!
//! | surface | `S(u, v)`, with the spline `C` in the `xy` plane of its own | domain |
//! |---|---|---|
//! | extrusion | `o + Cₓ(u)·x + C_y(u)·y + v·z` | `u` as the spline, `v ∈ ℝ` |
//! | revolution | `o + Cₓ(v)·e(u) + C_y(v)·z`, `e(u) = cos u · x + sin u · y` | `u` periodic 2π, `v` as the spline |
//!
//! A spline that ends where it starts makes its parameter periodic. The natural normals `Sᵤ × Sᵥ` point to the
//! right of the spline as it runs. Both reduce what is asked of them (the nearest point above all) to the same question about
//! the planar spline, which has an exact answer; a general NURBS surface has none.
//!
//! The spline must be smooth, never stop and not meet itself, and one that is revolved stays off the axis.

use crate::bernstein::{derivative, sum, zeros};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec2, Vec3};
use crate::nurbs::NurbsCurve;
use crate::tol::Tolerance;

/// The least [`NurbsCurve::evenness`] of a spline that is swept.
const LEAST_EVENNESS: f64 = 1.0e-4;
/// Samples of every piece of a spline that its greatest curvature is read from.
const CURVATURE_SAMPLES: usize = 16;

/// A smooth curve in a plane, by coordinates in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Generator {
    curve: NurbsCurve,
    /// The length of its domain when it is closed.
    period: Option<f64>,
}

impl Generator {
    fn new(curve: NurbsCurve) -> Result<Generator> {
        if curve.control_points().iter().any(|p| p.z.abs() > Tolerance::DEFAULT.linear) {
            return Err(BrepError::invalid("a spline to sweep must lie in the plane it is given in"));
        }
        let flat = curve.control_points().iter().map(|p| Vec3::new(p.x, p.y, 0.0)).collect();
        let curve = NurbsCurve::new(curve.degree(), curve.knots().to_vec(), flat, curve.weights().to_vec())?;
        smooth(&curve)?;
        let (lo, hi) = curve.domain();
        let period = curve.is_closed().then_some(hi - lo);
        if period.is_some() {
            let (a, b) = (curve.derivatives(hi, 1)[1], curve.derivatives(lo, 1)[1]);
            if crate::math::angle_between(a, b).is_none_or(|x| x > 1.0e-6) {
                return Err(BrepError::unsupported("a closed spline with a corner where it closes"));
            }
        }
        Ok(Generator { curve, period })
    }

    pub fn curve(&self) -> &NurbsCurve {
        &self.curve
    }

    pub fn period(&self) -> Option<f64> {
        self.period
    }

    /// A parameter of the spline for one that ran on round it.
    fn wrapped(&self, t: f64) -> f64 {
        let (lo, hi) = self.curve.domain();
        match self.period {
            Some(p) if t < lo || t > hi => lo + (t - lo).rem_euclid(p),
            _ => t,
        }
    }

    fn at(&self, t: f64) -> Vec3 {
        self.curve.point(self.wrapped(t))
    }

    fn slope(&self, t: f64) -> Vec3 {
        self.curve.derivatives(self.wrapped(t), 1)[1]
    }

    fn nearest(&self, p: Vec2) -> f64 {
        let (lo, hi) = self.curve.domain();
        self.curve.nearest(Vec3::new(p.x, p.y, 0.0), lo, hi)
    }

    /// The parameters between `a` and `b` where the spline goes from one piece to the next, in increasing order.
    pub fn breaks(&self, a: f64, b: f64) -> Vec<f64> {
        let (a, b) = (a.min(b), a.max(b));
        let (lo, hi) = self.curve.domain();
        let ends = self.curve.pieces().iter().map(|p| p.from);
        let mut out: Vec<f64> = match self.period {
            None => ends.chain([hi]).collect(),
            Some(p) => {
                let (first, last) = (((a - lo) / p).floor() as i64, ((b - lo) / p).ceil() as i64);
                (first..=last.min(first + 8)).flat_map(|k| ends.clone().map(move |t| t + k as f64 * p)).collect()
            }
        };
        out.retain(|&t| t > a && t < b);
        out
    }

    /// The longest step of the parameter whose chord stays within `chord` of the spline, by samples of its curvature.
    pub fn step(&self, chord: f64) -> f64 {
        let mut step = f64::INFINITY;
        for b in self.curve.pieces() {
            step = step.min(0.25 * (b.to - b.from));
            for i in 0..=CURVATURE_SAMPLES {
                let d = self.curve.derivatives(b.from + (b.to - b.from) * i as f64 / CURVATURE_SAMPLES as f64, 2);
                let bend = d[1].cross(d[2]).norm() / d[1].norm();
                if bend > 0.0 {
                    step = step.min((8.0 * chord / bend).sqrt());
                }
            }
        }
        step
    }

    /// The greatest speed at the pieces' ends and middles.
    pub fn speed(&self) -> f64 {
        self.curve.pieces().iter().flat_map(|b| [b.from, 0.5 * (b.from + b.to)]).map(|t| self.slope(t).norm()).fold(0.0, f64::max)
    }
}

/// Refuse a planar spline that stops, turns a corner or meets itself.
pub fn smooth(curve: &NurbsCurve) -> Result<()> {
    if !(curve.evenness() >= LEAST_EVENNESS) {
        return Err(BrepError::unsupported("a spline that stops or turns a corner on its way (split it there)"));
    }
    if curve.meets_itself(2.0 * Tolerance::DEFAULT.linear) {
        return Err(BrepError::topology("a spline crosses or touches itself"));
    }
    Ok(())
}

/// The least and the greatest `x` of a planar spline.
pub fn extent_x(curve: &NurbsCurve) -> (f64, f64) {
    let mut out = (f64::INFINITY, f64::NEG_INFINITY);
    for b in curve.pieces() {
        for s in b.turning_x().into_iter().chain([0.0, 1.0]) {
            let x = b.at(s).x;
            out = (out.0.min(x), out.1.max(x));
        }
    }
    out
}

impl crate::nurbs::bezier::Bezier {
    /// Where `x` has an extremum.
    fn turning_x(&self) -> Vec<f64> {
        let ([x, ..], w) = self.homogeneous();
        // (x/w)′ = 0 where x′w − xw′ = 0.
        let up = crate::bernstein::product(&derivative(x), w);
        let down = crate::bernstein::product(x, &derivative(w));
        zeros(&sum(&[(1.0, &up), (-1.0, &down)]))
    }
}

/// A spline swept along the `z` axis of a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Extrusion {
    pub frame: Frame,
    pub base: Generator,
}

impl Extrusion {
    /// `curve` is in coordinates of `frame`, in its `xy` plane.
    pub fn new(frame: Frame, curve: NurbsCurve) -> Result<Extrusion> {
        frame.validate()?;
        Ok(Extrusion { frame, base: Generator::new(curve)? })
    }

    pub fn point(&self, u: f64, v: f64) -> Point3 {
        self.frame.to_world(self.base.at(u) + Vec3::Z * v)
    }

    pub fn partials(&self, u: f64, _v: f64) -> (Vec3, Vec3) {
        let d = self.base.slope(u);
        (self.frame.x * d.x + self.frame.y * d.y, self.frame.z)
    }

    /// The parameters of the point nearest to `p`.
    pub fn nearest(&self, p: Point3) -> Vec2 {
        let l = self.frame.to_local(p);
        Vec2::new(self.base.nearest(Vec2::new(l.x, l.y)), l.z)
    }

    /// The signed distance of `p` from the surface run on straight beyond the ends of its spline, positive on the side of the
    /// natural normal.
    pub fn offset(&self, p: Point3) -> f64 {
        let l = self.frame.to_local(p);
        let q = Vec3::new(l.x, l.y, 0.0);
        let u = self.base.nearest(Vec2::new(l.x, l.y));
        let off = |t: f64, along: bool| {
            let (d, out) = (q - self.base.at(t), self.base.slope(t));
            // The normal is to the right.
            let side = (d.x * out.y - d.y * out.x) / out.norm();
            if along { side } else { d.norm().copysign(side) }
        };
        let mut best = off(u, false);
        if self.base.period.is_none() {
            let (lo, hi) = self.base.curve.domain();
            for (t, sign) in [(lo, -1.0), (hi, 1.0)] {
                let beyond = (q - self.base.at(t)).dot(self.base.slope(t)) * sign > 0.0;
                let side = off(t, true);
                if beyond && side.abs() < best.abs() {
                    best = side;
                }
            }
        }
        best
    }

    /// The natural normal at the point nearest to `p`, and how fast the surface bends towards it along the spline.
    pub fn bend(&self, p: Point3) -> (Vec3, f64) {
        let u = self.nearest(p).x;
        let d = self.base.curve.derivatives(self.base.wrapped(u), 2);
        let n = Vec3::new(d[1].y, -d[1].x, 0.0) / d[1].norm();
        (self.frame.x * n.x + self.frame.y * n.y, d[2].dot(n) / d[1].norm_sq())
    }

    /// The spline in the world.
    pub fn section(&self) -> Result<NurbsCurve> {
        self.base.curve.moved(&crate::math::Transform::between_frames(&Frame::WORLD, &self.frame))
    }

    /// Whether `other` is this surface within `tol`, either way round: both splines whole.
    pub fn is_same(&self, other: &Extrusion, tol: f64) -> bool {
        let lies = |a: &Extrusion, b: &Extrusion| {
            a.base.curve.pieces().iter().all(|piece| {
                let n = 4 * a.base.curve.degree() + 1;
                (0..=n).all(|i| {
                    let t = piece.from + (piece.to - piece.from) * i as f64 / n as f64;
                    let p = a.point(t, 0.0);
                    let q = b.nearest(p);
                    b.point(q.x, q.y).distance(p) <= tol
                })
            })
        };
        self.frame.z.cross(other.frame.z).norm() <= Tolerance::DEFAULT.angular && lies(self, other) && lies(other, self)
    }
}

/// A spline turned about the `z` axis of a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Revolution {
    pub frame: Frame,
    /// By distance from the axis and height along it.
    pub base: Generator,
}

impl Revolution {
    /// `curve` is `(distance from the axis, height, 0)`; the distance is positive all along.
    pub fn new(frame: Frame, curve: NurbsCurve) -> Result<Revolution> {
        frame.validate()?;
        let base = Generator::new(curve)?;
        if !(extent_x(&base.curve).0 > Tolerance::DEFAULT.linear) {
            return Err(BrepError::unsupported("a spline that reaches the axis it is revolved about"));
        }
        Ok(Revolution { frame, base })
    }

    fn out(&self, u: f64) -> Vec3 {
        let (s, c) = u.sin_cos();
        self.frame.x * c + self.frame.y * s
    }

    pub fn point(&self, u: f64, v: f64) -> Point3 {
        let q = self.base.at(v);
        self.frame.origin + self.out(u) * q.x + self.frame.z * q.y
    }

    pub fn partials(&self, u: f64, v: f64) -> (Vec3, Vec3) {
        let (q, d) = (self.base.at(v), self.base.slope(v));
        let (s, c) = u.sin_cos();
        ((self.frame.y * c - self.frame.x * s) * q.x, self.out(u) * d.x + self.frame.z * d.y)
    }

    /// The parameters of the point nearest to `p`.
    pub fn nearest(&self, p: Point3) -> Vec2 {
        let l = self.frame.to_local(p);
        let from_axis = l.x.hypot(l.y);
        let u = if from_axis > 1.0e-300 { l.y.atan2(l.x) } else { 0.0 };
        Vec2::new(u, self.base.nearest(Vec2::new(from_axis, l.z)))
    }

    /// The greatest distance from the axis.
    pub fn widest(&self) -> f64 {
        extent_x(&self.base.curve).1
    }
}
