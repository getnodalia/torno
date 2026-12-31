// SPDX-License-Identifier: MIT OR Apache-2.0
//! The documents of `tests/fixtures` (written by `make.py` with FreeCAD) read back to what FreeCAD said is in them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use nodalia_brep::Tolerance;
use nodalia_brep::check::Severity;
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0e-3 * b.abs().max(1.0)
}

fn check(file: &str, bytes: &[u8]) {
    let expected: Value = serde_json::from_str(include_str!("fixtures/expected.json")).unwrap();
    let want = expected[file].as_array().unwrap();
    assert!(nodalia_fcstd::detect(bytes));
    let document = nodalia_fcstd::read(bytes).unwrap();
    assert_eq!(document.warnings, Vec::<String>::new(), "{file}");
    let mut got: Vec<_> = document.bodies.iter().collect();
    let mut wrong = Vec::new();
    for w in want {
        let name = w["name"].as_str().unwrap();
        let hidden = w["hidden"].as_bool().unwrap_or(false);
        let bbox: Vec<f64> = w["bbox"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let found = got.iter().position(|b| {
            b.name == name
                && b.hidden == hidden
                && common::bounds(&b.brep).is_some_and(|mine| mine.iter().zip(&bbox).all(|(a, b)| (a - b).abs() <= 0.02))
        });
        let Some(i) = found else {
            let near: Vec<_> = got.iter().filter(|b| b.name == name).map(|b| common::bounds(&b.brep)).collect();
            wrong.push(format!("{name}: no body with the box {bbox:?}; have {near:?}"));
            continue;
        };
        let body = got.remove(i);
        if body.brep.face_count() as u64 != w["faces"].as_u64().unwrap() {
            wrong.push(format!("{name}: {} faces, not {}", body.brep.face_count(), w["faces"]));
        }
        let area = common::area(&body.brep);
        if !area.is_some_and(|a| close(a, w["area"].as_f64().unwrap())) {
            wrong.push(format!("{name}: area {area:?}, not {}", w["area"]));
        }
        if let Some(v) = w["volume"].as_f64() {
            let volume = common::volume(&body.brep);
            if !volume.is_some_and(|mine| close(mine, v)) {
                wrong.push(format!("{name}: volume {volume:?}, not {v}"));
            }
            let report = body.brep.validate(&Tolerance::new(1.0e-5, 1.0e-9).unwrap());
            let errors: Vec<_> = report.findings.iter().filter(|f| f.severity == Severity::Error).map(|f| &f.message).collect();
            if !errors.is_empty() {
                wrong.push(format!("{name}: {errors:?}"));
            }
        } else {
            assert_eq!(body.brep.solid_count(), 0, "{name}");
        }
    }
    wrong.extend(got.iter().map(|b| format!("{}: a body too many", b.name)));
    assert!(wrong.is_empty(), "{file}:\n{}", wrong.join("\n"));
}

#[test]
fn solids_of_every_kind_of_surface_and_sheets() {
    check("shapes.FCStd", include_bytes!("fixtures/shapes.FCStd"));
}

#[test]
fn parts_links_arrays_and_composed_locations() {
    check("places.FCStd", include_bytes!("fixtures/places.FCStd"));
}
