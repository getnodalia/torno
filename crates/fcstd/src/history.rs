// SPDX-License-Identifier: MIT OR Apache-2.0
//! The design history as the file holds it: every object with its type and properties, and each stored shape's
//! edges and faces in the order FreeCAD numbers them. For programs that rebuild a document's features.
//!
//! FreeCAD numbers the edges of a shape (`Edge1`, `Edge2`, …) and its faces (`Face1`, …) in the order a depth-first
//! walk of the stored shape first meets them: one edge or face is one record at one place, whatever its orientation.

use crate::archive::Archive;
use crate::brp::{self, EdgeRep, MAX_RECORDS, ShapeKind, ShapeRef, ShapeSet};
use crate::{MAX_DEPTH, ReadError, document, text};
use nodalia_brep::math::Transform;
use std::collections::HashMap;

/// Most elements kept from the properties of a document.
const MAX_ELEMENTS: usize = 1_000_000;
/// Most control points looked at to place the edges of one shape.
const MAX_CURVE_WORK: usize = 20_000_000;

/// One element inside a property, such as `<Float value="2"/>` or one `<Constrain …/>` of a list.
#[derive(Debug, Clone)]
pub struct Element {
    /// How far below its `Property` the element stands; 0 for a direct child.
    pub depth: usize,
    pub tag: String,
    attributes: Vec<(String, String)>,
}

impl Element {
    /// The attribute called `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// The attribute called `name` as a finite number.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.get(name)?.trim().parse::<f64>().ok().filter(|v| v.is_finite())
    }

    /// The attribute called `name` as a whole number.
    pub fn integer(&self, name: &str) -> Option<i64> {
        self.get(name)?.trim().parse().ok()
    }
}

/// A position and a rotation as a property holds them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub position: [f64; 3],
    /// A quaternion: x, y, z, w.
    pub rotation: [f64; 4],
}

impl Placement {
    /// The motion the placement stands for.
    pub fn transform(&self) -> Transform {
        crate::scene::transform(document::Placement { position: self.position, rotation: self.rotation })
    }
}

/// One object of a document.
#[derive(Debug, Clone)]
pub struct Object {
    /// The name the document refers to it by.
    pub name: String,
    pub type_name: String,
    /// The name its author sees; the object's name when it has none.
    pub label: String,
    /// Saved as visible.
    pub visible: bool,
    properties: HashMap<String, Vec<Element>>,
}

impl Object {
    /// The elements of a property, in document order; none when the object has no such property.
    pub fn property(&self, name: &str) -> &[Element] {
        self.properties.get(name).map_or(&[], Vec::as_slice)
    }

    fn first(&self, name: &str, tag: &str) -> Option<&Element> {
        self.property(name).iter().find(|e| e.tag == tag)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.first(name, "String")?.get("value")
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        Some(self.first(name, "Bool")?.get("value")? == "true")
    }

    pub fn integer(&self, name: &str) -> Option<i64> {
        self.first(name, "Integer")?.integer("value")
    }

    /// A number: a length, an angle, a count.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.property(name).iter().find(|e| e.tag == "Float" || e.tag == "Integer")?.number("value")
    }

    pub fn vector(&self, name: &str) -> Option<[f64; 3]> {
        let e = self.first(name, "PropertyVector")?;
        Some([e.number("valueX")?, e.number("valueY")?, e.number("valueZ")?])
    }

    pub fn placement(&self, name: &str) -> Option<Placement> {
        let e = self.first(name, "PropertyPlacement")?;
        Some(Placement {
            position: [e.number("Px")?, e.number("Py")?, e.number("Pz")?],
            rotation: [e.number("Q0")?, e.number("Q1")?, e.number("Q2")?, e.number("Q3")?],
        })
    }

    /// The object a link property names (`Link`, or the object of a link with sub-elements).
    pub fn link(&self, name: &str) -> Option<&str> {
        let e = self.property(name).iter().find(|e| e.depth == 0 && matches!(e.tag.as_str(), "Link" | "LinkSub" | "XLink"))?;
        e.get("value").or_else(|| e.get("name")).filter(|v| !v.is_empty())
    }

    /// The sub-elements (`Edge1`, `H_Axis`, …) a link property names.
    pub fn subs(&self, name: &str) -> Vec<&str> {
        let elements = self.property(name).iter();
        elements.filter(|e| e.tag == "Sub").filter_map(|e| e.get("value")).filter(|v| !v.is_empty()).collect()
    }

    /// The objects a list of links names, each once, in order.
    pub fn links(&self, name: &str) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for e in self.property(name) {
            if e.tag != "Link" {
                continue;
            }
            if let Some(v) = e.get("value").or_else(|| e.get("obj")).filter(|v| !v.is_empty())
                && !out.contains(&v)
            {
                out.push(v);
            }
        }
        out
    }
}

/// A stored shape, numbered as FreeCAD numbers it.
#[derive(Debug, Clone, Default)]
pub struct Shape {
    /// How many solids it holds.
    pub solids: usize,
    /// Each face's edges, as positions in [`Shape::edges`]: face `FaceN` is the one at `N - 1`.
    pub faces: Vec<Vec<usize>>,
    /// The point in the middle of each edge's parameter range, where the shape is stored: edge `EdgeN` is the one at
    /// `N - 1`. `None` for an edge without a curve.
    pub edges: Vec<Option<[f64; 3]>>,
}

/// A document opened for its history.
pub struct History<'a> {
    /// In the order the document lists them.
    pub objects: Vec<Object>,
    zip: Archive<'a>,
    index: HashMap<String, usize>,
}

/// Opens a document for its history.
pub fn read(bytes: &[u8]) -> Result<History<'_>, ReadError> {
    let mut zip = Archive::open(bytes)?;
    let xml = text(zip.entry("Document.xml")?.ok_or(ReadError::NotFcstd)?);
    let listed = document::read_document(&xml)?;
    let visibility = match zip.entry("GuiDocument.xml")? {
        Some(gui) => document::read_visibility(&text(gui)).unwrap_or_default(),
        None => HashMap::new(),
    };
    let index: HashMap<String, usize> = listed.iter().enumerate().map(|(i, o)| (o.name.clone(), i)).collect();
    let mut properties = read_properties(&xml, &index)?;
    let objects = listed
        .into_iter()
        .enumerate()
        .map(|(i, o)| {
            let properties = properties.remove(&i).unwrap_or_default();
            let visible = visibility.get(&o.name).copied().or_else(|| o.flag("Visibility")).unwrap_or(true);
            let label = o.text("Label").filter(|l| !l.is_empty()).unwrap_or(&o.name).to_owned();
            Object { name: o.name, type_name: o.type_name, label, visible, properties }
        })
        .collect();
    Ok(History { objects, zip, index })
}

/// The elements of every property of every object, by the object's position.
fn read_properties(xml: &str, index: &HashMap<String, usize>) -> Result<HashMap<usize, HashMap<String, Vec<Element>>>, ReadError> {
    let mut out: HashMap<usize, HashMap<String, Vec<Element>>> = HashMap::new();
    let mut current: Option<usize> = None;
    // The property being read, and how many elements enclose its children.
    let mut property: Option<(String, usize)> = None;
    let mut count = 0usize;
    document::walk(xml, |inside, e| {
        if property.as_ref().is_some_and(|&(_, base)| inside.len() < base) {
            property = None;
        }
        let name = e.name();
        let parent = inside.last().map(Vec::as_slice);
        match (name.as_ref(), parent) {
            (b"Object", Some(b"ObjectData")) => {
                current = document::attribute(e, "name")?.and_then(|n| index.get(&n).copied());
                property = None;
            }
            (b"Property" | b"_Property", Some(b"Properties")) => {
                property = document::attribute(e, "name")?.map(|n| (n, inside.len() + 1));
            }
            _ => {
                let (Some(object), Some((p, base))) = (current, &property) else { return Ok(()) };
                count += 1;
                if count > MAX_ELEMENTS {
                    return Err(ReadError::TooLarge);
                }
                let mut attributes = Vec::new();
                for a in e.attributes() {
                    let a = a.map_err(|e| ReadError::Damaged(format!("the document description: {e}")))?;
                    let key = String::from_utf8_lossy(a.key.as_ref()).into_owned();
                    if let Some(value) = document::attribute(e, &key)? {
                        attributes.push((key, value));
                    }
                }
                let element = Element { depth: inside.len() - base, tag: String::from_utf8_lossy(name.as_ref()).into_owned(), attributes };
                out.entry(object).or_default().entry(p.clone()).or_default().push(element);
            }
        }
        Ok(())
    })?;
    Ok(out)
}

impl History<'_> {
    /// The object called `name`.
    pub fn object(&self, name: &str) -> Option<&Object> {
        self.objects.get(*self.index.get(name)?)
    }

    /// The stored shape of the object called `name`; `None` when it has none.
    pub fn shape(&mut self, name: &str) -> Result<Option<Shape>, ReadError> {
        let Some(file) = self.object(name).and_then(|o| o.first("Shape", "Part")).and_then(|e| e.get("file")) else { return Ok(None) };
        if file.is_empty() {
            return Ok(None);
        }
        let file = file.to_owned();
        let Some(data) = self.zip.entry(&file)? else {
            return Err(ReadError::Damaged(format!("the shape {file} is missing")));
        };
        if data.is_empty() {
            return Ok(None);
        }
        let set = brp::parse(&text(data)).map_err(|why| ReadError::Damaged(format!("the shape {file}: {why}")))?;
        number(&set).map(Some).map_err(|why| ReadError::Damaged(format!("the shape {file}: {why}")))
    }
}

/// The record and the place it stands at.
type Key = (usize, [i64; 12]);

fn key(shape: usize, at: &Transform) -> Key {
    let mut k = [0i64; 12];
    let numbers = at.linear.m.iter().flatten().copied().chain([at.translation.x, at.translation.y, at.translation.z]);
    for (slot, x) in k.iter_mut().zip(numbers) {
        *slot = (x * 1.0e7).round() as i64;
    }
    (shape, k)
}

struct Numbering<'a> {
    set: &'a ShapeSet,
    visits: usize,
    work: usize,
    edges: HashMap<Key, usize>,
    faces: HashMap<Key, usize>,
    out: Shape,
}

impl Numbering<'_> {
    /// Walks the shape `r` standing inside `at`; `face` is the face it belongs to.
    fn walk(&mut self, r: &ShapeRef, at: &Transform, face: Option<usize>, depth: usize) -> Result<(), String> {
        self.visits += 1;
        if depth > MAX_DEPTH || self.visits > 4 * MAX_RECORDS {
            return Err("the shape nests too deeply or uses its parts too many times".to_owned());
        }
        let set = self.set;
        let shape = set.shapes.get(r.shape).ok_or("a shape that is not there")?;
        let at = at.after(set.locations.get(r.location).ok_or("a location that is not there")?);
        let mut face = face;
        match &shape.kind {
            ShapeKind::Vertex { .. } => return Ok(()),
            ShapeKind::Edge { reps, .. } => {
                let next = self.out.edges.len();
                let number = *self.edges.entry(key(r.shape, &at)).or_insert(next);
                if number == next {
                    let middle = self.middle(reps, &at)?;
                    self.out.edges.push(middle);
                }
                if let Some(list) = face.and_then(|f| self.out.faces.get_mut(f))
                    && !list.contains(&number)
                {
                    list.push(number);
                }
                return Ok(());
            }
            ShapeKind::Face { .. } => {
                let next = self.out.faces.len();
                let number = *self.faces.entry(key(r.shape, &at)).or_insert(next);
                if number == next {
                    self.out.faces.push(Vec::new());
                }
                face = Some(number);
            }
            ShapeKind::Solid => self.out.solids += 1,
            ShapeKind::Wire | ShapeKind::Shell | ShapeKind::CompSolid | ShapeKind::Compound => {}
        }
        for part in &shape.parts {
            self.walk(part, &at, face, depth + 1)?;
        }
        Ok(())
    }

    /// The point in the middle of the parameter range of an edge's curve.
    fn middle(&mut self, reps: &[EdgeRep], at: &Transform) -> Result<Option<[f64; 3]>, String> {
        let Some((curve, location, first, last)) = reps.iter().find_map(|r| match *r {
            EdgeRep::Curve { curve, location, first, last } => Some((curve, location, first, last)),
            EdgeRep::PCurve { .. } => None,
        }) else {
            return Ok(None);
        };
        let curve = self.set.curves.get(curve).ok_or("a curve that is not there")?;
        let place = at.after(self.set.locations.get(location).ok_or("a location that is not there")?);
        self.work = self.work.saturating_add(curve.size());
        if self.work > MAX_CURVE_WORK {
            return Err("its curves take too much work".to_owned());
        }
        let Ok(walker) = curve.walker(first, last) else { return Ok(None) };
        let p = place.point(walker.point((first + last) / 2.0));
        Ok([p.x, p.y, p.z].iter().all(|v| v.is_finite()).then_some([p.x, p.y, p.z]))
    }
}

fn number(set: &ShapeSet) -> Result<Shape, String> {
    let mut walk = Numbering { set, visits: 0, work: 0, edges: HashMap::new(), faces: HashMap::new(), out: Shape::default() };
    if let Some(root) = &set.root {
        walk.walk(root, &Transform::IDENTITY, None, 0)?;
    }
    Ok(walk.out)
}
