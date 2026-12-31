// SPDX-License-Identifier: MIT OR Apache-2.0
//! Nodalia's own reader and writer of STEP files (ISO 10303-21 with the schemas of AP203, AP214 and AP242), experimental.
//!
//! [`read`] takes the bytes of a file and gives the solids in it as `nodalia-brep` solids in millimetres, where each of them is
//! in the assembly, and an account of everything that was not taken. A solid is only given out when the kernel's own check finds
//! it valid; one that is not is in [`Import::rejected`] with the reasons.
//!
//! What a file holds that is not a solid (surfaces, wires, meshes, colours, dimensions and tolerances) is not read. Bodies of
//! that kind are listed one by one in [`Import::rejected`], everything else by type in [`Import::unread`].
//!
//! [`write()`] goes the other way, from `nodalia-brep` solids and sheets to the text of an AP214 file: see [`mod@write`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod assembly;
mod draft;
mod geometry;
mod model;
pub mod part21;
mod recognise;
pub mod text;
mod topology;
mod units;
pub mod write;

use assembly::Structure;
use geometry::Geometry;
use model::{Model, kind};
use nodalia_brep::topology::Brep;
use nodalia_brep::{Tolerance, Transform};
use part21::{Exchange, Problem};
use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
pub use write::{Item, WriteError, Written, write};

/// The least of the coarsest tolerance (mm) a solid may need: many writers say `1e-7` and keep to `1e-4`.
const ALWAYS_ALLOWED: f64 = 1.0e-3;
/// The coarsest tolerance (mm) whatever the file says.
const NEVER_ABOVE: f64 = 0.1;
/// Most reasons kept for one rejected solid.
const MAX_REASONS: usize = 50;

/// A solid of the file.
#[derive(Debug, Clone)]
pub struct Part {
    /// The name of the instance (`#12`).
    pub id: u64,
    /// The name of the product it belongs to, or else its own.
    pub name: String,
    /// One solid, in millimetres, in the coordinates it is written in.
    pub brep: Brep,
    /// What it is valid within. Finer than what the file states wherever the solid allows it.
    pub tolerance: Tolerance,
    /// What was changed to make it valid; in an exact file nothing but seams.
    pub repairs: Vec<String>,
}

/// A place where a solid is.
#[derive(Debug, Clone)]
pub struct Instance {
    /// The place in [`Import::parts`].
    pub part: usize,
    pub transform: Transform,
    /// The products from the root of the assembly down to the solid's own.
    pub path: Vec<String>,
}

/// A body that was not taken, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Rejected {
    pub id: u64,
    pub kind: String,
    pub reasons: Vec<String>,
}

/// What was read from a file and what was not.
#[derive(Debug, Clone, Default)]
pub struct Import {
    pub schemas: Vec<String>,
    pub parts: Vec<Part>,
    pub instances: Vec<Instance>,
    pub rejected: Vec<Rejected>,
    /// What was assumed where the file is not clear.
    pub notes: Vec<String>,
    /// What is wrong with the text of the file.
    pub problems: Vec<Problem>,
    /// How many problems there are, those not listed included.
    pub problem_count: usize,
    /// How many instances of every type nothing was read from.
    pub unread: BTreeMap<String, usize>,
}

impl Import {
    /// Every solid where it is, instance by instance.
    pub fn placed(&self) -> nodalia_brep::Result<Vec<Brep>> {
        self.instances.iter().filter_map(|i| self.parts.get(i.part).map(|p| p.brep.moved(&i.transform))).collect()
    }
}

/// Bodies that are not solids.
const OTHER_BODIES: &[(&str, &str)] = &[
    ("SHELL_BASED_SURFACE_MODEL", "surfaces that enclose no solid are not read"),
    ("FACE_BASED_SURFACE_MODEL", "surfaces that enclose no solid are not read"),
    ("GEOMETRIC_SET", "loose points, curves and surfaces are not read"),
    ("GEOMETRIC_CURVE_SET", "loose points and curves are not read"),
    ("EDGE_BASED_WIREFRAME_MODEL", "wires are not read"),
    ("SHELL_BASED_WIREFRAME_MODEL", "wires are not read"),
    ("TESSELLATED_SOLID", "meshes are not read"),
    ("TESSELLATED_SHELL", "meshes are not read"),
    ("CSG_SOLID", "solids given by the operations that make them are not read"),
    ("EXTRUDED_AREA_SOLID", "solids given by the operations that make them are not read"),
    ("REVOLVED_AREA_SOLID", "solids given by the operations that make them are not read"),
    ("SWEPT_DISK_SOLID", "solids given by the operations that make them are not read"),
];

/// Read a STEP file. The error is for something that is not a STEP file at all; everything else is in the answer.
pub fn read(data: &[u8]) -> Result<Import, String> {
    let file = Exchange::parse(data)?;
    let mut out = import(&file);
    (out.problems, out.problem_count) = (file.problems, file.problem_count);
    Ok(out)
}

/// The solids of a file whose text has been read.
pub fn import(file: &Exchange) -> Import {
    let model = Model::new(file);
    let mut structure = Structure::new(&model);
    let mut out = Import { schemas: file.schemas(), ..Import::default() };
    // A solid is made once, however often it is placed.
    let mut made: HashMap<u64, Option<usize>> = HashMap::new();
    for p in std::mem::take(&mut structure.placed) {
        let part = match made.get(&p.solid) {
            Some(known) => *known,
            None => {
                let units = match structure.found_in.get(&p.solid) {
                    Some(&r) => structure.units_of(r),
                    None => units::Units::DEFAULT,
                };
                let made_now = match solid(&model, units, p.solid) {
                    Ok(mut part) => {
                        if let Some(name) = p.path.last().filter(|n| !n.is_empty()) {
                            part.name.clone_from(name);
                        }
                        out.parts.push(part);
                        Some(out.parts.len() - 1)
                    }
                    Err(r) => {
                        out.rejected.push(r);
                        None
                    }
                };
                made.insert(p.solid, made_now);
                made_now
            }
        };
        if let Some(part) = part {
            out.instances.push(Instance { part, transform: p.transform, path: p.path });
        }
    }
    for i in &file.instances {
        for (name, reason) in OTHER_BODIES {
            if model::is(i, name) {
                out.rejected.push(Rejected { id: i.id, kind: kind(i), reasons: vec![(*reason).to_string()] });
                break;
            }
        }
    }
    out.notes = structure.notes;
    out.unread = model.unread();
    out
}

fn solid(model: &Model, units: units::Units, id: u64) -> Result<Part, Rejected> {
    let instance = model.get(id).ok();
    let coarsest = units.uncertainty.unwrap_or(0.0).clamp(ALWAYS_ALLOWED, NEVER_ABOVE);
    let geometry = Geometry { model, units, fit: coarsest.min(ALWAYS_ALLOWED) };
    // The last resort against a defect in this crate or the kernel: the other solids are still read.
    let made = catch_unwind(AssertUnwindSafe(|| topology::solid(&geometry, id, coarsest).and_then(|d| d.finish(coarsest))));
    match made.unwrap_or_else(|_| Err(vec!["an internal error; please report this file".into()])) {
        Ok(f) => {
            let name = instance.and_then(|i| i.records.first()).map(|r| model::text(r.values.first())).unwrap_or_default();
            Ok(Part { id, name, brep: f.brep, tolerance: f.tolerance, repairs: f.repairs })
        }
        Err(mut reasons) => {
            let more = reasons.len().saturating_sub(MAX_REASONS);
            reasons.truncate(MAX_REASONS);
            if more > 0 {
                reasons.push(format!("and {more} more"));
            }
            Err(Rejected { id, kind: instance.map(kind).unwrap_or_default(), reasons })
        }
    }
}
