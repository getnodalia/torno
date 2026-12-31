// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cut and altered documents give an error or bodies, never a panic.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{archive, description, entries, property};
use nodalia_fcstd::{detect, read};

const FIXTURES: [&[u8]; 2] = [include_bytes!("fixtures/shapes.FCStd"), include_bytes!("fixtures/places.FCStd")];

/// Numbers and words that break careless readers.
const HOSTILE: [&str; 12] = ["0", "-1", "1", "2", "7", "1e308", "-1e-308", "nan", "999999999999", "1000000", "*", "+1"];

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

fn one_shape(data: &[u8]) -> Vec<u8> {
    let shape = property("Shape", "<Part file=\"s.brp\"/>");
    let xml = description(&[("Part::Feature", "A", shape)]);
    archive(&[("Document.xml", xml.as_bytes()), ("s.brp", data)])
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
        for _ in 0..300 {
            let mut bytes = fixture.to_vec();
            let at = random.below(bytes.len());
            bytes[at] ^= 1 << random.below(8);
            detect(&bytes);
            let _ = read(&bytes);
        }
    }
}

/// Every shape of the fixtures cut short and with words changed for hostile ones.
#[test]
fn a_cut_or_altered_shape() {
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    let shapes: Vec<String> = FIXTURES
        .iter()
        .flat_map(|f| entries(f))
        .filter(|(name, data)| name.ends_with(".brp") && !data.is_empty())
        .map(|(_, data)| String::from_utf8(data).unwrap())
        .collect();
    assert!(shapes.len() > 20);
    for text in &shapes {
        for i in 1..8 {
            let _ = read(&one_shape(&text.as_bytes()[..text.len() * i / 8]));
        }
        let words: Vec<&str> = text.split(' ').collect();
        for _ in 0..16 {
            let mut altered = words.clone();
            for _ in 0..=random.below(3) {
                let at = random.below(altered.len());
                altered[at] = HOSTILE[random.below(HOSTILE.len())];
            }
            let _ = read(&one_shape(altered.join(" ").as_bytes()));
        }
        let lines: Vec<&str> = text.lines().collect();
        for _ in 0..6 {
            let mut altered = lines.clone();
            let (a, b) = (random.below(lines.len()), random.below(lines.len()));
            altered[a] = lines[b];
            let _ = read(&one_shape(altered.join("\n").as_bytes()));
        }
    }
}

#[test]
fn a_cut_or_altered_description() {
    let mut random = Random(0x6c07_8965_5f3a_21b7);
    for fixture in FIXTURES {
        let all = entries(fixture);
        let xml = all.iter().find(|(n, _)| n == "Document.xml").map(|(_, d)| String::from_utf8(d.clone()).unwrap()).unwrap();
        let with = |text: &str| {
            let mut altered = all.clone();
            for (name, data) in &mut altered {
                if name == "Document.xml" {
                    *data = text.as_bytes().to_vec();
                }
            }
            archive(&altered)
        };
        for i in 0..16 {
            let mut cut = xml.len() * i / 16;
            while !xml.is_char_boundary(cut) {
                cut -= 1;
            }
            let _ = read(&with(&xml[..cut]));
        }
        // Each value in quotes is one piece in two.
        let pieces: Vec<&str> = xml.split('"').collect();
        for _ in 0..120 {
            let mut altered = pieces.clone();
            for _ in 0..=random.below(4) {
                let at = 1 + 2 * random.below(altered.len() / 2);
                altered[at] =
                    if random.below(3) == 0 { pieces[1 + 2 * random.below(pieces.len() / 2)] } else { HOSTILE[random.below(HOSTILE.len())] };
            }
            let _ = read(&with(&altered.join("\"")));
        }
    }
}
