// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rounds against volumes known without the kernel.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/solids.rs"]
mod solids;

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::fillet::{fillet, fillet_variable, tangent_chain};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::profile::{Profile, Profile2};
use nodalia_brep::surface::Surface;
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::{Brep, EdgeId, VertexId};
use nodalia_brep::{BrepError, Frame, Vec2, Vec3, build};
use solids::{Rng, T};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

fn volume(b: &Brep) -> f64 {
    let report = b.validate(&T);
    assert!(report.is_valid(), "{report}");
    assert!(tessellate(b, 0.02).unwrap().check().is_watertight());
    b.solid_ids().map(|s| solid_properties(b, s).unwrap().volume).sum()
}

/// The edges all along which `on` holds, by points in the coordinates of `f`.
fn edges_where(b: &Brep, f: &Frame, on: impl Fn(Vec3) -> bool) -> Vec<EdgeId> {
    let along = |e: EdgeId| {
        let e = b.edge(e).unwrap();
        [0.0, 0.3, 0.6, 1.0].iter().all(|s| on(f.to_local(e.curve.point(e.t0 + (e.t1 - e.t0) * s))))
    };
    b.edge_ids().filter(|&e| along(e)).collect()
}

fn all(edges: &[EdgeId], r: f64) -> Vec<(EdgeId, f64)> {
    edges.iter().map(|&e| (e, r)).collect()
}

fn near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() <= 1e-9 * want.abs(), "{what}: {got}, want {want}");
}

fn at(f: &Frame, x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: f.to_world(Vec3::new(x, y, z)), ..*f }
}

/// The faces of `b` on a cylinder, a torus and a sphere.
fn round_faces(b: &Brep) -> (usize, usize, usize) {
    let count = |on: fn(&Surface) -> bool| b.face_ids().filter(|&f| on(&b.face(f).unwrap().surface)).count();
    (count(|s| matches!(s, Surface::Cylinder(_))), count(|s| matches!(s, Surface::Torus(_))), count(|s| matches!(s, Surface::Sphere(_))))
}

/// Perimeter, area and the sum of `tan(turn / 2)` over the corners (negative at inner ones) of a polygon that
/// runs counter-clockwise. Moved in by `t` it has the area `area − perimeter·t + turns·t²`.
fn outline(p: &[(f64, f64)]) -> (f64, f64, f64) {
    let n = p.len();
    let v: Vec<Vec2> = p.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
    let side = |i: usize| v[(i + 1) % n] - v[i % n];
    let perimeter = (0..n).map(|i| side(i).norm()).sum();
    let area = 0.5 * (0..n).map(|i| v[i].cross(v[(i + 1) % n])).sum::<f64>();
    let turns = (0..n).map(|i| (0.5 * side(i).cross(side(i + 1)).atan2(side(i).dot(side(i + 1)))).tan()).sum();
    (perimeter, area, turns)
}

const OUTLINES: [(&str, &[(f64, f64)]); 4] = [
    ("rectangle", &[(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)]),
    ("triangle", &[(0.0, 0.0), (30.0, 3.0), (11.0, 25.0)]),
    ("L", &[(0.0, 0.0), (30.0, 0.0), (30.0, 12.0), (12.0, 12.0), (12.0, 30.0), (0.0, 30.0)]),
    ("arrow", &[(0.0, 0.0), (20.0, 12.0), (40.0, 0.0), (20.0, 35.0)]),
];

fn prism(p: &[(f64, f64)], frame: &Frame, height: f64) -> Brep {
    let points: Vec<Vec2> = p.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
    build::extrude(&Profile::new(Profile2::polygon(&points).unwrap()), frame, height, &T).unwrap()
}

/// What a round of radius 1 between faces at right angles takes off per length.
const GAP: f64 = 1.0 - FRAC_PI_4;
/// How far the middle of that is from both faces.
const MIDDLE: f64 = (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
/// What two such rounds at a right angle have in common.
const SHARED: f64 = 5.0 / 3.0 - FRAC_PI_2;

#[test]
fn straight_edges_at_any_angle() {
    // The parallel edges of prisms, inner and outer ones: each changes the area by r²(1/tan(θ/2) − (π − θ)/2).
    let mut rng = Rng(0x7365_6374);
    for (what, p) in OUTLINES {
        let frame = rng.frame();
        let part = prism(p, &frame, 9.0);
        let (_, area, _) = outline(p);
        let r = 1.25;
        let upright = edges_where(&part, &frame, |q| p.iter().any(|&(x, y)| (q.x - x).hypot(q.y - y) < 1e-6));
        assert_eq!(upright.len(), p.len());
        let n = p.len();
        let v: Vec<Vec2> = p.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        let changed: f64 = (0..n)
            .map(|i| {
                let (a, b) = (v[i] - v[(i + n - 1) % n], v[(i + 1) % n] - v[i]);
                let turn = a.cross(b).atan2(a.dot(b));
                r * r * ((0.5 * turn).tan() - 0.5 * turn)
            })
            .sum();
        let got = fillet(&part, &all(&upright, r), &T).unwrap_or_else(|e| panic!("{what}: {e}"));
        near(volume(&got), 9.0 * (area - changed), what);
        assert_eq!((got.face_count(), got.edge_count(), got.vertex_count()), (2 * n + 2, 6 * n, 4 * n), "{what}");
        assert_eq!(round_faces(&got), (n, 0, 0));
    }
}

#[test]
fn rounds_all_round_a_prism_meet_in_mitres() {
    // At the depth s the outline is moved in by t = r − √(r² − (r − s)²), of which ∫t = GAP·r² and ∫t² = SHARED·r³.
    let mut rng = Rng(0x6669_6c6c);
    for (what, p) in OUTLINES {
        let (perimeter, area, turns) = outline(p);
        let frame = rng.frame();
        let part = prism(p, &frame, 9.0);
        let rim = edges_where(&part, &frame, |q| (q.z - 9.0).abs() < 1e-6);
        let r = 1.5f64;
        let got = fillet(&part, &all(&rim, r), &T).unwrap_or_else(|e| panic!("{what}: {e}"));
        near(volume(&got), 9.0 * area - perimeter * GAP * r * r + turns * SHARED * r.powi(3), what);
        assert_eq!((got.face_count(), got.edge_count(), got.vertex_count()), (2 * p.len() + 2, 5 * p.len(), 3 * p.len()), "{what}");
    }
}

#[test]
fn rounds_of_a_pocket_open_its_mouth_and_fill_its_floor() {
    let frame = Rng(0x706f_636b).frame();
    for (what, p) in OUTLINES {
        let (perimeter, area, turns) = outline(p);
        let block = build::cuboid(&at(&frame, -10.0, -10.0, 0.0), 60.0, 60.0, 20.0, &T).unwrap();
        let part = boolean(&block, &prism(p, &at(&frame, 0.0, 0.0, 12.0), 9.0), BooleanOp::Difference, &T).unwrap();
        let whole = 72000.0 - 8.0 * area;
        let within = |q: Vec3| q.x > -9.0 && q.x < 49.0 && q.y > -9.0 && q.y < 49.0;
        let r = 1.25f64;
        for (z, sign) in [(20.0, -1.0), (12.0, 1.0)] {
            let ring = edges_where(&part, &frame, |q| (q.z - z).abs() < 1e-6 && within(q));
            assert_eq!(ring.len(), p.len());
            let got = fillet(&part, &all(&ring, r), &T).unwrap_or_else(|e| panic!("{what}: {e}"));
            // Outwards at the mouth, inwards at the floor.
            near(volume(&got), whole + sign * perimeter * GAP * r * r - turns * SHARED * r.powi(3), what);
        }
    }
}

#[test]
fn a_ball_fills_the_corners_of_rounded_solids() {
    // A convex solid with all its edges rounded is the smaller one inside it grown by the ball: Steiner's formula.
    let mut rng = Rng(0x7374_6569);
    for (what, p) in &OUTLINES[..2] {
        let frame = rng.frame();
        let part = prism(p, &frame, 9.0);
        let (perimeter, area, turns) = outline(p);
        let r = 1.75f64;
        let edges: Vec<EdgeId> = part.edge_ids().collect();
        let got = fillet(&part, &all(&edges, r), &T).unwrap_or_else(|e| panic!("{what}: {e}"));
        let (a, l, h) = (area - perimeter * r + turns * r * r, perimeter - 2.0 * turns * r, 9.0 - 2.0 * r);
        let want = a * h + r * (2.0 * a + l * h) + r * r * PI * (h + 0.5 * l) + 4.0 / 3.0 * PI * r.powi(3);
        near(volume(&got), want, what);
        let n = p.len();
        assert_eq!(round_faces(&got), (3 * n, 0, 2 * n), "{what}");
    }
    // An inner corner is filled, less the piece of the ball.
    let frame = rng.frame();
    let block = build::cuboid(&frame, 30.0, 30.0, 30.0, &T).unwrap();
    let part = boolean(&block, &build::cuboid(&at(&frame, 12.0, 14.0, 16.0), 30.0, 30.0, 30.0, &T).unwrap(), BooleanOp::Difference, &T).unwrap();
    let inner = |q: Vec3| [(q.x - 12.0), (q.y - 14.0), (q.z - 16.0)].iter().filter(|d| d.abs() < 1e-6).count() >= 2;
    let edges = edges_where(&part, &frame, inner);
    assert_eq!(edges.len(), 3);
    let got = fillet(&part, &all(&edges, 3.0), &T).unwrap();
    near(volume(&got), 27000.0 - 18.0 * 16.0 * 14.0 + GAP * 9.0 * (18.0 + 16.0 + 14.0 - 9.0) + 27.0 * (1.0 - PI / 6.0), "inner corner");
    assert_eq!(round_faces(&got), (3, 0, 1));
}

/// The volume swept about an axis by what a ball of radius `r` leaves in a corner at `v`, from which the directions `a` and `b` go
/// along the faces: a kite less a sector.
fn turned(v: Vec2, a: Vec2, b: Vec2, r: f64) -> f64 {
    let angle = a.cross(b).abs().atan2(a.dot(b));
    let reach = r / (0.5 * angle).tan();
    let centre = v + (a + b) * (1.0 / (a + b).norm()) * (r / (0.5 * angle).sin());
    let half = |p: Vec2| 0.5 * reach * r * (v.x + p.x + centre.x) / 3.0;
    let turn = PI - angle;
    let to = (v - centre) * (1.0 / (v - centre).norm());
    let sector = 0.5 * r * r * turn * (centre.x + to.x * 4.0 * r * (0.5 * turn).sin() / (3.0 * turn));
    TAU * (half(v + a * reach) + half(v + b * reach) - sector)
}

#[test]
fn circles_give_pieces_of_a_torus() {
    let mut rng = Rng(0x746f_7275);
    let r = 1.5;
    let unit = |x: f64, y: f64| Vec2::new(x, y) * (1.0 / x.hypot(y));
    for (low, high) in [(10.0, 10.0), (12.0, 7.0), (7.0, 12.0)] {
        let frame = rng.frame();
        // The rims of a cylinder and of cones that open and close.
        let part = if low == high { build::cylinder(&frame, low, 8.0, &T) } else { build::cone(&frame, low, high, 8.0, &T) }.unwrap();
        let rims = [
            (high, edges_where(&part, &frame, |q| (q.z - 8.0).abs() < 1e-6), unit(low - high, -8.0)),
            (low, edges_where(&part, &frame, |q| q.z.abs() < 1e-6), unit(high - low, 8.0)),
        ];
        let mut want = PI * 8.0 * (low * low + low * high + high * high) / 3.0;
        let mut chosen = Vec::new();
        for (radius, rim, along) in &rims {
            want -= turned(Vec2::new(*radius, 0.0), Vec2::new(-1.0, 0.0), *along, r);
            chosen.extend(all(rim, r));
        }
        let got = fillet(&part, &chosen, &T).unwrap();
        near(volume(&got), want, "a round solid");
        assert_eq!(round_faces(&got).1, 2);
    }
    // The foot of a boss is filled, its top cut; the mouth of a hole is cut, its floor filled.
    let frame = rng.frame();
    let block = build::cuboid(&at(&frame, -20.0, -20.0, 0.0), 40.0, 40.0, 10.0, &T).unwrap();
    for (boss, z) in [(true, 10.0), (true, 16.0), (false, 10.0), (false, 4.0)] {
        let tool = build::cylinder(&at(&frame, 0.0, 0.0, if boss { 10.0 } else { 4.0 }), 6.0, 6.0, &T).unwrap();
        let part = boolean(&block, &tool, if boss { BooleanOp::Union } else { BooleanOp::Difference }, &T).unwrap();
        let ring = edges_where(&part, &frame, |q| (q.z - z).abs() < 1e-6 && q.x.hypot(q.y) < 7.0);
        let got = fillet(&part, &all(&ring, r), &T).unwrap();
        let side = if boss { PI * 216.0 } else { -PI * 216.0 };
        let out = if (boss, z) == (true, 10.0) || (boss, z) == (false, 10.0) { 1.0 } else { -1.0 };
        let sign = if (boss, z) == (true, 10.0) || (boss, z) == (false, 4.0) { 1.0 } else { -1.0 };
        near(volume(&got), 16000.0 + side + sign * GAP * r * r * TAU * (6.0 + out * MIDDLE * r), &format!("{boss} {z}"));
        assert_eq!(round_faces(&got), (1, 1, 0));
    }
}

#[test]
fn a_rounded_rim_can_be_cut_and_joined() {
    // Booleans with a face on part of a torus.
    let frame = Rng(0x6375_7472).frame();
    let part = build::cylinder(&frame, 10.0, 12.0, &T).unwrap();
    let part = fillet(&part, &all(&edges_where(&part, &frame, |q| (q.z - 12.0).abs() < 1e-6), 3.0), &T).unwrap();
    let whole = PI * 1200.0 - GAP * 9.0 * TAU * (10.0 - 3.0 * MIDDLE);
    near(volume(&part), whole, "the part");
    // Half of it, by a plane through the axis.
    let half = build::cuboid(&at(&frame, -20.0, 0.0, -1.0), 40.0, 20.0, 20.0, &T).unwrap();
    for op in [BooleanOp::Intersection, BooleanOp::Difference] {
        near(volume(&boolean(&part, &half, op, &T).unwrap()), 0.5 * whole, "half");
    }
    // Its top, by a plane across the round: the radius there is 7 + √(9 − s²), at the height s over the ball's centre.
    let s = 1.25f64;
    let slab = build::cuboid(&at(&frame, -20.0, -20.0, 9.0 + s), 40.0, 40.0, 20.0, &T).unwrap();
    let root = |s: f64| (9.0 - s * s).sqrt();
    let below = |s: f64| 49.0 * s + 14.0 * 0.5 * (s * root(s) + 9.0 * (s / 3.0).asin()) + 9.0 * s - s.powi(3) / 3.0;
    let top = PI * (below(3.0) - below(s));
    near(volume(&boolean(&part, &slab, BooleanOp::Intersection, &T).unwrap()), top, "the top");
    near(volume(&boolean(&part, &slab, BooleanOp::Difference, &T).unwrap()), whole - top, "without its top");
    // A bore about the axis that comes out in the round.
    let bore = build::cylinder(&at(&frame, 0.0, 0.0, -1.0), 7.0 + root(s), 20.0, &T).unwrap();
    let core = PI * (7.0 + root(s)).powi(2) * (9.0 + s) + top;
    near(volume(&boolean(&part, &bore, BooleanOp::Intersection, &T).unwrap()), core, "the core");
    near(volume(&boolean(&part, &bore, BooleanOp::Difference, &T).unwrap()), whole - core, "the shell");
    // Two of them, foot to foot.
    let other = build::cylinder(&at(&frame, 0.0, 0.0, -5.0), 10.0, 5.0, &T).unwrap();
    near(volume(&boolean(&part, &other, BooleanOp::Union, &T).unwrap()), whole + PI * 500.0, "joined");
}

fn end_at(b: &Brep, p: Vec3) -> VertexId {
    b.vertex_ids().find(|&v| b.vertex(v).unwrap().point.distance(p) < 1e-6).unwrap()
}

#[test]
fn a_radius_that_changes_evenly_leaves_a_cone() {
    let frame = Rng(0x7661_7269).frame();
    let part = build::cuboid(&frame, 60.0, 40.0, 20.0, &T).unwrap();
    let edge = edges_where(&part, &frame, |q| q.y.abs() < 1e-6 && (q.z - 20.0).abs() < 1e-6)[0];
    let ends = [0.0, 60.0].map(|x| end_at(&part, frame.to_world(Vec3::new(x, 0.0, 20.0))));
    // In a plane across the edge the corner is cut off by the section of the cone about the line (x, m·x, m·x) from its tip,
    // of half angle asin(m/√(1 + 2m²)); all sections are alike, so the volume is c·(l₀³ − l₁³)/3 with the area c of the
    // section at the distance one from the tip, found here by quadrature.
    let section = |m: f64| {
        let (axis, half) = (Vec3::new(1.0, m, m).normalized().unwrap(), (m / (1.0 + 2.0 * m * m).sqrt()).asin());
        // Along the ray at the angle a from the corner, where the cone starts.
        let entry = |a: f64| {
            let d = Vec3::new(0.0, a.cos(), a.sin());
            let on = |t: f64| (Vec3::X + d * t).normalized().unwrap().dot(axis) - half.cos();
            let (mut low, mut high) = (0.0, m * (a.cos() + a.sin()));
            for _ in 0..80 {
                let t = 0.5 * (low + high);
                if on(t) < 0.0 { low = t } else { high = t }
            }
            0.5 * (low + high)
        };
        // The entry has the slope of a root at both ends; the substitution a = π/2·(3u² − 2u³) smooths that.
        let n = 4000;
        let f = |u: f64| 0.5 * entry(FRAC_PI_2 * u * u * (3.0 - 2.0 * u)).powi(2) * FRAC_PI_2 * 6.0 * u * (1.0 - u);
        (1..n).map(|i| f(i as f64 / n as f64) * if i % 2 == 1 { 4.0 } else { 2.0 }).sum::<f64>() / (3.0 * n as f64)
    };
    for (from, to) in [(5.0, 1.0), (1.0, 5.0), (5.0, 0.0), (0.0, 3.0), (4.0, 3.9)] {
        let got = fillet_variable(&part, edge, ends[0], from, to, &T).unwrap_or_else(|e| panic!("{from} to {to}: {e}"));
        let m = (from - to).abs() / 60.0;
        let removed = section(m) * ((from.max(to) / m).powi(3) - (from.min(to) / m).powi(3)) / 3.0;
        let v = 48000.0 - volume(&got);
        assert!((v - removed).abs() < 1e-6 * removed, "{from} to {to}: {v}, want {removed}");
        assert_eq!(got.face_count(), 7);
        let other = fillet_variable(&part, edge, ends[1], to, from, &T).unwrap();
        near(volume(&other), 48000.0 - v, "from the other end");
    }
    let same = fillet_variable(&part, edge, ends[0], 2.0, 2.0, &T).unwrap();
    near(volume(&same), 48000.0 - GAP * 4.0 * 60.0, "one radius");
    let wrong = end_at(&part, frame.to_world(Vec3::ZERO));
    assert!(matches!(fillet_variable(&part, edge, wrong, 2.0, 1.0, &T), Err(BrepError::Invalid(_))));
    for bad in [f64::NAN, f64::INFINITY, -1.0, 1e-9, 1e30] {
        assert!(fillet_variable(&part, edge, ends[0], bad, 1.0, &T).is_err(), "{bad}");
        assert!(fillet_variable(&part, edge, ends[0], 1.0, bad, &T).is_err(), "{bad}");
    }
    let why = fillet_variable(&part, edge, ends[0], 25.0, 1.0, &T).unwrap_err().to_string();
    assert!(why.contains("the fillet is larger than the faces beside its edges allow"), "{why}");
}

#[test]
fn what_cannot_be_rounded_is_refused() {
    let part = build::cuboid(&Frame::WORLD, 60.0, 40.0, 20.0, &T).unwrap();
    let edge = |x: Option<f64>, y: Option<f64>, z: Option<f64>| {
        let on = |v: Option<f64>, q: f64| v.is_none_or(|v| (v - q).abs() < 1e-6);
        edges_where(&part, &Frame::WORLD, |q| on(x, q.x) && on(y, q.y) && on(z, q.z))[0]
    };
    let front = edge(None, Some(0.0), Some(20.0));
    let back = edge(None, Some(40.0), Some(20.0));
    let side = edge(Some(60.0), None, Some(20.0));
    let upright = edge(Some(60.0), Some(0.0), None);
    let why = |edges: &[(EdgeId, f64)]| fillet(&part, edges, &T).expect_err("a refusal").to_string();
    for r in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -3.0, 1e-9, 1e300] {
        why(&[(front, r)]);
    }
    assert!(matches!(fillet(&part, &[], &T), Err(BrepError::Invalid(_))));
    assert!(matches!(fillet(&part, &[(front, 1.0), (front, 1.0)], &T), Err(BrepError::Invalid(_))));
    // Wider than the front face is high, or than what is left of the top.
    for r in [20.5, 39.0, 41.0, 1e4] {
        assert!(why(&[(front, r)]).contains("the fillet is larger than the faces beside its edges allow"), "{r}");
    }
    fillet(&part, &[(front, 15.0), (back, 15.0)], &T).unwrap();
    assert!(why(&[(front, 19.0), (back, 21.0)]).contains("larger"));
    let deep = build::cuboid(&Frame::WORLD, 60.0, 40.0, 50.0, &T).unwrap();
    let tops = edges_where(&deep, &Frame::WORLD, |q| (q.z - 50.0).abs() < 1e-6 && (q.y.abs() < 1e-6 || (q.y - 40.0).abs() < 1e-6));
    assert!(fillet(&deep, &all(&tops, 25.0), &T).unwrap_err().to_string().contains("overlap"));
    // Three different balls in one corner.
    assert!(why(&[(front, 2.0), (side, 3.0), (upright, 4.0)]).contains("different radii"));
    // A seam between a round and the face beside it is no edge.
    let once = fillet(&part, &[(front, 5.0)], &T).unwrap();
    let seam = edges_where(&once, &Frame::WORLD, |q| (q.y - 5.0).abs() < 1e-6 && (q.z - 20.0).abs() < 1e-6);
    assert!(fillet(&once, &all(&seam, 2.0), &T).unwrap_err().to_string().contains("nothing to round"));
    // A ball larger than a cylinder.
    let rod = build::cylinder(&Frame::WORLD, 5.0, 30.0, &T).unwrap();
    let rim = edges_where(&rod, &Frame::WORLD, |q| (q.z - 30.0).abs() < 1e-6);
    for r in [5.0, 6.0, 40.0] {
        assert!(fillet(&rod, &all(&rim, r), &T).unwrap_err().to_string().contains("larger"), "{r}");
    }
    // The line where a hole meets a cylinder is neither straight nor a circle.
    let across = build::cylinder(&Frame::new(Vec3::new(-10.0, 0.0, 15.0), Vec3::X, None).unwrap(), 2.0, 20.0, &T).unwrap();
    let drilled = boolean(&rod, &across, BooleanOp::Difference, &T).unwrap();
    for e in edges_where(&drilled, &Frame::WORLD, |q| (q.z - 15.0).abs() < 2.1) {
        assert!(fillet(&drilled, &[(e, 0.5)], &T).is_err());
    }
}

#[test]
fn a_chain_goes_on_where_edges_do_without_a_corner() {
    let part = build::cuboid(&Frame::WORLD, 60.0, 40.0, 20.0, &T).unwrap();
    let upright = edges_where(&part, &Frame::WORLD, |q| (q.x - 60.0).abs() < 1e-6 && (q.y - 40.0).abs() < 1e-6);
    let top = |b: &Brep| edges_where(b, &Frame::WORLD, |q| (q.z - 20.0).abs() < 1e-6 && (q.x - 60.0).abs() < 1e-6)[0];
    assert_eq!(tangent_chain(&part, top(&part)).unwrap().len(), 1);
    let round = fillet(&part, &all(&upright, 7.0), &T).unwrap();
    let chain = tangent_chain(&round, top(&round)).unwrap();
    // The side, the arc and the back.
    assert_eq!(chain.len(), 3);
    let middle = chain[1];
    assert!(matches!(round.edge(middle).unwrap().curve, nodalia_brep::curve::Curve::Circle(_)));
    let mut again = tangent_chain(&round, middle).unwrap();
    again.sort_unstable_by_key(|e| e.index());
    let mut chain = chain;
    chain.sort_unstable_by_key(|e| e.index());
    assert_eq!(again, chain);
}

#[test]
fn a_chain_is_rounded_as_one() {
    // A box with rounded corners has round its top a rim of lines and arcs, moved in by t at the depth s as above. The arcs' part
    // of the outline shrinks with their radius.
    let mut rng = Rng(0x6368_6169);
    for (corner, r) in [(5.0f64, 3.0f64), (3.0, 1.0), (7.0, 6.5)] {
        let frame = rng.frame();
        let part = build::cuboid(&frame, 60.0, 40.0, 20.0, &T).unwrap();
        let upright = edges_where(&part, &frame, |q| (q.x.abs() < 1e-6 || q.x > 59.9) && (q.y.abs() < 1e-6 || q.y > 39.9));
        let part = fillet(&part, &all(&upright, corner), &T).unwrap();
        let area = 2400.0 - 4.0 * GAP * corner * corner;
        near(volume(&part), 20.0 * area, "corners");
        let rim = tangent_chain(&part, edges_where(&part, &frame, |q| (q.z - 20.0).abs() < 1e-6 && q.y.abs() < 1e-6)[0]).unwrap();
        assert_eq!(rim.len(), 8);
        let got = fillet(&part, &all(&rim, r), &T).unwrap_or_else(|e| panic!("{corner} {r}: {e}"));
        // area(t) = area − perimeter·t + π·t² for t up to the radius of the corners.
        let perimeter = 200.0 - 8.0 * corner + TAU * corner;
        near(volume(&got), 20.0 * area - perimeter * GAP * r * r + PI * SHARED * r.powi(3), "the rim");
        assert_eq!((got.face_count(), round_faces(&got)), (18, (8, 4, 0)));
    }
}

#[test]
fn a_round_thinner_than_the_mesh_is_still_one() {
    let part = build::cuboid(&Frame::WORLD, 60.0, 40.0, 20.0, &T).unwrap();
    let edge = edges_where(&part, &Frame::WORLD, |q| q.y.abs() < 1e-6 && (q.z - 20.0).abs() < 1e-6);
    let got = fillet(&part, &all(&edge, 1e-3), &T).unwrap();
    let removed = 48000.0 - volume(&got);
    assert!((removed - GAP * 6e-5).abs() < 1e-9, "{removed}");
}

#[test]
fn a_round_goes_straight_on_where_its_edge_bends_away() {
    // Two top edges of a corner, one after the other: the second alone, though it runs on into the end of the first round.
    let frame = Rng(0x616c_6f6e).frame();
    let part = build::cuboid(&frame, 60.0, 40.0, 20.0, &T).unwrap();
    let top = |b: &Brep, on: &dyn Fn(Vec3) -> bool| edges_where(b, &frame, |q| (q.z - 20.0).abs() < 1e-6 && on(q));
    for (r, s) in [(5.0f64, 3.0f64), (6.0, 1.0), (8.0, 7.5)] {
        let once = fillet(&part, &all(&top(&part, &|q| q.y > 39.9), r), &T).unwrap();
        let side = top(&once, &|q| q.x > 59.9);
        assert_eq!(tangent_chain(&once, side[0]).unwrap().len(), 3);
        let got = fillet(&once, &all(&side, s), &T).unwrap_or_else(|e| panic!("{r} {s}: {e}"));
        // What both take off counts once: at the depth d both cut in from their faces. With d = s·(1 − cos a) the integrand is smooth.
        let gap = |r: f64, d: f64| r - (d * (2.0 * r - d)).max(0.0).sqrt();
        let n = 2000;
        let f = |a: f64| gap(r, s * (1.0 - a.cos())) * gap(s, s * (1.0 - a.cos())) * s * a.sin();
        let step = FRAC_PI_2 / f64::from(n);
        let sum: f64 = (0..=n)
            .map(|i| {
                f(f64::from(i) * step)
                    * if i == 0 || i == n {
                        1.0
                    } else if i % 2 == 1 {
                        4.0
                    } else {
                        2.0
                    }
            })
            .sum();
        near(volume(&got), 48000.0 - GAP * (60.0 * r * r + 40.0 * s * s) + sum * step / 3.0, "both rounds");
        assert_eq!(got.face_count(), 8);
    }
    // A ball larger than the arc of the first round is wide has no way round it.
    let once = fillet(&part, &all(&top(&part, &|q| q.y > 39.9), 5.0), &T).unwrap();
    let chain = tangent_chain(&once, top(&once, &|q| q.x > 59.9)[0]).unwrap();
    assert!(fillet(&once, &all(&chain, 7.0), &T).unwrap_err().to_string().contains("larger"));
    let got = fillet(&once, &all(&chain, 3.0), &T).unwrap();
    assert_eq!(round_faces(&got), (3, 1, 0));
}

#[test]
fn an_inner_corner_under_a_slanted_top_is_refused() {
    // The top edges at the inner corner of an L are at different angles there, so their rounds are of different widths.
    let part = prism(OUTLINES[2].1, &Frame::WORLD, 20.0);
    let slant = Frame::new(Vec3::new(0.0, 0.0, 12.0), Vec3::new(0.0, -0.3, 1.0), None).unwrap();
    let above = build::cuboid(&at(&slant, -80.0, -80.0, 0.0), 160.0, 160.0, 60.0, &T).unwrap();
    let part = boolean(&part, &above, BooleanOp::Difference, &T).unwrap();
    let rim = edges_where(&part, &slant, |q| q.z.abs() < 1e-6);
    assert_eq!(rim.len(), 6);
    let why = fillet(&part, &all(&rim, 1.0), &T).unwrap_err().to_string();
    assert!(why.contains("inner corner"), "{why}");
    // Alone each of them can be rounded, unless it ends in that corner.
    let single = rim.iter().filter(|&&e| fillet(&part, &[(e, 1.0)], &T).map(|b| volume(&b)).is_ok()).count();
    assert!(single >= 4, "{single}");
}

/// The volume of the tetrahedron over four points, positive when the fourth is ahead of the others seen counter-clockwise.
fn det(p: &[Vec3]) -> f64 {
    (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]) / 6.0
}

/// A tetrahedron of random corners, with its edges by the corners they join.
fn tetrahedron(rng: &mut Rng) -> (Vec<Vec3>, Brep, Vec<(usize, usize, EdgeId)>) {
    let mut p: Vec<Vec3> = Vec::new();
    while p.is_empty() || det(&p).abs() < 200.0 {
        p = (0..4).map(|_| rng.direction() * rng.within(5.0, 30.0)).collect();
    }
    if det(&p) < 0.0 {
        p.swap(0, 1);
    }
    let mut body = Brep::new();
    let v: Vec<_> = p.iter().map(|&q| body.add_vertex(q).unwrap()).collect();
    let mut edges: Vec<(usize, usize, EdgeId)> = Vec::new();
    let mut faces = Vec::new();
    for ring in [[0usize, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] {
        let mut uses = Vec::new();
        for k in 0..3 {
            let (i, j) = (ring[k], ring[(k + 1) % 3]);
            if let Some(&(.., e)) = edges.iter().find(|x| (x.0, x.1) == (j, i)) {
                uses.push((e, true));
            } else {
                let (line, length) = nodalia_brep::curve::Line::through(p[i], p[j]).unwrap();
                let e = body.add_edge(nodalia_brep::curve::Curve::Line(line), 0.0, length, v[i], v[j]).unwrap();
                edges.push((i, j, e));
                uses.push((e, false));
            }
        }
        let normal = (p[ring[1]] - p[ring[0]]).cross(p[ring[2]] - p[ring[0]]);
        let plane = nodalia_brep::surface::Plane::new(Frame::new(p[ring[0]], normal, None).unwrap()).unwrap();
        let l = body.add_loop(&uses).unwrap();
        faces.push(body.add_face(Surface::Plane(plane), true, l, &[]).unwrap());
    }
    let shell = body.add_shell(&faces).unwrap();
    body.add_solid(&[shell]).unwrap();
    (p, body, edges)
}

/// The directions from the edge between the corners `i` and `j` into its two faces, square to it.
fn beside(p: &[Vec3], i: usize, j: usize) -> ([Vec3; 2], [usize; 2]) {
    let ahead = (p[j] - p[i]).normalized().unwrap();
    let others: Vec<usize> = (0..4).filter(|&k| k != i && k != j).collect();
    let into = |k: usize| ((p[k] - p[i]) - ahead * (p[k] - p[i]).dot(ahead)).normalized().unwrap();
    ([into(others[0]), into(others[1])], [others[0], others[1]])
}

#[test]
fn corners_of_three_planes_at_any_angles_hold_a_ball() {
    // With every edge rounded a tetrahedron is a smaller one, of the same shape, grown by the ball.
    let mut rng = Rng(0x7465_7462);
    let (mut done, mut leaning) = (0, 0);
    for _ in 0..60 {
        let (p, body, edges) = tetrahedron(&mut rng);
        let whole = det(&p);
        let faces = [[0, 1, 2], [0, 1, 3], [1, 2, 3], [0, 2, 3]];
        let area: f64 = faces.iter().map(|f| 0.5 * (p[f[1]] - p[f[0]]).cross(p[f[2]] - p[f[0]]).norm()).sum();
        let inside = 3.0 * whole / area;
        let r = inside * rng.within(0.05, 0.6);
        let scale = 1.0 - r / inside;
        let mut want = whole * scale.powi(3) + area * scale * scale * r + 4.0 / 3.0 * PI * r.powi(3);
        for &(i, j, _) in &edges {
            let ([a, b], _) = beside(&p, i, j);
            want += 0.5 * r * r * scale * p[i].distance(p[j]) * (PI - a.dot(b).clamp(-1.0, 1.0).acos());
        }
        let all: Vec<_> = edges.iter().map(|e| (e.2, r)).collect();
        // Level with a corner: the ball in it is ahead of it along all three edges.
        let middle = [([1, 2, 3], 0), ([0, 2, 3], 1), ([0, 1, 3], 2), ([0, 1, 2], 3)]
            .iter()
            .fold(Vec3::ZERO, |sum, (f, k)| sum + p[*k] * (0.5 * (p[f[1]] - p[f[0]]).cross(p[f[2]] - p[f[0]]).norm() / area));
        let level = edges.iter().all(|&(i, j, _)| (middle - p[i]).dot(p[j] - p[i]) > 0.0 && (middle - p[j]).dot(p[i] - p[j]) > 0.0);
        match fillet(&body, &all, &T) {
            Ok(got) => {
                let v = volume(&got);
                assert!((v - want).abs() < 1e-8 * whole, "{p:?} {r}: {v}, want {want}");
                assert_eq!((got.face_count(), round_faces(&got)), (14, (6, 0, 4)));
                done += 1;
            }
            Err(e) => {
                assert!(!level && e.to_string().contains("leans over"), "{p:?} {r}: {e}");
                leaning += 1;
            }
        }
    }
    assert!(done >= 20 && leaning > 0, "{done} {leaning}");
}

#[test]
fn one_round_ends_at_planes_at_any_slant() {
    // The volume between two planes over a section is its area times the length at its centroid.
    let mut rng = Rng(0x736c_616e);
    let mut done = 0;
    for _ in 0..80 {
        let (p, body, edges) = tetrahedron(&mut rng);
        let (i, j, edge) = edges[rng.below(6) as usize];
        let ([a, b], others) = beside(&p, i, j);
        let ahead = (p[j] - p[i]).normalized().unwrap();
        let angle = a.dot(b).clamp(-1.0, 1.0).acos();
        let height = |k: usize| (p[k] - p[i]).cross(ahead).norm();
        let reach = height(others[0]).min(height(others[1])) * rng.within(0.05, 0.9);
        let r = reach * (0.5 * angle).tan();
        let (middle, turn) = ((a + b).normalized().unwrap(), PI - angle);
        let centre = middle * (r / (0.5 * angle).sin());
        let (kite, sector) = (reach * r, 0.5 * r * r * turn);
        let moment = ((a + b) * reach + centre * 2.0) * (kite / 6.0) - (centre - middle * (4.0 * r * (0.5 * turn).sin() / (3.0 * turn))) * sector;
        let g = p[i] + moment / (kite - sector);
        let until = |corner: usize| {
            let n = (p[others[0]] - p[corner]).cross(p[others[1]] - p[corner]);
            (p[corner] - g).dot(n) / ahead.dot(n)
        };
        let want = det(&p) - (kite - sector) * (until(j) - until(i));
        // A ball that is wide against the length of the edge meets the third faces first, which is refused.
        match fillet(&body, &[(edge, r)], &T) {
            Ok(got) => {
                let v = volume(&got);
                assert!((v - want).abs() < 1e-8 * det(&p), "{p:?} {r}: {v}, want {want}");
                assert_eq!((got.face_count(), got.vertex_count()), (5, 6));
                done += 1;
            }
            Err(e) => assert!(matches!(e, BrepError::Unsupported(_)), "{e}"),
        }
    }
    assert!(done > 60, "{done}");
}
