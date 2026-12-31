// SPDX-License-Identifier: MIT OR Apache-2.0
//! The geometry the arrangement needs of a curve and of a surface: crossings with planes and
//! surfaces, extremes, tangents and curvatures, all to rounding and not to a sampling step.

use super::scene::Bounds;
use crate::crossing::{Meets, height_turns, keeps_clear, meets, ray_through};
use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec3, nearest_periodic};
use crate::quartic::Quartic;
use crate::surface::{Cylinder, Plane, Surface};
use crate::swept::Extrusion;
use std::f64::consts::{PI, TAU};

/// A line that leaves the direction of an extruded spline by less than this but is not along it is not followed over it.
const LEAST_LEAN: f64 = 1.0e-6;

/// The distance from a plane (mm) at which a curve turns back is zero when it is less than this.
const IN_PLANE: f64 = 1.0e-10;

/// A bounded piece of a curve.
#[derive(Debug, Clone)]
pub(super) struct Span {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
}

/// `centre + x cos t + y sin t`: a circle or an ellipse.
fn conic(curve: &Curve) -> Option<(Vec3, Vec3, Vec3)> {
    match curve {
        Curve::Circle(c) => Some((c.frame.origin, c.frame.x * c.radius, c.frame.y * c.radius)),
        Curve::Ellipse(e) => Some((e.frame.origin, e.frame.x * e.major, e.frame.y * e.minor)),
        _ => None,
    }
}

impl Span {
    pub fn point(&self, t: f64) -> Point3 {
        self.curve.point(t)
    }

    pub fn at(&self, fraction: f64) -> f64 {
        self.t0 + (self.t1 - self.t0) * fraction
    }

    pub fn middle(&self) -> Point3 {
        self.point(self.at(0.5))
    }

    /// The unit tangent and the curvature vector at `t`.
    pub fn bend(&self, t: f64) -> (Vec3, Vec3) {
        let d = self.curve.derivatives(t, 2);
        let (d1, d2) = (d[1], d[2]);
        let speed2 = d1.norm_sq();
        let tangent = d1 / speed2.sqrt();
        (tangent, (d2 - tangent * d2.dot(tangent)) / speed2)
    }

    /// The direction in which the span leaves its start (or its end, backwards), and its curvature there.
    pub fn departure(&self, forward: bool) -> (Vec3, Vec3) {
        let (t, k) = self.bend(if forward { self.t0 } else { self.t1 });
        (if forward { t } else { -t }, k)
    }

    /// The parameters strictly inside the span where `P(t)·m` is extreme.
    ///
    /// For a spline, the places where one piece of it ends and the next begins are among them.
    pub fn turns(&self, m: Vec3) -> Vec<f64> {
        if let Curve::Nurbs(n) = &self.curve {
            return height_turns(n, m, self.t0, self.t1);
        }
        if let Curve::Quartic(q) = &self.curve {
            return self.turns_of(q, m);
        }
        let Some((_, x, y)) = conic(&self.curve) else { return Vec::new() };
        let (a, b) = (x.dot(m), y.dot(m));
        if a.hypot(b) <= 1.0e-14 * x.norm().max(y.norm()) {
            return Vec::new();
        }
        let first = b.atan2(a);
        let mut k = ((self.t0 - first) / PI).floor();
        let mut out = Vec::new();
        while first + k * PI < self.t1 {
            let t = first + k * PI;
            if t > self.t0 {
                out.push(t);
            }
            k += 1.0;
        }
        out
    }

    /// [`Span::turns`] of a space curve: a change of sign of the slope between two marks, or a pair of them on
    /// either side of the place where the slope itself turns.
    fn turns_of(&self, q: &Quartic, m: Vec3) -> Vec<f64> {
        let slope = |t: f64| q.jet(t)[1].dot(m);
        let bend = |t: f64| q.jet(t)[2].dot(m);
        let marks: Vec<(f64, f64, f64)> = q.marks(self.t0, self.t1).into_iter().map(|t| (t, slope(t), bend(t))).collect();
        let mut out = Vec::new();
        for w in marks.windows(2) {
            let ((a, sa, ba), (b, sb, bb)) = (w[0], w[1]);
            if (sa >= 0.0) != (sb >= 0.0) {
                out.extend(zero(&slope, a, b));
            } else if (ba >= 0.0) != (bb >= 0.0)
                && let Some(t) = zero(&bend, a, b)
                && (slope(t) >= 0.0) != (sa >= 0.0)
            {
                out.extend(zero(&slope, a, t));
                out.extend(zero(&slope, t, b));
            }
        }
        out.retain(|&t| t > self.t0 && t < self.t1);
        out
    }

    /// The largest value of `P(t)·m` and where it is.
    pub fn highest(&self, m: Vec3) -> (f64, f64) {
        let mut best = (f64::NEG_INFINITY, self.t0);
        for t in [self.t0, self.t1].into_iter().chain(self.turns(m)) {
            let h = self.point(t).dot(m);
            if h > best.0 {
                best = (h, t);
            }
        }
        best
    }

    /// A bound of the distance `off` (a norm) from every point of the span.
    pub fn farthest(&self, off: &dyn Fn(Point3) -> f64) -> f64 {
        let ends = off(self.point(self.t0)).max(off(self.point(self.t1)));
        match &self.curve {
            Curve::Line(_) => ends,
            Curve::Circle(c) => off(c.frame.origin) + c.radius,
            Curve::Ellipse(e) => off(e.frame.origin) + e.major,
            Curve::Quartic(q) => {
                let (centre, radius) = q.ball();
                off(centre) + radius
            }
            Curve::Spiral(s) => {
                let on_axis = |t: f64| off(s.frame.origin + s.frame.z * (s.height + s.rise * t));
                on_axis(self.t0).max(on_axis(self.t1)) + s.widest(self.t0, self.t1)
            }
            // It stays within the hull of its control points.
            Curve::Nurbs(n) => n.control_points().iter().map(|&p| off(p)).fold(ends, f64::max),
        }
    }

    pub fn bounds(&self) -> Bounds {
        let mut points = vec![self.point(self.t0), self.point(self.t1)];
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            points.extend(self.turns(axis).into_iter().map(|t| self.point(t)));
        }
        Bounds::of(points.into_iter())
    }

    /// Where the span crosses the plane through `o` with normal `m`. `g0` and `g1` are the signed distances of
    /// its two ends: the caller gives those of the end points it uses for all the curves that meet
    /// there, and zero counts as positive, so that a plane through a common end point is seen to
    /// pass it on one side by all of them.
    pub fn crossings(&self, o: Point3, m: Vec3, g0: f64, g1: f64) -> Vec<f64> {
        let mut out = Vec::new();
        if let Curve::Quartic(_) | Curve::Nurbs(_) = &self.curve {
            let above = |t: f64| (self.point(t) - o).dot(m);
            // A curve that runs in the plane is not seen to cross it over and over by rounding.
            let level = |t: f64| Some(above(t)).filter(|g| g.abs() > IN_PLANE).unwrap_or(0.0);
            let mut stops = vec![(self.t0, g0)];
            stops.extend(self.turns(m).into_iter().map(|t| (t, level(t))));
            stops.push((self.t1, g1));
            for w in stops.windows(2) {
                let ((s, gs), (t, gt)) = (w[0], w[1]);
                if (gs >= 0.0) != (gt >= 0.0) {
                    // An end point's own distance can have the other sign than the one it is given; the crossing is there then.
                    let end = if above(s).abs() <= above(t).abs() { s } else { t };
                    out.push(zero(&above, s, t).unwrap_or(end));
                }
            }
            return out;
        }
        match conic(&self.curve) {
            None => {
                if (g0 >= 0.0) != (g1 >= 0.0) {
                    let (a, b) = ((self.point(self.t0) - o).dot(m), (self.point(self.t1) - o).dot(m));
                    let f = if a == b { 0.5 } else { (a / (a - b)).clamp(0.0, 1.0) };
                    out.push(self.at(f));
                }
            }
            Some((c, x, y)) => {
                let (a, b, e) = (x.dot(m), y.dot(m), (c - o).dot(m));
                let r = a.hypot(b);
                if e.abs() > r && (g0 >= 0.0) == (g1 >= 0.0) {
                    return out; // the plane misses the whole conic
                }
                let mut stops = vec![(self.t0, g0)];
                stops.extend(self.turns(m).into_iter().map(|t| (t, (self.point(t) - o).dot(m))));
                stops.push((self.t1, g1));
                let phase = b.atan2(a);
                for w in stops.windows(2) {
                    let ((s, gs), (t, gt)) = (w[0], w[1]);
                    if (gs >= 0.0) == (gt >= 0.0) {
                        continue;
                    }
                    // r cos(t − phase) + e = 0, on a stretch where the left side is monotone.
                    let open = if r > 0.0 { (-e / r).clamp(-1.0, 1.0).acos() } else { 0.0 };
                    let middle = 0.5 * (s + t);
                    let near = |root: f64| nearest_periodic(root, middle, TAU);
                    let (p, q) = (near(phase + open), near(phase - open));
                    let root = if (p - middle).abs() <= (q - middle).abs() { p } else { q };
                    out.push(root.clamp(s, t));
                }
            }
        }
        out
    }

    /// The parameter in the span nearest to `p` and the distance. For an ellipse or a space curve and a point well off it this is
    /// only a point near it, whose distance is an upper bound.
    pub fn closest(&self, p: Point3) -> (f64, f64) {
        let Some((c, x, y)) = conic(&self.curve) else {
            let t = match &self.curve {
                Curve::Line(l) => (p - l.origin).dot(l.direction).clamp(self.t0, self.t1),
                Curve::Quartic(q) => return self.nearest_of(p, q.parameter(p)),
                _ => return self.curve.closest_point(p, self.t0, self.t1).map_or((self.t0, f64::INFINITY), |c| (c.t, c.distance)),
            };
            return (t, self.point(t).distance(p));
        };
        let d = p - c;
        let mut t = (d.dot(y) / y.norm_sq()).atan2(d.dot(x) / x.norm_sq());
        if matches!(self.curve, Curve::Ellipse(_)) {
            for _ in 0..12 {
                let (s, co) = t.sin_cos();
                let (off, d1, d2) = (x * co + y * s - d, y * co - x * s, -(x * co + y * s));
                let slope = d1.norm_sq() + off.dot(d2);
                let step = off.dot(d1) / if slope > 0.0 { slope } else { d1.norm_sq() };
                t -= step.clamp(-0.5, 0.5);
                if step.abs() < 1.0e-15 {
                    break;
                }
            }
        }
        self.nearest_of(p, t)
    }

    /// The nearest to `p` of the two ends and of the point at `t`, a whole number of turns away, if the span has it.
    fn nearest_of(&self, p: Point3, t: f64) -> (f64, f64) {
        let t = self.t0 + (t - self.t0).rem_euclid(TAU);
        let distance = |t: f64| self.point(t).distance(p);
        let mut best = (self.t0, distance(self.t0));
        for t in [Some(self.t1), (t < self.t1).then_some(t)].into_iter().flatten() {
            let near = distance(t);
            if near < best.1 {
                best = (t, near);
            }
        }
        best
    }

    /// Whether two spans with the same ends run within `tol` of each other.
    pub fn runs_along(&self, other: &Span, tol: f64) -> bool {
        let near = |a: &Span, b: &Span| [0.25, 0.5, 0.75].iter().all(|&f| b.closest(a.point(a.at(f))).1 <= tol);
        near(self, other) && near(other, self)
    }

    /// The parameters where the span meets `surface`: where it crosses, and where it comes within `touch` without
    /// crossing (or crosses twice without getting farther than that in between), which counts as one contact.
    /// `None` when the whole span lies on the surface within `tol`. Refused: a curve that may meet an extruded spline
    /// where it cannot be told how.
    pub fn contacts(&self, surface: &Surface, touch: f64, tol: f64) -> Result<Option<Vec<f64>>> {
        if let Surface::Extrusion(e) = surface {
            return self.contacts_extruded(e, touch, tol);
        }
        if let Curve::Nurbs(n) = &self.curve
            && let Some(meets) = meets(n, (self.t0, self.t1), surface, touch, false)?
        {
            return Ok(match meets {
                Meets::Along => None,
                Meets::At(places) => Some(places.into_iter().map(|p| p.0).collect()),
            });
        }
        Ok(self.contacts_sampled(surface, touch, tol))
    }

    /// [`Span::contacts`] with an extruded spline. In its direction, a line is a point or a line and a circle across it is
    /// a circle, so the spline meets them where it meets the plane or the cylinder that they sweep.
    fn contacts_extruded(&self, e: &Extrusion, touch: f64, tol: f64) -> Result<Option<Vec<f64>>> {
        let z = e.frame.z;
        let along = |s: Surface, at: &dyn Fn(Point3) -> f64| -> Result<Option<Vec<f64>>> {
            let base = e.section()?;
            let places = match meets(&base, base.domain(), &s, touch, true)? {
                Some(Meets::At(places)) => places,
                _ => return Err(BrepError::unsupported("an edge along an extruded spline")),
            };
            let mut out: Vec<f64> = places.into_iter().map(|p| at(base.point(p.0))).filter(|&t| t >= self.t0 && t <= self.t1).collect();
            out.sort_by(f64::total_cmp);
            Ok(Some(out))
        };
        match &self.curve {
            Curve::Line(l) => {
                let flat = l.direction - z * l.direction.dot(z);
                if flat.norm() <= 1.0e-9 {
                    let near = [self.t0, self.t1].iter().all(|&t| e.offset(self.point(t)).abs() <= tol);
                    return Ok((!near).then(Vec::new));
                }
                if flat.norm() >= LEAST_LEAN {
                    let frame = Frame::new(l.origin, l.direction.cross(z), None)?;
                    return along(Surface::Plane(Plane { frame }), &|p| (p - l.origin).dot(flat) / flat.norm_sq());
                }
            }
            Curve::Circle(c) if c.frame.z.cross(z).norm() <= 1.0e-9 => {
                let at = |p: Point3| {
                    let d = p - c.frame.origin;
                    self.t0 + (d.dot(c.frame.y).atan2(d.dot(c.frame.x)) - self.t0).rem_euclid(TAU)
                };
                return along(Surface::Cylinder(Cylinder { frame: c.frame, radius: c.radius }), &at);
            }
            _ => {}
        }
        // Nothing exact is known of the others: they lie on it or have to keep clear.
        let mut places: Vec<f64> = (0..=64).map(|i| self.at(f64::from(i) / 64.0)).collect();
        if let Curve::Nurbs(n) = &self.curve {
            let parts = n.pieces().iter().flat_map(|b| (0..=8).map(|i| b.from + (b.to - b.from) * f64::from(i) / 8.0));
            places.extend(parts.filter(|&t| t > self.t0 && t < self.t1));
        }
        if places.into_iter().all(|t| e.offset(self.point(t)).abs() <= tol) {
            return Ok(None);
        }
        let speed = match &self.curve {
            Curve::Line(_) => 1.0,
            Curve::Circle(c) => c.radius,
            Curve::Ellipse(c) => c.major,
            Curve::Quartic(_) | Curve::Spiral(_) | Curve::Nurbs(_) => {
                let at = |i: i32| self.curve.derivative(self.at(f64::from(i) / 64.0)).norm();
                2.0 * (0..=64).map(at).fold(0.0, f64::max)
            }
        };
        if keeps_clear(e, &|t| self.point(t), (self.t0, self.t1), speed, touch) {
            return Ok(Some(Vec::new()));
        }
        Err(BrepError::unsupported("an edge that meets an extruded spline, neither straight nor a circle square to it"))
    }

    fn contacts_sampled(&self, surface: &Surface, touch: f64, tol: f64) -> Option<Vec<f64>> {
        let f = |t: f64| height(surface, self.point(t));
        let slope = |t: f64| gradient(surface, self.point(t)).dot(self.curve.derivative(t));
        let n = match (&self.curve, surface) {
            (Curve::Line(_), Surface::Plane(_)) => 1,
            (Curve::Line(_), Surface::Torus(_)) => 48,
            (Curve::Line(_), _) => 12,
            _ => ((self.t1 - self.t0) * 48.0 / TAU).ceil().clamp(8.0, 64.0) as usize,
        };
        let mut places: Vec<f64> = (0..=n).map(|i| self.at(i as f64 / n as f64)).collect();
        if let Curve::Quartic(q) = &self.curve {
            places.extend(q.marks(self.t0, self.t1));
            places.sort_by(f64::total_cmp);
            places.dedup();
        }
        let samples: Vec<(f64, f64)> = places.into_iter().map(|t| (t, f(t))).collect();
        if samples.iter().all(|s| s.1.abs() <= tol) {
            return None;
        }
        let (mut roots, mut touches) = (Vec::new(), Vec::new());
        for w in samples.windows(2) {
            let mut stops = vec![w[0]];
            if n > 1
                && let Some(t) = zero(&slope, w[0].0, w[1].0)
            {
                let value = f(t);
                stops.push((t, value));
                if value.abs() <= touch {
                    touches.push(t);
                }
            }
            stops.push(w[1]);
            for s in stops.windows(2) {
                roots.extend(zero(&f, s[0].0, s[1].0));
            }
        }
        // The crossings on either side of a touch are the same contact.
        let level = |a: f64, b: f64| (1..8).all(|i| f(a + (b - a) * f64::from(i) / 8.0).abs() <= touch);
        roots.retain(|&r| !touches.iter().any(|&t| level(r, t)));
        roots.extend(touches);
        roots.sort_by(f64::total_cmp);
        Some(roots)
    }
}

/// A zero of `f` between `a` and `b`, when it has different signs there (zero counting as positive).
fn zero(f: &dyn Fn(f64) -> f64, a: f64, b: f64) -> Option<f64> {
    let (mut a, mut b, mut fa, mut fb) = (a, b, f(a), f(b));
    if (fa >= 0.0) == (fb >= 0.0) {
        return None;
    }
    // Regula falsi with the Illinois correction, and bisection when that is slow.
    for i in 0..200 {
        let t = if i % 4 == 3 || fa == fb { 0.5 * (a + b) } else { (a * fb - b * fa) / (fb - fa) };
        let t = t.clamp(a.min(b), a.max(b));
        let ft = f(t);
        if ft == 0.0 || (b - a).abs() <= 1.0e-15 * (1.0 + a.abs().max(b.abs())) {
            return Some(t);
        }
        if (ft >= 0.0) == (fb >= 0.0) {
            (b, fb) = (t, ft);
            fa *= 0.5;
        } else {
            (a, fa) = (b, fb);
            (b, fb) = (t, ft);
        }
    }
    Some(0.5 * (a + b))
}

/// The signed distance of `p` from the surface, positive on the side of the natural normal. A cone counts as its
/// upper nappe only.
pub(crate) fn height(surface: &Surface, p: Point3) -> f64 {
    if let Surface::Extrusion(e) = surface {
        return e.offset(p);
    }
    let Some(f) = surface.frame() else { return f64::NAN };
    let d = p - f.origin;
    let h = d.dot(f.z);
    match surface {
        Surface::Plane(_) => h,
        Surface::Cylinder(c) => (d - f.z * h).norm() - c.radius,
        Surface::Sphere(s) => d.norm() - s.radius,
        Surface::Cone(c) => {
            let (s, co) = c.half_angle.sin_cos();
            let (rho, along) = ((d - f.z * h).norm(), h * co + (d - f.z * h).norm() * s);
            if along < 0.0 { d.norm() } else { rho * co - h * s }
        }
        Surface::Torus(t) => crate::tube::height(t, p),
        _ => f64::NAN,
    }
}

/// The direction in which [`height`] grows fastest: the natural normal of the surface near `p`.
pub(super) fn gradient(surface: &Surface, p: Point3) -> Vec3 {
    let Some(f) = surface.frame() else { return Vec3::ZERO };
    let d = p - f.origin;
    let radial = || {
        let r = d - f.z * d.dot(f.z);
        r.normalized().unwrap_or(f.x)
    };
    match surface {
        Surface::Plane(_) => f.z,
        Surface::Extrusion(e) => e.bend(p).0,
        Surface::Cylinder(_) => radial(),
        Surface::Sphere(_) => d.normalized().unwrap_or(f.z),
        Surface::Cone(c) => {
            let (s, co) = c.half_angle.sin_cos();
            radial() * co - f.z * s
        }
        Surface::Torus(t) => (d - radial() * t.major).normalized().unwrap_or(f.z),
        _ => Vec3::ZERO,
    }
}

/// How fast the surface at `p` bends towards its natural normal along the unit tangent `w`.
pub(super) fn normal_curvature(surface: &Surface, p: Point3, w: Vec3) -> f64 {
    let Some(f) = surface.frame() else { return 0.0 };
    let d = p - f.origin;
    let r = d - f.z * d.dot(f.z);
    let across = |radius: f64| {
        let along = r.normalized().map_or(0.0, |e| w.dot(f.z.cross(e)));
        -along * along / radius
    };
    match surface {
        Surface::Extrusion(e) => {
            let (n, bend) = e.bend(p);
            w.dot(f.z.cross(n)).powi(2) * bend
        }
        Surface::Cylinder(c) => across(c.radius),
        Surface::Sphere(s) => -1.0 / s.radius,
        Surface::Cone(c) => across((r.norm() / c.half_angle.cos()).max(f64::MIN_POSITIVE)),
        Surface::Torus(t) => {
            // Round the tube, and round the axis, where only the part of the bend square to the surface counts.
            let round = r.normalized().map_or(0.0, |e| w.dot(f.z.cross(e)));
            let rho = r.norm().max(f64::MIN_POSITIVE);
            -((w.norm_sq() - round * round) + round * round * (rho - t.major) / rho) / t.minor
        }
        _ => 0.0,
    }
}

/// The parameters of the points where the line `p + t d` meets the surface (its upper nappe, for a cone); `None`
/// when it is too nearly tangent to say.
pub(super) fn ray_hits(surface: &Surface, p: Point3, d: Vec3) -> Option<Vec<f64>> {
    if let Surface::Extrusion(e) = surface {
        return ray_through(e, p, d);
    }
    if let Surface::Torus(t) = surface {
        return Some(crate::tube::ray_hits(t, p, d));
    }
    let f = surface.frame()?;
    let o = p - f.origin;
    let (oz, dz) = (o.dot(f.z), d.dot(f.z));
    let (a, b, c) = match surface {
        Surface::Plane(_) => {
            return if dz.abs() < 1.0e-6 { None } else { Some(vec![-oz / dz]) };
        }
        Surface::Cylinder(s) => {
            let (op, dp) = (o - f.z * oz, d - f.z * dz);
            (dp.norm_sq(), op.dot(dp), (op.norm() - s.radius) * (op.norm() + s.radius))
        }
        Surface::Sphere(s) => (d.norm_sq(), o.dot(d), (o.norm() - s.radius) * (o.norm() + s.radius)),
        Surface::Cone(s) => {
            let (si, co) = s.half_angle.sin_cos();
            let (op, dp) = (o - f.z * oz, d - f.z * dz);
            let rho = op.norm();
            (dp.norm_sq() * co * co - dz * dz * si * si, op.dot(dp) * co * co - oz * dz * si * si, (rho * co - oz * si) * (rho * co + oz * si))
        }
        _ => return None,
    };
    // a t² + 2 b t + c = 0.
    if a.abs() < 1.0e-9 {
        return None;
    }
    let disc = b * b - a * c;
    let size = b * b + (a * c).abs();
    if disc.abs() <= 1.0e-13 * size {
        return None;
    }
    if disc < 0.0 {
        return Some(Vec::new());
    }
    let q = -(b + disc.sqrt().copysign(b));
    let mut out = vec![q / a, if q != 0.0 { c / q } else { 0.0 }];
    if matches!(surface, Surface::Cone(_)) {
        out.retain(|t| oz + t * dz > 0.0);
    }
    Some(out)
}
