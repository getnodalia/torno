// SPDX-License-Identifier: MIT OR Apache-2.0
//! Whether a face on a cone and another face are too far from each other to meet, by their distances from
//! the cone's axis. Boxes say little about the inside of a round face; this is what tells that a hole drilled down a
//! tapered boss does not come near its side.

use super::record::Record;
use super::scene::Face;
use crate::math::{Point3, Vec3};
use crate::surface::{Cone, Surface};
use crate::tol::Tolerance;
use std::f64::consts::PI;

/// Points of a rim looked at to see how far it goes round the axis.
const TURN_SAMPLES: u32 = 64;

/// Bounds of the height along an axis and of the distance from it.
#[derive(Debug, Clone, Copy)]
struct Reach {
    low: f64,
    high: f64,
    near: f64,
    far: f64,
}

/// Whether no point of `f`, a face on the cone `k`, comes within `gap` of `g`. Says no when it cannot tell.
pub(super) fn apart(k: &Cone, f: &Face, g: &Face, on: &Record, gap: f64) -> bool {
    let axis = (k.frame.origin, k.frame.z);
    let (Some((low, high)), Some(other)) = (heights(f, axis), reach(g, on, axis)) else { return false };
    let (low, high) = if holds_the_apex(f, k) { (low.min(0.0), high.max(0.0)) } else { (low, high) };
    // Points within the gap of each other differ by no more than it in height, and in distance from the axis.
    let (low, high) = (low.max(other.low - gap), high.min(other.high + gap));
    if low > high {
        return true;
    }
    let radius = |v: f64| v.abs() * k.tan();
    let near = if low <= 0.0 && high >= 0.0 { 0.0 } else { radius(low).min(radius(high)) };
    let far = radius(low).max(radius(high));
    other.near > far + gap || other.far + gap < near
}

/// The heights a face reaches along an axis, for a surface that has no summit but on its boundary.
fn heights(f: &Face, (o, z): (Point3, Vec3)) -> Option<(f64, f64)> {
    let low = f.rims.iter().map(|r| -r.span.highest(-z).0 - o.dot(z)).fold(f64::INFINITY, f64::min);
    let high = f.rims.iter().map(|r| r.span.highest(z).0 - o.dot(z)).fold(f64::NEG_INFINITY, f64::max);
    (low <= high && low.is_finite() && high.is_finite()).then_some((low, high))
}

fn reach(g: &Face, on: &Record, axis: (Point3, Vec3)) -> Option<Reach> {
    let (o, z) = axis;
    let off = |p: Point3| {
        let d = p - o;
        (d - z * d.dot(z)).norm()
    };
    let along = Tolerance::DEFAULT.parallel(on.frame().z, z, true);
    if let Surface::Sphere(s) = &on.surface {
        let (d, h) = (off(s.frame.origin), (s.frame.origin - o).dot(z));
        return Some(Reach { low: h - s.radius, high: h + s.radius, near: (d - s.radius).max(0.0), far: d + s.radius });
    }
    if matches!(on.surface, Surface::Torus(_)) {
        return None; // it bulges beyond its boundary
    }
    let (mut low, mut high) = heights(g, axis)?;
    // The farthest point of a face within the hull of its boundary is on the boundary.
    let mut hull = g.rims.iter().map(|r| r.span.farthest(&off)).fold(0.0, f64::max);
    if let Surface::Cone(c) = &on.surface
        && holds_the_apex(g, c)
    {
        let h = (c.frame.origin - o).dot(z);
        (low, high) = (low.min(h), high.max(h));
        hull = hull.max(off(c.frame.origin));
    }
    let near = match &on.surface {
        // A plane along the axis stays at its distance.
        Surface::Plane(p) if p.frame.z.dot(z).abs() <= Tolerance::DEFAULT.angular => (p.frame.origin - o).dot(p.frame.z).abs(),
        Surface::Cylinder(c) if along => (off(c.frame.origin) - c.radius).abs(),
        Surface::Cone(c) if along => {
            let (own_low, own_high) = heights(g, (c.frame.origin, c.frame.z))?;
            let ends = [own_low.abs() * c.tan(), own_high.abs() * c.tan()];
            let d = off(c.frame.origin);
            let least = if own_low <= 0.0 && own_high >= 0.0 || holds_the_apex(g, c) { 0.0 } else { ends[0].min(ends[1]) };
            (d - ends[0].max(ends[1])).max(least - d).max(0.0)
        }
        _ => 0.0,
    };
    // Directions parallel only within the angular tolerance drift apart by it over the distance to the face.
    let drift = 2.0 * Tolerance::DEFAULT.angular * (hull + low.abs().max(high.abs()) + (on.frame().origin - o).norm());
    Some(Reach { low, high, near: (near - drift).max(0.0), far: hull })
}

/// Whether the apex of its cone is in a face: then its boundary goes round the axis. Says yes when in doubt.
fn holds_the_apex(f: &Face, k: &Cone) -> bool {
    let mut total = 0.0;
    for r in &f.rims {
        let mut last: Option<f64> = None;
        for i in 0..=TURN_SAMPLES {
            let q = k.frame.to_local(r.span.point(r.span.at(f64::from(i) / f64::from(TURN_SAMPLES))));
            // Seen from the opposite nappe the turn is the same.
            let a = q.y.atan2(q.x);
            if let Some(before) = last {
                let step = (a - before + PI).rem_euclid(2.0 * PI) - PI;
                if step.abs() > 0.5 * PI || q.x.hypot(q.y) == 0.0 {
                    return true;
                }
                total += if r.forward { step } else { -step };
            }
            last = Some(a);
        }
    }
    total.abs() > PI
}
