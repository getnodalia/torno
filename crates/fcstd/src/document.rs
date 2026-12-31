// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Document.xml` and `GuiDocument.xml`: the objects of a document and their properties.
//!
//! Every property that holds a value of a known kind is kept, so that reading the design history can build on this.

use crate::{MAX_DEPTH, ReadError};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use std::collections::HashMap;

/// Most objects in a document.
const MAX_OBJECTS: usize = 100_000;
/// Most properties and links in a document.
const MAX_ITEMS: usize = 4_000_000;

/// A position and a rotation as a property holds them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub position: [f64; 3],
    /// A quaternion: x, y, z, w.
    pub rotation: [f64; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Text(String),
    Bool(bool),
    Integer(i64),
    Float(f64),
    Vector([f64; 3]),
    Placement(Placement),
    Link(String),
    Links(Vec<String>),
    /// A link that may lead into another file.
    ExternalLink {
        file: String,
        name: String,
    },
    /// An entry of the archive that holds the value.
    File(String),
    Bits(String),
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Object {
    pub name: String,
    pub type_name: String,
    pub extensions: Vec<String>,
    pub properties: HashMap<String, Value>,
}

impl Object {
    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        match self.properties.get(name) {
            Some(Value::Text(t)) => Some(t),
            _ => None,
        }
    }

    pub(crate) fn flag(&self, name: &str) -> Option<bool> {
        match self.properties.get(name) {
            Some(Value::Bool(b)) => Some(*b),
            _ => None,
        }
    }

    pub(crate) fn number(&self, name: &str) -> Option<f64> {
        match self.properties.get(name) {
            Some(Value::Float(f)) => Some(*f),
            Some(Value::Integer(i)) => Some(*i as f64),
            _ => None,
        }
    }

    pub(crate) fn placement(&self, name: &str) -> Option<Placement> {
        match self.properties.get(name) {
            Some(Value::Placement(p)) => Some(*p),
            _ => None,
        }
    }

    pub(crate) fn file(&self, name: &str) -> Option<&str> {
        match self.properties.get(name) {
            Some(Value::File(f)) if !f.is_empty() => Some(f),
            _ => None,
        }
    }

    pub(crate) fn links(&self, name: &str) -> &[String] {
        match self.properties.get(name) {
            Some(Value::Links(l)) => l,
            _ => &[],
        }
    }

    pub(crate) fn has_extension(&self, part: &str) -> bool {
        self.extensions.iter().any(|e| e.contains(part))
    }
}

fn broken(what: impl std::fmt::Display) -> ReadError {
    ReadError::Damaged(format!("the document description: {what}"))
}

pub(crate) fn attribute(e: &BytesStart, name: &str) -> Result<Option<String>, ReadError> {
    let Some(a) = e.try_get_attribute(name).map_err(broken)? else { return Ok(None) };
    Ok(Some(a.normalized_value(XmlVersion::Implicit1_0).map_err(broken)?.into_owned()))
}

fn real(e: &BytesStart, name: &str) -> Result<f64, ReadError> {
    let text = attribute(e, name)?.ok_or_else(|| broken(format!("a {name} is missing")))?;
    text.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| broken(format!("{name} is not a number")))
}

fn reals<const N: usize>(e: &BytesStart, names: [&str; N]) -> Result<[f64; N], ReadError> {
    let mut out = [0.0; N];
    for (slot, name) in out.iter_mut().zip(names) {
        *slot = real(e, name)?;
    }
    Ok(out)
}

/// The value an element inside a `Property` gives, if it is of a kind that is kept.
fn value(tag: &[u8], e: &BytesStart) -> Result<Option<Value>, ReadError> {
    let text = |name: &str| attribute(e, name).map(Option::unwrap_or_default);
    Ok(match tag {
        b"String" | b"Uuid" => Some(Value::Text(text("value")?)),
        b"Bool" => Some(Value::Bool(text("value")? == "true")),
        b"Integer" => text("value")?.trim().parse().ok().map(Value::Integer),
        b"Float" => text("value")?.trim().parse().ok().filter(|f: &f64| f.is_finite()).map(Value::Float),
        b"PropertyVector" => Some(Value::Vector(reals(e, ["valueX", "valueY", "valueZ"])?)),
        b"PropertyPlacement" => {
            Some(Value::Placement(Placement { position: reals(e, ["Px", "Py", "Pz"])?, rotation: reals(e, ["Q0", "Q1", "Q2", "Q3"])? }))
        }
        b"Link" => Some(Value::Link(text("value")?)),
        b"XLink" => Some(Value::ExternalLink { file: text("file")?, name: text("name")? }),
        b"LinkList" => Some(Value::Links(Vec::new())),
        b"BoolList" => Some(Value::Bits(text("value")?)),
        b"Part" | b"PlacementList" | b"VectorList" => Some(Value::File(text("file")?)),
        // What kind of scripted object it is.
        b"Python" => attribute(e, "class")?.map(Value::Text),
        _ => None,
    })
}

/// Reads the elements of `xml`, giving each start of an element with the names of those it is inside.
pub(crate) fn walk(xml: &str, mut each: impl FnMut(&[Vec<u8>], &BytesStart) -> Result<(), ReadError>) -> Result<(), ReadError> {
    let mut reader = Reader::from_str(xml);
    let mut inside: Vec<Vec<u8>> = Vec::new();
    loop {
        match reader.read_event().map_err(broken)? {
            Event::Start(e) => {
                each(&inside, &e)?;
                if inside.len() >= MAX_DEPTH {
                    return Err(broken("it nests too deeply"));
                }
                inside.push(e.name().as_ref().to_vec());
            }
            Event::Empty(e) => each(&inside, &e)?,
            Event::End(_) => {
                inside.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if inside.is_empty() { Ok(()) } else { Err(broken("it stops in the middle")) }
}

/// The objects of `Document.xml`, in the order the document lists them.
pub(crate) fn read_document(xml: &str) -> Result<Vec<Object>, ReadError> {
    let mut objects: Vec<Object> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut current: Option<usize> = None;
    let mut property: Option<String> = None;
    let mut items = 0usize;
    let mut document = false;
    walk(xml, |inside, e| {
        let name = e.name();
        let tag = name.as_ref();
        let parent = inside.last().map(Vec::as_slice);
        items += 1;
        if items > MAX_ITEMS {
            return Err(ReadError::TooLarge);
        }
        match (tag, parent) {
            (b"Document", None) => document = true,
            (b"Object", Some(b"Objects")) => {
                if objects.len() >= MAX_OBJECTS {
                    return Err(ReadError::TooLarge);
                }
                let name = attribute(e, "name")?.ok_or_else(|| broken("an object has no name"))?;
                let type_name = attribute(e, "type")?.unwrap_or_default();
                index.insert(name.clone(), objects.len());
                objects.push(Object { name, type_name, ..Object::default() });
            }
            (b"Object", Some(b"ObjectData")) => {
                current = attribute(e, "name")?.and_then(|n| index.get(&n).copied());
                property = None;
            }
            // The properties of the document itself come before the objects.
            (b"Extension", Some(b"Extensions")) => {
                if let Some(o) = current.and_then(|i| objects.get_mut(i)) {
                    o.extensions.extend(attribute(e, "type")?);
                }
            }
            (b"Property", Some(b"Properties")) => property = attribute(e, "name")?,
            (b"Link", Some(b"LinkList")) => {
                let link = attribute(e, "value")?;
                if let (Some(o), Some(p)) = (current.and_then(|i| objects.get_mut(i)), &property)
                    && let Some(Value::Links(list)) = o.properties.get_mut(p)
                {
                    list.extend(link);
                }
            }
            (_, Some(b"Property")) => {
                if let (Some(o), Some(p)) = (current.and_then(|i| objects.get_mut(i)), &property)
                    && let Some(v) = value(tag, e)?
                {
                    o.properties.entry(p.clone()).or_insert(v);
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    if !document {
        return Err(ReadError::NotFcstd);
    }
    Ok(objects)
}

/// Whether each object was shown, as `GuiDocument.xml` says.
pub(crate) fn read_visibility(xml: &str) -> Result<HashMap<String, bool>, ReadError> {
    let mut shown = HashMap::new();
    let mut object: Option<String> = None;
    let mut visibility = false;
    walk(xml, |inside, e| {
        match (e.name().as_ref(), inside.last().map(Vec::as_slice)) {
            (b"ViewProvider", _) => object = attribute(e, "name")?,
            (b"Property", _) => visibility = attribute(e, "name")?.as_deref() == Some("Visibility"),
            (b"Bool", Some(b"Property")) if visibility => {
                if let Some(o) = &object {
                    shown.insert(o.clone(), attribute(e, "value")?.as_deref() == Some("true"));
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(shown)
}
