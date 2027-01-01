// SPDX-License-Identifier: MIT OR Apache-2.0
//! FreeCAD `.FCStd` and Rhino `.3dm` files: their solids and sheets are read by Nodalia's own readers
//! (`nodalia-fcstd`, `nodalia-3dm`), restated as STEP by Nodalia's writer (`nodalia_step::write`) and then read like
//! any STEP file, so the Import feature keeps STEP text. A FreeCAD file's history can be rebuilt as features instead
//! ([`crate::native_cad_design`]).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// The extensions read this way.
pub const NATIVE_CAD_EXTS: [&str; 2] = ["fcstd", "3dm"];

fn has_extension(path: &str, extension: &str) -> bool {
    Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

/// Is this a FreeCAD or Rhino file (`.fcstd` / `.3dm`, any case)?
pub fn is_native_cad_path(path: &str) -> bool {
    NATIVE_CAD_EXTS.iter().any(|e| has_extension(path, e))
}

/// Is this a FreeCAD file (`.fcstd`, any case)?
pub fn is_freecad_path(path: &str) -> bool {
    has_extension(path, "fcstd")
}

/// Whether the contents are a FreeCAD document, whatever the file is called.
pub fn detects_freecad(bytes: &[u8]) -> bool {
    catch_unwind(|| nodalia_fcstd::detect(bytes)).unwrap_or(false)
}

/// The file's name without its folders.
pub(crate) fn file_name(file: &str) -> String {
    Path::new(file).file_name().map_or_else(|| file.to_string(), |n| n.to_string_lossy().into_owned())
}

/// The file's name without folders and extension; `Import` when that says nothing.
fn file_stem(file: &str) -> String {
    let stem = Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned());
    stem.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Import".into())
}

/// Which program wrote a file read this way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CadKind {
    Freecad,
    Rhino,
}

impl CadKind {
    pub(crate) fn system(self) -> &'static str {
        match self {
            CadKind::Freecad => "FreeCAD",
            CadKind::Rhino => "Rhino",
        }
    }

    /// The contents say which reader; a file that is neither goes to the one its name says, to say what is wrong.
    fn of(bytes: &[u8], file: &str) -> CadKind {
        if detects_freecad(bytes) {
            CadKind::Freecad
        } else if nodalia_3dm::detect(bytes) || !is_freecad_path(file) {
            CadKind::Rhino
        } else {
            CadKind::Freecad
        }
    }
}

/// The program that wrote a FreeCAD or Rhino file, `FreeCAD` or `Rhino`; `None` for any other file name.
pub fn native_cad_system(bytes: &[u8], file: &str) -> Option<&'static str> {
    is_native_cad_path(file).then(|| CadKind::of(bytes, file).system())
}

struct Body {
    name: String,
    hidden: bool,
    brep: nodalia_brep::topology::Brep,
}

fn read(kind: CadKind, bytes: &[u8]) -> Result<(Vec<Body>, Vec<String>), String> {
    Ok(match kind {
        CadKind::Freecad => {
            let d = nodalia_fcstd::read(bytes).map_err(|e| e.to_string())?;
            (d.bodies.into_iter().map(|b| Body { name: b.name, hidden: b.hidden, brep: b.brep }).collect(), d.warnings)
        }
        CadKind::Rhino => {
            let d = nodalia_3dm::read(bytes).map_err(|e| e.to_string())?;
            (d.bodies.into_iter().map(|b| Body { name: b.name, hidden: b.hidden, brep: b.brep }).collect(), d.warnings)
        }
    })
}

fn restate(bytes: &[u8], file: &str) -> Result<(String, Vec<String>), String> {
    let name = file_name(file);
    let kind = CadKind::of(bytes, file);
    let (bodies, mut warnings) = read(kind, bytes).map_err(|e| format!("{name}: {e}"))?;
    let stem = file_stem(file);
    let items: Vec<nodalia_step::write::Item<'_>> = bodies
        .iter()
        .map(|b| nodalia_step::write::Item { name: if b.name.trim().is_empty() { &stem } else { &b.name }, brep: &b.brep, hidden: b.hidden })
        .collect();
    let written = nodalia_step::write::write(&items, kind.system()).map_err(|e| {
        let why = match &e {
            nodalia_step::write::WriteError::NothingWritten(why) => why.first().map(|w| format!(" ({w})")).unwrap_or_default(),
            nodalia_step::write::WriteError::NoItems => String::new(),
        };
        format!("{name}: this {} file has no solids that can be imported{why}", kind.system())
    })?;
    warnings.extend(written.warnings);
    Ok((written.text, warnings))
}

/// A FreeCAD or Rhino file as STEP text, with what was left out or is doubtful.
pub fn native_cad_to_step(bytes: &[u8], file: &str) -> Result<(String, Vec<String>), String> {
    let name = file_name(file);
    if !is_native_cad_path(file) {
        return Err(format!("{name}: not supported (FreeCAD .FCStd and Rhino .3dm only)"));
    }
    catch_unwind(AssertUnwindSafe(|| restate(bytes, file))).unwrap_or_else(|_| Err(format!("{name}: the file could not be read (a fault in Torno)")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK_FCSTD: &[u8] = include_bytes!("../tests/fixtures/native_cad/block.FCStd");
    const BLOCK_3DM: &[u8] = include_bytes!("../tests/fixtures/native_cad/block.3dm");
    const PAIR_3DM: &[u8] = include_bytes!("../tests/fixtures/native_cad/pair.3dm");

    #[test]
    fn a_block_comes_through_as_one_named_solid() {
        for (bytes, file) in [(BLOCK_FCSTD, "block.FCStd"), (BLOCK_3DM, "block.3dm"), (BLOCK_3DM, "BLOCK.FCSTD")] {
            let (text, warnings) = native_cad_to_step(bytes, file).unwrap();
            assert!(warnings.is_empty(), "{file}: {warnings:?}");
            assert!(text.contains("MANIFOLD_SOLID_BREP"), "{file}");
            let feature = crate::step_import_feature(bytes, file).unwrap();
            assert_eq!(feature.body_names, ["Block"], "{file}");
            assert_eq!(feature.name, "Block", "{file}");
            let volume = torno_kernel::measure(&feature.import.bodies[0].body).unwrap().volume;
            assert!((volume - 6000.0).abs() < 1e-6, "{file}: {volume}");
        }
    }

    #[test]
    fn hidden_objects_start_hidden_and_none_is_skipped() {
        let feature = crate::step_import_feature(PAIR_3DM, "pair.3dm").unwrap();
        assert_eq!(feature.body_names, ["Seen", "Unseen"]);
        assert_eq!(feature.invisible, [false, true]);
        let torno_doc::FeatureKind::Import { skip, step, records, file, .. } = &feature.kind else { panic!("not an import") };
        assert!(skip.is_empty() && records.is_none() && !step.is_empty());
        assert_eq!(file, "pair.3dm");
    }

    #[test]
    fn what_cannot_be_read_is_refused_with_the_files_name() {
        let step = b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n".as_slice();
        let cases: [(&[u8], &str); 10] = [
            (step, "part.3dm"),
            (step, "part.FCStd"),
            (b"\0\0garbage", "junk.3dm"),
            (b"PK\x03\x04garbage and more garbage", "junk.fcstd"),
            (b"", "empty.fcstd"),
            (b"", "empty.3dm"),
            (b"700 0 1 0\n", "old.sat"),
            (b"ASM BinaryFile4", "old.smb"),
            (BLOCK_FCSTD, "block.f3d"),
            (BLOCK_FCSTD, "block.sldprt"),
        ];
        for (bytes, file) in cases {
            let error = native_cad_to_step(bytes, &format!("/some/folder/{file}")).unwrap_err();
            assert!(error.starts_with(&format!("{file}: ")), "{error}");
        }
    }

    #[test]
    fn damaged_files_give_an_error_or_bodies() {
        for (bytes, file) in [(BLOCK_FCSTD, "block.FCStd"), (BLOCK_3DM, "block.3dm"), (PAIR_3DM, "pair.3dm")] {
            let _ = native_cad_to_step(&bytes[..bytes.len() / 2], file);
            for at in (0..bytes.len()).step_by(397) {
                let mut bad = bytes.to_vec();
                bad[at] ^= 0x5a;
                if let Err(e) = native_cad_to_step(&bad, file) {
                    assert!(e.starts_with(file) && !e.contains("fault in Torno"), "byte {at}: {e}");
                }
            }
        }
    }
}
