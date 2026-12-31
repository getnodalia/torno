// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids of revolution by any angle, against Pappus's theorems.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/membership.rs"]
mod membership;

use membership::{Operand, judge};
use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::build::{revolve, revolve_by};
use nodalia_brep::mass::{MassProperties, solid_properties};
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::surface::Surface;
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::Brep;
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const T: Tolerance = Tolerance::DEFAULT;

fn line(x: f64, y: f64) -> Seg {
    Seg::Line { to: Vec2::new(x, y) }
}
fn arc(x: f64, y: f64, sweep: f64) -> Seg {
    Seg::Arc { center: Vec2::new(x, y), sweep }
}
fn from(x: f64, y: f64, segs: Vec<Seg>) -> Profile2 {
    Profile2 { start: Vec2::new(x, y), segs }
}
fn poly(points: &[(f64, f64)]) -> Profile2 {
    Profile2::polygon(&points.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>()).unwrap()
}

/// Line integrals round a loop, by Simpson's rule on its own description and without the crate:
/// `∬dA`, `∬x dA`, `∬x² dA`, `∬xz dA`, `∮x ds`.
fn integrals(p: &Profile2) -> [f64; 5] {
    let mut at = p.start;
    let mut sum = [0.0; 5];
    for seg in &p.segs {
        let (point, end): (Box<dyn Fn(f64) -> (Vec2, Vec2)>, Vec2) = match seg.clone() {
            Seg::Line { to } => (Box::new(move |s| (at + (to - at) * s, to - at)), to),
            Seg::Arc { center, sweep } => {
                let (d, turn) = (at - center, move |v: Vec2, a: f64| Vec2::new(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos()));
                let f = move |s: f64| {
                    let r = turn(d, sweep * s);
                    (center + r, Vec2::new(-r.y, r.x) * sweep)
                };
                (Box::new(f), center + turn(d, sweep))
            }
            Seg::Spline(_) => panic!("no outline here has a spline"),
        };
        let n = 2000;
        for i in 0..=n {
            let w = if i == 0 || i == n { 1.0 } else { f64::from(2 + 2 * (i % 2)) } / f64::from(3 * n);
            let (q, d) = point(f64::from(i) / f64::from(n));
            for (slot, x) in
                sum.iter_mut().zip([q.x * d.y, 0.5 * q.x * q.x * d.y, q.x.powi(3) / 3.0 * d.y, 0.5 * q.x * q.x * q.y * d.y, q.x * d.norm()])
            {
                *slot += w * x;
            }
        }
        at = end;
    }
    if sum[0] < 0.0 {
        for x in &mut sum[..4] {
            *x = -*x;
        }
    }
    sum
}

/// Volume, area and centroid (in the frame) of a profile turned by `angle`.
fn pappus(p: &Profile, angle: f64) -> (f64, f64, Vec3) {
    let mut m = integrals(&p.outer);
    for h in &p.holes {
        let k = integrals(h);
        for i in 0..4 {
            m[i] -= k[i];
        }
        m[4] += k[4];
    }
    let v = angle * m[1];
    let ends = if angle < TAU { 2.0 * m[0] } else { 0.0 };
    (v, angle * m[4] + ends, Vec3::new(m[2] * angle.sin(), m[2] * (1.0 - angle.cos()), m[3] * angle) / v)
}

fn mass(b: &Brep) -> MassProperties {
    solid_properties(b, b.solid_ids().next().unwrap()).unwrap()
}

fn counts(b: &Brep) -> (usize, usize, usize) {
    (b.vertex_count(), b.edge_count(), b.face_count())
}

fn profiles() -> Vec<(&'static str, Profile)> {
    let hole = |outer: Profile2, holes: Vec<Profile2>| Profile { outer, holes };
    let circle = |x: f64, y: f64, r: f64| Profile2::circle(Vec2::new(x, y), r).unwrap();
    // The half width at the axis of a circle of radius `r` about a centre `c` from it, and the angle to there.
    let chord = |c: f64, r: f64| ((r * r - c * c).sqrt(), (-c / r).acos());
    let (apple, apple_turn) = chord(1.0, 2.0);
    let (lemon, lemon_turn) = chord(-1.5, 3.0);
    let one = Profile::new;
    vec![
        ("rectangle off the axis", one(poly(&[(10.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0)]))),
        ("rectangle on the axis", one(poly(&[(0.0, 0.0), (15.0, 0.0), (15.0, 20.0), (0.0, 20.0)]))),
        ("the same clockwise from the middle of the axis", one(poly(&[(0.0, 8.0), (0.0, 20.0), (15.0, 20.0), (15.0, 0.0), (0.0, 0.0)]))),
        ("cone", one(poly(&[(0.0, 0.0), (5.0, 0.0), (0.0, 7.0)]))),
        ("triangle with a corner on the axis", one(poly(&[(0.0, 3.0), (6.0, 0.0), (7.0, 5.0)]))),
        (
            "a ring that opens to the axis",
            one(poly(&[(0.0, 0.0), (6.0, 0.0), (6.0, 9.0), (0.0, 9.0), (0.0, 7.0), (3.0, 6.0), (4.0, 2.0), (0.0, 2.0)])),
        ),
        (
            "two parts on the axis and a corner between",
            one(poly(&[(0.0, 0.0), (6.0, 0.0), (6.0, 9.0), (0.0, 9.0), (0.0, 7.0), (4.0, 6.0), (0.0, 4.5), (4.0, 3.0), (0.0, 2.0)])),
        ),
        ("half disc of a horn torus, outside", one(from(14.0, -14.0, vec![arc(14.0, 0.0, PI), line(14.0, -14.0)]))),
        ("half disc of a horn torus, inside", one(from(3.0, 3.0, vec![arc(3.0, 0.0, PI), line(3.0, 3.0)]))),
        ("horn torus", one(circle(3.0, 1.0, 3.0))),
        ("quarter of a horn torus on the axis", one(from(0.0, 0.0, vec![line(3.0, 0.0), line(3.0, 3.0), arc(3.0, 0.0, FRAC_PI_2)]))),
        ("under a horn torus", one(from(0.0, 0.0, vec![arc(3.0, 0.0, FRAC_PI_2), line(3.0, -5.0), line(0.0, -5.0), line(0.0, 0.0)]))),
        ("apple", one(from(0.0, -apple, vec![arc(1.0, 0.0, 2.0 * apple_turn), line(0.0, -apple)]))),
        ("half an apple", one(from(0.0, 0.0, vec![line(3.0, 0.0), arc(1.0, 0.0, apple_turn), line(0.0, 0.0)]))),
        ("lemon", one(from(0.0, -lemon, vec![arc(-1.5, 0.0, 2.0 * lemon_turn), line(0.0, -lemon)]))),
        (
            "cylinder with a lemon bitten out",
            one(from(
                0.0,
                -lemon,
                vec![line(0.0, -4.0), line(5.0, -4.0), line(5.0, 4.0), line(0.0, 4.0), line(0.0, lemon), arc(-1.5, 0.0, -2.0 * lemon_turn)],
            )),
        ),
        ("ball", one(from(0.0, -2.0, vec![arc(0.0, 0.0, PI), line(0.0, -2.0)]))),
        ("hollow ball", one(from(0.0, -3.0, vec![arc(0.0, 0.0, PI), line(0.0, 2.0), arc(0.0, 0.0, -PI), line(0.0, -3.0)]))),
        ("crescent between two poles", one(from(0.0, -apple, vec![arc(1.0, 0.0, 2.0 * apple_turn), arc(0.0, 0.0, -PI)]))),
        ("ring torus", one(circle(5.0, 0.0, 1.5))),
        ("ring torus with a smaller one in it", hole(circle(5.0, 0.0, 1.5), vec![circle(5.2, 0.1, 0.7)])),
        (
            "tube wall with two channels",
            hole(poly(&[(4.0, 0.0), (9.0, 0.0), (9.0, 8.0), (4.0, 8.0)]), vec![circle(6.0, 2.0, 1.0), poly(&[(5.0, 4.0), (7.0, 5.0), (6.0, 7.0)])]),
        ),
        ("shaft with a channel", hole(poly(&[(0.0, 0.0), (9.0, 0.0), (9.0, 8.0), (0.0, 8.0)]), vec![circle(5.0, 4.0, 2.0)])),
    ]
}

fn frames() -> [Frame; 3] {
    [
        Frame::WORLD,
        Frame::new(Vec3::new(-30.0, 12.5, 7.0), Vec3::new(1.0, -2.0, 0.5), Some(Vec3::new(0.3, 0.1, 2.0))).unwrap(),
        Frame::new(Vec3::new(700.0, -400.0, 90.0), Vec3::new(0.2, 0.3, -1.0), None).unwrap(),
    ]
}

#[test]
fn every_profile_by_every_angle_matches_pappus() {
    let mut refused = Vec::new();
    for (name, p) in profiles() {
        for frame in frames() {
            for angle in [0.01, 0.3, 1.0, FRAC_PI_2, 2.5, PI - 1e-4, PI, PI + 1e-4, 4.0, 1.5 * PI, 6.2, TAU] {
                let what = format!("{name} by {angle} at {:?}", frame.origin);
                let b = match revolve_by(&p, &frame, angle, &T) {
                    Ok(b) => b,
                    Err(e) => {
                        refused.push(format!("{what}: {e}"));
                        continue;
                    }
                };
                let report = b.validate(&T);
                assert!(report.is_valid(), "{what}: {report}");
                assert_eq!(b.solid_count(), 1);
                let (v, a, c) = pappus(&p, angle);
                let m = mass(&b);
                // Far from the origin the boundary integrals cancel terms of the size `distance × area`, and the
                // longitude of a point next to a pole is only as good as the rounding of its coordinates.
                let slack = 1e-12 * frame.origin.norm() * a;
                assert!((m.volume - v).abs() < 1e-10 * v + slack, "{what}: volume {} is not {v}", m.volume);
                assert!((m.area - a).abs() < 1e-9 * a, "{what}: area {} is not {a}", m.area);
                assert!(m.centroid.distance(frame.to_world(c)) < 1e-9 + 100.0 * slack * frame.origin.norm() / v, "{what}: centroid {:?}", m.centroid);
                let chord = 0.1;
                let mesh = tessellate(&b, chord).unwrap();
                assert!(mesh.check().is_watertight(), "{what}: {:?}", mesh.check());
                assert!((mesh.volume() - v).abs() < 2.0 * chord * a, "{what}: mesh volume {} is not {v}", mesh.volume());
                assert!((mesh.area() - a).abs() < 0.1 * a, "{what}: mesh area {} is not {a}", mesh.area());
            }
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn the_faces_edges_and_vertices_are_the_ones_expected() {
    let build = |name: &str, angle: f64| {
        let (_, p) = profiles().into_iter().find(|(n, _)| *n == name).unwrap();
        revolve_by(&p, &Frame::WORLD, angle, &T).unwrap()
    };
    // Off the axis: the profile twice and an arc for every corner.
    assert_eq!(counts(&build("rectangle off the axis", 1.0)), (8, 12, 6));
    // On the axis the ends share an edge, and are one face when they lie in one plane.
    assert_eq!(counts(&build("rectangle on the axis", 1.0)), (6, 9, 5));
    assert_eq!(counts(&build("rectangle on the axis", PI)), (4, 6, 4));
    assert_eq!(counts(&build("the same clockwise from the middle of the axis", PI)), (4, 6, 4));
    assert_eq!(counts(&build("cone", PI)), (3, 4, 3));
    // The face the two ends make has a hole where the ring opens to the axis.
    let c = build("a ring that opens to the axis", PI);
    assert_eq!(c.face_count(), 7);
    assert_eq!(c.face_ids().map(|f| c.face(f).unwrap().inner.len()).sum::<usize>(), 1);
    // A corner on the axis is not an edge: the ends stay two faces.
    assert_eq!(counts(&build("triangle with a corner on the axis", PI)), (5, 8, 5));
    assert_eq!(counts(&build("ball", PI)), (2, 2, 2));
    assert_eq!(counts(&build("ball", 1.0)), (2, 3, 3));
    // Closed profiles without a corner.
    assert_eq!(counts(&build("ring torus", 1.0)), (2, 3, 3));
    assert_eq!(counts(&build("horn torus", 1.0)), (1, 2, 3));
    assert_eq!(counts(&build("horn torus", TAU)), (3, 2, 1));
    // Voids.
    for name in ["hollow ball", "a ring that opens to the axis", "ring torus with a smaller one in it", "cylinder with a lemon bitten out"] {
        let b = build(name, TAU);
        assert_eq!(b.solid(b.solid_ids().next().unwrap()).unwrap().shells.len(), 2, "{name}");
        assert_eq!(b.shell_ids().count(), 2, "{name}");
    }
}

#[test]
fn the_solid_lies_counter_clockwise_from_the_half_plane() {
    let p = Profile::new(poly(&[(2.0, 0.0), (3.0, 0.0), (3.0, 1.0), (2.0, 1.0)]));
    let b = revolve_by(&p, &Frame::WORLD, FRAC_PI_2, &T).unwrap();
    for v in b.vertex_ids() {
        let q = b.vertex(v).unwrap().point;
        assert!(q.x > -1e-12 && q.y > -1e-12);
    }
    assert!(mass(&b).centroid.y > 1.0);
}

#[test]
fn angles_near_half_and_whole_turns_are_snapped_or_refused_by_the_tolerance() {
    let p = Profile::new(poly(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]));
    let faces = |angle: f64| revolve_by(&p, &Frame::WORLD, angle, &T).map(|b| b.face_count());
    assert_eq!(faces(PI + 5e-8).unwrap(), 4);
    assert_eq!(faces(PI - 5e-8).unwrap(), 4);
    assert_eq!(faces(PI + 5e-7).unwrap(), 5);
    assert_eq!(faces(TAU - 5e-8).unwrap(), 3);
    // A slit narrower than the tolerance at some corner, but not at all of them.
    let stepped = Profile::new(poly(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.1, 5.0), (0.1, 6.0), (0.0, 6.0)]));
    assert!(matches!(revolve_by(&stepped, &Frame::WORLD, TAU - 5e-6, &T), Err(BrepError::Degenerate(_))));
    assert!(matches!(revolve_by(&stepped, &Frame::WORLD, 5e-6, &T), Err(BrepError::Degenerate(_))));
}

#[test]
fn hostile_parameters_are_errors() {
    let good = Profile::new(poly(&[(1.0, 0.0), (2.0, 0.0), (2.0, 1.0)]));
    for angle in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0, -1.0, 7.0, 1e300, 1e-300, 1e-12] {
        assert!(revolve_by(&good, &Frame::WORLD, angle, &T).is_err(), "{angle}");
    }
    let bad = [
        ("crosses the axis", poly(&[(-1.0, 0.0), (2.0, 0.0), (2.0, 1.0)])),
        ("behind the axis", poly(&[(-1.0, 0.0), (-2.0, 0.0), (-2.0, 1.0)])),
        ("an arc that bulges over the axis", from(1.0, 2.0, vec![arc(1.0, 0.0, PI), line(1.0, 2.0)])),
        ("a whole circle over the axis", Profile2::circle(Vec2::new(1.0, 0.0), 2.0).unwrap()),
        ("a bow tie", poly(&[(1.0, 0.0), (3.0, 2.0), (3.0, 0.0), (1.0, 2.0)])),
        ("a corner on a side", poly(&[(1.0, 0.0), (5.0, 0.0), (5.0, 4.0), (3.0, 0.0), (1.0, 4.0)])),
        ("on the axis alone", poly(&[(0.0, 0.0), (0.0, 1.0), (0.0, 2.0)])),
        ("not a number", from(1.0, 0.0, vec![line(f64::NAN, 1.0), line(1.0, 0.0)])),
        ("huge", poly(&[(1.0, 0.0), (1e8, 0.0), (1e8, 1e8)])),
        ("infinite", from(1.0, 0.0, vec![arc(f64::INFINITY, 0.0, 1.0), line(1.0, 0.0)])),
        ("open", from(1.0, 0.0, vec![line(2.0, 0.0), line(2.0, 1.0)])),
        ("nothing", from(1.0, 0.0, vec![])),
    ];
    for (name, p) in bad {
        for angle in [1.0, PI, TAU] {
            assert!(revolve_by(&Profile::new(p.clone()), &Frame::WORLD, angle, &T).is_err(), "{name} by {angle}");
        }
        assert!(revolve(&p, &Frame::WORLD, &T).is_err(), "{name}");
    }
    let bent = Frame { x: Vec3::new(1.0, 1.0, 0.0), ..Frame::WORLD };
    let lost = Frame { origin: Vec3::new(f64::NAN, 0.0, 0.0), ..Frame::WORLD };
    let far = Frame { origin: Vec3::new(1e13, 0.0, 0.0), ..Frame::WORLD };
    for f in [bent, lost, far] {
        assert!(revolve_by(&good, &f, 1.0, &T).is_err());
    }
}

#[test]
fn arcs_whose_circle_reaches_the_axis_sweep_tori_with_poles() {
    // Half a horn torus: `∬x dA` of a half disc on the far side of its diameter is `R·πr²/2 + 2r³/3`.
    let r = 14.0;
    let p = Profile::new(from(r, -r, vec![arc(r, 0.0, PI), line(r, -r)]));
    let b = revolve_by(&p, &Frame::WORLD, 1.5 * PI, &T).unwrap();
    let v = 1.5 * PI * (r * PI * r * r / 2.0 + 2.0 * r.powi(3) / 3.0);
    assert!((mass(&b).volume / v - 1.0).abs() < 1e-12);
    // The whole horn torus: 2π²Rr² and 4π²Rr with R = r.
    let whole = revolve(&Profile2::circle(Vec2::new(3.0, 0.0), 3.0).unwrap(), &Frame::WORLD, &T).unwrap();
    let m = mass(&whole);
    assert!((m.volume / (2.0 * PI * PI * 27.0) - 1.0).abs() < 1e-12, "{}", m.volume);
    assert!((m.area / (4.0 * PI * PI * 9.0) - 1.0).abs() < 1e-12, "{}", m.area);
    // A circle a little off touching the axis: as far as the tolerance it touches, beyond it there is a hole or a crossing.
    for (off, faces) in [(5e-7, Some(1)), (-5e-7, Some(1)), (5e-6, Some(1)), (-5e-6, None)] {
        let b = revolve(&Profile2::circle(Vec2::new(3.0 + off, 0.0), 3.0).unwrap(), &Frame::WORLD, &T);
        assert_eq!(b.as_ref().ok().map(Brep::face_count), faces, "{off}: {:?}", b.err());
    }
    let surfaces = |b: &Brep| b.face_ids().filter(|&f| matches!(b.face(f).unwrap().surface, Surface::Torus(_))).count();
    assert_eq!((surfaces(&b), surfaces(&whole)), (1, 1));
}

/// A slab between two half planes: the points that lie at most `angle` round from the `xz` half plane.
fn within_turn(p: Vec3, angle: f64) -> bool {
    let a = p.y.atan2(p.x);
    (if a < 0.0 { a + TAU } else { a }) < angle
}

fn frame_at(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: Vec3::new(x, y, z), ..Frame::WORLD }
}

fn boxed(lo: Vec3, size: Vec3) -> Operand {
    Operand {
        brep: nodalia_brep::build::cuboid(&frame_at(lo.x, lo.y, lo.z), size.x, size.y, size.z, &T).unwrap(),
        volume: size.x * size.y * size.z,
        inside: Box::new(move |p| {
            let q = p - lo;
            q.x > 0.0 && q.y > 0.0 && q.z > 0.0 && q.x < size.x && q.y < size.y && q.z < size.z
        }),
    }
}

/// A cylinder along Z.
fn rod(x: f64, y: f64, z: f64, r: f64, h: f64) -> Operand {
    Operand {
        brep: nodalia_brep::build::cylinder(&frame_at(x, y, z), r, h, &T).unwrap(),
        volume: PI * r * r * h,
        inside: Box::new(move |p| (p.x - x).hypot(p.y - y) < r && p.z > z && p.z < z + h),
    }
}

/// A solid of revolution whose profile, a convex polygon given counter-clockwise, is turned by `angle`.
fn turned(points: &[(f64, f64)], angle: f64) -> Operand {
    let p = Profile::new(poly(points));
    let points = points.to_vec();
    Operand {
        brep: revolve_by(&p, &Frame::WORLD, angle, &T).unwrap(),
        volume: pappus(&p, angle).0,
        inside: Box::new(move |q| {
            let (r, z) = (q.x.hypot(q.y), q.z);
            within_turn(q, angle)
                && (0..points.len()).all(|i| {
                    let ((ax, ay), (bx, by)) = (points[i], points[(i + 1) % points.len()]);
                    (bx - ax) * (z - ay) - (by - ay) * (r - ax) > 0.0
                })
        }),
    }
}

#[test]
fn partial_revolves_are_operands_of_booleans_with_boxes_and_cylinders() {
    let bodies: [(&str, &[(f64, f64)]); 4] = [
        ("a tube", &[(4.0, 0.0), (8.0, 0.0), (8.0, 6.0), (4.0, 6.0)]),
        ("a rod", &[(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (0.0, 6.0)]),
        ("a frustum", &[(0.0, 0.0), (8.0, 0.0), (5.0, 6.0), (0.0, 6.0)]),
        ("a cone", &[(0.0, 0.0), (8.0, 0.0), (0.0, 6.0)]),
    ];
    let mut refused = Vec::new();
    for (name, points) in bodies {
        for angle in [1.0, FRAC_PI_2, 2.5, PI, 4.0, 1.5 * PI, 5.9] {
            let a = turned(points, angle);
            let tools = [
                ("a slab across", boxed(Vec3::new(-9.0, -9.0, 2.0), Vec3::new(18.0, 18.0, 2.0))),
                ("a slab flush with the base", boxed(Vec3::new(-9.0, -9.0, 0.0), Vec3::new(18.0, 18.0, 1.5))),
                ("a box with an edge on the axis", boxed(Vec3::new(0.0, 0.0, -1.0), Vec3::new(9.0, 9.0, 8.0))),
                ("a rod on the axis", rod(0.0, 0.0, 1.0, 5.0, 3.0)),
                ("a rod of the hole's size", rod(0.0, 0.0, -2.0, 4.0, 10.0)),
            ];
            for (tool, b) in &tools {
                refused.extend(judge(&a, b, 10.0, &format!("{name} by {angle} and {tool}")));
            }
            // Beside the axis a cylinder does not meet a cone in a circle or a line.
            if points[1].0 == points[2].0 {
                let tools = [
                    ("a box over the start", boxed(Vec3::new(3.0, -2.0, 1.0), Vec3::new(3.0, 5.0, 7.0))),
                    ("a box flush with the start", boxed(Vec3::new(3.0, 0.0, 1.0), Vec3::new(3.0, 2.0, 7.0))),
                    ("a drilled hole", rod(6.0, 1.5, -1.0, 1.0, 8.0)),
                    ("a rod tangent to the start", rod(6.0, 1.0, 2.0, 1.0, 8.0)),
                    ("a rod tangent to the wall", rod(6.5, 0.0, -1.0, 1.5, 4.0)),
                ];
                for (tool, b) in &tools {
                    refused.extend(judge(&a, b, 10.0, &format!("{name} by {angle} and {tool}")));
                }
            }
        }
    }
    assert!(refused.is_empty(), "{} refused: {refused:#?}", refused.len());
}

#[test]
fn a_wedge_and_the_rest_of_the_turn_make_the_whole_again() {
    let whole = poly(&[(0.0, 0.0), (8.0, 0.0), (5.0, 6.0), (0.0, 6.0)]);
    let full = revolve(&whole, &Frame::WORLD, &T).unwrap();
    for angle in [0.5, FRAC_PI_2, PI, 4.0] {
        let turn = Frame::new(Vec3::ZERO, Vec3::Z, Some(Vec3::new(angle.cos(), angle.sin(), 0.0))).unwrap();
        let p = Profile::new(whole.clone());
        let (a, b) = (revolve_by(&p, &Frame::WORLD, angle, &T).unwrap(), revolve_by(&p, &turn, TAU - angle, &T).unwrap());
        let joined = boolean(&a, &b, BooleanOp::Union, &T).unwrap();
        assert!(joined.validate(&T).is_valid());
        assert_eq!(joined.face_count(), full.face_count(), "{angle}");
        assert!((mass(&joined).volume / mass(&full).volume - 1.0).abs() < 1e-12);
        let rest = boolean(&full, &a, BooleanOp::Difference, &T).unwrap();
        assert!((mass(&rest).volume / mass(&b).volume - 1.0).abs() < 1e-12);
        assert_eq!(rest.face_count(), b.face_count());
    }
}

#[test]
fn balls_and_wedges_of_them_are_operands_and_toroidal_faces_are_refused() {
    let ball = Profile::new(from(0.0, -5.0, vec![arc(0.0, 0.0, PI), line(0.0, -5.0)]));
    for angle in [1.0, PI, 4.0] {
        let a = Operand {
            brep: revolve_by(&ball, &Frame::WORLD, angle, &T).unwrap(),
            volume: angle * 2.0 / 3.0 * 125.0,
            inside: Box::new(move |p| p.norm() < 5.0 && within_turn(p, angle)),
        };
        for (tool, b) in [
            ("a rod through the poles", rod(0.0, 0.0, -6.0, 2.0, 12.0)),
            ("a slab", boxed(Vec3::new(-6.0, -6.0, 1.0), Vec3::new(12.0, 12.0, 2.0))),
            ("a box off the axis", boxed(Vec3::new(1.0, -6.0, -6.0), Vec3::new(2.0, 12.0, 12.0))),
        ] {
            assert_eq!(judge(&a, &b, 7.0, &format!("a ball by {angle} and {tool}")), Vec::<String>::new());
        }
    }
    let torus = revolve_by(&Profile::new(Profile2::circle(Vec2::new(5.0, 0.0), 2.0).unwrap()), &Frame::WORLD, 1.0, &T).unwrap();
    let tool = boxed(Vec3::new(4.0, -1.0, -1.0), Vec3::new(4.0, 4.0, 4.0));
    for op in [BooleanOp::Union, BooleanOp::Intersection, BooleanOp::Difference] {
        assert!(matches!(boolean(&torus, &tool.brep, op, &T), Err(BrepError::Unsupported(_))));
    }
}
