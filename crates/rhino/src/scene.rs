// SPDX-License-Identifier: MIT OR Apache-2.0
//! From object records to bodies: which objects show, what they are called, and blocks used where they are placed.

use crate::budget::Budget;
use crate::chunk::{Reader, Result};
use crate::document::{File, Object, kind};
use crate::shape::Shape;
use crate::{Body, MAX_DEPTH, brep, class, convert, extrusion, surface};
use nodalia_brep::math::{Mat3, Transform, Vec3};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Most block uses that are followed.
const MAX_PLACED: usize = 100_000;
/// Most threads that convert objects at the same time.
const MAX_THREADS: usize = 16;

/// One object to convert, where it shows.
struct Job {
    shape: Arc<Shape>,
    by: Transform,
    name: String,
    label: String,
    hidden: bool,
}

/// The bodies of one object, and what there is to say about them.
#[derive(Default)]
struct Outcome {
    bodies: Vec<Body>,
    warnings: Vec<String>,
}

/// A place where an object shows.
struct Placed {
    by: Transform,
    name: String,
    hidden: bool,
    depth: usize,
}

pub(crate) struct Scene<'a> {
    file: File<'a>,
    by_id: HashMap<[u8; 16], usize>,
    /// Shapes are read once, however often a block uses them.
    shapes: HashMap<usize, Option<Arc<Shape>>>,
    budget: Budget,
    placed: usize,
    meshes: usize,
    subd: usize,
    jobs: Vec<Job>,
}

fn matrix(mut r: Reader) -> Result<([u8; 16], Transform)> {
    r.version()?;
    let definition = r.uuid()?;
    let mut m = [0.0; 16];
    for x in &mut m {
        *x = r.number()?;
    }
    if [m[12], m[13], m[14]].iter().any(|x| x.abs() > 1.0e-9) || (m[15] - 1.0).abs() > 1.0e-9 {
        return Err("a block placed in perspective".to_owned());
    }
    let linear = Mat3 { m: [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]] };
    Ok((definition, Transform { linear, translation: Vec3::new(m[3], m[7], m[11]) }))
}

impl<'a> Scene<'a> {
    pub fn new(file: File<'a>) -> Scene<'a> {
        let by_id = file.objects.iter().enumerate().filter(|(_, o)| o.attributes.member).map(|(i, o)| (o.attributes.id, i)).collect();
        Scene { file, by_id, shapes: HashMap::new(), budget: Budget::default(), placed: 0, meshes: 0, subd: 0, jobs: Vec::new() }
    }

    /// The bodies of everything that shows, and the warnings about the model.
    pub fn read(mut self) -> (Vec<Body>, Vec<String>) {
        self.place();
        let mut bodies = Vec::new();
        for outcome in convert_all(&self.jobs, self.file.tolerance) {
            bodies.extend(outcome.bodies);
            self.file.warnings.extend(outcome.warnings);
        }
        if self.meshes > 0 {
            self.file.warnings.push(format!("{} mesh objects were left out: a mesh is not an exact solid or surface.", self.meshes));
        }
        if self.subd > 0 {
            self.file.warnings.push(format!("{} SubD objects were left out: SubD is not supported yet. Convert them to NURBS in Rhino.", self.subd));
        }
        (bodies, self.file.warnings)
    }

    /// What to call an object in a warning.
    fn label(&self, object: usize, name: &str) -> String {
        if !name.is_empty() {
            return name.to_owned();
        }
        let layer = self.file.objects.get(object).map_or("", |o| self.file.layer_name(o.attributes.layer));
        if layer.is_empty() { format!("Object {}", object + 1) } else { format!("Object {} on layer {layer}", object + 1) }
    }

    /// Lists the objects that show and where.
    fn place(&mut self) {
        let scale = self.file.unit;
        for i in 0..self.file.objects.len() {
            let Some(o) = self.file.objects.get(i) else { continue };
            let a = &o.attributes;
            if a.member || a.page {
                continue;
            }
            let hidden = a.hidden || self.file.layer_hidden(a.layer);
            let by = Transform { linear: Mat3 { m: [[scale, 0.0, 0.0], [0.0, scale, 0.0], [0.0, 0.0, scale]] }, translation: Vec3::ZERO };
            let place = Placed { by, name: a.name.clone(), hidden, depth: 0 };
            self.object(i, &place, &mut Vec::new());
            if self.budget.spent() || self.placed > MAX_PLACED {
                self.file.warnings.push("The model is too large: the rest of it was left out.".to_owned());
                break;
            }
        }
    }

    fn object(&mut self, i: usize, place: &Placed, within: &mut Vec<[u8; 16]>) {
        let Some(o) = self.file.objects.get(i) else { return };
        let layer = o.attributes.layer;
        if class::INSTANCE_REF.contains(&o.class) {
            self.instance(i, place, within);
            return;
        }
        let Some(shape) = self.shape(i, &place.name) else { return };
        let name = if place.name.is_empty() { self.file.layer_name(layer).to_owned() } else { place.name.clone() };
        let label = self.label(i, &place.name);
        // What a block repeats counts every time.
        if let Err(why) = self.budget.points(shape.size()) {
            self.file.warnings.push(format!("{label} was left out: {why}."));
            return;
        }
        self.jobs.push(Job { shape, by: place.by, name, label, hidden: place.hidden });
    }

    fn instance(&mut self, i: usize, place: &Placed, within: &mut Vec<[u8; 16]>) {
        let label = self.label(i, &place.name);
        let Some(o) = self.file.objects.get(i) else { return };
        let (id, by) = match matrix(o.data) {
            Ok(m) => m,
            Err(why) => {
                self.file.warnings.push(format!("{label} was left out: {why}."));
                return;
            }
        };
        let Some(definition) = self.file.definitions.get(&id) else {
            self.file.warnings.push(format!("{label} was left out: its block definition is missing."));
            return;
        };
        if within.contains(&id) || place.depth >= MAX_DEPTH {
            self.file.warnings.push(format!("{label} was left out: its block contains itself or nests too deeply."));
            return;
        }
        if definition.linked {
            self.file.warnings.push(format!("{label} was left out: its block is linked from another file. Embed it in Rhino."));
            return;
        }
        let (members, called) = (definition.members.clone(), definition.name.clone());
        within.push(id);
        for member in members {
            self.placed += 1;
            if self.placed > MAX_PLACED || self.budget.spent() {
                break;
            }
            let Some(&m) = self.by_id.get(&member) else {
                self.file.warnings.push(format!("A part of {label} was left out: it is missing from the file."));
                continue;
            };
            let Some(a) = self.file.objects.get(m).map(|o| &o.attributes) else { continue };
            // The name of the use, then the member's own, then the block's.
            let name = [&place.name, &a.name, &called].into_iter().find(|n| !n.is_empty()).cloned().unwrap_or_default();
            let hidden = place.hidden || a.hidden || self.file.layer_hidden(a.layer);
            let inner = Placed { by: place.by.after(&by), name, hidden, depth: place.depth + 1 };
            self.object(m, &inner, within);
        }
        within.pop();
    }

    /// The shape of an object, or `None` for one that is not a solid or a surface or cannot be read.
    fn shape(&mut self, i: usize, name: &str) -> Option<Arc<Shape>> {
        if let Some(shape) = self.shapes.get(&i) {
            return shape.clone();
        }
        let o = self.file.objects.get(i)?;
        self.budget.object();
        let read = read(o, &self.file, &mut self.budget);
        match o.kind {
            kind::MESH => self.meshes += 1,
            kind::SUBD => self.subd += 1,
            _ => {}
        }
        let shape = match read {
            Some(Ok(shape)) => Some(Arc::new(shape)),
            Some(Err(why)) => {
                let label = self.label(i, name);
                self.file.warnings.push(format!("{label} was left out: {why}."));
                None
            }
            None => None,
        };
        self.shapes.insert(i, shape.clone());
        shape
    }
}

fn convert_one(job: &Job, tolerance: f64) -> Outcome {
    let mut out = Outcome::default();
    let mut budget = Budget::default();
    let label = &job.label;
    let converted = job.shape.moved(&job.by, &mut budget).and_then(|moved| convert::bodies(&moved, tolerance, &mut budget));
    let converted = match converted {
        Ok(c) => c,
        Err(why) => {
            out.warnings.push(format!("{label} was left out: {why}."));
            return out;
        }
    };
    for body in converted {
        match body {
            Ok(c) => {
                if let Some(doubt) = c.doubt {
                    out.warnings.push(format!("{label} was read as a surface, not a solid: {doubt}."));
                }
                if let Some(fault) = c.fault {
                    out.warnings.push(format!("{label} may be faulty: {fault}."));
                }
                out.bodies.push(Body { name: job.name.clone(), hidden: job.hidden, brep: c.brep });
            }
            Err(why) => out.warnings.push(format!("A part of {label} was left out: {why}.")),
        }
    }
    out
}

/// Converts the objects, several at a time where the machine can, in the order given.
fn convert_all(jobs: &[Job], tolerance: f64) -> Vec<Outcome> {
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, Outcome)>> = Mutex::new(Vec::with_capacity(jobs.len()));
    let work = || loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(job) = jobs.get(i) else { break };
        let outcome = convert_one(job, tolerance);
        done.lock().unwrap_or_else(PoisonError::into_inner).push((i, outcome));
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(MAX_THREADS).min(jobs.len());
    std::thread::scope(|scope| {
        for _ in 1..threads {
            // Where no thread can be started, this one does the work.
            if std::thread::Builder::new().spawn_scoped(scope, work).is_err() {
                break;
            }
        }
        work();
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// The class says what an object is; the type only says what to do with one of an unknown class.
fn read(o: &Object, file: &File, budget: &mut Budget) -> Option<Result<Shape>> {
    let mut data = o.data;
    let class = &o.class;
    Some(if class::BREP.contains(class) {
        brep::read(&mut data, file.versions, budget)
    } else if class::EXTRUSION.contains(class) {
        extrusion::read(&mut data, file.tolerance / file.unit, budget)
    } else if [&class::NURBS_SURFACE[..], &class::PLANE_SURFACE, &class::REV_SURFACE, &class::SUM_SURFACE].iter().any(|c| c.contains(class)) {
        surface::data_of(class, &mut data, 0, budget).and_then(|s| Shape::of_surface(s, budget))
    } else if matches!(o.kind, kind::SURFACE | kind::BREP | kind::EXTRUSION | kind::INSTANCE) && !class::SUBD.contains(class) {
        Err("it is of a kind this reader does not know".to_owned())
    } else {
        return None;
    })
}
