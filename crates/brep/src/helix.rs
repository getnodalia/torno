// SPDX-License-Identifier: MIT OR Apache-2.0
//! Spirals and helicoids: what is straight or flat in cylindrical coordinates.
//!
//! With `e(t) = cos t · x + sin t · y` in a [`Frame`]:
//!
//! * a [`Spiral`] is `o + (r₀ + r′t)·e(t) + (z₀ + z′t)·z`: a helix when `r′ = 0`, the spiral of Archimedes in a plane when
//!   `z′ = 0`, and otherwise a spiral on a cone;
//! * a [`Helicoid`] is the surface of a straight line in the half-plane through the axis that turns about it while it moves evenly
//!   along it, away from it, or both: `S(u, v) = o + (r₀ + r′u + a·v)·e(u) + (z₀ + z′u + b·v)·z` with `a² + b² = 1`.
//!
//! In the coordinates `(angle, radius, height)` the first is a straight line and the second a plane, and so are the coaxial
//! cylinders and cones, the planes square to the axis and the planes through it. So everything that such surfaces cut out of
//! each other is known in closed form, which is what [`crate::thread`] uses. Neither is periodic: a turn on, the line is
//! elsewhere.

use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec2, Vec3, nearest_periodic};
use std::f64::consts::TAU;

/// Most steps of the search for the nearest point of a helicoid.
const MAX_STEPS: usize = 40;

/// `(r₀ + r′t)·e(t) + (z₀ + z′t)·z` about the axis of `frame`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spiral {
    pub frame: Frame,
    /// The radius at `t = 0` and what it grows by per radian.
    pub radius: f64,
    pub widening: f64,
    /// The height at `t = 0` and what it grows by per radian.
    pub height: f64,
    pub rise: f64,
}

/// The surface of a straight line that turns about the axis of `frame` and moves on evenly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Helicoid {
    pub frame: Frame,
    pub radius: f64,
    pub widening: f64,
    pub height: f64,
    pub rise: f64,
    /// The direction of the line: outwards and along the axis, of length one.
    pub line: Vec2,
}

fn finite(values: &[f64], what: &str) -> Result<()> {
    if values.iter().any(|v| !v.is_finite()) {
        return Err(BrepError::non_finite(what));
    }
    if values.iter().any(|v| v.abs() > crate::curve::MAX_SIZE) {
        return Err(BrepError::OutOfRange(format!("a {what} beyond the supported extent")));
    }
    Ok(())
}

/// `e(t)` and its derivative.
fn turn(f: &Frame, t: f64) -> (Vec3, Vec3) {
    let (s, c) = t.sin_cos();
    (f.x * c + f.y * s, f.y * c - f.x * s)
}

impl Spiral {
    pub fn new(frame: Frame, radius: f64, widening: f64, height: f64, rise: f64) -> Result<Spiral> {
        frame.validate()?;
        finite(&[radius, widening, height, rise], "spiral")?;
        Ok(Spiral { frame, radius, widening, height, rise })
    }

    pub fn point(&self, t: f64) -> Point3 {
        self.frame.origin + turn(&self.frame, t).0 * (self.radius + self.widening * t) + self.frame.z * (self.height + self.rise * t)
    }

    /// `P(t), P′(t), …` up to `order`.
    pub fn derivatives(&self, t: f64, order: usize) -> Vec<Vec3> {
        let (e, f) = turn(&self.frame, t);
        // The derivatives of e(t) come round after four.
        let nth = |k: usize| match k % 4 {
            0 => e,
            1 => f,
            2 => -e,
            _ => -f,
        };
        let r = self.radius + self.widening * t;
        let of = |k: usize| match k {
            0 => self.point(t),
            k => {
                let along = if k == 1 { self.frame.z * self.rise } else { Vec3::ZERO };
                nth(k) * r + nth(k - 1) * (k as f64 * self.widening) + along
            }
        };
        (0..=order).map(of).collect()
    }

    /// The largest distance from the axis between two parameters.
    pub fn widest(&self, t0: f64, t1: f64) -> f64 {
        (self.radius + self.widening * t0).abs().max((self.radius + self.widening * t1).abs())
    }
}

impl Helicoid {
    pub fn new(frame: Frame, radius: f64, widening: f64, height: f64, rise: f64, line: Vec2) -> Result<Helicoid> {
        frame.validate()?;
        finite(&[radius, widening, height, rise, line.x, line.y], "helicoid")?;
        let length = line.norm();
        if length <= 1.0e-12 {
            return Err(BrepError::degenerate("the line of a helicoid has no direction"));
        }
        Ok(Helicoid { frame, radius, widening, height, rise, line: line * (1.0 / length) })
    }

    /// The distance from the axis and the height at `(u, v)`.
    fn section(&self, u: f64, v: f64) -> Vec2 {
        Vec2::new(self.radius + self.widening * u + self.line.x * v, self.height + self.rise * u + self.line.y * v)
    }

    pub fn point(&self, u: f64, v: f64) -> Point3 {
        let at = self.section(u, v);
        self.frame.origin + turn(&self.frame, u).0 * at.x + self.frame.z * at.y
    }

    /// `(Sᵤ, Sᵥ)`.
    pub fn partials(&self, u: f64, v: f64) -> (Vec3, Vec3) {
        let (e, f) = turn(&self.frame, u);
        let z = self.frame.z;
        (e * self.widening + f * self.section(u, v).x + z * self.rise, e * self.line.x + z * self.line.y)
    }

    /// The parameters of the point nearest to `p`: exact for a point on the surface at a positive distance from the axis,
    /// where they come from the half-plane through `p`, and otherwise the foot of a perpendicular near the best of the points
    /// in that half-plane.
    pub fn nearest(&self, p: Point3) -> Vec2 {
        let l = self.frame.to_local(p);
        let at = Vec2::new(l.x.hypot(l.y), l.z);
        let angle = if at.x > 1.0e-300 { l.y.atan2(l.x) } else { 0.0 };
        // In that half-plane the surface is a row of parallel lines, one for each turn.
        let across = Vec2::new(-self.line.y, self.line.x);
        let start = Vec2::new(self.radius, self.height);
        let per_radian = across.dot(Vec2::new(self.widening, self.rise));
        let u = if per_radian.abs() > 1.0e-12 { nearest_periodic(angle, across.dot(at - start) / per_radian, TAU) } else { angle };
        let v = (at - self.section(u, 0.0)).dot(self.line);
        let mut best = (Vec2::new(u, v), self.point(u, v).distance(p));
        for _ in 0..MAX_STEPS {
            if best.1 <= 1.0e-12 * (1.0 + at.x) {
                break;
            }
            let (su, sv) = self.partials(best.0.x, best.0.y);
            let d = p - self.point(best.0.x, best.0.y);
            let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
            let det = e * g - f * f;
            if !(det > 1.0e-20 * e * g) {
                break;
            }
            let step = Vec2::new((g * su.dot(d) - f * sv.dot(d)) / det, (e * sv.dot(d) - f * su.dot(d)) / det);
            // Halved until it brings the point nearer.
            let mut scale = 1.0;
            let mut better = None;
            while scale > 1.0e-3 && better.is_none() {
                let to = best.0 + step * scale;
                let distance = self.point(to.x, to.y).distance(p);
                better = (distance < best.1).then_some((to, distance));
                scale *= 0.5;
            }
            let Some(next) = better else { break };
            let gained = best.1 - next.1;
            best = next;
            if gained <= 1.0e-13 * best.1 {
                break;
            }
        }
        best.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Frame {
        Frame::new(Vec3::new(1.0, -2.0, 3.0), Vec3::new(0.3, 0.5, 1.0), Some(Vec3::X)).unwrap()
    }

    #[test]
    fn the_derivatives_of_a_spiral_are_those_of_its_points() {
        for (widening, rise) in [(0.0, 0.3), (0.4, 0.0), (-0.2, 0.7)] {
            let s = Spiral::new(frame(), 5.0, widening, 1.0, rise).unwrap();
            for i in 0..20 {
                let (t, h) = (f64::from(i) * 0.7 - 5.0, 1.0e-5);
                let d = s.derivatives(t, 3);
                for k in 0..3 {
                    let slope = (s.derivatives(t + h, k)[k] - s.derivatives(t - h, k)[k]) / (2.0 * h);
                    assert!(slope.distance(d[k + 1]) < 1.0e-7, "derivative {} at {t}", k + 1);
                }
            }
        }
        assert!(Spiral::new(frame(), f64::NAN, 0.0, 0.0, 0.0).is_err());
    }

    #[test]
    fn a_helicoid_gives_back_the_parameters_of_its_points_on_the_right_turn() {
        for line in [Vec2::new(1.0, 0.5), Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.1)] {
            let s = Helicoid::new(frame(), 5.0, 0.05, 1.0, -0.25, line).unwrap();
            for i in 0..40 {
                for j in 0..5 {
                    let at = Vec2::new(f64::from(i) * 0.9 - 14.0, f64::from(j) * 0.4 - 0.8);
                    let (p, h) = (s.point(at.x, at.y), 1.0e-6);
                    assert!((s.nearest(p) - at).norm() < 1.0e-9, "{at:?} came back as {:?}", s.nearest(p));
                    let (su, sv) = s.partials(at.x, at.y);
                    assert!(su.distance((s.point(at.x + h, at.y) - s.point(at.x - h, at.y)) / (2.0 * h)) < 1.0e-7);
                    assert!(sv.distance((s.point(at.x, at.y + h) - s.point(at.x, at.y - h)) / (2.0 * h)) < 1.0e-7);
                    // Off the surface, the foot of a perpendicular.
                    let normal = su.cross(sv).normalized().unwrap();
                    let foot = s.nearest(p + normal * 0.05);
                    assert!(s.point(foot.x, foot.y).distance(p) < 1.0e-6);
                }
            }
        }
        assert!(Helicoid::new(frame(), 5.0, 0.0, 0.0, 1.0, Vec2::ZERO).is_err());
    }
}
