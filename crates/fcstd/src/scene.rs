// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which shapes of a document are bodies, where each stands, and whether it was shown: parts and assemblies place
//! what they hold, links show another object's shape somewhere else, and a body stands for its features.

use crate::document::{Object, Placement, Value};
use crate::{MAX_DEPTH, ReadError};
use nodalia_brep::math::{Mat3, Transform, Vec3};
use std::collections::{HashMap, HashSet};

/// Most shapes a document may show, arrays and links counted.
const MAX_SHOWN: usize = 100_000;

/// One shape to read, and where it goes.
#[derive(Debug, Clone)]
pub(crate) struct Shown {
    pub name: String,
    pub file: String,
    /// Applied to the shape as it is stored.
    pub by: Transform,
    pub hidden: bool,
}

pub(crate) fn transform(p: Placement) -> Transform {
    let [x, y, z, w] = p.rotation;
    let n = (x * x + y * y + z * z + w * w).sqrt();
    let linear = if n > 1.0e-12 {
        let (x, y, z, w) = (x / n, y / n, z / n, w / n);
        Mat3 {
            m: [
                [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
                [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
                [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
            ],
        }
    } else {
        Transform::IDENTITY.linear
    };
    Transform { linear, translation: Vec3::new(p.position[0], p.position[1], p.position[2]) }
}

fn scaling(v: [f64; 3]) -> Transform {
    Transform { linear: Mat3 { m: [[v[0], 0.0, 0.0], [0.0, v[1], 0.0], [0.0, 0.0, v[2]]] }, translation: Vec3::ZERO }
}

/// A folder of objects, which neither moves nor shows them.
fn is_group(o: &Object) -> bool {
    matches!(o.type_name.as_str(), "App::DocumentObjectGroup" | "App::DocumentObjectGroupPython")
}

/// Holds other objects without being made of them.
fn gathers(o: &Object) -> bool {
    is_group(o) || o.type_name == "App::LinkGroup" || places(o) || (o.type_name == "App::GeometryPython" && o.has_extension("GroupExtension"))
}

/// Moves what it holds.
fn places(o: &Object) -> bool {
    matches!(o.type_name.as_str(), "App::Part" | "Assembly::AssemblyObject" | "Assembly::AssemblyLink" | "App::LinkGroup")
}

/// A link, or an array made of links (which has no `LinkedObject` of its own).
fn is_link(o: &Object) -> bool {
    o.properties.contains_key("LinkedObject") || (o.has_extension("LinkExtension") && o.properties.contains_key("Base"))
}

/// Construction aids, which are not parts of the design.
fn is_datum(o: &Object) -> bool {
    matches!(
        o.type_name.as_str(),
        "PartDesign::Plane"
            | "PartDesign::Line"
            | "PartDesign::Point"
            | "PartDesign::CoordinateSystem"
            | "PartDesign::ShapeBinder"
            | "PartDesign::SubShapeBinder"
            | "App::Plane"
            | "App::Line"
            | "App::Point"
            | "App::Origin"
    ) || o.type_name.starts_with("Part::Datum")
        || o.text("Proxy") == Some("WorkingPlaneProxy")
}

pub(crate) struct Scene<'a> {
    objects: &'a [Object],
    by_name: HashMap<&'a str, &'a Object>,
    /// The containers that hold each object.
    holders: HashMap<&'a str, Vec<&'a Object>>,
    visibility: HashMap<String, bool>,
    /// The objects that are hidden, themselves or by what holds them.
    hidden: HashSet<&'a str>,
    /// Objects followed through links so far.
    followed: usize,
    /// The lists a property keeps in an entry of its own, by entry.
    lists: HashMap<String, Vec<u8>>,
    pub warnings: Vec<String>,
}

impl<'a> Scene<'a> {
    pub(crate) fn new(objects: &'a [Object], visibility: HashMap<String, bool>, lists: HashMap<String, Vec<u8>>) -> Scene<'a> {
        let by_name: HashMap<&str, &Object> = objects.iter().map(|o| (o.name.as_str(), o)).collect();
        let mut holders: HashMap<&str, Vec<&Object>> = HashMap::new();
        for o in objects {
            if gathers(o) || o.type_name == "PartDesign::Body" {
                for child in o.links("Group").iter().chain(o.links("ElementList").iter().filter(|_| o.type_name == "App::LinkGroup")) {
                    holders.entry(child.as_str()).or_default().push(o);
                }
            }
        }
        let mut scene = Scene { objects, by_name, holders, visibility, hidden: HashSet::new(), followed: 0, lists, warnings: Vec::new() };
        let mut queue: Vec<&Object> = objects.iter().filter(|o| !scene.visible(o)).collect();
        scene.hidden = queue.iter().map(|o| o.name.as_str()).collect();
        while let Some(holder) = queue.pop() {
            // A plain group only lists its members: FreeCAD saves each one's own visibility.
            if (gathers(holder) && !is_group(holder)) || holder.type_name == "PartDesign::Body" {
                for child in holder.links("Group").iter().chain(holder.links("ElementList")) {
                    if let Some(&child) = scene.by_name.get(child.as_str())
                        && scene.hidden.insert(child.name.as_str())
                    {
                        queue.push(child);
                    }
                }
            }
        }
        scene
    }

    fn label(o: &Object) -> String {
        o.text("Label").filter(|l| !l.is_empty()).unwrap_or(&o.name).to_owned()
    }

    fn visible(&self, o: &Object) -> bool {
        self.visibility.get(&o.name).copied().or_else(|| o.flag("Visibility")).unwrap_or(true)
    }

    /// The part or assembly an object stands in: a direct holder, or that of a group that holds it.
    fn place_holder(&self, o: &'a Object) -> Option<&'a Object> {
        let mut seen = HashSet::new();
        let mut queue = std::collections::VecDeque::from([o]);
        while let Some(o) = queue.pop_front() {
            if seen.len() > 1_000 {
                break;
            }
            let holders = self.holders.get(o.name.as_str()).map_or(&[][..], Vec::as_slice);
            if let Some(&p) = holders.iter().find(|h| places(h)) {
                return Some(p);
            }
            for &holder in holders {
                if seen.insert(holder.name.as_str()) {
                    queue.push_back(holder);
                }
            }
        }
        None
    }

    /// The motion that takes an object's stored shape into the document.
    fn global(&self, o: &'a Object) -> Transform {
        let mut by = Transform::IDENTITY;
        let mut at = o;
        for _ in 0..MAX_DEPTH {
            let Some(holder) = self.place_holder(at) else { break };
            if let Some(p) = holder.placement("Placement") {
                by = transform(p).after(&by);
            }
            at = holder;
        }
        by
    }

    /// A feature whose body shows the result.
    fn inside_body(&self, o: &Object) -> bool {
        self.holders.get(o.name.as_str()).into_iter().flatten().any(|h| h.type_name == "PartDesign::Body" && h.file("Shape").is_some())
    }

    pub(crate) fn shown(&mut self) -> Result<Vec<Shown>, ReadError> {
        let objects = self.objects;
        let elements: HashSet<&str> = objects
            .iter()
            .filter(|o| is_link(o) && o.type_name != "App::LinkGroup")
            .flat_map(|o| o.links("ElementList").iter().map(String::as_str))
            .collect();
        let mut out = Vec::new();
        for o in objects {
            if is_datum(o) || self.inside_body(o) || elements.contains(o.name.as_str()) || gathers(o) {
                continue;
            }
            let hidden = self.hidden.contains(o.name.as_str());
            let by = self.global(o);
            let name = Scene::label(o);
            if let Some(file) = o.file("Shape") {
                out.push(Shown { name, file: file.to_owned(), by, hidden });
            } else if is_link(o) {
                let mut found = Vec::new();
                self.link(o, by, true, 0, &mut found);
                out.extend(found.into_iter().map(|(file, by, element_hidden)| Shown {
                    name: name.clone(),
                    file,
                    by,
                    hidden: hidden || element_hidden,
                }));
            }
            if out.len() > MAX_SHOWN {
                return Err(ReadError::TooLarge);
            }
        }
        Ok(out)
    }

    /// How many records an entry says it holds.
    fn length(&self, o: &Object, name: &str) -> usize {
        let head = o.file(name).and_then(|f| self.lists.get(f)).and_then(|b| b.first_chunk::<4>());
        head.map_or(0, |h| (u32::from_le_bytes(*h) as usize).min(MAX_SHOWN))
    }

    /// The entry of `count` records of `width` numbers each.
    fn list(&self, o: &Object, name: &str, width: usize, count: usize) -> Option<Vec<Vec<f64>>> {
        let bytes = self.lists.get(o.file(name)?)?;
        let (head, body) = bytes.split_at_checked(4)?;
        if u32::from_le_bytes(head.try_into().ok()?) as usize != count {
            return None;
        }
        let size = if Some(body.len()) == count.checked_mul(width * 8) { 8 } else { 4 };
        if Some(body.len()) != count.checked_mul(width * size) {
            return None;
        }
        let numbers: Vec<f64> = body
            .chunks_exact(size)
            .map(|c| match <[u8; 8]>::try_from(c) {
                Ok(b) => f64::from_le_bytes(b),
                Err(_) => <[u8; 4]>::try_from(c).map_or(f64::NAN, |b| f64::from(f32::from_le_bytes(b))),
            })
            .collect();
        numbers.iter().all(|x| x.is_finite()).then(|| numbers.chunks(width).map(<[f64]>::to_vec).collect())
    }

    fn scale(o: &Object) -> Transform {
        match o.properties.get("ScaleVector") {
            Some(Value::Vector(v)) if v.iter().any(|&x| (x - 1.0).abs() > 1.0e-12) => scaling(*v),
            _ => o.number("Scale").map_or(Transform::IDENTITY, |s| scaling([s; 3])),
        }
    }

    /// What a link shows, at `by` (which leads to the link's surroundings). `placed` says whether the link's own
    /// placement applies. Gives each shape with its motion and whether it is hidden within the link.
    fn link(&mut self, link: &'a Object, by: Transform, placed: bool, depth: usize, out: &mut Vec<(String, Transform, bool)>) {
        if depth >= MAX_DEPTH || out.len() > MAX_SHOWN {
            self.warnings.push(format!("{}: its links lead round in a circle or too far; left out", Scene::label(link)));
            return;
        }
        let target = match link.properties.get("LinkedObject").or_else(|| link.properties.get("Base")) {
            Some(Value::ExternalLink { file, name }) if file.is_empty() => name.as_str(),
            Some(Value::Link(name)) => name.as_str(),
            Some(Value::ExternalLink { file, .. }) => {
                self.warnings.push(format!("{}: links to an object in another file ({file}); open that file to get it", Scene::label(link)));
                return;
            }
            _ => return,
        };
        let Some(&target) = self.by_name.get(target) else {
            if !target.is_empty() {
                self.warnings.push(format!("{}: links to an object that is not there; left out", Scene::label(link)));
            }
            return;
        };
        let own = link.placement("LinkPlacement").or_else(|| link.placement("Placement"));
        let by = match own {
            Some(p) if placed => by.after(&transform(p)),
            _ => by,
        };
        let with_target = link.flag("LinkTransform").unwrap_or(false);
        // An array that has no count of its own has one place for every copy.
        let count = link.number("ElementCount").map_or_else(|| self.length(link, "PlacementList"), |c| c.clamp(0.0, MAX_SHOWN as f64) as usize);
        if count == 0 {
            self.linked(target, by.after(&Scene::scale(link)), with_target, depth + 1, out);
            return;
        }
        let hidden: Vec<bool> = match link.properties.get("VisibilityList") {
            // The last bit of the text is the first element's.
            Some(Value::Bits(b)) => b.chars().rev().map(|c| c == '0').collect(),
            _ => Vec::new(),
        };
        let elements = link.links("ElementList");
        if elements.is_empty() {
            let placements = self.list(link, "PlacementList", 7, count);
            let scales = self.list(link, "ScaleList", 3, count);
            let Some(placements) = placements else {
                self.warnings.push(format!("{}: the places of its copies are not there; left out", Scene::label(link)));
                return;
            };
            for (i, p) in placements.iter().enumerate() {
                let &[px, py, pz, x, y, z, w] = p.as_slice() else { continue };
                let mut at = by.after(&transform(Placement { position: [px, py, pz], rotation: [x, y, z, w] }));
                if let Some(&[x, y, z]) = scales.as_ref().and_then(|s| s.get(i)).map(Vec::as_slice) {
                    at = at.after(&scaling([x, y, z]));
                }
                let first = out.len();
                self.linked(target, at.after(&Scene::scale(link)), with_target, depth + 1, out);
                if hidden.get(i) == Some(&true) {
                    out.iter_mut().skip(first).for_each(|s| s.2 = true);
                }
            }
        } else {
            for (i, element) in elements.iter().enumerate() {
                let Some(&element) = self.by_name.get(element.as_str()) else { continue };
                let first = out.len();
                let own = element.placement("LinkPlacement").or_else(|| element.placement("Placement"));
                let at = own.map_or(by, |p| by.after(&transform(p)));
                self.linked(target, at.after(&Scene::scale(element)), with_target, depth + 1, out);
                if hidden.get(i) == Some(&true) || !self.visible(element) {
                    out.iter_mut().skip(first).for_each(|s| s.2 = true);
                }
            }
        }
    }

    /// The shapes of a linked object at `by`, with its own placement only when `placed`.
    fn linked(&mut self, target: &'a Object, by: Transform, placed: bool, depth: usize, out: &mut Vec<(String, Transform, bool)>) {
        self.followed += 1;
        if depth >= MAX_DEPTH || out.len() > MAX_SHOWN || self.followed > 10 * MAX_SHOWN {
            if self.warnings.len() < 1_000 {
                self.warnings.push(format!("{}: its links lead round in a circle or too far; left out", Scene::label(target)));
            }
            return;
        }
        let own = target.placement("Placement").map(transform);
        if let Some(file) = target.file("Shape").filter(|_| !gathers(target)) {
            // The stored shape already stands where the object's placement puts it.
            let back = match own {
                Some(p) if !placed => p.inverse().unwrap_or(Transform::IDENTITY),
                _ => Transform::IDENTITY,
            };
            out.push((file.to_owned(), by.after(&back), false));
        } else if is_link(target) {
            self.link(target, by, placed, depth + 1, out);
        } else if gathers(target) {
            let by = match own {
                Some(p) if placed && places(target) => by.after(&p),
                _ => by,
            };
            for child in target.links("Group").iter().chain(target.links("ElementList")) {
                let Some(&child) = self.by_name.get(child.as_str()) else { continue };
                if is_datum(child) {
                    continue;
                }
                let first = out.len();
                // A child stands in its container where its own placement says.
                self.linked(child, by, true, depth + 1, out);
                if !self.visible(child) {
                    out.iter_mut().skip(first).for_each(|s| s.2 = true);
                }
            }
        }
    }
}
