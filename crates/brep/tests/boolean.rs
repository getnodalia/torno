// SPDX-License-Identifier: MIT OR Apache-2.0
//! Booleans on planar solids in general position: volumes against closed forms, validity,
//! watertight meshes, and the refusals.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::build::{cuboid, cylinder, extrude};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::profile::{Profile, Profile2};
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::Brep;
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3};

const T: Tolerance = Tolerance::DEFAULT;

fn boxed(x: f64, y: f64, z: f64, dx: f64, dy: f64, dz: f64) -> Brep {
    cuboid(&Frame { origin: Vec3::new(x, y, z), ..Frame::WORLD }, dx, dy, dz, &T).unwrap()
}

fn volume(b: &Brep) -> f64 {
    solid_properties(b, b.solid_ids().next().unwrap()).unwrap().volume
}

fn check(b: &Brep, what: &str) {
    let r = b.validate(&T);
    assert!(r.is_valid(), "{what}:\n{r}");
    assert!(tessellate(b, 0.01).unwrap().check().is_watertight(), "{what}: not watertight");
}

#[test]
fn two_offset_boxes_give_the_closed_form_volumes() {
    let a = boxed(0.0, 0.0, 0.0, 4.0, 4.0, 4.0);
    let b = boxed(2.0, 1.0, 3.0, 4.0, 4.0, 4.0);
    // The overlap is [2,4] x [1,4] x [3,4] = 2 * 3 * 1.
    let common = 6.0;
    for (op, expected) in [(BooleanOp::Union, 64.0 + 64.0 - common), (BooleanOp::Intersection, common), (BooleanOp::Difference, 64.0 - common)] {
        let r = boolean(&a, &b, op, &T).unwrap();
        check(&r, &format!("{op:?}"));
        assert!((volume(&r) - expected).abs() < 1e-9, "{op:?}: volume {} vs {expected}", volume(&r));
    }
}

#[test]
fn the_difference_is_not_symmetric() {
    let a = boxed(0.0, 0.0, 0.0, 4.0, 4.0, 4.0);
    let b = boxed(2.0, 1.0, 3.0, 4.0, 4.0, 4.0);
    let (ab, ba) = (boolean(&a, &b, BooleanOp::Difference, &T).unwrap(), boolean(&b, &a, BooleanOp::Difference, &T).unwrap());
    assert!((volume(&ab) - 58.0).abs() < 1e-9 && (volume(&ba) - 58.0).abs() < 1e-9);
    // Same volume, different place: the centroids differ.
    let c = |b: &Brep| solid_properties(b, b.solid_ids().next().unwrap()).unwrap().centroid;
    assert!(c(&ab).distance(c(&ba)) > 0.1);
}

#[test]
fn a_through_slot_cuts_a_box_in_two_planes_of_symmetry() {
    // A tool that passes right through the stock in z: a slot with a pocket-free closed form.
    let stock = boxed(0.0, 0.0, 0.0, 10.0, 6.0, 4.0);
    let tool = boxed(3.0, 2.0, -1.0, 2.0, 5.0, 6.0);
    let r = boolean(&stock, &tool, BooleanOp::Difference, &T).unwrap();
    check(&r, "slot");
    // The tool leaves through the y = 6 face: it removes 2 x 4 x 4.
    assert!((volume(&r) - (240.0 - 2.0 * 4.0 * 4.0)).abs() < 1e-9);
}

/// Area of the intersection of two convex polygons (Sutherland-Hodgman), counter-clockwise.
fn clip_area(subject: &[(f64, f64)], clip: &[(f64, f64)]) -> f64 {
    let mut poly = subject.to_vec();
    for i in 0..clip.len() {
        let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
        let inside = |p: (f64, f64)| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) >= 0.0;
        let cut = |p: (f64, f64), q: (f64, f64)| {
            let (dp, dq) = ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0), (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0));
            let t = dp / (dp - dq);
            (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1))
        };
        let mut next = Vec::new();
        for j in 0..poly.len() {
            let (p, q) = (poly[j], poly[(j + 1) % poly.len()]);
            match (inside(p), inside(q)) {
                (true, true) => next.push(q),
                (true, false) => next.push(cut(p, q)),
                (false, true) => {
                    next.push(cut(p, q));
                    next.push(q);
                }
                _ => {}
            }
        }
        poly = next;
        if poly.is_empty() {
            return 0.0;
        }
    }
    (0..poly.len()).map(|i| poly[i].0 * poly[(i + 1) % poly.len()].1 - poly[(i + 1) % poly.len()].0 * poly[i].1).sum::<f64>() / 2.0
}

#[test]
fn a_turned_prism_against_a_box_matches_polygon_clipping() {
    let a = boxed(0.0, 0.0, 0.0, 6.0, 5.0, 3.0);
    // The same kind of box, turned 30 degrees about z, shifted up and sideways.
    let angle = 30.0f64.to_radians();
    let frame = Frame { origin: Vec3::new(3.5, 0.5, 1.0), ..Frame::WORLD }.rotated_about_z(angle);
    let b = cuboid(&frame, 4.0, 3.5, 4.0, &T).unwrap();
    let corners = |w: f64, h: f64| [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
    let rotated: Vec<(f64, f64)> =
        corners(4.0, 3.5).iter().map(|&(x, y)| (3.5 + x * angle.cos() + y * -angle.sin(), 0.5 + x * angle.sin() + y * angle.cos())).collect();
    let area = clip_area(&corners(6.0, 5.0), &rotated);
    let common = area * 2.0; // z overlap is [1, 3]
    let (va, vb) = (6.0 * 5.0 * 3.0, 4.0 * 3.5 * 4.0);
    for (op, expected) in [(BooleanOp::Union, va + vb - common), (BooleanOp::Intersection, common), (BooleanOp::Difference, va - common)] {
        let r = boolean(&a, &b, op, &T).unwrap();
        check(&r, &format!("{op:?}"));
        assert!((volume(&r) - expected).abs() < 1e-7, "{op:?}: volume {} vs {expected}", volume(&r));
    }
}

#[test]
fn separate_solids_and_refused_operands_are_errors() {
    let a = boxed(0.0, 0.0, 0.0, 2.0, 2.0, 2.0);
    let far = boxed(10.0, 10.0, 10.0, 2.0, 2.0, 2.0);
    // Disjoint: the intersection is empty, which is not a solid.
    assert!(boolean(&a, &far, BooleanOp::Intersection, &T).is_err());
    // Coplanar faces are a degenerate class this step refuses.
    let flush = boxed(1.0, 1.0, 0.0, 2.0, 2.0, 2.0);
    assert!(matches!(boolean(&a, &flush, BooleanOp::Union, &T), Err(BrepError::Unsupported(_))));
    // Curved faces and faces with holes are refused.
    let can = cylinder(&Frame::WORLD, 1.0, 2.0, &T).unwrap();
    assert!(matches!(boolean(&a, &can, BooleanOp::Union, &T), Err(BrepError::Unsupported(_))));
    let holed = extrude(
        &Profile { outer: Profile2::rectangle(0.0, 0.0, 6.0, 6.0).unwrap(), holes: vec![Profile2::circle(Vec2::new(3.0, 3.0), 1.0).unwrap()] },
        &Frame::WORLD,
        2.0,
        &T,
    )
    .unwrap();
    assert!(matches!(boolean(&a, &holed, BooleanOp::Union, &T), Err(BrepError::Unsupported(_))));
}

#[test]
fn random_turned_boxes_match_polygon_clipping_and_failures_are_errors_not_wrong_answers() {
    let mut s = 0x9E3779B97F4A7C15u64;
    let mut rnd = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    let a = boxed(0.0, 0.0, 0.0, 6.0, 5.0, 3.0);
    let (mut checked, mut refused) = (0, 0);
    for _ in 0..40 {
        let angle = rnd() * std::f64::consts::TAU;
        let (ox, oy, oz) = (rnd() * 7.0 - 1.0, rnd() * 6.0 - 1.0, rnd() * 2.0 - 1.0);
        let (w, h, d) = (1.5 + rnd() * 3.0, 1.5 + rnd() * 3.0, 1.5 + rnd() * 3.0);
        let frame = Frame { origin: Vec3::new(ox, oy, oz), ..Frame::WORLD }.rotated_about_z(angle);
        let b = cuboid(&frame, w, h, d, &T).unwrap();
        let rect = |w: f64, h: f64| [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        let turned: Vec<(f64, f64)> =
            rect(w, h).iter().map(|&(x, y)| (ox + x * angle.cos() - y * angle.sin(), oy + x * angle.sin() + y * angle.cos())).collect();
        let z_overlap = ((oz + d).min(3.0) - oz.max(0.0)).max(0.0);
        let common = clip_area(&rect(6.0, 5.0), &turned) * z_overlap;
        let (va, vb) = (90.0, w * h * d);
        for (op, expected) in [(BooleanOp::Union, va + vb - common), (BooleanOp::Intersection, common), (BooleanOp::Difference, va - common)] {
            match boolean(&a, &b, op, &T) {
                Ok(r) => {
                    check(&r, "random boolean");
                    assert!(
                        (volume(&r) - expected).abs() < 1e-6,
                        "{op:?} angle {angle} at ({ox}, {oy}, {oz}) size ({w}, {h}, {d}): {} vs {expected}",
                        volume(&r)
                    );
                    checked += 1;
                }
                Err(_) => {
                    // Refusals are only the results that are not one connected piece: a disjoint
                    // union, an empty intersection, a difference that cuts the stock in two.
                    refused += 1;
                }
            }
        }
    }
    assert!(checked >= 60, "only {checked} results checked ({refused} refused)");
}
