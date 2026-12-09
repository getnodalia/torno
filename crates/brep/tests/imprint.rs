// SPDX-License-Identifier: MIT OR Apache-2.0
//! Imprinting curves on faces: counts, validity, mass, watertightness, shared vertices between
//! neighbouring faces, and refusals that leave the B-rep untouched.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::build::{cuboid, cylinder, extrude};
use nodalia_brep::curve::{Circle, Curve};
use nodalia_brep::intersect::{SurfaceIntersection, intersect};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::profile::{Profile, Profile2};
use nodalia_brep::surface::{Plane, Surface};
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::{Brep, FaceId};
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3};

const T: Tolerance = Tolerance::DEFAULT;

fn assert_valid(b: &Brep, what: &str) {
    let report = b.validate(&T);
    assert!(report.is_valid(), "{what} should be valid:\n{report}");
}

fn assert_same_mass(b: &Brep, before: &Brep, what: &str) {
    let (m, m0) =
        (solid_properties(b, b.solid_ids().next().unwrap()).unwrap(), solid_properties(before, before.solid_ids().next().unwrap()).unwrap());
    assert!((m.volume - m0.volume).abs() <= 1e-10 * m0.volume, "{what}: volume {} vs {}", m.volume, m0.volume);
    assert!((m.area - m0.area).abs() <= 1e-10 * m0.area, "{what}: area {} vs {}", m.area, m0.area);
    assert!(m.centroid.distance(m0.centroid) <= 1e-9, "{what}: centroid");
    assert!(tessellate(b, 0.01).unwrap().check().is_watertight(), "{what}: the mesh is not watertight");
}

fn plane(origin: Vec3, normal: Vec3, x_hint: Option<Vec3>) -> Surface {
    Surface::Plane(Plane::new(Frame::new(origin, normal, x_hint).unwrap()).unwrap())
}

/// Imprint the section of `cutter` on every face that has one curve with it. Returns how many
/// faces were cut.
fn imprint_section(b: &mut Brep, cutter: &Surface) -> usize {
    let faces: Vec<FaceId> = b.face_ids().collect();
    let mut cut = 0;
    for f in faces {
        let surface = b.face(f).unwrap().surface.clone();
        let SurfaceIntersection::Branches(branches) = intersect(&surface, cutter, &T).unwrap() else { continue };
        assert_eq!(branches.len(), 1, "these tests use one branch per face");
        let before = b.face_count();
        match b.imprint_curve(f, &branches[0].curve, &T) {
            Ok(r) => {
                assert_eq!(b.face_count() - before, r.faces.len() - 1);
                cut += usize::from(r.faces.len() > 1);
            }
            Err(e) => panic!("imprint on face {f:?} failed: {e}"),
        }
        assert_valid(b, "after one face");
    }
    cut
}

#[test]
fn a_plane_through_a_box_cuts_four_faces_and_shares_the_new_vertices() {
    let before = cuboid(&Frame::WORLD, 4.0, 2.0, 1.0, &T).unwrap();
    let mut b = before.clone();
    // x = 1: the two ends (x = 0 and x = 4) are parallel and untouched.
    let cut = imprint_section(&mut b, &plane(Vec3::new(1.0, 0.0, 0.0), Vec3::X, None));
    assert_eq!(cut, 4);
    assert_eq!(b.face_count(), before.face_count() + 4);
    // Four new vertices on the four long edges, none duplicated by the second pass over a shared edge.
    assert_eq!(b.vertex_count(), before.vertex_count() + 4);
    assert_valid(&b, "cut box");
    assert_same_mass(&b, &before, "cut box");
}

#[test]
fn a_tilted_plane_through_a_cylinder_cuts_the_side_and_both_caps() {
    let before = cylinder(&Frame::WORLD, 2.0, 7.0, &T).unwrap();
    let mut b = before.clone();
    let cutter = plane(Vec3::new(0.0, 0.0, 3.5), Vec3::new(-2.5, 0.0, 1.0), Some(Vec3::Y));
    let cut = imprint_section(&mut b, &cutter);
    assert_eq!(cut, 3, "the side and both caps");
    // The side face is cut twice (two chords) and each cap once.
    assert_eq!(b.face_count(), before.face_count() + 4);
    assert_valid(&b, "cut cylinder");
    assert_same_mass(&b, &before, "cut cylinder");
}

#[test]
fn a_plane_through_a_plate_with_a_hole_is_refused_where_the_curve_meets_the_hole() {
    // The plane x = 5 crosses the top face through the hole: its pieces end on the hole's edge,
    // which needs a bridge between loops. The refusal must leave the B-rep identical.
    let outer = Profile2::rectangle(0.0, 0.0, 10.0, 10.0).unwrap();
    let holes = vec![Profile2::circle(Vec2::new(5.0, 5.0), 1.0).unwrap()];
    let mut b = extrude(&Profile { outer, holes }, &Frame::WORLD, 3.0, &T).unwrap();
    let snapshot = b.clone();
    let top = b
        .face_ids()
        .find(|f| b.face(*f).unwrap().inner.len() == 1 && matches!(&b.face(*f).unwrap().surface, Surface::Plane(p) if p.frame.origin.z > 1.0))
        .unwrap();
    let cutter = plane(Vec3::new(5.0, 0.0, 0.0), Vec3::X, None);
    let SurfaceIntersection::Branches(br) = intersect(&b.face(top).unwrap().surface, &cutter, &T).unwrap() else { panic!() };
    let err = b.imprint_curve(top, &br[0].curve, &T).unwrap_err();
    assert!(matches!(err, BrepError::Unsupported(_) | BrepError::Topology(_) | BrepError::Invalid(_)), "{err}");
    assert_eq!(b, snapshot, "a refused imprint changes nothing");
}

#[test]
fn a_closed_curve_inside_a_face_is_refused_and_changes_nothing() {
    let mut b = cuboid(&Frame::WORLD, 4.0, 4.0, 1.0, &T).unwrap();
    let snapshot = b.clone();
    let top = b.face_ids().find(|f| matches!(&b.face(*f).unwrap().surface, Surface::Plane(p) if p.frame.origin.z > 0.5)).unwrap();
    let c = Curve::Circle(Circle::new(Frame::new(Vec3::new(2.0, 2.0, 1.0), Vec3::Z, None).unwrap(), 1.0).unwrap());
    assert!(matches!(b.imprint_curve(top, &c, &T), Err(BrepError::Unsupported(_))));
    assert_eq!(b, snapshot);
}

#[test]
fn a_curve_that_misses_the_face_imprints_nothing() {
    let mut b = cuboid(&Frame::WORLD, 4.0, 4.0, 1.0, &T).unwrap();
    let snapshot = b.clone();
    let top = b.face_ids().find(|f| matches!(&b.face(*f).unwrap().surface, Surface::Plane(p) if p.frame.origin.z > 0.5)).unwrap();
    let c = Curve::Circle(Circle::new(Frame::new(Vec3::new(20.0, 2.0, 1.0), Vec3::Z, None).unwrap(), 1.0).unwrap());
    let r = b.imprint_curve(top, &c, &T).unwrap();
    assert_eq!(r.faces, vec![top]);
    assert_eq!(b, snapshot);
}

#[test]
fn random_planes_through_a_box_leave_a_valid_solid_of_the_same_mass() {
    let mut s = 0x2545F4914F6CDD1Du64;
    let mut rnd = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    let before = cuboid(&Frame::WORLD, 6.0, 4.0, 3.0, &T).unwrap();
    let mut done = 0;
    for _ in 0..40 {
        // A plane through an interior point, with a random normal tilted away from the axes so
        // that it never passes through a vertex or an edge by accident.
        let p = Vec3::new(1.0 + rnd() * 4.0, 1.0 + rnd() * 2.0, 0.5 + rnd() * 2.0);
        let n = Vec3::new(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5);
        if n.norm_sq() < 0.04 {
            continue;
        }
        let mut b = before.clone();
        let faces: Vec<FaceId> = b.face_ids().collect();
        let cutter = plane(p, n, None);
        let mut ok = true;
        for f in faces {
            let surface = b.face(f).unwrap().surface.clone();
            let SurfaceIntersection::Branches(br) = intersect(&surface, &cutter, &T).unwrap() else { continue };
            if b.imprint_curve(f, &br[0].curve, &T).is_err() {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        assert_valid(&b, "randomly cut box");
        assert_same_mass(&b, &before, "randomly cut box");
        done += 1;
    }
    assert!(done >= 35, "too few planes imprinted cleanly: {done}");
}
