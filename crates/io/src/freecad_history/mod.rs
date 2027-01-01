// SPDX-License-Identifier: MIT OR Apache-2.0
//! A FreeCAD document's history rebuilt as Torno features: sketches, extrusions, revolutions, primitives, fillets,
//! chamfers, mirrors and patterns. All or nothing for what is shown and what that is built from: what cannot be
//! rebuilt there is an error, while a hidden object nothing shown uses is left out. The result is checked against
//! the file's own solids before it is returned.

mod check;
mod features;
mod sketch;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};

use nodalia_brep::math::{Transform, Vec3 as Point};
use nodalia_fcstd::history::{History, Object};
use solidcore_record::{Plane, Vec3};
use torno_doc::{BodyName, Document, Expr, FeatureKind, Operation, PlaneRef, copy_name};
use torno_geom::PlaneGeom;

use crate::cad_import::{detects_freecad, file_name, is_freecad_path};

/// Most objects that make features.
const MAX_FEATURES: usize = 2000;
/// Most objects a warning names.
const LABELS_LISTED: usize = 10;
/// Deepest nesting of containers that is followed.
const MAX_DEPTH: usize = 64;

/// A FreeCAD document's history as a design.
pub struct NativeDesign {
    /// The rebuilt features, all in the root component.
    pub doc: Document,
    /// What came over only in part.
    pub warnings: Vec<String>,
}

/// A number as an expression writes it.
pub(super) fn number(value: f64) -> String {
    let rounded = (value * 1.0e9).round() / 1.0e9;
    let rounded = if rounded.is_finite() { rounded } else { value };
    format!("{}", if rounded == 0.0 { 0.0 } else { rounded })
}

pub(super) fn millimetres(value: f64) -> Expr {
    Expr::new(format!("{} mm", number(value)))
}

pub(super) fn degrees(value: f64) -> Expr {
    Expr::new(format!("{} deg", number(value)))
}

pub(super) fn vector(p: Point) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}

/// What an object of a type becomes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Sketch,
    Extrude,
    Revolve,
    Primitive,
    Fillet,
    Chamfer,
    Mirror,
    Linear,
    Polar,
    /// A transform Torno has no feature for.
    Transform(&'static str),
    /// Makes nothing, though others may refer to it.
    Nothing,
    /// Refused when it has a solid or a face.
    Other,
}

const PRIMITIVES: [&str; 5] = ["Box", "Cylinder", "Cone", "Sphere", "Torus"];
const OTHER_PRIMITIVES: [&str; 4] = ["Wedge", "Prism", "Ellipsoid", "Helix"];

/// The shape a primitive's type names: `Box` for `Part::Box`, `PartDesign::AdditiveBox` and so on.
fn primitive_of(type_name: &str) -> Option<&str> {
    type_name
        .strip_prefix("Part::")
        .or_else(|| type_name.strip_prefix("PartDesign::Additive"))
        .or_else(|| type_name.strip_prefix("PartDesign::Subtractive"))
}

fn role(type_name: &str) -> Role {
    match type_name {
        "Sketcher::SketchObject" | "Sketcher::SketchObjectPython" => Role::Sketch,
        "PartDesign::Pad" | "PartDesign::Pocket" | "Part::Extrusion" => Role::Extrude,
        "PartDesign::Revolution" | "PartDesign::Groove" | "Part::Revolution" => Role::Revolve,
        "PartDesign::Fillet" | "Part::Fillet" => Role::Fillet,
        "PartDesign::Chamfer" | "Part::Chamfer" => Role::Chamfer,
        "PartDesign::Mirrored" => Role::Mirror,
        "PartDesign::LinearPattern" => Role::Linear,
        "PartDesign::PolarPattern" => Role::Polar,
        "PartDesign::MultiTransform" => Role::Transform("multi transform"),
        "PartDesign::Scaled" => Role::Transform("scaled"),
        "PartDesign::Body"
        | "App::DocumentObjectGroup"
        | "App::DocumentObjectGroupPython"
        | "App::Part"
        | "Spreadsheet::Sheet"
        | "App::VarSet"
        | "App::Origin"
        | "App::Line"
        | "App::Plane"
        | "App::Point"
        | "App::LocalCoordinateSystem"
        | "PartDesign::Plane"
        | "PartDesign::Line"
        | "PartDesign::Point"
        | "PartDesign::CoordinateSystem"
        | "PartDesign::ShapeBinder"
        | "PartDesign::SubShapeBinder"
        | "Part::DatumPlane"
        | "Part::DatumLine"
        | "Part::DatumPoint" => Role::Nothing,
        other if primitive_of(other).is_some_and(|p| PRIMITIVES.contains(&p)) => Role::Primitive,
        _ => Role::Other,
    }
}

/// Holds objects and moves them.
fn places(o: &Object) -> bool {
    matches!(o.type_name.as_str(), "PartDesign::Body" | "App::Part" | "Assembly::AssemblyObject" | "Assembly::AssemblyLink")
}

/// A folder of objects, which lists them without showing or hiding them.
fn is_group(o: &Object) -> bool {
    matches!(o.type_name.as_str(), "App::DocumentObjectGroup" | "App::DocumentObjectGroupPython")
}

/// Where a rebuilt sketch lies.
#[derive(Clone, Copy)]
pub(super) struct SketchPlace {
    pub id: u64,
    pub origin: Point,
    pub x: Point,
    pub y: Point,
    pub normal: Point,
}

struct Rebuild<'a> {
    history: History<'a>,
    doc: Document,
    warnings: Vec<String>,
    /// The container of each object: the one that places it, else a group.
    holders: HashMap<String, usize>,
    sketches: HashMap<String, SketchPlace>,
    /// The solid features made, by object name.
    features: HashMap<String, u64>,
    /// The Torno body each FreeCAD body has become, by the Body object's name.
    bodies: HashMap<String, BodyName>,
    body_names: BTreeSet<String>,
}

impl Rebuild<'_> {
    fn holders(history: &History<'_>) -> HashMap<String, usize> {
        let mut holders: HashMap<String, usize> = HashMap::new();
        for (i, o) in history.objects.iter().enumerate() {
            for child in o.links("Group") {
                let held = holders.entry(child.to_owned()).or_insert(i);
                if places(o) && !history.objects.get(*held).is_some_and(places) {
                    *held = i;
                }
            }
        }
        holders
    }

    /// The containers of an object, from the nearest out.
    fn containers(&self, name: &str) -> impl Iterator<Item = &Object> {
        let mut at = name.to_owned();
        (0..MAX_DEPTH).map_while(move |_| {
            let holder = self.history.objects.get(*self.holders.get(&at)?)?;
            at.clone_from(&holder.name);
            Some(holder)
        })
    }

    /// The motion from an object's container into the document.
    pub(super) fn frame(&self, name: &str) -> Transform {
        let mut by = Transform::IDENTITY;
        for holder in self.containers(name).filter(|h| places(h)) {
            if let Some(p) = holder.placement("Placement") {
                by = p.transform().after(&by);
            }
        }
        by
    }

    /// The `PartDesign::Body` an object belongs to.
    pub(super) fn body_of(&self, name: &str) -> Option<&Object> {
        self.containers(name).find(|h| h.type_name == "PartDesign::Body")
    }

    /// What each object is built from, by position.
    fn uses(&self) -> Vec<Vec<usize>> {
        let objects = &self.history.objects;
        let index: HashMap<&str, usize> = objects.iter().enumerate().map(|(i, o)| (o.name.as_str(), i)).collect();
        let mut uses: Vec<Vec<usize>> = objects
            .iter()
            .map(|o| {
                let links = ["Profile", "BaseFeature", "Base", "ReferenceAxis", "Source", "MirrorPlane", "Direction", "Axis", "LinkedObject"];
                let named = links.iter().filter_map(|p| o.link(p)).chain(o.links("Originals"));
                named.filter_map(|n| index.get(n).copied()).collect()
            })
            .collect();
        // A body's features follow its own order.
        for body in objects.iter().filter(|o| o.type_name == "PartDesign::Body") {
            let members: Vec<usize> = body.links("Group").iter().filter_map(|n| index.get(n).copied()).collect();
            for pair in members.windows(2) {
                if let [before, after] = pair
                    && let Some(list) = uses.get_mut(*after)
                {
                    list.push(*before);
                }
            }
        }
        uses
    }

    /// Not shown in FreeCAD: hidden itself, or held by a hidden body or part.
    fn hidden(&self, object: &Object) -> bool {
        !object.visible || self.containers(&object.name).any(|h| !h.visible && !is_group(h))
    }

    /// Whether each object is shown, or something shown is built from it. A shown body needs all its features. When
    /// the file shows no solid or face, every object is needed, as the result is then checked against every body.
    fn needed(&mut self) -> Vec<bool> {
        let count = self.history.objects.len();
        let shown: Vec<usize> = (0..count).filter(|&i| self.history.objects.get(i).is_some_and(|o| !self.hidden(o))).collect();
        let solid: Vec<String> = shown
            .iter()
            .filter_map(|&i| self.history.objects.get(i))
            .filter(|o| o.type_name == "PartDesign::Body" || !matches!(role(&o.type_name), Role::Nothing | Role::Sketch))
            .map(|o| o.name.clone())
            .collect();
        if !solid.iter().any(|name| self.has_surface(name)) {
            return vec![true; count];
        }
        let uses = self.uses();
        let index: HashMap<&str, usize> = self.history.objects.iter().enumerate().map(|(i, o)| (o.name.as_str(), i)).collect();
        let mut needed = vec![false; count];
        let mut stack = shown;
        while let Some(i) = stack.pop() {
            let Some(seen) = needed.get_mut(i).filter(|seen| !**seen) else { continue };
            *seen = true;
            stack.extend(uses.get(i).into_iter().flatten());
            if let Some(body) = self.history.objects.get(i).filter(|o| o.type_name == "PartDesign::Body") {
                stack.extend(body.links("Group").iter().filter_map(|n| index.get(n)));
            }
        }
        needed
    }

    /// The objects with every one after what it uses, else in the document's order.
    fn order(&self) -> Vec<usize> {
        let objects = &self.history.objects;
        let uses = self.uses();
        // Depth first without recursion; a circle is cut where it closes.
        let mut order = Vec::with_capacity(objects.len());
        let mut seen = vec![false; objects.len()];
        for start in 0..objects.len() {
            let mut stack = vec![(start, 0)];
            while let Some(&(i, next)) = stack.last() {
                if next == 0 && seen.get(i).copied().unwrap_or(true) {
                    stack.pop();
                    continue;
                }
                if let Some(s) = seen.get_mut(i) {
                    *s = true;
                }
                if let Some(top) = stack.last_mut() {
                    top.1 += 1;
                }
                match uses.get(i).and_then(|u| u.get(next)) {
                    Some(&dependency) => {
                        if !seen.get(dependency).copied().unwrap_or(true) {
                            stack.push((dependency, 0));
                        }
                    }
                    None => {
                        stack.pop();
                        order.push(i);
                    }
                }
            }
        }
        order
    }

    /// Whether the object's stored shape holds a solid or a face. One that cannot be read counts.
    fn has_surface(&mut self, name: &str) -> bool {
        match self.history.shape(name) {
            Ok(Some(shape)) => shape.solids > 0 || !shape.faces.is_empty(),
            Ok(None) => false,
            Err(_) => true,
        }
    }

    /// Adds a feature named `label`, numbered when that name is taken.
    pub(super) fn add(&mut self, kind: FeatureKind, label: &str) -> Result<u64, String> {
        let name = if self.doc.name_clash(&kind, label) { copy_name(label, |n| self.doc.name_clash(&kind, n)) } else { label.to_owned() };
        self.doc.add_feature(kind, Some(&name)).map_err(|e| format!("{label}: {e}"))
    }

    /// A body name nothing else has.
    pub(super) fn free_body_name(&self, wanted: &str) -> String {
        let wanted = wanted.trim();
        if self.body_names.contains(wanted) { copy_name(wanted, |n| self.body_names.contains(n)) } else { wanted.to_owned() }
    }

    /// Records that a new body is called `name`, made by feature `id` for the FreeCAD body `body`.
    pub(super) fn new_body(&mut self, id: u64, name: String, body: Option<String>) {
        if let Some(f) = self.doc.feature_mut(id) {
            f.body_names = vec![name.clone()];
        }
        self.body_names.insert(name.clone());
        if let Some(body) = body {
            self.bodies.insert(body, BodyName(name));
        }
    }

    pub(super) fn plane(origin: Point, x: Point, y: Point) -> Option<PlaneRef> {
        let near = |a: Point, b: Point| (a - b).norm() <= 1.0e-9;
        if near(origin, Point::ZERO) && near(x, Point::new(1.0, 0.0, 0.0)) && near(y, Point::new(0.0, 1.0, 0.0)) {
            return Some(PlaneRef::Origin { name: "XY".into() });
        }
        Some(PlaneRef::Custom { plane: Plane::new(vector(origin), vector(x), vector(y))? })
    }

    fn sketch(&mut self, object: &Object, suppressed: bool) -> Result<(), String> {
        let label = &object.label;
        let placement = object.placement("Placement").ok_or_else(|| format!("{label}: its placement could not be read"))?;
        if placement.rotation.iter().map(|q| q * q).sum::<f64>() <= 1.0e-12 {
            return Err(format!("{label}: a degenerate placement"));
        }
        let by = self.frame(&object.name).after(&placement.transform());
        let axis = |x, y, z| by.vector(Point::new(x, y, z));
        let (origin, x, y, normal) = (by.point(Point::ZERO), axis(1.0, 0.0, 0.0), axis(0.0, 1.0, 0.0), axis(0.0, 0.0, 1.0));
        let plane = Self::plane(origin, x, y).ok_or_else(|| format!("{label}: a degenerate placement"))?;
        let built = sketch::build(object, label, &mut self.doc)?;
        if built.kept < built.total {
            self.warnings.push(format!("{label}: {} of its {} constraints came over", built.kept, built.total));
        }
        let id = self.add(FeatureKind::Sketch { plane, sketch: built.sketch }, label)?;
        if let Some(f) = self.doc.feature_mut(id) {
            f.suppressed = suppressed;
        }
        self.sketches.insert(object.name.clone(), SketchPlace { id, origin, x, y, normal });
        Ok(())
    }

    fn object(&mut self, object: &Object) -> Result<(), String> {
        let (label, role) = (object.label.as_str(), role(&object.type_name));
        let suppressed = object.flag("Suppressed") == Some(true);
        if role == Role::Sketch {
            return self.sketch(object, suppressed);
        }
        if role == Role::Nothing || (role == Role::Other && !self.has_surface(&object.name)) {
            return Ok(());
        }
        if suppressed {
            self.warnings.push(format!("{label}: suppressed in FreeCAD, left out"));
            return Ok(());
        }
        match role {
            Role::Extrude => self.extrude(object),
            Role::Revolve => self.revolve(object),
            Role::Primitive => self.primitive(object),
            Role::Fillet | Role::Chamfer => self.round(object, role == Role::Chamfer),
            Role::Mirror => self.mirror(object),
            Role::Linear => self.linear(object),
            Role::Polar => self.polar(object),
            Role::Transform(kind) => Err(format!("{label}: a {kind} pattern is not rebuilt yet")),
            Role::Other => Err(match primitive_of(&object.type_name).filter(|p| OTHER_PRIMITIVES.contains(p)) {
                Some(kind) => format!("{label}: a {} primitive is not rebuilt yet", kind.to_lowercase()),
                None => format!("{label}: FreeCAD {} is not rebuilt yet", object.type_name),
            }),
            Role::Sketch | Role::Nothing => Ok(()),
        }
    }

    /// The solid feature's operation, its targets, and the name of the body it makes when it makes one.
    pub(super) fn operation(&self, object: &Object, wanted: Operation) -> Result<(Operation, Vec<BodyName>, Option<String>), String> {
        let label = &object.label;
        let word = match wanted {
            Operation::Join => "join",
            Operation::Cut => "cut",
            Operation::Intersect => "intersect",
            _ => "new body",
        };
        match (self.body_of(&object.name), wanted) {
            (_, Operation::NewBody) => Ok((Operation::NewBody, Vec::new(), Some(self.free_body_name(label)))),
            (None, _) => Err(format!("{label}: a {word} outside a body is not rebuilt yet")),
            (Some(body), _) => match self.bodies.get(&body.name) {
                Some(name) => Ok((wanted, vec![name.clone()], None)),
                None if wanted == Operation::Join => Ok((Operation::NewBody, Vec::new(), Some(self.free_body_name(&body.label)))),
                None => Err(format!("{label}: a {word} with nothing to act on")),
            },
        }
    }
}

fn rebuild(bytes: &[u8], file: &str, name: &str) -> Result<NativeDesign, String> {
    let history = nodalia_fcstd::history::read(bytes).map_err(|e| format!("{name}: {e}"))?;
    let holders = Rebuild::holders(&history);
    let mut rebuild = Rebuild {
        history,
        doc: Document::new("FreeCAD"),
        warnings: Vec::new(),
        holders,
        sketches: HashMap::new(),
        features: HashMap::new(),
        bodies: HashMap::new(),
        body_names: BTreeSet::new(),
    };
    let count = rebuild.history.objects.iter().filter(|o| !matches!(role(&o.type_name), Role::Nothing | Role::Other)).count();
    if count > MAX_FEATURES {
        return Err(format!("{name}: {count} features (at most {MAX_FEATURES} are rebuilt)"));
    }
    let needed = rebuild.needed();
    let mut left_out = Vec::new();
    for i in rebuild.order() {
        let Some(object) = rebuild.history.objects.get(i).cloned() else { continue };
        if needed.get(i) != Some(&false) {
            rebuild.object(&object)?;
            continue;
        }
        // Hidden, and nothing shown is built from it: it may not stop the rest from being rebuilt.
        match role(&object.type_name) {
            Role::Sketch => {
                if let Err(why) = rebuild.object(&object) {
                    rebuild.warnings.push(format!("{why} (hidden and unused: left out)"));
                }
            }
            Role::Nothing => {}
            _ => {
                if rebuild.has_surface(&object.name) {
                    left_out.push(object.label);
                }
            }
        }
    }
    if !left_out.is_empty() {
        let more = left_out.len().saturating_sub(LABELS_LISTED);
        left_out.truncate(LABELS_LISTED);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        rebuild.warnings.push(format!("hidden and not used by anything shown, left out: {}{more}", left_out.join(", ")));
    }
    if rebuild.body_names.is_empty() {
        return Err(format!("{name}: no solid is built by its history"));
    }
    check::against_the_file(&rebuild.doc, bytes, file, name)?;
    Ok(NativeDesign { doc: rebuild.doc, warnings: rebuild.warnings })
}

/// A FreeCAD file's design history as Torno features.
pub fn native_cad_design(bytes: &[u8], file: &str) -> Result<NativeDesign, String> {
    let name = file_name(file);
    if !detects_freecad(bytes) {
        return Err(if nodalia_3dm::detect(bytes) || !is_freecad_path(file) {
            format!("{name}: 3dm files carry no feature history to rebuild")
        } else {
            format!("{name}: this is not a FreeCAD document, so it has no feature history to rebuild")
        });
    }
    catch_unwind(AssertUnwindSafe(|| rebuild(bytes, file, &name)))
        .unwrap_or_else(|_| Err(format!("{name}: the history could not be rebuilt (a fault in Torno)")))
}
