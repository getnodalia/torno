// SPDX-License-Identifier: MIT OR Apache-2.0
//! The curves and surfaces of the kernel as entities of ISO 10303-42.
//!
//! Every surface is written so that the normal of the STEP entity is the kernel's natural normal, so the sense of a face is
//! written as it is.

use super::spline::{self, FOLLOWING_DEGREE, Patch, Spline};
use super::{Data, Notes, real, reals, refs};
use nodalia_brep::curve::{Circle, Curve};
use nodalia_brep::helix::Helicoid;
use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::surface::{Cone, Surface, Torus};
use nodalia_brep::topology::{Brep, FaceId};
use nodalia_brep::{Frame, Point3, Vec2, Vec3};
use std::f64::consts::FRAC_PI_8;

/// How near (mm) a spline stays to a curve or surface that has no entity of its own, unless the model is very large.
const FOLLOW: f64 = 1.0e-8;
/// The same as a share of the model's size: the arithmetic is no finer.
const FOLLOW_SHARE: f64 = 1.0e-14;
/// Points taken along every edge of a face to find the part of its surface it covers.
const SAMPLES: usize = 128;
/// How far (mm) an edge of a helicoid face may be from the place found for it on the helicoid.
const ON_SURFACE: f64 = 1.0e-4;

fn tolerance(size: f64) -> f64 {
    FOLLOW.max(FOLLOW_SHARE * size)
}

/// Equal steps of at most an eighth of a half turn.
fn turns(a: f64, b: f64) -> Vec<f64> {
    let n = ((b - a) / FRAC_PI_8).ceil().clamp(1.0, 1.0e5);
    (0..=n as usize).map(|i| if i == n as usize { b } else { a + (b - a) * i as f64 / n }).collect()
}

/// The distinct knots and how often each is there.
fn multiplicities(knots: &[f64]) -> (String, String) {
    let runs: Vec<(usize, f64)> = knots.chunk_by(|a, b| a == b).filter_map(|c| Some((c.len(), *c.first()?))).collect();
    let counts: Vec<String> = runs.iter().map(|r| r.0.to_string()).collect();
    (format!("({})", counts.join(",")), reals(runs.iter().map(|r| r.1)))
}

fn rational(weights: &[f64]) -> bool {
    weights.windows(2).any(|w| w.first() != w.last())
}

fn logical(x: bool) -> &'static str {
    if x { ".T." } else { ".F." }
}

fn spline_curve(data: &mut Data, s: &Spline) -> u64 {
    let points: Vec<u64> = s.points.iter().map(|&p| data.point(p)).collect();
    let (degree, points) = (s.degree, refs(&points));
    let closed = logical(s.points.first().zip(s.points.last()).is_some_and(|(a, b)| a.distance(*b) <= 1.0e-9));
    let (counts, knots) = multiplicities(&s.knots);
    if rational(&s.weights) {
        let weights = reals(s.weights.iter().copied());
        data.add(format_args!(
            "(BOUNDED_CURVE()B_SPLINE_CURVE({degree},{points},.UNSPECIFIED.,{closed},.F.)B_SPLINE_CURVE_WITH_KNOTS({counts},{knots},.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE({weights})REPRESENTATION_ITEM(''))"
        ))
    } else {
        data.add(format_args!("B_SPLINE_CURVE_WITH_KNOTS('',{degree},{points},.UNSPECIFIED.,{closed},.F.,{counts},{knots},.UNSPECIFIED.)"))
    }
}

fn spline_surface(data: &mut Data, s: &Patch) -> u64 {
    let points: Vec<u64> = s.points.iter().map(|&p| data.point(p)).collect();
    let rows: Vec<String> = points.chunks(s.nv.max(1)).map(refs).collect();
    let points = format!("({})", rows.join(","));
    let (du, dv) = (s.du, s.dv);
    let row = |i: usize| s.points.get(i * s.nv..(i + 1) * s.nv).unwrap_or_default();
    let near = |a: &Point3, b: &Point3| a.distance(*b) <= 1.0e-9;
    let u_closed = logical(row(0).iter().zip(row(s.nu.saturating_sub(1))).all(|(a, b)| near(a, b)));
    let v_closed = logical((0..s.nu).all(|i| row(i).first().zip(row(i).last()).is_some_and(|(a, b)| near(a, b))));
    let (u_counts, u_knots) = multiplicities(&s.ku);
    let (v_counts, v_knots) = multiplicities(&s.kv);
    if rational(&s.weights) {
        let rows: Vec<String> = s.weights.chunks(s.nv.max(1)).map(|w| reals(w.iter().copied())).collect();
        let weights = format!("({})", rows.join(","));
        data.add(format_args!(
            "(BOUNDED_SURFACE()B_SPLINE_SURFACE({du},{dv},{points},.UNSPECIFIED.,{u_closed},{v_closed},.F.)B_SPLINE_SURFACE_WITH_KNOTS({u_counts},{v_counts},{u_knots},{v_knots},.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE({weights})REPRESENTATION_ITEM('')SURFACE())"
        ))
    } else {
        data.add(format_args!(
            "B_SPLINE_SURFACE_WITH_KNOTS('',{du},{dv},{points},.UNSPECIFIED.,{u_closed},{v_closed},.F.,{u_counts},{v_counts},{u_knots},{v_knots},.UNSPECIFIED.)"
        ))
    }
}

fn circle(data: &mut Data, c: &Circle) -> u64 {
    let place = data.axis(&c.frame);
    data.add(format_args!("CIRCLE('',#{place},{})", real(c.radius)))
}

/// A spline along a curve that has no entity, over the same parameters.
fn followed(data: &mut Data, breaks: &[f64], size: f64, jet: impl Fn(f64) -> [Vec3; 3]) -> Result<u64, String> {
    let (knots, [points]) = spline::following(breaks, tolerance(size), |t| [jet(t)])?;
    let weights = vec![1.0; points.len()];
    Ok(spline_curve(data, &Spline { degree: FOLLOWING_DEGREE, knots, points, weights }))
}

/// The curve of an edge from `t0` to `t1`.
pub fn curve(data: &mut Data, curve: &Curve, t0: f64, t1: f64, notes: &mut Notes) -> Result<u64, String> {
    Ok(match curve {
        Curve::Line(l) => {
            let from = data.point(l.origin + l.direction * t0);
            let along = data.direction(l.direction);
            let vector = data.add(format_args!("VECTOR('',#{along},1.0)"));
            data.add(format_args!("LINE('',#{from},#{vector})"))
        }
        Curve::Circle(c) => circle(data, c),
        Curve::Ellipse(e) => {
            let place = data.axis(&e.frame);
            data.add(format_args!("ELLIPSE('',#{place},{},{})", real(e.major), real(e.minor)))
        }
        Curve::Nurbs(n) => {
            let s = spline::part(n, t0, t1)?;
            spline_curve(data, &s)
        }
        // A spiral that neither widens nor rises is a circle, with the same parameter.
        Curve::Spiral(s) if s.widening == 0.0 && s.rise == 0.0 && s.radius != 0.0 => {
            let sign = s.radius.signum();
            let f = s.frame;
            let frame = Frame { origin: f.origin + f.z * s.height, x: f.x * sign, y: f.y * sign, z: f.z };
            circle(data, &Circle { frame, radius: s.radius.abs() })
        }
        Curve::Spiral(s) => {
            notes.add("a spiral (helix) edge is written as a spline within 1e-8 mm of it");
            let size = s.frame.origin.norm() + s.widest(t0, t1) + (s.height.abs() + (s.rise * t0).abs().max((s.rise * t1).abs()));
            followed(data, &turns(t0, t1), size, |t| {
                let d = s.derivatives(t, 2);
                let at = |k: usize| d.get(k).copied().unwrap_or(Vec3::ZERO);
                [at(0), at(1), at(2)]
            })?
        }
        Curve::Quartic(q) => {
            notes.add("an edge where two quadrics cut each other is written as a spline within 1e-8 mm of it");
            let (centre, radius) = q.ball();
            followed(data, &q.marks(t0, t1), centre.norm() + radius, |t| q.jet(t))?
        }
    })
}

/// Points along every edge of a face, loop by loop.
fn boundary(brep: &Brep, face: FaceId, per_edge: usize) -> Result<Vec<Point3>, String> {
    let kernel = |e: nodalia_brep::BrepError| e.to_string();
    let mut out = Vec::new();
    for l in brep.face_loops(face).map_err(kernel)? {
        for &c in &brep.loop_(l).map_err(kernel)?.coedges {
            let coedge = brep.coedge(c).map_err(kernel)?;
            let e = brep.edge(coedge.edge).map_err(kernel)?;
            out.extend((0..=per_edge).map(|i| {
                let s = i as f64 / per_edge as f64;
                let s = if coedge.reversed { 1.0 - s } else { s };
                e.curve.point(e.t0 + (e.t1 - e.t0) * s)
            }));
        }
    }
    Ok(out)
}

fn cone(data: &mut Data, c: &Cone, brep: &Brep, face: FaceId) -> Result<u64, String> {
    // The heights of the boundary along the axis, from the apex.
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for p in boundary(brep, face, 8)? {
        let h = c.frame.to_local(p).z;
        (lo, hi) = (lo.min(h), hi.max(h));
    }
    let slack = 1.0e-9 * (1.0 + hi - lo);
    if lo < -slack && hi > slack {
        return Err("a face of a cone on both sides of its apex".into());
    }
    // STEP places a cone where its radius is not negative and runs it on along the axis: turn the axis to the face.
    let below = -lo > hi;
    let h = if below { -lo } else { hi };
    let f = if below { Frame { origin: c.frame.origin, x: c.frame.x, y: -c.frame.y, z: -c.frame.z } } else { c.frame };
    let place = data.axis(&Frame { origin: f.origin + f.z * h, ..f });
    Ok(data.add(format_args!("CONICAL_SURFACE('',#{place},{},{})", real(h * c.tan()), real(c.half_angle))))
}

fn revolution(data: &mut Data, frame: &Frame, meridian: &Spline) -> u64 {
    let curve = spline_curve(data, meridian);
    let origin = data.point(frame.origin);
    let axis = data.direction(frame.z);
    let place = data.add(format_args!("AXIS1_PLACEMENT('',#{origin},#{axis})"));
    data.add(format_args!("SURFACE_OF_REVOLUTION('',#{curve},#{place})"))
}

fn torus(data: &mut Data, t: &Torus) -> Result<u64, String> {
    let f = t.frame;
    Ok(if t.major == 0.0 {
        let place = data.axis(&f);
        data.add(format_args!("SPHERICAL_SURFACE('',#{place},{})", real(t.minor)))
    } else if t.major >= t.minor {
        let place = data.axis(&f);
        data.add(format_args!("TOROIDAL_SURFACE('',#{place},{},{})", real(t.major), real(t.minor)))
    } else if t.major > 0.0 {
        let place = data.axis(&f);
        data.add(format_args!("DEGENERATE_TOROIDAL_SURFACE('',#{place},{},{},.T.)", real(t.major), real(t.minor)))
    } else {
        // The inner part of a torus that crosses its axis: programs differ on the normal of the degenerate torus there, so it
        // is written as the arc it is, turned round the axis.
        let p = t.pole().ok_or("a torus with a negative radius and no poles")?;
        let meridian = Frame { origin: f.origin + f.x * t.major, x: f.x, y: f.z, z: -f.y };
        let arc = NurbsCurve::arc(&meridian, t.minor, -p, 2.0 * p).map_err(|e| e.to_string())?;
        let (a, b) = arc.domain();
        let arc = spline::part(&arc, a, b)?;
        revolution(data, &f, &arc)
    })
}

/// A helicoid has no entity: the part of it that the face covers, as a spline. The surface is straight along `v`.
fn helicoid(data: &mut Data, s: &Helicoid, brep: &Brep, face: FaceId, notes: &mut Notes) -> Result<u64, String> {
    let surface = Surface::Helicoid(Box::new(*s));
    let (mut low, mut high) = (Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
    let mut hint = None;
    for p in boundary(brep, face, SAMPLES)? {
        let uv = surface.parameters(p, hint).map_err(|e| e.to_string())?;
        if !(surface.point(uv.x, uv.y).distance(p) <= ON_SURFACE) {
            return Err("a helicoid face whose edges cannot be placed on it".into());
        }
        hint = Some(uv);
        (low.x, low.y) = (low.x.min(uv.x), low.y.min(uv.y));
        (high.x, high.y) = (high.x.max(uv.x), high.y.max(uv.y));
    }
    if !(low.x <= high.x && low.y <= high.y) {
        return Err("a helicoid face without edges".into());
    }
    // A little more than the samples show, as an edge may reach between two of them.
    let pad = |a: f64, b: f64| (a - 0.01 * (b - a) - 1.0e-3, b + 0.01 * (b - a) + 1.0e-3);
    let ((u0, u1), (v0, v1)) = (pad(low.x, high.x), pad(low.y, high.y));
    notes.add("a helicoid face is written as a spline surface within 1e-8 mm of it");
    let f = s.frame;
    let at = |u: f64, v: f64| {
        let (sin, cos) = u.sin_cos();
        let (out, round) = (f.x * cos + f.y * sin, f.y * cos - f.x * sin);
        let radius = s.radius + s.widening * u + s.line.x * v;
        let p = surface.point(u, v);
        let d = out * s.widening + round * radius + f.z * s.rise;
        let dd = round * (2.0 * s.widening) - out * radius;
        [p, d, dd]
    };
    let size = f.origin.norm() + surface.point(u0, v0).distance(f.origin).max(surface.point(u1, v1).distance(f.origin));
    let (ku, [first, second]) = spline::following(&turns(u0, u1), tolerance(size), |u| [at(u, v0), at(u, v1)])?;
    let nu = first.len();
    let points: Vec<Point3> = first.into_iter().zip(second).flat_map(|(a, b)| [a, b]).collect();
    let weights = vec![1.0; points.len()];
    let patch = Patch { du: FOLLOWING_DEGREE, dv: 1, ku, kv: vec![v0, v0, v1, v1], nu, nv: 2, points, weights };
    Ok(spline_surface(data, &patch))
}

/// The surface of a face. Its normal is the kernel's natural normal.
pub fn surface(data: &mut Data, brep: &Brep, face: FaceId, notes: &mut Notes) -> Result<u64, String> {
    let kernel = |e: nodalia_brep::BrepError| e.to_string();
    Ok(match &brep.face(face).map_err(kernel)?.surface {
        Surface::Plane(s) => {
            let place = data.axis(&s.frame);
            data.add(format_args!("PLANE('',#{place})"))
        }
        Surface::Cylinder(s) => {
            let place = data.axis(&s.frame);
            data.add(format_args!("CYLINDRICAL_SURFACE('',#{place},{})", real(s.radius)))
        }
        Surface::Cone(c) => cone(data, c, brep, face)?,
        Surface::Sphere(s) => {
            let place = data.axis(&s.frame);
            data.add(format_args!("SPHERICAL_SURFACE('',#{place},{})", real(s.radius)))
        }
        Surface::Torus(t) => torus(data, t)?,
        Surface::Helicoid(s) => helicoid(data, s, brep, face, notes)?,
        Surface::Extrusion(s) => {
            let section = s.section().map_err(kernel)?;
            let (a, b) = section.domain();
            let section = spline::part(&section, a, b)?;
            let curve = spline_curve(data, &section);
            let along = data.direction(s.frame.z);
            let vector = data.add(format_args!("VECTOR('',#{along},1.0)"));
            data.add(format_args!("SURFACE_OF_LINEAR_EXTRUSION('',#{curve},#{vector})"))
        }
        Surface::Revolution(s) => {
            let base = s.base.curve();
            let (a, b) = base.domain();
            let mut meridian = spline::part(base, a, b)?;
            let f = s.frame;
            meridian.points.iter_mut().for_each(|p| *p = f.origin + f.x * p.x + f.z * p.y);
            revolution(data, &f, &meridian)
        }
        Surface::Ruled(s) => {
            let patch = spline::ruled(s.low(), s.high())?;
            spline_surface(data, &patch)
        }
        Surface::Nurbs(s) => {
            let ((du, dv), (nu, nv)) = (s.degrees(), s.control_counts());
            let (ku, kv) = (s.knots_u().to_vec(), s.knots_v().to_vec());
            let patch = Patch { du, dv, ku, kv, nu, nv, points: s.control_points().to_vec(), weights: s.weights().to_vec() };
            spline_surface(data, &spline::clamped(patch)?)
        }
    })
}
