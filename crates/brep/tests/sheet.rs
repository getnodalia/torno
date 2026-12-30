// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sheet metal against the flat: with the neutral line in the middle a bend keeps the volume of its strip, so every folded part
//! has its flat area times the thickness.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::sheet::{Relief, Rule, Sheet};
use nodalia_brep::topology::Brep;
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3, mass, tessellate};
use std::f64::consts::{FRAC_PI_2, PI};

const RULE: Rule = Rule { thickness: 2.0, bend_radius: 1.0, k_factor: 0.5, gap: 0.5 };

fn plate_of(rule: Rule, frame: &Frame) -> Sheet {
    Sheet::base(rule, &Profile::new(Profile2::rectangle(0.0, 0.0, 100.0, 60.0).unwrap()), frame, &Tolerance::DEFAULT).unwrap()
}

fn plate() -> Sheet {
    plate_of(RULE, &Frame::WORLD)
}

fn at(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn sides(z: f64) -> [Vec3; 4] {
    [at(50.0, 0.0, z), at(100.0, 30.0, z), at(50.0, 60.0, z), at(0.0, 30.0, z)]
}

fn volume(b: &Brep) -> f64 {
    assert!(b.validate(&Tolerance::DEFAULT).is_valid());
    assert_eq!((b.solid_count(), b.shell_count()), (1, 1));
    assert!(tessellate::tessellate(b, 0.01).unwrap().check().is_watertight());
    mass::solid_properties(b, b.solid_ids().next().unwrap()).unwrap().volume
}

#[track_caller]
fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1.0e-9 * b.abs(), "{a} instead of {b}");
}

#[test]
fn a_folded_tray_weighs_what_its_flat_does() {
    for relief in [Relief::Notch, Relief::Round(5.0), Relief::Rectangular(3.0), Relief::Tear] {
        for degrees in [35.0f64, 72.0, 90.0, 118.0] {
            // On the bottom face the flanges turn down.
            for z in [2.0, 0.0] {
                let sheet = plate().flange(&sides(z), 15.0, degrees.to_radians(), relief).unwrap();
                let flat = sheet.flat_pattern().unwrap();
                close(volume(&sheet.body().unwrap()), 2.0 * flat.area);
                close(volume(&sheet.unfold().body().unwrap()), 2.0 * flat.area);
                let back = 3.0 * (0.5 * degrees.to_radians()).tan();
                let beyond = 15.0 - 2.0 * back + 2.0 * degrees.to_radians();
                close(flat.max.x - flat.min.x, 100.0 + 2.0 * beyond);
                close(flat.max.y - flat.min.y, 60.0 + 2.0 * beyond);
            }
        }
    }
}

/// The middles of two walls' ends are the gap apart, measured from the solids.
#[test]
fn neighbouring_walls_keep_the_gap() {
    let sheet = plate().flange(&sides(2.0)[..2], 20.0, FRAC_PI_2, Relief::Notch).unwrap();
    let mesh = tessellate::tessellate(&sheet.body().unwrap(), 0.01).unwrap();
    let on = |axis: usize, value: f64| mesh.vertices.iter().filter(move |p| p.z > 19.0 && (p.to_array()[axis] - value).abs() < 1.0e-9);
    let least = on(1, 2.0).flat_map(|p| on(0, 98.0).map(move |q| p.distance(*q))).fold(f64::INFINITY, f64::min);
    close(least, 0.5);
}

#[test]
fn another_neutral_line_and_another_place() {
    let rule = Rule { k_factor: 0.38, ..RULE };
    let frame = Frame::new(at(310.0, -20.0, 7.0), at(0.3, -0.4, 0.8), None).unwrap();
    let sheet = plate_of(rule, &frame).flange(&[frame.to_world(at(50.0, 0.0, 2.0))], 20.0, FRAC_PI_2, Relief::Notch).unwrap();
    let flat = sheet.flat_pattern().unwrap();
    close(flat.max.y - flat.min.y, 57.0 + 17.0 + FRAC_PI_2 * 1.76);
    // The bend itself is a quarter of a ring whatever the flat makes of it.
    close(volume(&sheet.body().unwrap()), 2.0 * 100.0 * (57.0 + 17.0 + FRAC_PI_2 * 2.0));
}

#[test]
fn folds_across_a_plate_keep_its_volume() {
    let holed = plate().hole(at(20.0, 30.0, 2.0), 12.0).unwrap().hole(at(85.0, 40.0, 0.0), 7.0).unwrap();
    let whole = 2.0 * (6000.0 - PI * (36.0 + 12.25));
    for (a, b, angle) in [(60.0, 60.0, 1.0), (60.0, 60.0, FRAC_PI_2), (70.0, 52.0, 1.2), (52.0, 66.0, 2.2)] {
        for z in [2.0, 0.0] {
            let sheet = holed.fold(at(a, 0.0, z), at(b, 60.0, z), angle).unwrap();
            close(volume(&sheet.body().unwrap()), whole);
            close(volume(&sheet.unfold().body().unwrap()), whole);
            close(sheet.flat_pattern().unwrap().area * 2.0, whole);
            assert_eq!(sheet.unfold().refold(), sheet);
        }
    }
}

#[test]
fn a_channel_with_lips_and_a_hem() {
    let front = plate().flange(&[at(50.0, 0.0, 2.0)], 30.0, FRAC_PI_2, Relief::Notch).unwrap();
    let both = front.flange(&[at(50.0, 60.0, 2.0)], 30.0, FRAC_PI_2, Relief::Notch).unwrap();
    // The lips turn in over the base: picked on the inner faces, at the top.
    let lips = both.flange(&[at(50.0, 2.0, 30.0)], 12.0, FRAC_PI_2, Relief::Notch).unwrap();
    let lips = lips.flange(&[at(50.0, 58.0, 30.0)], 12.0, FRAC_PI_2, Relief::Notch).unwrap();
    let web = 200.0 * (54.0 + 2.0 * (24.0 + 9.0) + 4.0 * PI);
    close(volume(&lips.body().unwrap()), web);
    let hemmed = both.hem(at(50.0, 2.0, 30.0), 8.0, 0.4).unwrap();
    close(volume(&hemmed.body().unwrap()), 200.0 * (54.0 + 2.0 * 27.0 + 2.0 * PI + 5.6 + 1.4 * PI));
}

#[test]
fn an_outline_with_an_arc() {
    // A plate rounded at one end.
    let outline = Profile2 {
        start: Vec2::new(0.0, 0.0),
        segs: vec![
            Seg::Line { to: Vec2::new(50.0, 0.0) },
            Seg::Arc { center: Vec2::new(50.0, 20.0), sweep: PI },
            Seg::Line { to: Vec2::new(0.0, 40.0) },
            Seg::Line { to: Vec2::new(0.0, 0.0) },
        ],
    };
    let sheet = Sheet::base(RULE, &Profile::new(outline), &Frame::WORLD, &Tolerance::DEFAULT).unwrap();
    let area = 2000.0 + 200.0 * PI;
    let folded = sheet.fold(at(25.0, 0.0, 2.0), at(25.0, 40.0, 2.0), FRAC_PI_2).unwrap();
    close(volume(&folded.body().unwrap()), 2.0 * area);
    let flat = folded.flat_pattern().unwrap();
    close(flat.max.x, 70.0);
    // Beside the round end there is nothing for a bend to stop at.
    assert!(matches!(sheet.flange(&[at(25.0, 0.0, 2.0)], 20.0, 1.0, Relief::Notch), Err(BrepError::Unsupported(_))));
}

#[test]
fn what_cannot_be_bent_is_an_error() {
    let p = plate();
    let front = at(50.0, 0.0, 2.0);
    let flange = |height, angle| p.flange(&[front], height, angle, Relief::Notch);
    for (height, angle) in [(2.0, FRAC_PI_2), (20.0, 0.0), (20.0, -1.0), (20.0, PI), (f64::NAN, 1.0), (20.0, f64::INFINITY), (-5.0, 1.0)] {
        assert!(flange(height, angle).is_err(), "{height} {angle}");
    }
    // No edge there, one in the middle of the thickness, a corner, and nothing at all.
    for q in [at(50.0, 10.0, 2.0), at(50.0, 0.0, 1.0), at(0.0, 0.0, 2.0), at(f64::NAN, 0.0, 0.0)] {
        assert!(p.flange(&[q], 20.0, 1.0, Relief::Notch).is_err());
    }
    assert!(p.flange(&[], 20.0, 1.0, Relief::Notch).is_err());
    assert!(p.flange(&sides(2.0), 20.0, 1.0, Relief::Round(200.0)).is_err());
    assert!(p.flange(&sides(2.0), 20.0, 1.0, Relief::Round(f64::NAN)).is_err());
    // A bend next to one that is there, twice on one edge, and holes in the way.
    let bent = flange(20.0, FRAC_PI_2).unwrap();
    assert!(bent.flange(&[at(100.0, 30.0, 2.0)], 20.0, 1.0, Relief::Notch).is_err());
    assert!(bent.hem(at(50.0, 3.0, 2.0), 9.0, 1.0).is_err());
    assert!(bent.hole(at(50.0, 4.0, 2.0), 5.0).is_err());
    assert!(p.hole(at(50.0, 1.0, 2.0), 5.0).is_err());
    let holed = p.hole(at(70.0, 30.0, 2.0), 5.0).unwrap();
    assert!(holed.fold(at(68.0, 0.0, 2.0), at(68.0, 60.0, 2.0), 1.0).is_err());
    assert!(holed.hole(at(72.0, 30.0, 2.0), 5.0).is_err());
    // A fold beside the plate, along nothing, and through its thickness.
    assert!(p.fold(at(120.0, 0.0, 2.0), at(120.0, 60.0, 2.0), 1.0).is_err());
    assert!(p.fold(at(20.0, 0.0, 2.0), at(20.0, 0.0, 2.0), 1.0).is_err());
    assert!(p.fold(at(20.0, 0.0, 2.0), at(20.0, 60.0, 0.0), 1.0).is_err());
    // Two flanges that lean in and meet over the middle.
    let crossed = p.flange(&[front, at(50.0, 60.0, 2.0)], 70.0, 2.2, Relief::Notch).unwrap();
    assert!(crossed.body().is_err());
    for rule in [Rule { thickness: 0.0, ..RULE }, Rule { bend_radius: -1.0, ..RULE }, Rule { k_factor: f64::NAN, ..RULE }, Rule { gap: 0.0, ..RULE }]
    {
        let outline = Profile::new(Profile2::rectangle(0.0, 0.0, 9.0, 9.0).unwrap());
        assert!(Sheet::base(rule, &outline, &Frame::WORLD, &Tolerance::DEFAULT).is_err());
    }
}
