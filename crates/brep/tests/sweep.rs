// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sweeps along planar splines against Pappus's theorem.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::topology::Brep;
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3, build, mass, tessellate};
use std::f64::consts::{FRAC_PI_2, PI};

const TOL: Tolerance = Tolerance::DEFAULT;

/// Volume and area of a sweep that is valid and has a watertight mesh.
fn measured(b: &Brep) -> (f64, f64) {
    let report = b.validate(&TOL);
    assert!(report.is_valid(), "{report}");
    assert!(tessellate::tessellate(b, 0.02).unwrap().check().is_watertight());
    let m = mass::solid_properties(b, b.solid_ids().next().unwrap()).unwrap();
    (m.volume, m.area)
}

#[track_caller]
fn close(a: f64, b: f64) {
    // Swept faces are made to be within 5e-8 mm of the true ones.
    assert!((a - b).abs() <= 1.0e-8 * b.abs(), "{a} instead of {b}");
}

/// A quarter turn of radius 10 that starts at the origin along z and bends towards x.
fn quarter() -> NurbsCurve {
    let frame = Frame::from_xy(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, Vec3::Z).unwrap();
    NurbsCurve::arc(&frame, 10.0, 0.0, FRAC_PI_2).unwrap()
}

fn plate_with_a_hole(dx: f64) -> Profile {
    Profile { outer: Profile2::rectangle(dx - 2.0, -1.0, dx + 2.0, 3.0).unwrap(), holes: vec![Profile2::circle(Vec2::new(dx, 1.0), 0.5).unwrap()] }
}

#[test]
fn round_an_arc() {
    let frame = Frame::WORLD;
    let disc = |dx: f64| Profile::new(Profile2::circle(Vec2::new(dx, 0.0), 2.0).unwrap());
    for dx in [0.0, -1.5, 3.0] {
        // The profile's middle goes round at this radius.
        let way = (10.0 - dx) * FRAC_PI_2;
        let (v, a) = measured(&build::sweep(&disc(dx), &frame, &quarter(), &TOL).unwrap());
        close(v, 4.0 * PI * way);
        close(a, 4.0 * PI * way + 8.0 * PI);
        let (v, a) = measured(&build::sweep(&plate_with_a_hole(dx), &frame, &quarter(), &TOL).unwrap());
        let area = 16.0 - 0.25 * PI;
        close(v, area * way);
        close(a, (16.0 + PI) * way + 2.0 * area);
    }
}

#[test]
fn a_spline_along_a_spline() {
    // Placed anywhere: the path in the plane of the frame's x and z.
    let frame = Frame::new(Vec3::new(40.0, -7.0, 12.0), Vec3::new(1.0, 2.0, -2.0), None).unwrap();
    let path = |points: &[(f64, f64)]| NurbsCurve::bezier(points.iter().map(|&(x, z)| frame.to_world(Vec3::new(x, 0.0, z))).collect()).unwrap();
    let (from, tip) = (Vec2::new(-2.0, -1.0), Vec2::new(2.0, -1.0));
    let arch = Seg::bezier(tip, &[Vec2::new(2.0, 2.0), Vec2::new(-2.0, 2.0), from]).unwrap();
    let profile = Profile::new(Profile2 { start: from, segs: vec![Seg::Line { to: tip }, arch] });
    let area = measured(&build::extrude(&profile, &frame, 1.0, &TOL).unwrap()).0;
    // An S of no turn in all, and one that ends turned by a right angle; the profile's middle is on the path.
    for points in [&[(0.0, 0.0), (0.0, 20.0), (20.0, 20.0), (20.0, 40.0)][..], &[(0.0, 0.0), (0.0, 18.0), (12.0, 30.0), (30.0, 30.0)]] {
        let path = path(points);
        close(measured(&build::sweep(&profile, &frame, &path, &TOL).unwrap()).0, area * path.length());
    }
    // Beside the path towards its inside by 3, over a right angle.
    let bent = path(&[(0.0, 0.0), (0.0, 18.0), (12.0, 30.0), (30.0, 30.0)]);
    let beside = Profile::new(Profile2::circle(Vec2::new(3.0, 1.0), 1.0).unwrap());
    close(measured(&build::sweep(&beside, &frame, &bent, &TOL).unwrap()).0, PI * (bent.length() - 3.0 * FRAC_PI_2));
}

#[test]
fn a_straight_path_extrudes() {
    let path = NurbsCurve::bezier(vec![Vec3::ZERO, Vec3::new(0.0, 0.0, 9.0)]).unwrap();
    let swept = measured(&build::sweep(&plate_with_a_hole(0.0), &Frame::WORLD, &path, &TOL).unwrap());
    let extruded = measured(&build::extrude(&plate_with_a_hole(0.0), &Frame::WORLD, 9.0, &TOL).unwrap());
    close(swept.0, extruded.0);
    close(swept.1, extruded.1);
}

#[test]
fn what_cannot_be_swept_is_an_error() {
    let disc = |r: f64| Profile::new(Profile2::circle(Vec2::ZERO, r).unwrap());
    let along = |points: &[[f64; 3]], r: f64| {
        build::sweep(&disc(r), &Frame::WORLD, &NurbsCurve::bezier(points.iter().map(|&p| Vec3::from_array(p)).collect()).unwrap(), &TOL)
    };
    // Tighter than the section is wide; not in a plane; not square to the profile; not from its plane; back to front.
    assert!(matches!(build::sweep(&disc(10.5), &Frame::WORLD, &quarter(), &TOL), Err(BrepError::Unsupported(_))));
    for points in [
        &[[0.0, 0.0, 0.0], [0.0, 0.0, 9.0], [9.0, 0.0, 9.0], [9.0, 9.0, 9.0]][..],
        &[[0.0, 0.0, 0.0], [1.0, 0.0, 9.0]],
        &[[0.0, 0.0, 1.0], [0.0, 0.0, 9.0]],
        &[[0.0, 0.0, 0.0], [0.0, 0.0, -9.0]],
    ] {
        assert!(matches!(along(points, 1.0), Err(BrepError::Unsupported(_))), "{points:?}");
    }
    // Once round and through itself.
    assert!(along(&[[0.0, 0.0, 0.0], [0.0, 0.0, 60.0], [60.0, 0.0, 10.0], [-60.0, 0.0, 10.0]], 1.0).is_err());
}
