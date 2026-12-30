// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids, shells, faces, loops, edges and vertices of ISO 10303-42 as a [`Draft`].

use crate::draft::{Draft, DraftEdge, DraftFace, Use};
use crate::geometry::{EdgeCurve, Geometry, trimmed};
use crate::model::{MAX_CHAIN, Res, attributes, is, kind, list, logical, record, reference};
use crate::part21::Value;
use nodalia_brep::curve::{Curve, Line};
use nodalia_brep::{Point3, Tolerance};
use std::collections::HashMap;

/// An edge of the file: its place in the draft, or nothing for one without length.
type Known = Option<usize>;

struct Reading<'a, 'b, 'c> {
    geometry: &'c Geometry<'a, 'b>,
    draft: Draft,
    vertices: HashMap<u64, usize>,
    edges: HashMap<u64, Known>,
    /// The sides of facets, by the instances of their two points.
    sides: HashMap<(u64, u64), usize>,
    /// How far (mm) apart points may be that are meant to be one.
    near: f64,
}

/// The entities that are read as solids.
pub const SOLIDS: &[&str] = &["MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS", "FACETED_BREP"];

/// The solid with this name. The error lists every face that cannot be read.
pub fn solid(geometry: &Geometry, id: u64, near: f64) -> Result<Draft, Vec<String>> {
    let one = |e: String| vec![e];
    let i = geometry.model.get(id).map_err(one)?;
    let outer = if i.records.len() == 1 {
        i.records.first().and_then(|r| r.values.get(1))
    } else {
        record(i, "MANIFOLD_SOLID_BREP").and_then(<[Value]>::first)
    };
    let mut shells = vec![reference(outer).map_err(one)?];
    if let Some(a) = record(i, "BREP_WITH_VOIDS") {
        for v in list(a.last()).map_err(one)? {
            shells.push(reference(Some(v)).map_err(one)?);
        }
    }
    let mut r = Reading { geometry, draft: Draft::default(), vertices: HashMap::new(), edges: HashMap::new(), sides: HashMap::new(), near };
    let mut wrong = Vec::new();
    for s in shells {
        let mut faces = Vec::new();
        match r.shell(s) {
            Ok((members, outward)) => {
                for f in members {
                    match r.face(f, outward) {
                        Ok(face) => {
                            faces.push(r.draft.faces.len());
                            r.draft.faces.push(face);
                        }
                        Err(e) => wrong.push(format!("face #{f}: {e}")),
                    }
                }
            }
            Err(e) => wrong.push(e),
        }
        r.draft.shells.push(faces);
    }
    if wrong.is_empty() { Ok(r.draft) } else { Err(wrong) }
}

impl Reading<'_, '_, '_> {
    /// The faces of a closed shell, and whether their normals point the way the file says.
    fn shell(&self, id: u64) -> Res<(Vec<u64>, bool)> {
        let (mut id, mut outward) = (id, true);
        for _ in 0..MAX_CHAIN {
            let i = self.geometry.model.get(id)?;
            if is(i, "ORIENTED_CLOSED_SHELL") {
                // (name, *, closed_shell_element, orientation)
                let a = record(i, "ORIENTED_CLOSED_SHELL").unwrap_or_default();
                id = reference(a.iter().find(|v| matches!(v, Value::Ref(_))))?;
                outward = outward == logical(a.last(), true);
                continue;
            }
            if !is(i, "CLOSED_SHELL") {
                return Err(format!("#{id} is a {}, not a closed shell", kind(i)));
            }
            let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("CONNECTED_FACE_SET", 1)]);
            let faces = list(a.get(1).copied()).or_else(|_| list(record(i, "CLOSED_SHELL").and_then(<[Value]>::last)))?;
            let mut out: Vec<u64> = faces.iter().map(|f| reference(Some(f))).collect::<Res<_>>()?;
            let all = out.len();
            let mut seen = std::collections::HashSet::new();
            out.retain(|f| seen.insert(*f));
            if out.is_empty() || out.len() < all {
                return Err(format!("the shell #{id} has no faces, or one twice"));
            }
            return Ok((out, outward));
        }
        Err("shells that refer to each other without an end".into())
    }

    fn face(&mut self, id: u64, outward: bool) -> Res<DraftFace> {
        let (mut at, mut outward) = (id, outward);
        for _ in 0..MAX_CHAIN {
            let i = self.geometry.model.get(at)?;
            if is(i, "ORIENTED_FACE") {
                let a = record(i, "ORIENTED_FACE").unwrap_or_default();
                at = reference(a.iter().find(|v| matches!(v, Value::Ref(_))))?;
                outward = outward == logical(a.last(), true);
                continue;
            }
            if !(is(i, "ADVANCED_FACE") || is(i, "FACE_SURFACE")) {
                return Err(format!("it is a {}, which is not read", kind(i)));
            }
            // name; bounds; geometry, same_sense
            let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("FACE", 1), ("FACE_SURFACE", 2)]);
            let surface = self.geometry.surface(reference(a.get(2).copied())?)?;
            let sense = logical(a.get(3).copied(), true) != surface.flipped;
            let mut loops: Vec<Vec<Use>> = Vec::new();
            for b in list(a.get(1).copied())? {
                let (uses, outer) = self.bound(reference(Some(b))?)?;
                if uses.is_empty() {
                    continue;
                }
                loops.push(uses);
                if outer {
                    let last = loops.len() - 1;
                    loops.swap(0, last);
                }
            }
            if !outward {
                for l in &mut loops {
                    turn(l);
                }
            }
            return Ok(DraftFace { id, surface: surface.surface, same_sense: sense == outward, loops });
        }
        Err("faces that refer to each other without an end".into())
    }

    /// The edges of a bound as they run, and whether it is the outer one. A bound that is a point has no edges.
    fn bound(&mut self, id: u64) -> Res<(Vec<Use>, bool)> {
        let i = self.geometry.model.get(id)?;
        let outer = is(i, "FACE_OUTER_BOUND");
        if !outer && !is(i, "FACE_BOUND") {
            return Err(format!("the bound #{id} is a {}", kind(i)));
        }
        let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("FACE_BOUND", 2)]);
        let at = reference(a.get(1).copied())?;
        let l = self.geometry.model.get(at)?;
        let mut uses = if is(l, "EDGE_LOOP") {
            let b = record(l, "EDGE_LOOP").and_then(<[Value]>::last);
            let mut uses = Vec::new();
            for e in list(b)? {
                let e = reference(Some(e))?;
                if let Some(u) = self.oriented_edge(e).map_err(|m| format!("edge #{e}: {m}"))? {
                    uses.push(u);
                }
            }
            if uses.is_empty() {
                return Err(format!("the loop #{at} has no edge with a length"));
            }
            uses
        } else if is(l, "POLY_LOOP") {
            self.polygon(list(record(l, "POLY_LOOP").and_then(<[Value]>::last))?)?
        } else if is(l, "VERTEX_LOOP") {
            // The apex of a cone or a point of a whole ball: nothing bounds the face there.
            self.vertex(reference(record(l, "VERTEX_LOOP").and_then(<[Value]>::last))?)?;
            Vec::new()
        } else {
            return Err(format!("the loop #{at} is a {}, which is not read", kind(l)));
        };
        if !logical(a.get(2).copied(), true) {
            turn(&mut uses);
        }
        Ok((uses, outer))
    }

    fn vertex(&mut self, id: u64) -> Res<(usize, Point3)> {
        if let Some(&v) = self.vertices.get(&id) {
            return self.draft.points.get(v).map(|&p| (v, p)).ok_or_else(|| "a vertex that is not there".into());
        }
        let i = self.geometry.model.get(id)?;
        if !is(i, "VERTEX_POINT") {
            return Err(format!("#{id} is a {}, not a VERTEX_POINT", kind(i)));
        }
        let p = self.geometry.point(reference(record(i, "VERTEX_POINT").and_then(<[Value]>::last))?)?;
        Ok((self.new_vertex(id, p), p))
    }

    fn new_vertex(&mut self, id: u64, p: Point3) -> usize {
        self.draft.points.push(p);
        let v = self.draft.points.len() - 1;
        self.vertices.insert(id, v);
        v
    }

    fn oriented_edge(&mut self, id: u64) -> Res<Option<Use>> {
        let (mut id, mut forward) = (id, true);
        for _ in 0..MAX_CHAIN {
            let i = self.geometry.model.get(id)?;
            if is(i, "ORIENTED_EDGE") {
                // (name, *, *, edge_element, orientation)
                let a = record(i, "ORIENTED_EDGE").unwrap_or_default();
                forward = forward == logical(a.last(), true);
                id = reference(a.get(a.len().saturating_sub(2)))?;
                continue;
            }
            let known = match self.edges.get(&id) {
                Some(k) => *k,
                None => {
                    let k = self.edge(id)?;
                    self.edges.insert(id, k);
                    k
                }
            };
            return Ok(known.map(|e| (e, !forward)));
        }
        Err("edges that refer to each other without an end".into())
    }

    /// An `EDGE_CURVE`, always from its first vertex to its second.
    fn edge(&mut self, id: u64) -> Res<Known> {
        let i = self.geometry.model.get(id)?;
        if !is(i, "EDGE_CURVE") {
            return Err(format!("#{id} is a {}, an edge that is not read", kind(i)));
        }
        // name; edge_start, edge_end; edge_geometry, same_sense
        let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("EDGE", 2), ("EDGE_CURVE", 2)]);
        let ((start, from), (end, to)) = (self.vertex(reference(a.get(1).copied())?)?, self.vertex(reference(a.get(2).copied())?)?);
        let curve = self.geometry.edge_curve(reference(a.get(3).copied())?, from, to, logical(a.get(4).copied(), true))?;
        let closed = start == end;
        let (curve, t0, t1) = match curve {
            EdgeCurve::Whole(Curve::Line(_)) if from.distance(to) <= Tolerance::DEFAULT.linear => {
                if closed {
                    return Ok(None);
                }
                return Err("a straight edge between two vertices at one point".into());
            }
            EdgeCurve::Whole(c) => trimmed(c, from, to, closed, self.near)?,
            EdgeCurve::Cut(n) => {
                let (lo, hi) = n.domain();
                (Curve::Nurbs(n), lo, hi)
            }
        };
        if !(t0 < t1) {
            return Err(format!("the edge runs from {t0} to {t1} on its curve: its sense is wrong or it has no length"));
        }
        Ok(Some(self.draft.add_edge(DraftEdge { curve, t0, t1, start, end })))
    }

    /// The sides of a facet, shared by the instances of their points.
    fn polygon(&mut self, points: &[Value]) -> Res<Vec<Use>> {
        let mut corners = Vec::with_capacity(points.len());
        for p in points {
            let id = reference(Some(p))?;
            let at = match self.vertices.get(&id) {
                Some(&v) => v,
                None => {
                    let p = self.geometry.point(id)?;
                    self.new_vertex(id, p)
                }
            };
            corners.push((id, at));
        }
        if corners.len() < 3 {
            return Err(format!("a facet with {} corners", corners.len()));
        }
        let mut uses = Vec::with_capacity(corners.len());
        for (&(p, a), &(q, b)) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let key = (p.min(q), p.max(q));
            let (first, last) = if p < q { (a, b) } else { (b, a) };
            let e = match self.sides.get(&key) {
                Some(&e) => e,
                None => {
                    let at = |v: usize| self.draft.points.get(v).copied().ok_or("a vertex that is not there");
                    let (line, length) = Line::through(at(first)?, at(last)?).map_err(|e| e.to_string())?;
                    let e = self.draft.add_edge(DraftEdge { curve: Curve::Line(line), t0: 0.0, t1: length, start: first, end: last });
                    self.sides.insert(key, e);
                    e
                }
            };
            uses.push((e, p > q));
        }
        Ok(uses)
    }
}

/// The loop run through the other way.
fn turn(uses: &mut [Use]) {
    uses.reverse();
    uses.iter_mut().for_each(|u| u.1 = !u.1);
}
