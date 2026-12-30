// SPDX-License-Identifier: MIT OR Apache-2.0
//! Offset faces and shells against volumes known without the kernel.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/solids.rs"]
mod solids;

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::curve::{Curve, Line};
use nodalia_brep::fillet::fillet;
use nodalia_brep::mass::solid_properties;
use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::offset::offset_faces;
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::shell::{Wall, shell};
use nodalia_brep::surface::{Plane, Surface};
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::{Brep, EdgeId, FaceId};
use nodalia_brep::{BrepError, Frame, Vec2, Vec3, build};
use solids::{Rng, T};
use std::f64::consts::PI;
use std::sync::Arc;

fn volume(b: &Brep) -> f64 {
    let report = b.validate(&T);
    assert!(report.is_valid(), "{report}");
    assert!(tessellate(b, 0.02).unwrap().check().is_watertight());
    b.solid_ids().map(|s| solid_properties(b, s).unwrap().volume).sum()
}

fn near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() <= 1e-9 * want.abs(), "{what}: {got}, want {want}");
}

fn frames() -> [Frame; 3] {
    [
        Frame::WORLD,
        Frame::new(Vec3::new(3.0, -7.0, 11.0), Vec3::new(1.0, 2.0, 2.0), None).unwrap(),
        Frame::new(Vec3::new(-300.0, 500.0, 120.0), Vec3::new(-0.3, 0.1, -0.9), None).unwrap(),
    ]
}

/// The planes of `b` that are at height `z` in `f` and square to its axis.
fn level(b: &Brep, f: &Frame, z: f64) -> FaceId {
    let on = |g: &FaceId| match &b.face(*g).unwrap().surface {
        Surface::Plane(p) => p.frame.z.cross(f.z).norm() < 1e-9 && ((p.frame.origin - f.origin).dot(f.z) - z).abs() < 1e-6,
        _ => false,
    };
    b.face_ids().find(on).unwrap()
}

fn on_kind(b: &Brep, on: impl Fn(&Surface) -> bool) -> Vec<FaceId> {
    b.face_ids().filter(|&f| on(&b.face(f).unwrap().surface)).collect()
}

/// Perimeter, area and the sum of `tan(turn / 2)` over the corners of a polygon that runs counter-clockwise: moved in by `t` it has the
/// area `area − perimeter·t + turns·t²`.
fn outline(p: &[(f64, f64)]) -> (f64, f64, f64) {
    let n = p.len();
    let v: Vec<Vec2> = p.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
    let side = |i: usize| v[(i + 1) % n] - v[i % n];
    let perimeter = (0..n).map(|i| side(i).norm()).sum();
    let area = 0.5 * (0..n).map(|i| v[i].cross(v[(i + 1) % n])).sum::<f64>();
    let turns = (0..n).map(|i| (0.5 * side(i).cross(side(i + 1)).atan2(side(i).dot(side(i + 1)))).tan()).sum();
    (perimeter, area, turns)
}

fn polygon(p: &[(f64, f64)]) -> Profile2 {
    Profile2::polygon(&p.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>()).unwrap()
}

const OUTLINES: [&[(f64, f64)]; 4] = [
    &[(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)],
    &[(0.0, 0.0), (30.0, 3.0), (11.0, 25.0)],
    &[(0.0, 0.0), (30.0, 0.0), (30.0, 12.0), (12.0, 12.0), (12.0, 30.0), (0.0, 30.0)],
    &[(0.0, 0.0), (20.0, 12.0), (40.0, 0.0), (20.0, 35.0)],
];

fn cube(f: &Frame) -> Brep {
    build::cuboid(f, 40.0, 30.0, 20.0, &T).unwrap()
}

#[test]
fn prisms_with_a_hole_become_shells() {
    let h = 15.0;
    for f in frames() {
        for p in OUTLINES {
            let (perimeter, area, turns) = outline(p);
            // The hole is at a place that is far from the sides of all of them but the triangle, which has it closer.
            let (at, r) = if p.len() == 3 { (Vec2::new(14.0, 9.0), 1.5) } else { (Vec2::new(6.0, 6.0), 1.5) };
            let holed = p.len() != 4 || p[1].1 == 0.0;
            let holes = if holed { vec![Profile2::circle(at, r).unwrap()] } else { Vec::new() };
            let part = build::extrude(&Profile { outer: polygon(p), holes }, &f, h, &T).unwrap();
            let (top, bottom) = (level(&part, &f, h), level(&part, &f, 0.0));
            for t in [0.3, 1.0, 2.0] {
                // The section with its border moved into the material.
                let section = |t: f64| area - perimeter * t + turns * t * t - if holed { PI * (r + t) * (r + t) } else { 0.0 };
                let what = format!("{p:?} at {t}");
                let sides = p.len() + usize::from(holed);
                let one = shell(&part, &[top], t, Wall::Inside, &T).unwrap();
                near(volume(&one), section(0.0) * h - section(t) * (h - t), &what);
                assert_eq!(one.face_count(), 2 * sides + 3 + usize::from(holed));
                let closed = shell(&part, &[], t, Wall::Inside, &T).unwrap();
                near(volume(&closed), section(0.0) * h - section(t) * (h - 2.0 * t), &what);
                assert_eq!((closed.solid_count(), closed.shell_count()), (1, 2));
                if !holed {
                    let through = shell(&part, &[bottom, top], t, Wall::Inside, &T).unwrap();
                    near(volume(&through), (section(0.0) - section(t)) * h, &what);
                }
                if t < r {
                    let around = shell(&part, &[bottom], t, Wall::Outside, &T).unwrap();
                    near(volume(&around), section(-t) * (h + t) - section(0.0) * h, &what);
                } else {
                    // The wall would close the hole.
                    assert!(!holed || matches!(shell(&part, &[bottom], t, Wall::Outside, &T), Err(BrepError::Unsupported(_))), "{what}");
                }
            }
        }
    }
}

#[test]
fn solids_of_revolution_become_shells() {
    for f in frames() {
        // A frustum of radii 20 and 10, 20 high, open at the small end: the side moves by t / cos(a) level.
        let (r, s, h, t) = (20.0f64, 10.0f64, 20.0f64, 1.5f64);
        let frustum = build::cone(&f, r, s, h, &T).unwrap();
        let cut = |a: f64, b: f64, h: f64| PI * h * (a * a + a * b + b * b) / 3.0;
        let slope = (r - s) / h;
        let level_t = t * slope.hypot(1.0);
        let open = shell(&frustum, &[level(&frustum, &f, h)], t, Wall::Inside, &T).unwrap();
        near(volume(&open), cut(r, s, h) - cut(r - slope * t - level_t, s - level_t, h - t), "frustum");
        // A whole cone from its base, inside and outside: the cavity is the same cone, smaller or larger.
        let cone = build::cone(&f, 12.0, 0.0, 16.0, &T).unwrap();
        let slope = 12.0f64 / 16.0;
        let similar = |t: f64| PI / 3.0 * (12.0 - t * slope.hypot(1.0)).powi(3) / slope;
        let base = level(&cone, &f, 0.0);
        near(volume(&shell(&cone, &[base], 1.0, Wall::Inside, &T).unwrap()), similar(0.0) - similar(1.0), "cone inside");
        near(volume(&shell(&cone, &[base], 1.0, Wall::Outside, &T).unwrap()), similar(-1.0) - similar(0.0), "cone outside");
        // Balls and rings with a sealed void.
        let ball = build::sphere(&f, 10.0, &T).unwrap();
        near(volume(&shell(&ball, &[], 1.0, Wall::Inside, &T).unwrap()), 4.0 / 3.0 * PI * (1000.0 - 729.0), "ball");
        let ring = build::torus(&f, 20.0, 5.0, &T).unwrap();
        near(volume(&shell(&ring, &[], 1.0, Wall::Outside, &T).unwrap()), 2.0 * PI * PI * 20.0 * (36.0 - 25.0), "ring");
        // Nothing is left of any of them.
        for (part, t) in [(&frustum, 10.1), (&cone, 6.05), (&ball, 10.0), (&ring, 5.0)] {
            assert!(matches!(shell(part, &[], t, Wall::Inside, &T), Err(BrepError::Unsupported(_))));
        }
    }
}

/// A box with all its edges rounded: moved in by `t`, it is a smaller one with smaller rounds, and with none when they are used up.
#[test]
fn rounds_shrink_and_go() {
    let (a, b, c) = (40.0, 30.0, 20.0);
    // The volume of a box of these sides with every edge rounded, by Steiner's formula about the box of the centres.
    let steiner = |t: f64, r: f64| {
        let r = (r - t).max(0.0);
        let (x, y, z) = (a - 2.0 * (t + r), b - 2.0 * (t + r), c - 2.0 * (t + r));
        x * y * z + 2.0 * r * (x * y + y * z + z * x) + PI * r * r * (x + y + z) + 4.0 / 3.0 * PI * r * r * r
    };
    for f in frames() {
        let part = cube(&f);
        for r in [1.0, 3.0] {
            let all: Vec<(EdgeId, f64)> = part.edge_ids().map(|e| (e, r)).collect();
            let round = fillet(&part, &all, &T).unwrap();
            for t in [0.5, 1.0, 2.0] {
                let made = shell(&round, &[], t, Wall::Inside, &T).unwrap();
                near(volume(&made), steiner(0.0, r) - steiner(t, r), &format!("rounds of {r} at {t}"));
                assert_eq!(made.face_count(), 26 + if t < r { 26 } else { 6 });
                near(volume(&shell(&round, &[], t, Wall::Outside, &T).unwrap()), steiner(-t, r) - steiner(0.0, r), "outside");
            }
        }
        // The foot of a boss: its round is a ring about the boss that grows, and one about its top that goes.
        let base = build::cylinder(&f, 20.0, 5.0, &T).unwrap();
        let boss = build::cylinder(&Frame { origin: f.to_world(Vec3::new(0.0, 0.0, 5.0)), ..f }, 10.0, 12.0, &T).unwrap();
        let part = boolean(&base, &boss, BooleanOp::Union, &T).unwrap();
        let circles = |z: f64, r: f64| {
            let on = |e: &EdgeId| {
                let e = part.edge(*e).unwrap();
                [0.1, 0.5].iter().all(|s| {
                    let p = f.to_local(e.curve.point(e.t0 + (e.t1 - e.t0) * s));
                    (p.z - z).abs() < 1e-6 && (p.x.hypot(p.y) - r).abs() < 1e-6
                })
            };
            part.edge_ids().find(on).unwrap()
        };
        let part = fillet(&part, &[(circles(5.0, 10.0), 2.0), (circles(17.0, 10.0), 1.0)], &T).unwrap();
        // Pappus: a square corner of side r less a quarter disc, about the axis at the distance d of the corner.
        let corner = |d: f64, r: f64, sign: f64| {
            let (square, quarter) = (r * r, PI * r * r / 4.0);
            2.0 * PI * (square * (d + sign * 0.5 * r) - quarter * (d + sign * (r - 4.0 * r / (3.0 * PI))))
        };
        let solid = |t: f64| {
            let (r, s) = (20.0 - t, 10.0 - t);
            // The step moves down and the top too.
            PI * (r * r * (5.0 - t) + s * s * 12.0) + corner(s, 2.0 + t, 1.0) - corner(s, (1.0 - t).max(0.0), -1.0)
        };
        for t in [0.5, 1.5] {
            let made = shell(&part, &[level(&part, &f, 0.0)], t, Wall::Inside, &T).unwrap();
            near(volume(&made), solid(0.0) - solid(t), &format!("boss at {t}"));
        }
    }
}

#[test]
fn openings_beside_each_other_and_round_ones() {
    let f = frames()[1];
    let part = cube(&f);
    let across = |axis: Vec3, z: f64| level(&part, &Frame::new(f.origin, axis, None).unwrap(), z);
    // Two sides and the top of a corner.
    let made = shell(&part, &[level(&part, &f, 20.0), across(f.x, 40.0)], 2.0, Wall::Inside, &T).unwrap();
    near(volume(&made), 40.0 * 30.0 * 20.0 - 38.0 * 26.0 * 18.0, "two");
    let made = shell(&part, &[level(&part, &f, 20.0), across(f.x, 40.0), across(f.y, 30.0)], 2.0, Wall::Inside, &T).unwrap();
    near(volume(&made), 40.0 * 30.0 * 20.0 - 38.0 * 28.0 * 18.0, "three");
    // Four sides leave a top and a bottom that do not hang together, and so does the side of a cylinder.
    let around = [across(f.x, 0.0), across(f.x, 40.0), across(f.y, 0.0), across(f.y, 30.0)];
    assert!(matches!(shell(&part, &around, 2.0, Wall::Inside, &T), Err(BrepError::Unsupported(_))));
    let rod = build::cylinder(&f, 5.0, 20.0, &T).unwrap();
    let side = on_kind(&rod, |s| matches!(s, Surface::Cylinder(_)));
    assert!(matches!(shell(&rod, &side, 1.0, Wall::Inside, &T), Err(BrepError::Unsupported(_))));
}

/// A plate with two holes at random places: the wall fits just when the grown holes keep clear of each other and of the wall.
#[test]
fn walls_that_do_not_fit_are_refused() {
    let mut rng = Rng(20_261_230);
    let mut random = |low: f64, high: f64| rng.within(low, high);
    let (w, d, h) = (40.0, 30.0, 12.0);
    let (mut fit, mut refused) = (0, 0);
    while fit + refused < 80 {
        let hole = |random: &mut dyn FnMut(f64, f64) -> f64| (random(5.0, 35.0), random(5.0, 25.0), random(1.0, 4.0));
        let (a, b, t) = (hole(&mut random), hole(&mut random), random(0.2, 6.5));
        let between = (a.0 - b.0).hypot(a.1 - b.1) - a.2 - b.2;
        if between < 0.1 {
            continue;
        }
        let from_side = |c: (f64, f64, f64)| c.0.min(w - c.0).min(c.1).min(d - c.1) - c.2;
        let room = between.min(from_side(a)).min(from_side(b)).min(h) - 2.0 * t;
        if room.abs() < 1e-3 {
            continue;
        }
        let circle = |c: (f64, f64, f64)| Profile2::circle(Vec2::new(c.0, c.1), c.2).unwrap();
        let profile = Profile { outer: Profile2::rectangle(0.0, 0.0, w, d).unwrap(), holes: vec![circle(a), circle(b)] };
        let part = build::extrude(&profile, &Frame::WORLD, h, &T).unwrap();
        let section = |t: f64| (w - 2.0 * t) * (d - 2.0 * t) - PI * ((a.2 + t).powi(2) + (b.2 + t).powi(2));
        match shell(&part, &[], t, Wall::Inside, &T) {
            Ok(made) => {
                assert!(room > 0.0, "a wall of {t} does not fit {a:?} {b:?}");
                near(volume(&made), section(0.0) * h - section(t) * (h - 2.0 * t), "plate");
                fit += 1;
            }
            Err(why) => {
                assert!(room < 0.0, "a wall of {t} fits {a:?} {b:?}: {why}");
                refused += 1;
            }
        }
    }
    assert!(fit > 15 && refused > 15, "{fit} and {refused}");
}

/// Parts where only faces that have no edge in common run into each other.
#[test]
fn far_faces_that_would_meet_are_refused() {
    let f = Frame::WORLD;
    let at = |x: f64, y: f64, z: f64| Frame { origin: Vec3::new(x, y, z), ..f };
    let unsupported = |r: Result<Brep, BrepError>, what: &str| match r {
        Err(BrepError::Unsupported(_)) => {}
        other => panic!("{what}: {:?}", other.map(|b| volume(&b))),
    };
    let block = build::cuboid(&f, 40.0, 30.0, 20.0, &T).unwrap();
    // A blind hole whose floor is 3 above the bottom of the block.
    let blind = boolean(&block, &build::cylinder(&at(20.0, 15.0, 3.0), 5.0, 20.0, &T).unwrap(), BooleanOp::Difference, &T).unwrap();
    let floor = level(&blind, &f, 3.0);
    volume(&shell(&blind, &[], 1.4, Wall::Inside, &T).unwrap());
    unsupported(shell(&blind, &[], 1.6, Wall::Inside, &T), "blind hole");
    near(volume(&offset_faces(&blind, &[(floor, -2.0)], &T).unwrap()), 24000.0 - 25.0 * PI * 19.0, "deeper");
    unsupported(offset_faces(&blind, &[(floor, -4.0)], &T), "a hole through the bottom");
    // A ball in the block, which no edge need reach: the top moved down on it, through it and past it.
    let ball = build::sphere(&Frame::new(Vec3::new(20.0, 15.0, 10.0), Vec3::Y, Some(-Vec3::Z)).unwrap(), 4.0, &T).unwrap();
    let hollow = boolean(&block, &ball, BooleanOp::Difference, &T).unwrap();
    let top = level(&hollow, &f, 20.0);
    near(volume(&offset_faces(&hollow, &[(top, -5.9)], &T).unwrap()), 1200.0 * 14.1 - 256.0 / 3.0 * PI, "above the ball");
    for d in [-6.05, -8.0, -10.0, -13.0] {
        unsupported(offset_faces(&hollow, &[(top, d)], &T), &format!("a ball at {d}"));
    }
    assert!(offset_faces(&hollow, &[(top, -15.0)], &T).is_err(), "a ball outside the block");
    // Two pockets from opposite sides, beside each other with 2 between them; both keep clear of the outside.
    let pocket = |x: f64, z: f64| build::cuboid(&at(x, 10.0, z), 5.0, 10.0, 14.0, &T).unwrap();
    let both = boolean(&block, &pocket(13.0, -1.0), BooleanOp::Difference, &T).unwrap();
    let both = boolean(&both, &pocket(20.0, 7.0), BooleanOp::Difference, &T).unwrap();
    volume(&shell(&both, &[], 0.9, Wall::Inside, &T).unwrap());
    unsupported(shell(&both, &[], 1.1, Wall::Inside, &T), "pockets");
    // Two rounded pins on a plate that would grow into each other: tori, whose meeting has no closed form.
    let plate = build::cuboid(&f, 40.0, 30.0, 4.0, &T).unwrap();
    let pin = |x: f64| build::cylinder(&at(x, 15.0, 4.0), 5.0, 10.0, &T).unwrap();
    let pins = boolean(&boolean(&plate, &pin(12.0), BooleanOp::Union, &T).unwrap(), &pin(25.0), BooleanOp::Union, &T).unwrap();
    let tops: Vec<(EdgeId, f64)> = pins
        .edge_ids()
        .filter(|&e| {
            let e = pins.edge(e).unwrap();
            [0.1, 0.5].iter().all(|s| (e.curve.point(e.t0 + (e.t1 - e.t0) * s).z - 14.0).abs() < 1e-6)
        })
        .map(|e| (e, 2.0))
        .collect();
    assert!(tops.len() >= 2);
    let pins = fillet(&pins, &tops, &T).unwrap();
    let bottom = level(&pins, &f, 0.0);
    volume(&shell(&pins, &[bottom], 1.4, Wall::Outside, &T).unwrap());
    unsupported(shell(&pins, &[bottom], 1.6, Wall::Outside, &T), "pins");
}

/// A round that grows until its torus reaches its own axis, and a whole torus that must not.
#[test]
fn rounds_grow_past_their_axis() {
    let pin = build::cylinder(&Frame::WORLD, 5.0, 10.0, &T).unwrap();
    let top: Vec<(EdgeId, f64)> = pin
        .edge_ids()
        .filter(|&e| {
            let e = pin.edge(e).unwrap();
            [0.1, 0.5].iter().all(|s| (e.curve.point(e.t0 + (e.t1 - e.t0) * s).z - 10.0).abs() < 1e-6)
        })
        .map(|e| (e, 2.0))
        .collect();
    let pin = fillet(&pin, &top, &T).unwrap();
    let bottom = level(&pin, &Frame::WORLD, 0.0);
    // A cylinder under a slab with a round rim: discs of radius 3 + sqrt(r² − z²) over the height r.
    let solid = |r: f64| PI * (3.0 + r) * (3.0 + r) * 8.0 + PI * (9.0 * r + 1.5 * PI * r * r + 2.0 / 3.0 * r * r * r);
    for t in [0.9, 1.4, 3.0] {
        let walls = shell(&pin, &[bottom], t, Wall::Outside, &T).unwrap();
        near(volume(&walls), solid(2.0 + t) - solid(2.0), &format!("a wall of {t}"));
    }
    let ring = build::torus(&Frame::WORLD, 5.0, 2.0, &T).unwrap();
    let all = |d: f64| ring.face_ids().map(|f| (f, d)).collect::<Vec<_>>();
    near(volume(&offset_faces(&ring, &all(2.5), &T).unwrap()), 2.0 * PI * PI * 5.0 * 4.5 * 4.5, "a thicker ring");
    for d in [3.0, 3.5, 6.0] {
        assert!(offset_faces(&ring, &all(d), &T).is_err(), "a ring that closes, {d}");
    }
}

fn tetrahedron(p: &[Vec3]) -> Brep {
    let mut b = Brep::new();
    let ids: Vec<_> = p.iter().map(|&p| b.add_vertex(p).unwrap()).collect();
    let mut edges: Vec<((usize, usize), EdgeId)> = Vec::new();
    let mut faces = Vec::new();
    for ring in [[0, 1, 2], [0, 3, 1], [1, 3, 2], [0, 2, 3]] {
        // Every ring runs the other way when the fourth corner is on the other side of the first three.
        let ring = if (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]) > 0.0 { [ring[0], ring[2], ring[1]] } else { ring };
        let mut uses = Vec::new();
        for i in 0..3 {
            let (from, to) = (ring[i], ring[(i + 1) % 3]);
            uses.push(match edges.iter().find(|e| e.0 == (to, from)) {
                Some(e) => (e.1, true),
                None => {
                    let (line, length) = Line::through(p[from], p[to]).unwrap();
                    let e = b.add_edge(Curve::Line(line), 0.0, length, ids[from], ids[to]).unwrap();
                    edges.push(((from, to), e));
                    (e, false)
                }
            });
        }
        let [o, x, y] = ring.map(|i| p[i]);
        let frame = Frame::new(o, (x - o).cross(y - o), Some(x - o)).unwrap();
        let outline = b.add_loop(&uses).unwrap();
        faces.push(b.add_face(Surface::Plane(Plane::new(frame).unwrap()), true, outline, &[]).unwrap());
    }
    let shell = b.add_shell(&faces).unwrap();
    b.add_solid(&[shell]).unwrap();
    b
}

/// A tetrahedron moved in is a smaller one about the centre of its inscribed ball.
#[test]
fn tetrahedra_shrink_and_grow() {
    let mut rng = Rng(77);
    let mut done = 0;
    while done < 60 {
        let mut coordinate = || rng.within(-20.0, 20.0);
        let p: Vec<Vec3> = (0..4).map(|_| Vec3::new(coordinate(), coordinate(), coordinate())).collect();
        let v = (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]).abs() / 6.0;
        let area = |i: usize, j: usize, k: usize| 0.5 * (p[j] - p[i]).cross(p[k] - p[i]).norm();
        let surface = area(0, 1, 2) + area(0, 1, 3) + area(0, 2, 3) + area(1, 2, 3);
        let inscribed = 3.0 * v / surface;
        if inscribed < 1.0 {
            continue;
        }
        let part = tetrahedron(&p);
        for share in [-0.5, 0.05, 0.6, 0.95] {
            let all: Vec<_> = part.face_ids().map(|f| (f, -share * inscribed)).collect();
            let got = volume(&offset_faces(&part, &all, &T).unwrap());
            let want = v * (1.0f64 - share).powi(3);
            assert!((got - want).abs() <= 1e-8 * v, "{got}, want {want}");
        }
        let all: Vec<_> = part.face_ids().map(|f| (f, -1.05 * inscribed)).collect();
        assert!(matches!(offset_faces(&part, &all, &T), Err(BrepError::Unsupported(_))));
        done += 1;
    }
}

#[test]
fn hostile_arguments_are_errors() {
    let f = Frame::WORLD;
    let part = cube(&f);
    let top = level(&part, &f, 20.0);
    for t in [f64::NAN, f64::INFINITY, 0.0, -1.0, 1e-9, 1e12] {
        assert!(shell(&part, &[top], t, Wall::Inside, &T).is_err(), "{t}");
    }
    for d in [f64::NAN, f64::NEG_INFINITY, 1e12, -20.0, -30.0] {
        assert!(offset_faces(&part, &[(top, d)], &T).is_err(), "{d}");
    }
    let bigger = shell(&part, &[], 1.0, Wall::Inside, &T).unwrap();
    let foreign = bigger.face_ids().last().unwrap();
    let every: Vec<FaceId> = part.face_ids().collect();
    for open in [&[top, top][..], &[foreign], &every] {
        assert!(matches!(shell(&part, open, 1.0, Wall::Inside, &T), Err(BrepError::Invalid(_))));
    }
    for moves in [&[][..], &[(top, 1.0), (top, 1.0)], &[(foreign, 1.0)]] {
        assert!(matches!(offset_faces(&part, moves, &T), Err(BrepError::Invalid(_))));
    }
    assert!(matches!(shell(&bigger, &[], 0.1, Wall::Inside, &T), Err(BrepError::Unsupported(_))), "a part with a void");
    assert!(shell(&Brep::new(), &[], 1.0, Wall::Inside, &T).is_err());
    // An opening, or a moved face, that runs on into a round that stays.
    let rounds: Vec<_> = part.edge_ids().map(|e| (e, 3.0)).collect();
    let round = fillet(&part, &rounds, &T).unwrap();
    let top = level(&round, &f, 20.0);
    assert!(matches!(shell(&round, &[top], 1.0, Wall::Inside, &T), Err(BrepError::Unsupported(_))));
    assert!(matches!(offset_faces(&round, &[(top, 1.0)], &T), Err(BrepError::Unsupported(_))));
}

/// The end of a spline prism moves; its side does not yet.
#[test]
fn prisms_of_splines() {
    let points = [(20.0, 0.0), (10.0, 17.0), (-10.0, 17.0), (-20.0, 0.0), (-10.0, -17.0), (10.0, -17.0)];
    let spline = NurbsCurve::through(&points.map(|(x, y)| Vec3::new(x, y, 0.0)), true).unwrap();
    let profile = Profile::new(Profile2 { start: Vec2::new(20.0, 0.0), segs: vec![Seg::Spline(Arc::new(spline))] });
    let part = build::extrude(&profile, &Frame::WORLD, 10.0, &T).unwrap();
    let longer = offset_faces(&part, &[(level(&part, &Frame::WORLD, 10.0), 5.0)], &T).unwrap();
    near(volume(&longer), 1.5 * volume(&part), "longer");
    assert!(matches!(shell(&part, &[], 1.0, Wall::Inside, &T), Err(BrepError::Unsupported(_))));
}
