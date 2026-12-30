// SPDX-License-Identifier: MIT OR Apache-2.0
//! Swept and spline surfaces as the simplest surface they are.
//!
//! Writers often give a cylinder, a torus or a wavy wall as a B-spline surface. `nodalia-brep` measures, meshes and cuts
//! analytic surfaces and swept splines but not general spline surfaces, so a surface is taken for the simplest one it agrees
//! with: plane, then a surface of revolution (cylinder, cone, sphere, torus, or a revolved spline), then a curve swept along a
//! line, then the lines between two curves. Every candidate is checked against the surface of the file on a grid of points, and
//! is only taken when no point is further off than the `fit` asked for. What is none of these stays a spline surface.

use crate::geometry::Oriented;
use crate::model::Res;
use nodalia_brep::curve::{Curve, Line};
use nodalia_brep::nurbs::{NurbsCurve, NurbsSurface};
use nodalia_brep::ruled::Ruled;
use nodalia_brep::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};
use nodalia_brep::swept::{Extrusion, Revolution};
use nodalia_brep::{Frame, Point3, Vec3};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

/// Points of a curve at which its shape is judged.
const SAMPLES: usize = 24;
/// Rows and columns of the grid on which a candidate is compared with a spline surface.
const GRID: usize = 14;
/// Directions that differ less (rad) are the same.
const PARALLEL: f64 = 1.0e-7;
/// The finest agreement (mm) asked for.
const FINEST: f64 = 1.0e-6;

fn brep<T>(r: nodalia_brep::Result<T>) -> Res<T> {
    r.map_err(|e| e.to_string())
}

/// The curve as a rational spline; a circle or an ellipse as a whole turn.
fn as_spline(c: &Curve) -> Res<NurbsCurve> {
    let conic = |f: &Frame, a: f64, b: f64| {
        let unit = brep(NurbsCurve::arc(&Frame::WORLD, 1.0, 0.0, TAU))?;
        let points = unit.control_points().iter().map(|p| f.origin + f.x * (a * p.x) + f.y * (b * p.y)).collect();
        brep(NurbsCurve::new(unit.degree(), unit.knots().to_vec(), points, unit.weights().to_vec()))
    };
    match c {
        Curve::Nurbs(n) => Ok(n.clone()),
        Curve::Circle(c) => conic(&c.frame, c.radius, c.radius),
        Curve::Ellipse(e) => conic(&e.frame, e.major, e.minor),
        _ => Err("a curve that is not made a spline".into()),
    }
}

/// The spline with every control point moved by `f`, which must be affine.
fn mapped(c: &NurbsCurve, f: impl Fn(Vec3) -> Vec3) -> Res<NurbsCurve> {
    brep(NurbsCurve::new(c.degree(), c.knots().to_vec(), c.control_points().iter().map(|&p| f(p)).collect(), c.weights().to_vec()))
}

fn samples(c: &NurbsCurve) -> Vec<Point3> {
    let (lo, hi) = c.domain();
    // Not evenly, so that a wave between the knots does not hide.
    (0..=SAMPLES).map(|k| k as f64 / SAMPLES as f64).map(|s| c.point(lo + (hi - lo) * (s + 0.01 * (s * 37.0).sin() * s * (1.0 - s)))).collect()
}

struct Fitted {
    centre: Point3,
    normal: Vec3,
    radius: f64,
}

/// The circle through the points, when they are on one.
fn circle(points: &[Point3], fit: f64) -> Option<Fitted> {
    // Three points well apart, also on a closed curve.
    let n = points.len();
    let (a, b, c) = (*points.first()?, *points.get(n / 3)?, *points.get(2 * n / 3)?);
    let (u, v) = (b - a, c - a);
    let w = u.cross(v);
    if !(w.norm() > 1.0e-9 * u.norm() * v.norm()) || !(w.norm() > 0.0) {
        return None;
    }
    let to_centre = (w.cross(u) * v.norm_sq() + v.cross(w) * u.norm_sq()) / (2.0 * w.norm_sq());
    let (centre, radius, normal) = (a + to_centre, to_centre.norm(), w.normalized()?);
    let on = |p: &Point3| {
        let d = *p - centre;
        let height = d.dot(normal);
        ((d - normal * height).norm() - radius).hypot(height) <= fit
    };
    (radius.is_finite() && points.iter().all(on)).then_some(Fitted { centre, normal, radius })
}

/// The line through the points, when they are on one.
fn line(points: &[Point3], fit: f64) -> Option<Line> {
    let (first, last) = (*points.first()?, *points.last()?);
    let l = Line::new(first, last - first).ok()?;
    if first.distance(last) <= 10.0 * fit {
        return None;
    }
    points.iter().all(|&p| (p - first).cross(l.direction).norm() <= fit).then_some(l)
}

/// The surface with the sense that agrees with a normal the file gives at a point of it.
fn oriented(surface: Surface, at: Point3, normal: Vec3) -> Res<Oriented> {
    let uv = brep(surface.parameters(at, None))?;
    let own = surface.normal(uv.x, uv.y).ok_or("a surface without a normal where it is looked at")?;
    let along = own.dot(normal) / normal.norm();
    if !(along.abs() > 0.5) {
        return Err("a surface whose normal is not that of the file".into());
    }
    Ok(Oriented { surface, flipped: along < 0.0 })
}

/// The surface that `curve` sweeps along `along`. Its normal in the file is `C′ × V`.
pub fn extruded(curve: &Curve, along: Vec3, fit: f64) -> Res<Oriented> {
    let z = along.normalized().ok_or("a direction of extrusion without a length")?;
    let (at, slope) = match curve {
        Curve::Line(l) => (l.origin, l.direction),
        Curve::Nurbs(n) => {
            let (lo, hi) = n.domain();
            let t = lo + 0.37 * (hi - lo);
            (n.point(t), curve.derivative(t))
        }
        _ => (curve.point(0.7), curve.derivative(0.7)),
    };
    let normal = slope.cross(z);
    if let Curve::Line(l) = curve {
        let frame = brep(Frame::from_xy(l.origin, l.direction, z))?;
        return oriented(Surface::Plane(brep(Plane::new(frame))?), at, normal);
    }
    let whole = as_spline(curve)?;
    let base = whole.point(whole.domain().0);
    let flat = |p: Vec3| p - z * (p - base).dot(z);
    let points: Vec<Point3> = samples(&whole).into_iter().map(flat).collect();
    let surface = if let Some(l) = line(&points, fit) {
        Surface::Plane(brep(Frame::from_xy(l.origin, l.direction, z).and_then(Plane::new))?)
    } else if let Some(c) = circle(&points, fit) {
        Surface::Cylinder(brep(Frame::new(c.centre, z, Some(points[0] - c.centre)).and_then(|f| Cylinder::new(f, c.radius)))?)
    } else {
        let frame = brep(Frame::new(base, z, None))?;
        let section = mapped(&whole, |p| {
            let l = frame.to_local(p);
            Vec3::new(l.x, l.y, 0.0)
        })?;
        Surface::Extrusion(Arc::new(brep(Extrusion::new(frame, section))?))
    };
    oriented(surface, at, normal)
}

/// The surface that `curve` sweeps round the `z` axis of `axis`. Its normal in the file is `(Z × (C − O)) × C′`.
pub fn revolved(curve: &Curve, axis: &Frame, fit: f64) -> Res<Oriented> {
    // A point of the curve off the axis, where the surface has a normal.
    let (lo, hi) = match curve {
        Curve::Line(_) => (-1.0, 1.0),
        Curve::Nurbs(n) => n.domain(),
        _ => (0.0, TAU),
    };
    let off = |t: f64| {
        let l = axis.to_local(curve.point(t));
        l.x.hypot(l.y)
    };
    let mut t = lo;
    for k in 0..16 {
        let s = lo + (hi - lo) * (k as f64 + 0.37) / 16.0;
        if off(s) > off(t) {
            t = s;
        }
    }
    let (at, slope) = (curve.point(t), curve.derivative(t));
    let radial = at - axis.origin - axis.z * (at - axis.origin).dot(axis.z);
    let normal = axis.z.cross(radial).cross(slope);
    // The meridian plane through that point.
    let frame = brep(Frame::new(axis.origin, axis.z, Some(radial)))?;
    let surface = match curve {
        Curve::Line(l) => straight(l, &frame, fit)?,
        Curve::Circle(c) if c.frame.z.cross(frame.y).norm() <= PARALLEL && (c.frame.origin - frame.origin).dot(frame.y).abs() <= fit => {
            round(c.frame.origin, c.radius, &frame, at, fit)?
        }
        _ => {
            let whole = as_spline(curve)?;
            if whole.control_points().iter().any(|&p| frame.to_local(p).y.abs() > fit) {
                return Err("a surface of revolution whose curve is not in a plane with its axis".into());
            }
            meridian(&whole, &frame, at, fit)?
        }
    };
    oriented(surface, at, normal)
}

/// What a line turned about the `z` axis of a frame makes.
fn straight(l: &Line, frame: &Frame, fit: f64) -> Res<Surface> {
    let (p, d) = (frame.to_local(l.origin), l.direction);
    let (dx, dy, dz) = (d.dot(frame.x), d.dot(frame.y), d.dot(frame.z));
    if dx.hypot(dy) <= PARALLEL {
        return brep(Cylinder::new(*frame, p.x.hypot(p.y))).map(Surface::Cylinder);
    }
    if dz.abs() <= PARALLEL {
        return brep(Plane::new(Frame { origin: frame.origin + frame.z * p.z, ..*frame })).map(Surface::Plane);
    }
    // Where the line is nearest to the axis: on it, or this is a hyperboloid.
    let t = -(p.x * dx + p.y * dy) / (dx * dx + dy * dy);
    let q = p + Vec3::new(dx, dy, dz) * t;
    if q.x.hypot(q.y) > fit {
        return Err("a hyperboloid (a line turned about an axis it is skew to), which is not read".into());
    }
    let half = dx.hypot(dy).atan2(dz.abs());
    if half >= FRAC_PI_2 {
        return Err("a cone as flat as a plane".into());
    }
    // The nappe on which the point of the frame's `x` side is.
    let up = (p.z - q.z) * if p.x.hypot(p.y) > fit { 1.0 } else { dz * dx.signum() } >= 0.0;
    let place = Frame { origin: frame.origin + frame.z * q.z, ..*frame };
    brep(Cone::new(if up { place } else { place.flipped() }, half)).map(Surface::Cone)
}

/// What a circle in the `xz` plane of the frame makes; `at` is on the part of it that counts when it crosses the axis.
fn round(centre: Point3, radius: f64, frame: &Frame, at: Point3, fit: f64) -> Res<Surface> {
    let c = frame.to_local(centre);
    let place = Frame { origin: frame.origin + frame.z * c.z, ..*frame };
    if c.x.abs() <= fit {
        return brep(Sphere::new(place, radius)).map(Surface::Sphere);
    }
    let major = if frame.to_local(at).x < 0.0 { -c.x } else { c.x };
    brep(Torus::swept(place, major, radius)).map(Surface::Torus)
}

/// What a planar spline in the `xz` plane of the frame makes.
fn meridian(c: &NurbsCurve, frame: &Frame, at: Point3, fit: f64) -> Res<Surface> {
    let points = samples(c);
    if let Some(l) = line(&points, fit) {
        return straight(&l, frame, fit);
    }
    if let Some(f) = circle(&points, fit) {
        return round(f.centre, f.radius, frame, at, fit);
    }
    let section = mapped(c, |p| {
        let l = frame.to_local(p);
        Vec3::new(l.x, l.z, 0.0)
    })?;
    brep(Revolution::new(*frame, section)).map(|r| Surface::Revolution(Arc::new(r)))
}

/// A spline surface as the simplest surface it is within `fit`, the closest first: a coarser fit is only tried when a finer one finds nothing.
pub fn spline(s: NurbsSurface, fit: f64) -> Oriented {
    let at = |fit: f64| flat(&s, fit).or_else(|| turned(&s, fit)).or_else(|| along_a_line(&s, fit)).or_else(|| between_two(&s, fit));
    let mut tried = fit.min(FINEST);
    let mut found = at(tried);
    while found.is_none() && tried < fit {
        tried = (10.0 * tried).min(fit);
        found = at(tried);
    }
    found.unwrap_or_else(|| {
        // The kernel's poles are ends of `v`.
        let turned = !s.poles_u().is_empty() && s.poles_v().is_empty();
        Oriented { surface: Surface::Nurbs(Box::new(if turned { s.transposed() } else { s })), flipped: turned }
    })
}

/// Points of the surface on a grid, with the normal there.
fn grid(s: &NurbsSurface) -> Vec<(Point3, Vec3)> {
    let ((u0, u1), (v0, v1)) = (s.domain_u(), s.domain_v());
    let mut out = Vec::with_capacity(GRID * GRID);
    for i in 0..GRID {
        for j in 0..GRID {
            let share = |k: usize| (k as f64 + 0.3) / GRID as f64;
            let d = s.derivatives(u0 + (u1 - u0) * share(i), v0 + (v1 - v0) * share(j), 1);
            if let [a, b, ..] = d.as_slice()
                && let ([p, dv, ..], [du, ..]) = (a.as_slice(), b.as_slice())
            {
                out.push((*p, du.cross(*dv)));
            }
        }
    }
    out
}

/// The candidate, if the whole surface is on it and its normals all agree or all disagree.
fn verified(s: &NurbsSurface, candidate: Surface, fit: f64) -> Option<Oriented> {
    let (mut with, mut against) = (0, 0);
    for (p, normal) in grid(s) {
        if candidate.closest_point(p).ok()?.distance > fit {
            return None;
        }
        let Some(normal) = normal.normalized() else { continue };
        let uv = candidate.parameters(p, None).ok()?;
        let along = candidate.normal(uv.x, uv.y)?.dot(normal);
        if along > 0.9 {
            with += 1;
        } else if along < -0.9 {
            against += 1;
        } else {
            return None;
        }
    }
    (with == 0 || against == 0).then_some(Oriented { surface: candidate, flipped: against > 0 })
}

fn flat(s: &NurbsSurface, fit: f64) -> Option<Oriented> {
    let points = grid(s);
    let (at, normal) = points.iter().max_by(|a, b| a.1.norm_sq().total_cmp(&b.1.norm_sq()))?;
    verified(s, Surface::Plane(Plane::new(Frame::new(*at, *normal, None).ok()?).ok()?), fit)
}

/// The curves along one parameter at three values of the other, and one along the other.
fn iso(s: &NurbsSurface, along_u: bool) -> Option<([NurbsCurve; 3], NurbsCurve)> {
    let ((u0, u1), (v0, v1)) = (s.domain_u(), s.domain_v());
    let (lo, hi) = if along_u { (v0, v1) } else { (u0, u1) };
    let at = |share: f64| {
        let t = lo + (hi - lo) * share;
        if along_u { s.along_u(t) } else { s.along_v(t) }.ok()
    };
    let other = if along_u { s.along_v(u0) } else { s.along_u(v0) }.ok()?;
    Some(([at(0.23)?, at(0.51)?, at(0.83)?], other))
}

fn turned(s: &NurbsSurface, fit: f64) -> Option<Oriented> {
    [true, false].into_iter().find_map(|along_u| {
        let (rings, profile) = iso(s, along_u)?;
        let mut fitted = Vec::new();
        for r in &rings {
            fitted.push(circle(&samples(r), fit)?);
        }
        let widest = fitted.iter().max_by(|a, b| a.radius.total_cmp(&b.radius))?;
        let z = widest.normal;
        let slack = |r: f64| PARALLEL.max(4.0 * fit / r);
        if fitted.iter().any(|f| f.normal.cross(z).norm() > slack(f.radius) || (f.centre - widest.centre).cross(z).norm() > 2.0 * fit) {
            return None;
        }
        // The profile's point farthest out gives the meridian plane.
        let points = samples(&profile);
        let radial = |p: Point3| (p - widest.centre) - z * (p - widest.centre).dot(z);
        let far = *points.iter().max_by(|a, b| radial(**a).norm_sq().total_cmp(&radial(**b).norm_sq()))?;
        let frame = Frame::new(widest.centre, z, Some(radial(far))).ok()?;
        if points.iter().any(|&p| frame.to_local(p).y.abs() > 4.0 * fit) {
            return None;
        }
        verified(s, meridian(&profile, &frame, far, fit).ok()?, fit)
    })
}

fn along_a_line(s: &NurbsSurface, fit: f64) -> Option<Oriented> {
    [true, false].into_iter().find_map(|along_u| {
        let (rules, section) = iso(s, along_u)?;
        let mut lines = Vec::new();
        for r in &rules {
            lines.push(line(&samples(r), fit)?);
        }
        let z = lines.first()?.direction;
        if lines.iter().any(|l| l.direction.cross(z).norm() > PARALLEL) {
            return None;
        }
        verified(s, extruded(&Curve::Nurbs(section), z, fit).ok()?.surface, fit)
    })
}

/// The lines between the first and the last curve, when the surface is of degree one from the one to the other.
fn between_two(s: &NurbsSurface, fit: f64) -> Option<Oriented> {
    let ((u0, u1), (v0, v1)) = (s.domain_u(), s.domain_v());
    let one = |degree: usize, count: usize| degree == 1 && count == 2;
    let ((du, dv), (nu, nv)) = (s.degrees(), s.control_counts());
    let (a, b) = if one(dv, nv) {
        (s.along_u(v0).ok()?, s.along_u(v1).ok()?)
    } else if one(du, nu) {
        (s.along_v(u0).ok()?, s.along_v(u1).ok()?)
    } else {
        return None;
    };
    verified(s, Surface::Ruled(Arc::new(Ruled::new(&a, &b).ok()?)), fit)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIT: f64 = 1.0e-6;

    fn place() -> Frame {
        Frame::new(Vec3::new(3.0, -4.0, 12.0), Vec3::new(0.3, 0.5, 1.0), Some(Vec3::X)).unwrap()
    }
    fn at(x: f64, z: f64) -> Vec3 {
        place().to_world(Vec3::new(x, 0.0, z))
    }
    fn segment(a: Vec3, b: Vec3) -> NurbsCurve {
        NurbsCurve::bezier(vec![a, b]).unwrap()
    }

    /// The normal of the spline surface against that of what it was taken for, over the grid.
    fn agrees(s: &NurbsSurface, o: &Oriented) {
        for (p, n) in grid(s) {
            let uv = o.surface.parameters(p, None).unwrap();
            let own = o.surface.normal(uv.x, uv.y).unwrap() * if o.flipped { -1.0 } else { 1.0 };
            assert!(own.dot(n.normalized().unwrap()) > 0.999_999, "{:?}", o.surface);
        }
    }

    #[test]
    fn revolved_splines_are_the_surface_they_are() {
        let vertical = Frame::from_xy(at(9.0, 1.0), place().x, place().z).unwrap();
        let on_axis = Frame::from_xy(at(0.0, 1.0), place().x, place().z).unwrap();
        let cases: Vec<(&str, NurbsCurve)> = vec![
            ("Plane", segment(at(2.0, 1.0), at(5.0, 1.0))),
            ("Cylinder", segment(at(2.0, 1.0), at(2.0, 5.0))),
            ("Cone", segment(at(2.0, 1.0), at(4.0, 5.0))),
            ("Cone", segment(at(4.0, 1.0), at(2.0, 5.0))),
            ("Torus", NurbsCurve::arc(&vertical, 2.0, 0.3, 1.1).unwrap()),
            ("Torus", NurbsCurve::arc(&vertical, 2.0, 0.0, TAU).unwrap()),
            ("Sphere", NurbsCurve::arc(&on_axis, 7.0, -0.8, 1.9).unwrap()),
            ("Revolution", NurbsCurve::bezier(vec![at(2.0, 0.0), at(5.0, 1.0), at(1.0, 3.0), at(4.0, 5.0)]).unwrap()),
        ];
        for (name, profile) in cases {
            for angle in [0.9, 3.0, TAU] {
                let s = NurbsSurface::revolved(&profile, &place(), angle).unwrap();
                let o = spline(s.clone(), FIT);
                assert!(format!("{:?}", o.surface).starts_with(name), "{name}: {:?}", o.surface);
                agrees(&s, &o);
                let direct = revolved(&Curve::Nurbs(profile.clone()), &place(), FIT).unwrap();
                assert!(format!("{:?}", direct.surface).starts_with(name), "{name}: {:?}", direct.surface);
                agrees(&s, &direct);
            }
        }
    }

    #[test]
    fn extruded_ruled_and_free_splines() {
        let wave = NurbsCurve::bezier(vec![at(0.0, 0.0), at(3.0, 4.0), at(6.0, -4.0), at(9.0, 0.0)]).unwrap();
        let s = NurbsSurface::extruded(&wave, place().y * 5.0).unwrap();
        let o = spline(s.clone(), FIT);
        assert!(matches!(o.surface, Surface::Extrusion(_)));
        agrees(&s, &o);
        let direct = extruded(&Curve::Nurbs(wave.clone()), place().y, FIT).unwrap();
        agrees(&s, &direct);
        let other = mapped(&wave, |p| p * 0.5 + place().y * 7.0).unwrap();
        let s = NurbsSurface::ruled(&wave, &other).unwrap();
        let o = spline(s.clone(), FIT);
        assert!(matches!(o.surface, Surface::Ruled(_)));
        agrees(&s, &o);
        let bump: Vec<Point3> = (0..9).map(|k| Vec3::new((k / 3) as f64, (k % 3) as f64, if k == 4 { 1.0 } else { 0.0 })).collect();
        let k = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let s = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, bump, vec![1.0; 9]).unwrap();
        assert!(matches!(spline(s, FIT).surface, Surface::Nurbs(_)));
    }

    #[test]
    fn a_surface_a_little_off_is_not_taken() {
        let s = NurbsSurface::revolved(&segment(at(2.0, 1.0), at(2.001, 5.0)), &place(), 2.0).unwrap();
        assert!(matches!(spline(s, FIT).surface, Surface::Cone(_)));
        let bent = NurbsCurve::bezier(vec![at(2.0, 1.0), at(2.002, 2.0), at(1.998, 4.0), at(2.0, 5.0)]).unwrap();
        let s = NurbsSurface::revolved(&bent, &place(), 2.0).unwrap();
        assert!(matches!(spline(s.clone(), FIT).surface, Surface::Revolution(_)));
        // Nor when it would do: what fits closest is taken, not what is simplest.
        assert!(matches!(spline(s, 1.0e-3).surface, Surface::Revolution(_)));
    }
}
