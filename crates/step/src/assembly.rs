// SPDX-License-Identifier: MIT OR Apache-2.0
//! Products and where their shapes are: assemblies by `NEXT_ASSEMBLY_USAGE_OCCURRENCE` with their transformations, and
//! `MAPPED_ITEM`s.

use crate::geometry::Geometry;
use crate::model::{Model, Res, attributes, is, kind, list, number, reference, text};
use crate::part21::{Instance, Value};
use crate::topology::SOLIDS;
use crate::units::{Units, of_context};
use nodalia_brep::math::Mat3;
use nodalia_brep::{Frame, Transform, Vec3};
use std::collections::{HashMap, HashSet};

/// How deep products and mapped representations may be inside each other.
const MAX_DEPTH: usize = 64;
/// The most solids placed.
pub const MAX_PLACED: usize = 200_000;
/// The most products and representations visited on the way.
const MAX_VISITS: usize = 2_000_000;

/// A solid in a place.
pub struct Placed {
    pub solid: u64,
    pub transform: Transform,
    /// The products from the root to the one the solid belongs to.
    pub path: Vec<String>,
}

struct Child {
    product: u64,
    transform: Transform,
}

/// The structure of a file.
pub struct Structure<'a, 'b> {
    model: &'b Model<'a>,
    /// Units by the instance of the context.
    units: HashMap<u64, Units>,
    /// Shape representations of a product definition.
    shapes: HashMap<u64, Vec<u64>>,
    /// Representations of the same thing.
    linked: HashMap<u64, Vec<u64>>,
    owner: HashMap<u64, u64>,
    children: HashMap<u64, Vec<Child>>,
    pub placed: Vec<Placed>,
    /// The representation a solid was first found in.
    pub found_in: HashMap<u64, u64>,
    pub notes: Vec<String>,
    visits: usize,
}

const RELATION: crate::model::Chain = &[("REPRESENTATION_RELATIONSHIP", 4), ("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION", 1)];
const RELATIONS: &[&str] = &["REPRESENTATION_RELATIONSHIP", "SHAPE_REPRESENTATION_RELATIONSHIP", "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION"];

impl<'a, 'b> Structure<'a, 'b> {
    pub fn new(model: &'b Model<'a>) -> Structure<'a, 'b> {
        let mut s = Structure {
            model,
            units: HashMap::new(),
            shapes: HashMap::new(),
            linked: HashMap::new(),
            owner: HashMap::new(),
            children: HashMap::new(),
            placed: Vec::new(),
            found_in: HashMap::new(),
            notes: Vec::new(),
            visits: 0,
        };
        s.collect();
        s.walk_all();
        s
    }

    fn note(&mut self, text: String) {
        if self.notes.len() < 1000 && !self.notes.contains(&text) {
            self.notes.push(text);
        }
    }

    /// The items and the context of a representation.
    fn representation(&self, id: u64) -> Res<(&'a [Value], Option<u64>)> {
        let a = attributes(self.model.get(id)?, &[("REPRESENTATION", 3)]);
        Ok((list(a.get(1).copied())?, reference(a.get(2).copied()).ok()))
    }

    /// The units of the numbers in a representation.
    pub fn units_of(&mut self, representation: u64) -> Units {
        let Some(context) = self.representation(representation).ok().and_then(|r| r.1) else {
            self.note(format!("the representation #{representation} has no context: millimetres and radians are assumed"));
            return Units::DEFAULT;
        };
        if let Some(u) = self.units.get(&context) {
            return *u;
        }
        let (units, notes) = of_context(self.model, context);
        for n in notes {
            self.note(n);
        }
        self.units.insert(context, units);
        units
    }

    fn collect(&mut self) {
        let m = self.model;
        // What a definition of a shape is the shape of.
        let subject = |id: u64| -> Res<u64> { reference(attributes(m.get(id)?, &[("PROPERTY_DEFINITION", 3)]).get(2).copied()) };
        for i in m.of_type(&["SHAPE_DEFINITION_REPRESENTATION"]) {
            let a = attributes(i, &[("PROPERTY_DEFINITION_REPRESENTATION", 2)]);
            let (Ok(definition), Ok(shape)) = (reference(a.first().copied()), reference(a.get(1).copied())) else { continue };
            let Ok(product) = subject(definition) else { continue };
            if m.get(product).is_ok_and(is_product) {
                let _ = m.get(i.id);
                self.shapes.entry(product).or_default().push(shape);
                self.owner.entry(shape).or_insert(product);
            }
        }
        let transformed = |i: &Instance| is(i, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION");
        for i in m.of_type(RELATIONS).filter(|i| !transformed(i)) {
            let a = attributes(i, RELATION);
            if let (Ok(x), Ok(y)) = (reference(a.get(2).copied()), reference(a.get(3).copied())) {
                let _ = m.get(i.id);
                self.linked.entry(x).or_default().push(y);
                self.linked.entry(y).or_default().push(x);
            }
        }
        // The relation of shapes that places every occurrence.
        let mut places: HashMap<u64, u64> = HashMap::new();
        for i in m.of_type(&["CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"]) {
            let a = attributes(i, &[("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION", 2)]);
            let (Ok(relation), Ok(definition)) = (reference(a.first().copied()), reference(a.get(1).copied())) else { continue };
            if let Ok(occurrence) = subject(definition) {
                let _ = m.get(i.id);
                places.insert(occurrence, relation);
            }
        }
        for i in m.of_type(&["NEXT_ASSEMBLY_USAGE_OCCURRENCE"]) {
            let _ = m.get(i.id);
            let a = attributes(i, &[("PRODUCT_DEFINITION_RELATIONSHIP", 5)]);
            let (Ok(parent), Ok(product)) = (reference(a.get(3).copied()), reference(a.get(4).copied())) else {
                self.note(format!("the occurrence #{} does not say what is in what", i.id));
                continue;
            };
            let transform = match places.get(&i.id) {
                Some(&r) => match self.placement(r, product) {
                    Ok(t) => t,
                    Err(e) => {
                        self.note(format!("the occurrence #{} is placed as its product is, because its transformation cannot be read: {e}", i.id));
                        Transform::IDENTITY
                    }
                },
                None if self.has_mapped(parent) => continue,
                None => {
                    self.note(format!("the occurrence #{} has no transformation: it is placed as its product is", i.id));
                    Transform::IDENTITY
                }
            };
            self.children.entry(parent).or_default().push(Child { product, transform });
        }
    }

    /// Whether the shape of a product places others by mapped items.
    fn has_mapped(&self, product: u64) -> bool {
        self.representations(product).iter().any(|r| {
            self.representation(*r).is_ok_and(|(items, _)| {
                items.iter().any(|v| {
                    // Only a mapping onto the shape of another product stands for an occurrence of it.
                    let map = reference(Some(v)).and_then(|id| self.model.get(id)).ok().filter(|i| is(i, "MAPPED_ITEM"));
                    map.and_then(|i| self.mapping(i).ok()).is_some_and(|(_, inner, _)| self.owner.get(&inner).is_some_and(|o| *o != product))
                })
            })
        })
    }

    /// Every representation of the shape of a product, those linked to one without a transformation included.
    fn representations(&self, product: u64) -> Vec<u64> {
        let mut out: Vec<u64> = self.shapes.get(&product).cloned().unwrap_or_default();
        let mut seen: HashSet<u64> = out.iter().copied().collect();
        out.retain(|r| seen.contains(r));
        let mut at = 0;
        while let Some(&r) = out.get(at) {
            at += 1;
            for &l in self.linked.get(&r).into_iter().flatten() {
                if self.owner.get(&l).is_none_or(|o| *o == product) && seen.insert(l) {
                    out.push(l);
                }
            }
        }
        out
    }

    fn frame_in(&mut self, representation: u64, item: u64) -> Res<Frame> {
        let units = self.units_of(representation);
        Geometry { model: self.model, units, fit: 0.0 }.frame(item)
    }

    /// Where the relation puts the shape of `product` in the one it is part of.
    fn placement(&mut self, relation: u64, product: u64) -> Res<Transform> {
        let i = self.model.get(relation)?;
        let a = attributes(i, RELATION);
        let (first, second) = (reference(a.get(2).copied())?, reference(a.get(3).copied())?);
        let Ok(operator) = reference(a.get(4).copied()) else { return Err(format!("#{relation} is a {} without one", kind(i))) };
        // The file goes from the first representation to the second, and writers disagree about which is the part.
        let own = self.representations(product);
        let backwards = !own.contains(&first) && own.contains(&second);
        let o = self.model.get(operator)?;
        if !is(o, "ITEM_DEFINED_TRANSFORMATION") {
            let units = self.units_of(second);
            let t = self.operator(o, units)?;
            return if backwards { t.inverse().ok_or_else(|| "a transformation that cannot be undone".into()) } else { Ok(t) };
        }
        // (name, description, transform_item_1, transform_item_2)
        let b = attributes(o, &[("ITEM_DEFINED_TRANSFORMATION", 4)]);
        let from = self.frame_in(first, reference(b.get(2).copied())?)?;
        let to = self.frame_in(second, reference(b.get(3).copied())?)?;
        Ok(if backwards { Transform::between_frames(&to, &from) } else { Transform::between_frames(&from, &to) })
    }

    /// A `CARTESIAN_TRANSFORMATION_OPERATOR_3D` that keeps every length.
    fn operator(&self, i: &Instance, units: Units) -> Res<Transform> {
        if !is(i, "CARTESIAN_TRANSFORMATION_OPERATOR_3D") {
            return Err(format!("a {} is not read as a transformation", kind(i)));
        }
        // (…, axis1, axis2, local_origin, scale; axis3)
        let values: Vec<&Value> = if i.records.len() == 1 {
            i.records.iter().flat_map(|r| &r.values).collect()
        } else {
            attributes(i, &[("CARTESIAN_TRANSFORMATION_OPERATOR", 4), ("CARTESIAN_TRANSFORMATION_OPERATOR_3D", 1)])
        };
        let n = values.len();
        let back = |k: usize| n.checked_sub(k).and_then(|j| values.get(j)).copied();
        let geometry = Geometry { model: self.model, units, fit: 0.0 };
        let axis = |v: Option<&Value>, otherwise: Vec3| match v {
            Some(Value::Ref(d)) => geometry.direction(*d),
            _ => Ok(otherwise),
        };
        let origin = geometry.point(reference(back(3))?)?;
        if let Some(v @ (Value::Real(_) | Value::Int(_))) = back(2)
            && (number(Some(v))? - 1.0).abs() > 1.0e-12
        {
            return Err("a transformation that scales".into());
        }
        let z = axis(back(1), Vec3::Z)?;
        let x = axis(back(5), Vec3::X)?;
        let frame = Frame::new(origin, z, Some(x)).map_err(|e| e.to_string())?;
        // The second axis may point the other way: a mirror.
        let y = if axis(back(4), frame.y)?.dot(frame.y) < 0.0 { -frame.y } else { frame.y };
        let (x, z) = (frame.x, frame.z);
        Ok(Transform { linear: Mat3 { m: [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]] }, translation: origin })
    }

    /// The origin, the representation and the target of a mapped item.
    fn mapping(&self, i: &Instance) -> Res<(u64, u64, u64)> {
        let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("MAPPED_ITEM", 2)]);
        let map = attributes(self.model.get(reference(a.get(1).copied())?)?, &[("REPRESENTATION_MAP", 2)]);
        Ok((reference(map.first().copied())?, reference(map.get(1).copied())?, reference(a.get(2).copied())?))
    }

    fn name(&self, product: u64) -> String {
        let formation = self.model.get(product).and_then(|i| reference(attributes(i, &[("PRODUCT_DEFINITION", 4)]).get(2).copied()));
        let product_id = formation.and_then(|f| reference(attributes(self.model.get(f)?, &[("PRODUCT_DEFINITION_FORMATION", 3)]).get(2).copied()));
        let Ok(p) = product_id.and_then(|p| self.model.get(p)) else { return String::new() };
        let a = attributes(p, &[("PRODUCT", 4)]);
        let name = text(a.get(1).copied());
        if name.is_empty() { text(a.first().copied()) } else { name }
    }

    fn walk_all(&mut self) {
        let inside: HashSet<u64> = self.children.values().flatten().map(|c| c.product).collect();
        let mut all: Vec<u64> = self.shapes.keys().chain(self.children.keys()).copied().collect();
        all.sort_unstable();
        all.dedup();
        let mut roots: Vec<u64> = all.iter().copied().filter(|p| !inside.contains(p)).collect();
        if roots.is_empty() && !all.is_empty() {
            self.note("every product is part of another: the assembly has no root, and its products are placed one by one".into());
            self.children.clear();
            roots = all;
        }
        for r in roots {
            self.product(r, &Transform::IDENTITY, &mut Vec::new(), &mut Vec::new());
        }
        // Solids that no product leads to.
        let known: HashSet<u64> = self.placed.iter().map(|p| p.solid).collect();
        let m = self.model;
        let left: Vec<u64> = m.of_type(SOLIDS).map(|i| i.id).filter(|id| !known.contains(id)).collect();
        if left.is_empty() {
            return;
        }
        // Where they are kept, for their units.
        let wanted: HashSet<u64> = left.iter().copied().collect();
        for i in m.file.instances.iter().filter(|i| i.records.iter().any(|r| r.name.ends_with("REPRESENTATION"))) {
            let a = attributes(i, &[("REPRESENTATION", 3)]);
            for v in list(a.get(1).copied()).unwrap_or_default() {
                if let Value::Ref(id) = v
                    && wanted.contains(id)
                {
                    self.found_in.entry(*id).or_insert(i.id);
                }
            }
        }
        for id in left {
            self.note(format!("the solid #{id} belongs to no product: it is placed as it is written"));
            if self.placed.len() < MAX_PLACED {
                self.placed.push(Placed { solid: id, transform: Transform::IDENTITY, path: Vec::new() });
            }
        }
    }

    fn visit(&mut self) -> bool {
        self.visits += 1;
        if self.visits > MAX_VISITS || self.placed.len() >= MAX_PLACED {
            self.note(format!("the assembly has more than {MAX_PLACED} solids or {MAX_VISITS} steps to them: what is beyond is left out"));
            return false;
        }
        true
    }

    fn product(&mut self, product: u64, at: &Transform, path: &mut Vec<u64>, names: &mut Vec<String>) {
        if !self.visit() {
            return;
        }
        if path.contains(&product) || path.len() >= MAX_DEPTH {
            self.note(format!("the product #{product} is inside itself, or deeper than {MAX_DEPTH} levels: it is left out there"));
            return;
        }
        path.push(product);
        names.push(self.name(product));
        for r in self.representations(product) {
            self.items(r, at, &mut Vec::new(), names);
        }
        let children: Vec<(u64, Transform)> = self.children.get(&product).into_iter().flatten().map(|c| (c.product, c.transform)).collect();
        for (child, t) in children {
            self.product(child, &at.after(&t), path, names);
        }
        path.pop();
        names.pop();
    }

    fn items(&mut self, representation: u64, at: &Transform, path: &mut Vec<u64>, names: &[String]) {
        if !self.visit() {
            return;
        }
        if path.contains(&representation) || path.len() >= MAX_DEPTH {
            self.note(format!("the representation #{representation} is mapped into itself: it is left out there"));
            return;
        }
        let items = match self.representation(representation) {
            Ok((items, _)) => items,
            Err(e) => {
                self.note(format!("the representation #{representation} cannot be read: {e}"));
                return;
            }
        };
        path.push(representation);
        for v in items {
            let Ok(id) = reference(Some(v)) else { continue };
            let Some(i) = self.model.file.get(id) else {
                self.note(format!("#{id}, an item of the representation #{representation}, is not in the file"));
                continue;
            };
            if SOLIDS.iter().any(|s| is(i, s)) {
                if !self.visit() {
                    break;
                }
                self.found_in.entry(id).or_insert(representation);
                self.placed.push(Placed { solid: id, transform: *at, path: names.to_vec() });
            } else if is(i, "MAPPED_ITEM") {
                let _ = self.model.get(id);
                match self.mapped(representation, i) {
                    Ok((inner, t)) => self.items(inner, &at.after(&t), path, names),
                    Err(e) => self.note(format!("the mapped item #{id} is left out: {e}")),
                }
            }
        }
        path.pop();
    }

    fn mapped(&mut self, outer: u64, i: &Instance) -> Res<(u64, Transform)> {
        let (origin, inner, target) = self.mapping(i)?;
        let from = self.frame_in(inner, origin)?;
        let to = self.model.get(target)?;
        if is(to, "AXIS2_PLACEMENT_3D") {
            return Ok((inner, Transform::between_frames(&from, &self.frame_in(outer, target)?)));
        }
        let units = self.units_of(outer);
        let back = Transform::between_frames(&from, &Frame::WORLD);
        Ok((inner, self.operator(to, units)?.after(&back)))
    }
}

fn is_product(i: &Instance) -> bool {
    is(i, "PRODUCT_DEFINITION") || is(i, "PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS")
}
