// SPDX-License-Identifier: MIT OR Apache-2.0
//! Threads against the volumes that follow from their section.
//!
//! Averaged over a turn every half-plane through the axis holds the same section, so a groove that goes past both ends of a
//! length `L` of rod takes `2 pi (L / P)` times the integral of `r w(r)` from it, with `w(r)` its width at a distance `r` from the axis.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::thread::standard::{self, Form};
use nodalia_brep::thread::{Hand, Section, Taper, Thread, Tip, thread};
use nodalia_brep::topology::{Brep, FaceId};
use nodalia_brep::{Frame, Tolerance, Transform, Vec3, build, mass, tessellate};
use std::f64::consts::PI;

fn tol() -> Tolerance {
    Tolerance::DEFAULT
}

fn cyl(base: [f64; 3], r: f64, h: f64) -> Brep {
    build::cylinder(&Frame { origin: Vec3::from_array(base), ..Frame::WORLD }, r, h, &tol()).unwrap()
}

/// The face on whose surface `p` is, and beside whose vertices.
fn face_at(part: &Brep, p: [f64; 3]) -> FaceId {
    let p = Vec3::from_array(p);
    let spans = |f: FaceId| {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for l in part.face_loops(f).unwrap() {
            for &c in &part.loop_(l).unwrap().coedges {
                let z = part.vertex(part.coedge_start(c).unwrap()).unwrap().point.z;
                (lo, hi) = (lo.min(z), hi.max(z));
            }
        }
        lo <= p.z && p.z <= hi
    };
    part.face_ids().find(|&f| spans(f) && part.face(f).unwrap().surface.closest_point(p).is_ok_and(|q| q.distance < 1.0e-6)).unwrap()
}

/// What a groove takes from the length of one pitch.
fn per_pitch(s: &Section, crest: f64) -> f64 {
    let grow = s.flanks[0].tan() + s.flanks[1].tan();
    let (a, b, side) = (s.root_radius, crest, (crest - s.root_radius).signum());
    let w0 = s.root_width - side * grow * a;
    (2.0 * PI * (w0 * (b * b - a * a) / 2.0 + side * grow * (b.powi(3) - a.powi(3)) / 3.0)).abs()
}

fn properties(b: &Brep) -> mass::MassProperties {
    mass::solid_properties(b, b.solid_ids().next().unwrap()).unwrap()
}

fn volume(b: &Brep) -> f64 {
    assert!(b.validate(&tol()).is_valid(), "{}", b.validate(&tol()));
    assert!(tessellate::tessellate(b, 0.02).unwrap().check().is_watertight());
    assert_eq!(b.solid_count(), 1);
    properties(b).volume
}

fn close(got: f64, want: f64, rel: f64) {
    assert!((got - want).abs() <= rel * want, "{got}, want {want}");
}

fn m10() -> Thread {
    Thread::new(standard::groove(Form::Metric, 10.0, 1.5, false).unwrap().0, 1.5)
}

fn cut(part: &Brep, p: [f64; 3], t: &Thread) -> Brep {
    thread(part, face_at(part, p), t, &tol()).unwrap()
}

fn why(part: &Brep, p: [f64; 3], t: &Thread) -> String {
    thread(part, face_at(part, p), t, &tol()).unwrap_err().to_string()
}

#[test]
fn a_rod_loses_what_the_section_takes_whatever_the_hand_and_the_starts() {
    let rod = cyl([0.0; 3], 5.0, 7.3);
    let want = PI * 25.0 * 7.3 - 7.3 / 1.5 * per_pitch(&m10().section, 5.0);
    for (hand, starts) in [(Hand::Right, 1), (Hand::Left, 1), (Hand::Right, 3), (Hand::Left, 2)] {
        close(volume(&cut(&rod, [5.0, 0.0, 3.0], &Thread { hand, starts, ..m10() })), want, 1.0e-8);
    }
}

#[test]
fn a_nut_loses_what_the_section_takes() {
    let block = build::cuboid(&Frame { origin: Vec3::new(-10.0, -10.0, 0.0), ..Frame::WORLD }, 20.0, 20.0, 6.0, &tol()).unwrap();
    let (section, _) = standard::groove(Form::Trapezoidal, 10.0, 2.0, true).unwrap();
    let nut = boolean(&block, &cyl([0.0, 0.0, -1.0], 4.0, 8.0), BooleanOp::Difference, &tol()).unwrap();
    let want = 400.0 * 6.0 - PI * 16.0 * 6.0 - 3.0 * per_pitch(&section, 4.0);
    close(volume(&cut(&nut, [4.0, 0.0, 3.0], &Thread::new(section, 2.0))), want, 1.0e-8);
}

#[test]
fn a_groove_reaches_a_shoulder_all_round_at_either_end() {
    let head = |z: f64| boolean(&cyl([0.0, 0.0, z], 8.0, 4.0), &cyl([0.0, 0.0, 0.0], 5.0, 10.0), BooleanOp::Union, &tol()).unwrap();
    let want = PI * 64.0 * 4.0 + PI * 25.0 * 10.0 - 10.0 / 1.5 * per_pitch(&m10().section, 5.0);
    for part in [head(-4.0), head(10.0)] {
        for hand in [Hand::Right, Hand::Left] {
            close(volume(&cut(&part, [5.0, 0.0, 5.0], &Thread { hand, ..m10() })), want, 1.0e-8);
        }
    }
    // Between two of them.
    let both = boolean(&head(-4.0), &cyl([0.0, 0.0, 10.0], 8.0, 4.0), BooleanOp::Union, &tol()).unwrap();
    close(volume(&cut(&both, [5.0, 0.0, 5.0], &m10())), want + PI * 64.0 * 4.0, 1.0e-8);
}

#[test]
fn the_length_ends_the_groove_and_is_counted_from_the_given_end() {
    let rod = cyl([0.0; 3], 5.0, 20.0);
    let whole = PI * 25.0 * 20.0;
    for z in [0.0, 20.0] {
        let part = cut(&rod, [5.0, 0.0, 9.0], &Thread { from: Some(Vec3::new(0.0, 0.0, z)), length: Some(6.0), ..m10() });
        // The groove is cut square at its end, its centre line at the length, so on average it takes six long.
        close(volume(&part), whole - 4.0 * per_pitch(&m10().section, 5.0), 1.0e-8);
        let c = properties(&part).centroid.z;
        assert_eq!(c > 10.0, z == 0.0, "{c}");
    }
    // Longer than the face is all of it.
    let all = volume(&cut(&rod, [5.0, 0.0, 9.0], &Thread { length: Some(50.0), ..m10() }));
    close(all, whole - 20.0 / 1.5 * per_pitch(&m10().section, 5.0), 1.0e-8);
}

#[test]
fn a_taper_thread_has_its_crests_on_the_cone() {
    let (section, taper) = standard::groove(Form::Npt, 20.0, 2.0, false).unwrap();
    let Taper { slope, crest_radius } = taper.unwrap();
    let part = cut(&cyl([0.0; 3], 10.5, 10.0), [10.5, 0.0, 5.0], &Thread { taper, ..Thread::new(section, 2.0) });
    // The section of the groove moves outwards along the cone, and what it takes grows with the distance from the axis: by its area
    // times the change of the distance.
    let area = 0.5
        * (crest_radius - section.root_radius)
        * (2.0 * section.root_width + (crest_radius - section.root_radius) * 2.0 * section.flanks[0].tan());
    let end = crest_radius + 10.0 * slope;
    let cone = PI * 10.0 / 3.0 * (crest_radius.powi(2) + crest_radius * end + end.powi(2));
    let taken = 5.0 * per_pitch(&section, crest_radius) + 2.0 * PI * area * slope * 0.5 * 100.0 / 2.0;
    // The ends of the groove are cut square to the axis and not to the cone.
    close(volume(&part), cone - taken, 1.0e-4);
}

#[test]
fn a_chamfered_end_is_turned_before_the_groove() {
    let rod = cyl([0.0; 3], 5.0, 12.0);
    let tip = standard::chamfered_end(Form::Metric, 1.5).unwrap();
    let plain = volume(&cut(&rod, [5.0, 0.0, 6.0], &m10()));
    let one = volume(&cut(&rod, [5.0, 0.0, 6.0], &Thread { tips: [Some(tip), None], ..m10() }));
    let two = volume(&cut(&rod, [5.0, 0.0, 6.0], &Thread { tips: [Some(tip); 2], ..m10() }));
    let less = plain - one;
    // Less than the ring of the chamfer, some of which was in the groove.
    let ring = PI * tip.depth.powi(2) * (5.0 - tip.depth / 3.0);
    assert!(less > 0.2 * ring && less < ring, "{less} of {ring}");
    close(plain - two, 2.0 * less, 1.0e-6);
}

#[test]
fn a_threaded_part_can_be_moved_and_mirrored() {
    let part = cut(&cyl([0.0; 3], 5.0, 6.0), [5.0, 0.0, 3.0], &m10());
    let v = volume(&part);
    let turned = Transform::rotation(Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, 1.0, 0.0), 0.7).unwrap();
    let mirror = Transform::mirror(Vec3::new(3.0, 0.0, 1.0), Vec3::new(1.0, 0.3, 0.2)).unwrap();
    for t in [turned, mirror] {
        close(volume(&part.moved(&t).unwrap()), v, 1.0e-9);
    }
}

#[test]
fn whatever_is_in_the_way_of_the_groove_is_refused() {
    let rod = cyl([0.0; 3], 5.0, 20.0);
    let across = Frame::new(Vec3::new(0.0, -10.0, 9.0), Vec3::Y, None).unwrap();
    let hole = build::cylinder(&across, 1.0, 20.0, &tol()).unwrap();
    let cross = boolean(&rod, &hole, BooleanOp::Difference, &tol()).unwrap();
    // The face has the hole in it.
    assert!(thread(&cross, face_at(&cross, [5.0, 0.0, 2.0]), &m10(), &tol()).is_err());
    // A bore whose wall is thinner than the groove is deep, and one that leaves enough.
    let tube = |r: f64| boolean(&rod, &cyl([0.0, 0.0, -1.0], r, 22.0), BooleanOp::Difference, &tol()).unwrap();
    assert!(why(&tube(4.2), [5.0, 0.0, 9.0], &m10()).contains("in the way"));
    let want = PI * (25.0 - 9.0) * 20.0 - 20.0 / 1.5 * per_pitch(&m10().section, 5.0);
    close(volume(&cut(&tube(3.0), [5.0, 0.0, 9.0], &m10())), want, 1.0e-8);
    // A hole along the axis that does not touch the face.
    let slot = boolean(&rod, &cyl([4.0, 0.0, -1.0], 0.5, 22.0), BooleanOp::Difference, &tol()).unwrap();
    assert!(why(&slot, [5.0, 0.0, 9.0], &m10()).contains("in the way"));
}

#[test]
fn a_thread_that_is_not_one_is_refused() {
    let rod = cyl([0.0; 3], 5.0, 20.0);
    let good = m10();
    let section = |change: fn(&mut Section)| {
        let mut t = good;
        change(&mut t.section);
        t
    };
    let tip = Some(Tip { depth: 9.0, angle: 0.8 });
    let bad = [
        section(|s| s.root_radius = f64::NAN),
        section(|s| s.root_radius = 5.0),
        section(|s| s.root_radius = 6.0),
        section(|s| s.root_radius = -1.0),
        section(|s| s.root_width = 0.0),
        section(|s| s.root_width = 1.5),
        section(|s| s.flanks = [1.5, 0.0]),
        section(|s| s.flanks = [0.9; 2]),
        Thread { pitch: 0.0, ..good },
        Thread { pitch: f64::INFINITY, ..good },
        Thread { pitch: 1.0e-9, ..good },
        Thread { starts: 0, ..good },
        Thread { starts: usize::MAX, ..good },
        Thread { length: Some(-1.0), ..good },
        Thread { runout: -1.0, ..good },
        Thread { runout: 3.0, ..good },
        Thread { runout: 30.0, length: Some(10.0), ..good },
        Thread { tips: [tip, None], ..good },
        Thread { taper: Some(Taper { slope: 0.1, crest_radius: 5.5 }), ..good },
        Thread { taper: Some(Taper { slope: 3.0, crest_radius: 4.0 }), ..good },
    ];
    for (i, t) in bad.iter().enumerate() {
        assert!(thread(&rod, face_at(&rod, [5.0, 0.0, 9.0]), t, &tol()).is_err(), "case {i}");
    }
    assert!(thread(&rod, face_at(&rod, [1.0, 0.0, 20.0]), &good, &tol()).is_err());
    for (major, pitch) in [(f64::NAN, 1.0), (0.0, 1.0), (10.0, 0.0), (1.0, 5.0)] {
        assert!(standard::groove(Form::Metric, major, pitch, false).is_err());
    }
    assert!(standard::chamfered_end(Form::Metric, f64::NAN).is_err());
}

#[test]
fn a_boolean_away_from_the_thread_keeps_it() {
    // A bolt with a thread on either side of its head, bored through.
    let head = cyl([0.0, 0.0, -4.0], 9.0, 4.0);
    let shank = |z: f64, h: f64| cyl([0.0, 0.0, z], 5.0, h);
    let bore = cyl([0.0, 0.0, -20.0], 2.0, 40.0);
    let union = |a: &Brep, b: &Brep| boolean(a, b, BooleanOp::Union, &tol()).unwrap();
    let blank = union(&union(&head, &shank(0.0, 9.0)), &shank(-12.0, 8.0));
    let blank = boolean(&blank, &bore, BooleanOp::Difference, &tol()).unwrap();
    let bolt = cut(&cut(&blank, [5.0, 0.0, 4.0], &m10()), [5.0, 0.0, -8.0], &Thread { hand: Hand::Left, ..m10() });
    let v = PI * (81.0 * 4.0 + 25.0 * 17.0 - 4.0 * 21.0) - 17.0 / 1.5 * per_pitch(&m10().section, 5.0);
    close(volume(&bolt), v, 1.0e-8);
    // Both threads are put aside, for every operation and either order.
    let pin = cyl([7.0, 0.0, -3.5], 1.0, 3.0);
    close(volume(&boolean(&bolt, &pin, BooleanOp::Difference, &tol()).unwrap()), v - 3.0 * PI, 1.0e-8);
    close(volume(&boolean(&bolt, &pin, BooleanOp::Intersection, &tol()).unwrap()), 3.0 * PI, 1.0e-8);
    let long = cyl([7.0, 0.0, -3.5], 1.0, 3.0 + 0.4);
    let lug = cyl([9.0, 0.0, -3.5], 1.0, 3.0);
    let both = boolean(&bolt, &lug, BooleanOp::Union, &tol()).unwrap();
    let common = volume(&boolean(&lug, &bolt, BooleanOp::Intersection, &tol()).unwrap());
    close(volume(&both), v + 3.0 * PI - common, 1.0e-8);
    close(volume(&boolean(&lug, &bolt, BooleanOp::Union, &tol()).unwrap()), volume(&both), 1.0e-9);
    close(volume(&boolean(&lug, &bolt, BooleanOp::Difference, &tol()).unwrap()), 3.0 * PI - common, 1.0e-8);
    assert!(boolean(&bolt, &long, BooleanOp::Difference, &tol()).is_ok());
    // One that comes to the thread is refused, whether it touches it or not.
    for at in [[4.5, 0.0, 2.0], [0.0, 0.0, 2.0]] {
        let why = boolean(&bolt, &cyl(at, 1.0, 2.0), BooleanOp::Difference, &tol()).unwrap_err().to_string();
        assert!(why.contains("not clear of the other part"), "{why}");
    }
}

#[test]
fn a_boolean_of_two_threaded_parts_keeps_both_threads() {
    // Back to back, their heads half in each other.
    let blank = boolean(&cyl([0.0, 0.0, -4.0], 8.0, 4.0), &cyl([0.0; 3], 5.0, 6.0), BooleanOp::Union, &tol()).unwrap();
    let bolt = cut(&blank, [5.0, 0.0, 3.0], &m10());
    let other = bolt.moved(&Transform::mirror(Vec3::new(0.0, 0.0, -3.0), Vec3::Z).unwrap()).unwrap();
    let both = boolean(&bolt, &other, BooleanOp::Union, &tol()).unwrap();
    close(volume(&both), 2.0 * volume(&bolt) - 2.0 * PI * 64.0, 1.0e-8);
}
