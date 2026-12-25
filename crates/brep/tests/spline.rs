// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids with splines in them: extruded and revolved spline profiles and lofts, against areas and moments summed by the
//! test itself from points of their outlines.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::surface::Surface;
use nodalia_brep::topology::Brep;
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3, build, mass, tessellate};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn tol() -> Tolerance {
    Tolerance::DEFAULT
}

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

fn line(x: f64, y: f64) -> Seg {
    Seg::Line { to: v(x, y) }
}

fn random(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn spline(points: &[(f64, f64)], closed: bool) -> Seg {
    let points: Vec<Vec3> = points.iter().map(|&(x, y)| Vec3::new(x, y, 0.0)).collect();
    Seg::Spline(Arc::new(NurbsCurve::through(&points, closed).unwrap()))
}

/// A closed spline through points round `(cx, cy)` at distances about `r`.
fn blob(cx: f64, cy: f64, r: f64, wobble: f64, next: &mut impl FnMut() -> f64) -> Profile2 {
    let n = 5 + (next() * 5.0) as usize;
    let points: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let (a, r) = (TAU * i as f64 / n as f64, r * (1.0 + wobble * (next() - 0.5)));
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect();
    Profile2 { start: v(points[0].0, points[0].1), segs: vec![spline(&points, true)] }
}

/// A bar with a wavy top, a rounded corner and a straight rest.
fn wave(x0: f64, y0: f64, next: &mut impl FnMut() -> f64) -> Profile2 {
    let top: Vec<(f64, f64)> = (0..5).map(|i| (x0 + 40.0 - 8.0 * f64::from(i), y0 + 12.0 + 6.0 * next())).collect();
    let (end, first) = (top[4], top[0]);
    let segs = vec![
        line(x0 + 36.0, y0),
        Seg::Arc { center: v(x0 + 36.0, y0 + 4.0), sweep: PI / 2.0 },
        line(first.0, first.1),
        spline(&top, false),
        line(end.0, y0),
    ];
    Profile2 { start: v(end.0, y0), segs }
}

/// The integrals of `1`, `x` and `y` over a loop, by the shoelace formula on points of it, extrapolated.
fn plane_integrals(p: &Profile2) -> [f64; 3] {
    let pieces = p.resolve(&tol()).unwrap();
    let sums = |n: usize| {
        let mut out = [0.0; 3];
        let points: Vec<Vec2> = pieces.iter().flat_map(|p| (0..n).map(move |i| p.at(i as f64 / n as f64))).collect();
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            let c = a.cross(b);
            out[0] += 0.5 * c;
            out[1] += c * (a.x + b.x) / 6.0;
            out[2] += c * (a.y + b.y) / 6.0;
        }
        out
    };
    // Four sums and Romberg's scheme; the points of a spline are smooth in its parameter but for its knots, which 720 divides.
    let mut rows = [720, 1440, 2880, 5760].map(sums);
    for k in 1..4 {
        let f = 4f64.powi(k);
        for i in 0..4 - k as usize {
            let finer = rows[i + 1];
            for (x, y) in rows[i].iter_mut().zip(finer) {
                *x = (f * y - *x) / (f - 1.0);
            }
        }
    }
    if rows[0][0] < 0.0 { rows[0].map(|x| -x) } else { rows[0] }
}

fn frames() -> [Frame; 3] {
    [
        Frame::WORLD,
        Frame::new(Vec3::new(10.0, -4.0, 7.0), Vec3::new(1.0, 2.0, -1.0), None).unwrap(),
        Frame::new(Vec3::new(300.0, 500.0, -200.0), Vec3::new(-1.0, 0.3, 0.2), None).unwrap(),
    ]
}

/// A valid solid, and a watertight mesh of it within the chord asked for.
fn sound(b: &Brep, name: &str) -> mass::MassProperties {
    let report = b.validate(&tol());
    assert!(report.is_valid(), "{name}: {report}");
    let chord = 0.05;
    let mesh = tessellate::tessellate(b, chord).unwrap();
    assert!(mesh.check().is_watertight(), "{name}: the mesh leaks");
    let p = mass::solid_properties(b, b.solid_ids().next().unwrap()).unwrap();
    assert!((mesh.volume() - p.volume).abs() < chord * p.area, "{name}: mesh volume {} against {}", mesh.volume(), p.volume);
    let surfaces: Vec<Surface> = b.face_ids().map(|f| b.face(f).unwrap().surface.clone()).collect();
    for t in mesh.triangles.iter().step_by(7) {
        let c = t.iter().fold(Vec3::ZERO, |s, &i| s + mesh.vertices[i as usize]) / 3.0;
        let off = surfaces.iter().map(|s| s.closest_point(c).unwrap().distance).fold(f64::MAX, f64::min);
        assert!(off < 1.5 * chord, "{name}: a triangle is {off} away from every surface");
    }
    p
}

fn close(got: f64, want: f64, rel: f64, what: &str) {
    assert!((got - want).abs() <= rel * want.abs(), "{what}: {got} against {want}");
}

#[test]
fn extruded_splines_have_the_area_of_their_outline_times_the_height() {
    let mut next = random(5);
    for round in 0..12 {
        let mut profile =
            if round % 3 == 0 { Profile::new(wave(-20.0, -30.0, &mut next)) } else { Profile::new(blob(3.0, -2.0, 20.0, 0.5, &mut next)) };
        if round % 3 == 1 {
            profile.holes.push(blob(8.0, -2.0, 4.0, 0.4, &mut next));
            profile.holes.push(Profile2::circle(v(-6.0, -2.0), 3.0).unwrap());
        }
        let outer = plane_integrals(&profile.outer);
        let want = profile.holes.iter().map(plane_integrals).fold(outer, |s, h| [s[0] - h[0], s[1] - h[1], s[2] - h[2]]);
        for frame in frames() {
            let b = build::extrude(&profile, &frame, 7.5, &tol()).unwrap();
            let p = sound(&b, &format!("extrusion {round}"));
            close(p.volume, 7.5 * want[0], 1.0e-9, "volume");
            let centre = frame.to_world(Vec3::new(want[1] / want[0], want[2] / want[0], 3.75));
            assert!(p.centroid.distance(centre) < 1.0e-7, "centroid {:?} against {centre:?}", p.centroid);
            let walls: f64 = std::iter::once(&profile.outer)
                .chain(&profile.holes)
                .flat_map(|l| l.resolve(&tol()).unwrap())
                .map(|p| p.curve().unwrap().length())
                .sum();
            close(p.area, 2.0 * want[0] + 7.5 * walls, 1.0e-9, "area");
        }
    }
}

#[test]
fn revolved_splines_obey_pappus() {
    let mut next = random(9);
    for round in 0..8 {
        // A ring of a blob, a wavy bar off the axis, and a vase that stands on the axis.
        let profile = match round % 3 {
            0 => blob(30.0, 5.0, 12.0, 0.5, &mut next),
            1 => wave(10.0, -8.0, &mut next),
            _ => {
                let side: Vec<(f64, f64)> = (0..6).map(|i| (6.0 + 8.0 * next(), 7.0 * f64::from(i))).collect();
                Profile2 { start: v(0.0, 0.0), segs: vec![line(side[0].0, 0.0), spline(&side, false), line(0.0, 35.0), line(0.0, 0.0)] }
            }
        };
        let [_, across, _] = plane_integrals(&profile);
        for (frame, angle) in frames().into_iter().zip([TAU, 1.0, 4.0]) {
            let b = build::revolve_by(&Profile::new(profile.clone()), &frame, angle, &tol()).unwrap();
            let p = sound(&b, &format!("revolution {round} by {angle}"));
            close(p.volume, angle * across, 1.0e-9, "volume");
        }
    }
}

#[test]
fn the_volume_of_a_loft_is_that_of_its_sections() {
    let ngon = |n: usize, r: f64, turn: f64| {
        let points: Vec<Vec2> = (0..n).map(|i| TAU * i as f64 / n as f64 + turn).map(|a| v(r * a.cos() + 1.0, r * a.sin())).collect();
        Profile2::polygon(&points).unwrap()
    };
    let arch = |top: f64| Profile2 {
        start: v(20.0, 0.0),
        segs: vec![Seg::bezier(v(20.0, 0.0), &[v(18.0, top), v(-18.0, top), v(-20.0, 0.0)]).unwrap(), line(0.0, -12.0), line(20.0, 0.0)],
    };
    let mut next = random(21);
    let mut cases: Vec<(String, Profile2, Profile2)> = vec![
        ("hexagon turned by 20 degrees".into(), ngon(6, 20.0, 0.0), ngon(6, 9.0, 0.35)),
        ("triangle to circle".into(), ngon(3, 20.0, 0.1), Profile2::circle(v(2.0, 3.0), 5.0).unwrap()),
        ("circle to pentagon".into(), Profile2::circle(v(-1.0, 0.0), 14.0).unwrap(), ngon(5, 6.0, 0.4)),
        ("two arches".into(), arch(20.0), arch(32.0)),
        (
            "circles with different starts".into(),
            Profile2::circle(v(4.0, 4.0), 6.0).unwrap(),
            Profile2 { start: v(4.0, 13.0), segs: vec![Seg::Arc { center: v(4.0, 4.0), sweep: -TAU }] },
        ),
    ];
    for k in 0..6 {
        let quad = |next: &mut dyn FnMut() -> f64| {
            let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| v(x * (10.0 + 8.0 * next()), y * (10.0 + 8.0 * next())));
            Profile2::polygon(&corners).unwrap()
        };
        cases.push((format!("quadrilaterals {k}"), quad(&mut next), quad(&mut next)));
    }
    let height = 23.0;
    for (name, low, high) in &cases {
        for frame in frames() {
            let b = build::loft(&[(-3.0, low.clone()), (height - 3.0, high.clone())], &frame, &tol()).unwrap_or_else(|e| panic!("{name}: {e}"));
            let p = sound(&b, name);
            // Cut by the mesh of the middle section: the area of a section is a square function of the height.
            let (a, c) = (plane_integrals(low)[0], plane_integrals(high)[0]);
            let middle = middle_section(&b, &frame, 0.5 * height - 3.0);
            close(p.volume, height / 6.0 * (a + 4.0 * middle + c), 1.0e-6, name);
        }
    }
}

/// The area at a height of a loft, from the points halfway up its sides: the outline is walked side by side. The
/// parameters of a ruled surface are those of its rational curves, which for an arc are not its angles.
fn middle_section(b: &Brep, frame: &Frame, z: f64) -> f64 {
    let mut area = 0.0;
    for f in b.face_ids() {
        let face = b.face(f).unwrap();
        let edges: Vec<_> = b.loop_(face.outer).unwrap().coedges.iter().map(|&c| *b.coedge(c).unwrap()).collect();
        // The sides are bounded by the edge below, a line up, the edge above and a line down; the ends lie flat.
        if edges.len() != 4 || matches!(&face.surface, Surface::Plane(p) if p.frame.z.dot(frame.z).abs() > 1.0 - 1.0e-9) {
            continue;
        }
        let along = |k: usize, s: f64| {
            let e = b.edge(edges[k].edge).unwrap();
            let s = if edges[k].reversed { 1.0 - s } else { s };
            frame.to_local(e.curve.point(e.t0 + (e.t1 - e.t0) * s))
        };
        let n = 4000;
        let at = |i: usize| match &face.surface {
            Surface::Ruled(s) => {
                let (lo, hi) = s.domain();
                frame.to_local(s.point(lo + (hi - lo) * i as f64 / f64::from(n), 0.5))
            }
            _ => (along(0, i as f64 / f64::from(n)) + along(2, 1.0 - i as f64 / f64::from(n))) * 0.5,
        };
        assert!((at(0).z - z).abs() < 1.0e-9);
        area += (0..n as usize).map(|i| (at(i), at(i + 1))).map(|(p, q)| 0.5 * (p.x * q.y - p.y * q.x)).sum::<f64>();
    }
    area
}

#[test]
fn what_cannot_be_built_right_is_refused() {
    let unsupported =
        |r: Result<Brep, BrepError>, what: &str| assert!(matches!(r, Err(BrepError::Unsupported(_))), "{what}: {:?}", r.map(|_| "a solid"));
    let topology = |r: Result<Brep, BrepError>, what: &str| assert!(matches!(r, Err(BrepError::Topology(_))), "{what}: {:?}", r.map(|_| "a solid"));
    let flat = |outer: Profile2| build::extrude(&Profile::new(outer), &Frame::WORLD, 5.0, &tol());
    let closed_by = |c1: Vec2, c2: Vec2, end: Vec2| {
        let arch = Seg::bezier(v(10.0, 0.0), &[c1, c2, end]).unwrap();
        Profile2 { start: v(10.0, 0.0), segs: vec![arch, line(0.0, -20.0), line(10.0, -20.0), line(10.0, 0.0)] }
    };
    topology(flat(closed_by(v(-20.0, 20.0), v(30.0, 20.0), v(0.0, 0.0))), "a spline that crosses itself");
    topology(flat(closed_by(v(10.0, -30.0), v(0.0, -30.0), v(0.0, 0.0))), "a spline through the line below");
    unsupported(flat(closed_by(v(0.0, 10.0), v(10.0, 10.0), v(0.0, 0.0))), "a cusp");
    unsupported(flat(closed_by(v(10.0, 0.0), v(3.0, 10.0), v(0.0, 0.0))), "a spline that stops where it starts");
    let drop = Seg::bezier(v(0.0, 0.0), &[v(20.0, 20.0), v(-20.0, 20.0), v(0.0, 0.0)]).unwrap();
    unsupported(flat(Profile2 { start: v(0.0, 0.0), segs: vec![drop.clone()] }), "a drop");
    // The same with its corner between two pieces is fine.
    let Seg::Spline(c) = &drop else { panic!() };
    let halves = [(0.0, 0.5), (0.5, 1.0)].map(|(a, b)| Seg::Spline(Arc::new(c.part(a, b).unwrap())));
    assert!(flat(Profile2 { start: v(0.0, 0.0), segs: halves.to_vec() }).unwrap().validate(&tol()).is_valid());
    assert!(matches!(flat(Profile2 { start: v(0.0, 1.0), segs: vec![drop] }), Err(BrepError::Topology(_))), "a gap before the spline");
    let lifted = NurbsCurve::through(&[Vec3::ZERO, Vec3::new(5.0, 5.0, 1.0), Vec3::new(0.0, 9.0, 0.0)], true).unwrap();
    assert!(flat(Profile2 { start: v(0.0, 0.0), segs: vec![Seg::Spline(Arc::new(lifted))] }).is_err(), "off the plane");

    let mut next = random(2);
    let mut holed = Profile::new(blob(0.0, 0.0, 10.0, 0.0, &mut next));
    holed.holes.push(Profile2::circle(v(6.0, 0.0), 4.5).unwrap());
    topology(build::extrude(&holed, &Frame::WORLD, 5.0, &tol()), "a hole out of the side");
    unsupported(build::extrude_tapered(&Profile::new(blob(0.0, 0.0, 10.0, 0.0, &mut next)), &Frame::WORLD, 5.0, 0.1, &tol()), "a draft angle");
    let turned = |p: Profile2| build::revolve(&p, &Frame::WORLD, &tol());
    topology(turned(blob(5.0, 0.0, 10.0, 0.0, &mut next)), "a spline across the axis");
    let onto_axis = Seg::bezier(v(10.0, 0.0), &[v(10.0, 5.0), v(5.0, 10.0), v(0.0, 10.0)]).unwrap();
    unsupported(turned(Profile2 { start: v(0.0, 0.0), segs: vec![line(10.0, 0.0), onto_axis, line(0.0, 0.0)] }), "a spline to the axis");

    let loft = |s: &[(f64, Profile2)]| build::loft(s, &Frame::WORLD, &tol());
    let square = |r: f64| Profile2::rectangle(-r, -r, r, r).unwrap();
    let diamond = |turn: f64| {
        let at = |k: usize| TAU * (k as f64 / 4.0) - 0.75 * PI + turn;
        Profile2::polygon(&(0..4).map(|k| v(10.0 * at(k).cos(), 10.0 * at(k).sin())).collect::<Vec<_>>()).unwrap()
    };
    assert!(loft(&[(0.0, square(10.0)), (5.0, diamond(0.7))]).is_ok());
    unsupported(loft(&[(0.0, square(10.0)), (5.0, diamond(PI))]), "a square turned half round");
    unsupported(loft(&[(0.0, square(10.0)), (5.0, Profile2::polygon(&[v(0.0, 0.0), v(9.0, 0.0), v(0.0, 9.0)]).unwrap())]), "four sides and three");
    let u = [(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (6.0, 10.0), (6.0, -6.0), (-6.0, -6.0), (-6.0, 10.0), (-10.0, 10.0)];
    let u = Profile2::polygon(&u.map(|(x, y)| v(x, y))).unwrap();
    unsupported(loft(&[(0.0, u.clone()), (5.0, u)]), "a section that turns back round its middle");
    unsupported(loft(&[(0.0, square(10.0)), (5.0, square(5.0)), (10.0, square(10.0))]), "three squares");
    unsupported(loft(&[(0.0, square(10.0))]), "one section");
    assert!(loft(&[(5.0, square(10.0)), (0.0, square(5.0))]).is_err() && loft(&[(f64::NAN, square(10.0)), (0.0, square(5.0))]).is_err());
    let circle = |r: f64| Profile2::circle(Vec2::ZERO, r).unwrap();
    assert!(loft(&[(0.0, circle(20.0)), (20.0, circle(0.1)), (40.0, circle(20.0))]).is_ok());
    unsupported(loft(&[(0.0, circle(20.0)), (30.0, circle(0.1)), (40.0, circle(20.0))]), "three circles whose parabola passes the axis");
}

#[test]
fn the_nearest_point_of_a_swept_or_ruled_surface_is_nearer_than_any_of_a_grid() {
    let mut next = random(77);
    let frame = frames()[1];
    let square = Profile2::rectangle(-9.0, -8.0, 10.0, 7.0).unwrap();
    let round = Profile2::circle(v(1.0, 1.0), 5.0).unwrap();
    let solids = [
        build::extrude(&Profile::new(wave(-20.0, -10.0, &mut next)), &frame, 9.0, &tol()).unwrap(),
        build::revolve(&wave(15.0, -10.0, &mut next), &frame, &tol()).unwrap(),
        build::loft(&[(0.0, square), (12.0, round)], &frame, &tol()).unwrap(),
    ];
    let mut kinds = 0;
    for b in &solids {
        for f in b.face_ids() {
            let s = b.face(f).unwrap().surface.clone();
            let (u, w) = match &s {
                Surface::Extrusion(e) => (e.base.curve().domain(), (-5.0, 14.0)),
                Surface::Revolution(r) => ((0.0, TAU), r.base.curve().domain()),
                Surface::Ruled(r) => (r.domain(), (0.0, 1.0)),
                _ => continue,
            };
            kinds += 1;
            let at = |i: f64, j: f64| (u.0 + (u.1 - u.0) * i, w.0 + (w.1 - w.0) * j);
            let grid: Vec<Vec3> = (0..=300)
                .flat_map(|i| (0..=60).map(move |j| (f64::from(i) / 300.0, f64::from(j) / 60.0)))
                .map(|(i, j)| at(i, j))
                .map(|(x, y)| s.point(x, y))
                .collect();
            for _ in 0..60 {
                let p = frame.to_world(Vec3::new(60.0 * next() - 30.0, 60.0 * next() - 30.0, 12.0 * next()));
                let found = s.closest_point(p).unwrap();
                let best = grid.iter().map(|q| q.distance(p)).fold(f64::MAX, f64::min);
                assert!(found.distance <= best + 1.0e-9, "{} against {best}", found.distance);
                assert!((s.point(found.uv.x, found.uv.y).distance(p) - found.distance).abs() < 1.0e-9);
                assert!(best - found.distance < 0.5, "a grid cannot miss by that much: {} against {best}", found.distance);
            }
            for _ in 0..20 {
                let (x, y) = at(0.02 + 0.96 * next(), 0.02 + 0.96 * next());
                let h = 1.0e-5;
                let (su, sv) = s.partials(x, y);
                assert!(((s.point(x + h, y) - s.point(x - h, y)) / (2.0 * h) - su).norm() < 1.0e-4 * (1.0 + su.norm()));
                assert!(((s.point(x, y + h) - s.point(x, y - h)) / (2.0 * h) - sv).norm() < 1.0e-4 * (1.0 + sv.norm()));
            }
        }
    }
    assert!(kinds >= 6, "{kinds} swept and ruled faces");
}

/// A profile as polygons fine enough for areas good to a ten-millionth, the outer one counter-clockwise and the holes clockwise.
fn polygons(p: &Profile) -> Vec<Vec<Vec2>> {
    let fine = |l: &Profile2, ccw: bool| {
        let n = 6000;
        let mut points: Vec<Vec2> =
            l.resolve(&tol()).unwrap().iter().flat_map(|p| (0..n).map(move |i| p.at(i as f64 / f64::from(n))).collect::<Vec<_>>()).collect();
        if (moments(&points)[0] > 0.0) != ccw {
            points.reverse();
        }
        points
    };
    std::iter::once(fine(&p.outer, true)).chain(p.holes.iter().map(|h| fine(h, false))).collect()
}

fn moments(points: &[Vec2]) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let c = a.cross(b);
        out = [out[0] + 0.5 * c, out[1] + c * (a.x + b.x) / 6.0, out[2] + c * (a.y + b.y) / 6.0];
    }
    out
}

/// The part of a polygon where `n·p <= d`.
fn clipped(points: &[Vec2], n: Vec2, d: f64) -> Vec<Vec2> {
    let mut out = Vec::new();
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let (fa, fb) = (n.dot(a) - d, n.dot(b) - d);
        if fa <= 0.0 {
            out.push(a);
        }
        if (fa <= 0.0) != (fb <= 0.0) {
            out.push(a + (b - a) * (fa / (fa - fb)));
        }
    }
    out
}

/// The area common to a polygon and the circle about the origin with radius `r`: side by side, triangles where the side is
/// inside and sectors where it is not.
fn in_circle(points: &[Vec2], c: Vec2, r: f64) -> f64 {
    let mut area = 0.0;
    for (i, &a) in points.iter().enumerate() {
        let (p, q) = (a - c, points[(i + 1) % points.len()] - c);
        let d = q - p;
        let (b, k) = (p.dot(d), d.dot(d));
        let disc = b * b - k * (p.dot(p) - r * r);
        let mut stops = vec![0.0, 1.0];
        if disc > 0.0 {
            stops.extend([(-b - disc.sqrt()) / k, (-b + disc.sqrt()) / k].into_iter().filter(|t| *t > 0.0 && *t < 1.0));
        }
        stops.sort_by(f64::total_cmp);
        for w in stops.windows(2) {
            let (u, v, m) = (p + d * w[0], p + d * w[1], p + d * (0.5 * (w[0] + w[1])));
            area += if m.dot(m) <= r * r { 0.5 * u.cross(v) } else { 0.5 * r * r * u.cross(v).atan2(u.dot(v)) };
        }
    }
    area
}

/// The volume of the prism over `polygons` between `z` = 0 and `h` where `n·p <= d`; `n.z` is positive.
fn below_plane(polygons: &[Vec<Vec2>], h: f64, n: Vec3, d: f64) -> f64 {
    // The height of the part below, (d − nx x − ny y)/nz, cut off at 0 and at h.
    let above_zero = |shift: f64| -> f64 {
        let (gx, gy, g0) = (-n.x / n.z, -n.y / n.z, d / n.z - shift);
        let part = |p: &Vec<Vec2>| {
            let [a, x, y] = moments(&clipped(p, v(-gx, -gy), g0));
            g0 * a + gx * x + gy * y
        };
        polygons.iter().map(part).sum()
    };
    above_zero(0.0) - above_zero(h)
}

/// All four combinations against what the two solids have in common. Returns how many were refused; solids that touch or almost
/// do can also fail to close.
fn combinations(a: &Brep, b: &Brep, common: f64, touching: bool, name: &str) -> usize {
    let volume = |x: &Brep| x.solid_ids().map(|s| mass::solid_properties(x, s).unwrap().volume).sum::<f64>();
    let (va, vb) = (volume(a), volume(b));
    let mut refused = 0;
    for (x, y, op, want) in [
        (a, b, BooleanOp::Union, va + vb - common),
        (a, b, BooleanOp::Intersection, common),
        (a, b, BooleanOp::Difference, va - common),
        (b, a, BooleanOp::Difference, vb - common),
    ] {
        let name = format!("{name}, {op:?}");
        match boolean(x, y, op, &tol()) {
            Ok(r) => {
                let report = r.validate(&tol());
                assert!(report.is_valid(), "{name}: {report}");
                assert!((volume(&r) - want).abs() < 1.0e-6 * va.max(vb), "{name}: {} against {want}", volume(&r));
                let mesh = tessellate::tessellate(&r, 0.05).unwrap();
                assert!(mesh.check().is_watertight(), "{name}: the mesh leaks");
                // What was cut is put together again.
                if op == BooleanOp::Difference && common > 1.0 {
                    let rest = boolean(x, y, BooleanOp::Intersection, &tol()).unwrap();
                    let whole = match boolean(&r, &rest, BooleanOp::Union, &tol()) {
                        Err(e) if touching => {
                            println!("{name}, put together: {e}");
                            refused += 1;
                            continue;
                        }
                        whole => whole.unwrap_or_else(|e| panic!("{name}, put together: {e}")),
                    };
                    assert!((volume(&whole) - volume(x)).abs() < 1.0e-9 * volume(x), "{name}, put together");
                    // A tool that only just touches can leave the line where it did.
                    let (faces, all) = (whole.face_ids().count(), x.face_ids().count());
                    assert!(faces == all || touching && faces > all, "{name}, put together: {faces} faces for {all}");
                }
            }
            Err(BrepError::Degenerate(_)) if want.abs() < 1.0e-6 * va => {}
            Err(BrepError::Unsupported(_)) => refused += 1,
            Err(BrepError::Topology(why)) if touching => {
                println!("{name}: {why}");
                refused += 1;
            }
            Err(e) => panic!("{name}: {e}"),
        }
    }
    refused
}

/// A prism with splines in its outline, its polygons and its height.
fn prism(round: usize, frame: &Frame, next: &mut impl FnMut() -> f64) -> (Brep, Vec<Vec<Vec2>>, f64) {
    let mut profile = if round.is_multiple_of(3) { Profile::new(wave(-20.0, -8.0, next)) } else { Profile::new(blob(0.0, 0.0, 20.0, 0.5, next)) };
    if round % 3 == 2 {
        profile.holes.push(blob(4.0, -2.0, 5.0, 0.4, next));
    }
    let h = 8.0 + 6.0 * next();
    (build::extrude(&profile, frame, h, &tol()).unwrap(), polygons(&profile), h)
}

fn within(frame: &Frame, inner: &Frame) -> Frame {
    let turn = |d: Vec3| frame.to_world(d) - frame.origin;
    Frame::new(frame.to_world(inner.origin), turn(inner.z), Some(turn(inner.x))).unwrap()
}

#[test]
fn spline_prisms_with_boxes_along_them_match_clipped_outlines() {
    let mut next = random(31);
    let (mut refused, rounds) = (0, 24);
    for round in 0..rounds {
        let frame = frames()[round % 3];
        let (a, polygons, h) = prism(round, &frame, &mut next);
        let turn = TAU * next();
        let (x, size) = (Vec2::new(turn.cos(), turn.sin()), v(6.0 + 24.0 * next(), 6.0 + 24.0 * next()));
        let corner = v(24.0 * next() - 24.0, 24.0 * next() - 24.0);
        // From below, from above, right through and inside.
        let (z0, z1) = [(-2.0, 0.6 * h), (0.3 * h, h + 3.0), (-1.0, h + 1.0), (0.0, h), (0.2 * h, 0.7 * h)][round % 5];
        let at = Frame::new(Vec3::new(corner.x, corner.y, z0), Vec3::Z, Some(Vec3::new(x.x, x.y, 0.0))).unwrap();
        let b = build::cuboid(&within(&frame, &at), size.x, size.y, z1 - z0, &tol()).unwrap();
        let y = v(-x.y, x.x);
        let cut = |p: &Vec<Vec2>| {
            let sides = [(x, x.dot(corner) + size.x), (x * -1.0, -x.dot(corner)), (y, y.dot(corner) + size.y), (y * -1.0, -y.dot(corner))];
            moments(&sides.iter().fold(p.clone(), |p, &(n, d)| clipped(&p, n, d)))[0]
        };
        let common = polygons.iter().map(cut).sum::<f64>() * (z1.min(h) - z0.max(0.0));
        refused += combinations(&a, &b, common, false, &format!("box {round}"));
    }
    println!("boxes along: {refused} of {} refused", 4 * rounds);
    assert_eq!(refused, 0);
}

#[test]
fn spline_prisms_with_cylinders_along_them_match_areas_in_a_circle() {
    let mut next = random(32);
    let (mut refused, rounds) = (0, 24);
    for round in 0..rounds {
        let frame = frames()[round % 3];
        let (a, polygons, h) = prism(round, &frame, &mut next);
        let (c, r) = (v(40.0 * next() - 20.0, 40.0 * next() - 20.0), 2.0 + 10.0 * next());
        let (z0, z1) = [(-2.0, 0.6 * h), (0.3 * h, h + 3.0), (-1.0, h + 1.0), (0.0, h), (0.2 * h, 0.7 * h)][round % 5];
        let at = Frame::new(Vec3::new(c.x, c.y, z0), Vec3::Z, None).unwrap();
        let b = build::cylinder(&within(&frame, &at), r, z1 - z0, &tol()).unwrap();
        let common = polygons.iter().map(|p| in_circle(p, c, r)).sum::<f64>() * (z1.min(h) - z0.max(0.0));
        refused += combinations(&a, &b, common, false, &format!("cylinder {round}"));
    }
    println!("cylinders along: {refused} of {} refused", 4 * rounds);
    assert_eq!(refused, 0);
}

#[test]
fn spline_prisms_cut_by_a_slanting_plane_match_the_volume_below_it() {
    let mut next = random(33);
    let (mut refused, rounds) = (0, 18);
    for round in 0..rounds {
        let frame = frames()[round % 3];
        let (a, polygons, h) = prism(round, &frame, &mut next);
        let (turn, lean) = (TAU * next(), 0.02 + 1.2 * next());
        let n = Vec3::new(turn.cos() * lean.sin(), turn.sin() * lean.sin(), lean.cos());
        let o = Vec3::new(12.0 * next() - 6.0, 12.0 * next() - 6.0, h * next());
        // A block so big that only its top is near.
        let side = Frame::new(o, n, None).unwrap();
        let at = Frame::new(o - side.x * 100.0 - side.y * 100.0 - n * 100.0, n, Some(side.x)).unwrap();
        let b = build::cuboid(&within(&frame, &at), 200.0, 200.0, 100.0, &tol()).unwrap();
        refused += combinations(&a, &b, below_plane(&polygons, h, n, n.dot(o)), false, &format!("plane {round}"));
    }
    println!("slanting planes: {refused} of {} refused", 4 * rounds);
    assert_eq!(refused, 0);
}

#[test]
fn tools_that_touch_a_spline_or_almost_do_are_right_or_refused() {
    let mut next = random(34);
    let (mut refused, mut done) = (0, 0);
    let nudges = [0.0, 1.0e-8, -1.0e-8, 3.0e-7, -3.0e-7, 1.5e-6, -1.5e-6, 1.0e-5, -1.0e-5, 1.0e-4, -1.0e-4, 1.0e-2, -1.0e-2];
    for round in 0..39 {
        let frame = frames()[round % 3];
        let (a, polygons, h) = prism(round / 13, &frame, &mut next);
        let nudge = nudges[round % 13];
        // Its farthest point in some direction, where the box or the cylinder is put, outside of it or inside.
        let turn = TAU * next();
        let n = v(turn.cos(), turn.sin());
        let top = polygons[0].iter().copied().fold(polygons[0][0], |m, p| if p.dot(n) > m.dot(n) { p } else { m });
        let (z0, z1) = (0.25 * h, h + 2.0);
        for tool in 0..3 {
            let (b, common) = if tool == 0 {
                let y = v(-n.y, n.x);
                let corner = top + n * nudge - y * 30.0;
                let at = Frame::new(Vec3::new(corner.x, corner.y, z0), Vec3::Z, Some(Vec3::new(n.x, n.y, 0.0))).unwrap();
                let area = moments(&clipped(&polygons[0], n * -1.0, -n.dot(corner)))[0];
                (build::cuboid(&within(&frame, &at), 20.0, 60.0, z1 - z0, &tol()).unwrap(), area * (h - z0))
            } else {
                let r = 5.0;
                let c = if tool == 1 { top + n * (r + nudge) } else { top - n * (60.0 + nudge) };
                let r = if tool == 1 { r } else { 60.0 };
                let at = Frame::new(Vec3::new(c.x, c.y, z0), Vec3::Z, None).unwrap();
                let area = polygons.iter().map(|p| in_circle(p, c, r)).sum::<f64>();
                (build::cylinder(&within(&frame, &at), r, z1 - z0, &tol()).unwrap(), area * (h - z0))
            };
            refused += combinations(&a, &b, common, true, &format!("touch {round}, tool {tool}, off by {nudge}"));
            done += 4;
        }
    }
    println!("touching: {refused} of {done} refused");
    assert!(refused <= 20, "{refused} refused");
}

#[test]
fn prisms_on_one_spline_share_its_faces_whichever_way_they_were_made() {
    let mut next = random(35);
    for round in 0..12 {
        let frame = frames()[round % 3];
        let profile = if round % 2 == 0 { wave(-20.0, -8.0, &mut next) } else { blob(0.0, 0.0, 20.0, 0.5, &mut next) };
        let area = moments(&polygons(&Profile::new(profile.clone()))[0])[0];
        let a = build::extrude(&Profile::new(profile.clone()), &frame, 10.0, &tol()).unwrap();
        // From a height of `z` on, upwards or, mirrored, downwards.
        let other = |z: f64, h: f64, down: bool| {
            let (axis, profile) = if down {
                let mirror = |p: Vec2| v(p.x, -p.y);
                let segs = profile.segs.iter().map(|s| match s {
                    Seg::Line { to } => Seg::Line { to: mirror(*to) },
                    Seg::Arc { center, sweep } => Seg::Arc { center: mirror(*center), sweep: -sweep },
                    Seg::Spline(c) => {
                        let points = c.control_points().iter().map(|p| Vec3::new(p.x, -p.y, 0.0)).collect();
                        Seg::Spline(Arc::new(NurbsCurve::new(c.degree(), c.knots().to_vec(), points, c.weights().to_vec()).unwrap()))
                    }
                });
                (-Vec3::Z, Profile2 { start: mirror(profile.start), segs: segs.collect() })
            } else {
                (Vec3::Z, profile.clone())
            };
            let at = Frame::new(Vec3::new(0.0, 0.0, z), axis, Some(Vec3::X)).unwrap();
            build::extrude(&Profile::new(profile), &within(&frame, &at), h, &tol()).unwrap()
        };
        for down in [false, true] {
            // Half in, on top of it, and in the middle.
            for (from, to) in [(6.0, 15.0), (10.0, 15.0), (3.0, 7.0), (0.0, 10.0)] {
                let b = if down { other(to, to - from, true) } else { other(from, to - from, false) };
                let name = format!("{round}, down {down}, {from} to {to}");
                let common = area * (to.min(10.0) - from);
                assert_eq!(combinations(&a, &b, common, false, &name), 0, "{name}");
                let union = boolean(&a, &b, BooleanOp::Union, &tol()).unwrap();
                assert_eq!(union.face_ids().count(), a.face_ids().count(), "{name}");
            }
        }
    }
}

#[test]
fn many_cuts_in_a_row_leave_what_inclusion_and_exclusion_says() {
    let mut next = random(36);
    for round in 0..4 {
        let frame = frames()[round % 3];
        let block =
            build::cuboid(&within(&frame, &Frame::new(Vec3::new(-50.0, -50.0, 0.0), Vec3::Z, Some(Vec3::X)).unwrap()), 100.0, 100.0, 12.0, &tol())
                .unwrap();
        let (mut body, mut want) = (block, 120_000.0);
        // Nine pockets with splines, and holes through the wall of each.
        for k in 0..9 {
            let (cx, cy, z0) = (33.0 * f64::from(k % 3) - 33.0, 33.0 * f64::from(k / 3) - 33.0, 6.0 * next() - 1.0);
            let pocket = Profile::new(blob(cx, cy, 11.0, 0.3, &mut next));
            let polygon = &polygons(&pocket)[0];
            let at = Frame::new(Vec3::new(0.0, 0.0, z0), Vec3::Z, Some(Vec3::X)).unwrap();
            let tool = build::extrude(&pocket, &within(&frame, &at), 14.0, &tol()).unwrap();
            body = boolean(&body, &tool, BooleanOp::Difference, &tol()).unwrap();
            want -= moments(polygon)[0] * (12.0 - z0.max(0.0));
            let (c, r) = (v(cx + 11.0, cy + 3.0 * next()), 2.0 + next());
            let at = Frame::new(Vec3::new(c.x, c.y, -1.0), Vec3::Z, None).unwrap();
            body = boolean(&body, &build::cylinder(&within(&frame, &at), r, 14.0, &tol()).unwrap(), BooleanOp::Difference, &tol()).unwrap();
            want -= PI * r * r * 12.0 - in_circle(polygon, c, r) * (12.0 - z0.max(0.0));
        }
        let p = sound(&body, &format!("chain {round}"));
        close(p.volume, want, 1.0e-6, "volume");
    }
}

#[test]
fn combinations_that_need_an_intersection_with_no_closed_form_are_refused() {
    let mut next = random(37);
    let a = build::extrude(&Profile::new(blob(0.0, 0.0, 20.0, 0.3, &mut next)), &Frame::WORLD, 10.0, &tol()).unwrap();
    let (beside, across) = (blob(25.0, 0.0, 12.0, 0.2, &mut next), Frame::new(Vec3::new(-40.0, 0.0, 5.0), Vec3::X, None).unwrap());
    let round = Profile2::circle(v(20.0, 0.0), 9.0).unwrap();
    let tools = [
        ("another spline that crosses it", build::extrude(&Profile::new(beside.clone()), &Frame::WORLD, 10.0, &tol()).unwrap()),
        ("a hole across it", build::cylinder(&across, 2.0, 80.0, &tol()).unwrap()),
        ("a ball", build::sphere(&Frame::from_xy(Vec3::new(20.0, 0.0, 5.0), Vec3::X, Vec3::Y).unwrap(), 4.0, &tol()).unwrap()),
        ("a revolved spline", build::revolve(&blob(30.0, 0.0, 8.0, 0.2, &mut next), &Frame::WORLD, &tol()).unwrap()),
        ("a loft", build::loft(&[(-2.0, Profile2::rectangle(10.0, -9.0, 30.0, 9.0).unwrap()), (12.0, round)], &Frame::WORLD, &tol()).unwrap()),
    ];
    for (name, tool) in &tools {
        for op in [BooleanOp::Union, BooleanOp::Intersection, BooleanOp::Difference] {
            let r = boolean(&a, tool, op, &tol());
            assert!(matches!(r, Err(BrepError::Unsupported(_))), "{name}, {op:?}: {:?}", r.map(|_| "a solid"));
        }
    }
    // Splines that are apart are no obstacle, however near.
    let (one, other) = (Profile2::circle(v(0.0, 0.0), 5.0).unwrap(), blob(0.0, 0.0, 9.0, 0.0, &mut next));
    let tube = Profile { outer: other.clone(), holes: vec![one] };
    let tube = build::extrude(&tube, &Frame::WORLD, 10.0, &tol()).unwrap();
    let ring = Profile { outer: blob(0.0, 0.0, 9.6, 0.0, &mut next), holes: vec![blob(0.0, 0.0, 9.3, 0.0, &mut next)] };
    let ring = build::extrude(&ring, &Frame::WORLD, 10.0, &tol()).unwrap();
    let both = boolean(&tube, &ring, BooleanOp::Union, &tol()).unwrap();
    assert_eq!((both.solid_count(), both.face_ids().count()), (2, 8));
}
