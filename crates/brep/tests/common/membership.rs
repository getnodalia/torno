// SPDX-License-Identifier: MIT OR Apache-2.0
//! Boolean operations judged by point membership: the volume common to two solids of any shape, from a
//! function that says which points are inside each, without the kernel.

#![allow(dead_code)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::Brep;
use nodalia_brep::{Frame, Tolerance, Vec3};

const T: Tolerance = Tolerance::DEFAULT;

/// A solid, its volume by a closed form, and whether a point of the common local frame is inside.
pub struct Operand {
    pub brep: Brep,
    pub volume: f64,
    pub inside: Box<dyn Fn(Vec3) -> bool>,
}

pub fn volume(b: &Brep) -> f64 {
    b.solid_ids().map(|s| solid_properties(b, s).unwrap().volume).sum()
}

/// The volume of the points inside both within `reach` of `center`, over `n` by `n`
/// parallel lines. A line is looked at in `4n` places and every change between two of them is bisected.
pub fn common(a: &Operand, b: &Operand, center: Vec3, reach: f64, n: usize) -> f64 {
    let f = Frame::new(center, Vec3::new(0.31, -0.52, 0.79), Some(Vec3::new(0.77, 0.6, 0.1))).unwrap();
    let r = reach;
    let step = 2.0 * r / n as f64;
    let steps = 4 * n;
    let mut sum = 0.0;
    for i in 0..n {
        for j in 0..n {
            let (x, y) = (-r + step * (i as f64 + 0.5), -r + step * (j as f64 + 0.5));
            let inside = |z: f64| {
                let p = f.to_world(Vec3::new(x, y, z));
                (a.inside)(p) && (b.inside)(p)
            };
            let at = |k: usize| -r + 2.0 * r * k as f64 / steps as f64;
            let mut was = false;
            for k in 1..=steps {
                let is = inside(at(k));
                if is != was {
                    let (mut lo, mut hi) = (at(k - 1), at(k));
                    for _ in 0..30 {
                        let mid = 0.5 * (lo + hi);
                        if inside(mid) == was { lo = mid } else { hi = mid }
                    }
                    sum += if is { -lo } else { lo };
                }
                was = is;
            }
        }
    }
    sum * step * step
}

/// [`judge_near`] for solids within the cube of half side `reach` about the origin.
pub fn judge(a: &Operand, b: &Operand, reach: f64, what: &str) -> Vec<String> {
    judge_near(a, b, Vec3::ZERO, reach * 3f64.sqrt(), what)
}

/// All three operations on solids that have nothing in common farther than `reach` from `center`. Every result must be valid, with a watertight mesh, and the three must agree on the
/// common volume to a billionth; that volume must be the one of [`common`]. Returns the refusals.
pub fn judge_near(a: &Operand, b: &Operand, center: Vec3, reach: f64, what: &str) -> Vec<String> {
    assert!((volume(&a.brep) / a.volume - 1.0).abs() < 1e-9, "{what}: first operand");
    assert!((volume(&b.brep) / b.volume - 1.0).abs() < 1e-9, "{what}: second operand");
    let (coarse, fine) = (common(a, b, center, reach, 40), common(a, b, center, reach, 80));
    let small = a.volume.min(b.volume);
    let slack = 4.0 * (fine - coarse).abs() + 6e-3 * small;
    let mut refused = Vec::new();
    let mut measured = Vec::new();
    for op in [BooleanOp::Union, BooleanOp::Intersection, BooleanOp::Difference] {
        let r = match boolean(&a.brep, &b.brep, op, &T) {
            Ok(r) => r,
            Err(e) if e.to_string().contains("empty") => {
                let left = if op == BooleanOp::Difference { a.volume - fine } else { fine };
                assert!(op != BooleanOp::Union && left < slack, "{what}: {op:?} came out empty with {left} left");
                continue;
            }
            Err(e) => {
                refused.push(format!("{what}: {op:?}: {e}"));
                continue;
            }
        };
        let report = r.validate(&T);
        assert!(report.is_valid(), "{what}: {op:?}: {report}");
        let mesh = tessellate(&r, 0.02).unwrap_or_else(|e| panic!("{what}: {op:?}: {e}"));
        assert!(mesh.check().is_watertight(), "{what}: {op:?}: {:?}", mesh.check());
        let v = volume(&r);
        assert!((mesh.volume() - v).abs() < 0.02 * mesh.area(), "{what}: {op:?}: mesh {} is not {v}", mesh.volume());
        measured.push(match op {
            BooleanOp::Union => a.volume + b.volume - v,
            BooleanOp::Intersection => v,
            _ => a.volume - v,
        });
    }
    for m in &measured {
        assert!((m - fine).abs() < slack, "{what}: common volume {m} is not {fine} (coarser {coarse})");
        assert!((m - measured[0]).abs() < 1e-8 * (a.volume + b.volume), "{what}: the operations disagree: {measured:?}");
    }
    refused
}
