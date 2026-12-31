// SPDX-License-Identifier: MIT OR Apache-2.0
//! NURBS curves and surfaces against closed forms: Bézier curves, exact arcs, splines through points, and the surfaces
//! extruded, ruled and revolved from them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::curve::Curve;
use nodalia_brep::nurbs::{NurbsCurve, NurbsSurface};
use nodalia_brep::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use nodalia_brep::{Frame, Transform, Vec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn flat(points: &[(f64, f64)]) -> Vec<Vec3> {
    points.iter().map(|&(x, y)| Vec3::new(x, y, 0.0)).collect()
}

fn random(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The spline of ladder case 04/009.
fn hexagonal_spline() -> NurbsCurve {
    let points = flat(&[(20.0, 0.0), (10.0, 17.0), (-10.0, 17.0), (-20.0, 0.0), (-10.0, -17.0), (10.0, -17.0)]);
    NurbsCurve::through(&points, true).unwrap()
}

#[test]
fn bezier_curves_have_their_polynomial_values_and_area() {
    let c = NurbsCurve::bezier(flat(&[(40.0, 10.0), (30.0, 30.0), (10.0, 30.0), (0.0, 10.0)])).unwrap();
    for i in 0..=10 {
        let t = f64::from(i) / 10.0;
        let s = 1.0 - t;
        let p = Vec3::new(40.0 * s * s * s + 90.0 * s * s * t + 30.0 * s * t * t, 10.0 * (s * s * s + t * t * t) + 90.0 * s * t, 0.0);
        assert!(c.point(t).distance(p) < 1.0e-13);
    }
    // With the chord back at y = 10 it encloses 420, and with the 40 x 10 below it 820 (case 04/001 is 10 high: 8200).
    let base = 0.5 * (40.0 * 10.0);
    assert!((c.area_term() - base - 420.0).abs() < 1.0e-11, "{}", c.area_term());
    assert!(NurbsCurve::bezier(flat(&[(0.0, 0.0)])).is_err());
}

#[test]
fn arcs_are_on_their_circle_with_its_length_and_area() {
    let frame = Frame::from_xy(Vec3::new(1.0, -2.0, 3.0), Vec3::new(1.0, 1.0, 0.0), Vec3::Z).unwrap();
    for sweep in [0.3, FRAC_PI_2, -2.0, PI, 5.0, TAU, -TAU] {
        let c = NurbsCurve::arc(&frame, 7.5, 0.4, sweep).unwrap();
        for i in 0..=60 {
            let q = frame.to_local(c.point(f64::from(i) / 60.0));
            assert!((q.x.hypot(q.y) - 7.5).abs() < 1.0e-13 * 7.5 && q.z.abs() < 1.0e-13);
        }
        let end = frame.to_local(c.point(1.0));
        assert!((end - Vec3::new(7.5 * (0.4 + sweep).cos(), 7.5 * (0.4 + sweep).sin(), 0.0)).norm() < 1.0e-13);
        assert!((c.length() - 7.5 * sweep.abs()).abs() < 1.0e-11, "{sweep}: {}", c.length());
        assert_eq!(c.is_closed(), sweep.abs() == TAU);
        let sector = NurbsCurve::arc(&Frame::WORLD, 7.5, 0.4, sweep).unwrap().area_term();
        assert!((sector - 0.5 * 7.5 * 7.5 * sweep).abs() < 1.0e-11, "{sweep}: {sector}");
    }
    assert!(NurbsCurve::arc(&frame, 7.5, 0.0, 0.0).is_err() && NurbsCurve::arc(&frame, 7.5, 0.0, 7.0).is_err());
    assert!(NurbsCurve::arc(&frame, -1.0, 0.0, 1.0).is_err() && NurbsCurve::arc(&frame, f64::NAN, 0.0, 1.0).is_err());
}

#[test]
fn a_spline_goes_through_its_points_with_continuous_curvature() {
    let mut next = random(3);
    for closed in [false, true] {
        for n in 3..12 {
            let points: Vec<Vec3> = (0..n).map(|_| Vec3::new(next() * 50.0, next() * 50.0, next() * 50.0)).collect();
            let c = NurbsCurve::through(&points, closed).unwrap();
            let knots: Vec<f64> = c.pieces().iter().map(|b| b.from).chain([c.domain().1]).collect();
            assert_eq!(knots.len(), if closed { n + 1 } else { n });
            for (i, &t) in knots.iter().enumerate() {
                assert!(c.point(t).distance(points[i % n]) < 1.0e-12, "closed {closed}, {n} points, point {i}");
                let inner = i > 0 && i + 1 < knots.len();
                if inner || closed {
                    let h = 1.0e-7;
                    let before = if i > 0 { t - h } else { knots[knots.len() - 1] - h };
                    let after = if i + 1 < knots.len() { t + h } else { knots[0] + h };
                    let (a, b) = (c.derivatives(before, 2), c.derivatives(after, 2));
                    assert!(a[1].distance(b[1]) < 1.0e-5 && a[2].distance(b[2]) < 1.0e-5, "closed {closed}, {n} points, knot {i}");
                }
            }
            if !closed {
                let (a, b) = c.domain();
                assert!(c.derivatives(a, 2)[2].norm() < 1.0e-11 && c.derivatives(b, 2)[2].norm() < 1.0e-11);
            }
        }
    }
    // The area ladder case 04/009 is measured by, which is 10 high.
    let area = hexagonal_spline().area_term();
    assert!((area - 1_228.101_202_177_8).abs() < 1.0e-9, "{area}");
    // Points of a cubic without curvature at its ends give that cubic back, here a straight line at an even speed.
    let line = NurbsCurve::through(&flat(&[(0.0, 0.0), (1.0, 2.0), (3.0, 6.0)]), false).unwrap();
    assert!(line.point(5f64.sqrt() * 1.5).distance(Vec3::new(1.5, 3.0, 0.0)) < 1.0e-14);
    assert!(NurbsCurve::through(&flat(&[(0.0, 0.0), (0.0, 0.0), (1.0, 0.0)]), false).is_err());
    assert!(NurbsCurve::through(&flat(&[(0.0, 0.0), (1.0, 0.0)]), true).is_err());
}

#[test]
fn turned_cut_and_moved_curves_are_the_same_curve() {
    let c = hexagonal_spline();
    let (lo, hi) = c.domain();
    let back = c.reversed().unwrap();
    assert_eq!(back.domain(), (lo, hi));
    let (a, b) = (lo + 0.2 * (hi - lo), lo + 0.77 * (hi - lo));
    let part = c.part(a, b).unwrap();
    assert_eq!(part.domain(), (a, b));
    let by = Transform::rotation(Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, 1.0, 0.5), 1.1).unwrap();
    let moved = c.moved(&by).unwrap();
    for i in 0..=50 {
        let t = lo + (hi - lo) * f64::from(i) / 50.0;
        assert!(back.point(lo + hi - t).distance(c.point(t)) < 1.0e-12);
        assert!(moved.point(t).distance(by.point(c.point(t))) < 1.0e-12);
        if (a..=b).contains(&t) {
            assert!(part.point(t).distance(c.point(t)) < 1.0e-12, "{t}");
        }
    }
    let whole = c.part(lo, hi).unwrap();
    assert_eq!(whole.control_points().len(), c.control_points().len());
    // At a knot, and of a rational curve.
    let arc = NurbsCurve::arc(&Frame::WORLD, 2.0, 0.0, TAU).unwrap();
    let half = arc.part(0.25, 0.75).unwrap();
    assert!((half.length() - TAU).abs() < 1.0e-11 && half.point(0.25).distance(Vec3::new(0.0, 2.0, 0.0)) < 1.0e-14);
    assert!(c.part(b, a).is_err() && c.part(lo - 1.0, a).is_err() && c.part(f64::NAN, a).is_err());
}

#[test]
fn the_nearest_point_is_the_nearest_of_all() {
    let mut next = random(11);
    let circle = NurbsCurve::arc(&Frame::WORLD, 10.0, 0.0, TAU).unwrap();
    for _ in 0..200 {
        let p = Vec3::new(next() * 30.0 - 15.0, next() * 30.0 - 15.0, next() * 8.0 - 4.0);
        let near = circle.point(circle.nearest(p, 0.0, 1.0));
        let exact = Vec3::new(p.x, p.y, 0.0) * (10.0 / p.x.hypot(p.y));
        assert!(near.distance(exact) < 1.0e-11, "{p:?}");
    }
    for round in 0..40 {
        let points: Vec<Vec3> = (0..8).map(|_| Vec3::new(next() * 20.0, next() * 20.0, 0.0)).collect();
        let c = if round % 2 == 0 { NurbsCurve::through(&points, true) } else { NurbsCurve::bezier(points) }.unwrap();
        let (lo, hi) = c.domain();
        let p = Vec3::new(next() * 30.0 - 5.0, next() * 30.0 - 5.0, 0.0);
        let found = Curve::Nurbs(c.clone()).closest_point(p, lo, hi).unwrap();
        let sampled = (0..=20_000).map(|i| c.point(lo + (hi - lo) * f64::from(i) / 20_000.0).distance(p)).fold(f64::MAX, f64::min);
        assert!(found.distance <= sampled + 1.0e-12 && found.distance > sampled - 1.0e-3, "{} against {sampled}", found.distance);
        // A point of the curve is found where it is.
        let t = lo + (hi - lo) * next();
        assert!(c.point(c.nearest(c.point(t), lo, hi)).distance(c.point(t)) < 1.0e-12);
        // And within a part, at an end when the nearest is outside.
        let (a, b) = (lo + 0.4 * (hi - lo), lo + 0.6 * (hi - lo));
        assert!((a..=b).contains(&c.nearest(p, a, b)));
    }
}

#[test]
fn curves_that_cross_touch_stop_or_turn_a_corner_are_told() {
    let bezier = |points: &[(f64, f64)]| NurbsCurve::bezier(flat(points)).unwrap();
    // A loop, and the same end points without one.
    assert!(bezier(&[(0.0, 0.0), (30.0, 20.0), (-20.0, 20.0), (10.0, 0.0)]).meets_itself(1.0e-6));
    assert!(!bezier(&[(0.0, 0.0), (8.0, 20.0), (2.0, 20.0), (10.0, 0.0)]).meets_itself(1.0e-6));
    // Nearly closed, and closed: a drop.
    let drop = |end: f64| bezier(&[(0.0, 0.0), (20.0, 20.0), (-20.0, 20.0), (end, 0.0)]);
    assert!(!drop(-1.0e-3).meets_itself(1.0e-6) && drop(1.0e-3).meets_itself(1.0e-6) && !drop(0.0).meets_itself(1.0e-6));
    assert!(!hexagonal_spline().meets_itself(1.0e-6));
    assert!(!NurbsCurve::arc(&Frame::WORLD, 5.0, 0.0, TAU).unwrap().meets_itself(1.0e-6));
    let eight = flat(&[(10.0, 10.0), (-10.0, -10.0), (-10.0, 10.0), (10.0, -10.0)]);
    assert!(NurbsCurve::through(&eight, true).unwrap().meets_itself(1.0e-6));
    // Two parabolas 2e-3 apart, and 2e-7.
    let arch = |up: f64| bezier(&[(0.0, up), (5.0, 10.0 + up), (10.0, up)]);
    assert!(arch(0.0).meeting(&arch(2.0e-3), 1.0e-6, &[], 0.0).is_none());
    assert!(arch(0.0).meeting(&arch(2.0e-7), 1.0e-6, &[], 0.0).is_some());
    // Crossing twice; a crossing that is allowed is not told, and the other still is.
    let line = bezier(&[(0.0, 2.0), (10.0, 2.0)]);
    let (p, q) = arch(0.0).meeting(&line, 1.0e-6, &[], 0.0).unwrap();
    assert!(p.distance(q) < 2.0e-6 && (p.y - 2.0).abs() < 2.0e-6);
    let x = 5.0 - 15f64.sqrt();
    let allowed = [Vec3::new(x, 2.0, 0.0), Vec3::new(10.0 - x, 2.0, 0.0)];
    let (p, _) = arch(0.0).meeting(&line, 1.0e-6, &allowed[..1], 1.0e-4).unwrap();
    assert!(p.distance(allowed[1]) < 1.0e-5);
    assert!(arch(0.0).meeting(&line, 1.0e-6, &allowed, 1.0e-4).is_none());

    assert!((NurbsCurve::bezier(flat(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)])).unwrap().evenness() - 1.0).abs() < 1.0e-12);
    assert_eq!(bezier(&[(0.0, 0.0), (0.0, 0.0), (5.0, 5.0), (9.0, 0.0)]).evenness(), 0.0, "stops at its start");
    assert!(bezier(&[(0.0, 0.0), (10.0, 10.0), (0.0, 10.0), (10.0, 0.0)]).evenness() < 1.0e-9, "a cusp");
    let corner = NurbsCurve::new(1, vec![0.0, 0.0, 1.0, 2.0, 2.0], flat(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]), vec![1.0; 3]).unwrap();
    assert_eq!(corner.evenness(), 0.0);
    assert!(hexagonal_spline().evenness() > 0.5);
}

/// Every point of a surface, and its normal up to sign, against a surface with a closed form.
fn same_surface(s: &NurbsSurface, exact: &Surface) {
    let (du, dv) = (s.domain_u(), s.domain_v());
    for i in 0..=24 {
        for j in 0..=12 {
            let (u, v) = (du.0 + (du.1 - du.0) * f64::from(i) / 24.0, dv.0 + (dv.1 - dv.0) * f64::from(j) / 12.0);
            let d = s.derivatives(u, v, 1);
            let foot = exact.closest_point(d[0][0]).unwrap();
            assert!(foot.distance < 1.0e-12, "({u}, {v}) is {} off", foot.distance);
            let across = d[1][0].cross(d[0][1]);
            // A pole has no direction round it.
            if let (Some(n), Some(m)) = (across.normalized().filter(|_| across.norm() > 1.0e-9), exact.normal(foot.uv.x, foot.uv.y)) {
                assert!((n.dot(m).abs() - 1.0).abs() < 1.0e-9, "({u}, {v}): {n:?} against {m:?}");
            }
        }
    }
}

#[test]
fn extruded_ruled_and_revolved_surfaces_are_the_quadrics_they_should_be() {
    let up = |z: f64| Frame { origin: Vec3::new(0.0, 0.0, z), ..Frame::WORLD };
    let ring = |z: f64, r: f64| NurbsCurve::arc(&up(z), r, 0.0, TAU).unwrap();
    let cylinder = Surface::Cylinder(Cylinder::new(Frame::WORLD, 4.0).unwrap());
    same_surface(&NurbsSurface::extruded(&ring(0.0, 4.0), Vec3::new(0.0, 0.0, 9.0)).unwrap(), &cylinder);
    // From radius 6 at z = 0 to radius 2 at z = 8: a cone whose apex is at z = 12.
    let cone = Surface::Cone(Cone::new(up(12.0), 0.5f64.atan()).unwrap());
    same_surface(&NurbsSurface::ruled(&ring(0.0, 6.0), &ring(8.0, 2.0)).unwrap(), &cone);
    let frame = Frame::new(Vec3::new(3.0, 1.0, -2.0), Vec3::new(1.0, 2.0, 2.0), None).unwrap();
    let side = Frame::from_xy(frame.origin, frame.x, frame.z).unwrap();
    let meridian = NurbsCurve::arc(&side, 5.0, -FRAC_PI_2, PI).unwrap();
    let sphere = NurbsSurface::revolved(&meridian, &frame, TAU).unwrap();
    same_surface(&sphere, &Surface::Sphere(Sphere::new(frame, 5.0).unwrap()));
    let off = Frame { origin: side.origin + frame.x * 9.0, ..side };
    let torus = NurbsSurface::revolved(&NurbsCurve::arc(&off, 2.0, 0.0, TAU).unwrap(), &frame, 4.0).unwrap();
    same_surface(&torus, &Surface::Torus(Torus::new(frame, 9.0, 2.0).unwrap()));
    // The curves along the parameters: a meridian and a circle of latitude.
    let latitude = sphere.along_u(0.75).unwrap();
    assert!((latitude.length() - TAU * 5.0 * FRAC_PI_2.sin() * (PI / 4.0).cos()).abs() < 1.0e-10, "{}", latitude.length());
    assert!((sphere.along_v(0.3).unwrap().length() - 5.0 * PI).abs() < 1.0e-10);
    for i in 0..=10 {
        let t = f64::from(i) / 10.0;
        assert!(sphere.along_v(0.3).unwrap().point(t).distance(sphere.point(0.3, t)) < 1.0e-13);
    }
    assert!(NurbsSurface::ruled(&ring(0.0, 4.0), &NurbsCurve::arc(&up(1.0), 4.0, 0.0, 1.0).unwrap()).is_err());
    assert!(NurbsSurface::extruded(&ring(0.0, 4.0), Vec3::ZERO).is_err());
}
