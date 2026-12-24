// SPDX-License-Identifier: MIT OR Apache-2.0
//! The primitive solids: topology counts, mass properties against closed forms.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::build::{cone, cuboid, cylinder, extrude, revolve, sphere, torus};
use nodalia_brep::curve::{Circle, Curve, Line};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::surface::{Plane, Sphere, Surface};
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::{Brep, SolidId};
use nodalia_brep::{Frame, Tolerance, Vec2, Vec3};
use std::f64::consts::{PI, TAU};

const T: Tolerance = Tolerance::DEFAULT;

fn counts(b: &Brep) -> (usize, usize, usize) {
    (b.vertex_count(), b.edge_count(), b.face_count())
}

fn solid0(b: &Brep) -> SolidId {
    b.solid_ids().next().unwrap()
}

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs().max(1e-300)
}

#[test]
fn a_box_has_eight_vertices_and_exact_mass_properties() {
    let b = cuboid(&Frame::WORLD, 2.0, 3.0, 5.0, &T).unwrap();
    assert_eq!(counts(&b), (8, 12, 6));
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, 30.0) < 1e-13, "{}", m.volume);
    assert!(rel(m.area, 2.0 * (6.0 + 10.0 + 15.0)) < 1e-13, "{}", m.area);
    assert!(m.centroid.distance(Vec3::new(1.0, 1.5, 2.5)) < 1e-12, "{:?}", m.centroid);
}

#[test]
fn a_cylinder_has_the_seam_topology_and_closed_form_properties() {
    let (r, h) = (2.5, 7.0);
    let b = cylinder(&Frame::WORLD, r, h, &T).unwrap();
    assert_eq!(counts(&b), (2, 3, 3));
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, PI * r * r * h) < 1e-12, "{}", m.volume);
    assert!(rel(m.area, TAU * r * (r + h)) < 1e-12, "{}", m.area);
    assert!(m.centroid.distance(Vec3::new(0.0, 0.0, h / 2.0)) < 1e-12, "{:?}", m.centroid);
}

#[test]
fn a_cone_and_a_frustum() {
    let (r, h) = (3.0, 4.0);
    let b = cone(&Frame::WORLD, r, 0.0, h, &T).unwrap();
    assert_eq!(counts(&b), (1, 1, 2));
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, PI * r * r * h / 3.0) < 1e-12, "{}", m.volume);
    let slant = (r * r + h * h).sqrt();
    assert!(rel(m.area, PI * r * (r + slant)) < 1e-12, "{}", m.area);
    assert!(m.centroid.distance(Vec3::new(0.0, 0.0, h / 4.0)) < 1e-12, "{:?}", m.centroid);

    let (r0, r1) = (3.0, 1.0);
    let f = cone(&Frame::WORLD, r0, r1, h, &T).unwrap();
    assert_eq!(counts(&f), (2, 3, 3));
    let m = solid_properties(&f, solid0(&f)).unwrap();
    assert!(rel(m.volume, PI * h / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1)) < 1e-12, "{}", m.volume);
    let slant = ((r0 - r1).powi(2) + h * h).sqrt();
    assert!(rel(m.area, PI * (r0 * r0 + r1 * r1 + (r0 + r1) * slant)) < 1e-12, "{}", m.area);
    // The apex is above the narrow end: the cone upside down has the apex at the bottom.
    let up = cone(&Frame::WORLD, 0.0, r, h, &T).unwrap();
    let m = solid_properties(&up, solid0(&up)).unwrap();
    assert!(rel(m.volume, PI * r * r * h / 3.0) < 1e-12);
    assert!(m.centroid.distance(Vec3::new(0.0, 0.0, 3.0 * h / 4.0)) < 1e-12, "{:?}", m.centroid);
}

#[test]
fn a_sphere_is_one_face_with_a_seam_between_its_poles() {
    let r = 1.75;
    let b = sphere(&Frame::WORLD, r, &T).unwrap();
    assert_eq!(counts(&b), (2, 1, 1));
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, 4.0 / 3.0 * PI * r.powi(3)) < 1e-12, "{}", m.volume);
    assert!(rel(m.area, 4.0 * PI * r * r) < 1e-12, "{}", m.area);
    assert!(m.centroid.norm() < 1e-12, "{:?}", m.centroid);
}

#[test]
fn spheres_of_any_size_and_attitude_are_valid_exact_and_watertight() {
    let frames = [
        Frame::WORLD,
        Frame::new(Vec3::new(-30.0, 12.5, 7.0), Vec3::new(1.0, -2.0, 0.5), Some(Vec3::new(0.3, 0.1, 2.0))).unwrap(),
        Frame::new(Vec3::new(4000.0, -2500.0, 900.0), Vec3::new(0.0, 0.0, -1.0), None).unwrap(),
    ];
    for frame in &frames {
        for r in [0.01, 0.5, 3.0, 250.0] {
            let b = sphere(frame, r, &T).unwrap();
            let report = b.validate(&T);
            assert!(report.is_valid() && report.notes().count() == 0, "radius {r}: {report}");
            let m = solid_properties(&b, solid0(&b)).unwrap();
            let (volume, area) = (4.0 / 3.0 * PI * r.powi(3), 4.0 * PI * r * r);
            // The volume integral of a small sphere far away cancels terms of the size `distance x area`.
            let slack = 1e-15 * frame.origin.norm() * area;
            assert!((m.volume - volume).abs() < 1e-12 * volume + slack, "radius {r}: {} vs {volume}", m.volume);
            assert!(rel(m.area, area) < 1e-9, "radius {r}: {} vs {area}", m.area);
            for part in [0.7, 0.1, 0.01, 0.001] {
                let mesh = tessellate(&b, part * r).unwrap();
                assert!(mesh.check().is_watertight(), "radius {r} chord {part} r");
                let lost = 1.0 - mesh.volume() / volume;
                assert!(lost > 0.0 && lost < 3.0 * part, "radius {r} chord {part} r: {lost}");
                let off = mesh.vertices.iter().map(|p| (p.distance(frame.origin) - r).abs()).fold(0.0, f64::max);
                assert!(off < 1e-9, "every mesh vertex is on the sphere: {off:e}");
            }
        }
    }
}

/// The part of a ball between two half-planes through its axis: a face whose loop passes both poles.
fn ball_wedge(frame: &Frame, r: f64, angle: f64) -> Brep {
    let mut b = Brep::new();
    let (south, north) = (frame.origin - frame.z * r, frame.origin + frame.z * r);
    let (vs, vn) = (b.add_vertex(south).unwrap(), b.add_vertex(north).unwrap());
    let (line, len) = Line::through(south, north).unwrap();
    let axis = b.add_edge(Curve::Line(line), 0.0, len, vs, vn).unwrap();
    let out = |a: f64| frame.x * a.cos() + frame.y * a.sin();
    let mut meridian = |a: f64| {
        let circle = Circle::new(Frame::from_xy(frame.origin, out(a), frame.z).unwrap(), r).unwrap();
        b.add_edge(Curve::Circle(circle), -PI / 2.0, PI / 2.0, vs, vn).unwrap()
    };
    let (m0, m1) = (meridian(0.0), meridian(angle));
    let mut faces = Vec::new();
    let half_disc = |normal: Vec3| Surface::Plane(Plane::new(Frame::new(frame.origin, normal, None).unwrap()).unwrap());
    let round = Surface::Sphere(Sphere::new(*frame, r).unwrap());
    for (surface, uses) in [
        (round, [(m1, false), (m0, true)]),
        (half_disc(-out(PI / 2.0)), [(m0, false), (axis, true)]),
        (half_disc(out(angle + PI / 2.0)), [(axis, false), (m1, true)]),
    ] {
        let l = b.add_loop(&uses).unwrap();
        faces.push(b.add_face(surface, true, l, &[]).unwrap());
    }
    let shell = b.add_shell(&faces).unwrap();
    b.add_solid(&[shell]).unwrap();
    b
}

#[test]
fn a_face_between_two_meridians_passes_both_poles() {
    let turned = Frame::new(Vec3::new(3.0, -4.0, 5.0), Vec3::new(0.4, 1.0, -0.3), None).unwrap();
    for frame in [Frame::WORLD, turned] {
        for angle in [0.05, 1.0, PI / 2.0, 2.5, PI, 4.0, 6.2] {
            let r = 2.0;
            let b = ball_wedge(&frame, r, angle);
            let report = b.validate(&T);
            assert!(report.is_valid(), "angle {angle}: {report}");
            let m = solid_properties(&b, solid0(&b)).unwrap();
            let volume = 2.0 / 3.0 * angle * r.powi(3);
            assert!(rel(m.volume, volume) < 1e-11, "angle {angle}: {} vs {volume}", m.volume);
            assert!(rel(m.area, 2.0 * angle * r * r + PI * r * r) < 1e-11, "angle {angle}: {}", m.area);
            let mesh = tessellate(&b, 0.002).unwrap();
            assert!(mesh.check().is_watertight(), "angle {angle}");
            assert!(rel(mesh.volume(), volume) < 0.01, "angle {angle}: {} vs {volume}", mesh.volume());
        }
    }
}

#[test]
fn a_torus_has_one_face_and_genus_one() {
    let (big, small) = (5.0, 1.25);
    let b = torus(&Frame::WORLD, big, small, &T).unwrap();
    assert_eq!(counts(&b), (1, 2, 1));
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, 2.0 * PI * PI * big * small * small) < 1e-12, "{}", m.volume);
    assert!(rel(m.area, 4.0 * PI * PI * big * small) < 1e-12, "{}", m.area);
    assert!(m.centroid.norm() < 1e-11, "{:?}", m.centroid);
    assert!(torus(&Frame::WORLD, 1.0, 1.0, &T).is_err());
}

#[test]
fn extruding_a_profile_with_holes_subtracts_them() {
    let outer = Profile2::rectangle(0.0, 0.0, 10.0, 6.0).unwrap();
    let round = Profile2::circle(Vec2::new(3.0, 3.0), 1.5).unwrap();
    let square = Profile2::rectangle(6.0, 2.0, 8.0, 4.0).unwrap();
    let p = Profile { outer, holes: vec![round, square] };
    let h = 4.0;
    let b = extrude(&p, &Frame::WORLD, h, &T).unwrap();
    let area = 60.0 - PI * 2.25 - 4.0;
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, area * h) < 1e-12, "{}", m.volume);
    let lateral = h * (32.0 + TAU * 1.5 + 8.0);
    assert!(rel(m.area, 2.0 * area + lateral) < 1e-12, "{}", m.area);
    // Moment of the cross-section about x: rectangle minus the two holes.
    let cx = (60.0 * 5.0 - PI * 2.25 * 3.0 - 4.0 * 7.0) / area;
    assert!((m.centroid.x - cx).abs() < 1e-12, "{} vs {cx}", m.centroid.x);
}

#[test]
fn an_arc_profile_extrudes_to_curved_walls() {
    // A D shape: a half disk of radius 2 on a 4 x 1 rectangle.
    let p = Profile2 {
        start: Vec2::new(-2.0, 0.0),
        segs: vec![
            Seg::Line { to: Vec2::new(2.0, 0.0) },
            Seg::Line { to: Vec2::new(2.0, 1.0) },
            Seg::Arc { center: Vec2::new(0.0, 1.0), sweep: PI },
            Seg::Line { to: Vec2::new(-2.0, 0.0) },
        ],
    };
    let b = extrude(&Profile::new(p), &Frame::WORLD, 3.0, &T).unwrap();
    let area = 4.0 + 0.5 * PI * 4.0;
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, area * 3.0) < 1e-12, "{}", m.volume);
}

#[test]
fn revolving_a_washer_profile_makes_planar_annuli() {
    // The rectangle x in [2, 5], z in [0, 3] turned about the axis: a tube.
    let r = Profile2::rectangle(2.0, 0.0, 5.0, 3.0).unwrap();
    let b = revolve(&r, &Frame::WORLD, &T).unwrap();
    assert_eq!(counts(&b), (4, 4 + 2, 4));
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, PI * (25.0 - 4.0) * 3.0) < 1e-12, "{}", m.volume);
    assert!(rel(m.area, 2.0 * PI * (25.0 - 4.0) + TAU * 3.0 * 7.0) < 1e-12, "{}", m.area);
    assert!(m.centroid.distance(Vec3::new(0.0, 0.0, 1.5)) < 1e-12);
}

#[test]
fn a_placed_frame_moves_every_property_with_it() {
    let frame = Frame::new(Vec3::new(10.0, -4.0, 2.0), Vec3::new(1.0, 2.0, 2.0), Some(Vec3::X)).unwrap();
    let b = cylinder(&frame, 1.5, 4.0, &T).unwrap();
    let m = solid_properties(&b, solid0(&b)).unwrap();
    assert!(rel(m.volume, PI * 2.25 * 4.0) < 1e-12);
    assert!(m.centroid.distance(frame.to_world(Vec3::new(0.0, 0.0, 2.0))) < 1e-11, "{:?}", m.centroid);
    let s = sphere(&frame, 2.0, &T).unwrap();
    let m = solid_properties(&s, solid0(&s)).unwrap();
    assert!(rel(m.volume, 4.0 / 3.0 * PI * 8.0) < 1e-12);
    assert!(m.centroid.distance(frame.origin) < 1e-11);
}

#[test]
fn constructors_refuse_bad_dimensions_with_errors() {
    assert!(cuboid(&Frame::WORLD, 0.0, 1.0, 1.0, &T).is_err());
    assert!(cuboid(&Frame::WORLD, f64::NAN, 1.0, 1.0, &T).is_err());
    assert!(cylinder(&Frame::WORLD, -1.0, 1.0, &T).is_err());
    assert!(cylinder(&Frame::WORLD, 1.0, f64::INFINITY, &T).is_err());
    assert!(cone(&Frame::WORLD, 0.0, 0.0, 1.0, &T).is_err());
    assert!(sphere(&Frame::WORLD, 1e12, &T).is_err());
    let crossing = Profile2::rectangle(-1.0, 0.0, 1.0, 1.0).unwrap();
    assert!(revolve(&crossing, &Frame::WORLD, &T).is_err());
}

#[test]
fn the_readme_example_runs() {
    let solid = cylinder(&Frame::WORLD, 10.0, 40.0, &T).unwrap();
    assert!(solid.validate(&T).is_valid());
    let props = solid_properties(&solid, solid0(&solid)).unwrap();
    assert!(rel(props.volume, std::f64::consts::PI * 100.0 * 40.0) < 1e-11);
    let mesh = tessellate(&solid, 0.01).unwrap();
    assert!(mesh.check().is_watertight());
}
