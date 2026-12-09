// SPDX-License-Identifier: MIT OR Apache-2.0
//! Trimming curves to faces: where a curve enters and leaves, against closed forms.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::build::{cuboid, cylinder, extrude};
use nodalia_brep::curve::{Circle, Curve, Line};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::profile::{Profile, Profile2};
use nodalia_brep::surface::Surface;
use nodalia_brep::topology::{Brep, Chord, FaceId, VertexId};
use nodalia_brep::trim::{Piece, PieceEnd, trim_to_face};
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3};
use std::f64::consts::{FRAC_PI_2, TAU};

const T: Tolerance = Tolerance::DEFAULT;

fn vertex_at(b: &Brep, p: Vec3) -> VertexId {
    b.vertex_ids().find(|v| b.vertex(*v).unwrap().point.distance(p) < 1e-9).unwrap_or_else(|| panic!("no vertex at {p:?}"))
}

/// The one face that has both corners on its outer loop.
fn face_with_corners(b: &Brep, p: Vec3, q: Vec3) -> FaceId {
    let (a, c) = (vertex_at(b, p), vertex_at(b, q));
    let faces: Vec<FaceId> = b
        .face_ids()
        .filter(|f| {
            let outer = b.face(*f).unwrap().outer;
            let ends: Vec<VertexId> = b.loop_(outer).unwrap().coedges.iter().map(|co| b.coedge_end(*co).unwrap()).collect();
            ends.contains(&a) && ends.contains(&c)
        })
        .collect();
    assert_eq!(faces.len(), 1, "the corners should share exactly one face");
    faces[0]
}

fn line(origin: Vec3, dir: Vec3) -> Curve {
    Curve::Line(Line::new(origin, dir).unwrap())
}

fn length(p: &Piece) -> f64 {
    p.t1 - p.t0
}

fn hit(end: PieceEnd) -> nodalia_brep::trim::BoundaryHit {
    match end {
        PieceEnd::Boundary(h) => h,
        PieceEnd::CurveEnd => panic!("expected a boundary crossing"),
    }
}

/// Both ends of every piece sit on the curve and, when they cross, on their edge.
fn assert_ends_on_edges(b: &Brep, curve: &Curve, pieces: &[Piece]) {
    for p in pieces {
        for (t, end) in [(p.t0, p.start), (p.t1, p.end)] {
            if let PieceEnd::Boundary(h) = end {
                let e = b.edge(h.edge).unwrap();
                let on_edge = e.curve.point(h.edge_t);
                assert!(on_edge.distance(h.point) <= 1e-6, "hit point is not on its edge");
                assert!(curve.point(t).distance(h.point) <= 1e-6, "hit point is not on the curve");
                if let Some(v) = h.vertex {
                    assert!(b.vertex(v).unwrap().point.distance(h.point) <= 1e-6);
                }
            }
        }
    }
}

#[test]
fn a_line_across_a_box_top_face_gives_one_piece_between_two_edges() {
    let b = cuboid(&Frame::WORLD, 4.0, 2.0, 1.0, &T).unwrap();
    let top = face_with_corners(&b, Vec3::new(0.0, 0.0, 1.0), Vec3::new(4.0, 2.0, 1.0));
    // A line along Y at x = 1, longer than the face on both sides.
    let c = line(Vec3::new(1.0, -3.0, 1.0), Vec3::Y);
    let pieces = trim_to_face(&b, top, &c, &T).unwrap();
    assert_eq!(pieces.len(), 1);
    let p = &pieces[0];
    assert!((length(p) - 2.0).abs() < 1e-6, "length {}", length(p));
    let (a, z) = (hit(p.start), hit(p.end));
    assert!(a.point.distance(Vec3::new(1.0, 0.0, 1.0)) < 1e-6);
    assert!(z.point.distance(Vec3::new(1.0, 2.0, 1.0)) < 1e-6);
    assert!(a.vertex.is_none() && z.vertex.is_none());
    assert_ends_on_edges(&b, &c, &pieces);
}

#[test]
fn a_diagonal_through_corners_reports_the_vertices() {
    let b = cuboid(&Frame::WORLD, 4.0, 2.0, 1.0, &T).unwrap();
    let top = face_with_corners(&b, Vec3::new(0.0, 0.0, 1.0), Vec3::new(4.0, 2.0, 1.0));
    let c = line(Vec3::new(-2.0, -1.0, 1.0), Vec3::new(2.0, 1.0, 0.0));
    let pieces = trim_to_face(&b, top, &c, &T).unwrap();
    assert_eq!(pieces.len(), 1);
    let (a, z) = (hit(pieces[0].start), hit(pieces[0].end));
    assert_eq!(a.vertex, Some(vertex_at(&b, Vec3::new(0.0, 0.0, 1.0))));
    assert_eq!(z.vertex, Some(vertex_at(&b, Vec3::new(4.0, 2.0, 1.0))));
    assert!((length(&pieces[0]) - (16.0f64 + 4.0).sqrt()).abs() < 1e-6);
}

#[test]
fn a_line_that_misses_the_face_gives_nothing() {
    let b = cuboid(&Frame::WORLD, 4.0, 2.0, 1.0, &T).unwrap();
    let top = face_with_corners(&b, Vec3::new(0.0, 0.0, 1.0), Vec3::new(4.0, 2.0, 1.0));
    let c = line(Vec3::new(7.0, -3.0, 1.0), Vec3::Y);
    assert!(trim_to_face(&b, top, &c, &T).unwrap().is_empty());
}

fn square_top() -> (Brep, FaceId) {
    let b = cuboid(&Frame::WORLD, 4.0, 4.0, 1.0, &T).unwrap();
    let top = face_with_corners(&b, Vec3::new(0.0, 0.0, 1.0), Vec3::new(4.0, 4.0, 1.0));
    (b, top)
}

fn circle_at(center: Vec3, r: f64) -> Curve {
    Curve::Circle(Circle::new(Frame::new(center, Vec3::Z, None).unwrap(), r).unwrap())
}

#[test]
fn a_circle_wholly_inside_a_face_is_one_closed_piece() {
    let (b, top) = square_top();
    let pieces = trim_to_face(&b, top, &circle_at(Vec3::new(2.0, 2.0, 1.0), 1.5), &T).unwrap();
    assert_eq!(pieces.len(), 1);
    assert!(pieces[0].closed);
    assert!((length(&pieces[0]) - TAU).abs() < 1e-9);
}

#[test]
fn a_circle_wholly_outside_a_face_gives_nothing() {
    let (b, top) = square_top();
    assert!(trim_to_face(&b, top, &circle_at(Vec3::new(10.0, 2.0, 1.0), 1.5), &T).unwrap().is_empty());
}

#[test]
fn a_circle_crossing_the_four_sides_gives_four_arcs_of_the_closed_form_span() {
    let (b, top) = square_top();
    // Radius 2.5 about the centre: it crosses each side at +-sqrt(2.5^2 - 2^2) from the side's middle.
    let rho = 2.5f64;
    let c = circle_at(Vec3::new(2.0, 2.0, 1.0), rho);
    let pieces = trim_to_face(&b, top, &c, &T).unwrap();
    assert_eq!(pieces.len(), 4, "{pieces:?}");
    // A circle's parameter is its angle: each inside arc spans a quarter turn minus the two
    // overhangs past a side.
    let arc = FRAC_PI_2 - 2.0 * (2.0 / rho).acos();
    for p in &pieces {
        assert!(!p.closed);
        assert!((length(p) - arc).abs() < 1e-6, "arc {} vs {arc}", length(p));
    }
    assert_ends_on_edges(&b, &c, &pieces);
}

#[test]
fn a_circle_starting_inside_the_face_still_gives_whole_pieces() {
    // The circle's own start is at angle 0, inside the square, so a piece spans the wrap-around.
    let (b, top) = square_top();
    let rho = 2.5f64;
    let c = circle_at(Vec3::new(2.0, 2.0, 1.0), rho);
    let pieces = trim_to_face(&b, top, &c, &T).unwrap();
    let total: f64 = pieces.iter().map(length).sum();
    let arc = FRAC_PI_2 - 2.0 * (2.0 / rho).acos();
    assert!((total - 4.0 * arc).abs() < 1e-5);
    // Radius 2.2 starts the circle on the +x side's inside part too; a different wrap point.
    let c = circle_at(Vec3::new(0.5, 2.0, 1.0), 2.0);
    let pieces = trim_to_face(&b, top, &c, &T).unwrap();
    assert!(!pieces.is_empty());
    for p in &pieces {
        assert!(length(p) > 0.0 && length(p) < TAU);
    }
}

fn lateral_face(b: &Brep) -> FaceId {
    b.face_ids().find(|f| matches!(b.face(*f).unwrap().surface, Surface::Cylinder(_))).expect("a cylinder face")
}

#[test]
fn a_horizontal_circle_around_a_cylinder_is_a_closed_piece() {
    let b = cylinder(&Frame::WORLD, 2.0, 7.0, &T).unwrap();
    let side = lateral_face(&b);
    let pieces = trim_to_face(&b, side, &circle_at(Vec3::new(0.0, 0.0, 3.5), 2.0), &T).unwrap();
    assert_eq!(pieces.len(), 1);
    assert!(pieces[0].closed);
}

#[test]
fn a_tilted_plane_section_of_a_cylinder_crosses_the_seam_and_both_rims() {
    // The ellipse of the plane z = 3.5 + 2.5 x with the cylinder r = 2, h = 7 leaves the lateral
    // face at the rims, where z = 0 (x = -1.4) and z = 7 (x = 1.4): two pieces.
    use nodalia_brep::curve::Ellipse;
    let b = cylinder(&Frame::WORLD, 2.0, 7.0, &T).unwrap();
    let side = lateral_face(&b);
    let slope = 2.5f64;
    let axis = Vec3::new(-slope, 0.0, 1.0);
    let frame = Frame::new(Vec3::new(0.0, 0.0, 3.5), axis, Some(Vec3::new(1.0, 0.0, slope))).unwrap();
    let minor = 2.0;
    let major = 2.0 * (1.0 + slope * slope).sqrt();
    let c = Curve::Ellipse(Ellipse::new(frame, major, minor).unwrap());
    let pieces = trim_to_face(&b, side, &c, &T).unwrap();
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    assert_ends_on_edges(&b, &c, &pieces);
    for p in &pieces {
        for (t, e) in [(p.t0, p.start), (p.t1, p.end)] {
            let h = hit(e);
            let z = c.point(t).z;
            assert!(z.abs() < 1e-6 || (z - 7.0).abs() < 1e-6, "crossing at z = {z}");
            assert!((c.point(t).x.abs() - 1.4).abs() < 1e-6);
            assert!(h.vertex.is_none());
        }
    }
}

#[test]
fn a_hole_cuts_a_line_into_two_pieces() {
    let outer = Profile2::rectangle(0.0, 0.0, 10.0, 10.0).unwrap();
    let holes = vec![Profile2::circle(Vec2::new(5.0, 5.0), 1.0).unwrap()];
    let b = extrude(&Profile { outer, holes }, &Frame::WORLD, 3.0, &T).unwrap();
    let top = face_with_corners(&b, Vec3::new(0.0, 0.0, 3.0), Vec3::new(10.0, 10.0, 3.0));
    let c = line(Vec3::new(5.0, -2.0, 3.0), Vec3::Y);
    let pieces = trim_to_face(&b, top, &c, &T).unwrap();
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    for p in &pieces {
        assert!((length(p) - 4.0).abs() < 1e-6, "length {}", length(p));
    }
    assert_ends_on_edges(&b, &c, &pieces);
    let holes: Vec<_> = pieces.iter().flat_map(|p| [hit(p.start), hit(p.end)]).filter(|h| h.point.y > 3.0 && h.point.y < 7.0).collect();
    assert_eq!(holes.len(), 2, "two crossings on the hole's edge");
}

#[test]
fn hostile_inputs_are_errors_never_panics() {
    let (b, top) = square_top();
    // Off the surface.
    let off = line(Vec3::new(1.0, -3.0, 2.0), Vec3::Y);
    assert!(matches!(trim_to_face(&b, top, &off, &T), Err(BrepError::Invalid(_))));
    // Along an edge.
    let along = line(Vec3::new(-1.0, 0.0, 1.0), Vec3::X);
    assert!(matches!(trim_to_face(&b, top, &along, &T), Err(BrepError::Unsupported(_))));
    // A face that is not there.
    let other = cuboid(&Frame::WORLD, 1.0, 1.0, 1.0, &T).unwrap();
    let missing = b.face_ids().last().unwrap();
    let _ = trim_to_face(&other, missing, &off, &T);
    // Non-finite curve data.
    let nan = Curve::Line(Line { origin: Vec3::new(f64::NAN, 0.0, 1.0), direction: Vec3::Y });
    assert!(trim_to_face(&b, top, &nan, &T).is_err());
}

/// Liang–Barsky: the parameter interval of `o + t d` inside `[0,w] x [0,h]`.
fn clip(o: (f64, f64), d: (f64, f64), w: f64, h: f64) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    for (p, q) in [(-d.0, o.0), (d.0, w - o.0), (-d.1, o.1), (d.1, h - o.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    (t0 < t1 - 1e-9).then_some((t0, t1))
}

#[test]
fn random_lines_on_a_rectangle_match_the_analytic_clip() {
    let b = cuboid(&Frame::WORLD, 6.0, 4.0, 1.0, &T).unwrap();
    let top = face_with_corners(&b, Vec3::new(0.0, 0.0, 1.0), Vec3::new(6.0, 4.0, 1.0));
    let mut s = 0x9E3779B97F4A7C15u64;
    let mut rnd = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut checked = 0;
    for _ in 0..300 {
        let o = (rnd() * 14.0 - 4.0, rnd() * 10.0 - 3.0);
        let ang = rnd() * TAU;
        let d = (ang.cos(), ang.sin());
        let c = line(Vec3::new(o.0, o.1, 1.0), Vec3::new(d.0, d.1, 0.0));
        let Curve::Line(l) = &c else { unreachable!() };
        let expected = clip(o, (l.direction.x, l.direction.y), 6.0, 4.0);
        // A line is unbounded: its natural domain is the window the trimmer samples.
        let got = trim_to_face(&b, top, &c, &T);
        let Ok(pieces) = got else { panic!("line {o:?} {d:?} failed: {:?}", got.err()) };
        match expected {
            None => assert!(pieces.is_empty(), "{o:?} {d:?}: expected no piece, got {pieces:?}"),
            Some((a, z)) => {
                assert_eq!(pieces.len(), 1, "{o:?} {d:?}: {pieces:?}");
                assert!((pieces[0].t0 - a).abs() < 1e-6 && (pieces[0].t1 - z).abs() < 1e-6, "{o:?} {d:?}: {pieces:?} vs {a}..{z}");
                checked += 1;
            }
        }
    }
    assert!(checked > 50, "the sweep should hit the face often enough, {checked}");
}

#[test]
fn a_trimmed_piece_is_exactly_what_split_edge_and_split_face_need() {
    // Imprint by hand: cut the top face of a box along a line, using only what the trimmer returned.
    let before = cuboid(&Frame::WORLD, 4.0, 2.0, 1.0, &T).unwrap();
    let mut b = before.clone();
    let top = face_with_corners(&b, Vec3::new(0.0, 0.0, 1.0), Vec3::new(4.0, 2.0, 1.0));
    let c = line(Vec3::new(1.0, -3.0, 1.0), Vec3::Y);
    let piece = trim_to_face(&b, top, &c, &T).unwrap()[0];
    let mut ends = Vec::new();
    for end in [piece.start, piece.end] {
        let h = hit(end);
        let v = match h.vertex {
            Some(v) => v,
            None => b.split_edge(h.edge, h.edge_t, &T).unwrap().vertex,
        };
        ends.push(v);
    }
    let chord = Chord { curve: c, t0: piece.t0, t1: piece.t1, start: ends[0], end: ends[1] };
    let s = b.split_face(top, &chord, &T).unwrap();
    let report = b.validate(&T);
    assert!(report.is_valid(), "{report}");
    assert_eq!(b.face_count(), before.face_count() + 1);
    let (m, m0) =
        (solid_properties(&b, b.solid_ids().next().unwrap()).unwrap(), solid_properties(&before, before.solid_ids().next().unwrap()).unwrap());
    assert!((m.volume - m0.volume).abs() < 1e-10 * m0.volume);
    assert!((m.area - m0.area).abs() < 1e-10 * m0.area);
    let _ = s;
}
