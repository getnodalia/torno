// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids moved and mirrored, and patterns of them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/solids.rs"]
mod solids;

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::mass::{MassProperties, solid_properties};
use nodalia_brep::math::Mat3;
use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::pattern::{MAX_COPIES, Row, apply, circular, copies, rectangular};
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::Brep;
use nodalia_brep::{BrepError, Frame, Transform, Vec2, Vec3, build};
use solids::{Rng, T};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn props(b: &Brep) -> MassProperties {
    solid_properties(b, b.solid_ids().next().unwrap()).unwrap()
}

fn volume(b: &Brep) -> f64 {
    b.solid_ids().map(|s| solid_properties(b, s).unwrap().volume).sum()
}

/// A closed spline without a symmetry.
fn blob() -> Profile {
    let points = [(9.0, 0.5), (5.0, 7.0), (-4.0, 5.0), (-8.0, -1.0), (-2.0, -6.0), (6.0, -5.0)];
    let spline = NurbsCurve::through(&points.map(|(x, y)| Vec3::new(x, y, 0.0)), true).unwrap();
    Profile::new(Profile2 { start: Vec2::new(9.0, 0.5), segs: vec![Seg::Spline(Arc::new(spline))] })
}

/// One solid for every kind of surface and curve.
fn zoo(f: &Frame) -> Vec<(&'static str, Brep)> {
    let at = |x: f64, y: f64, z: f64| Frame { origin: f.to_world(Vec3::new(x, y, z)), ..*f };
    let slant = Frame::new(f.to_world(Vec3::new(1.0, 0.0, -20.0)), f.z + f.x * 0.4 + f.y * 0.2, None).unwrap();
    let block = build::cuboid(f, 12.0, 9.0, 7.0, &T).unwrap();
    let cut = |a: &Brep, b: &Brep| boolean(a, b, BooleanOp::Difference, &T).unwrap();
    let pipe = build::cylinder(&at(0.0, 0.0, -15.0), 6.0, 30.0, &T).unwrap();
    let across = Frame::new(f.to_world(Vec3::new(-20.0, 1.0, 0.5)), f.x, None).unwrap();
    let from = Vec2::new(8.0, 0.0);
    let side = Seg::bezier(from, &[Vec2::new(12.0, 3.0), Vec2::new(4.0, 6.0), Vec2::new(6.0, 9.0)]).unwrap();
    let line = |x: f64, y: f64| Seg::Line { to: Vec2::new(x, y) };
    let vase = Profile2 { start: from, segs: vec![side, line(3.0, 9.0), line(3.0, 0.0), line(8.0, 0.0)] };
    let square = Profile2::polygon(&[Vec2::new(-9.0, -7.0), Vec2::new(8.0, -9.0), Vec2::new(9.0, 8.0), Vec2::new(-8.0, 9.0)]).unwrap();
    let twisted = Profile2::polygon(&[Vec2::new(-1.0, -5.0), Vec2::new(5.0, -1.0), Vec2::new(1.0, 5.0), Vec2::new(-5.0, 1.0)]).unwrap();
    vec![
        ("cylinder", build::cylinder(f, 5.0, 9.0, &T).unwrap()),
        ("cone", build::cone(f, 5.0, 2.0, 9.0, &T).unwrap()),
        ("cone upside down", build::cone(f, 0.0, 4.0, 9.0, &T).unwrap()),
        ("sphere", build::sphere(f, 5.0, &T).unwrap()),
        ("torus", build::torus(f, 9.0, 2.0, &T).unwrap()),
        ("ellipses", cut(&pipe, &build::cuboid(&slant, 30.0, 30.0, 12.0, &T).unwrap())),
        ("quartic", cut(&pipe, &build::cylinder(&across, 3.0, 40.0, &T).unwrap())),
        ("block with a corner hole", cut(&block, &build::cylinder(&at(3.0, 3.0, -1.0), 1.5, 9.0, &T).unwrap())),
        ("extruded spline", build::extrude(&blob(), f, 6.0, &T).unwrap()),
        ("revolved spline", build::revolve_by(&Profile::new(vase), f, 2.5, &T).unwrap()),
        ("ruled", build::loft(&[(0.0, square), (11.0, twisted)], f, &T).unwrap()),
        ("hollow", cut(&block, &build::sphere(&at(6.0, 4.0, 3.5), 2.0, &T).unwrap())),
    ]
}

#[test]
fn moved_and_mirrored_solids_are_valid_and_have_the_moved_properties() {
    let mut rng = Rng(0x6d6f_7665);
    for round in 0..3 {
        let frame = if round == 0 { Frame::WORLD } else { rng.frame() };
        for (what, solid) in zoo(&frame) {
            let p = props(&solid);
            let turn = Transform::rotation(rng.frame().origin, rng.direction(), rng.within(-3.0, 3.0)).unwrap();
            let mirror = Transform::mirror(rng.frame().origin, rng.direction()).unwrap();
            for by in [turn, mirror, mirror.after(&turn), turn.after(&mirror)] {
                let moved = solid.moved(&by).unwrap();
                let report = moved.validate(&T);
                assert!(report.is_valid(), "{what}: {report}");
                assert!(tessellate(&moved, 0.02).unwrap().check().is_watertight(), "{what}");
                let q = props(&moved);
                assert!((q.volume / p.volume - 1.0).abs() < 1e-10, "{what}: {} for {}", q.volume, p.volume);
                assert!((q.area / p.area - 1.0).abs() < 1e-10, "{what}: {} for {}", q.area, p.area);
                assert!(q.centroid.distance(by.point(p.centroid)) < 1e-8, "{what}: centroid");
                // Edge by edge the same curve with the same parameters.
                for (a, b) in solid.edge_ids().zip(moved.edge_ids()) {
                    let (a, b) = (solid.edge(a).unwrap(), moved.edge(b).unwrap());
                    for t in [a.t0, 0.4 * a.t0 + 0.6 * a.t1, a.t1] {
                        assert!(by.point(a.curve.point(t)).distance(b.curve.point(t)) < 1e-9, "{what}: edge");
                    }
                }
                // Face by face the outward normal goes with it.
                for (a, b) in solid.face_ids().zip(moved.face_ids()) {
                    let (a, b) = (solid.face(a).unwrap(), moved.face(b).unwrap());
                    let first = solid.coedge(solid.loop_(a.outer).unwrap().coedges[0]).unwrap().edge;
                    let e = solid.edge(first).unwrap();
                    let on = e.curve.point(0.5 * (e.t0 + e.t1));
                    let out = |f: &nodalia_brep::topology::Face, p: Vec3| {
                        let uv = f.surface.closest_point(p).unwrap().uv;
                        f.surface.normal(uv.x, uv.y).map(|n| if f.same_sense { n } else { -n })
                    };
                    if let (Some(n), Some(m)) = (out(a, on), out(b, by.point(on))) {
                        assert!(by.vector(n).distance(m) < 1e-7, "{what}: normal {n:?} became {m:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn mirrored_solids_are_operands_of_booleans() {
    let mut rng = Rng(0x6d69_7272);
    // Torus, revolved spline and ruled faces are no operands of a boolean, mirrored or not.
    for what in ["cylinder", "cone", "sphere", "ellipses", "quartic", "block with a corner hole", "extruded spline", "hollow"] {
        let frame = rng.frame();
        let solid = zoo(&frame).into_iter().find(|(w, _)| *w == what).unwrap().1;
        let mirror = Transform::mirror(frame.origin, frame.y).unwrap();
        let image = solid.moved(&mirror).unwrap();
        // In half and in the mirror's plane: what is common to a solid and a block on one side is common to the images.
        let block = build::cuboid(&Frame { origin: frame.to_world(Vec3::new(-30.0, 0.0, -30.0)), ..frame }, 60.0, 30.0, 60.0, &T).unwrap();
        let there = block.moved(&mirror).unwrap();
        for op in [BooleanOp::Intersection, BooleanOp::Union] {
            let (a, b) = (boolean(&solid, &block, op, &T).unwrap(), boolean(&image, &there, op, &T).unwrap());
            assert!((volume(&a) / volume(&b) - 1.0).abs() < 1e-9, "{what}: {op:?}: {} and {}", volume(&a), volume(&b));
            assert_eq!(a.face_count(), b.face_count(), "{what}: {op:?}");
        }
    }
}

#[test]
fn a_mirror_twice_and_a_motion_there_and_back_are_nothing() {
    let mirror = Transform::mirror(Vec3::new(3.0, -2.0, 7.0), Vec3::new(1.0, 2.0, -2.0)).unwrap();
    assert!(mirror.reverses_orientation() && mirror.is_isometry());
    // A point in the plane stays, one off it goes to the other side.
    let (on, n) = (Vec3::new(3.0, -2.0, 7.0), Vec3::new(1.0, 2.0, -2.0) / 3.0);
    assert!(mirror.point(on).distance(on) < 1e-14);
    assert!(mirror.point(on + n * 5.0).distance(on - n * 5.0) < 1e-14);
    let block = build::cuboid(&Frame::WORLD, 3.0, 4.0, 5.0, &T).unwrap();
    let back = block.moved(&mirror).unwrap().moved(&mirror).unwrap();
    for (a, b) in block.vertex_ids().zip(back.vertex_ids()) {
        assert!(block.vertex(a).unwrap().point.distance(back.vertex(b).unwrap().point) < 1e-13);
    }
    assert_eq!(block.moved(&Transform::IDENTITY).unwrap(), block);
}

#[test]
fn what_is_no_motion_is_refused() {
    let block = build::cuboid(&Frame::WORLD, 3.0, 4.0, 5.0, &T).unwrap();
    let skew = Transform { linear: Mat3 { m: [[1.0, 0.1, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] }, translation: Vec3::ZERO };
    let lost = Transform::translation(Vec3::new(f64::NAN, 0.0, 0.0));
    let nan = Transform { linear: Mat3 { m: [[f64::NAN; 3]; 3] }, translation: Vec3::ZERO };
    for by in [Transform::uniform_scale(2.0).unwrap(), Transform::uniform_scale(1.0 + 1e-9).unwrap(), skew, lost, nan] {
        assert!(matches!(block.moved(&by), Err(BrepError::Invalid(_))), "{by:?}");
    }
    assert!(block.moved(&Transform::translation(Vec3::X * 1e300)).is_err());
    assert!(Transform::mirror(Vec3::ZERO, Vec3::ZERO).is_err());
    assert!(Transform::mirror(Vec3::X * f64::INFINITY, Vec3::X).is_err());
}

#[test]
fn places_of_patterns() {
    let row = |direction, count, spacing| Row { direction, count, spacing };
    let grid = rectangular(row(Vec3::X * 5.0, 3, 20.0), Some(row(Vec3::Y, 2, -7.0))).unwrap();
    let at: Vec<Vec3> = grid.iter().map(|t| t.point(Vec3::ZERO)).collect();
    let want = [(0.0, 0.0), (20.0, 0.0), (40.0, 0.0), (0.0, -7.0), (20.0, -7.0), (40.0, -7.0)];
    assert_eq!(at, want.map(|(x, y)| Vec3::new(x, y, 0.0)));

    // A whole turn does not come back to the first; a part of one ends on its angle.
    let end = |angle: f64, count: usize| {
        let places = circular(Vec3::new(1.0, 0.0, 0.0), Vec3::Z, count, angle).unwrap();
        assert_eq!((places.len(), places[0]), (count, Transform::IDENTITY));
        places[count - 1].point(Vec3::new(2.0, 0.0, 3.0))
    };
    assert!(end(TAU, 4).distance(Vec3::new(1.0, -1.0, 3.0)) < 1e-14);
    assert!(end(-TAU, 4).distance(Vec3::new(1.0, 1.0, 3.0)) < 1e-14);
    assert!(end(PI, 4).distance(Vec3::new(0.0, 0.0, 3.0)) < 1e-14);
    assert!(end(0.0, 1).distance(Vec3::new(2.0, 0.0, 3.0)) < 1e-14);
}

#[test]
fn hostile_patterns_are_refused() {
    let row = |direction, count, spacing| Row { direction, count, spacing };
    for (first, second) in [
        (row(Vec3::X, 0, 1.0), None),
        (row(Vec3::X, MAX_COPIES + 1, 1.0), None),
        (row(Vec3::X, 2, 1.0), Some(row(Vec3::Y, usize::MAX, 1.0))),
        (row(Vec3::X, 2, 1.0), Some(row(Vec3::Y, 0, 1.0))),
        (row(Vec3::ZERO, 2, 1.0), None),
        (row(Vec3::X, 2, 0.0), None),
        (row(Vec3::X, 2, f64::NAN), None),
        (row(Vec3::X * f64::INFINITY, 2, 1.0), None),
        (row(Vec3::X, 2, 1.0), Some(row(-Vec3::X, 2, 1.0))),
    ] {
        assert!(rectangular(first, second).is_err(), "{first:?} {second:?}");
    }
    for (axis, count, angle) in
        [(Vec3::Z, 0, TAU), (Vec3::Z, MAX_COPIES + 1, TAU), (Vec3::ZERO, 3, TAU), (Vec3::Z, 3, 7.0), (Vec3::Z, 3, 0.0), (Vec3::Z, 3, f64::NAN)]
    {
        assert!(circular(Vec3::ZERO, axis, count, angle).is_err(), "{axis:?} {count} {angle}");
    }
    let block = build::cuboid(&Frame::WORLD, 3.0, 4.0, 5.0, &T).unwrap();
    assert!(copies(&block, &[]).is_err());
    assert!(apply(&block, &block, BooleanOp::Union, &[], &T).is_err());
}

#[test]
fn copies_of_a_tool_may_overlap_and_touch() {
    // Teeth 3 wide every 2 (overlapping), every 3 (touching) and every 4 (apart) in a bar.
    let bar = build::cuboid(&Frame::WORLD, 40.0, 5.0, 5.0, &T).unwrap();
    let at = |x: f64, z: f64| Frame { origin: Vec3::new(x, -1.0, z), ..Frame::WORLD };
    let tool = build::cuboid(&at(5.0, 3.0), 3.0, 7.0, 9.0, &T).unwrap();
    let boss = build::cuboid(&Frame { origin: Vec3::new(5.0, 0.0, 5.0), ..Frame::WORLD }, 3.0, 5.0, 2.0, &T).unwrap();
    for (spacing, wide, slots) in [(2.0, 11.0, 1), (3.0, 15.0, 1), (4.0, 15.0, 5)] {
        let places = rectangular(Row { direction: Vec3::X, count: 5, spacing }, None).unwrap();
        for (tool, op, sign) in [(&tool, BooleanOp::Difference, -1.0), (&boss, BooleanOp::Union, 1.0)] {
            let part = apply(&bar, tool, op, &places, &T).unwrap();
            assert!((volume(&part) - (1000.0 + sign * wide * 10.0)).abs() < 1e-8, "{spacing} {op:?}: {}", volume(&part));
            // Each tooth or slot adds two walls and one floor and cuts the face it stands on once more.
            assert_eq!(part.face_count(), 6 + 4 * slots, "{spacing} {op:?}");
        }
    }
}
