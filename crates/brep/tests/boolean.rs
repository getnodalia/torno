// SPDX-License-Identifier: MIT OR Apache-2.0
//! Booleans: volumes against closed forms, clipping, cell counting and integration over lines
//! (coplanar, tangent, touching and chained cases included), validity, watertight meshes, and the
//! refusals.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::build::{cuboid, cylinder, extrude, torus};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::profile::{Profile, Profile2};
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::Brep;
use nodalia_brep::{BrepError, Frame, Tolerance, Vec2, Vec3};

#[path = "common/solids.rs"]
mod solids;
use solids::{Outcome, Shape, Solid, judge, pair};

const T: Tolerance = Tolerance::DEFAULT;

fn boxed(x: f64, y: f64, z: f64, dx: f64, dy: f64, dz: f64) -> Brep {
    cuboid(&Frame { origin: Vec3::new(x, y, z), ..Frame::WORLD }, dx, dy, dz, &T).unwrap()
}

fn volume(b: &Brep) -> f64 {
    b.solid_ids().map(|s| solid_properties(b, s).unwrap().volume).sum()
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
fn empty_results_and_operands_that_cannot_be_taken_are_errors() {
    let a = boxed(0.0, 0.0, 0.0, 2.0, 2.0, 2.0);
    let far = boxed(10.0, 10.0, 10.0, 2.0, 2.0, 2.0);
    // Nothing in common, everything cut away, or only a face in common: no solid.
    assert!(matches!(boolean(&a, &far, BooleanOp::Intersection, &T), Err(BrepError::Degenerate(_))));
    assert!(matches!(boolean(&a, &a, BooleanOp::Difference, &T), Err(BrepError::Degenerate(_))));
    assert!(matches!(boolean(&a, &boxed(2.0, 0.0, 0.0, 2.0, 2.0, 2.0), BooleanOp::Intersection, &T), Err(BrepError::Degenerate(_))));
    let ring = torus(&Frame::WORLD, 3.0, 1.0, &T).unwrap();
    for op in OPS {
        assert!(matches!(boolean(&a, &ring, op, &T), Err(BrepError::Unsupported(_))));
        assert!(matches!(boolean(&ring, &a, op, &T), Err(BrepError::Unsupported(_))));
    }
    // A pipe that crosses a wider one and touches the inside of its wall: their common curve crosses itself.
    let pipe = |axis: Vec3, y: f64, r: f64| cylinder(&Frame::new(axis * -4.0 + Vec3::Y * y, axis, None).unwrap(), r, 8.0, &T).unwrap();
    assert!(matches!(boolean(&pipe(Vec3::X, 0.0, 2.0), &pipe(Vec3::Z, 1.0, 1.0), BooleanOp::Union, &T), Err(BrepError::Unsupported(_))));
    // An operand without a solid is refused, not read as empty space.
    assert!(matches!(boolean(&a, &Brep::new(), BooleanOp::Union, &T), Err(BrepError::Invalid(_))));
}

fn counts(b: &Brep) -> (usize, usize, usize, usize) {
    (b.solid_count(), b.face_count(), b.edge_count(), b.vertex_count())
}

#[test]
fn flush_faces_merge_whichever_way_they_look() {
    let a = boxed(0.0, 0.0, 0.0, 2.0, 2.0, 2.0);
    // Same orientation: tops and bottoms are one plane each.
    let r = boolean(&a, &boxed(1.0, 1.0, 0.0, 2.0, 2.0, 2.0), BooleanOp::Union, &T).unwrap();
    check(&r, "flush union");
    assert_eq!(counts(&r), (1, 10, 24, 16));
    assert!((volume(&r) - 14.0).abs() < 1e-12);
    // Opposite orientation: the shared wall disappears.
    let r = boolean(&a, &boxed(2.0, 0.0, 0.0, 3.0, 2.0, 2.0), BooleanOp::Union, &T).unwrap();
    check(&r, "end to end");
    assert_eq!(counts(&r), (1, 6, 12, 8));
    // A solid with itself is itself.
    for op in [BooleanOp::Union, BooleanOp::Intersection] {
        assert_eq!(counts(&boolean(&a, &a, op, &T).unwrap()), (1, 6, 12, 8));
    }
}

#[test]
fn pieces_that_only_touch_are_separate_solids() {
    let a = boxed(0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
    for (what, b) in [("apart", [3.0, 3.0, 3.0]), ("a corner", [1.0, 1.0, 1.0]), ("an edge", [1.0, 1.0, 0.0])] {
        let r = boolean(&a, &boxed(b[0], b[1], b[2], 1.0, 1.0, 1.0), BooleanOp::Union, &T).unwrap();
        check(&r, what);
        assert_eq!(counts(&r), (2, 12, 24, 16), "{what}");
    }
    // A slot through the whole stock leaves two solids.
    let r = boolean(&boxed(0.0, 0.0, 0.0, 9.0, 3.0, 3.0), &boxed(3.0, -1.0, 0.0, 3.0, 5.0, 3.0), BooleanOp::Difference, &T).unwrap();
    check(&r, "two halves");
    assert_eq!(counts(&r), (2, 12, 24, 16));
}

#[test]
fn a_solid_that_touches_itself_along_an_edge_is_one_valid_solid() {
    // Two cubes that share an edge, held together by a plate over both: the edge is there twice.
    let two = boolean(&boxed(0.0, 0.0, 0.0, 1.0, 1.0, 1.0), &boxed(1.0, 1.0, 0.0, 1.0, 1.0, 1.0), BooleanOp::Union, &T).unwrap();
    let r = boolean(&two, &boxed(0.0, 0.0, 1.0, 2.0, 2.0, 1.0), BooleanOp::Union, &T).unwrap();
    check(&r, "touching legs");
    assert_eq!(r.solid_count(), 1);
    assert!((volume(&r) - 6.0).abs() < 1e-12);
    // With a plate below too, both ends of the edge are inside the part's own surface.
    let r = boolean(&r, &boxed(0.0, 0.0, -1.0, 2.0, 2.0, 1.0), BooleanOp::Union, &T).unwrap();
    check(&r, "touching pillars");
    assert_eq!(r.solid_count(), 1);
    assert!((volume(&r) - 10.0).abs() < 1e-12);
}

#[test]
fn cavities_islands_and_holes_are_built_and_used_again() {
    let stock = boxed(0.0, 0.0, 0.0, 9.0, 9.0, 9.0);
    let hollow = boolean(&stock, &boxed(1.0, 1.0, 1.0, 7.0, 7.0, 7.0), BooleanOp::Difference, &T).unwrap();
    check(&hollow, "hollow");
    assert_eq!((hollow.solid_count(), hollow.shell_count(), hollow.face_count()), (1, 2, 12));
    // An island in the cavity, itself hollow.
    let island = boolean(&boxed(3.0, 3.0, 3.0, 3.0, 3.0, 3.0), &boxed(4.0, 4.0, 4.0, 1.0, 1.0, 1.0), BooleanOp::Difference, &T).unwrap();
    let nested = boolean(&hollow, &island, BooleanOp::Union, &T).unwrap();
    check(&nested, "nested");
    assert_eq!((nested.solid_count(), nested.shell_count()), (2, 4));
    assert!((volume(&nested) - (729.0 - 343.0 + 27.0 - 1.0)).abs() < 1e-9);
    // A square hole down through everything, then a bar put back through it.
    let drilled = boolean(&nested, &boxed(4.0, 4.0, -1.0, 1.0, 1.0, 11.0), BooleanOp::Difference, &T).unwrap();
    check(&drilled, "drilled");
    assert!((volume(&drilled) - (729.0 - 343.0 + 27.0 - 1.0 - 4.0)).abs() < 1e-9);
    let barred = boolean(&drilled, &boxed(4.0, 4.0, 0.0, 1.0, 1.0, 9.0), BooleanOp::Union, &T).unwrap();
    check(&barred, "barred");
    assert_eq!(barred.solid_count(), 1);
    assert!((volume(&barred) - (729.0 - 343.0 + 27.0 + 4.0)).abs() < 1e-9);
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
                Err(e) => {
                    // The only refusal is the empty result of solids that have nothing in common.
                    assert!(expected < 1e-6, "{op:?} refused: {e}");
                    refused += 1;
                }
            }
        }
    }
    assert!(checked >= 100, "only {checked} results checked ({refused} refused)");
}

/// xorshift, so that every run tests the same configurations.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n as u64) as usize
    }
}

const OPS: [BooleanOp; 3] = [BooleanOp::Union, BooleanOp::Intersection, BooleanOp::Difference];

fn combine(op: BooleanOp, a: bool, b: bool) -> bool {
    match op {
        BooleanOp::Union => a || b,
        BooleanOp::Intersection => a && b,
        BooleanOp::Difference => a && !b,
    }
}

/// How the integer grid of a test sits in space.
#[derive(Clone, Copy)]
struct Placement {
    frame: Frame,
    unit: f64,
}

/// The world, a grid whose steps are not representable, and two turned and shifted ones.
fn placements() -> Vec<Placement> {
    let turned = |o: Vec3, z: Vec3, x: Vec3| Frame::new(o, z, Some(x)).unwrap();
    vec![
        Placement { frame: Frame::WORLD, unit: 1.0 },
        Placement { frame: Frame { origin: Vec3::new(0.3, -0.7, 1.1), ..Frame::WORLD }, unit: 0.1 },
        Placement { frame: turned(Vec3::new(12.7, -3.1, 41.9), Vec3::new(0.3, -0.5, 0.8), Vec3::new(1.0, 0.2, 0.1)), unit: 7.3 },
        Placement { frame: turned(Vec3::new(-800.0, 1500.0, 333.3), Vec3::new(-0.61, 0.17, -0.4), Vec3::new(0.0, 1.0, 0.33)), unit: 1.0 / 3.0 },
    ]
}

const N: usize = 6;

/// The unit cells of an `N`-cube, filled or not: the independent account of what a result is.
#[derive(Clone)]
struct Cells(Vec<bool>);

impl Cells {
    fn block(lo: [usize; 3], hi: [usize; 3]) -> Cells {
        let inside = |c: [usize; 3]| (0..3).all(|k| lo[k] <= c[k] && c[k] < hi[k]);
        Cells((0..N * N * N).map(|i| inside([i % N, i / N % N, i / (N * N)])).collect())
    }
    fn op(&self, o: &Cells, op: BooleanOp) -> Cells {
        Cells(self.0.iter().zip(&o.0).map(|(&a, &b)| combine(op, a, b)).collect())
    }
    /// Whether the cell is filled; everything outside the grid is empty.
    fn at(&self, c: [i64; 3]) -> bool {
        c.iter().all(|&x| (0..N as i64).contains(&x)) && self.0[c[0] as usize + N * (c[1] as usize + N * c[2] as usize)]
    }
    fn volume(&self) -> usize {
        self.0.iter().filter(|&&f| f).count()
    }
    /// Every cell of the grid and a margin of one.
    fn all() -> impl Iterator<Item = [i64; 3]> {
        let r = || -1..=N as i64;
        r().flat_map(move |z| r().flat_map(move |y| r().map(move |x| [x, y, z])))
    }
    fn step(c: [i64; 3], k: usize, d: i64) -> [i64; 3] {
        let mut n = c;
        n[k] += d;
        n
    }
    fn area(&self) -> usize {
        Cells::all().map(|c| (0..3).filter(|&k| self.at(c) != self.at(Cells::step(c, k, 1))).count()).sum()
    }
    /// The number of pieces of filled (or empty) cells joined through whole cell faces.
    fn pieces(&self, filled: bool) -> usize {
        let mut seen = std::collections::HashSet::new();
        let mut n = 0;
        for start in Cells::all().filter(|&c| self.at(c) == filled) {
            if !seen.insert(start) {
                continue;
            }
            n += 1;
            let mut stack = vec![start];
            while let Some(c) = stack.pop() {
                for k in 0..3 {
                    for d in [-1, 1] {
                        let m = Cells::step(c, k, d);
                        if m.iter().all(|x| (-1..=N as i64).contains(x)) && self.at(m) == filled && seen.insert(m) {
                            stack.push(m);
                        }
                    }
                }
            }
        }
        n
    }
    /// The number of flat faces: patches of the boundary joined through cell edges in one plane, facing one way.
    fn faces(&self) -> usize {
        let mut n = 0;
        for k in 0..3 {
            let patch = |c: [i64; 3]| (self.at(c), self.at(Cells::step(c, k, 1)));
            let mut seen = std::collections::HashSet::new();
            for start in Cells::all().filter(|&c| patch(c).0 != patch(c).1) {
                if !seen.insert(start) {
                    continue;
                }
                n += 1;
                let mut stack = vec![start];
                while let Some(c) = stack.pop() {
                    for j in (0..3).filter(|&j| j != k) {
                        for d in [-1, 1] {
                            let m = Cells::step(c, j, d);
                            if patch(m) == patch(c) && seen.insert(m) {
                                stack.push(m);
                            }
                        }
                    }
                }
            }
        }
        n
    }
    /// The number of corners, or nothing when the boundary touches itself at an edge or a point
    /// (then how it is split into faces and vertices is a matter of convention).
    fn vertices(&self) -> Option<usize> {
        let mut n = 0;
        for c in Cells::all() {
            // The eight cells around the far corner of `c`.
            let around: Vec<bool> = (0..8).map(|i| self.at([c[0] + (i & 1), c[1] + (i >> 1 & 1), c[2] + (i >> 2)])).collect();
            for filled in [false, true] {
                let Some(start) = (0..8).find(|&i| around[i] == filled) else { continue };
                let mut reached = 1u32 << start;
                for _ in 0..8 {
                    for (i, &full) in around.iter().enumerate() {
                        if full == filled && (0..3).any(|k| reached >> (i ^ (1 << k)) & 1 == 1) {
                            reached |= 1 << i;
                        }
                    }
                }
                if (0..8).any(|i| around[i] == filled && reached >> i & 1 == 0) {
                    return None;
                }
            }
            if (0..3).all(|k| (0..8usize).any(|i| around[i] != around[i ^ (1 << k)])) {
                n += 1;
            }
        }
        Some(n)
    }
}

/// The box between two grid points, built from a corner chosen by `turn` with the axes that start there.
fn grid_box(p: &Placement, lo: [usize; 3], hi: [usize; 3], turn: usize) -> Brep {
    let f = &p.frame;
    let size = |k: usize| (hi[k] - lo[k]) as f64 * p.unit;
    let (l, h) = (lo.map(|x| x as f64 * p.unit), hi.map(|x| x as f64 * p.unit));
    // Turned half a turn about one axis, or a third of a turn about the diagonal.
    let (corner, x, y, d) = match turn {
        0 => ([l[0], l[1], l[2]], f.x, f.y, [size(0), size(1), size(2)]),
        1 => ([h[0], h[1], l[2]], -f.x, -f.y, [size(0), size(1), size(2)]),
        2 => ([l[0], h[1], h[2]], f.x, -f.y, [size(0), size(1), size(2)]),
        _ => ([l[0], l[1], l[2]], f.y, f.z, [size(1), size(2), size(0)]),
    };
    let origin = f.to_world(Vec3::new(corner[0], corner[1], corner[2]));
    cuboid(&Frame::from_xy(origin, x, y).unwrap(), d[0], d[1], d[2], &T).unwrap()
}

fn random_block(rng: &mut Rng) -> ([usize; 3], [usize; 3]) {
    let (mut lo, mut hi) = ([0; 3], [0; 3]);
    for k in 0..3 {
        let a = rng.below(N);
        let b = a + 1 + rng.below(N - a);
        (lo[k], hi[k]) = (a, b);
    }
    (lo, hi)
}

/// Validity, watertightness, volume and area of a result, and of its mesh.
fn check_measures(r: &Brep, volume: f64, area: f64, what: &dyn Fn() -> String) {
    let report = r.validate(&T);
    assert!(report.is_valid(), "{}:\n{report}", what());
    let (v, a) = r.solid_ids().map(|s| solid_properties(r, s).unwrap()).fold((0.0, 0.0), |(v, a), p| (v + p.volume, a + p.area));
    assert!((v - volume).abs() < 1e-7 * volume, "{}: volume {v}, want {volume}", what());
    assert!((a - area).abs() < 1e-7 * area, "{}: area {a}, want {area}", what());
    let mesh = tessellate(r, 0.01).unwrap_or_else(|e| panic!("{}: {e}", what()));
    assert!(mesh.check().is_watertight(), "{}: {:?}", what(), mesh.check());
    assert!((mesh.volume() - volume).abs() < 1e-7 * volume, "{}: mesh volume {}, want {volume}", what(), mesh.volume());
    assert!((mesh.area() - area).abs() < 1e-7 * area, "{}: mesh area {}, want {area}", what(), mesh.area());
}

/// Check a result against its cells: measures, the number of solids and voids, and (when the
/// boundary does not touch itself) the number of faces and vertices.
fn check_cells(r: &Brep, cells: &Cells, unit: f64, what: &dyn Fn() -> String) -> bool {
    check_measures(r, cells.volume() as f64 * unit.powi(3), cells.area() as f64 * unit * unit, what);
    assert_eq!(r.solid_count(), cells.pieces(true), "{}: solids", what());
    match cells.vertices() {
        Some(v) => {
            assert_eq!(r.shell_count() + 1, cells.pieces(true) + cells.pieces(false), "{}: shells", what());
            assert_eq!((r.face_count(), r.vertex_count()), (cells.faces(), v), "{}: faces and vertices", what());
            false
        }
        None => {
            assert!(r.face_count() >= cells.faces(), "{}: faces", what());
            true
        }
    }
}

#[test]
fn random_integer_boxes_in_chains_match_cell_counting() {
    let mut rng = Rng(0x5DEE_CE66_D1CE_4E5B);
    let (mut checked, mut touching, mut empty) = (0, 0, 0);
    for round in 0..400 {
        for p in placements() {
            let (lo, hi) = random_block(&mut rng);
            let mut log = format!("round {round}: {lo:?}-{hi:?}");
            let mut cells = Cells::block(lo, hi);
            let mut solid = grid_box(&p, lo, hi, rng.below(4));
            for _ in 0..5 {
                // Mostly unions and differences: intersections empty a chain quickly.
                let op = OPS[[0, 0, 0, 1, 2, 2, 2][rng.below(7)]];
                let (lo, hi) = random_block(&mut rng);
                let tool = grid_box(&p, lo, hi, rng.below(4));
                let next = cells.op(&Cells::block(lo, hi), op);
                let before = std::mem::take(&mut log);
                log = format!("{before}, {op:?} {lo:?}-{hi:?}");
                match boolean(&solid, &tool, op, &T) {
                    Ok(r) => {
                        touching += usize::from(check_cells(&r, &next, p.unit, &|| log.clone()));
                        checked += 1;
                        (solid, cells) = (r, next);
                    }
                    Err(BrepError::Degenerate(_)) if next.volume() == 0 => {
                        empty += 1;
                        log = before;
                    }
                    Err(e) => panic!("{log}: refused: {e}"),
                }
            }
        }
    }
    println!("{checked} results checked ({touching} of them touch themselves), {empty} empty, none refused");
    assert!(checked > 7000 && touching > 500);
}

#[test]
fn random_cell_soups_with_many_contacts_combine_exactly() {
    // Both operands are unions of small boxes, so they have several solids, holes, voids and contacts.
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    let (mut checked, mut touching) = (0, 0);
    for round in 0..60 {
        for p in placements() {
            let mut soup = || {
                let mut cells = Cells(vec![false; N * N * N]);
                let mut solid: Option<Brep> = None;
                for _ in 0..7 {
                    let lo = [rng.below(4), rng.below(4), rng.below(4)];
                    let hi = lo.map(|x| x + 1 + rng.below(2));
                    let block = grid_box(&p, lo, hi, rng.below(4));
                    cells = cells.op(&Cells::block(lo, hi), BooleanOp::Union);
                    solid = Some(match solid {
                        Some(s) => boolean(&s, &block, BooleanOp::Union, &T).unwrap(),
                        None => block,
                    });
                }
                (solid.unwrap(), cells)
            };
            let ((a, ca), (b, cb)) = (soup(), soup());
            for op in OPS {
                let want = ca.op(&cb, op);
                match boolean(&a, &b, op, &T) {
                    Ok(r) => {
                        touching += usize::from(check_cells(&r, &want, p.unit, &|| format!("round {round} {op:?}")));
                        checked += 1;
                    }
                    Err(e) => assert_eq!(want.volume(), 0, "round {round} {op:?} refused: {e}"),
                }
            }
        }
    }
    println!("{checked} results checked ({touching} of them touch themselves), none refused");
    assert!(checked > 600);
}

/// A right-angled wedge on the grid: half of a square block, cut along a diagonal of the square.
#[derive(Clone, Copy, Debug)]
struct Wedge {
    lo: [i64; 3],
    side: i64,
    length: i64,
    /// The axis the triangle is extruded along; the triangle is in the next two axes.
    axis: usize,
    /// Which corner of the square has the right angle.
    corner: usize,
}

impl Wedge {
    fn triangle(&self) -> [(i64, i64); 3] {
        let (a, b, s) = (self.lo[(self.axis + 1) % 3], self.lo[(self.axis + 2) % 3], self.side);
        let square = [(a, b), (a + s, b), (a + s, b + s), (a, b + s)];
        [square[self.corner], square[(self.corner + 1) % 4], square[(self.corner + 3) % 4]]
    }
    fn contains(&self, p: [f64; 3]) -> bool {
        let q = (p[(self.axis + 1) % 3], p[(self.axis + 2) % 3]);
        let t = self.triangle().map(|(x, y)| (x as f64, y as f64));
        let left = |i: usize| {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0) > 0.0
        };
        let along = p[self.axis] - self.lo[self.axis] as f64;
        (0.0..self.length as f64).contains(&along) && left(0) && left(1) && left(2)
    }
    fn build(&self, p: &Placement) -> Brep {
        let axes = [p.frame.x, p.frame.y, p.frame.z];
        let origin = p.frame.origin + axes[self.axis] * (self.lo[self.axis] as f64 * p.unit);
        let frame = Frame::from_xy(origin, axes[(self.axis + 1) % 3], axes[(self.axis + 2) % 3]).unwrap();
        let points = self.triangle().map(|(x, y)| Vec2::new(x as f64 * p.unit, y as f64 * p.unit));
        extrude(&Profile::new(Profile2::polygon(&points).unwrap()), &frame, self.length as f64 * p.unit, &T).unwrap()
    }
}

/// Points in the middle of the 24 equal tetrahedra into which the diagonal planes cut every unit cell.
fn tetrahedra() -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for i in 0..(N * N * N) {
        let c = [i % N, i / N % N, i / (N * N)].map(|x| x as f64 + 0.5);
        for (a, b) in [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)] {
            for (s, t) in [(0.4, 0.2), (0.4, -0.2), (-0.4, 0.2), (-0.4, -0.2)] {
                let mut p = c;
                p[a] += s;
                p[b] += t;
                out.push(p);
            }
        }
    }
    out
}

#[test]
fn random_wedges_with_diagonal_faces_match_cell_counting() {
    let mut rng = Rng(0x0DDB_1A5E_5BAD_5EED);
    let points = tetrahedra();
    let (mut checked, mut empty) = (0, 0);
    for round in 0..150 {
        for p in placements() {
            let mut wedge = || {
                let (side, length) = (1 + rng.below(4), 1 + rng.below(5));
                let axis = rng.below(3);
                let mut lo = [0; 3];
                for (k, slot) in lo.iter_mut().enumerate() {
                    *slot = rng.below(N + 1 - if k == axis { length } else { side }) as i64;
                }
                (Wedge { lo, side: side as i64, length: length as i64, axis, corner: rng.below(4) }, rng.below(5))
            };
            let (first, _) = wedge();
            let mut log = format!("round {round}: {first:?}");
            let mut solid = first.build(&p);
            let mut filled: Vec<bool> = points.iter().map(|&q| first.contains(q)).collect();
            for _ in 0..4 {
                let (tool, pick) = wedge();
                let op = OPS[[0, 0, 1, 2, 2][pick]];
                let next: Vec<bool> = filled.iter().zip(&points).map(|(&f, &q)| combine(op, f, tool.contains(q))).collect();
                let volume = next.iter().filter(|&&f| f).count() as f64 / 24.0 * p.unit.powi(3);
                match boolean(&solid, &tool.build(&p), op, &T) {
                    Ok(r) => {
                        log = format!("{log}, {op:?} {tool:?}");
                        let area = r.solid_ids().map(|s| solid_properties(&r, s).unwrap().area).sum();
                        check_measures(&r, volume, area, &|| log.clone());
                        checked += 1;
                        (solid, filled) = (r, next);
                    }
                    Err(BrepError::Degenerate(_)) if volume == 0.0 => empty += 1,
                    Err(e) => panic!("{log}, {op:?} {tool:?}: refused: {e}"),
                }
            }
        }
    }
    println!("{checked} results checked, {empty} empty, none refused");
    assert!(checked > 1800);
}

/// A box turned any way in space: its frame and size.
struct Turned {
    frame: Frame,
    size: [f64; 3],
}

impl Turned {
    fn build(&self) -> Brep {
        cuboid(&self.frame, self.size[0], self.size[1], self.size[2], &T).unwrap()
    }
    /// The six faces, counter-clockwise seen from outside, each with its outward normal.
    fn faces(&self) -> Vec<(Vec<Vec3>, Vec3)> {
        let f = &self.frame;
        let axes = [f.x, f.y, f.z];
        let mut out = Vec::new();
        for k in 0..3 {
            let (u, v) = (axes[(k + 1) % 3] * self.size[(k + 1) % 3], axes[(k + 2) % 3] * self.size[(k + 2) % 3]);
            let far = f.origin + axes[k] * self.size[k];
            out.push((vec![far, far + u, far + u + v, far + v], axes[k]));
            out.push((vec![f.origin, f.origin + v, f.origin + u + v, f.origin + u], -axes[k]));
        }
        out
    }
}

/// The volume two turned boxes have in common: the faces of each clipped by the half-spaces of the other.
fn common_volume(a: &Turned, b: &Turned) -> f64 {
    let mut six = 0.0;
    for (one, other) in [(a, b), (b, a)] {
        for (mut poly, _) in one.faces() {
            for (face, normal) in other.faces() {
                let height = |p: Vec3| (p - face[0]).dot(normal);
                let mut next = Vec::new();
                for i in 0..poly.len() {
                    let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
                    let (hp, hq) = (height(p), height(q));
                    if hp <= 0.0 {
                        next.push(p);
                    }
                    if (hp <= 0.0) != (hq <= 0.0) {
                        next.push(p.lerp(q, hp / (hp - hq)));
                    }
                }
                poly = next;
            }
            for i in 2..poly.len() {
                six += poly[0].dot(poly[i - 1].cross(poly[i]));
            }
        }
    }
    six / 6.0
}

#[test]
fn boxes_turned_any_way_match_clipping_by_half_spaces() {
    let mut rng = Rng(0xFEED_5EED_1357_2468);
    let (mut checked, mut empty) = (0, 0);
    for round in 0..400 {
        let mut unit = |lo: f64, hi: f64| lo + (hi - lo) * rng.below(1 << 30) as f64 / (1u64 << 30) as f64;
        let mut turned = || {
            let z = Vec3::new(unit(-1.0, 1.0), unit(-1.0, 1.0), unit(-1.0, 1.0));
            let frame = Frame::new(Vec3::new(unit(-2.0, 2.0), unit(-2.0, 2.0), unit(-2.0, 2.0)), z, None).unwrap().rotated_about_z(unit(0.0, 6.0));
            Turned { frame, size: [unit(1.0, 5.0), unit(1.0, 5.0), unit(1.0, 5.0)] }
        };
        let (a, b) = (turned(), turned());
        let common = common_volume(&a, &b);
        let (va, vb) = (a.size.iter().product::<f64>(), b.size.iter().product::<f64>());
        for (op, want) in [(BooleanOp::Union, va + vb - common), (BooleanOp::Intersection, common), (BooleanOp::Difference, va - common)] {
            match boolean(&a.build(), &b.build(), op, &T) {
                Ok(r) => {
                    check(&r, "turned boxes");
                    assert!((volume(&r) - want).abs() < 1e-9 * (va + vb), "round {round} {op:?}: volume {} vs {want}", volume(&r));
                    checked += 1;
                }
                Err(BrepError::Degenerate(_)) if want < 1e-9 => empty += 1,
                Err(e) => panic!("round {round} {op:?}: refused: {e}"),
            }
        }
    }
    println!("{checked} results checked, {empty} empty, none refused");
    assert!(checked > 900);
}

#[test]
fn boxes_almost_on_the_grid_are_right_or_refused() {
    // Offsets below, at and above the linear tolerance (1e-6), where "the same point" is decided.
    let mut rng = Rng(0xABCD_EF01_2345_6789);
    for size in [1e-12, 1e-9, 1e-7, 4e-7, 1e-6, 2e-6, 5e-6, 1e-5, 1e-3] {
        let (mut right, mut refused, mut empty) = (0, 0, 0);
        for round in 0..150 {
            let p = placements()[[0, 2][round % 2]];
            let mut off = || Vec3::new(rng.below(3) as f64 - 1.0, rng.below(3) as f64 - 1.0, rng.below(3) as f64 - 1.0) * size;
            let shifted = Placement { frame: Frame { origin: p.frame.origin + off(), ..p.frame }, unit: p.unit };
            let ((lo, hi), (lo2, hi2)) = (random_block(&mut rng), random_block(&mut rng));
            for op in OPS {
                let want = Cells::block(lo, hi).op(&Cells::block(lo2, hi2), op).volume() as f64 * p.unit.powi(3);
                match boolean(&grid_box(&p, lo, hi, rng.below(4)), &grid_box(&shifted, lo2, hi2, rng.below(4)), op, &T) {
                    Ok(r) => {
                        check(&r, "almost on the grid");
                        // The shift moves faces of at most 6 x 6 units each.
                        let slack = 6.0 * 36.0 * p.unit * p.unit * (size + 2e-6);
                        assert!((volume(&r) - want).abs() <= slack, "{size:e} round {round} {op:?}: {} vs {want}", volume(&r));
                        right += 1;
                    }
                    Err(BrepError::Degenerate(_)) if want == 0.0 => empty += 1,
                    Err(e) => {
                        // Refusing is allowed only where the offset is about the tolerance itself.
                        assert!((9e-7..9e-6).contains(&size), "{size:e} round {round} {op:?}: {e}");
                        refused += 1;
                    }
                }
            }
        }
        println!("offset {size:e}: {right} right, {empty} empty, {refused} refused");
    }
}

/// `n` random pairs of a kind, all three operations on each. Nothing may be wrong or invalid; what is refused has
/// to be a hyperbola, or to lie within `1e-5 mm` (but not exactly) of touching. Returns the results built and the
/// refusals near a contact.
fn curved_pairs(kind: &str, n: u64) -> (usize, usize) {
    let (mut good, mut near, mut crossed) = (0, 0, 0);
    for seed in 1..=n {
        let mut rng = solids::Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (a, b, nudges) = pair(kind, &mut rng).unwrap();
        let close = nudges.iter().any(|&x| x > 0.0 && x < 5.0e-5);
        for (op, outcome) in judge(&a, &b).unwrap_or_else(|e| panic!("{kind} {seed}: {e}\n{a:?}\n{b:?}")) {
            match outcome {
                Outcome::Good => good += 1,
                Outcome::Empty => {}
                Outcome::Refused(e) if kind.starts_with("cone") && e.contains("hyperbola") => {}
                // Contact from inside at one point: exactly there the common curve crosses itself.
                Outcome::Refused(e) if e.contains("touch at one point and cross elsewhere") => {
                    // Two offsets can also make up for each other.
                    let level = nudges.iter().any(|&x| x < 2.0e-6) || nudges.windows(2).any(|w| (w[0] - w[1]).abs() < 2.0e-6);
                    assert!(level, "{kind} {seed}: {op:?} refused: {e}\n{a:?}\n{b:?}");
                    crossed += 1;
                }
                Outcome::Refused(e) => {
                    assert!(close, "{kind} {seed}: {op:?} refused: {e}\n{a:?}\n{b:?}");
                    near += 1;
                }
            }
        }
    }
    println!("{kind}: {good} results checked, {near} refused near a contact, {crossed} with a curve that crosses itself");
    (good, near)
}

#[test]
fn random_parallel_cylinders_and_boxes_match_integration() {
    let (good, near) = curved_pairs("parallel", 150);
    assert!(good > 400 && near == 0, "{good} {near}");
}

#[test]
fn random_parallel_cylinders_that_touch_or_almost_do_match_integration() {
    let (good, near) = curved_pairs("parallel-tangent", 200);
    assert!(good > 450 && near <= 30, "{good} {near}");
}

#[test]
fn random_cylinders_at_any_angle_to_a_box_match_integration() {
    let (good, near) = curved_pairs("cylinder", 150);
    assert!(good > 440 && near == 0, "{good} {near}");
}

#[test]
fn random_cylinders_tangent_or_almost_tangent_to_a_box_match_integration() {
    let (good, near) = curved_pairs("cylinder-tangent", 200);
    assert!(good > 480 && near <= 30, "{good} {near}");
}

#[test]
fn random_balls_with_balls_boxes_and_coaxial_cylinders_match_integration() {
    let (good, near) = curved_pairs("ball", 150);
    assert!(good > 400 && near == 0, "{good} {near}");
}

#[test]
fn random_balls_that_touch_or_almost_do_match_integration() {
    let (good, near) = curved_pairs("ball-tangent", 200);
    assert!(good > 450 && near <= 30, "{good} {near}");
}

#[test]
fn random_cylinders_across_each_other_match_integration() {
    let (good, near) = curved_pairs("crossing", 200);
    assert!(good > 550 && near == 0, "{good} {near}");
}

#[test]
fn random_cylinders_across_each_other_that_almost_touch_match_integration() {
    let (good, near) = curved_pairs("crossing-tangent", 200);
    assert!(good > 400 && near <= 60, "{good} {near}");
}

#[test]
fn random_balls_beside_the_axis_of_a_cylinder_match_integration() {
    let (good, near) = curved_pairs("ball-beside", 200);
    assert!(good > 550 && near == 0, "{good} {near}");
}

#[test]
fn random_balls_that_almost_touch_a_cylinder_match_integration() {
    let (good, near) = curved_pairs("ball-beside-tangent", 200);
    assert!(good > 400 && near <= 60, "{good} {near}");
}

#[test]
fn random_cones_with_boxes_and_coaxial_solids_match_integration() {
    let (good, near) = curved_pairs("cone", 200);
    assert!(good > 400 && near == 0, "{good} {near}");
}

#[test]
fn random_cones_that_almost_touch_match_integration() {
    let (good, near) = curved_pairs("cone-tangent", 200);
    assert!(good > 400 && near <= 30, "{good} {near}");
}

/// The area common to two discs of radii `r` and `s` with their centres `d` apart.
fn lens(r: f64, s: f64, d: f64) -> f64 {
    if d >= r + s {
        return 0.0;
    }
    if d <= (r - s).abs() {
        return std::f64::consts::PI * r.min(s).powi(2);
    }
    let a = ((d * d + r * r - s * s) / (2.0 * d * r)).acos();
    let b = ((d * d + s * s - r * r) / (2.0 * d * s)).acos();
    r * r * (a - a.sin() * a.cos()) + s * s * (b - b.sin() * b.cos())
}

#[test]
fn curved_overlaps_with_closed_forms_match_to_a_billionth() {
    use std::f64::consts::PI;
    let mut rng = solids::Rng(0x5EED_CAFE_0011_2233);
    let up = |x: f64, z: f64| Frame { origin: Vec3::new(x, 0.0, z), ..Frame::WORLD };
    let (mut built, mut most) = (0, 0.0f64);
    for i in 0..240 {
        let (r, s) = (rng.within(0.5, 3.0), rng.within(0.5, 3.0));
        let d = (r - s).abs() + rng.within(0.01, 0.99) * (r + s - (r - s).abs());
        let (a, b, common) = match i % 4 {
            // Two balls.
            0 => {
                let v = PI * (r + s - d).powi(2) * (d * d + 2.0 * d * (r + s) - 3.0 * (r - s).powi(2)) / (12.0 * d);
                (Solid { frame: up(0.0, 0.0), shape: Shape::Ball(r) }, Solid { frame: up(d, 0.0), shape: Shape::Ball(s) }, v)
            }
            // Two parallel cylinders.
            1 => {
                let (h, z) = (rng.within(1.0, 4.0), rng.within(0.1, 0.9));
                let (a, b) = (Shape::Round(r, r, h), Shape::Round(s, s, h));
                (Solid { frame: up(0.0, 0.0), shape: a }, Solid { frame: up(d, z * h), shape: b }, lens(r, s, d) * h * (1.0 - z))
            }
            // A ball on the axis of a longer, thinner cylinder.
            2 => {
                let q = r * rng.within(0.1, 0.95);
                let v = 4.0 / 3.0 * PI * (r.powi(3) - (r * r - q * q).powf(1.5));
                (Solid { frame: up(0.0, 0.0), shape: Shape::Ball(r) }, Solid { frame: up(0.0, -4.0), shape: Shape::Round(q, q, 9.0) }, v)
            }
            // A cone and a cylinder on one axis.
            _ => {
                let (h, q) = (rng.within(1.0, 5.0), r * rng.within(0.1, 0.9));
                let at = h * (1.0 - q / r);
                let v = PI * q * q * (at + (h - at) / 3.0);
                (Solid { frame: up(0.0, 0.0), shape: Shape::Round(r, 0.0, h) }, Solid { frame: up(0.0, -1.0), shape: Shape::Round(q, q, 7.0) }, v)
            }
        };
        let by = rng.frame();
        let (a, b) = (a.moved(&by), b.moved(&by));
        for (op, expected) in
            [(BooleanOp::Union, a.volume() + b.volume() - common), (BooleanOp::Intersection, common), (BooleanOp::Difference, a.volume() - common)]
        {
            let out = boolean(&a.build(), &b.build(), op, &T).unwrap_or_else(|e| panic!("{i} {op:?}: {e}\n{a:?}\n{b:?}"));
            let off = (volume(&out) - expected).abs() / (a.volume() + b.volume());
            assert!(off < 1.0e-9, "{i} {op:?}: off by {off:e}\n{a:?}\n{b:?}");
            most = most.max(off);
            built += 1;
        }
    }
    println!("closed forms: {built} results, at most {most:e} off");
}

/// `∫ f(x) dx` from `a` to `b`, for an integrand that behaves like a root at both ends: Simpson's rule in the angle
/// `φ` with `x = mid + half·sin φ`.
fn between_roots(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let (mid, half, n) = (0.5 * (a + b), 0.5 * (b - a), 4000);
    let g = |i: i32| {
        let phi = std::f64::consts::PI * (f64::from(i) / f64::from(n) - 0.5);
        f(mid + half * phi.sin()) * half * phi.cos()
    };
    let sum: f64 = (1..n).map(|i| g(i) * if i % 2 == 1 { 4.0 } else { 2.0 }).sum();
    sum * std::f64::consts::PI / f64::from(n) / 3.0
}

#[test]
fn cylinders_and_balls_across_a_cylinder_match_a_plane_integral_to_a_billionth() {
    use std::f64::consts::PI;
    let mut rng = solids::Rng(0x1CEB_00DA_4455_6677);
    let (mut built, mut most) = (0, 0.0f64);
    let half_chord = |r: f64, x: f64| ((r - x) * (r + x)).max(0.0).sqrt();
    for i in 0..160 {
        let (r, s) = (rng.within(0.5, 3.0), rng.within(0.5, 3.0));
        // The second right through the first, or the other way round, or beside it; every tenth pair equal and level.
        let d = rng.within(0.02, 0.98) * (r + s);
        let first = Solid { frame: Frame { origin: Vec3::new(0.0, 0.0, -40.0), ..Frame::WORLD }, shape: Shape::Round(r, r, 80.0) };
        let (second, common) = if i % 2 == 0 {
            let (s, d) = if i % 10 == 0 { (r, 0.0) } else { (s, d) };
            let angle = rng.within(0.3, PI - 0.3);
            let axis = Vec3::new(0.0, angle.sin(), angle.cos());
            // The slice at `x` is a parallelogram.
            let v = between_roots((-r).max(d - s), r.min(d + s), |x| 4.0 * half_chord(r, x) * half_chord(s, x - d) / angle.sin());
            (Solid { frame: Frame::new(Vec3::X * d - axis * 40.0, axis, None).unwrap(), shape: Shape::Round(s, s, 80.0) }, v)
        } else {
            // The slice at `x` is a disc cut by two chords, or the whole disc.
            let slice = |x: f64| {
                let (disc, w) = (half_chord(s, x - d), half_chord(r, x));
                if disc <= w { PI * disc * disc } else { 2.0 * (w * half_chord(disc, w) + disc * disc * (w / disc).asin()) }
            };
            let (lo, hi) = ((-r).max(d - s), r.min(d + s));
            let split = ((r * r - s * s + d * d) / (2.0 * d)).clamp(lo, hi);
            let v = between_roots(lo, split, slice) + between_roots(split, hi, slice);
            (Solid { frame: Frame::new(Vec3::X * d, rng.direction(), None).unwrap(), shape: Shape::Ball(s) }, v)
        };
        let by = rng.frame();
        let (a, b) = (first.moved(&by), second.moved(&by));
        for op in [BooleanOp::Union, BooleanOp::Intersection, BooleanOp::Difference] {
            let expected = match op {
                BooleanOp::Union => a.volume() + b.volume() - common,
                BooleanOp::Intersection => common,
                _ => a.volume() - common,
            };
            let out = boolean(&a.build(), &b.build(), op, &T).unwrap_or_else(|e| panic!("{i} {op:?}: {e}\n{a:?}\n{b:?}"));
            let off = (volume(&out) - expected).abs() / (a.volume() + b.volume());
            assert!(off < 1.0e-9, "{i} {op:?}: off by {off:e}\n{a:?}\n{b:?}");
            most = most.max(off);
            built += 1;
        }
    }
    println!("plane integrals: {built} results, at most {most:e} off");
}

#[test]
fn a_cut_that_passes_near_the_pole_of_a_ball_has_the_right_volume() {
    // The longitude of the common circle turns by almost half a turn within a small part of it.
    let (r, s, d) = (0.75, 0.755, 0.11);
    let lens = std::f64::consts::PI * (r + s - d) * (r + s - d) * (d * d + 2.0 * d * (r + s) - 3.0 * (r - s) * (r - s)) / (12.0 * d);
    for tilt in [0.0, 0.05, 0.12, 0.2, 0.5] {
        let axis = Vec3::new(f64::sin(tilt), 0.0, f64::cos(tilt));
        let a = Solid { frame: Frame::new(Vec3::ZERO, axis, None).unwrap(), shape: Shape::Ball(r) };
        let b = Solid { frame: Frame::new(Vec3::new(d, 0.0, 0.0), axis, None).unwrap(), shape: Shape::Ball(s) };
        let out = boolean(&a.build(), &b.build(), BooleanOp::Intersection, &T).unwrap();
        assert!((volume(&out) - lens).abs() < 1.0e-10, "{tilt}: {} is not {lens}", volume(&out));
    }
}

#[test]
fn results_with_curved_faces_are_operands_again() {
    let (mut built, mut refused) = (0, Vec::new());
    for seed in 1..=80u64 {
        let mut rng = solids::Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (a, b, _) = pair("parallel", &mut rng).unwrap();
        // A box across the first two, turned like the first about their common axis or in no relation to them.
        let (at, _) = a.reach();
        let frame = if seed % 2 == 0 { Frame { origin: at, ..a.frame } } else { Frame { origin: at, ..rng.frame() } };
        let c = Solid { frame, shape: Shape::Cuboid(rng.within(1.0, 5.0), rng.within(1.0, 5.0), rng.within(1.0, 5.0)) };
        let measure = |n: usize| {
            let v = |s: &[Solid]| solids::common_volume(s, n);
            (v(&[a, b]), v(&[a, c]), v(&[b, c]), v(&[a, b, c]))
        };
        let of = |(ab, ac, bc, abc): (f64, f64, f64, f64)| {
            let both = a.volume() + b.volume() - ab;
            (both - (ac + bc - abc), both + c.volume() - (ac + bc - abc))
        };
        let (coarse, fine) = (of(measure(200)), of(measure(400)));
        let ab = boolean(&a.build(), &b.build(), BooleanOp::Union, &T).unwrap();
        for (op, expected, rough) in [(BooleanOp::Difference, fine.0, coarse.0), (BooleanOp::Union, fine.1, coarse.1)] {
            let what = format!("{seed} {op:?}\n{a:?}\n{b:?}\n{c:?}");
            match boolean(&ab, &c.build(), op, &T) {
                Ok(out) => {
                    check(&out, &what);
                    let slack = 6.0 * (expected - rough).abs() + 1.0e-4 * (a.volume() + b.volume());
                    assert!((volume(&out) - expected).abs() < slack, "{what}: {} is not {expected} ± {slack:.1e}", volume(&out));
                    built += 1;
                }
                Err(BrepError::Degenerate(_)) if expected.abs() < 1.0e-3 => {}
                Err(e) => refused.push(format!("{e}: {what}")),
            }
        }
    }
    assert!(refused.is_empty() && built > 150, "{built} built, refused: {refused:#?}");
}
