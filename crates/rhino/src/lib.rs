// SPDX-License-Identifier: MIT OR Apache-2.0
//! Nodalia's own reader of Rhino `.3dm` files: the solids and sheets of a model as `nodalia-brep` B-reps in
//! millimetres, with their names, the visibility of objects and layers, and blocks placed where they are used.
//!
//! The format is read from the MIT-licensed description McNeel publishes with openNURBS. B-reps, extrusions and
//! free surfaces stay exact; meshes and SubD objects are left out with a warning. Experimental.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod brep;
mod budget;
mod chunk;
mod class;
mod convert;
mod curve;
mod document;
mod extrusion;
mod scene;
mod shape;
mod surface;

use nodalia_brep::topology::Brep;
use std::fmt;

/// Deepest nesting of anything that is followed.
pub(crate) const MAX_DEPTH: usize = 64;
/// Largest file that is read.
const MAX_INPUT: usize = 512 << 20;

/// One solid or one sheet of a model.
#[derive(Debug, Clone)]
pub struct Body {
    /// The object's name, else its layer's name, else empty.
    pub name: String,
    /// The object or a layer it is on is not shown.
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
    NotRhino,
    /// Written by Rhino 1, whose layout is different.
    OldVersion,
    Damaged(String),
    TooLarge,
    /// The model was read and holds no solid and no sheet; the warnings say what was left out.
    Nothing(Vec<String>),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::NotRhino => f.write_str("This is not a Rhino model."),
            ReadError::OldVersion => f.write_str("Models saved by Rhino 1 are not supported. Open it in a newer Rhino and save it again."),
            ReadError::Damaged(why) => write!(f, "The Rhino model is damaged or cut short ({why}). Save it again in Rhino."),
            ReadError::TooLarge => f.write_str("The Rhino model is too large to read."),
            ReadError::Nothing(warnings) if warnings.is_empty() => f.write_str("The Rhino model holds no solid and no surface."),
            ReadError::Nothing(warnings) => write!(f, "Nothing in the Rhino model could be read: {}", warnings.join(" ")),
        }
    }
}

impl std::error::Error for ReadError {}

/// Whether the bytes are a Rhino model.
pub fn detect(bytes: &[u8]) -> bool {
    bytes.starts_with(document::MAGIC)
}

/// Reads the bodies of a model.
pub fn read(bytes: &[u8]) -> Result<Document, ReadError> {
    if !detect(bytes) {
        return Err(ReadError::NotRhino);
    }
    if bytes.len() > MAX_INPUT {
        return Err(ReadError::TooLarge);
    }
    let (bodies, warnings) = scene::Scene::new(document::parse(bytes)?).read();
    if bodies.is_empty() {
        return Err(ReadError::Nothing(warnings));
    }
    Ok(Document { bodies, warnings })
}
