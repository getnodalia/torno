// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids whose volume is known independently of the kernel, for the random tests of curved booleans.
//!
//! A [`Solid`] is convex, so a line meets it in one interval that has a closed form. Integrating what an
//! operation leaves of those intervals over a grid of parallel lines gives the volume of any
//! combination without touching the kernel.

#![allow(dead_code)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::Brep;
use nodalia_brep::{BrepError, Frame, Tolerance, Vec3, build};
use std::f64::consts::{PI, TAU};

pub const T: Tolerance = Tolerance::DEFAULT;

/// A small seeded generator (xorshift).
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 20) % n
    }
    pub fn within(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn pick(&mut self, from: &[f64]) -> f64 {
        from[self.below(from.len() as u64) as usize]
    }
    pub fn direction(&mut self) -> Vec3 {
        let (z, a) = (self.within(-1.0, 1.0), self.within(0.0, TAU));
        let r = (1.0 - z * z).sqrt();
        Vec3::new(r * a.cos(), r * a.sin(), z)
    }
    /// A placement anywhere, turned any way.
    pub fn frame(&mut self) -> Frame {
        let origin = Vec3::new(self.within(-50.0, 50.0), self.within(-50.0, 50.0), self.within(-50.0, 50.0));
        let (z, x) = (self.direction(), self.direction());
        Frame::new(origin, z, Some(x)).unwrap()
    }
}

/// `f` seen from `outer`: a frame given in the coordinates of another.
pub fn placed(outer: &Frame, f: &Frame) -> Frame {
    let turn = |v: Vec3| outer.to_world(v) - outer.origin;
    Frame { origin: outer.to_world(f.origin), x: turn(f.x), y: turn(f.y), z: turn(f.z) }
}

#[derive(Debug, Clone, Copy)]
pub enum Shape {
    /// Extents from the origin of the frame.
    Cuboid(f64, f64, f64),
    /// Radii at the bottom and the top, and the height.
    Round(f64, f64, f64),
    Ball(f64),
}

#[derive(Debug, Clone, Copy)]
pub struct Solid {
    pub frame: Frame,
    pub shape: Shape,
}

impl Solid {
    pub fn build(&self) -> Brep {
        match self.shape {
            Shape::Cuboid(x, y, z) => build::cuboid(&self.frame, x, y, z, &T),
            Shape::Round(a, b, h) if a == b => build::cylinder(&self.frame, a, h, &T),
            Shape::Round(a, b, h) => build::cone(&self.frame, a, b, h, &T),
            Shape::Ball(r) => build::sphere(&self.frame, r, &T),
        }
        .unwrap()
    }

    pub fn moved(&self, by: &Frame) -> Solid {
        Solid { frame: placed(by, &self.frame), shape: self.shape }
    }

    pub fn volume(&self) -> f64 {
        match self.shape {
            Shape::Cuboid(x, y, z) => x * y * z,
            Shape::Round(a, b, h) => PI * h * (a * a + a * b + b * b) / 3.0,
            Shape::Ball(r) => 4.0 / 3.0 * PI * r.powi(3),
        }
    }

    /// The centre and radius of a ball around it.
    pub fn reach(&self) -> (Vec3, f64) {
        match self.shape {
            Shape::Cuboid(x, y, z) => (self.frame.to_world(Vec3::new(x, y, z) * 0.5), 0.5 * Vec3::new(x, y, z).norm()),
            Shape::Round(a, b, h) => (self.frame.to_world(Vec3::Z * (0.5 * h)), a.max(b).hypot(0.5 * h)),
            Shape::Ball(r) => (self.frame.origin, r),
        }
    }

    /// The part of the line `p + t d` inside, or an empty interval.
    pub fn along(&self, p: Vec3, d: Vec3) -> (f64, f64) {
        let o = self.frame.to_local(p);
        let e = self.frame.to_local(self.frame.origin + d);
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut slab = |o: f64, e: f64, a: f64, b: f64| {
            if e == 0.0 {
                if o < a || o > b {
                    hi = f64::NEG_INFINITY;
                }
                return;
            }
            let (s, t) = ((a - o) / e, (b - o) / e);
            lo = lo.max(s.min(t));
            hi = hi.min(s.max(t));
        };
        // a t² + 2 b t + c ≤ 0
        let quadratic = match self.shape {
            Shape::Cuboid(x, y, z) => {
                slab(o.x, e.x, 0.0, x);
                slab(o.y, e.y, 0.0, y);
                slab(o.z, e.z, 0.0, z);
                None
            }
            Shape::Ball(r) => Some((e.dot(e), o.dot(e), o.dot(o) - r * r)),
            Shape::Round(r0, r1, h) => {
                slab(o.z, e.z, 0.0, h);
                let k = (r1 - r0) / h;
                let r = r0 + k * o.z;
                Some((e.x * e.x + e.y * e.y - k * k * e.z * e.z, o.x * e.x + o.y * e.y - k * e.z * r, o.x * o.x + o.y * o.y - r * r))
            }
        };
        if let Some((a, b, c)) = quadratic {
            let disc = b * b - a * c;
            if disc <= 0.0 {
                // No crossing: all of the line is inside a double cone, or none of it.
                return if a < 0.0 { (lo, hi) } else { (0.0, 0.0) };
            }
            let root = disc.sqrt();
            let (s, t) = ((-b - root) / a, (-b + root) / a);
            if a > 0.0 {
                lo = lo.max(s);
                hi = hi.min(t);
            } else {
                // Inside a double cone everywhere but between the roots; the slab picks one side.
                let (s, t) = (s.min(t), s.max(t));
                let (left, right) = (hi.min(s) - lo, hi - lo.max(t));
                if left > right { hi = hi.min(s) } else { lo = lo.max(t) }
            }
        }
        if hi > lo { (lo, hi) } else { (0.0, 0.0) }
    }
}

/// The volume common to all of `solids`, integrated over a grid of `n` by `n` lines, turned at random.
pub fn common_volume(solids: &[Solid], n: usize) -> f64 {
    let (c, r) = solids.iter().map(Solid::reach).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    let f = Frame::new(c, Vec3::new(0.31, -0.52, 0.79), Some(Vec3::new(0.77, 0.6, 0.1))).unwrap();
    let step = 2.0 * r / n as f64;
    let mut total = 0.0;
    for i in 0..n {
        for j in 0..n {
            let p = f.to_world(Vec3::new((i as f64 + 0.5) * step - r, (j as f64 + 0.5) * step - r, 0.0));
            let (lo, hi) = solids.iter().map(|s| s.along(p, f.z)).fold((f64::NEG_INFINITY, f64::INFINITY), |a, b| (a.0.max(b.0), a.1.min(b.1)));
            total += (hi - lo).max(0.0);
        }
    }
    total * step * step
}

pub fn volume(b: &Brep) -> f64 {
    b.solid_ids().map(|s| solid_properties(b, s).unwrap().volume).sum()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Good,
    Empty,
    Refused(String),
}

/// All three operations on two solids, against the volume of what they have in common.
pub fn judge(a: &Solid, b: &Solid) -> Result<Vec<(BooleanOp, Outcome)>, String> {
    let (va, vb) = (a.volume(), b.volume());
    let (coarse, common) = (common_volume(&[*a, *b], 200), common_volume(&[*a, *b], 400));
    // The grid halves its error at least with every doubling, but not smoothly.
    let slack = 6.0 * (coarse - common).abs() + 2.0e-5 * va.min(vb);
    let (pa, pb) = (a.build(), b.build());
    let mut out = Vec::new();
    let mut shared = Vec::new();
    for (op, expected) in [(BooleanOp::Union, va + vb - common), (BooleanOp::Intersection, common), (BooleanOp::Difference, va - common)] {
        let r = match boolean(&pa, &pb, op, &T) {
            Ok(r) => r,
            Err(BrepError::Degenerate(_)) if expected <= slack => {
                out.push((op, Outcome::Empty));
                continue;
            }
            Err(e) => {
                out.push((op, Outcome::Refused(e.to_string())));
                continue;
            }
        };
        let v = volume(&r);
        if (v - expected).abs() > slack {
            // Two coarse grids can agree by chance and give a bound that is too tight.
            let finer = common_volume(&[*a, *b], 2000);
            let slack = 1.2 * (finer - common).abs() + 1.0e-5 * va.min(vb);
            let sure = match op {
                BooleanOp::Union => va + vb - finer,
                BooleanOp::Intersection => finer,
                BooleanOp::Difference => va - finer,
            };
            if (v - sure).abs() > slack {
                return Err(format!("{op:?} has volume {v}, not {sure} ± {slack:.1e}"));
            }
        }
        shared.push(match op {
            BooleanOp::Union => va + vb - v,
            BooleanOp::Intersection => v,
            BooleanOp::Difference => va - v,
        });
        // The mesh is closed and close to the solid.
        let chord = 0.02;
        let mesh = tessellate(&r, chord).map_err(|e| format!("{op:?}: {e}"))?;
        let report = mesh.check();
        if !report.is_watertight() {
            return Err(format!("{op:?}: the mesh is not watertight: {report:?}"));
        }
        if (mesh.volume() - v).abs() > 2.0 * chord * mesh.area() {
            return Err(format!("{op:?}: the mesh has volume {}, the solid {v}", mesh.volume()));
        }
        out.push((op, Outcome::Good));
    }
    // What the three say about the common part has to agree far better than the grid can tell.
    let (lo, hi) = shared.iter().fold((f64::MAX, f64::MIN), |(l, h), &x| (l.min(x), h.max(x)));
    if hi - lo > 2.0e-5 * (va + vb).max(1.0) {
        return Err(format!("the operations disagree about the common volume: {shared:?}"));
    }
    Ok(out)
}

/// How far two solids of [`pair`] are from touching exactly, one number for each place where they nearly do.
pub type Nudges = Vec<f64>;

/// A distance that is exactly zero, nearly zero, or neither.
fn nudge(rng: &mut Rng, nudges: &mut Nudges) -> f64 {
    let size = rng.pick(&[0.0, 0.0, 1.0e-7, 1.0e-6, 1.0e-5, 1.0e-4, 1.0e-3]);
    nudges.push(size);
    if rng.below(2) == 0 { size } else { -size }
}

/// Two solids of a kind, in a common random placement.
pub fn pair(kind: &str, rng: &mut Rng) -> Option<(Solid, Solid, Nudges)> {
    let mut nudges = Nudges::new();
    let at = |x: f64, y: f64, z: f64| Frame { origin: Vec3::new(x, y, z), ..Frame::WORLD };
    let (a, b) = match kind {
        // Prisms along one axis: discs and rectangles anywhere, tops and bottoms on a grid.
        "parallel" | "parallel-tangent" => {
            let tangent = kind == "parallel-tangent";
            let (r, h) = (rng.within(1.0, 4.0), rng.pick(&[2.0, 3.0]));
            let a = if rng.below(3) == 0 {
                Solid { frame: at(-rng.within(1.0, 4.0), -rng.within(1.0, 4.0), 0.0), shape: Shape::Cuboid(5.0, 5.0, h) }
            } else {
                Solid { frame: at(0.0, 0.0, 0.0).rotated_about_z(rng.within(0.0, TAU)), shape: Shape::Round(r, r, h) }
            };
            let s = rng.within(0.5, 4.0);
            let (z, k) = (rng.pick(&[-1.0, 0.0, 1.0]), rng.pick(&[1.0, 2.0, 3.0, 4.0]));
            let turn = rng.within(0.0, TAU);
            let far = match (tangent, a.shape) {
                (false, _) => rng.within(0.0, 5.0),
                (true, Shape::Round(..)) => rng.pick(&[r + s, (r - s).abs()]) + nudge(rng, &mut nudges),
                _ => 0.0,
            };
            let mut centre = (far * turn.cos(), far * turn.sin());
            if let (true, Shape::Cuboid(x, _, _)) = (tangent, a.shape) {
                let ys = [a.frame.origin.y + s + nudge(rng, &mut nudges), rng.within(-4.0, 4.0)];
                centre = (a.frame.origin.x + rng.pick(&[0.0, x]) + rng.pick(&[s, -s]) + nudge(rng, &mut nudges), rng.pick(&ys));
            }
            (a, Solid { frame: at(centre.0, centre.1, z).rotated_about_z(rng.within(0.0, TAU)), shape: Shape::Round(s, s, k) })
        }
        // A cylinder in any position against a box; or level with a face of it, touching.
        "cylinder" | "cylinder-tangent" => {
            let (x, y, z) = (rng.within(2.0, 6.0), rng.within(2.0, 6.0), rng.within(2.0, 6.0));
            let a = Solid { frame: at(0.0, 0.0, 0.0), shape: Shape::Cuboid(x, y, z) };
            let (r, h) = (rng.within(0.3, 2.5), rng.within(1.0, 10.0));
            let frame = if kind == "cylinder" {
                let c = Vec3::new(rng.within(0.0, x), rng.within(0.0, y), rng.within(0.0, z));
                let d = rng.direction();
                Frame::new(c - d * (h * rng.within(0.2, 0.8)), d, None).unwrap()
            } else {
                let turn = rng.pick(&[0.0, 0.5 * PI, 0.25 * PI, rng.0 as f64 % 3.0]);
                let d = Vec3::new(turn.cos(), turn.sin(), 0.0);
                let c = Vec3::new(rng.within(0.0, x), rng.within(0.0, y), rng.pick(&[0.0, z]) + rng.pick(&[r, -r]) + nudge(rng, &mut nudges));
                Frame::new(c - d * (h * 0.5), d, None).unwrap()
            };
            (a, Solid { frame, shape: Shape::Round(r, r, h) })
        }
        "ball" | "ball-tangent" => {
            let r = rng.within(0.7, 3.0);
            let a = match rng.below(3) {
                0 => Solid { frame: at(0.0, 0.0, 0.0), shape: Shape::Ball(rng.within(0.7, 3.0)) },
                1 => Solid { frame: at(0.0, 0.0, 0.0), shape: Shape::Round(1.5, 1.5, 4.0) },
                _ => Solid { frame: at(0.0, 0.0, 0.0), shape: Shape::Cuboid(3.0, 4.0, 5.0) },
            };
            let tangent = kind == "ball-tangent";
            let c = match a.shape {
                Shape::Ball(s) => {
                    rng.direction() * if tangent { rng.pick(&[r + s, (r - s).abs()]) + nudge(rng, &mut nudges) } else { rng.within(0.0, 4.0) }
                }
                Shape::Round(..) => {
                    Vec3::Z * if tangent { rng.pick(&[0.0, 4.0]) + rng.pick(&[0.0, r, -r]) + nudge(rng, &mut nudges) } else { rng.within(-2.0, 6.0) }
                }
                _ if tangent => Vec3::new(
                    rng.within(0.0, 3.0),
                    rng.pick(&[0.0, 4.0]) + rng.pick(&[0.0, r, -r]) + nudge(rng, &mut nudges),
                    rng.pick(&[0.0, 5.0]) + rng.pick(&[0.0, r, -r]),
                ),
                _ => Vec3::new(rng.within(0.0, 3.0), rng.within(0.0, 4.0), rng.within(0.0, 5.0)),
            };
            let f = Frame::new(c, rng.direction(), None).unwrap();
            (a, Solid { frame: f, shape: Shape::Ball(r) })
        }
        // Cones against slabs across them, boxes with a corner on the axis plane, balls and cylinders on the axis.
        "cone" | "cone-tangent" => {
            let (r0, r1, h) = (rng.pick(&[0.0, 1.0, 2.0, 3.0]), rng.pick(&[0.5, 1.5, 2.5]), rng.within(2.0, 5.0));
            let a = Solid { frame: at(0.0, 0.0, 0.0), shape: Shape::Round(r0, r1, h) };
            let b = match rng.below(4) {
                0 => Solid { frame: at(-5.0, -5.0, rng.pick(&[0.0, h, 0.5 * h, -1.0])), shape: Shape::Cuboid(10.0, 10.0, rng.within(0.3, 3.0)) },
                1 => {
                    // A box whose sides hold the axis.
                    let f = at(0.0, 0.0, rng.pick(&[0.0, -1.0, 0.5])).rotated_about_z(rng.within(0.0, TAU));
                    Solid { frame: f, shape: Shape::Cuboid(5.0, 5.0, rng.within(0.5, 6.0)) }
                }
                2 => Solid { frame: at(0.0, 0.0, rng.within(-1.0, h + 1.0)), shape: Shape::Ball(rng.within(0.5, 3.0)) },
                _ => {
                    let r = if kind == "cone" { rng.within(0.2, 3.2) } else { rng.pick(&[r0.max(0.4), r1]) + nudge(rng, &mut nudges) };
                    Solid { frame: at(0.0, 0.0, rng.pick(&[0.0, -1.0, 0.7])), shape: Shape::Round(r, r, rng.within(0.5, 6.0)) }
                }
            };
            (a, b)
        }
        // Two cylinders with axes that are not parallel, at a distance along their common normal that lets one through
        // the other, or lets it bite into it, or is exactly or nearly where one of those ends.
        "crossing" | "crossing-tangent" => {
            let (r, s) = (rng.within(0.5, 3.0), rng.within(0.5, 3.0));
            let angle = if rng.below(3) == 0 { 0.5 * PI } else { rng.within(0.25, PI - 0.25) };
            let (s, off) = match (kind, rng.below(3)) {
                ("crossing", _) => (s, rng.within(0.0, r + s + 0.3)),
                (_, 0) => (r + nudge(rng, &mut nudges), nudge(rng, &mut nudges)),
                (_, 1) => (s, r + s + nudge(rng, &mut nudges)),
                _ => (s, (r - s).abs() + nudge(rng, &mut nudges)),
            };
            let (h, k) = (rng.within(2.0, 14.0), rng.within(2.0, 14.0));
            let axis = Vec3::new(0.0, angle.sin(), angle.cos());
            let a = Solid { frame: at(0.0, 0.0, -h * rng.within(0.2, 0.8)).rotated_about_z(rng.within(0.0, TAU)), shape: Shape::Round(r, r, h) };
            let b = Frame::new(Vec3::X * off - axis * (k * rng.within(0.2, 0.8)), axis, Some(rng.direction())).unwrap();
            (a, Solid { frame: b, shape: Shape::Round(s, s, k) })
        }
        // A ball beside the axis of a cylinder.
        "ball-beside" | "ball-beside-tangent" => {
            let (r, s) = (rng.within(0.5, 3.0), rng.within(0.5, 3.0));
            let off = match (kind, rng.below(2)) {
                ("ball-beside", _) => rng.within(0.01, r + s + 0.3),
                (_, 0) => r + s + nudge(rng, &mut nudges),
                _ => (r - s).abs() + nudge(rng, &mut nudges),
            };
            let h = rng.within(1.0, 9.0);
            let a = Solid { frame: at(0.0, 0.0, -h * rng.within(0.1, 0.9)).rotated_about_z(rng.within(0.0, TAU)), shape: Shape::Round(r, r, h) };
            (a, Solid { frame: Frame::new(Vec3::X * off, rng.direction(), None).unwrap(), shape: Shape::Ball(s) })
        }
        _ => return None,
    };
    let by = if rng.below(4) == 0 { Frame::WORLD } else { rng.frame() };
    let (a, b) = (a.moved(&by), b.moved(&by));
    Some(if rng.below(2) == 0 { (a, b, nudges) } else { (b, a, nudges) })
}
