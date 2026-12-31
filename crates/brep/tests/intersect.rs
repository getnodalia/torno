// SPDX-License-Identifier: MIT OR Apache-2.0
//! Intersection of analytic surfaces: every curve returned lies on both surfaces, and the
//! classification (empty, point, tangent, coincident) agrees with closed forms.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::BrepError;
use nodalia_brep::curve::Curve;
use nodalia_brep::intersect::{Branch, SurfaceIntersection, intersect};
use nodalia_brep::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};
use nodalia_brep::{Frame, Tolerance, Vec3};
use std::f64::consts::{FRAC_PI_4, FRAC_PI_6, TAU};

const T: Tolerance = Tolerance::DEFAULT;

fn frame(o: [f64; 3], z: [f64; 3]) -> Frame {
    Frame::new(Vec3::from_array(o), Vec3::from_array(z), None).unwrap()
}
fn plane(o: [f64; 3], z: [f64; 3]) -> Surface {
    Surface::Plane(Plane::new(frame(o, z)).unwrap())
}
fn sphere(o: [f64; 3], r: f64) -> Surface {
    Surface::Sphere(Sphere::new(frame(o, [0.0, 0.0, 1.0]), r).unwrap())
}
fn cylinder(o: [f64; 3], z: [f64; 3], r: f64) -> Surface {
    Surface::Cylinder(Cylinder::new(frame(o, z), r).unwrap())
}
fn cone(o: [f64; 3], z: [f64; 3], half: f64) -> Surface {
    Surface::Cone(Cone::new(frame(o, z), half).unwrap())
}

fn branches(r: SurfaceIntersection) -> Vec<Branch> {
    match r {
        SurfaceIntersection::Branches(b) => b,
        other => panic!("expected curves, got {other:?}"),
    }
}

/// Points along a curve: a whole period, or a stretch of a line.
fn samples(c: &Curve) -> Vec<Vec3> {
    let ts: Vec<f64> = match c {
        Curve::Line(_) => (0..=40).map(|i| -20.0 + i as f64).collect(),
        _ => (0..64).map(|i| TAU * i as f64 / 64.0).collect(),
    };
    ts.into_iter().map(|t| c.point(t)).collect()
}

/// Every sample of every branch lies on both surfaces to `1e-9`.
fn assert_on_both(a: &Surface, b: &Surface, bs: &[Branch]) {
    for br in bs {
        for p in samples(&br.curve) {
            for s in [a, b] {
                let d = s.closest_point(p).unwrap().distance;
                assert!(d < 1e-9, "{:?} at {p:?} is {d:e} from a surface", br.curve);
            }
        }
    }
}

fn both_orders(a: &Surface, b: &Surface) -> SurfaceIntersection {
    let ab = intersect(a, b, &T).unwrap();
    let ba = intersect(b, a, &T).unwrap();
    match (&ab, &ba) {
        (SurfaceIntersection::Branches(x), SurfaceIntersection::Branches(y)) => assert_eq!(x.len(), y.len(), "same number of curves either way"),
        _ => assert_eq!(std::mem::discriminant(&ab), std::mem::discriminant(&ba), "same class either way"),
    }
    ab
}

#[test]
fn two_planes_meet_in_a_line_or_are_parallel() {
    let a = plane([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]);
    let b = plane([0.0, 2.0, 0.0], [0.0, 1.0, 1.0]);
    let bs = branches(both_orders(&a, &b));
    assert_eq!(bs.len(), 1);
    assert_on_both(&a, &b, &bs);
    assert!(!bs[0].tangent);

    let same = plane([5.0, 5.0, 1.0], [0.0, 0.0, -1.0]);
    assert_eq!(both_orders(&a, &same), SurfaceIntersection::Coincident);
    let apart = plane([0.0, 0.0, 1.5], [0.0, 0.0, 1.0]);
    assert_eq!(both_orders(&a, &apart), SurfaceIntersection::Empty);
}

#[test]
fn plane_and_sphere_cover_cut_tangent_and_miss() {
    let s = sphere([0.0, 0.0, 0.0], 5.0);
    let cut = plane([0.0, 0.0, 3.0], [0.0, 0.0, 1.0]);
    let bs = branches(both_orders(&cut, &s));
    assert_on_both(&cut, &s, &bs);
    let Curve::Circle(c) = &bs[0].curve else { panic!("a circle") };
    assert!((c.radius - 4.0).abs() < 1e-12);

    let tangent = plane([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]);
    assert_eq!(both_orders(&tangent, &s), SurfaceIntersection::Point(Vec3::new(0.0, 0.0, 5.0)));
    let miss = plane([0.0, 0.0, 5.1], [0.0, 0.0, 1.0]);
    assert_eq!(both_orders(&miss, &s), SurfaceIntersection::Empty);
    // An inclined plane through the centre: a great circle.
    let great = plane([0.0, 0.0, 0.0], [1.0, 2.0, 3.0]);
    let bs = branches(both_orders(&great, &s));
    assert_on_both(&great, &s, &bs);
}

#[test]
fn plane_and_cylinder_in_every_orientation() {
    let c = cylinder([1.0, 2.0, 0.0], [0.0, 0.0, 1.0], 3.0);
    // Normal to the axis: a circle.
    let flat = plane([0.0, 0.0, 7.0], [0.0, 0.0, 1.0]);
    let bs = branches(both_orders(&flat, &c));
    assert_on_both(&flat, &c, &bs);
    assert!(matches!(bs[0].curve, Curve::Circle(_)));
    // Inclined at 45°: an ellipse with semi-axes r√2 and r.
    let slant = plane([1.0, 2.0, 4.0], [1.0, 0.0, 1.0]);
    let bs = branches(both_orders(&slant, &c));
    assert_on_both(&slant, &c, &bs);
    let Curve::Ellipse(e) = &bs[0].curve else { panic!("an ellipse") };
    assert!((e.major - 3.0 * 2.0_f64.sqrt()).abs() < 1e-12 && (e.minor - 3.0).abs() < 1e-12);
    // Parallel to the axis: two lines, one tangent line, nothing.
    let cut = plane([1.0, 3.0, 0.0], [0.0, 1.0, 0.0]);
    let bs = branches(both_orders(&cut, &c));
    assert_eq!(bs.len(), 2);
    assert_on_both(&cut, &c, &bs);
    let touch = plane([1.0, 5.0, 0.0], [0.0, 1.0, 0.0]);
    let bs = branches(both_orders(&touch, &c));
    assert!(bs.len() == 1 && bs[0].tangent);
    assert_on_both(&touch, &c, &bs);
    let away = plane([1.0, 5.5, 0.0], [0.0, 1.0, 0.0]);
    assert_eq!(both_orders(&away, &c), SurfaceIntersection::Empty);
}

#[test]
fn plane_and_cone_circle_ellipse_lines_and_the_apex() {
    let k = cone([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], FRAC_PI_6);
    let flat = plane([0.0, 0.0, 4.0], [0.0, 0.0, 1.0]);
    let bs = branches(both_orders(&flat, &k));
    assert_on_both(&flat, &k, &bs);
    let Curve::Circle(c) = &bs[0].curve else { panic!("a circle") };
    assert!((c.radius - 4.0 * FRAC_PI_6.tan()).abs() < 1e-12);
    // Below the apex too (the other nappe).
    let below = plane([0.0, 0.0, -4.0], [0.0, 0.0, 1.0]);
    assert_on_both(&below, &k, &branches(both_orders(&below, &k)));
    // A steep tilt (plane normal 20° off the axis): an ellipse.
    let n = [20.0_f64.to_radians().sin(), 0.0, 20.0_f64.to_radians().cos()];
    let tilted = plane([0.0, 0.0, 5.0], n);
    let bs = branches(both_orders(&tilted, &k));
    assert!(matches!(bs[0].curve, Curve::Ellipse(_)));
    assert_on_both(&tilted, &k, &bs);
    // Through the apex: the apex alone, a tangent line, two lines.
    let steep = plane([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    assert_eq!(both_orders(&steep, &k), SurfaceIntersection::Point(Vec3::ZERO));
    let along = plane([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let bs = branches(both_orders(&along, &k));
    assert_eq!(bs.len(), 2);
    assert_on_both(&along, &k, &bs);
    let tangent_plane = plane([0.0, 0.0, 0.0], [FRAC_PI_6.cos(), 0.0, -FRAC_PI_6.sin()]);
    let bs = branches(both_orders(&tangent_plane, &k));
    assert!(bs.len() == 1 && bs[0].tangent);
    assert_on_both(&tangent_plane, &k, &bs);
    // A plane parallel to the axis away from the apex cuts a hyperbola: refused, not faked.
    let hyper = plane([2.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    assert!(matches!(intersect(&hyper, &k, &T), Err(BrepError::Unsupported(_))));
}

#[test]
fn two_spheres_circle_tangent_nested_and_coincident() {
    let a = sphere([0.0, 0.0, 0.0], 5.0);
    let b = sphere([6.0, 0.0, 0.0], 4.0);
    let bs = branches(both_orders(&a, &b));
    assert_on_both(&a, &b, &bs);
    let Curve::Circle(c) = &bs[0].curve else { panic!("a circle") };
    // a = (36 + 25 − 16)/12 = 3.75, ρ² = 25 − 3.75².
    assert!((c.radius - (25.0 - 3.75_f64 * 3.75).sqrt()).abs() < 1e-12);
    assert_eq!(both_orders(&a, &sphere([9.0, 0.0, 0.0], 4.0)), SurfaceIntersection::Point(Vec3::new(5.0, 0.0, 0.0)));
    assert_eq!(both_orders(&a, &sphere([1.0, 0.0, 0.0], 4.0)), SurfaceIntersection::Point(Vec3::new(5.0, 0.0, 0.0)));
    assert_eq!(both_orders(&a, &sphere([1.0, 0.0, 0.0], 3.0)), SurfaceIntersection::Empty);
    assert_eq!(both_orders(&a, &sphere([20.0, 0.0, 0.0], 3.0)), SurfaceIntersection::Empty);
    assert_eq!(both_orders(&a, &sphere([0.0, 0.0, 0.0], 5.0)), SurfaceIntersection::Coincident);
    assert_eq!(both_orders(&a, &sphere([0.0, 0.0, 0.0], 4.0)), SurfaceIntersection::Empty);
}

#[test]
fn spheres_on_an_axis_meet_cylinders_and_cones_in_circles() {
    let c = cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 3.0);
    let s = sphere([0.0, 0.0, 2.0], 5.0);
    let bs = branches(both_orders(&s, &c));
    assert_eq!(bs.len(), 2);
    assert_on_both(&s, &c, &bs);
    let touching = sphere([0.0, 0.0, 2.0], 3.0);
    let bs = branches(both_orders(&touching, &c));
    assert!(bs.len() == 1 && bs[0].tangent);
    assert_eq!(both_orders(&sphere([0.0, 0.0, 2.0], 2.0), &c), SurfaceIntersection::Empty);

    let k = cone([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], FRAC_PI_4);
    let big = sphere([0.0, 0.0, 3.0], 2.5);
    let bs = branches(both_orders(&big, &k));
    assert_on_both(&big, &k, &bs);
    assert_eq!(bs.len(), 2);
    // Too small to reach the cone, and exactly reaching it (R = 3·sin 45°): one tangent circle.
    assert_eq!(both_orders(&sphere([0.0, 0.0, 3.0], 2.0), &k), SurfaceIntersection::Empty);
    let kiss = sphere([0.0, 0.0, 3.0], 3.0 * FRAC_PI_4.sin());
    let bs = branches(both_orders(&kiss, &k));
    assert!(bs.len() == 1 && bs[0].tangent);
    assert_on_both(&kiss, &k, &bs);
    // A sphere about the apex meets both nappes.
    let about_apex = sphere([0.0, 0.0, 0.0], 2.0);
    let bs = branches(both_orders(&about_apex, &k));
    assert_eq!(bs.len(), 2);
    assert_on_both(&about_apex, &k, &bs);
    // Beyond the cone's reach on the axis: nothing.
    let far = sphere([0.0, 0.0, 10.0], 2.0);
    assert_eq!(both_orders(&far, &k), SurfaceIntersection::Empty);
}

#[test]
fn cylinders_with_parallel_axes_meet_in_lines() {
    let a = cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 3.0);
    let b = cylinder([4.0, 0.0, 9.0], [0.0, 0.0, -1.0], 2.0);
    let bs = branches(both_orders(&a, &b));
    assert_eq!(bs.len(), 2);
    assert_on_both(&a, &b, &bs);
    let bs = branches(both_orders(&a, &cylinder([5.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0)));
    assert!(bs.len() == 1 && bs[0].tangent);
    let bs = branches(both_orders(&a, &cylinder([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0)));
    assert!(bs.len() == 1 && bs[0].tangent);
    assert_eq!(both_orders(&a, &cylinder([0.0, 0.0, 3.0], [0.0, 0.0, 1.0], 3.0)), SurfaceIntersection::Coincident);
    assert_eq!(both_orders(&a, &cylinder([0.0, 0.0, 3.0], [0.0, 0.0, 1.0], 2.0)), SurfaceIntersection::Empty);
    assert_eq!(both_orders(&a, &cylinder([6.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0)), SurfaceIntersection::Empty);
}

/// How many branches there are, whether all are space curves, and that they lie on both surfaces.
fn space_curves(a: &Surface, b: &Surface) -> usize {
    let bs = branches(both_orders(a, b));
    assert_on_both(a, b, &bs);
    assert!(bs.iter().all(|x| matches!(x.curve, Curve::Quartic(_)) && !x.tangent));
    bs.len()
}

#[test]
fn cylinders_with_axes_that_are_not_parallel_meet_in_ellipses_or_space_curves() {
    let a = cylinder([0.0, 0.0, 7.0], [0.0, 0.0, 1.0], 3.0);
    let across = |y: f64, r: f64| cylinder([5.0, y, 2.0], [1.0, 0.0, 0.4], r);
    // Right through: a curve on either side. Beside: one.
    assert_eq!(space_curves(&a, &across(0.5, 2.0)), 2);
    assert_eq!(space_curves(&a, &across(-0.5, 4.0)), 2);
    assert_eq!(space_curves(&a, &across(2.0, 2.0)), 1);
    assert_eq!(space_curves(&a, &across(-2.0, 2.0)), 1);
    assert_eq!(both_orders(&a, &across(5.1, 2.0)), SurfaceIntersection::Empty);
    // Touching from outside, where the common normal of the axes meets both.
    let SurfaceIntersection::Point(p) = both_orders(&a, &across(-5.0, 2.0)) else { panic!("a point") };
    assert!(p.distance(Vec3::new(0.0, -3.0, 0.0)) < 1e-9, "{p:?}");
    // Touching from inside: the curve crosses itself there.
    assert!(matches!(intersect(&a, &across(1.0, 2.0), &T), Err(BrepError::Unsupported(_))));
    // Equal ones with axes that cross: two ellipses with the radius as the short half axis.
    let bs = branches(both_orders(&a, &cylinder([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 3.0)));
    assert_on_both(&a, &cylinder([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 3.0), &bs);
    assert_eq!(bs.len(), 2);
    for b in &bs {
        let Curve::Ellipse(e) = &b.curve else { panic!("an ellipse") };
        assert!((e.major - 3.0 * 2f64.sqrt()).abs() < 1e-12 && (e.minor - 3.0).abs() < 1e-12);
    }
    let slanted = across(0.0, 3.0);
    let bs = branches(both_orders(&a, &slanted));
    assert_on_both(&a, &slanted, &bs);
    assert!(bs.len() == 2 && bs.iter().all(|b| matches!(b.curve, Curve::Ellipse(_))));
    // Almost parallel: refused, not taken for parallel.
    assert!(matches!(intersect(&a, &cylinder([1.0, 0.0, 0.0], [1e-5, 0.0, 1.0], 3.0), &T), Err(BrepError::Unsupported(_))));
}

#[test]
fn a_sphere_beside_the_axis_of_a_cylinder_meets_it_in_space_curves() {
    let c = cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 3.0);
    assert_eq!(space_curves(&sphere([1.0, 0.0, 0.0], 5.0), &c), 2);
    assert_eq!(space_curves(&sphere([1e-3, 0.0, 0.0], 5.0), &c), 2);
    assert_eq!(space_curves(&sphere([3.0, 1.0, 4.0], 2.0), &c), 1);
    // A small ball inside, one that touches the wall from there, and one that touches it from outside.
    assert_eq!(both_orders(&sphere([1.0, 0.0, 0.0], 1.0), &c), SurfaceIntersection::Empty);
    assert_eq!(both_orders(&sphere([6.0, 0.0, 0.0], 1.0), &c), SurfaceIntersection::Empty);
    for (x, r) in [(1.0, 2.0), (5.0, 2.0)] {
        let SurfaceIntersection::Point(p) = both_orders(&sphere([x, 0.0, 4.0], r), &c) else { panic!("a point") };
        assert!(p.distance(Vec3::new(3.0, 0.0, 4.0)) < 1e-9, "{p:?}");
    }
    // The ball's far side touches the wall across the axis.
    assert!(matches!(intersect(&sphere([1.0, 0.0, 0.0], 4.0), &c, &T), Err(BrepError::Unsupported(_))));
}

#[test]
fn a_cylinder_and_a_coaxial_cone_meet_in_two_circles() {
    let c = cylinder([0.0, 0.0, 5.0], [0.0, 0.0, 1.0], 2.0);
    let k = cone([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], FRAC_PI_4);
    let bs = branches(both_orders(&c, &k));
    assert_eq!(bs.len(), 2);
    assert_on_both(&c, &k, &bs);
    assert!(matches!(intersect(&c, &cone([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], FRAC_PI_4), &T), Err(BrepError::Unsupported(_))));
}

#[test]
fn unsupported_pairs_are_refused_and_hostile_input_is_an_error() {
    let t = Surface::Torus(Torus::new(Frame::WORLD, 5.0, 1.0).unwrap());
    assert!(matches!(intersect(&t, &plane([0.0; 3], [0.0, 0.0, 1.0]), &T), Err(BrepError::Unsupported(_))));
    // Hand-built surfaces with a non-finite or non-positive size are refused, never traversed.
    let bad = Surface::Sphere(Sphere { frame: Frame::WORLD, radius: f64::NAN });
    assert!(intersect(&bad, &sphere([0.0; 3], 1.0), &T).is_err());
    let zero = Surface::Cylinder(Cylinder { frame: Frame::WORLD, radius: 0.0 });
    assert!(intersect(&zero, &plane([0.0; 3], [0.0, 0.0, 1.0]), &T).is_err());
    let crooked = Surface::Plane(Plane { frame: Frame { origin: Vec3::ZERO, x: Vec3::X, y: Vec3::X, z: Vec3::Z } });
    assert!(intersect(&crooked, &plane([0.0; 3], [0.0, 0.0, 1.0]), &T).is_err());
    let bad_tol = Tolerance { linear: -1.0, angular: 1e-9 };
    assert!(intersect(&plane([0.0; 3], [0.0, 0.0, 1.0]), &plane([0.0; 3], [0.0, 1.0, 0.0]), &bad_tol).is_err());
}

#[test]
fn placement_does_not_change_the_answer() {
    // A sphere and a plane far from the origin, with a tilted frame: the circle still lies on both.
    let o = [1200.0, -800.0, 340.0];
    let s = sphere(o, 25.0);
    let p = plane([1200.0, -800.0, 350.0], [0.3, -0.5, 0.8]);
    let bs = branches(both_orders(&p, &s));
    assert_on_both(&p, &s, &bs);
    let c = cylinder(o, [0.2, 0.9, -0.4], 12.0);
    let p2 = plane([1210.0, -790.0, 345.0], [0.1, 0.2, 0.97]);
    let bs = branches(both_orders(&p2, &c));
    assert_on_both(&p2, &c, &bs);
}

/// A tiny xorshift generator, so the sweep is the same on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn vec(&mut self, scale: f64) -> [f64; 3] {
        [(self.next() - 0.5) * scale, (self.next() - 0.5) * scale, (self.next() - 0.5) * scale]
    }
    fn kind(&mut self) -> usize {
        (self.next() * 4.0) as usize % 4
    }
}

fn random_surface(rng: &mut Rng) -> Option<Surface> {
    let (kind, o, z) = (rng.kind(), rng.vec(20.0), rng.vec(2.0));
    let (size, angle) = (0.5 + rng.next() * 15.0, 0.1 + rng.next() * 1.3);
    if z.iter().all(|c| c.abs() < 1e-3) {
        return None;
    }
    Some(match kind {
        0 => plane(o, z),
        1 => sphere(o, size),
        2 => cylinder(o, z, size),
        _ => cone(o, z, angle),
    })
}

/// A deterministic sweep over random placements and sizes: nothing panics, and every curve that
/// comes back lies on both surfaces (the sweep's own check of the closed forms).
#[test]
fn a_random_sweep_never_panics_and_every_curve_lies_on_both_surfaces() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut curves = 0;
    for _ in 0..600 {
        let (Some(a), Some(b)) = (random_surface(&mut rng), random_surface(&mut rng)) else { continue };
        if let Ok(SurfaceIntersection::Branches(bs)) = intersect(&a, &b, &T) {
            curves += bs.len();
            assert_on_both(&a, &b, &bs);
        }
    }
    assert!(curves > 50, "the sweep exercised too few curves ({curves})");
}
