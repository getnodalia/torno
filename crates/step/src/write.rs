// SPDX-License-Identifier: MIT OR Apache-2.0
//! The writer: `nodalia-brep` solids and sheets as an ISO 10303-21 exchange file with the schema of AP214, in millimetres
//! and radians.
//!
//! Each [`Item`] is a product with its name. A solid is a `MANIFOLD_SOLID_BREP` (a `BREP_WITH_VOIDS` when it has voids) in
//! an `ADVANCED_BREP_SHAPE_REPRESENTATION`; shells that belong to no solid are a `SHELL_BASED_SURFACE_MODEL` in a
//! `MANIFOLD_SURFACE_SHAPE_REPRESENTATION`. A hidden item's geometry is a `STYLED_ITEM` named by an `INVISIBILITY`. Every
//! edge and vertex is written once. The same items give the same bytes.
//!
//! Planes, cylinders, cones, spheres, tori, swept and NURBS surfaces and the lines between two curves are exact, as are
//! lines, circles, ellipses and NURBS curves. Helicoids, spirals that widen or rise and the curves where two quadrics cut
//! each other have no entity: they are written as splines that stay within 1e-8 mm of them, and [`Written::warnings`] says so.

mod geometry;
mod spline;

use crate::text::encode;
use nodalia_brep::surface::Surface;
use nodalia_brep::topology::{Brep, EdgeId, FaceId, ShellId, VertexId};
use nodalia_brep::{Frame, Point3, Vec3};
use std::collections::HashMap;
use std::fmt::{self, Write};

/// An edge no point of which is farther (mm) from its start is a point.
const POINT: f64 = 1.0e-7;
/// The uncertainty a file states when its model is as exact as the kernel's.
const EXACT: f64 = 1.0e-7;
/// The coarsest uncertainty (mm) a file states.
const COARSEST: f64 = 0.1;
/// What a number that is not finite is written as; nothing else in the data can hold it.
const NOT_A_NUMBER: &str = "\u{1}";

/// Something to write: a product.
#[derive(Debug, Clone, Copy)]
pub struct Item<'a> {
    pub name: &'a str,
    pub brep: &'a Brep,
    /// Written as invisible (`INVISIBILITY`): a reader that honours it starts with the item hidden.
    pub hidden: bool,
}

/// A written file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub text: String,
    /// What was left out, and what was written other than as it is.
    pub warnings: Vec<String>,
}

/// Why there is no file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    NoItems,
    /// Every item was left out, with the reasons.
    NothingWritten(Vec<String>),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::NoItems => f.write_str("there is nothing to write"),
            WriteError::NothingWritten(why) => write!(f, "nothing could be written: {}", why.join("; ")),
        }
    }
}

impl std::error::Error for WriteError {}

/// The data section as it grows.
struct Data {
    text: String,
    next: u64,
}

impl Data {
    fn add(&mut self, body: fmt::Arguments<'_>) -> u64 {
        let id = self.next;
        self.next += 1;
        // Writing to a string cannot fail.
        let _ = writeln!(self.text, "#{id}={body};");
        id
    }

    fn point(&mut self, p: Point3) -> u64 {
        self.add(format_args!("CARTESIAN_POINT('',{})", reals([p.x, p.y, p.z])))
    }

    fn direction(&mut self, d: Vec3) -> u64 {
        self.add(format_args!("DIRECTION('',{})", reals([d.x, d.y, d.z])))
    }

    fn axis(&mut self, f: &Frame) -> u64 {
        let (origin, z, x) = (self.point(f.origin), self.direction(f.z), self.direction(f.x));
        self.add(format_args!("AXIS2_PLACEMENT_3D('',#{origin},#{z},#{x})"))
    }
}

/// What to say about an item, each thing once with how often it happened.
#[derive(Default)]
struct Notes(Vec<(String, usize)>);

impl Notes {
    fn add(&mut self, what: &str) {
        match self.0.iter_mut().find(|(w, _)| w == what) {
            Some((_, n)) => *n += 1,
            None => self.0.push((what.to_string(), 1)),
        }
    }
}

/// A real as Part 21 writes it.
fn real(x: f64) -> String {
    if !x.is_finite() {
        return NOT_A_NUMBER.to_string();
    }
    // No negative zero.
    let text = format!("{:?}", if x == 0.0 { 0.0 } else { x });
    match text.split_once('e') {
        None => text,
        Some((mantissa, exponent)) => format!("{mantissa}{}E{exponent}", if mantissa.contains('.') { "" } else { ".0" }),
    }
}

fn reals(all: impl IntoIterator<Item = f64>) -> String {
    format!("({})", all.into_iter().map(real).collect::<Vec<_>>().join(","))
}

fn refs(ids: &[u64]) -> String {
    format!("({})", ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(","))
}

/// The entities every product refers to.
struct Shared {
    product_context: u64,
    definition_context: u64,
    units: [u64; 3],
    /// The style hidden items are given, written when the first one needs it.
    null_style: Option<u64>,
}

impl Shared {
    fn write(data: &mut Data) -> Shared {
        let application = data.add(format_args!("APPLICATION_CONTEXT('core data for automotive mechanical design processes')"));
        data.add(format_args!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{application})"));
        let product_context = data.add(format_args!("PRODUCT_CONTEXT('',#{application},'mechanical')"));
        let definition_context = data.add(format_args!("PRODUCT_DEFINITION_CONTEXT('part definition',#{application},'design')"));
        let units = [
            data.add(format_args!("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))")),
            data.add(format_args!("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))")),
            data.add(format_args!("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())")),
        ];
        Shared { product_context, definition_context, units, null_style: None }
    }

    fn context(&self, data: &mut Data, uncertainty: f64) -> u64 {
        let [length, angle, solid] = self.units;
        let u = data.add(format_args!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),#{length},'distance_accuracy_value','')", real(uncertainty)));
        data.add(format_args!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{u}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length},#{angle},#{solid}))REPRESENTATION_CONTEXT('',''))"
        ))
    }
}

fn kernel(e: nodalia_brep::BrepError) -> String {
    e.to_string()
}

/// The topology of one item as it is written.
struct Topology<'a> {
    brep: &'a Brep,
    /// Edges that are a point; they are left out.
    point: Vec<bool>,
    /// The vertex that stands for each, where edges that are a point join them.
    stands: Vec<usize>,
    vertices: Vec<Option<u64>>,
    edges: Vec<Option<u64>>,
}

fn root(stands: &mut [usize], mut i: usize) -> usize {
    while let Some(&up) = stands.get(i).filter(|&&up| up != i) {
        // Halve the way for the next time.
        let over = stands.get(up).copied().unwrap_or(up);
        if let Some(slot) = stands.get_mut(i) {
            *slot = over;
        }
        i = over;
    }
    i
}

impl<'a> Topology<'a> {
    fn new(brep: &'a Brep) -> Result<Topology<'a>, String> {
        let mut point = vec![false; brep.edge_count()];
        let mut stands: Vec<usize> = (0..brep.vertex_count()).collect();
        for id in brep.edge_ids() {
            let e = brep.edge(id).map_err(kernel)?;
            let from = e.curve.point(e.t0);
            if !(1..=16).all(|i| e.curve.point(e.t0 + (e.t1 - e.t0) * f64::from(i) / 16.0).distance(from) <= POINT) {
                continue;
            }
            if let Some(slot) = point.get_mut(id.index()) {
                *slot = true;
            }
            let (a, b) = (root(&mut stands, e.start.index()), root(&mut stands, e.end.index()));
            if let Some(slot) = stands.get_mut(a.max(b)) {
                *slot = a.min(b);
            }
        }
        Ok(Topology { brep, point, stands, vertices: vec![None; brep.vertex_count()], edges: vec![None; brep.edge_count()] })
    }

    fn is_point(&self, e: EdgeId) -> bool {
        self.point.get(e.index()).copied().unwrap_or(false)
    }

    /// Whether every edge of the shell is used by two of its faces' sides.
    fn closes(&self, shell: ShellId) -> Result<bool, String> {
        let mut uses: HashMap<usize, usize> = HashMap::new();
        for &f in &self.brep.shell(shell).map_err(kernel)?.faces {
            for l in self.brep.face_loops(f).map_err(kernel)? {
                for &c in &self.brep.loop_(l).map_err(kernel)?.coedges {
                    let e = self.brep.coedge(c).map_err(kernel)?.edge;
                    if !self.is_point(e) {
                        *uses.entry(e.index()).or_default() += 1;
                    }
                }
            }
        }
        Ok(uses.values().all(|&n| n == 2))
    }

    fn vertex(&mut self, data: &mut Data, v: VertexId) -> Result<u64, String> {
        let at = root(&mut self.stands, v.index());
        if let Some(Some(id)) = self.vertices.get(at) {
            return Ok(*id);
        }
        // The one that stands for it is at the same place.
        let stands = self.brep.vertex_ids().nth(at).unwrap_or(v);
        let place = data.point(self.brep.vertex(stands).map_err(kernel)?.point);
        let id = data.add(format_args!("VERTEX_POINT('',#{place})"));
        if let Some(slot) = self.vertices.get_mut(at) {
            *slot = Some(id);
        }
        Ok(id)
    }

    fn edge(&mut self, data: &mut Data, e: EdgeId, notes: &mut Notes) -> Result<u64, String> {
        if let Some(Some(id)) = self.edges.get(e.index()) {
            return Ok(*id);
        }
        let edge = self.brep.edge(e).map_err(kernel)?;
        let (start, end) = (self.vertex(data, edge.start)?, self.vertex(data, edge.end)?);
        let curve = geometry::curve(data, &edge.curve, edge.t0, edge.t1, notes)?;
        let id = data.add(format_args!("EDGE_CURVE('',#{start},#{end},#{curve},.T.)"));
        if let Some(slot) = self.edges.get_mut(e.index()) {
            *slot = Some(id);
        }
        Ok(id)
    }

    fn face(&mut self, data: &mut Data, f: FaceId, notes: &mut Notes) -> Result<u64, String> {
        let face = self.brep.face(f).map_err(kernel)?;
        let mut bounds = Vec::new();
        for (i, l) in self.brep.face_loops(f).map_err(kernel)?.into_iter().enumerate() {
            let mut sides = Vec::new();
            let mut only = None;
            for &c in &self.brep.loop_(l).map_err(kernel)?.coedges {
                let coedge = *self.brep.coedge(c).map_err(kernel)?;
                if self.is_point(coedge.edge) {
                    only = only.or(Some(self.brep.edge(coedge.edge).map_err(kernel)?.start));
                    continue;
                }
                let edge = self.edge(data, coedge.edge, notes)?;
                let way = if coedge.reversed { ".F." } else { ".T." };
                sides.push(data.add(format_args!("ORIENTED_EDGE('',*,*,#{edge},{way})")));
            }
            let around = match only {
                Some(v) if sides.is_empty() => {
                    let v = self.vertex(data, v)?;
                    data.add(format_args!("VERTEX_LOOP('',#{v})"))
                }
                _ => data.add(format_args!("EDGE_LOOP('',{})", refs(&sides))),
            };
            let bound = if i == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" };
            bounds.push(data.add(format_args!("{bound}('',#{around},.T.)")));
        }
        let surface = geometry::surface(data, self.brep, f, notes)?;
        let sense = if face.same_sense { ".T." } else { ".F." };
        Ok(data.add(format_args!("ADVANCED_FACE('',{},#{surface},{sense})", refs(&bounds))))
    }

    fn shell(&mut self, data: &mut Data, faces: &[FaceId], closed: bool, notes: &mut Notes) -> Result<u64, String> {
        let faces = faces.iter().map(|&f| self.face(data, f, notes)).collect::<Result<Vec<_>, _>>()?;
        let kind = if closed { "CLOSED_SHELL" } else { "OPEN_SHELL" };
        Ok(data.add(format_args!("{kind}('',{})", refs(&faces))))
    }

    /// How far the model is from its own geometry: vertices from the ends of their edges, and edges from the surfaces of
    /// their faces (except free-form ones).
    fn looseness(&self) -> Result<f64, String> {
        let mut most = 0.0f64;
        for id in self.brep.edge_ids() {
            let e = self.brep.edge(id).map_err(kernel)?;
            for (t, v) in [(e.t0, e.start), (e.t1, e.end)] {
                most = most.max(e.curve.point(t).distance(self.brep.vertex(v).map_err(kernel)?.point));
            }
        }
        for c in self.brep.coedge_ids() {
            let coedge = self.brep.coedge(c).map_err(kernel)?;
            let Some(face) = self.brep.loop_(coedge.owner).map_err(kernel)?.face else { continue };
            let surface = &self.brep.face(face).map_err(kernel)?.surface;
            if matches!(surface, Surface::Nurbs(_) | Surface::Helicoid(_) | Surface::Ruled(_)) {
                continue;
            }
            let e = self.brep.edge(coedge.edge).map_err(kernel)?;
            let middle = e.curve.point(0.5 * (e.t0 + e.t1));
            most = most.max(surface.closest_point(middle).map_err(kernel)?.distance);
        }
        Ok(most)
    }
}

fn uncertainty(looseness: f64, notes: &mut Notes) -> f64 {
    if !(looseness > EXACT) {
        return EXACT;
    }
    if looseness > COARSEST {
        notes.add("its edges are more than 0.1 mm off its vertices or faces; a reader may refuse it");
        return COARSEST;
    }
    // Rounded up to one figure.
    let exponent = looseness.log10().floor();
    let figure = (looseness / 10f64.powf(exponent)).ceil();
    format!("{figure}e{exponent}").parse().map_or(COARSEST, |u: f64| u.min(COARSEST))
}

/// One item: its topology and geometry, its representation and its product. The product is returned.
fn product(data: &mut Data, shared: &mut Shared, item: &Item<'_>, notes: &mut Notes) -> Result<u64, String> {
    let brep = item.brep;
    if brep.face_count() == 0 {
        return Err("it has no faces".into());
    }
    let mut topology = Topology::new(brep)?;
    let name = encode(item.name);
    let mut solids = Vec::new();
    // Shells that are surfaces, and whether each closes.
    let mut sheets: Vec<(ShellId, bool)> = Vec::new();
    for id in brep.solid_ids() {
        let shells = &brep.solid(id).map_err(kernel)?.shells;
        let closed = shells.iter().map(|&s| topology.closes(s)).collect::<Result<Vec<_>, _>>()?;
        if closed.iter().any(|c| !c) {
            notes.add("a solid does not close; its faces are written as surfaces");
            sheets.extend(shells.iter().copied().zip(closed));
            continue;
        }
        let mut written = Vec::new();
        for &s in shells {
            written.push(topology.shell(data, &brep.shell(s).map_err(kernel)?.faces, true, notes)?);
        }
        let Some((&outer, voids)) = written.split_first() else { continue };
        solids.push(if voids.is_empty() {
            data.add(format_args!("MANIFOLD_SOLID_BREP('{name}',#{outer})"))
        } else {
            // The faces of a void already look into it.
            let voids: Vec<u64> = voids.iter().map(|v| data.add(format_args!("ORIENTED_CLOSED_SHELL('',*,#{v},.T.)"))).collect();
            data.add(format_args!("BREP_WITH_VOIDS('{name}',#{outer},{})", refs(&voids)))
        });
    }
    for id in brep.shell_ids() {
        if brep.shell(id).map_err(kernel)?.solid.is_none() {
            sheets.push((id, topology.closes(id)?));
        }
    }
    let mut surfaces = Vec::new();
    for (s, closed) in sheets {
        surfaces.push(topology.shell(data, &brep.shell(s).map_err(kernel)?.faces, closed, notes)?);
    }
    let mut loose = Vec::new();
    for f in brep.face_ids() {
        if brep.face(f).map_err(kernel)?.shell.is_none() {
            loose.push(f);
        }
    }
    if !loose.is_empty() {
        notes.add("faces that belong to no shell are written as one");
        surfaces.push(topology.shell(data, &loose, false, notes)?);
    }

    let context = shared.context(data, uncertainty(topology.looseness()?, notes));
    let origin = data.axis(&Frame::WORLD);
    let mut geometry = solids.clone();
    let solids = (!solids.is_empty()).then(|| {
        let mut items = vec![origin];
        items.extend(solids);
        data.add(format_args!("ADVANCED_BREP_SHAPE_REPRESENTATION('',{},#{context})", refs(&items)))
    });
    let surfaces = (!surfaces.is_empty()).then(|| {
        let model = data.add(format_args!("SHELL_BASED_SURFACE_MODEL('',{})", refs(&surfaces)));
        geometry.push(model);
        data.add(format_args!("MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#{origin},#{model}),#{context})"))
    });
    let representation = match (solids, surfaces) {
        (Some(one), None) | (None, Some(one)) => one,
        (Some(a), Some(b)) => {
            let both = data.add(format_args!("SHAPE_REPRESENTATION('',(#{origin}),#{context})"));
            for part in [a, b] {
                data.add(format_args!("SHAPE_REPRESENTATION_RELATIONSHIP('','',#{both},#{part})"));
            }
            both
        }
        (None, None) => return Err("it has no solid and no shell".into()),
    };
    if item.hidden {
        hide(data, shared, &geometry, context);
    }
    let product = data.add(format_args!("PRODUCT('{name}','{name}','',(#{}))", shared.product_context));
    let formation = data.add(format_args!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
    let definition = data.add(format_args!("PRODUCT_DEFINITION('design','',#{formation},#{})", shared.definition_context));
    let shape = data.add(format_args!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
    data.add(format_args!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{representation})"));
    Ok(product)
}

/// Names the geometry as invisible: each representation item in a styled item (of no style), those in a presentation
/// representation, and an `INVISIBILITY` of the styled items.
fn hide(data: &mut Data, shared: &mut Shared, geometry: &[u64], context: u64) {
    let style = *shared.null_style.get_or_insert_with(|| data.add(format_args!("PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)))")));
    let styled: Vec<u64> = geometry.iter().map(|g| data.add(format_args!("STYLED_ITEM('',(#{style}),#{g})"))).collect();
    data.add(format_args!("MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',{},#{context})", refs(&styled)));
    data.add(format_args!("INVISIBILITY({})", refs(&styled)));
}

fn header(system: &str) -> String {
    format!(
        "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('B-rep model'),'2;1');
FILE_NAME('','',(''),(''),'nodalia-step','{}','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));
ENDSEC;
DATA;
",
        encode(system)
    )
}

/// The items as the text of a STEP file whose header names `system` as the originating system. An item that cannot be
/// written whole is left out, with a warning that says why.
pub fn write(items: &[Item<'_>], system: &str) -> Result<Written, WriteError> {
    if items.is_empty() {
        return Err(WriteError::NoItems);
    }
    let mut data = Data { text: header(system), next: 1 };
    let mut shared = Shared::write(&mut data);
    let mut products = Vec::new();
    let mut warnings = Vec::new();
    for item in items {
        let (length, next, style) = (data.text.len(), data.next, shared.null_style);
        let mut notes = Notes::default();
        let written = product(&mut data, &mut shared, item, &mut notes).and_then(|p| {
            let bad = data.text.get(length..).is_some_and(|t| t.contains(NOT_A_NUMBER));
            if bad { Err("it holds a number that is not finite".to_string()) } else { Ok(p) }
        });
        match written {
            Ok(p) => {
                products.push(p);
                warnings.extend(notes.0.into_iter().map(|(what, n)| match n {
                    1 => format!("‘{}’: {what}", item.name),
                    n => format!("‘{}’: {what} ({n} times)", item.name),
                }));
            }
            Err(why) => {
                data.text.truncate(length);
                data.next = next;
                shared.null_style = style;
                warnings.push(format!("‘{}’ is left out: {why}", item.name));
            }
        }
    }
    if products.is_empty() {
        return Err(WriteError::NothingWritten(warnings));
    }
    data.add(format_args!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,{})", refs(&products)));
    data.text.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(Written { text: data.text, warnings })
}
