// SPDX-License-Identifier: MIT OR Apache-2.0
//! The SVG subset of the icon masters, read into a [`Doc`]. Anything outside it is an error.

use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use tiny_skia::{FillRule, Path, PathBuilder, StrokeDash};

use super::path::parse_path;
use super::set::IconSet;

/// The side of the square every master is drawn on.
pub(super) const CANVAS: f32 = 64.0;
const MAX_DEPTH: usize = 32;
const MAX_ELEMENTS: usize = 2048;
const MAX_DASHES: usize = 64;
/// A dash pattern shorter than this is drawn solid: it could not be seen and costs a lot.
const MIN_DASH_PERIOD: f32 = 0.1;
/// The largest coordinate or size a source may give.
pub(super) const MAX_NUMBER: f64 = 1.0e5;

/// A parsed drawing.
pub struct Doc {
    pub(super) set: &'static IconSet,
    pub(super) nodes: Vec<Node>,
    pub(super) masks: Vec<Vec<Node>>,
    pub(super) clips: Vec<Vec<(Path, FillRule)>>,
}

impl std::fmt::Debug for Doc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Doc").field("nodes", &self.nodes.len()).field("masks", &self.masks.len()).field("clips", &self.clips.len()).finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Paint {
    Role(usize),
    /// Erases what is below.
    Gap,
    White,
    Black,
}

pub(super) struct Node {
    pub(super) opacity: f32,
    pub(super) clip: Option<usize>,
    pub(super) mask: Option<usize>,
    pub(super) kind: Kind,
}

pub(super) enum Kind {
    Group(Vec<Node>),
    Shape { path: Path, fill: Option<(Paint, FillRule)>, stroke: Option<(Paint, tiny_skia::Stroke)> },
}

/// Ids named by `url(#..)` and ids defined, joined after the whole source is read.
#[derive(Default)]
struct Table<T> {
    named: Vec<String>,
    defined: BTreeMap<String, T>,
}

impl<T: Default> Table<T> {
    fn index(&mut self, id: &str) -> usize {
        self.named.iter().position(|n| n == id).unwrap_or_else(|| {
            self.named.push(id.to_owned());
            self.named.len() - 1
        })
    }

    fn define(&mut self, id: String, value: T) -> Result<(), String> {
        match self.defined.insert(id, value) {
            None => Ok(()),
            Some(_) => Err("an id is defined twice".to_owned()),
        }
    }

    fn resolve(mut self) -> Result<Vec<T>, String> {
        self.named.iter().map(|id| self.defined.remove(id).ok_or_else(|| format!("no element has the id {id:?}"))).collect()
    }
}

/// An element whose end is still to come.
enum Frame {
    Svg,
    Defs,
    Title,
    Shape,
    Mask { id: String, nodes: Vec<Node> },
    Clip { id: String, paths: Vec<(Path, FillRule)> },
    Group { node: Node, children: Vec<Node> },
}

struct Parser {
    set: &'static IconSet,
    stack: Vec<Frame>,
    nodes: Vec<Node>,
    masks: Table<Vec<Node>>,
    clips: Table<Vec<(Path, FillRule)>>,
    elements: usize,
    commands: usize,
    root_seen: bool,
}

pub(super) fn parse(set: &'static IconSet, source: &str) -> Result<Doc, String> {
    let mut parser = Parser {
        set,
        stack: Vec::new(),
        nodes: Vec::new(),
        masks: Table::default(),
        clips: Table::default(),
        elements: 0,
        commands: 0,
        root_seen: false,
    };
    let mut reader = Reader::from_str(source);
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(element) => {
                let frame = parser.open(&element, &reader)?;
                parser.stack.push(frame);
            }
            Event::Empty(element) => {
                let frame = parser.open(&element, &reader)?;
                parser.close(frame)?;
            }
            Event::End(_) => {
                let frame = parser.stack.pop().ok_or("an element is closed that was not open")?;
                parser.close(frame)?;
            }
            Event::Text(text) => {
                if !matches!(parser.stack.last(), Some(Frame::Title)) && !text.iter().all(u8::is_ascii_whitespace) {
                    return Err("text outside a title".to_owned());
                }
            }
            Event::GeneralRef(_) | Event::CData(_) => {
                if !matches!(parser.stack.last(), Some(Frame::Title)) {
                    return Err("text outside a title".to_owned());
                }
            }
            Event::Comment(_) | Event::Decl(_) => {}
            Event::DocType(_) | Event::PI(_) => return Err("document types and processing instructions are not read".to_owned()),
            Event::Eof => break,
        }
    }
    if !parser.stack.is_empty() || !parser.root_seen {
        return Err("the source ends before the drawing does".to_owned());
    }
    Ok(Doc { set, nodes: parser.nodes, masks: parser.masks.resolve()?, clips: parser.clips.resolve()? })
}

type Attributes = Vec<(String, String)>;

fn attributes(element: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Result<Attributes, String> {
    element
        .attributes()
        .map(|attribute| {
            let attribute = attribute.map_err(|e| e.to_string())?;
            let key = String::from_utf8_lossy(attribute.key.as_ref()).into_owned();
            let value = attribute.decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder()).map_err(|e| e.to_string())?;
            Ok((key, value.into_owned()))
        })
        .collect()
}

fn number(text: &str) -> Result<f64, String> {
    let value: f64 = text.trim().parse().map_err(|_| format!("not a number: {text:?}"))?;
    if value.is_finite() && value.abs() <= MAX_NUMBER { Ok(value) } else { Err(format!("number out of range: {text:?}")) }
}

fn reference(value: &str) -> Result<&str, String> {
    value
        .trim()
        .strip_prefix("url(#")
        .and_then(|v| v.strip_suffix(')'))
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("not a reference: {value:?}"))
}

/// The presentation attributes of a shape.
struct Looks {
    fill: String,
    stroke: String,
    width: f64,
    even_odd: bool,
    dashes: Vec<f32>,
}

impl Parser {
    fn in_definition(&self) -> bool {
        self.stack.iter().any(|f| matches!(f, Frame::Mask { .. } | Frame::Clip { .. }))
    }

    fn open(&mut self, element: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Result<Frame, String> {
        self.elements += 1;
        if self.elements > MAX_ELEMENTS {
            return Err("too many elements".to_owned());
        }
        if self.stack.len() >= MAX_DEPTH {
            return Err("elements nest too deeply".to_owned());
        }
        let name = element.name();
        let name = name.as_ref();
        match (self.stack.last(), name) {
            (None, b"svg") if !self.root_seen => {
                self.root_seen = true;
                return Ok(Frame::Svg);
            }
            (None, _) => return Err("the drawing is one svg element".to_owned()),
            (Some(Frame::Title | Frame::Shape), _) => return Err("this element cannot have children".to_owned()),
            (Some(Frame::Clip { .. }), b"path" | b"circle") => {}
            (Some(Frame::Clip { .. }), _) => return Err("a clip path holds only shapes".to_owned()),
            _ => {}
        }
        let attributes = attributes(element, reader)?;
        match name {
            b"title" => Ok(Frame::Title),
            b"defs" if attributes.is_empty() => Ok(Frame::Defs),
            b"mask" | b"clipPath" => {
                if self.in_definition() {
                    return Err("a mask or clip path cannot be nested".to_owned());
                }
                let mut id = None;
                let is_mask = name == b"mask";
                for (key, value) in &attributes {
                    match key.as_str() {
                        "id" if id.is_none() && !value.is_empty() => id = Some(value.clone()),
                        "maskUnits" if is_mask && value == "userSpaceOnUse" => {}
                        "clipPathUnits" if !is_mask && value == "userSpaceOnUse" => {}
                        "x" | "y" | "width" | "height" if is_mask => {
                            let _ = number(value)?;
                        }
                        _ => return Err(format!("unknown attribute on mask or clipPath: {key}={value:?}")),
                    }
                }
                let id = id.ok_or_else(|| "a mask or clip path needs an id".to_owned())?;
                Ok(if is_mask { Frame::Mask { id, nodes: Vec::new() } } else { Frame::Clip { id, paths: Vec::new() } })
            }
            b"g" => {
                let mut node = Node { opacity: 1.0, clip: None, mask: None, kind: Kind::Group(Vec::new()) };
                for (key, value) in &attributes {
                    if !self.shared(&mut node, key, value)? {
                        return Err(format!("unknown attribute of g: {key}"));
                    }
                }
                Ok(Frame::Group { node, children: Vec::new() })
            }
            b"path" | b"circle" => {
                self.shape(name == b"circle", &attributes)?;
                Ok(Frame::Shape)
            }
            _ => Err(format!("unknown element: {}", String::from_utf8_lossy(name))),
        }
    }

    /// The attributes groups and shapes share. False if `key` is not one.
    fn shared(&mut self, node: &mut Node, key: &str, value: &str) -> Result<bool, String> {
        match key {
            "opacity" => node.opacity = number(value)?.clamp(0.0, 1.0) as f32,
            "clip-path" | "mask" => {
                if self.in_definition() {
                    return Err("masks and clip paths cannot refer to others".to_owned());
                }
                let id = reference(value)?;
                if key == "mask" {
                    node.mask = Some(self.masks.index(id));
                } else {
                    node.clip = Some(self.clips.index(id));
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn shape(&mut self, circle: bool, attributes: &Attributes) -> Result<(), String> {
        let mut node = Node { opacity: 1.0, clip: None, mask: None, kind: Kind::Group(Vec::new()) };
        let mut looks = Looks { fill: "none".to_owned(), stroke: "none".to_owned(), width: 1.0, even_odd: false, dashes: Vec::new() };
        let (mut d, mut centre) = (None, [0.0_f64, 0.0, 0.0]);
        for (key, value) in attributes {
            if self.shared(&mut node, key, value)? {
                continue;
            }
            match key.as_str() {
                "d" if !circle => d = Some(value.as_str()),
                "cx" if circle => centre[0] = number(value)?,
                "cy" if circle => centre[1] = number(value)?,
                "r" if circle => centre[2] = number(value)?,
                "fill" => looks.fill.clone_from(value),
                "fill-rule" if value == "evenodd" || value == "nonzero" => looks.even_odd = value == "evenodd",
                "stroke" => looks.stroke.clone_from(value),
                "stroke-width" => looks.width = number(value)?,
                "stroke-dasharray" => looks.dashes = dashes(value)?,
                "stroke-linecap" | "stroke-linejoin" if value == "round" => {}
                _ => return Err(format!("unknown attribute or value: {key}={value:?}")),
            }
        }
        if looks.width < 0.0 {
            return Err("negative stroke width".to_owned());
        }
        let path = if circle {
            let [x, y, r] = centre.map(|v| v as f32);
            if r < 0.0 {
                return Err("negative radius".to_owned());
            }
            PathBuilder::from_circle(x, y, r)
        } else {
            let d = d.ok_or("a path needs its d attribute")?;
            parse_path(d, &mut self.commands)?
        };
        // In a clip path only the geometry counts.
        if let Some(Frame::Clip { paths, .. }) = self.stack.last_mut() {
            let rule = if looks.even_odd { FillRule::EvenOdd } else { FillRule::Winding };
            paths.extend(path.map(|p| (p, rule)));
            return Ok(());
        }
        let masked = self.in_definition();
        let fill = self.paint(&looks.fill, masked)?;
        let stroke = match self.paint(&looks.stroke, masked)? {
            Some(mut paint) if looks.width > 0.0 => {
                let dash = dash_pattern(looks.dashes);
                if dash.is_some() && !masked {
                    paint = self.guide(paint)?;
                }
                let stroke = tiny_skia::Stroke {
                    width: looks.width as f32,
                    line_cap: tiny_skia::LineCap::Round,
                    line_join: tiny_skia::LineJoin::Round,
                    dash,
                    ..tiny_skia::Stroke::default()
                };
                Some((paint, stroke))
            }
            _ => None,
        };
        if let Some(path) = path {
            let rule = if looks.even_odd { FillRule::EvenOdd } else { FillRule::Winding };
            node.kind = Kind::Shape { path, fill: fill.map(|p| (p, rule)), stroke };
            self.push(node);
        }
        Ok(())
    }

    fn paint(&self, value: &str, masked: bool) -> Result<Option<Paint>, String> {
        let data = self.set.data();
        let role = |index: usize| {
            if index >= data.role_names.len().min(super::MAX_ROLES) {
                return Err("the set has no role for this paint".to_owned());
            }
            Ok(Some(if data.role_names.get(index) == Some(&"gap") && !masked { Paint::Gap } else { Paint::Role(index) }))
        };
        let index = |position: Option<usize>| position.ok_or_else(|| format!("paint {value:?} is not a role of the set"));
        match value {
            "none" => Ok(None),
            "currentColor" => role(index(data.role_names.iter().position(|n| *n == "line"))?),
            "white" if masked => Ok(Some(Paint::White)),
            "black" if masked => Ok(Some(Paint::Black)),
            _ => role(index(data.role_source_hex.iter().position(|h| h.eq_ignore_ascii_case(value)))?),
        }
    }

    /// Dashed lines are construction lines: they take the `guide` role unless they already carry
    /// a meaning of their own.
    fn guide(&self, paint: Paint) -> Result<Paint, String> {
        let names = self.set.data().role_names;
        let Paint::Role(index) = paint else { return Ok(paint) };
        if names.get(index).is_some_and(|n| n.starts_with("active-")) {
            return Ok(paint);
        }
        names.iter().position(|n| *n == "guide").map(Paint::Role).ok_or_else(|| "a dashed line needs a role named guide".to_owned())
    }

    /// Adds a finished node to what is open.
    fn push(&mut self, node: Node) {
        for frame in self.stack.iter_mut().rev() {
            match frame {
                Frame::Group { children, .. } => return children.push(node),
                Frame::Mask { nodes, .. } => return nodes.push(node),
                // Shapes left in defs are never drawn.
                Frame::Defs => return,
                _ => {}
            }
        }
        self.nodes.push(node);
    }

    fn close(&mut self, frame: Frame) -> Result<(), String> {
        match frame {
            Frame::Mask { id, nodes } => self.masks.define(id, nodes),
            Frame::Clip { id, paths } => self.clips.define(id, paths),
            Frame::Group { mut node, children } => {
                node.kind = Kind::Group(children);
                self.push(node);
                Ok(())
            }
            Frame::Svg | Frame::Defs | Frame::Title | Frame::Shape => Ok(()),
        }
    }
}

fn dashes(value: &str) -> Result<Vec<f32>, String> {
    if value == "none" {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in value.split([',', ' ']).filter(|p| !p.is_empty()) {
        let length = number(part)?;
        if length < 0.0 || out.len() >= MAX_DASHES {
            return Err("bad dash pattern".to_owned());
        }
        out.push(length as f32);
    }
    Ok(out)
}

fn dash_pattern(mut lengths: Vec<f32>) -> Option<StrokeDash> {
    if lengths.len() % 2 == 1 {
        lengths.extend_from_within(..);
    }
    let period: f32 = lengths.iter().sum();
    if period < MIN_DASH_PERIOD {
        return None;
    }
    StrokeDash::new(lengths, 0.0)
}
