// SPDX-License-Identifier: MIT OR Apache-2.0
//! Nodalia's own reader of FreeCAD `.FCStd` files: the solids and sheets of a document as `nodalia-brep` B-reps in
//! millimetres, with the names their author gave them, their placements applied and their visibility.
//!
//! A `.FCStd` file is a zip with `Document.xml` (the objects and their properties), `GuiDocument.xml` (what was
//! shown) and one Open CASCADE BREP file for every shape, whose text format is published in the Open CASCADE
//! documentation. Exact geometry stays exact; nothing is tessellated. Experimental.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod archive;
mod brp;
mod convert;
mod document;
mod geom;
pub mod history;
mod scene;

use nodalia_brep::Tolerance;
use nodalia_brep::check::Severity;
use nodalia_brep::topology::Brep;
use std::collections::HashMap;
use std::fmt;

/// Deepest nesting of anything that is followed.
pub(crate) const MAX_DEPTH: usize = 64;

/// One solid or one sheet of a document.
#[derive(Debug, Clone)]
pub struct Body {
    /// The object's name as its author sees it.
    pub name: String,
    /// Saved as not visible.
    pub hidden: bool,
    /// In millimetres, placements applied: one solid, or shells without a solid.
    pub brep: Brep,
}

/// What a file holds.
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub bodies: Vec<Body>,
    /// What was left out or is doubtful, in sentences for the person who opened the file.
    pub warnings: Vec<String>,
}

/// Why a file cannot be read at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    NotFcstd,
    Damaged(String),
    TooLarge,
    /// The document was read and holds no solid and no sheet; the warnings say what was left out.
    Nothing(Vec<String>),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::NotFcstd => f.write_str("This is not a FreeCAD document."),
            ReadError::Damaged(why) => write!(f, "The FreeCAD document is damaged or cut short ({why}). Save it again in FreeCAD."),
            ReadError::TooLarge => f.write_str("The FreeCAD document is too large to read."),
            ReadError::Nothing(warnings) if warnings.is_empty() => f.write_str("The FreeCAD document holds no solid and no surface."),
            ReadError::Nothing(warnings) => write!(f, "Nothing in the FreeCAD document could be read: {}", warnings.join(" ")),
        }
    }
}

impl std::error::Error for ReadError {}

/// Whether the bytes are a FreeCAD document.
pub fn detect(bytes: &[u8]) -> bool {
    let Ok(mut zip) = archive::Archive::open(bytes) else { return false };
    let Some(start) = zip.start_of("Document.xml", 4096) else { return false };
    let text = String::from_utf8_lossy(&start);
    text.contains("<Document") && (text.contains("SchemaVersion") || text.contains("FreeCAD"))
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// Reads the bodies of a document.
pub fn read(bytes: &[u8]) -> Result<Document, ReadError> {
    let mut zip = archive::Archive::open(bytes)?;
    let xml = text(zip.entry("Document.xml")?.ok_or(ReadError::NotFcstd)?);
    let objects = document::read_document(&xml)?;
    let mut warnings = Vec::new();
    let visibility = match zip.entry("GuiDocument.xml")? {
        Some(gui) => document::read_visibility(&text(gui)).unwrap_or_else(|_| {
            warnings.push("What was hidden could not be read from the view settings; the objects' own setting is used.".to_owned());
            HashMap::new()
        }),
        None => HashMap::new(),
    };
    let mut lists = HashMap::new();
    for o in &objects {
        for name in ["PlacementList", "ScaleList"] {
            if let Some(file) = o.file(name)
                && let Some(data) = zip.entry(file)?
            {
                lists.insert(file.to_owned(), data);
            }
        }
    }
    let mut scene = scene::Scene::new(&objects, visibility, lists);
    let shown = scene.shown()?;
    warnings.append(&mut scene.warnings);

    let mut document = Document { bodies: Vec::new(), warnings };
    // Shapes used more than once are parsed once.
    let mut shapes: HashMap<String, Option<std::rc::Rc<brp::ShapeSet>>> = HashMap::new();
    let mut budget = convert::Budget::default();
    for s in shown {
        let set = match shapes.get(&s.file) {
            Some(set) => set.clone(),
            None => {
                let set = shape(&mut zip, &s.file, &s.name, &mut document.warnings)?;
                shapes.insert(s.file.clone(), set.clone());
                set
            }
        };
        let Some(set) = set else { continue };
        let converted = match convert::bodies(&set, s.by, &mut budget) {
            Ok(c) => c,
            Err(why) => {
                document.warnings.push(format!("{} was left out: {why}.", s.name));
                continue;
            }
        };
        for body in converted {
            match body {
                Ok(c) => {
                    if let Some(finding) = check(&c) {
                        document.warnings.push(format!("{} may be faulty: {finding}.", s.name));
                    }
                    document.bodies.push(Body { name: s.name.clone(), hidden: s.hidden, brep: c.brep });
                }
                Err(why) => document.warnings.push(format!("A part of {} was left out: {why}.", s.name)),
            }
        }
    }
    if document.bodies.is_empty() {
        return Err(ReadError::Nothing(document.warnings));
    }
    Ok(document)
}

fn shape(zip: &mut archive::Archive, file: &str, name: &str, warnings: &mut Vec<String>) -> Result<Option<std::rc::Rc<brp::ShapeSet>>, ReadError> {
    let Some(data) = zip.entry(file)? else {
        warnings.push(format!("{name} was left out: its shape is missing from the file."));
        return Ok(None);
    };
    if data.is_empty() {
        return Ok(None);
    }
    if !data.windows(16).take(200).any(|w| w == b"CASCADE Topology") {
        warnings.push(format!("{name} was left out: its shape is stored in a form that is not supported (save without binary BREP in FreeCAD)."));
        return Ok(None);
    }
    match brp::parse(&text(data)) {
        Ok(set) => Ok(Some(std::rc::Rc::new(set))),
        Err(why) => {
            warnings.push(format!("{name} was left out: its shape cannot be read ({why})."));
            Ok(None)
        }
    }
}

/// The first fault the kernel finds in a body.
fn check(c: &convert::Converted) -> Option<String> {
    let linear = (2.0 * c.tolerance).clamp(1.0e-6, 1.0);
    let tolerance = Tolerance::new(linear, 1.0e-9).unwrap_or(Tolerance::DEFAULT);
    let report = c.brep.validate(&tolerance);
    let mut errors = report.findings.iter().filter(|f| f.severity == Severity::Error).filter(|f| !(c.sheet && is_open(&f.message)));
    let first = errors.next()?;
    let more = errors.count();
    Some(if more == 0 { first.message.clone() } else { format!("{} (and {more} more)", first.message) })
}

/// What every open sheet has: no solid, edges with one face only, and counts that only fit a closed shell.
fn is_open(message: &str) -> bool {
    message.contains("no solid") || message.contains("used by 1 coedges") || message.contains("violates Euler")
}
