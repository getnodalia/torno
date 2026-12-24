// SPDX-License-Identifier: MIT OR Apache-2.0
//! Extrusions with a draft angle, against the closed forms of offset outlines.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/membership.rs"]
mod membership;

use membership::{Operand, judge, judge_near, volume};
use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::build::{cone, cuboid, cylinder, extrude, extrude_tapered};
use nodalia_brep::mass::solid_properties;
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
fn circle(x: f64, y: f64, r: f64) -> Profile2 {
    Profile2::circle(Vec2::new(x, y), r).unwrap()
}
fn degrees(a: f64) -> f64 {
    a.to_radians()
}

/// `w` by `h` with its lower left corner at the origin and corners of radius `r`.
fn rounded(w: f64, h: f64, r: f64) -> Profile2 {
    let q = FRAC_PI_2;
    from(
        r,
        0.0,
        vec![line(w - r, 0.0), arc(w - r, r, q), line(w, h - r), arc(w - r, h - r, q), line(r, h), arc(r, h - r, q), line(0.0, r), arc(r, r, q)],
    )
}

/// An L whose inner corner is rounded with a radius of 2 (an arc that runs clockwise) and the rest sharp.
fn filleted_l() -> Profile2 {
    from(
        0.0,
        0.0,
        vec![line(12.0, 0.0), line(12.0, 4.0), line(6.0, 4.0), arc(6.0, 6.0, -FRAC_PI_2), line(4.0, 12.0), line(0.0, 12.0), line(0.0, 0.0)],
    )
}

/// What a loop encloses and how long it is once offset outwards by `d`: `A + P d + K d²` and `P + 2 K d`. `K` is the sum
/// of `tan(turn/2)` over its corners (negative where it turns clockwise) and half the turn of its arcs.
#[derive(Clone, Copy)]
struct Outline {
    area: f64,
    length: f64,
    k: f64,
}

struct Case {
    name: &'static str,
    profile: Profile,
    outer: Outline,
    holes: Vec<Outline>,
    /// Tapers in degrees over a height of 10.
    tapers: Vec<f64>,
}

fn cases() -> Vec<Case> {
    let round = |r: f64| Outline { area: PI * r * r, length: TAU * r, k: PI };
    let rect = |w: f64, h: f64| Outline { area: w * h, length: 2.0 * (w + h), k: 4.0 };
    let case = |name, outer: Profile2, a: Outline, holes: Vec<(Profile2, Outline)>, tapers: &[f64]| {
        let (loops, outlines) = holes.into_iter().unzip();
        Case { name, profile: Profile { outer, holes: loops }, outer: a, holes: outlines, tapers: tapers.to_vec() }
    };
    let quarter = 4.0 - PI; // What a round corner of radius 1 takes from the area of a square one, four times.
    let soft = Outline { area: 20.0 * 12.0 - quarter * 9.0, length: 64.0 - 24.0 + 6.0 * PI, k: PI };
    let l = Outline { area: 80.0 + 0.25 * quarter * 4.0, length: 48.0 - 4.0 + PI, k: 5.0 - PI / 4.0 };
    let slot = Outline { area: 60.0 + PI * 9.0, length: 20.0 + 6.0 * PI, k: PI };
    let slotted = from(0.0, -3.0, vec![line(10.0, -3.0), arc(10.0, 0.0, PI), line(0.0, 3.0), arc(0.0, 0.0, PI)]);
    let triangle = Outline { area: 24.0, length: 24.0, k: 24.0 * 24.0 / (4.0 * 24.0) };
    let any = [-15.0, -5.0, -0.01, 0.01, 3.0, 20.0, 45.0, 70.0];
    vec![
        case("circle", circle(1.0, 2.0, 4.0), round(4.0), vec![], &any),
        case("circle the other way round", from(5.0, 2.0, vec![arc(1.0, 2.0, -TAU)]), round(4.0), vec![], &any),
        case("circle in two arcs", from(3.0, 0.0, vec![arc(0.0, 0.0, 2.0), arc(0.0, 0.0, TAU - 2.0)]), round(3.0), vec![], &[-10.0, 10.0]),
        case("rectangle", poly(&[(0.0, 0.0), (7.0, 0.0), (7.0, 6.0), (0.0, 6.0)]), rect(7.0, 6.0), vec![], &any),
        case("rectangle with a corner in a side", poly(&[(0.0, 0.0), (3.0, 0.0), (7.0, 0.0), (7.0, 6.0), (0.0, 6.0)]), rect(7.0, 6.0), vec![], &any),
        case("triangle", poly(&[(0.0, 0.0), (8.0, 0.0), (0.0, 6.0)]), triangle, vec![], &[-11.0, -5.0, 5.0, 60.0]),
        case("rounded rectangle", rounded(20.0, 12.0, 3.0), soft, vec![], &[-16.0, -5.0, 5.0, 45.0]),
        case("slot", slotted.clone(), slot, vec![], &[-16.0, -5.0, 5.0, 45.0]),
        case("L with a fillet", filleted_l(), l, vec![], &[-10.0, -5.0, 5.0, 11.0]),
        case("ring", circle(0.0, 0.0, 9.0), round(9.0), vec![(circle(1.0, 0.0, 4.0), round(4.0))], &[-10.0, -5.0, 5.0, 20.0]),
        case(
            "plate with a slot and two holes",
            poly(&[(-20.0, -15.0), (20.0, -15.0), (20.0, 15.0), (-20.0, 15.0)]),
            rect(40.0, 30.0),
            vec![
                (slotted, slot),
                (circle(-12.0, 5.0, 2.0), round(2.0)),
                (poly(&[(-10.0, -12.0), (-10.0, -8.0), (-2.0, -8.0), (-2.0, -12.0)]), rect(8.0, 4.0)),
            ],
            &[-5.0, -3.0, 3.0, 10.0],
        ),
    ]
}

/// Volume and area of a case: the area at an offset `d` is a square function, so Simpson's rule on three
/// sections is exact, and the sides are the outlines' areas swept at a slope.
fn expected(c: &Case, height: f64, taper: f64) -> (f64, f64) {
    let end = height * taper.tan();
    let section = |d: f64| {
        let at = |o: &Outline, d: f64| o.area + o.length * d + o.k * d * d;
        at(&c.outer, d) - c.holes.iter().map(|h| at(h, -d)).sum::<f64>()
    };
    let mean = |o: &Outline, d: f64| o.length + o.k * d;
    let sides = (mean(&c.outer, end) + c.holes.iter().map(|h| mean(h, -end)).sum::<f64>()) * height / taper.cos();
    (height / 6.0 * (section(0.0) + 4.0 * section(0.5 * end) + section(end)), section(0.0) + section(end) + sides)
}

fn measured(b: &Brep) -> (f64, f64) {
    let m = solid_properties(b, b.solid_ids().next().unwrap()).unwrap();
    (m.volume, m.area)
}

#[test]
fn every_outline_and_taper_matches_the_closed_form() {
    let frames = [
        Frame::WORLD,
        Frame::new(Vec3::new(-30.0, 12.5, 7.0), Vec3::new(1.0, -2.0, 0.5), Some(Vec3::new(0.3, 0.1, 2.0))).unwrap(),
        Frame::new(Vec3::new(700.0, -400.0, 90.0), Vec3::new(0.2, 0.3, -1.0), None).unwrap(),
    ];
    for c in cases() {
        for &t in &c.tapers {
            for frame in &frames {
                let what = format!("{} at {t} degrees, {:?}", c.name, frame.origin);
                let b = extrude_tapered(&c.profile, frame, 10.0, degrees(t), &T).unwrap_or_else(|e| panic!("{what}: {e}"));
                let report = b.validate(&T);
                assert!(report.is_valid(), "{what}: {report}");
                let straight = extrude(&c.profile, frame, 10.0, &T).unwrap();
                assert_eq!(
                    (b.vertex_count(), b.edge_count(), b.face_count()),
                    (straight.vertex_count(), straight.edge_count(), straight.face_count())
                );
                let ((v, a), (volume, area)) = (measured(&b), expected(&c, 10.0, degrees(t)));
                let slack = 1e-12 * frame.origin.norm() * area;
                assert!((v - volume).abs() < 1e-10 * volume + slack, "{what}: volume {v} is not {volume}");
                assert!((a - area).abs() < 1e-9 * area, "{what}: area {a} is not {area}");
                let mesh = tessellate(&b, 0.05).unwrap();
                assert!(mesh.check().is_watertight(), "{what}: {:?}", mesh.check());
                assert!((mesh.volume() - v).abs() < 0.1 * area && (mesh.area() / area - 1.0).abs() < 0.03, "{what}");
                let kinds = |s: &Brep, f: fn(&Surface) -> bool| s.face_ids().filter(|&i| f(&s.face(i).unwrap().surface)).count();
                assert_eq!(kinds(&b, |s| matches!(s, Surface::Cone(_))), kinds(&straight, |s| matches!(s, Surface::Cylinder(_))), "{what}");
                assert_eq!(kinds(&b, |s| matches!(s, Surface::Plane(_))), kinds(&straight, |s| matches!(s, Surface::Plane(_))), "{what}");
            }
        }
    }
}

#[test]
fn the_sides_lean_out_of_the_material_when_the_taper_is_positive() {
    let ring = Profile { outer: circle(0.0, 0.0, 9.0), holes: vec![circle(0.0, 0.0, 4.0)] };
    let b = extrude_tapered(&ring, &Frame::WORLD, 10.0, degrees(5.0), &T).unwrap();
    let d = 10.0 * degrees(5.0).tan();
    let mut top: Vec<f64> = b.vertex_ids().map(|v| b.vertex(v).unwrap().point).filter(|p| p.z > 5.0).map(|p| p.x.hypot(p.y)).collect();
    top.sort_by(f64::total_cmp);
    assert!((top[0] - (4.0 - d)).abs() < 1e-12 && (top[1] - (9.0 + d)).abs() < 1e-12, "{top:?}");
}

#[test]
fn a_taper_too_small_to_measure_is_none() {
    let p = Profile::new(circle(0.0, 0.0, 5.0));
    for t in [0.0, -0.0, 1e-8, -1e-8, 1e-300] {
        assert_eq!(extrude_tapered(&p, &Frame::WORLD, 10.0, t, &T).unwrap(), extrude(&p, &Frame::WORLD, 10.0, &T).unwrap());
    }
    // The cones of tapers below a millionth of a radian are refused; just above, the apex is kilometres off.
    assert!(extrude_tapered(&p, &Frame::WORLD, 10.0, 2e-7, &T).is_err());
    assert!(extrude_tapered(&Profile::new(rounded(20.0, 12.0, 3.0)), &Frame::WORLD, 10.0, -2e-7, &T).is_err());
    assert!(extrude_tapered(&Profile::new(poly(&[(0.0, 0.0), (9.0, 0.0), (0.0, 9.0)])), &Frame::WORLD, 10.0, 2e-7, &T).is_ok());
    for t in [1.1e-6, -1.1e-6, 1e-5, -1e-4] {
        let b = extrude_tapered(&p, &Frame::WORLD, 10.0, t, &T).unwrap();
        let r = 5.0 + 10.0 * t.tan();
        let v = PI * 10.0 / 3.0 * (25.0 + 5.0 * r + r * r);
        assert!((measured(&b).0 / v - 1.0).abs() < 1e-9, "{t}: {} is not {v}", measured(&b).0);
    }
}

#[test]
fn tapers_that_would_fold_the_profile_are_refused() {
    let tall = |p: Profile2, holes: Vec<Profile2>, t: f64| extrude_tapered(&Profile { outer: p, holes }, &Frame::WORLD, 10.0, degrees(t), &T);
    // The offset at the top is 10·tan(t): 1.763 at 10 degrees, 2.679 at 15, 3.640 at 20.
    let rect = poly(&[(0.0, 0.0), (7.0, 0.0), (7.0, 6.0), (0.0, 6.0)]);
    assert!(tall(rect.clone(), vec![], -15.0).is_ok());
    assert!(tall(rect.clone(), vec![], -20.0).is_err(), "past a ridge");
    assert!(tall(rect, vec![], -(0.3f64.atan().to_degrees())).is_err(), "to a ridge");
    assert!(tall(circle(0.0, 0.0, 3.0), vec![], -20.0).is_err(), "past an apex");
    assert!(tall(circle(0.0, 0.0, 3.0), vec![], -(0.3f64.atan().to_degrees())).is_err(), "to an apex");
    assert!(tall(rounded(20.0, 12.0, 2.0), vec![], -15.0).is_err(), "corner arcs vanish");
    assert!(tall(filleted_l(), vec![], 15.0).is_err(), "the fillet vanishes");
    // A hole that grows through the wall, holes that meet, a hole that closes.
    assert!(tall(circle(0.0, 0.0, 9.0), vec![circle(3.0, 0.0, 3.0)], -10.0).is_err());
    assert!(tall(circle(0.0, 0.0, 20.0), vec![circle(4.0, 0.0, 3.0), circle(-4.0, 0.0, 3.0)], -10.0).is_err());
    assert!(tall(circle(0.0, 0.0, 20.0), vec![circle(4.0, 0.0, 3.0), circle(-4.0, 0.0, 3.0)], -5.0).is_ok());
    assert!(tall(circle(0.0, 0.0, 9.0), vec![circle(0.0, 0.0, 2.0)], 15.0).is_err());
    // A notch whose mouth closes while no side vanishes.
    let notch = poly(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (12.0, 10.0), (12.0, 4.0), (9.0, 4.0), (9.0, 10.0), (0.0, 10.0)]);
    assert!(tall(notch.clone(), vec![], 5.0).is_ok());
    assert!(tall(notch, vec![], 10.0).is_err());
    // A waist that pinches off: neither side of it vanishes.
    let waist = poly(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 6.0), (0.0, 10.0), (0.0, -10.0), (10.0, -3.0), (20.0, -10.0), (20.0, -9.0)]);
    assert!(tall(waist, vec![], -30.0).is_err());
    let bow = poly(&[(0.0, -10.0), (10.0, -1.0), (20.0, -10.0), (20.0, 10.0), (10.0, 1.0), (0.0, 10.0)]);
    assert!(tall(bow.clone(), vec![], -3.0).is_ok());
    assert!(tall(bow, vec![], -7.0).is_err());
}

#[test]
fn corners_between_arcs_and_anything_not_tangent_are_unsupported() {
    let half = from(5.0, 0.0, vec![arc(0.0, 0.0, PI), line(5.0, 0.0)]);
    let lens = from(3.0, 0.0, vec![arc(0.0, 0.0, FRAC_PI_2), arc(3.0, 3.0, FRAC_PI_2)]);
    let almost = from(1e-3, -3.0, vec![line(10.0, -3.0), arc(10.0, 0.0, PI), line(0.0, 3.0), arc(0.0, 0.0, PI), line(1e-3, -3.0)]);
    for (p, unsupported) in [(half, true), (lens, true), (almost, false)] {
        for t in [-5.0, 5.0] {
            let r = extrude_tapered(&Profile::new(p.clone()), &Frame::WORLD, 10.0, degrees(t), &T);
            assert_eq!(matches!(r, Err(BrepError::Unsupported(_))), unsupported, "{r:?}");
            assert_eq!(r.is_err(), unsupported);
        }
        assert!(extrude_tapered(&Profile::new(p), &Frame::WORLD, 10.0, 0.0, &T).is_ok());
    }
}

#[test]
fn hostile_parameters_are_errors() {
    let good = Profile::new(poly(&[(1.0, 0.0), (2.0, 0.0), (2.0, 1.0)]));
    let build = |p: &Profile, h: f64, t: f64| extrude_tapered(p, &Frame::WORLD, h, t, &T);
    for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, FRAC_PI_2, -FRAC_PI_2, FRAC_PI_2 - 1e-8, 1e-8 - FRAC_PI_2, 5.0, -5.0, 1e300] {
        assert!(build(&good, 10.0, t).is_err(), "{t}");
    }
    for h in [f64::NAN, f64::INFINITY, 0.0, -0.0, -5.0, 1e300, 1e7] {
        assert!(build(&good, h, 0.1).is_err(), "{h}");
    }
    // A height below the tolerance is not a solid either way.
    assert!(build(&good, 1e-9, 0.1).is_err() && build(&good, 1e-9, 0.0).is_err());
    let bad = [
        ("a bow tie", poly(&[(1.0, 0.0), (3.0, 2.0), (3.0, 0.0), (1.0, 2.0)])),
        ("a corner on a side", poly(&[(1.0, 0.0), (5.0, 0.0), (5.0, 4.0), (3.0, 0.0), (1.0, 4.0)])),
        ("folded back", poly(&[(0.0, 0.0), (3.0, 0.0), (1.0, 0.0), (1.0, 2.0)])),
        ("not a number", from(1.0, 0.0, vec![line(f64::NAN, 1.0), line(1.0, 0.0)])),
        ("open", from(1.0, 0.0, vec![line(2.0, 0.0), line(2.0, 1.0)])),
        ("nothing", from(1.0, 0.0, vec![])),
        ("without area", poly(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)])),
    ];
    for (name, p) in bad {
        for t in [0.0, 0.05, -0.05] {
            assert!(build(&Profile::new(p.clone()), 10.0, t).is_err(), "{name} at {t}");
        }
    }
    let bent = Frame { x: Vec3::new(1.0, 1.0, 0.0), ..Frame::WORLD };
    let lost = Frame { origin: Vec3::new(f64::NAN, 0.0, 0.0), ..Frame::WORLD };
    for f in [bent, lost] {
        assert!(extrude_tapered(&good, &f, 10.0, 0.1, &T).is_err());
    }
}

/// Random polygons, most of which fold somewhere on the way: an answer has to be the right one. The area of a
/// simple polygon offset by `d` is known, and one that folds would fail to validate or have another volume.
#[test]
fn random_polygons_are_right_or_refused() {
    let mut k = 9u64;
    let mut r = move |lo: f64, hi: f64| {
        k = k.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        lo + (hi - lo) * (k >> 11) as f64 / (1u64 << 53) as f64
    };
    let (mut built, mut refused) = (0, 0);
    for _ in 0..1500 {
        let n = 3 + r(0.0, 8.0) as usize;
        let points: Vec<Vec2> = (0..n)
            .map(|i| {
                let (a, d) = (TAU * (i as f64 + r(0.0, 0.9)) / n as f64, r(1.0, 10.0));
                Vec2::new(a.cos(), a.sin()) * d
            })
            .collect();
        let (h, t) = (r(0.1, 10.0), r(-1.2, 1.2));
        let Ok(p) = Profile2::polygon(&points) else { continue };
        let Ok(b) = extrude_tapered(&Profile::new(p), &Frame::WORLD, h, t, &T) else {
            refused += 1;
            continue;
        };
        built += 1;
        assert!(b.validate(&T).is_valid());
        let side = |i: usize| points[(i + 1) % n] - points[i % n];
        let turned: f64 = (0..n).map(|i| points[i].cross(points[(i + 1) % n])).sum::<f64>() / 2.0;
        let sign = turned.signum();
        let k: f64 = (0..n).map(|i| (0.5 * sign * side(i).cross(side(i + 1)).atan2(side(i).dot(side(i + 1)))).tan()).sum();
        let o = Outline { area: turned.abs(), length: (0..n).map(|i| side(i).norm()).sum(), k };
        let c = Case { name: "", profile: Profile::new(poly(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)])), outer: o, holes: vec![], tapers: vec![] };
        let (v, a) = expected(&c, h, t);
        assert!((measured(&b).0 / v - 1.0).abs() < 1e-8 && (measured(&b).1 / a - 1.0).abs() < 1e-8, "{points:?} {h} {t}");
        assert!(tessellate(&b, 0.05).unwrap().check().is_watertight(), "{points:?} {h} {t}");
        // Independently of the kernel: the outline at the top turns once and none of its sides cross.
        let d = h * t.tan();
        let top: Vec<Vec2> = b.vertex_ids().map(|v| b.vertex(v).unwrap().point).filter(|p| p.z > 0.5 * h).map(|p| Vec2::new(p.x, p.y)).collect();
        assert_eq!(top.len(), n);
        for i in 0..n {
            for j in i + 2..n {
                if i == 0 && j + 1 == n {
                    continue;
                }
                let (a, b, c, e) = (top[i], top[i + 1], top[j], top[(j + 1) % n]);
                let apart = (b - a).cross(c - a) * (b - a).cross(e - a) > 0.0 || (e - c).cross(a - c) * (e - c).cross(b - c) > 0.0;
                assert!(apart, "sides {i} and {j} cross at offset {d}");
            }
        }
    }
    assert!(built > 400 && refused > 200, "{built} built, {refused} refused");
}

fn frame_at(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: Vec3::new(x, y, z), ..Frame::WORLD }
}

fn boxed(lo: Vec3, size: Vec3) -> Operand {
    Operand {
        brep: cuboid(&frame_at(lo.x, lo.y, lo.z), size.x, size.y, size.z, &T).unwrap(),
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
        brep: cylinder(&frame_at(x, y, z), r, h, &T).unwrap(),
        volume: PI * r * r * h,
        inside: Box::new(move |p| (p.x - x).hypot(p.y - y) < r && p.z > z && p.z < z + h),
    }
}

/// A `w` by `h` rectangle with corners of radius `r` (zero for sharp ones) about the origin, tapered over a height of 6.
fn plug(w: f64, h: f64, r: f64, taper: f64) -> Operand {
    let place = |p: Profile2| {
        let by = Vec2::new(-0.5 * w, -0.5 * h);
        let segs = p.segs.iter().map(|s| match s {
            Seg::Line { to } => Seg::Line { to: *to + by },
            Seg::Arc { center, sweep } => Seg::Arc { center: *center + by, sweep: *sweep },
            Seg::Spline(_) => panic!("no outline here has a spline"),
        });
        Profile2 { start: p.start + by, segs: segs.collect() }
    };
    let outline = if r > 0.0 { rounded(w, h, r) } else { poly(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]) };
    let o = if r > 0.0 {
        Outline { area: w * h - (4.0 - PI) * r * r, length: 2.0 * (w + h) - 8.0 * r + TAU * r, k: PI }
    } else {
        Outline { area: w * h, length: 2.0 * (w + h), k: 4.0 }
    };
    let c = Case { name: "", profile: Profile::new(place(outline)), outer: o, holes: vec![], tapers: vec![] };
    Operand {
        brep: extrude_tapered(&c.profile, &Frame::WORLD, 6.0, taper, &T).unwrap(),
        volume: expected(&c, 6.0, taper).0,
        inside: Box::new(move |p| {
            let d = p.z * taper.tan();
            let s = r + if r > 0.0 { d } else { 0.0 };
            let (x, y) = (p.x.abs() - (0.5 * w + d - s), p.y.abs() - (0.5 * h + d - s));
            p.z > 0.0 && p.z < 6.0 && x.max(y) < s && (x < 0.0 || y < 0.0 || x.hypot(y) < s)
        }),
    }
}

/// A tapered circle of radius `r` over a height of 6.
fn tapered_rod_at(frame: Frame, r: f64, taper: f64) -> Operand {
    let t = taper.tan();
    let top = r + 6.0 * t;
    Operand {
        brep: extrude_tapered(&Profile::new(circle(0.0, 0.0, r)), &frame, 6.0, taper, &T).unwrap(),
        volume: PI * 2.0 * (r * r + r * top + top * top),
        inside: Box::new(move |p| {
            let p = frame.to_local(p);
            p.z > 0.0 && p.z < 6.0 && p.x.hypot(p.y) < r + p.z * t
        }),
    }
}

fn tapered_rod(r: f64, taper: f64) -> Operand {
    tapered_rod_at(Frame::WORLD, r, taper)
}

/// Solids in and beside a tapered rod, upright or tilted: whether they come near its side decides between a
/// refusal and an answer, and an answer has to be right.
#[test]
fn random_solids_in_and_around_a_tapered_rod_are_right_or_refused() {
    let mut k = 77u64;
    let mut r = move |lo: f64, hi: f64| {
        k = k.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        lo + (hi - lo) * (k >> 11) as f64 / (1u64 << 53) as f64
    };
    let (mut answered, mut refused) = (0, 0);
    for i in 0..240 {
        let rod_ = tapered_rod(4.0, r(-0.45, 0.45));
        let tilt = if i % 2 == 0 { Vec3::Z } else { Vec3::new(r(-0.6, 0.6), r(-0.6, 0.6), 1.0) };
        let turn = Vec3::new(r(-1.0, 1.0), r(-1.0, 1.0), 0.1);
        let frame = Frame::new(Vec3::new(r(-5.0, 5.0), r(-5.0, 5.0), r(-1.0, 5.0)), tilt, Some(turn)).unwrap();
        let (a, h) = (r(0.2, 1.5), r(0.5, 6.0));
        let tool = match i % 3 {
            0 => Operand {
                brep: cylinder(&frame, a, h, &T).unwrap(),
                volume: PI * a * a * h,
                inside: Box::new(move |p| {
                    let p = frame.to_local(p);
                    p.z > 0.0 && p.z < h && p.x.hypot(p.y) < a
                }),
            },
            1 => Operand {
                brep: cuboid(&frame, a, 1.0, h, &T).unwrap(),
                volume: a * h,
                inside: Box::new(move |p| {
                    let p = frame.to_local(p);
                    p.x > 0.0 && p.y > 0.0 && p.z > 0.0 && p.x < a && p.y < 1.0 && p.z < h
                }),
            },
            _ => tapered_rod_at(frame, a, r(-0.03, 0.4)),
        };
        let said = judge_near(&rod_, &tool, frame.to_world(Vec3::Z * 3.0), 6.0, &format!("pair {i}"));
        assert!(said.iter().all(|s| s.contains("not supported yet")), "{said:?}");
        if said.is_empty() { answered += 1 } else { refused += 1 }
    }
    assert!(answered > 80 && refused > 40, "{answered} answered, {refused} refused");
}

#[test]
fn tapered_solids_are_operands_of_booleans_with_boxes_and_cylinders() {
    let mut refused = Vec::new();
    for t in [-20.0, -5.0, -0.5, 0.5, 5.0, 20.0] {
        let t = degrees(t);
        let sharp = [
            ("a slab across", boxed(Vec3::new(-9.0, -9.0, 2.0), Vec3::new(18.0, 18.0, 2.0))),
            ("a slab flush with the base", boxed(Vec3::new(-9.0, -9.0, -1.0), Vec3::new(18.0, 18.0, 1.0))),
            ("a box over a corner", boxed(Vec3::new(1.0, 1.0, 1.0), Vec3::new(7.0, 7.0, 3.0))),
            ("a box inside", boxed(Vec3::new(-0.5, -0.5, 1.0), Vec3::new(1.0, 1.0, 3.0))),
            ("a drilled hole", rod(0.3, -0.2, -1.0, 0.8, 8.0)),
            ("a rod through a side", rod(4.5, 0.0, -1.0, 1.5, 8.0)),
            ("a plate below", boxed(Vec3::new(-9.0, -9.0, -2.0), Vec3::new(18.0, 18.0, 2.0))),
        ];
        for (tool, b) in &sharp {
            refused.extend(judge(&plug(9.0, 7.0, 0.0, t), b, 10.0, &format!("a tapered block, {t}, and {tool}")));
        }
        let round = [
            ("a slab across", boxed(Vec3::new(-9.0, -9.0, 2.0), Vec3::new(18.0, 18.0, 2.0))),
            ("a slab flush with the base", boxed(Vec3::new(-9.0, -9.0, -1.0), Vec3::new(18.0, 18.0, 1.0))),
            ("a slab flush with the top", boxed(Vec3::new(-9.0, -9.0, 4.0), Vec3::new(18.0, 18.0, 2.0))),
            ("a drilled hole", rod(0.3, -0.2, -1.0, 0.8, 8.0)),
            ("a rod inside", rod(-0.4, 0.1, 1.0, 1.1, 3.0)),
            ("a box inside", boxed(Vec3::new(-0.5, -0.5, 1.0), Vec3::new(1.0, 1.0, 3.0))),
        ];
        for (tool, b) in &round {
            refused.extend(judge(&tapered_rod(4.0, t), b, 10.0, &format!("a tapered rod, {t}, and {tool}")));
            refused.extend(judge(&plug(9.0, 7.0, 2.5, t), b, 10.0, &format!("a rounded tapered block, {t}, and {tool}")));
        }
        for (tool, b) in [
            ("a coaxial rod", rod(0.0, 0.0, 1.0, 4.1, 8.0)),
            ("a box with an edge on the axis", boxed(Vec3::new(0.0, 0.0, 1.0), Vec3::new(9.0, 9.0, 3.0))),
        ] {
            refused.extend(judge(&tapered_rod(4.0, t), &b, 10.0, &format!("a tapered rod, {t}, and {tool}")));
        }
        // Drafted solids with each other: a small tapered hole off the middle of a tapered rod.
        if t < 0.3 {
            let hole = tapered_rod_at(Frame { origin: Vec3::new(0.4, 0.3, 0.0), ..Frame::WORLD }, 1.0, t.max(-0.1));
            refused.extend(judge(&tapered_rod(4.0, t), &hole, 10.0, &format!("a tapered rod, {t}, and a tapered hole")));
        }
        // Through the straight sides only.
        let across = boxed(Vec3::new(-0.5, -9.0, 1.0), Vec3::new(1.0, 18.0, 3.0));
        refused.extend(judge(&plug(9.0, 7.0, 2.5, t), &across, 10.0, &format!("a rounded tapered block, {t}, and a box across")));
    }
    assert!(refused.is_empty(), "{} refused: {refused:#?}", refused.len());
}

#[test]
fn a_tapered_pocket_and_boss_have_the_volumes_of_their_frustums() {
    // A pocket with drafted walls in a block, and a drafted boss on it: what a moulded part has.
    let block = cuboid(&Frame::WORLD, 40.0, 30.0, 10.0, &T).unwrap();
    let t = degrees(3.0);
    let s = 6.0 * t.tan();
    let pocket = extrude_tapered(&Profile::new(rounded(16.0, 12.0, 3.0)), &frame_at(4.0, 9.0, 4.0), 6.0, t, &T).unwrap();
    let boss = extrude_tapered(&Profile::new(circle(0.0, 0.0, 4.0)), &frame_at(31.0, 15.0, 10.0), 6.0, -t, &T).unwrap();
    let part = boolean(&block, &pocket, BooleanOp::Difference, &T).unwrap();
    let part = boolean(&part, &boss, BooleanOp::Union, &T).unwrap();
    assert!(part.validate(&T).is_valid());
    assert!(tessellate(&part, 0.02).unwrap().check().is_watertight());
    let (a, l) = (16.0 * 12.0 - (4.0 - PI) * 9.0, 32.0 + 6.0 * PI);
    let hollow = 6.0 * (a + l * s / 2.0 + PI * s * s / 3.0);
    let top = 4.0 - s;
    let solid = PI * 2.0 * (16.0 + 4.0 * top + top * top);
    assert!((volume(&part) / (12_000.0 - hollow + solid) - 1.0).abs() < 1e-11);
    // The block's six faces, the pocket's eight sides and floor, the boss's side and top.
    assert_eq!(part.face_count(), 17);
    // The tapered circle is the frustum the cone constructor makes.
    let frustum = cone(&frame_at(31.0, 15.0, 10.0), 4.0, top, 6.0, &T).unwrap();
    let both = boolean(&boss, &frustum, BooleanOp::Intersection, &T).unwrap();
    assert!((volume(&both) / solid - 1.0).abs() < 1e-12 && both.face_count() == 3);
}

/// What a taper makes harder than a straight extrusion: cones that meet in curves that are not circles.
#[test]
fn tapered_solids_that_meet_in_other_curves_are_refused_not_wrong() {
    let t = degrees(-5.0);
    let (rod_, block) = (tapered_rod(4.0, t), plug(9.0, 7.0, 2.5, t));
    let refused = |a: &Brep, b: &Brep| {
        [BooleanOp::Union, BooleanOp::Intersection, BooleanOp::Difference]
            .into_iter()
            .all(|op| matches!(boolean(a, b, op, &T), Err(BrepError::Unsupported(_))))
    };
    assert!(refused(&rod_.brep, &boxed(Vec3::new(1.0, -9.0, 1.0), Vec3::new(9.0, 18.0, 3.0)).brep), "an upright plane beside the axis: a hyperbola");
    assert!(refused(&rod_.brep, &rod(3.0, 0.0, 1.0, 2.0, 3.0).brep), "a cylinder beside the axis");
    let beside = extrude_tapered(&Profile::new(circle(5.0, 0.0, 4.0)), &Frame::WORLD, 6.0, t, &T).unwrap();
    assert!(refused(&rod_.brep, &beside), "two cones beside each other");
    assert!(refused(&block.brep, &boxed(Vec3::new(3.0, 2.0, 1.0), Vec3::new(9.0, 9.0, 3.0)).brep), "a box over a round corner");
}
