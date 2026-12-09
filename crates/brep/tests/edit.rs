// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cutting edges and faces and putting them back: counts, validity, mass properties, watertight
//! meshes, exact round trips, refusals that leave the B-rep untouched, and a seeded random sweep.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::build::{cuboid, cylinder, extrude};
use nodalia_brep::curve::{Circle, Curve, Line};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::profile::{Profile, Profile2};
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::{Brep, Chord, EdgeId, FaceId, VertexId};
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3};
use std::f64::consts::{PI, TAU};

const T: Tolerance = Tolerance::DEFAULT;

fn assert_valid(b: &Brep, what: &str) {
    let report = b.validate(&T);
    assert!(report.is_valid(), "{what} should be valid:\n{report}");
}

fn counts(b: &Brep) -> (usize, usize, usize) {
    (b.vertex_count(), b.edge_count(), b.face_count())
}

/// Volume, area and centroid, asserting they equal `before` to rounding.
fn same_mass(b: &Brep, before: &Brep, what: &str) {
    let (m, m0) =
        (solid_properties(b, b.solid_ids().next().unwrap()).unwrap(), solid_properties(before, before.solid_ids().next().unwrap()).unwrap());
    assert!((m.volume - m0.volume).abs() <= 1e-10 * m0.volume, "{what}: volume {} vs {}", m.volume, m0.volume);
    assert!((m.area - m0.area).abs() <= 1e-10 * m0.area, "{what}: area {} vs {}", m.area, m0.area);
    assert!(m.centroid.distance(m0.centroid) <= 1e-9, "{what}: centroid {:?} vs {:?}", m.centroid, m0.centroid);
}

fn watertight(b: &Brep, what: &str) {
    let mesh = tessellate(b, 0.01).unwrap();
    assert!(mesh.check().is_watertight(), "{what}: the mesh is not watertight");
}

fn vertex_at(b: &Brep, p: Vec3) -> VertexId {
    b.vertex_ids().find(|v| b.vertex(*v).unwrap().point.distance(p) < 1e-9).unwrap_or_else(|| panic!("no vertex at {p:?}"))
}

fn line_chord(b: &Brep, a: VertexId, c: VertexId) -> Chord {
    let (line, len) = Line::through(b.vertex(a).unwrap().point, b.vertex(c).unwrap().point).unwrap();
    Chord { curve: Curve::Line(line), t0: 0.0, t1: len, start: a, end: c }
}

fn face_with_corners(b: &Brep, a: VertexId, c: VertexId) -> FaceId {
    let faces: Vec<FaceId> = b
        .face_ids()
        .filter(|f| {
            let outer = b.face(*f).unwrap().outer;
            let ends: Vec<VertexId> = b.loop_(outer).unwrap().coedges.iter().map(|co| b.coedge_end(*co).unwrap()).collect();
            ends.contains(&a) && ends.contains(&c)
        })
        .collect();
    assert_eq!(faces.len(), 1, "the two corners should share exactly one face");
    faces[0]
}

fn midpoint(b: &Brep, e: EdgeId) -> f64 {
    let edge = b.edge(e).unwrap();
    0.5 * (edge.t0 + edge.t1)
}

#[test]
fn splitting_a_box_edge_adds_a_vertex_and_an_edge_and_nothing_else_changes() {
    let before = cuboid(&Frame::WORLD, 2.0, 3.0, 5.0, &T).unwrap();
    for e in before.edge_ids() {
        let mut b = before.clone();
        let s = b.split_edge(e, midpoint(&b, e), &T).unwrap();
        assert_eq!(counts(&b), (9, 13, 6), "edge {}", e.index());
        assert_eq!(s.first, e);
        assert_valid(&b, "split box");
        same_mass(&b, &before, "split box");
        watertight(&b, "split box");
        // Both coedges of the edge got a partner: the faces around it now have five sides.
        let pentagons = b.face_ids().filter(|f| b.loop_(b.face(*f).unwrap().outer).unwrap().coedges.len() == 5).count();
        assert_eq!(pentagons, 2);
        assert_eq!(b.unsplit_edge(s.vertex).unwrap(), before, "edge {}: unsplit gives back the original exactly", e.index());
    }
}

#[test]
fn splitting_the_closed_and_seam_edges_of_a_cylinder() {
    let before = cylinder(&Frame::WORLD, 2.0, 7.0, &T).unwrap();
    assert_eq!(counts(&before), (2, 3, 3));
    for e in before.edge_ids() {
        let mut b = before.clone();
        let s = b.split_edge(e, midpoint(&b, e), &T).unwrap();
        assert_eq!(counts(&b), (3, 4, 3), "edge {}", e.index());
        assert_valid(&b, "split cylinder");
        same_mass(&b, &before, "split cylinder");
        watertight(&b, "split cylinder");
        assert_eq!(b.unsplit_edge(s.vertex).unwrap(), before, "edge {}", e.index());
    }
}

#[test]
fn a_box_face_cut_along_a_diagonal_becomes_two_triangles() {
    let before = cuboid(&Frame::WORLD, 2.0, 3.0, 5.0, &T).unwrap();
    let mut b = before.clone();
    let (p, q) = (vertex_at(&b, Vec3::new(0.0, 0.0, 5.0)), vertex_at(&b, Vec3::new(2.0, 3.0, 5.0)));
    let face = face_with_corners(&b, p, q);
    let chord = line_chord(&b, p, q);
    let s = b.split_face(face, &chord, &T).unwrap();
    assert_eq!(counts(&b), (8, 13, 7));
    assert_valid(&b, "cut box");
    same_mass(&b, &before, "cut box");
    watertight(&b, "cut box");
    for f in [s.kept, s.added] {
        assert_eq!(b.loop_(b.face(f).unwrap().outer).unwrap().coedges.len(), 3, "a triangle");
    }
    // The new edge is used once by each face, in opposite directions.
    let uses = &b.edge_uses()[s.edge.index()];
    assert_eq!(uses.len(), 2);
    assert_ne!(b.coedge(uses[0]).unwrap().reversed, b.coedge(uses[1]).unwrap().reversed);

    let back = b.unsplit_face(s.edge).unwrap();
    assert_eq!(counts(&back), counts(&before));
    assert_valid(&back, "merged box");
    same_mass(&back, &before, "merged box");
}

#[test]
fn a_cylinder_wall_cut_by_a_vertical_line_becomes_two_half_pipes() {
    let (r, h) = (2.0, 7.0);
    let before = cylinder(&Frame::WORLD, r, h, &T).unwrap();
    let mut b = before.clone();
    let circles: Vec<EdgeId> = b.edge_ids().filter(|e| matches!(b.edge(*e).unwrap().curve, Curve::Circle(_))).collect();
    assert_eq!(circles.len(), 2);
    for e in circles {
        b.split_edge(e, PI, &T).unwrap();
    }
    assert_valid(&b, "cylinder with split circles");
    let (low, high) = (vertex_at(&b, Vec3::new(-r, 0.0, 0.0)), vertex_at(&b, Vec3::new(-r, 0.0, h)));
    let wall = face_with_corners(&b, low, high);
    let chord = line_chord(&b, low, high);
    let s = b.split_face(wall, &chord, &T).unwrap();
    assert_eq!(counts(&b), (4, 6, 4));
    assert_valid(&b, "split cylinder wall");
    same_mass(&b, &before, "split cylinder wall");
    watertight(&b, "split cylinder wall");
    let back = b.unsplit_face(s.edge).unwrap();
    assert_valid(&back, "merged cylinder wall");
    same_mass(&back, &before, "merged cylinder wall");
    assert_eq!(counts(&back), (4, 5, 3));
}

#[test]
fn split_and_unsplit_agree_on_a_planar_cut_in_the_middle_of_a_wall() {
    // Split two opposite edges of a box's top face at their midpoints, cut between the midpoints.
    let before = cuboid(&Frame::WORLD, 4.0, 2.0, 1.0, &T).unwrap();
    let mut b = before.clone();
    let find = |b: &Brep, a: Vec3, c: Vec3| -> EdgeId {
        b.edge_ids()
            .find(|e| {
                let x = b.edge(*e).unwrap();
                let (p, q) = (b.vertex(x.start).unwrap().point, b.vertex(x.end).unwrap().point);
                (p.distance(a) < 1e-9 && q.distance(c) < 1e-9) || (p.distance(c) < 1e-9 && q.distance(a) < 1e-9)
            })
            .unwrap()
    };
    let e1 = find(&b, Vec3::new(0.0, 0.0, 1.0), Vec3::new(4.0, 0.0, 1.0));
    let e2 = find(&b, Vec3::new(0.0, 2.0, 1.0), Vec3::new(4.0, 2.0, 1.0));
    let (s1, s2) = (b.split_edge(e1, midpoint(&b, e1), &T).unwrap(), b.split_edge(e2, midpoint(&b, e2), &T).unwrap());
    let top = face_with_corners(&b, s1.vertex, s2.vertex);
    let chord = line_chord(&b, s1.vertex, s2.vertex);
    let s = b.split_face(top, &chord, &T).unwrap();
    assert_valid(&b, "cut top");
    assert_eq!(counts(&b), (10, 15, 7));
    same_mass(&b, &before, "cut top");
    watertight(&b, "cut top");
    // Undo in reverse order.
    let b = b.unsplit_face(s.edge).unwrap();
    let b = b.unsplit_edge(vertex_at(&b, Vec3::new(2.0, 2.0, 1.0))).unwrap();
    let b = b.unsplit_edge(vertex_at(&b, Vec3::new(2.0, 0.0, 1.0))).unwrap();
    assert_valid(&b, "restored");
    assert_eq!(counts(&b), counts(&before));
    same_mass(&b, &before, "restored");
}

#[test]
fn refusals_leave_the_brep_exactly_as_it_was() {
    let before = cuboid(&Frame::WORLD, 2.0, 3.0, 5.0, &T).unwrap();
    let mut b = before.clone();
    let e = b.edge_ids().next().unwrap();
    let (t0, t1) = (b.edge(e).unwrap().t0, b.edge(e).unwrap().t1);
    for t in [f64::NAN, f64::INFINITY, t0, t1, t0 - 1.0, t1 + 1.0, t0 + 1e-9, t1 - 1e-9] {
        assert!(b.split_edge(e, t, &T).is_err(), "t = {t}");
    }
    // An id that exists only in a bigger B-rep is refused, not indexed.
    let foreign = before.clone().split_edge(e, midpoint(&before, e), &T).unwrap().second;
    assert!(b.split_edge(foreign, 0.5, &T).is_err());
    assert_eq!(b, before);

    let (p, q) = (vertex_at(&b, Vec3::new(0.0, 0.0, 5.0)), vertex_at(&b, Vec3::new(2.0, 3.0, 5.0)));
    let top = face_with_corners(&b, p, q);
    let good = line_chord(&b, p, q);
    let mut bad = vec![
        Chord { t0: 1.0, t1: 0.5, ..good.clone() },
        Chord { t0: f64::NAN, ..good.clone() },
        Chord { end: p, ..good.clone() },
        Chord { t1: good.t1 * 0.5, ..good.clone() },
    ];
    // A chord through a vertex that is not on this face.
    let below = vertex_at(&b, Vec3::new(0.0, 0.0, 0.0));
    bad.push(line_chord(&b, p, below));
    for (i, c) in bad.iter().enumerate() {
        assert!(b.split_face(top, c, &T).is_err(), "bad chord {i}");
    }
    // A chord along an existing edge of the face runs along the boundary.
    let corner = vertex_at(&b, Vec3::new(2.0, 0.0, 5.0));
    let along = line_chord(&b, p, corner);
    assert!(b.split_face(top, &along, &T).is_err());
    assert_eq!(b, before);
    assert!(b.unsplit_edge(p).is_err(), "a box corner is used by three edges");
    let any_edge = b.edge_ids().next().unwrap();
    assert!(b.unsplit_face(any_edge).is_err(), "the two faces at a box edge are on different planes");
}

#[test]
fn a_chord_that_leaves_a_concave_face_is_refused() {
    // An L: the diagonal between the two outer tips of the arms crosses the notch.
    let l = Profile2::polygon(&[
        Vec2::new(0.0, 0.0),
        Vec2::new(4.0, 0.0),
        Vec2::new(4.0, 1.0),
        Vec2::new(1.0, 1.0),
        Vec2::new(1.0, 4.0),
        Vec2::new(0.0, 4.0),
    ])
    .unwrap();
    let before = extrude(&Profile::new(l), &Frame::WORLD, 2.0, &T).unwrap();
    let mut b = before.clone();
    let (tip_a, tip_b) = (vertex_at(&b, Vec3::new(4.0, 1.0, 2.0)), vertex_at(&b, Vec3::new(1.0, 4.0, 2.0)));
    let top = face_with_corners(&b, tip_a, tip_b);
    let err = b.split_face(top, &line_chord(&b, tip_a, tip_b), &T).unwrap_err();
    assert!(matches!(err, BrepError::Invalid(_)), "{err}");
    assert_eq!(b, before);
    // The chord from the inner corner to the far corner stays inside, and is accepted.
    let (inner, far) = (vertex_at(&b, Vec3::new(1.0, 1.0, 2.0)), vertex_at(&b, Vec3::new(0.0, 0.0, 2.0)));
    b.split_face(face_with_corners(&b, inner, far), &line_chord(&b, inner, far), &T).unwrap();
    assert_valid(&b, "L cut inside");
    same_mass(&b, &before, "L cut inside");
}

fn plate(holes: &[(f64, f64, f64)]) -> Brep {
    let outer = Profile2::rectangle(0.0, 0.0, 10.0, 10.0).unwrap();
    let holes = holes.iter().map(|&(x, y, r)| Profile2::circle(Vec2::new(x, y), r).unwrap()).collect();
    extrude(&Profile { outer, holes }, &Frame::WORLD, 3.0, &T).unwrap()
}

fn top_face_and_corners(b: &Brep) -> (FaceId, VertexId, VertexId) {
    let (p, q) = (vertex_at(b, Vec3::new(0.0, 0.0, 3.0)), vertex_at(b, Vec3::new(10.0, 10.0, 3.0)));
    (face_with_corners(b, p, q), p, q)
}

#[test]
fn a_chord_splits_a_plate_and_hands_each_hole_to_its_side() {
    let before = plate(&[(2.0, 7.0, 1.5), (8.0, 3.0, 1.0)]);
    assert_valid(&before, "plate");
    let mut b = before.clone();
    let (top, p, q) = top_face_and_corners(&b);
    assert_eq!(b.face(top).unwrap().inner.len(), 2);
    let s = b.split_face(top, &line_chord(&b, p, q), &T).unwrap();
    assert_valid(&b, "cut plate");
    same_mass(&b, &before, "cut plate");
    watertight(&b, "cut plate");
    let (kept, added) = (b.face(s.kept).unwrap(), b.face(s.added).unwrap());
    assert_eq!((kept.inner.len(), added.inner.len()), (1, 1), "one hole on each side of the diagonal");
    let back = b.unsplit_face(s.edge).unwrap();
    assert_valid(&back, "merged plate");
    same_mass(&back, &before, "merged plate");
    assert_eq!(back.face(top).unwrap().inner.len(), 2);

    // Both holes on one side: the other face has none.
    let before = plate(&[(2.0, 7.0, 1.5), (3.5, 8.5, 0.5)]);
    let mut b = before.clone();
    let (top, p, q) = top_face_and_corners(&b);
    let s = b.split_face(top, &line_chord(&b, p, q), &T).unwrap();
    assert_valid(&b, "cut plate with both holes on one side");
    let sides = [b.face(s.kept).unwrap().inner.len(), b.face(s.added).unwrap().inner.len()];
    assert!(sides == [2, 0] || sides == [0, 2], "{sides:?}");
    same_mass(&b, &before, "cut plate with both holes on one side");
}

#[test]
fn a_chord_through_a_hole_is_refused_and_a_closed_chord_is_unsupported() {
    let before = plate(&[(5.0, 5.0, 1.0)]);
    let mut b = before.clone();
    let (top, p, q) = top_face_and_corners(&b);
    let err = b.split_face(top, &line_chord(&b, p, q), &T).unwrap_err();
    assert!(matches!(err, BrepError::Invalid(_)), "{err}");
    assert_eq!(b, before);

    let mut cube = cuboid(&Frame::WORLD, 2.0, 2.0, 2.0, &T).unwrap();
    let v = vertex_at(&cube, Vec3::new(0.0, 0.0, 2.0));
    let top = cube
        .face_ids()
        .find(|f| cube.loop_(cube.face(*f).unwrap().outer).unwrap().coedges.iter().any(|c| cube.coedge_end(*c).unwrap() == v))
        .unwrap();
    let circle = Circle::new(Frame::WORLD, 0.5).unwrap();
    let closed = Chord { curve: Curve::Circle(circle), t0: 0.0, t1: TAU, start: v, end: v };
    assert!(matches!(cube.split_face(top, &closed, &T), Err(BrepError::Unsupported(_))));
}

/// A deterministic generator for the sweep below (xorshift64*).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn random_edge_splits_stay_valid_and_unwind_to_the_original() {
    let solids = vec![
        ("box", cuboid(&Frame::WORLD, 3.0, 4.0, 5.0, &T).unwrap()),
        ("cylinder", cylinder(&Frame::WORLD, 2.0, 6.0, &T).unwrap()),
        (
            "slot",
            extrude(
                &Profile::new(
                    Profile2::polygon(&[
                        Vec2::new(0.0, 0.0),
                        Vec2::new(5.0, 0.0),
                        Vec2::new(5.0, 2.0),
                        Vec2::new(2.0, 2.0),
                        Vec2::new(2.0, 5.0),
                        Vec2::new(0.0, 5.0),
                    ])
                    .unwrap(),
                ),
                &Frame::WORLD,
                1.5,
                &T,
            )
            .unwrap(),
        ),
    ];
    for (name, original) in solids {
        for seed in 1..=6u64 {
            let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0xD1B5_4A32_D192_ED03));
            let mut b = original.clone();
            let mut made = Vec::new();
            for _ in 0..24 {
                let edges: Vec<EdgeId> = b.edge_ids().collect();
                let e = edges[(rng.next() * edges.len() as f64) as usize % edges.len()];
                let edge = b.edge(e).unwrap();
                let t = edge.t0 + (edge.t1 - edge.t0) * (0.2 + 0.6 * rng.next());
                let s = b.split_edge(e, t, &T).unwrap();
                made.push(s.vertex);
            }
            assert_valid(&b, name);
            same_mass(&b, &original, name);
            watertight(&b, name);
            for v in made.into_iter().rev() {
                b = b.unsplit_edge(v).unwrap();
            }
            assert_eq!(b, original, "{name} seed {seed}: unwinding all splits restores the original exactly");
        }
    }
}

#[test]
fn hostile_chords_between_any_two_vertices_are_refused_or_leave_a_valid_solid() {
    let solids = vec![
        ("box", cuboid(&Frame::WORLD, 3.0, 4.0, 5.0, &T).unwrap()),
        ("cylinder", cylinder(&Frame::WORLD, 2.0, 6.0, &T).unwrap()),
        (
            "slot",
            extrude(
                &Profile::new(
                    Profile2::polygon(&[
                        Vec2::new(0.0, 0.0),
                        Vec2::new(5.0, 0.0),
                        Vec2::new(5.0, 2.0),
                        Vec2::new(2.0, 2.0),
                        Vec2::new(2.0, 5.0),
                        Vec2::new(0.0, 5.0),
                    ])
                    .unwrap(),
                ),
                &Frame::WORLD,
                1.5,
                &T,
            )
            .unwrap(),
        ),
    ];
    let (mut accepted, mut refused) = (0, 0);
    for (name, original) in solids {
        // Give the cylinder and the box a few more corners to choose from.
        let mut base = original.clone();
        for e in original.edge_ids().collect::<Vec<_>>() {
            base.split_edge(e, midpoint(&base, e), &T).unwrap();
        }
        let verts: Vec<VertexId> = base.vertex_ids().collect();
        for &a in &verts {
            for &c in &verts {
                if a == c {
                    continue;
                }
                let chord = line_chord(&base, a, c);
                for f in base.face_ids().collect::<Vec<_>>() {
                    let mut b = base.clone();
                    match b.split_face(f, &chord, &T) {
                        Ok(s) => {
                            accepted += 1;
                            assert_valid(&b, name);
                            same_mass(&b, &base, name);
                            assert_valid(&b.unsplit_face(s.edge).unwrap(), name);
                        }
                        Err(_) => {
                            refused += 1;
                            assert_eq!(b, base, "{name}: a refused cut must change nothing");
                        }
                    }
                }
            }
        }
    }
    assert!(accepted > 20 && refused > 20, "the sweep should exercise both outcomes ({accepted} accepted, {refused} refused)");
}
