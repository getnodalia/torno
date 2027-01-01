// SPDX-License-Identifier: MIT OR Apache-2.0
use std::io::Write;

use torno_doc::{FeatureKind, Model};

use super::*;

macro_rules! fixture {
    ($name:literal) => {
        include_bytes!(concat!("../../tests/fixtures/native_cad/", $name, ".FCStd")).as_slice()
    };
}

const BLOCK: &[u8] = fixture!("block");
const BRACKET: &[u8] = fixture!("bracket");
const KNOB: &[u8] = fixture!("knob");
const PLATE: &[u8] = fixture!("plate");

struct Rebuilt {
    design: NativeDesign,
    model: Model,
}

impl Rebuilt {
    fn of(bytes: &[u8], file: &str) -> Rebuilt {
        let design = native_cad_design(bytes, file).unwrap_or_else(|e| panic!("{file}: {e}"));
        let mut model = Model::new();
        model.evaluate(&design.doc);
        assert!(model.results.iter().all(|r| r.error.is_none()), "{file}");
        Rebuilt { design, model }
    }

    fn types(&self) -> Vec<&'static str> {
        self.design.doc.features.iter().map(|f| f.kind.type_name()).collect()
    }

    fn names(&self) -> Vec<&str> {
        self.design.doc.features.iter().map(|f| f.name.as_str()).collect()
    }

    /// Name, volume, lowest and highest corner of each body.
    fn bodies(&self) -> Vec<(String, f64, [f64; 3], [f64; 3])> {
        let measure = |b: &torno_doc::ModelBody| {
            let m = torno_kernel::measure(&b.body).unwrap();
            (b.name.clone(), m.volume, [m.bbox.min.x, m.bbox.min.y, m.bbox.min.z], [m.bbox.max.x, m.bbox.max.y, m.bbox.max.z])
        };
        self.model.state().bodies.iter().map(measure).collect()
    }

    fn one_body(&self, name: &str, volume: f64, within: f64) {
        let bodies = self.bodies();
        assert_eq!(bodies.len(), 1, "{bodies:?}");
        assert_eq!(bodies[0].0, name);
        assert!((bodies[0].1 - volume).abs() < within, "{name}: volume {}", bodies[0].1);
    }
}

/// The file's solids as the import reads them: volume, lowest and highest corner.
fn solids(bytes: &[u8]) -> Vec<(f64, [f64; 3], [f64; 3])> {
    let feature = crate::step_import_feature(bytes, "part.FCStd").unwrap();
    let measure = |b: &torno_kernel::ImportedBody| {
        let m = torno_kernel::measure(&b.body).unwrap();
        (m.volume, [m.bbox.min.x, m.bbox.min.y, m.bbox.min.z], [m.bbox.max.x, m.bbox.max.y, m.bbox.max.z])
    };
    feature.import.bodies.iter().map(measure).collect()
}

#[test]
fn a_box_becomes_a_box_feature() {
    let block = Rebuilt::of(BLOCK, "block.FCStd");
    assert_eq!(block.types(), ["BoxFeature"]);
    block.one_body("Block", 6000.0, 1e-6);
}

#[test]
fn a_bracket_comes_back_as_sketches_pad_pocket_and_fillet() {
    let bracket = Rebuilt::of(BRACKET, "bracket.FCStd");
    assert_eq!(bracket.types(), ["Sketch", "ExtrudeFeature", "Sketch", "ExtrudeFeature", "FilletFeature"]);
    assert_eq!(bracket.names(), ["Profile", "Pad", "HoleSketch", "Pocket", "Fillet"]);
    assert_eq!(bracket.design.doc.features[1].body_names, ["Bracket"]);
    assert!(bracket.design.warnings.is_empty(), "{:?}", bracket.design.warnings);
    let FeatureKind::Sketch { sketch, .. } = &bracket.design.doc.features[0].kind else { panic!("not a sketch") };
    assert_eq!(torno_sketch::solve(&mut sketch.clone()).dof, 0);
    let mut dimensions: Vec<f64> = sketch.constraints.iter().filter(|c| c.param.is_some()).filter_map(|c| c.kind.value()).collect();
    dimensions.sort_by(f64::total_cmp);
    assert_eq!(dimensions, [20.0, 40.0]);
    bracket.one_body("Bracket", 7840.0 - 50.0 * std::f64::consts::PI, 0.05);
}

#[test]
fn a_knob_comes_back_as_revolutions_and_a_chamfer() {
    let knob = Rebuilt::of(KNOB, "knob.FCStd");
    assert_eq!(knob.types(), ["Sketch", "RevolveFeature", "Sketch", "RevolveFeature", "ChamferFeature"]);
    knob.one_body("Knob", 2564.878, 0.3);
    let (_, _, low, high) = knob.bodies()[0].clone();
    assert!(low[0] > 37.9 && high[0] < 60.5 && (high[2] - 8.0).abs() < 1e-6, "{low:?} {high:?}");
    let [(volume, low, _)] = solids(KNOB)[..] else { panic!("one solid") };
    assert!((volume - 2564.8775).abs() < 0.001, "{volume}");
    assert!((low[0] - 38.0).abs() < 1e-6 && (low[1] + 12.0).abs() < 1e-6, "{low:?}");
}

#[test]
fn a_plate_comes_back_with_its_mirror_and_patterns() {
    let plate = Rebuilt::of(PLATE, "plate.FCStd");
    let types = plate.types();
    for expected in ["MirrorFeature", "CircularPatternFeature", "RectangularPatternFeature", "FilletFeature"] {
        assert!(types.contains(&expected), "{types:?}");
    }
    // The shape binder makes no sketch.
    assert_eq!(types.iter().filter(|t| **t == "Sketch").count(), 4, "{types:?}");
    plate.one_body("Plate", 7818.009, 0.05);
    assert_eq!(solids(PLATE).len(), 1);
}

#[test]
fn part_extrusions_go_the_way_freecad_takes_them() {
    let rebuilt = Rebuilt::of(fixture!("extrusions"), "extrusions.FCStd");
    let cases = [
        ("Defaults", 0.0, 3.0),
        ("Reversed", -3.0, 0.0),
        ("Symmetric", -1.5, 1.5),
        ("Forward", 0.0, 5.0),
        ("Both", -2.0, 5.0),
        ("Back", -2.0, 0.0),
        ("Mid", -4.0, 4.0),
    ];
    let bodies = rebuilt.bodies();
    assert_eq!(bodies.len(), cases.len(), "{bodies:?}");
    for (i, (name, from, to)) in cases.into_iter().enumerate() {
        let (got, volume, low, high) = &bodies[i];
        assert_eq!(got, name);
        assert!((volume - 100.0 * (to - from)).abs() < 1e-6, "{name}: {volume}");
        assert!((low[2] - from).abs() < 1e-6 && (high[2] - to).abs() < 1e-6, "{name}: {low:?} {high:?}");
        assert!((low[0] - 20.0 * i as f64).abs() < 1e-6, "{name}: {low:?}");
    }
}

#[test]
fn a_part_revolution_turns_the_way_freecad_turns_it() {
    let rebuilt = Rebuilt::of(fixture!("revolution"), "revolution.FCStd");
    rebuilt.one_body("Revolve", 122.522, 0.001);
    let (_, _, low, high) = rebuilt.bodies()[0].clone();
    assert!((low[2] + 8.0).abs() < 1e-6 && high[2].abs() < 1e-6, "{low:?} {high:?}");
}

#[test]
fn what_is_not_rebuilt_says_so() {
    let error = native_cad_design(fixture!("cut"), "/a/folder/cut.FCStd").err().expect("a boolean");
    assert!(error.contains("is not rebuilt yet"), "{error}");
    let block_3dm = include_bytes!("../../tests/fixtures/native_cad/block.3dm");
    for file in ["block.3dm", "block.FCStd"] {
        let error = native_cad_design(block_3dm, file).err().expect("a Rhino file");
        assert!(error.starts_with(&format!("{file}: ")) && error.contains("no feature history"), "{error}");
    }
}

#[test]
fn constraints_left_out_and_suppressed_features_are_warned_about() {
    let redundant = Rebuilt::of(fixture!("redundant"), "redundant.FCStd");
    let warnings = &redundant.design.warnings;
    assert!(warnings.iter().any(|w| w.starts_with("Profile: ") && w.ends_with("constraints came over")), "{warnings:?}");
    redundant.one_body("Plate", 240.0, 1e-6);

    let suppressed = Rebuilt::of(fixture!("suppressed"), "suppressed.FCStd");
    assert_eq!(suppressed.design.warnings, ["Pocket: suppressed in FreeCAD, left out"]);
    suppressed.one_body("Block", 400.0, 1e-6);
}

#[test]
fn two_bodies_with_one_label_stay_two() {
    let twins = Rebuilt::of(fixture!("twins"), "twins.FCStd");
    let bodies = twins.bodies();
    assert_eq!(bodies.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["Part", "Part (2)"]);
    for (body, (volume, x)) in bodies.iter().zip([(240.0, 0.0), (560.0, 20.0)]) {
        assert!((body.1 - volume).abs() < 1e-6 && (body.2[0] - x).abs() < 1e-6, "{bodies:?}");
    }
}

#[test]
fn a_damaged_file_gives_an_error_or_a_design() {
    for bytes in [BRACKET, KNOB] {
        let _ = native_cad_design(&bytes[..bytes.len() / 2], "half.FCStd");
        for at in (0..bytes.len()).step_by(499) {
            let mut bad = bytes.to_vec();
            bad[at] ^= 0x5a;
            if let Err(e) = native_cad_design(&bad, "bad.FCStd") {
                assert!(!e.contains("fault in Torno"), "byte {at}: {e}");
            }
        }
    }
}

/// The files' `Document.xml`, changed: hostile text in a well-formed archive.
fn with_document(bytes: &[u8], change: impl Fn(&str) -> String) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut data).unwrap();
        if name == "Document.xml" {
            data = change(&String::from_utf8(data).unwrap()).into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn hostile_values_give_an_error_or_a_design() {
    let _ = native_cad_design(&with_document(BRACKET, str::to_owned), "same.FCStd").unwrap();
    for bytes in [BRACKET, KNOB, PLATE] {
        for value in ["1e999", "NaN", "-1", "0", "999999999"] {
            // Every number of one attribute name at a time.
            for attribute in [" value=\"", " First=\"", " Second=\"", " Value=\"", " CenterX=\"", " Radius=\""] {
                let changed = with_document(bytes, |text| {
                    let mut parts = text.split(attribute);
                    let mut out = parts.next().unwrap_or_default().to_owned();
                    for part in parts {
                        let (old, rest) = part.split_once('"').unwrap_or((part, ""));
                        let number = old.parse::<f64>().is_ok();
                        out.push_str(attribute);
                        out.push_str(if number { value } else { old });
                        out.push('"');
                        out.push_str(rest);
                    }
                    out
                });
                if let Err(e) = native_cad_design(&changed, "hostile.FCStd") {
                    assert!(!e.contains("fault in Torno"), "{attribute}{value}: {e}");
                }
            }
        }
    }
}

#[test]
fn a_zip_bomb_is_refused() {
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    out.start_file("Document.xml", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
    let zeros = vec![0u8; 1 << 20];
    for _ in 0..300 {
        out.write_all(&zeros).unwrap();
    }
    let bomb = out.finish().unwrap().into_inner();
    assert!(bomb.len() < 2 << 20, "{}", bomb.len());
    assert!(native_cad_design(&bomb, "bomb.FCStd").is_err());
    assert!(crate::native_cad_to_step(&bomb, "bomb.FCStd").is_err());
}

#[test]
fn an_empty_document_builds_nothing() {
    let empty = with_document(BLOCK, |_| {
        "<?xml version='1.0' encoding='utf-8'?><Document SchemaVersion=\"4\"><Objects Count=\"0\"/><ObjectData Count=\"0\"/></Document>".into()
    });
    assert!(native_cad_design(&empty, "empty.FCStd").is_err());
}

#[test]
fn what_is_hidden_and_unused_does_not_stop_the_rebuild() {
    // A shown box beside a hidden group holding a clone, a hidden stock solid and a hidden sketch with an ellipse.
    let job = Rebuilt::of(fixture!("job"), "job.FCStd");
    assert_eq!(job.types(), ["BoxFeature"]);
    job.one_body("Cube", 1000.0, 1e-6);
    assert_eq!(
        job.design.warnings,
        [
            "Loose: a sketch ellipse is not rebuilt yet (hidden and unused: left out)",
            "hidden and not used by anything shown, left out: Model-Cube, Stock",
        ]
    );
}

#[test]
fn hidden_features_that_something_shown_is_built_from_are_rebuilt() {
    // A body whose earlier features are hidden, a shown box, and a hidden cylinder nothing uses.
    let scene = Rebuilt::of(fixture!("scene"), "scene.FCStd");
    assert_eq!(scene.types(), ["Sketch", "ExtrudeFeature", "Sketch", "ExtrudeFeature", "BoxFeature"]);
    let mut names: Vec<String> = scene.bodies().into_iter().map(|b| b.0).collect();
    names.sort();
    assert_eq!(names, ["Block", "Frame"]);
    assert_eq!(scene.design.warnings, ["hidden and not used by anything shown, left out: Spare"]);
}
