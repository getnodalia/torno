// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where a NURBS curve meets an analytic surface, as the zeros of polynomials: all of them, and none by a guess.
//!
//! With the curve as `X/w` in homogeneous coordinates, `X·n = d·w` on a plane, `|X − o·w|² = r²w²` on a sphere, and so on for
//! cylinders and cones: one polynomial on every piece of the curve, whose zeros are the crossings and whose quotient with
//! a power of `w` has its extrema where the curve turns back from the surface.

use crate::bernstein::{derivative, product, sum, zeros};
use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec3};
use crate::nurbs::NurbsCurve;
use crate::nurbs::bezier::Bezier;
use crate::surface::Surface;
use crate::swept::Extrusion;
use crate::tol::Tolerance;

/// Points of one contact may lie this many times the tolerance apart.
const ONE_PLACE: f64 = 10.0;
/// A slope of a height that is this small against the coordinates is rounding.
const LEVEL: f64 = 1.0e-13;

/// How a curve meets a surface.
#[derive(Debug, Clone, PartialEq)]
pub enum Meets {
    /// The whole curve lies on it.
    Along,
    /// At these parameters, in increasing order, and whether it only touches there.
    At(Vec<(f64, bool)>),
}

/// A quotient of polynomials over a piece of a curve that is zero on a surface.
struct Level {
    over: Vec<f64>,
    under: Vec<f64>,
}

fn dot(axes: &[Vec<f64>; 3], n: Vec3) -> Vec<f64> {
    sum(&[(n.x, &axes[0]), (n.y, &axes[1]), (n.z, &axes[2])])
}

impl Level {
    fn plane(piece: &Bezier, o: Point3, n: Vec3) -> Level {
        let (axes, w) = piece.homogeneous();
        Level { over: sum(&[(1.0, &dot(axes, n)), (-o.dot(n), w)]), under: w.to_vec() }
    }

    fn of(piece: &Bezier, surface: &Surface) -> Option<Level> {
        let f = surface.frame()?;
        let (axes, w) = piece.homogeneous();
        let o = f.origin.to_array();
        let from = |k: usize| sum(&[(1.0, &axes[k]), (-o[k], w)]);
        let off = [from(0), from(1), from(2)];
        let square = |c: &[f64]| product(c, c);
        let (along, under) = (square(&dot(&off, f.z)), square(w));
        let far = sum(&[(1.0, &square(&off[0])), (1.0, &square(&off[1])), (1.0, &square(&off[2]))]);
        let over = match surface {
            Surface::Plane(_) => return Some(Level::plane(piece, f.origin, f.z)),
            Surface::Sphere(s) => sum(&[(1.0, &far), (-s.radius * s.radius, &under)]),
            Surface::Cylinder(c) => sum(&[(1.0, &far), (-1.0, &along), (-c.radius * c.radius, &under)]),
            Surface::Cone(c) => sum(&[(c.half_angle.cos().powi(2), &far), (-1.0, &along)]),
            _ => return None,
        };
        Some(Level { over, under })
    }

    /// Where the quotient has an extremum.
    fn turns(&self) -> Vec<f64> {
        let slope = sum(&[(1.0, &product(&derivative(&self.over), &self.under)), (-1.0, &product(&self.over, &derivative(&self.under)))]);
        zeros(&slope)
    }
}

/// The parameters strictly between `t0` and `t1` between which the height `C(t)·m` only grows or only falls.
pub fn height_turns(curve: &NurbsCurve, m: Vec3, t0: f64, t1: f64) -> Vec<f64> {
    let mut out = Vec::new();
    for b in curve.pieces().iter().filter(|b| b.to > t0 && b.from < t1) {
        out.push(b.from);
        let level = Level::plane(b, Vec3::ZERO, m);
        let size = b.homogeneous().0.iter().flatten().fold(0.0f64, |s, x| s.max(x.abs())) * m.norm();
        if derivative(&level.over).iter().any(|x| x.abs() > LEVEL * size) {
            out.extend(level.turns().into_iter().map(|s| b.parameter(s)));
        }
    }
    out.retain(|&t| t > t0 && t < t1);
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// A place where the curve is on the surface or as near to it as it gets.
#[derive(Debug, Clone, Copy)]
struct Place {
    t: f64,
    off: f64,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Crosses,
    Turns,
    Ends,
}

/// Where the part `t0..=t1` of a curve meets a surface: where it crosses, and where it comes within `touch` without crossing (or
/// crosses twice without getting farther than that in between), which is one contact. With `ends`, an end of the curve
/// that is within `touch` is a contact as well; a closed curve taken whole has no ends.
///
/// `None` for a surface that has no polynomial. Refused: a curve that follows the surface for a while and then leaves it.
pub fn meets(curve: &NurbsCurve, (t0, t1): (f64, f64), surface: &Surface, touch: f64, ends: bool) -> Result<Option<Meets>> {
    let height = |t: f64| crate::boolean::height(surface, curve.point(t));
    let mut places: Vec<Place> = Vec::new();
    let (mut along, mut parts) = (0, 0);
    let round = curve.is_closed() && (t0, t1) == curve.domain();
    if ends && !round {
        places.extend([t0, t1].map(|t| Place { t, off: height(t), kind: Kind::Ends }));
    }
    for b in curve.pieces().iter().filter(|b| b.to >= t0 && b.from <= t1) {
        let Some(level) = Level::of(b, surface) else { return Ok(None) };
        let mut add = |s: f64, kind: Kind| {
            let t = b.parameter(s);
            if t >= t0 && t <= t1 {
                places.push(Place { t, off: height(t), kind });
            }
        };
        // The zeros of a cone's polynomial are on both nappes.
        for s in zeros(&level.over) {
            if height(b.parameter(s)).abs() <= touch {
                add(s, Kind::Crosses);
            }
        }
        for s in level.turns() {
            add(s, Kind::Turns);
        }
        // A crossing at the end of a piece can fall between it and the next.
        if height(b.from).abs() <= 1.0e-9 * touch.max(1.0e-3) {
            add(0.0, Kind::Crosses);
        }
        let (from, to) = (b.from.max(t0), b.to.min(t1));
        let part = |i: i32| from + (to - from) * f64::from(i) / 8.0;
        if curve.point(from).distance(curve.point(to)).max(curve.point(from).distance(curve.point(part(4)))) > ONE_PLACE * touch
            && (0..=8).all(|i| height(part(i)).abs() <= touch)
        {
            along += 1;
        }
        parts += usize::from(to > from);
    }
    match along {
        0 => {}
        n if n == parts => return Ok(Some(Meets::Along)),
        _ => return Err(follows()),
    }
    places.sort_by(|a, b| a.t.total_cmp(&b.t));
    // Between two places next to each other the curve gets no farther than at the farther one.
    let near = |p: &Place| p.off.abs() <= touch;
    let mut groups: Vec<Vec<Place>> = Vec::new();
    let mut open = false;
    for p in &places {
        match groups.last_mut() {
            Some(g) if open && near(p) => g.push(*p),
            _ if near(p) => groups.push(vec![*p]),
            _ => {}
        }
        open = near(p);
    }
    // Round the place where a closed curve starts.
    if round && groups.len() > 1 && places.first().is_some_and(near) && places.last().is_some_and(near) && height(t0).abs() <= touch {
        let last = groups.pop().unwrap_or_default();
        if let Some(first) = groups.first_mut() {
            first.splice(0..0, last);
        }
    }
    let mut out = Vec::new();
    for g in groups {
        let turn = g.iter().find(|p| p.kind == Kind::Turns);
        let Some(place) = turn.or_else(|| g.iter().find(|p| p.kind == Kind::Ends)).or(g.first()) else { continue };
        let here = curve.point(place.t);
        // Contacts of a curve that turns away as it should have one turn, with a crossing on either side of it at most.
        let strays = |p: &Place| (p.kind != Kind::Crosses || place.kind == Kind::Ends) && curve.point(p.t).distance(here) > ONE_PLACE * touch;
        if g.iter().any(strays) {
            return Err(follows());
        }
        out.push((place.t, place.kind == Kind::Turns));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(Some(Meets::At(out)))
}

fn follows() -> BrepError {
    BrepError::unsupported("a spline that follows a surface for a while, or meets it at next to no angle where it ends")
}

/// The distances along the ray `p + t·d` at which it goes through an extruded spline; `None` when that cannot be told.
pub fn ray_through(on: &Extrusion, p: Point3, d: Vec3) -> Option<Vec<f64>> {
    let (p, d) = (on.frame.to_local(p), Vec3::new(d.dot(on.frame.x), d.dot(on.frame.y), 0.0));
    if d.norm() < 1.0e-6 {
        return None;
    }
    let p = Vec3::new(p.x, p.y, 0.0);
    let n = Vec3::new(-d.y, d.x, 0.0) / d.norm();
    let curve = on.base.curve();
    let mut found: Vec<Point3> = Vec::new();
    for b in curve.pieces() {
        let level = Level::plane(b, p, n);
        for s in zeros(&level.over) {
            let q = b.at(s);
            if found.iter().all(|f| f.distance(q) > 1.0e-9) {
                found.push(q);
            }
        }
    }
    // As many crossings as there are changes of side, whichever way the zeros at the ends of pieces were rounded.
    let (lo, hi) = curve.domain();
    let side = |t: f64| (curve.point(t) - p).dot(n) >= 0.0;
    if found.len().is_multiple_of(2) != (side(lo) == side(hi)) {
        return None;
    }
    Some(found.into_iter().map(|q| (q - p).dot(d) / d.norm_sq()).collect())
}

/// Whether the parts `t0..=t1` of any curve stays farther than `gap` from an extruded spline, given a bound of its speed.
/// Says no when it cannot tell.
pub fn keeps_clear(on: &Extrusion, point: &dyn Fn(f64) -> Point3, (t0, t1): (f64, f64), speed: f64, gap: f64) -> bool {
    let mut open = vec![(t0, t1)];
    let mut left = 4096;
    while let Some((a, b)) = open.pop() {
        let m = 0.5 * (a + b);
        // The distance changes no faster than the point moves.
        if on.offset(point(m)).abs() > gap + 0.5 * (b - a) * speed {
            continue;
        }
        left -= 1;
        if left == 0 {
            return false;
        }
        open.extend([(a, m), (m, b)]);
    }
    true
}

/// The section of an extruded spline by a plane that is not along it: the spline moved along the rulings onto the plane, which
/// moves its control points and leaves its knots and weights.
pub fn section(on: &Extrusion, o: Point3, n: Vec3) -> Result<NurbsCurve> {
    let c = on.base.curve();
    let z = on.frame.z;
    let onto = |p: &Point3| {
        let p = on.frame.to_world(*p);
        p + z * ((o - p).dot(n) / z.dot(n))
    };
    NurbsCurve::new(c.degree(), c.knots().to_vec(), c.control_points().iter().map(onto).collect(), c.weights().to_vec())
}

/// Two extruded splines along one direction, shown to be apart.
pub fn apart(a: &Extrusion, b: &Extrusion, gap: f64) -> Result<bool> {
    if a.frame.z.cross(b.frame.z).norm() > Tolerance::DEFAULT.angular {
        return Ok(false);
    }
    let c = b.base.curve();
    let place = |p: &Point3| {
        let q = a.frame.to_local(b.frame.to_world(*p));
        Vec3::new(q.x, q.y, 0.0)
    };
    let other = NurbsCurve::new(c.degree(), c.knots().to_vec(), c.control_points().iter().map(place).collect(), c.weights().to_vec())?;
    Ok(a.base.curve().meeting(&other, gap, &[], 0.0).is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Frame;
    use crate::surface::{Cone, Cylinder, Plane, Sphere};
    use std::f64::consts::{FRAC_PI_2, TAU};

    const TOUCH: f64 = 5.0e-7;

    /// Three quarters of a circle about the origin.
    fn arc(radius: f64) -> NurbsCurve {
        NurbsCurve::arc(&Frame::WORLD, radius, 0.0, 3.0 * FRAC_PI_2).unwrap()
    }

    fn plane(o: Vec3, n: Vec3) -> Surface {
        Surface::Plane(Plane::new(Frame::new(o, n, None).unwrap()).unwrap())
    }

    /// The points of the places where the whole of `c` meets `s`, with their tangency.
    fn places(c: &NurbsCurve, s: &Surface, ends: bool) -> Vec<(Point3, bool)> {
        match meets(c, c.domain(), s, TOUCH, ends).unwrap().unwrap() {
            Meets::At(list) => list.into_iter().map(|(t, tangent)| (c.point(t), tangent)).collect(),
            Meets::Along => panic!("it lies on the surface"),
        }
    }

    fn at(found: &[(Point3, bool)], want: &[(f64, f64, bool)]) {
        assert_eq!(found.len(), want.len(), "{found:?}");
        for (f, w) in found.iter().zip(want) {
            assert!(f.0.distance(Vec3::new(w.0, w.1, 0.0)) < 1.0e-6 && f.1 == w.2, "{f:?} against {w:?}");
        }
    }

    #[test]
    fn an_arc_meets_planes_and_quadrics_where_a_circle_does() {
        let c = arc(5.0);
        // x = 3 at (3, ±4), of which the second is on the missing quarter.
        at(&places(&c, &plane(Vec3::X * 3.0, Vec3::X), false), &[(3.0, 4.0, false)]);
        at(&places(&c, &plane(Vec3::X * -3.0, Vec3::X), false), &[(-3.0, 4.0, false), (-3.0, -4.0, false)]);
        at(&places(&c, &plane(Vec3::X * -5.0, Vec3::X), false), &[(-5.0, 0.0, true)]);
        at(&places(&c, &plane(Vec3::X * (-5.0 - 0.5 * TOUCH), Vec3::X), false), &[(-5.0, 0.0, true)]);
        at(&places(&c, &plane(Vec3::X * (-5.0 + 0.5 * TOUCH), Vec3::X), false), &[(-5.0, 0.0, true)]);
        assert!(places(&c, &plane(Vec3::X * -5.1, Vec3::X), false).is_empty());
        // Through the centre: it leaves the plane at one end, and crosses it.
        at(&places(&c, &plane(Vec3::ZERO, Vec3::Y), true), &[(5.0, 0.0, false), (-5.0, 0.0, false)]);
        // A circle about (6, 0) with radius √13 passes (4, ±3).
        let across = Frame::new(Vec3::X * 6.0, Vec3::Z, None).unwrap();
        at(&places(&c, &Surface::Cylinder(Cylinder::new(across, 13f64.sqrt()).unwrap()), false), &[(4.0, 3.0, false)]);
        at(&places(&c, &Surface::Sphere(Sphere::new(across, 13f64.sqrt()).unwrap()), false), &[(4.0, 3.0, false)]);
        at(&places(&c, &Surface::Sphere(Sphere::new(across, 11.0).unwrap()), false), &[(-5.0, 0.0, true)]);
        // A cone opened by 45 degrees along x: the points with x = |y|, and not those with −x = |y| on its other nappe.
        let cone = Cone::new(Frame::new(Vec3::ZERO, Vec3::X, None).unwrap(), 0.5 * FRAC_PI_2).unwrap();
        let d = 12.5f64.sqrt();
        at(&places(&c, &Surface::Cone(cone), false), &[(d, d, false)]);
    }

    #[test]
    fn a_curve_on_a_surface_is_told_from_one_that_leaves_it() {
        let c = arc(5.0);
        let cylinder = |r: f64| Surface::Cylinder(Cylinder::new(Frame::WORLD, r).unwrap());
        assert_eq!(meets(&c, c.domain(), &cylinder(5.0), TOUCH, false).unwrap(), Some(Meets::Along));
        assert_eq!(meets(&c, c.domain(), &plane(Vec3::ZERO, Vec3::Z), TOUCH, true).unwrap(), Some(Meets::Along));
        assert!(places(&c, &cylinder(5.1), true).is_empty());
        // Straight along x, then up and away.
        let bent = NurbsCurve::new(
            2,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0],
            [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0), (4.0, 2.0)].map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec(),
            vec![1.0; 5],
        )
        .unwrap();
        assert!(matches!(meets(&bent, bent.domain(), &plane(Vec3::ZERO, Vec3::Y), TOUCH, false), Err(BrepError::Unsupported(_))));
        let torus = crate::surface::Torus::new(Frame::WORLD, 5.0, 1.0).unwrap();
        assert_eq!(meets(&c, c.domain(), &Surface::Torus(torus), TOUCH, false).unwrap(), None);
    }

    #[test]
    fn rays_gaps_and_sections_of_an_extruded_arc() {
        let on = |c: &NurbsCurve| Extrusion::new(Frame::WORLD, c.clone()).unwrap();
        let e = on(&arc(5.0));
        for (from, way, want) in [
            (Vec3::new(-9.0, 1.0, 3.0), Vec3::new(1.0, 0.0, 0.5), vec![9.0 - 24f64.sqrt(), 9.0 + 24f64.sqrt()]),
            (Vec3::new(1.0, -9.0, 0.0), Vec3::Y, vec![9.0 + 24f64.sqrt()]),
            (Vec3::new(-9.0, 6.0, 0.0), Vec3::X, vec![]),
        ] {
            let mut found = ray_through(&e, from, way).unwrap();
            found.sort_by(f64::total_cmp);
            assert_eq!(found.len(), want.len());
            assert!(found.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1.0e-9), "{found:?} against {want:?}");
        }
        assert_eq!(ray_through(&e, Vec3::ZERO, Vec3::Z), None);
        // A circle about the same centre has the difference of the radii for its distance.
        let circle = |r: f64| move |t: f64| Vec3::new(r * t.cos(), r * t.sin(), t);
        let speed = |r: f64| f64::hypot(r, 1.0);
        assert!(keeps_clear(&e, &circle(4.9), (0.0, TAU * 0.7), speed(4.9), 0.09));
        assert!(!keeps_clear(&e, &circle(4.9), (0.0, TAU * 0.7), speed(4.9), 0.11));
        assert!(!keeps_clear(&e, &circle(5.0), (0.0, 1.0), speed(5.0), TOUCH));
        assert!(apart(&e, &on(&arc(4.0)), 1.0e-6).unwrap());
        assert!(!apart(&e, &on(&arc(5.0).moved(&crate::math::Transform::translation(Vec3::X)).unwrap()), 1.0e-6).unwrap());
        let n = Vec3::new(1.0, 2.0, 3.0);
        let c = section(&e, Vec3::Z * 7.0, n).unwrap();
        for i in 0..=20 {
            let t = c.domain().0 + (c.domain().1 - c.domain().0) * f64::from(i) / 20.0;
            let p = c.point(t);
            assert!((p - Vec3::Z * 7.0).dot(n).abs() < 1.0e-12 && (p.x.hypot(p.y) - 5.0).abs() < 1.0e-12);
        }
    }
}
