// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids with splines in them: extruded and revolved spline profiles and lofts, against areas and moments summed by the
//! test itself from points of their outlines.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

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
