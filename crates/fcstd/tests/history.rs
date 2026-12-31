// SPDX-License-Identifier: MIT OR Apache-2.0
//! The history module against files FreeCAD wrote (`crates/io/tests/fixtures/native_cad/make_freecad.py`).

use nodalia_fcstd::history::{History, read};

const BRACKET: &[u8] = include_bytes!("../../io/tests/fixtures/native_cad/bracket.FCStd");
const PLATE: &[u8] = include_bytes!("../../io/tests/fixtures/native_cad/plate.FCStd");
const SCENE: &[u8] = include_bytes!("../../io/tests/fixtures/native_cad/scene.FCStd");

fn open(bytes: &[u8]) -> History<'_> {
    read(bytes).expect("a FreeCAD document")
}

#[test]
fn objects_come_with_their_types_labels_and_properties() {
    let history = open(BRACKET);
    let pad = history.object("Pad").expect("the pad");
    assert_eq!((pad.type_name.as_str(), pad.label.as_str()), ("PartDesign::Pad", "Pad"));
    assert_eq!(pad.link("Profile"), Some("Profile"));
    assert_eq!(pad.number("Length"), Some(10.0));
    assert_eq!(pad.flag("Reversed"), Some(false));
    let pocket = history.object("Pocket").expect("the pocket");
    assert_eq!(pocket.integer("Type"), Some(1), "through all");
    let fillet = history.object("Fillet").expect("the fillet");
    assert_eq!(fillet.link("Base"), Some("Pocket"));
    assert_eq!(fillet.subs("Base"), ["Edge1", "Edge2", "Edge5", "Edge8"]);
    let body = history.object("Body").expect("the body");
    assert_eq!(body.label, "Bracket");
    assert_eq!(body.links("Group"), ["Profile", "Pad", "HoleSketch", "Pocket", "Fillet"]);
    let sketch = history.object("Profile").expect("the sketch");
    assert_eq!(sketch.property("Geometry").iter().filter(|e| e.tag == "Geometry").count(), 4);
    assert!(sketch.property("Constraints").iter().any(|e| e.tag == "Constrain"));
    assert!(sketch.placement("Placement").is_some());
    assert!(!sketch.visible);
}

#[test]
fn edges_and_faces_are_numbered_as_freecad_numbers_them() {
    let mut history = open(BRACKET);
    let pocket = history.shape("Pocket").expect("readable").expect("a shape");
    assert_eq!(pocket.solids, 1);
    assert_eq!(pocket.faces.len(), 7);
    // The fillet names the four upright corners of the 40 x 20 x 10 plate.
    let mut corners: Vec<[i64; 3]> = [1, 2, 5, 8].iter().map(|&n: &usize| pocket.edges[n - 1].expect("a point").map(|v| v.round() as i64)).collect();
    corners.sort();
    assert_eq!(corners, [[0, 0, 5], [0, 20, 5], [40, 0, 5], [40, 20, 5]]);
    let filleted = history.shape("Fillet").expect("readable").expect("a shape");
    assert_eq!(filleted.faces.len(), 11);
    assert!(filleted.faces.iter().all(|f| !f.is_empty() && f.iter().all(|&e| e < filleted.edges.len())));
}

#[test]
fn objects_say_whether_they_were_shown() {
    let history = open(SCENE);
    let shown = |label: &str| history.objects.iter().find(|o| o.label == label).expect("the object").visible;
    assert!(shown("Block") && shown("Pocket"));
    assert!(!shown("Spare") && !shown("Pad"));
}

#[test]
fn damaged_documents_give_an_error_or_an_answer() {
    for bytes in [BRACKET, PLATE] {
        let _ = read(&bytes[..bytes.len() / 2]);
        for at in (0..bytes.len()).step_by(211) {
            let mut bad = bytes.to_vec();
            bad[at] ^= 0x5a;
            if let Ok(mut history) = read(&bad) {
                let names: Vec<String> = history.objects.iter().map(|o| o.name.clone()).collect();
                for name in names {
                    let _ = history.shape(&name);
                }
            }
        }
    }
}
