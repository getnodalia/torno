// SPDX-License-Identifier: MIT OR Apache-2.0
//! Timings of booleans on parts with many faces, where the pieces of two bodies that can meet are few and
//! the ones that cannot are many. `cargo bench -p nodalia-brep` prints the best of three runs of each; the
//! numbers of record are in the README.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::topology::Brep;
use nodalia_brep::{Frame, Tolerance, Vec3, build};
use std::f64::consts::PI;
use std::time::Instant;

const T: Tolerance = Tolerance::DEFAULT;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: Vec3::new(x, y, z), ..Frame::WORLD }
}

fn volume(b: &Brep) -> f64 {
    b.solid_ids().map(|s| solid_properties(b, s).unwrap().volume).sum()
}

/// A plate of `n` by `n` cells of 10 mm, 5 mm thick, with a hole of radius 3 in each, one boolean per hole.
fn plate(n: usize) -> Brep {
    let side = 10.0 * n as f64;
    let mut part = build::cuboid(&Frame::WORLD, side, side, 5.0, &T).unwrap();
    for i in 0..n * n {
        let (x, y) = (10.0 * (i % n) as f64 + 5.0, 10.0 * (i / n) as f64 + 5.0);
        let tool = build::cylinder(&at(x, y, -1.0), 3.0, 7.0, &T).unwrap();
        part = boolean(&part, &tool, BooleanOp::Difference, &T).unwrap();
    }
    part
}

fn plate_volume(n: usize) -> f64 {
    (n * n) as f64 * (500.0 - 45.0 * PI)
}

fn timed(name: &str, want: f64, run: impl Fn() -> Brep) {
    let mut best = f64::INFINITY;
    for _ in 0..3 {
        let start = Instant::now();
        let part = run();
        best = best.min(start.elapsed().as_secs_f64());
        let v = volume(&part);
        assert!((v - want).abs() < 1.0e-9 * want, "{name}: volume {v}, want {want}");
    }
    println!("{name:<44} {:>10.1} ms", best * 1000.0);
}

fn main() {
    timed("plate with 16 holes, one boolean each", plate_volume(4), || plate(4));
    timed("plate with 64 holes, one boolean each", plate_volume(8), || plate(8));
    let part = plate(8);
    let one = build::cylinder(&at(10.0, 10.0, -1.0), 1.0, 7.0, &T).unwrap();
    timed("one more hole in the plate with 64", plate_volume(8) - 5.0 * PI, || boolean(&part, &one, BooleanOp::Difference, &T).unwrap());
    // Two bodies with many faces, one on the other.
    let lid = {
        let mut lid = build::cuboid(&at(0.0, 0.0, 5.0), 80.0, 80.0, 5.0, &T).unwrap();
        for i in 0..64 {
            let tool = build::cylinder(&at(10.0 * (i % 8) as f64 + 5.0, 10.0 * (i / 8) as f64 + 5.0, 4.0), 2.0, 7.0, &T).unwrap();
            lid = boolean(&lid, &tool, BooleanOp::Difference, &T).unwrap();
        }
        lid
    };
    timed("the plate joined to a lid with 64 holes", plate_volume(8) + 64.0 * (500.0 - 20.0 * PI), || {
        boolean(&part, &lid, BooleanOp::Union, &T).unwrap()
    });
}
