// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reads every model of a local corpus and prints what came in, one JSON line per file, to be compared with what
//! other software shows. The corpus is not part of the repository:
//!
//! `NODALIA_CAD_CORPUS=<folder> cargo test -p nodalia-3dm --release --test corpus -- --ignored --nocapture`

mod common;

use nodalia_brep::topology::Brep;
use serde_json::{Map, Value, json};

/// Volume, area, faces and box of a body; a number the kernel cannot measure is left out.
fn measures(brep: &Brep, out: &mut Map<String, Value>) {
    out.insert("faces".to_owned(), json!(brep.face_count()));
    for (name, value) in [("volume", common::volume(brep)), ("area", common::area(brep))] {
        if let Some(v) = value {
            out.insert(name.to_owned(), json!(v));
        }
    }
    if let Some(b) = common::bounds(brep) {
        out.insert("bbox".to_owned(), json!(b));
    }
}

#[test]
#[ignore = "needs a local corpus, named by NODALIA_CAD_CORPUS"]
fn corpus() {
    let Ok(folder) = std::env::var("NODALIA_CAD_CORPUS") else {
        eprintln!("NODALIA_CAD_CORPUS is not set");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .expect("the corpus folder can be listed")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("3dm")))
        .collect();
    files.sort();
    for path in files {
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        eprintln!("reading {file}");
        let bytes = std::fs::read(&path).expect("a corpus file can be read");
        let started = std::time::Instant::now();
        let line = match nodalia_3dm::read(&bytes) {
            Ok(document) => {
                let seconds = started.elapsed().as_secs_f64();
                for w in &document.warnings {
                    eprintln!("warning {file}: {w}");
                }
                let bodies: Vec<Value> = document
                    .bodies
                    .iter()
                    .map(|b| {
                        let mut out = Map::new();
                        out.insert("name".to_owned(), json!(b.name));
                        out.insert("hidden".to_owned(), json!(b.hidden));
                        measures(&b.brep, &mut out);
                        Value::Object(out)
                    })
                    .collect();
                json!({"file": file, "seconds": seconds, "bodies": bodies})
            }
            Err(e) => json!({"file": file, "error": e.to_string()}),
        };
        println!("{line}");
    }
}
