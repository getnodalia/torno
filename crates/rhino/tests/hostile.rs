// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cut and altered models give an error or bodies, never a panic.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_3dm::{detect, read};

const FIXTURES: [&[u8]; 8] = [
    include_bytes!("fixtures/solids.3dm"),
    include_bytes!("fixtures/rounds.3dm"),
    include_bytes!("fixtures/version4.3dm"),
    include_bytes!("fixtures/extrusions.3dm"),
    include_bytes!("fixtures/mitred.3dm"),
    include_bytes!("fixtures/blocks.3dm"),
    include_bytes!("fixtures/nested.3dm"),
    include_bytes!("fixtures/surfaces.3dm"),
];

/// Numbers that break careless readers, as they stand in a file.
const HOSTILE: [[u8; 8]; 8] = [
    [0; 8],
    [0xFF; 8],
    [0xFF, 0xFF, 0xFF, 0x7F, 0, 0, 0, 0],
    [0, 0, 0, 0x80, 0xFF, 0xFF, 0xFF, 0xFF],
    f64::NAN.to_le_bytes(),
    f64::MAX.to_le_bytes(),
    1.0e-308_f64.to_le_bytes(),
    1.0e9_f64.to_le_bytes(),
];

/// A small repeatable stream of places to alter.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

#[test]
fn a_cut_or_flipped_file() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for fixture in FIXTURES {
        for i in 0..64 {
            let cut = &fixture[..fixture.len() * i / 64];
            detect(cut);
            let _ = read(cut);
        }
        for _ in 0..100 {
            let mut bytes = fixture.to_vec();
            let at = random.below(bytes.len());
            bytes[at] ^= 1 << random.below(8);
            detect(&bytes);
            let _ = read(&bytes);
        }
    }
}

/// Counts, indices and coordinates replaced by hostile ones.
#[test]
fn hostile_numbers() {
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    for fixture in FIXTURES {
        for _ in 0..60 {
            let mut bytes = fixture.to_vec();
            for _ in 0..=random.below(3) {
                let value = HOSTILE[random.below(HOSTILE.len())];
                let width = [4, 8][random.below(2)];
                let at = 32 + random.below(bytes.len() - 40);
                bytes[at..at + width].copy_from_slice(&value[..width]);
            }
            let _ = read(&bytes);
        }
    }
}
