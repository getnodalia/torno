// SPDX-License-Identifier: MIT OR Apache-2.0
//! Chamfers against volumes known without the kernel.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/solids.rs"]
mod solids;

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::chamfer::{Setback, chamfer};
use nodalia_brep::curve::Curve;
use nodalia_brep::mass::solid_properties;
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::surface::Surface;
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::{Brep, EdgeId, FaceId};
use nodalia_brep::{BrepError, Frame, Vec2, Vec3, build};
use solids::{Rng, T};
use std::f64::consts::{FRAC_PI_4, PI};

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

fn all(edges: &[EdgeId], setback: Setback) -> Vec<(EdgeId, Setback)> {
    edges.iter().map(|&e| (e, setback)).collect()
}

/// The planar face whose outward normal is `n` and that is at the height `h` along it.
fn face(b: &Brep, n: Vec3, h: f64) -> FaceId {
    let fits = |f: &FaceId| match b.face(*f).unwrap() {
        f if matches!(f.surface, Surface::Plane(_)) => {
            let frame = f.surface.frame().unwrap();
            let out = if f.same_sense { frame.z } else { -frame.z };
            out.distance(n) < 1e-9 && (frame.origin.dot(n) - h).abs() < 1e-6
        }
        _ => false,
    };
    b.face_ids().find(fits).unwrap()
}

fn near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() <= 1e-9 * want.abs(), "{what}: {got}, want {want}");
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

const OUTLINES: [(&str, &[(f64, f64)]); 5] = [
    ("rectangle", &[(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)]),
    ("triangle", &[(0.0, 0.0), (30.0, 3.0), (11.0, 25.0)]),
    ("L", &[(0.0, 0.0), (30.0, 0.0), (30.0, 12.0), (12.0, 12.0), (12.0, 30.0), (0.0, 30.0)]),
    ("arrow", &[(0.0, 0.0), (20.0, 12.0), (40.0, 0.0), (20.0, 35.0)]),
    (
        "cross",
        &[
            (10.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (31.0, 12.0),
            (30.0, 20.0),
            (20.0, 20.0),
            (20.0, 30.0),
            (10.0, 30.0),
            (10.0, 20.0),
            (0.0, 20.0),
            (0.0, 10.0),
            (10.0, 10.0),
        ],
    ),
];

fn polygon(p: &[(f64, f64)]) -> Profile {
    Profile::new(Profile2::polygon(&p.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>()).unwrap())
}

#[test]
fn chamfers_all_round_a_prism_meet_in_mitres() {
    let mut rng = Rng(0x6368_616d);
    for (what, p) in OUTLINES {
        let (perimeter, area, turns) = outline(p);
        for frame in [Frame::WORLD, rng.frame()] {
            let part = build::extrude(&polygon(p), &frame, 9.0, &T).unwrap();
            let rim = edges_where(&part, &frame, |q| (q.z - 9.0).abs() < 1e-6);
            assert_eq!(rim.len(), p.len());
            let top = face(&part, frame.z, frame.to_world(Vec3::Z * 9.0).dot(frame.z));
            // The section at the height s below the top is moved in by across·(1 − s/down).
            for (across, down, setback) in [
                (1.5, 1.5, Setback::Equal(1.5)),
                (1.0, 2.5, Setback::Sides { on: top, distance: 1.0, other: 2.5 }),
                (2.0, 2.0 * 0.5f64.tan(), Setback::Angle { on: top, distance: 2.0, angle: 0.5 }),
            ] {
                let got = chamfer(&part, &all(&rim, setback), &T).unwrap_or_else(|e| panic!("{what} {setback:?}: {e}"));
                near(volume(&got), 9.0 * area - down * (perimeter * across / 2.0 - turns * across * across / 3.0), what);
                assert_eq!((got.face_count(), got.edge_count(), got.vertex_count()), (2 * p.len() + 2, 5 * p.len(), 3 * p.len()), "{what}");
            }
        }
    }
}

#[test]
fn chamfers_of_a_pocket_open_its_mouth_and_fill_its_floor() {
    let frame = Rng(0x706f_636b).frame();
    for (what, p) in OUTLINES {
        let (perimeter, area, turns) = outline(p);
        let at = |x: f64, y: f64, z: f64| Frame { origin: frame.to_world(Vec3::new(x, y, z)), ..frame };
        let block = build::cuboid(&at(-10.0, -10.0, 0.0), 60.0, 60.0, 20.0, &T).unwrap();
        let part = boolean(&block, &build::extrude(&polygon(p), &at(0.0, 0.0, 12.0), 9.0, &T).unwrap(), BooleanOp::Difference, &T).unwrap();
        let whole = 72000.0 - 8.0 * area;
        let within = |q: Vec3| q.x > -9.0 && q.x < 49.0 && q.y > -9.0 && q.y < 49.0;
        let mouth = edges_where(&part, &frame, |q| (q.z - 20.0).abs() < 1e-6 && within(q));
        let floor = edges_where(&part, &frame, |q| (q.z - 12.0).abs() < 1e-6 && within(q));
        assert_eq!((mouth.len(), floor.len()), (p.len(), p.len()));
        let d = 1.25;
        let opened = perimeter * d * d / 2.0 + turns * d * d * d / 3.0;
        let filled = perimeter * d * d / 2.0 - turns * d * d * d / 3.0;
        let run = |edges: &[EdgeId]| volume(&chamfer(&part, &all(edges, Setback::Equal(d)), &T).unwrap_or_else(|e| panic!("{what}: {e}")));
        near(run(&mouth), whole - opened, what);
        near(run(&floor), whole + filled, what);
        // Both at once: some edges are cut and others joined.
        near(run(&[mouth.clone(), floor].concat()), whole - opened + filled, what);
    }
}

#[test]
fn one_edge_of_a_tetrahedron_at_any_angles() {
    let mut rng = Rng(0x7465_7472);
    let mut done = 0;
    while done < 60 {
        let mut p: Vec<Vec3> = (0..4).map(|_| rng.direction() * rng.within(5.0, 30.0)).collect();
        let det = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| (b - a).cross(c - a).dot(d - a) / 6.0;
        let whole = det(p[0], p[1], p[2], p[3]);
        if whole.abs() < 100.0 {
            continue;
        }
        if whole < 0.0 {
            p.swap(0, 1);
        }
        let mut body = Brep::new();
        let v: Vec<_> = p.iter().map(|&q| body.add_vertex(q).unwrap()).collect();
        let mut edges = std::collections::HashMap::new();
        let mut faces = Vec::new();
        for ring in [[0usize, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] {
            let mut uses = Vec::new();
            for k in 0..3 {
                let (i, j) = (ring[k], ring[(k + 1) % 3]);
                if let Some(&e) = edges.get(&(j, i)) {
                    uses.push((e, true));
                } else {
                    let (line, length) = nodalia_brep::curve::Line::through(p[i], p[j]).unwrap();
                    let e = body.add_edge(Curve::Line(line), 0.0, length, v[i], v[j]).unwrap();
                    edges.insert((i, j), e);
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
        near(volume(&body), whole.abs(), "tetrahedron");
        // The edge between 0 and 1; the faces beside it go to 2 (the first one) and to 3.
        let edge = edges.get(&(0, 1)).or(edges.get(&(1, 0))).copied().unwrap();
        let ahead = (p[1] - p[0]).normalized().unwrap();
        let height = |q: Vec3| (q - p[0]).cross(ahead).norm();
        let share = [rng.within(0.05, 0.9), rng.within(0.05, 0.9)];
        let setback = Setback::Sides { on: faces[0], distance: share[0] * height(p[2]), other: share[1] * height(p[3]) };
        let [a0, a1] = [0, 1].map(|i| p[i].lerp(p[2], share[0]));
        let [b0, b1] = [0, 1].map(|i| p[i].lerp(p[3], share[1]));
        let removed = det(p[0], a0, b0, p[1]).abs() + det(a0, b0, p[1], a1).abs() + det(b0, p[1], a1, b1).abs();
        let got = chamfer(&body, &[(edge, setback)], &T).unwrap();
        assert!((volume(&got) - (whole.abs() - removed)).abs() < 1e-9 * whole.abs(), "{p:?} {share:?}");
        assert_eq!((got.face_count(), got.vertex_count()), (5, 6));
        done += 1;
    }
}

/// `2π` times the first moment about the axis of the triangle (r, 0), (r + a, 0), (r, b): Pappus.
fn ring(r: f64, a: f64, b: f64) -> f64 {
    PI * (a * b).abs() * (r + a / 3.0)
}

#[test]
fn circles_of_cylinders_are_chamfered_by_cones() {
    let f = Rng(0x726f_756e).frame();
    let at = |x: f64, z: f64| Frame { origin: f.to_world(Vec3::new(x, 0.0, z)), ..f };
    // A disk with a hole through it and a boss on it.
    let disk = build::cylinder(&f, 30.0, 10.0, &T).unwrap();
    let part = boolean(&disk, &build::cylinder(&at(-15.0, -1.0), 5.0, 12.0, &T).unwrap(), BooleanOp::Difference, &T).unwrap();
    let part = boolean(&part, &build::cylinder(&at(12.0, 10.0), 6.0, 8.0, &T).unwrap(), BooleanOp::Union, &T).unwrap();
    let whole = PI * (9000.0 - 250.0 + 288.0);
    near(volume(&part), whole, "part");
    let circle = |x: f64, z: f64, r: f64| {
        let e = edges_where(&part, &f, |q| (q.z - z).abs() < 1e-6 && ((q.x - x).hypot(q.y) - r).abs() < 1e-6);
        assert!(!e.is_empty());
        e[0]
    };
    let top = face(&part, f.z, f.to_world(Vec3::Z * 10.0).dot(f.z));
    let on_top = |distance: f64, other: f64| Setback::Sides { on: top, distance, other };
    let cases = [
        ("rim", circle(0.0, 10.0, 30.0), on_top(2.0, 3.0), -ring(30.0, -2.0, 3.0)),
        ("bottom rim", circle(0.0, 0.0, 30.0), Setback::Equal(1.0), -ring(30.0, -1.0, 1.0)),
        ("mouth", circle(-15.0, 10.0, 5.0), on_top(1.5, 4.0), -ring(5.0, 1.5, 4.0)),
        ("boss root", circle(12.0, 10.0, 6.0), on_top(1.0, 2.0), ring(6.0, 1.0, 2.0)),
        ("boss top", circle(12.0, 18.0, 6.0), Setback::Equal(2.0), -ring(6.0, -2.0, 2.0)),
        ("steep", circle(0.0, 10.0, 30.0), Setback::Angle { on: top, distance: 1.0, angle: 1.2 }, -ring(30.0, -1.0, 1.2f64.tan())),
    ];
    for (what, edge, setback, change) in cases {
        let got = chamfer(&part, &[(edge, setback)], &T).unwrap_or_else(|e| panic!("{what}: {e}"));
        near(volume(&got), whole + change, what);
        assert_eq!(got.face_count(), part.face_count() + 1, "{what}");
    }
    let five = &cases[..5];
    let got = chamfer(&part, &five.iter().map(|c| (c.1, c.2)).collect::<Vec<_>>(), &T).unwrap();
    near(volume(&got), whole + five.iter().map(|c| c.3).sum::<f64>(), "all");
}

#[test]
fn a_chamfer_stops_at_the_wall_its_edge_ends_at() {
    // A step on a block, whose front edge runs from the end of the block to the step.
    let at = |x: f64, y: f64, z: f64| Frame { origin: Vec3::new(x, y, z), ..Frame::WORLD };
    let base = build::cuboid(&Frame::WORLD, 40.0, 20.0, 10.0, &T).unwrap();
    let part = boolean(&base, &build::cuboid(&at(25.0, 0.0, 10.0), 15.0, 20.0, 10.0, &T).unwrap(), BooleanOp::Union, &T).unwrap();
    let front = edges_where(&part, &Frame::WORLD, |q| q.y.abs() < 1e-9 && (q.z - 10.0).abs() < 1e-9);
    let root = edges_where(&part, &Frame::WORLD, |q| (q.x - 25.0).abs() < 1e-9 && (q.z - 10.0).abs() < 1e-9);
    assert_eq!((front.len(), root.len()), (1, 1));
    near(volume(&chamfer(&part, &all(&front, Setback::Equal(2.0)), &T).unwrap()), 11000.0 - 2.0 * 25.0, "front");
    near(volume(&chamfer(&part, &all(&root, Setback::Equal(2.0)), &T).unwrap()), 11000.0 + 2.0 * 20.0, "root");
    // One is cut and the other joined, and they meet.
    let both = chamfer(&part, &all(&[front[0], root[0]], Setback::Equal(2.0)), &T);
    assert!(matches!(both, Err(BrepError::Unsupported(_))), "{both:?}");
}

#[test]
fn chamfers_without_a_right_answer_are_refused() {
    let block = build::cuboid(&Frame::WORLD, 30.0, 20.0, 10.0, &T).unwrap();
    let edge = |b: &Brep, x: Option<f64>, y: Option<f64>, z: Option<f64>| {
        let is = |want: Option<f64>, got: f64| want.is_none_or(|w| (w - got).abs() < 1e-9);
        edges_where(b, &Frame::WORLD, |q| is(x, q.x) && is(y, q.y) && is(z, q.z))[0]
    };
    let front = edge(&block, None, Some(0.0), Some(10.0));
    let back = edge(&block, None, Some(20.0), Some(10.0));
    let (top, bottom) = (face(&block, Vec3::Z, 10.0), face(&block, -Vec3::Z, 0.0));
    let try_one = |setback: Setback| chamfer(&block, &[(front, setback)], &T);
    assert!(try_one(Setback::Equal(9.9)).is_ok());
    for d in [10.0, 10.1, 50.0, 0.0, -1.0, 1e-7, 1e300, f64::NAN, f64::INFINITY] {
        assert!(try_one(Setback::Equal(d)).is_err(), "{d}");
    }
    for angle in [0.0, -0.3, PI / 2.0, 3.0, f64::NAN] {
        assert!(try_one(Setback::Angle { on: top, distance: 1.0, angle }).is_err(), "{angle}");
    }
    assert!(try_one(Setback::Sides { on: bottom, distance: 1.0, other: 1.0 }).is_err());
    assert!(chamfer(&block, &[], &T).is_err());
    assert!(chamfer(&block, &all(&[front, front], Setback::Equal(1.0)), &T).is_err());
    let elsewhere = build::cylinder(&Frame::WORLD, 1.0, 1.0, &T).unwrap();
    assert!(chamfer(&elsewhere, &[(back, Setback::Equal(0.1)), (block.edge_ids().last().unwrap(), Setback::Equal(0.1))], &T).is_err());

    // Two chamfers across the top: with room between them, and over each other.
    let across = |d: f64| chamfer(&block, &all(&[front, back], Setback::Sides { on: top, distance: d, other: 1.0 }), &T);
    near(volume(&across(9.0).unwrap()), 6000.0 - 2.0 * 0.5 * 9.0 * 30.0, "across");
    assert!(matches!(across(11.0), Err(BrepError::Unsupported(_))));
    assert!(matches!(across(10.0), Err(BrepError::Unsupported(_))));

    // An arrow: its point is chamfered above, and then through, the notch below it, which has a chamfer of its own.
    let arrow = build::extrude(&polygon(OUTLINES[3].1), &Frame::WORLD, 9.0, &T).unwrap();
    let point = edge(&arrow, Some(20.0), Some(35.0), None);
    let notch = edge(&arrow, Some(20.0), Some(12.0), None);
    let run = |list: &[(EdgeId, f64)]| chamfer(&arrow, &list.iter().map(|&(e, d)| (e, Setback::Equal(d))).collect::<Vec<_>>(), &T);
    let (half, tall) = (26.0 * 20.0 / 1625f64.sqrt(), 26.0 * 35.0 / 1625f64.sqrt());
    near(volume(&run(&[(point, 26.0)]).unwrap()), 9.0 * (460.0 - half * tall), "point");
    let cut = run(&[(point, 27.0)]).unwrap_err().to_string();
    assert!(cut.contains("cuts through"), "{cut}");
    assert!(run(&[(point, 26.0), (notch, 2.0)]).is_ok());
    let both = run(&[(point, 27.0), (notch, 2.0)]).unwrap_err().to_string();
    assert!(both.contains("overlap"), "{both}");

    // A hole 3 from the edge, inside the strip, across its border, and beyond it.
    let drill = build::cylinder(&Frame { origin: Vec3::new(15.0, 5.0, -1.0), ..Frame::WORLD }, 2.0, 12.0, &T).unwrap();
    let holed = boolean(&block, &drill, BooleanOp::Difference, &T).unwrap();
    let front = edge(&holed, None, Some(0.0), Some(10.0));
    let mouth = edges_where(&holed, &Frame::WORLD, |q| (q.z - 10.0).abs() < 1e-9 && ((q.x - 15.0).hypot(q.y - 5.0) - 2.0).abs() < 1e-9)[0];
    let run = |list: &[(EdgeId, f64)]| chamfer(&holed, &list.iter().map(|&(e, d)| (e, Setback::Equal(d))).collect::<Vec<_>>(), &T);
    let whole = 6000.0 - 40.0 * PI;
    near(volume(&run(&[(front, 2.5)]).unwrap()), whole - 2.5 * 2.5 * 15.0, "beside the hole");
    assert!(matches!(run(&[(front, 5.0)]), Err(BrepError::Unsupported(_))));
    // Over the whole hole: the flat is at the height 10 − 8 + y over the hole's axis at y = 5.
    near(volume(&run(&[(front, 8.0)]).unwrap()), whole - 32.0 * 30.0 + 4.0 * PI * 3.0, "over the hole");
    near(volume(&run(&[(front, 1.5), (mouth, 1.0)]).unwrap()), whole - 1.5 * 1.5 * 15.0 - ring(2.0, 1.0, 1.0), "hole and edge");
    assert!(matches!(run(&[(front, 2.5), (mouth, 1.0)]), Err(BrepError::Unsupported(_))));
    assert!(matches!(run(&[(mouth, 3.5)]), Err(BrepError::Unsupported(_))));

    // Different depths in an inner corner, arcs, and two cones.
    let l = build::extrude(&polygon(OUTLINES[2].1), &Frame::WORLD, 9.0, &T).unwrap();
    let inner = [edge(&l, None, Some(12.0), Some(9.0)), edge(&l, Some(12.0), None, Some(9.0))];
    assert!(chamfer(&l, &all(&inner, Setback::Equal(1.0)), &T).is_ok());
    let uneven = chamfer(&l, &[(inner[0], Setback::Equal(1.0)), (inner[1], Setback::Equal(2.0))], &T);
    assert!(matches!(uneven, Err(BrepError::Unsupported(_))), "{uneven:?}");
    let half = Profile2 { start: Vec2::new(5.0, 0.0), segs: vec![Seg::Arc { center: Vec2::ZERO, sweep: PI }, Seg::Line { to: Vec2::new(5.0, 0.0) }] };
    let half = build::extrude(&Profile::new(half), &Frame::WORLD, 4.0, &T).unwrap();
    for e in half.edge_ids() {
        let got = chamfer(&half, &[(e, Setback::Equal(0.5))], &T);
        assert!(matches!(got, Err(BrepError::Unsupported(_))), "{got:?}");
    }
    let cone = build::cone(&Frame::WORLD, 9.0, 5.0, 4.0, &T).unwrap();
    let rim = edges_where(&cone, &Frame::WORLD, |q| (q.z - 4.0).abs() < 1e-9)[0];
    let got = chamfer(&cone, &[(rim, Setback::Angle { on: face(&cone, Vec3::Z, 4.0), distance: 1.0, angle: 0.5 * FRAC_PI_4 })], &T);
    assert!(matches!(got, Err(BrepError::Unsupported(_))), "{got:?}");
}
