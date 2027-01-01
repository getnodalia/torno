// SPDX-License-Identifier: MIT OR Apache-2.0
//! Models made with McNeel's rhino3dm (`fixtures/make.py`) read back with the sizes they were made with.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{area, bounds, volume};
use nodalia_3dm::{Body, Document, ReadError, detect, read};
use std::f64::consts::PI;

const SOLIDS: &[u8] = include_bytes!("fixtures/solids.3dm");
const ROUNDS: &[u8] = include_bytes!("fixtures/rounds.3dm");
const VERSION4: &[u8] = include_bytes!("fixtures/version4.3dm");
const EXTRUSIONS: &[u8] = include_bytes!("fixtures/extrusions.3dm");
const MITRED: &[u8] = include_bytes!("fixtures/mitred.3dm");
const BLOCKS: &[u8] = include_bytes!("fixtures/blocks.3dm");
const NESTED: &[u8] = include_bytes!("fixtures/nested.3dm");
const CYCLE: &[u8] = include_bytes!("fixtures/cycle.3dm");
const SURFACES: &[u8] = include_bytes!("fixtures/surfaces.3dm");

/// A model that reads without a word of warning.
fn clean(bytes: &[u8]) -> Vec<Body> {
    assert!(detect(bytes));
    let Document { bodies, warnings } = read(bytes).unwrap();
    assert_eq!(warnings, Vec::<String>::new());
    bodies
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1.0e-6 * want.abs().max(1.0), "{got} is not {want}");
}

/// A closed body of this volume and area, its box within what a mesh shows of round sides.
fn solid(body: &Body, name: &str, hidden: bool, size: f64) {
    assert_eq!((body.name.as_str(), body.hidden), (name, hidden));
    assert_eq!(body.brep.solid_count(), 1, "{name}");
    near(volume(&body.brep).unwrap(), size);
}

fn box_of(body: &Body, want: [f64; 6]) {
    let got = bounds(&body.brep).unwrap();
    assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.02), "{got:?} is not {want:?}");
}

#[test]
fn breps_with_their_names_and_what_is_hidden() {
    let b = clean(SOLIDS);
    assert_eq!(b.len(), 4);
    solid(&b[0], "box", false, 6000.0);
    box_of(&b[0], [0.0, 0.0, 0.0, 10.0, 20.0, 30.0]);
    near(area(&b[0].brep).unwrap(), 2200.0);
    solid(&b[1], "can", false, PI * 25.0 * 20.0);
    // Hidden itself, and on a hidden layer, whose name stands in for none.
    solid(&b[2], "unseen", true, 1.0);
    solid(&b[3], "Off", true, 1.0);
}

#[test]
fn surfaces_of_revolution() {
    let b = clean(ROUNDS);
    assert_eq!(b.len(), 3);
    solid(&b[0], "ball", false, 4.0 / 3.0 * PI * 1000.0);
    solid(&b[1], "cone", false, PI * 25.0 * 10.0 / 3.0);
    // Unnamed: the layer's name.
    solid(&b[2], "Parts", false, 2.0 * PI * PI * 10.0 * 4.0);
}

#[test]
fn an_old_archive_in_inches() {
    let b = clean(VERSION4);
    assert_eq!(b.len(), 2);
    let inch3 = 25.4_f64.powi(3);
    solid(&b[0], "block", false, 6.0 * inch3);
    box_of(&b[0], [0.0, 0.0, 0.0, 25.4, 50.8, 76.2]);
    solid(&b[1], "pin", false, 2.0 * PI * inch3);
}

#[test]
fn extrusions_capped_holed_and_open() {
    let b = clean(EXTRUSIONS);
    assert_eq!(b.len(), 3);
    // Centimetres: a 10 x 10 x 5 plate with a 2 x 2 hole, a pipe, and a tube without caps.
    solid(&b[0], "holed", false, 96.0 * 5.0 * 1000.0);
    assert_eq!(b[0].brep.face_count(), 10);
    box_of(&b[0], [0.0, 0.0, 0.0, 100.0, 100.0, 50.0]);
    solid(&b[1], "pipe", false, PI * (9.0 - 4.0) * 10.0 * 1000.0);
    assert_eq!((b[2].name.as_str(), b[2].brep.solid_count(), b[2].brep.face_count()), ("open tube", 0, 1));
    near(area(&b[2].brep).unwrap(), 2.0 * PI * 2.0 * 4.0 * 100.0);
}

#[test]
fn a_mitred_extrusion() {
    let b = clean(MITRED);
    // The far end drops by 7/24 of x; the plate's area times its x centre is 100 * 5 - 4 * 3 = 488.
    solid(&b[0], "mitred", false, (96.0 * 5.0 - 7.0 / 24.0 * 488.0) * 1000.0);
}

#[test]
fn blocks_moved_mirrored_and_stretched() {
    let b = clean(BLOCKS);
    let (cube, peg) = (6.0, 2.0 * PI);
    let want = [
        ("moved", false, cube, [100.0, 0.0, 0.0, 101.0, 2.0, 3.0]),
        ("moved", false, peg, [104.0, -1.0, 0.0, 106.0, 1.0, 2.0]),
        ("mirrored", false, cube, [-1.0, 100.0, 0.0, 0.0, 102.0, 3.0]),
        ("mirrored", false, peg, [-6.0, 99.0, 0.0, -4.0, 101.0, 2.0]),
        ("stretched", false, cube * 6.0, [200.0, 0.0, 0.0, 202.0, 6.0, 3.0]),
        ("stretched", false, peg * 6.0, [208.0, -3.0, 0.0, 212.0, 3.0, 2.0]),
        // An unnamed use on a hidden layer: the member's name, else the block's.
        ("bar", true, cube, [300.0, 0.0, 0.0, 301.0, 2.0, 3.0]),
        ("pair", true, peg, [304.0, -1.0, 0.0, 306.0, 1.0, 2.0]),
    ];
    assert_eq!(b.len(), want.len());
    for (body, (name, hidden, size, around)) in b.iter().zip(want) {
        solid(body, name, hidden, size);
        box_of(body, around);
    }
}

#[test]
fn blocks_in_blocks_and_layers_under_hidden_ones() {
    let b = clean(NESTED);
    assert_eq!(b.len(), 3);
    for (body, x) in b.iter().zip([10.0, 20.0]) {
        solid(body, "two", false, 1.0);
        box_of(body, [x, 100.0, 0.0, x + 1.0, 101.0, 1.0]);
    }
    solid(&b[2], "under", true, 1.0);
}

#[test]
fn a_block_that_contains_itself() {
    let document = read(CYCLE).unwrap();
    assert_eq!(document.bodies.len(), 1);
    assert!(document.warnings.iter().any(|w| w.contains("contains itself")), "{:?}", document.warnings);
}

#[test]
fn free_surfaces() {
    let b = clean(SURFACES);
    assert_eq!(b.len(), 2);
    // A surface that closes on itself holds a volume; a flat one is a sheet.
    solid(&b[0], "shell", false, 4.0 / 3.0 * PI * 64.0);
    assert_eq!((b[1].name.as_str(), b[1].brep.solid_count(), b[1].brep.face_count()), ("plate", 0, 1));
    near(area(&b[1].brep).unwrap(), 200.0);
}

#[test]
fn what_is_not_a_model_says_why() {
    let empty = |version: &str| {
        let mut bytes = format!("3D Geometry File Format {version:>8}").into_bytes();
        // A comment chunk and the end of the file, whose body is the file's size.
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(0u64.to_le_bytes());
        bytes.extend(0x7FFFu32.to_le_bytes());
        bytes.extend(8u64.to_le_bytes());
        let size = bytes.len() as u64 + 8;
        bytes.extend(size.to_le_bytes());
        bytes
    };
    assert!(!detect(b"PK\x03\x04"));
    assert_eq!(read(b"PK\x03\x04").unwrap_err(), ReadError::NotRhino);
    assert_eq!(read(&empty("1")).unwrap_err(), ReadError::OldVersion);
    assert!(matches!(read(&empty("80")).unwrap_err(), ReadError::Nothing(_)));
    assert!(matches!(read(&SOLIDS[..SOLIDS.len() - 30]).unwrap_err(), ReadError::Damaged(_)));
    assert!(matches!(read(&SOLIDS[..28]).unwrap_err(), ReadError::Damaged(_)));
}
