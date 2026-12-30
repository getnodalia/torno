// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where a torus meets another surface, as far as they meet in circles, at one point or not at all.
//!
//! Two surfaces with one axis meet in circles round it, one for each point that their profiles have in common in the half-plane beside
//! the axis; there a torus is a circle. A plane through the axis cuts a ring torus in two circles of its tube. All other
//! sections of a torus are curves of degree four or eight and are refused, unless the two surfaces are told to be apart or to
//! touch at one point.
//!
//! The booleans use this for the faces of rounds ([`crate::fillet`]); [`crate::intersect`] stays as it is.

use crate::error::{BrepError, Result};
use crate::intersect::{Branch, SurfaceIntersection, circle};
use crate::math::{Point3, Vec2, Vec3};
use crate::surface::{Surface, Torus};
use crate::tol::Tolerance;

fn refuse(what: &str) -> BrepError {
    BrepError::unsupported(format!("a torus and {what} that meet in more than circles"))
}

/// The points two circles in a plane have in common, and whether they only touch. `None` when they are the same circle.
fn circles(a: Vec2, ra: f64, b: Vec2, rb: f64, tol: f64) -> Option<(Vec<Vec2>, bool)> {
    let d = b - a;
    let dist = d.norm();
    if dist <= tol {
        return if (ra - rb).abs() <= tol { None } else { Some((Vec::new(), false)) };
    }
    let e = d * (1.0 / dist);
    if dist > ra + rb + tol || dist < (ra - rb).abs() - tol {
        return Some((Vec::new(), false));
    }
    if (dist - (ra + rb)).abs() <= tol {
        return Some((vec![a + e * ra], true));
    }
    if (dist - (ra - rb).abs()).abs() <= tol {
        return Some((vec![a + e * if ra > rb { ra } else { -ra }], true));
    }
    let along = (dist * dist + (ra - rb) * (ra + rb)) / (2.0 * dist);
    let h = ((ra - along) * (ra + along)).max(0.0).sqrt();
    let (foot, up) = (a + e * along, Vec2::new(-e.y, e.x));
    Some((vec![foot + up * h, foot - up * h], false))
}

/// The points a circle has in common with the line through `o` along the unit vector `d`, and whether they only touch.
fn line(centre: Vec2, r: f64, o: Vec2, d: Vec2, tol: f64) -> (Vec<Vec2>, bool) {
    let foot = o + d * (centre - o).dot(d);
    let off = (centre - foot).norm();
    if off > r + tol {
        return (Vec::new(), false);
    }
    if off >= r - tol {
        return (vec![foot], true);
    }
    let h = ((r - off) * (r + off)).sqrt();
    (vec![foot + d * h, foot - d * h], false)
}

/// How a torus and another surface meet.
pub(crate) fn meet(t: &Torus, other: &Surface, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let (o, z, big, r) = (t.frame.origin, t.frame.z, t.major, t.minor);
    let core = Vec2::new(big, 0.0);
    // How far a point is from the axis, and how high.
    let beside = |p: Point3| {
        let d = p - o;
        let h = d.dot(z);
        (d - z * h, h)
    };
    let round = |(points, touch): (Vec<Vec2>, bool)| -> Result<SurfaceIntersection> {
        let mut out: Vec<Branch> = Vec::new();
        for q in points {
            if q.x.abs() <= tol.linear {
                return Err(refuse("a surface on its axis"));
            }
            // On the other side of the axis is the part of the circle that the torus does not have.
            if q.x > 0.0 {
                out.push(circle(o + z * q.y, z, t.frame.x, q.x, touch)?);
            }
        }
        Ok(if out.is_empty() { SurfaceIntersection::Empty } else { SurfaceIntersection::Branches(out) })
    };
    match other {
        Surface::Plane(p) => {
            let n = p.frame.z;
            let (away, across) = ((p.frame.origin - o).dot(n), n.cross(z).norm());
            if across <= tol.angular {
                return round(line(core, r, Vec2::new(0.0, away * n.dot(z)), Vec2::new(1.0, 0.0), tol.linear));
            }
            let n = if away < 0.0 { -n } else { n };
            let reach = big * across + r;
            if away.abs() > reach + tol.linear {
                return Ok(SurfaceIntersection::Empty);
            }
            if away.abs() >= reach - tol.linear {
                let side = (n - z * n.dot(z)) / across;
                return Ok(SurfaceIntersection::Point(o + side * big + n * r));
            }
            if away.abs() <= tol.linear && n.dot(z).abs() <= tol.angular && big > r {
                let side = z.cross(n);
                let tube = |s: f64| circle(o + side * (s * big), n, z, r, false);
                return Ok(SurfaceIntersection::Branches(vec![tube(1.0)?, tube(-1.0)?]));
            }
            Err(refuse("a plane"))
        }
        Surface::Cylinder(c) => {
            let (off, _) = beside(c.frame.origin);
            if !tol.parallel(c.frame.z, z, true) {
                // The distance of the centre of the torus from the axis of the cylinder.
                let d = o - c.frame.origin;
                let gap = (d - c.frame.z * d.dot(c.frame.z)).norm();
                return if gap > big + r + c.radius + tol.linear { Ok(SurfaceIntersection::Empty) } else { Err(refuse("a cylinder across it")) };
            }
            let d = off.norm();
            if d <= tol.linear {
                return round(line(core, r, Vec2::new(c.radius, 0.0), Vec2::new(0.0, 1.0), tol.linear));
            }
            let side = off / d;
            // The cylinder is between these distances from the axis of the torus, the torus between R − r and R + r.
            let (near, far) = ((d - c.radius).abs(), d + c.radius);
            if near > big + r + tol.linear || far < big - r - tol.linear {
                return Ok(SurfaceIntersection::Empty);
            }
            if near >= big + r - tol.linear {
                return Ok(SurfaceIntersection::Point(o + side * (d - c.radius)));
            }
            if far <= big - r + tol.linear {
                return Ok(SurfaceIntersection::Point(o + side * far));
            }
            Err(refuse("a cylinder beside its axis"))
        }
        Surface::Sphere(s) => {
            let (off, h) = beside(s.frame.origin);
            if off.norm() <= tol.linear {
                return round(circles(core, r, Vec2::new(0.0, h), s.radius, tol.linear).ok_or_else(|| refuse("a sphere"))?);
            }
            // From the nearest point of the circle in the middle of the tube.
            let side = off / off.norm();
            let to = s.frame.origin - (o + side * big);
            let gap = to.norm();
            if gap > r + s.radius + tol.linear || gap + s.radius < r - tol.linear {
                return Ok(SurfaceIntersection::Empty);
            }
            if gap >= r + s.radius - tol.linear {
                return Ok(SurfaceIntersection::Point(o + side * big + to * (r / gap)));
            }
            Err(refuse("a sphere beside its axis"))
        }
        Surface::Cone(k) => {
            let (off, h) = beside(k.frame.origin);
            if !tol.parallel(k.frame.z, z, true) || off.norm() > tol.linear {
                return Err(refuse("a cone about another axis"));
            }
            let (s, c) = k.half_angle.sin_cos();
            let (mut points, mut touch) = (Vec::new(), false);
            for up in [c, -c] {
                let (found, only) = line(core, r, Vec2::new(0.0, h), Vec2::new(s, up), tol.linear);
                touch |= only;
                points.extend(found.into_iter().filter(|q| q.x > 0.0));
            }
            round((points, touch))
        }
        Surface::Torus(u) => {
            let (off, h) = beside(u.frame.origin);
            if tol.parallel(u.frame.z, z, true) && off.norm() <= tol.linear {
                return match circles(core, r, Vec2::new(u.major, h), u.minor, tol.linear) {
                    Some(found) => round(found),
                    None => Ok(SurfaceIntersection::Coincident),
                };
            }
            let gap = (u.frame.origin - o).norm();
            if gap > big + r + u.major + u.minor + tol.linear {
                Ok(SurfaceIntersection::Empty)
            } else {
                Err(refuse("another one about another axis"))
            }
        }
        Surface::Helicoid(_) => Err(refuse("a helicoid")),
        Surface::Extrusion(_) | Surface::Revolution(_) | Surface::Ruled(_) | Surface::Nurbs(_) => Err(refuse("a surface made of splines")),
    }
}

/// The parameters of the points where the line `p + t d` meets the torus, `d` being a unit vector.
///
/// With `q` the point of the line seen from the centre, `(|q|² + R² − r²)² = 4R²ρ²`: a polynomial of degree four.
pub(crate) fn ray_hits(t: &Torus, p: Point3, d: Vec3) -> Vec<f64> {
    let (o, z, big, r) = (p - t.frame.origin, t.frame.z, t.major, t.minor);
    // Nothing is beyond the ball round the torus.
    let (b, c) = (o.dot(d), o.norm_sq());
    let ball = 1.001 * (big + r);
    let disc = b * b - c + ball * ball;
    if disc <= 0.0 {
        return Vec::new();
    }
    let (from, to) = (-b - disc.sqrt(), -b + disc.sqrt());
    let k = (big - r) * (big + r);
    let (oh, dh) = (o - z * o.dot(z), d - z * d.dot(z));
    let (a2, a1, a0) = (dh.norm_sq(), oh.dot(dh), oh.norm_sq());
    // The Bernstein coefficients on the interval are the values of the polar form.
    let whole = |s: f64, t: f64| s * t + b * (s + t) + c + k;
    let flat = |s: f64, t: f64| a2 * s * t + a1 * (s + t) + a0;
    let whole = [whole(from, from), whole(from, to), whole(to, to)];
    let flat = [flat(from, from), flat(from, to), flat(to, to)];
    let square = crate::bernstein::product(&whole, &whole);
    let rho = crate::bernstein::product(&flat, &[1.0, 1.0, 1.0]);
    let poly = crate::bernstein::sum(&[(1.0, &square), (-4.0 * big * big, &rho)]);
    let hits = crate::bernstein::zeros(&poly).into_iter().map(|s| from + (to - from) * s);
    // The other half of a circle that crosses the axis is not on the torus.
    hits.filter(|&s| height(t, p + d * s).abs() <= 1.0e-6 * ball).collect()
}

/// The signed distance from the torus, positive outside its tube.
pub(crate) fn height(t: &Torus, p: Point3) -> f64 {
    let l = t.frame.to_local(p);
    (l.x.hypot(l.y) - t.major).hypot(l.z) - t.minor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Frame;
    use crate::surface::{Cone, Cylinder, Plane, Sphere};

    fn frame() -> Frame {
        Frame::new(Vec3::new(3.0, -2.0, 7.0), Vec3::new(0.3, -0.5, 0.9), Some(Vec3::X)).unwrap()
    }

    fn at(x: f64, y: f64, z: f64, axis: Vec3) -> Frame {
        let f = frame();
        Frame::new(f.to_world(Vec3::new(x, y, z)), f.to_world(axis) - f.origin, None).unwrap()
    }

    #[test]
    fn a_torus_meets_surfaces_about_its_axis_in_circles_on_both() {
        for (big, r) in [(5.0, 2.0), (2.0, 3.0)] {
            let t = Torus::swept(frame(), big, r).unwrap();
            let up = Vec3::Z;
            let cases = [
                ("plane", Surface::Plane(Plane::new(at(1.0, 2.0, 0.5, up)).unwrap()), if big > r { 2 } else { 1 }, false),
                ("plane on top", Surface::Plane(Plane::new(at(1.0, 2.0, r, -up)).unwrap()), 1, true),
                ("cylinder", Surface::Cylinder(Cylinder::new(at(0.0, 0.0, 3.0, up), big + 0.5).unwrap()), 2, false),
                ("cylinder round it", Surface::Cylinder(Cylinder::new(at(0.0, 0.0, 3.0, up), big + r).unwrap()), 1, true),
                ("sphere", Surface::Sphere(Sphere::new(at(0.0, 0.0, 1.0, Vec3::X), 5.0).unwrap()), 0, false),
                ("cone", Surface::Cone(Cone::new(at(0.0, 0.0, -9.0, up), 0.5).unwrap()), 0, false),
                ("torus", Surface::Torus(Torus::new(at(0.0, 0.0, 1.5, up), 4.5, 1.8).unwrap()), 0, false),
            ];
            for (what, s, count, touch) in cases {
                let SurfaceIntersection::Branches(found) = meet(&t, &s, &Tolerance::DEFAULT).unwrap() else { panic!("{what}") };
                assert!(count == 0 || found.len() == count, "{what}: {}", found.len());
                for b in found {
                    assert_eq!(b.tangent, touch, "{what}");
                    for i in 0..12 {
                        let p = b.curve.point(0.5 * f64::from(i));
                        assert!(height(&t, p).abs() < 1e-9 && s.closest_point(p).unwrap().distance < 1e-9, "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_torus_is_cut_by_a_plane_through_its_axis_touched_missed_or_the_pair_is_refused() {
        let t = Torus::new(frame(), 5.0, 2.0).unwrap();
        let plane = |x: f64, n: Vec3| meet(&t, &Surface::Plane(Plane::new(at(x, 0.0, 0.0, n)).unwrap()), &Tolerance::DEFAULT);
        let SurfaceIntersection::Branches(tube) = plane(0.0, Vec3::X).unwrap() else { panic!() };
        assert_eq!(tube.len(), 2);
        assert!((0..12).all(|i| tube.iter().all(|b| height(&t, b.curve.point(0.5 * f64::from(i))).abs() < 1e-9)));
        assert!(matches!(plane(7.0, Vec3::X), Ok(SurfaceIntersection::Point(p)) if p.distance(frame().to_world(Vec3::X * 7.0)) < 1e-9));
        assert_eq!(plane(7.1, Vec3::X), Ok(SurfaceIntersection::Empty));
        assert!(matches!(plane(6.9, Vec3::X), Err(BrepError::Unsupported(_))));
        assert!(matches!(plane(0.0, Vec3::new(1.0, 0.0, 0.3)), Err(BrepError::Unsupported(_))));
        let rod = |x: f64, r: f64, n: Vec3| meet(&t, &Surface::Cylinder(Cylinder::new(at(x, 0.0, 0.0, n), r).unwrap()), &Tolerance::DEFAULT);
        assert!(matches!(rod(9.0, 2.0, Vec3::Z), Ok(SurfaceIntersection::Point(p)) if height(&t, p).abs() < 1e-9));
        assert!(matches!(rod(1.0, 2.0, Vec3::Z), Ok(SurfaceIntersection::Point(p)) if height(&t, p).abs() < 1e-9));
        assert!(matches!(rod(-1.0, 8.0, Vec3::Z), Ok(SurfaceIntersection::Point(p)) if height(&t, p).abs() < 1e-9));
        assert_eq!(rod(0.5, 1.0, Vec3::Z), Ok(SurfaceIntersection::Empty));
        assert!(matches!(rod(5.0, 1.0, Vec3::Z), Err(BrepError::Unsupported(_))));
        assert!(matches!(rod(0.0, 1.0, Vec3::X), Err(BrepError::Unsupported(_))));
    }

    #[test]
    fn a_line_meets_a_torus_wherever_its_height_changes_sign() {
        let mut k = 5u64;
        let mut next = move || {
            k = k.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (k >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        };
        let mut found = 0;
        for (big, r) in [(5.0, 2.0), (2.0, 3.0), (40.0, 0.5)] {
            let t = Torus::swept(frame(), big, r).unwrap();
            for _ in 0..300 {
                let p = frame().to_world(Vec3::new(next(), next(), next()) * (big + r));
                let Some(d) = Vec3::new(next(), next(), next()).normalized() else { continue };
                let hits = ray_hits(&t, p, d);
                let n = 20_000;
                let step = 4.0 * (big + r) / f64::from(n);
                // The distance is not smooth on the axis, but keeps its sign there.
                let signs = |s: f64| height(&t, p + d * s) >= 0.0;
                let changes = (-n..n).filter(|&i| signs(f64::from(i) * step) != signs(f64::from(i + 1) * step)).count();
                assert!(hits.len() >= changes && (hits.len() - changes).is_multiple_of(2), "{hits:?} {changes}");
                found += hits.len();
            }
        }
        assert!(found > 500, "{found}");
    }
}
