// SPDX-License-Identifier: MIT OR Apache-2.0
//! The ring of a solid that a thread is cut into: finding it, and putting the threaded one in its place.

use super::flat::Flat;
use super::{Work, refuse};
use crate::copier::Copier;
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::helix::{Helicoid, Spiral};
use crate::math::{Frame, Point3, Vec2, Vec3};
use crate::surface::{Cone, Cylinder, Plane, Surface};
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, FaceId, LoopId, VertexId};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// How far below the root the ring goes, and how far below it a chamfer may end that is part of the ring, as shares of the depth.
const BELOW_ROOT: f64 = 0.1;
const CHAMFER_BELOW_ROOT: f64 = 0.3;
/// A step outwards beside the thread of less than this share of the pitch is cut by the groove like the face itself.
const LEAST_SHOULDER: f64 = 0.05;
/// A component of a unit normal below this is none.
const FLAT: f64 = 1.0e-10;

/// A whole circle about the axis where a face ends.
#[derive(Debug, Clone)]
pub(super) struct Rim {
    /// Its radius and its height.
    pub at: Vec2,
    pub edges: Vec<EdgeId>,
    /// Where a seam of the face reaches it.
    pub seam: Option<Point3>,
}

/// What is beyond one end of the ring.
#[derive(Debug, Clone)]
pub(super) struct Stop {
    /// The first face that stays, and the edges it has in common with the ring.
    face: FaceId,
    edges: Vec<EdgeId>,
    /// Material stands in the way of the groove there.
    pub shoulder: bool,
    /// Where the section of the ring goes to the core: on that face, or straight from the corner at a shoulder.
    core: Vec2,
    /// The face is square to the axis.
    square: bool,
    /// Where a seam of the face starts at the ring.
    seam: Option<Point3>,
}

/// The faces from one stop to the other, all of them flat in the coordinates of the thread.
#[derive(Debug, Clone)]
pub(super) struct Ring {
    faces: Vec<FaceId>,
    /// The circles between them, from the start of the thread to its end.
    corners: Vec<Vec2>,
    pub stops: [Stop; 2],
    /// The distance from the axis down to which the ring is laid out.
    core: f64,
}

/// The two whole circles about the axis of `frame` that bound a face, the lower first, if nothing else does.
pub(super) fn rims(brep: &Brep, face: FaceId, frame: &Frame) -> Result<Option<[Rim; 2]>> {
    let tol = Tolerance::DEFAULT.linear;
    let mut uses: HashMap<EdgeId, usize> = HashMap::new();
    let mut round: Vec<(Rim, f64)> = Vec::new();
    let mut others: Vec<EdgeId> = Vec::new();
    for l in brep.face_loops(face)? {
        for &c in &brep.loop_(l)?.coedges {
            let id = brep.coedge(c)?.edge;
            *uses.entry(id).or_default() += 1;
            let edge = brep.edge(id)?;
            match circle_about(&edge.curve, frame) {
                Some(at) => match round.iter_mut().find(|r| r.0.at.distance(at) <= tol) {
                    Some((rim, sweep)) => {
                        rim.edges.push(id);
                        *sweep += edge.t1 - edge.t0;
                    }
                    None => round.push((Rim { at, edges: vec![id], seam: None }, edge.t1 - edge.t0)),
                },
                None => others.push(id),
            }
        }
    }
    let seams = others.iter().all(|e| uses.get(e) == Some(&2));
    if !seams || round.len() != 2 || round.iter().any(|r| (r.1 - TAU).abs() > 1.0e-6) {
        return Ok(None);
    }
    for (rim, _) in &mut round {
        rim.seam = seam_at(brep, &others, &rim.edges)?;
    }
    round.sort_by(|a, b| (a.0.at.y, a.0.at.x).partial_cmp(&(b.0.at.y, b.0.at.x)).unwrap_or(std::cmp::Ordering::Equal));
    let mut rims = round.into_iter().map(|r| r.0);
    Ok(rims.next().zip(rims.next()).map(|(a, b)| [a, b]))
}

/// The vertex at which one of `others` meets one of `edges`.
fn seam_at(brep: &Brep, others: &[EdgeId], edges: &[EdgeId]) -> Result<Option<Point3>> {
    for &e in others {
        let e = brep.edge(e)?;
        for &r in edges {
            let r = brep.edge(r)?;
            if let Some(v) = [e.start, e.end].into_iter().find(|v| *v == r.start || *v == r.end) {
                return Ok(Some(brep.vertex(v)?.point));
            }
        }
    }
    Ok(None)
}

/// The radius and the height of a circle about the axis.
fn circle_about(curve: &Curve, frame: &Frame) -> Option<Vec2> {
    let Curve::Circle(c) = curve else { return None };
    let at = frame.to_local(c.frame.origin);
    let tol = Tolerance::DEFAULT;
    (at.x.hypot(at.y) <= tol.linear && c.frame.z.cross(frame.z).norm() * c.radius <= tol.linear).then_some(Vec2::new(c.radius, at.z))
}

/// The section of a face as a line in a half-plane through the axis, if it is one: its direction outwards and along the axis.
fn straight(surface: &Surface, frame: &Frame) -> Option<Vec2> {
    let tol = Tolerance::DEFAULT;
    let own = surface.frame()?;
    let along = own.z.dot(frame.z);
    if own.z.cross(frame.z).norm() > tol.angular.max(1.0e-9) {
        return None;
    }
    let at = frame.to_local(own.origin);
    let coaxial = at.x.hypot(at.y) <= tol.linear;
    match surface {
        Surface::Plane(_) => Some(Vec2::new(1.0, 0.0)),
        Surface::Cylinder(_) if coaxial => Some(Vec2::new(0.0, 1.0)),
        Surface::Cone(c) if coaxial => Some(Vec2::new(c.tan() * along.signum(), 1.0)),
        _ => None,
    }
}

impl Ring {
    /// The ring of `face` and of the narrow faces beside it that the groove runs through.
    pub fn around(brep: &Brep, face: FaceId, work: &Work, tol: &Tolerance) -> Result<Ring> {
        let frame = &work.frame;
        let own = rims(brep, face, frame)?.ok_or_else(|| refuse("the face does not go all the way round between two circles"))?;
        let mut uses: HashMap<EdgeId, Vec<FaceId>> = HashMap::new();
        for (e, coedges) in brep.edge_ids().zip(brep.edge_uses()) {
            for c in coedges {
                uses.entry(e).or_default().extend(brep.loop_(brep.coedge(c)?.owner)?.face);
            }
        }
        let side = work.side;
        // Counted from the axis on a shaft and towards it in a hole, so that the material is where it is less.
        let up = |r: f64| side * r;
        let root = up(work.root(own[0].at.y)).min(up(work.root(own[1].at.y)));
        let crest = up(own[0].at.x).max(up(own[1].at.x));
        let mut walks = Vec::new();
        for (i, rim) in own.into_iter().enumerate() {
            let mut at = rim;
            let mut last = face;
            let (mut faces, mut corners) = (Vec::new(), vec![at.at]);
            loop {
                let next = neighbour(&uses, &at.edges, last).ok_or_else(|| refuse("the end of the face is not on one other face"))?;
                let surface = &brep.face(next)?.surface;
                let line = straight(surface, frame);
                let beyond = if line.is_some() { rims(brep, next, frame)? } else { None };
                let other = beyond.and_then(|r| r.into_iter().find(|r| r.at.distance(at.at) > tol.linear));
                // On along the axis, neither below the root nor out of the reach of the groove.
                if let Some(other) = other
                    && up(other.at.x) > root - CHAMFER_BELOW_ROOT * work.depth
                    && up(other.at.x) < crest + LEAST_SHOULDER * work.thread.pitch
                    && (if i == 0 { at.at.y - other.at.y } else { other.at.y - at.at.y }) >= -tol.linear
                    && corners.len() < 64
                {
                    corners.push(other.at);
                    faces.push(next);
                    (at, last) = (other, next);
                    continue;
                }
                let inwards = goes_inwards(brep, next, &at, work)?;
                if inwards && line.is_none() {
                    return Err(refuse("the groove would run out through a round or another curved face"));
                }
                walks.push((faces, corners, (next, at, !inwards, line)));
                break;
            }
        }
        let (Some(high), Some(low)) = (walks.pop(), walks.pop()) else { return Err(refuse("the face has no two ends")) };
        let deepest = low.1.iter().chain(&high.1).map(|c| up(c.x)).fold(root, f64::min);
        let core = side * (deepest - BELOW_ROOT * work.depth);
        if core <= tol.linear {
            return Err(BrepError::invalid("the groove reaches the axis"));
        }
        let stop = |(face, rim, shoulder, line): (FaceId, Rim, bool, Option<Vec2>)| -> Result<Stop> {
            let corner = rim.at;
            let core = match line {
                Some(d) if !shoulder => {
                    if d.x.abs() < 1.0e-6 {
                        return Err(refuse("the face goes on past its end"));
                    }
                    corner + d * ((core - corner.x) / d.x)
                }
                _ => Vec2::new(core, corner.y),
            };
            let square = line.is_some_and(|d| d.y == 0.0);
            let mut others = Vec::new();
            for l in brep.face_loops(face)? {
                for &c in &brep.loop_(l)?.coedges {
                    others.push(brep.coedge(c)?.edge);
                }
            }
            others.retain(|e| !rim.edges.contains(e));
            let seam = seam_at(brep, &others, &rim.edges)?;
            Ok(Stop { face, edges: rim.edges, shoulder, core, square, seam })
        };
        let mut faces: Vec<FaceId> = low.0.into_iter().rev().collect();
        faces.push(face);
        faces.extend(high.0);
        let mut corners: Vec<Vec2> = low.1.into_iter().rev().collect();
        corners.extend(high.1);
        Ok(Ring { faces, corners, stops: [stop(low.2)?, stop(high.2)?], core })
    }

    /// The direction from the axis in which the faces that stay have their seams, if they have any.
    pub fn seam(&self) -> Option<Point3> {
        self.stops.iter().find_map(|s| s.seam)
    }

    /// The section of the ring.
    pub fn outline(&self) -> Vec<Vec2> {
        let mut out = vec![self.stops[0].core];
        out.extend(&self.corners);
        out.push(self.stops[1].core);
        out
    }

    /// The lowest and the highest of its circles.
    pub fn heights(&self) -> (f64, f64) {
        let ends = self.corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, c| (m.0.min(c.y), m.1.max(c.y)));
        (ends.0, ends.1)
    }

    fn end(&self, i: usize) -> Vec2 {
        let corner = if i == 0 { self.corners.first() } else { self.corners.last() };
        corner.copied().unwrap_or(Vec2::ZERO)
    }

    /// For each shoulder a section of what is beyond it, with a face at the corner that stands for the one that is there.
    pub fn beyond_shoulders(&self, work: &Work) -> Vec<Vec<Vec2>> {
        let mut out = Vec::new();
        for (i, stop) in self.stops.iter().enumerate().filter(|s| s.1.shoulder) {
            let corner = self.end(i);
            let away = if i == 0 { -1.0 } else { 1.0 } * work.depth;
            let outer = corner.x + work.side * work.depth;
            let mut section = vec![Vec2::new(self.core, corner.y), Vec2::new(self.core, corner.y + away), Vec2::new(outer, corner.y + away)];
            section.push(if stop.square { Vec2::new(outer, corner.y) } else { corner });
            out.push(section);
        }
        out
    }
}

/// The one other face at all of these edges.
fn neighbour(uses: &HashMap<EdgeId, Vec<FaceId>>, edges: &[EdgeId], face: FaceId) -> Option<FaceId> {
    let mut found = None;
    for e in edges {
        let other = uses.get(e)?.iter().copied().find(|&f| f != face)?;
        if found.is_some_and(|f| f != other) {
            return None;
        }
        found = Some(other);
    }
    found
}

/// Whether a face goes from a circle to where the material of the ring is, and not to where the groove comes from.
fn goes_inwards(brep: &Brep, face: FaceId, rim: &Rim, work: &Work) -> Result<bool> {
    let f = brep.face(face)?;
    if let Surface::Plane(_) = f.surface {
        // Within the circle when that is the outer boundary.
        let outer = brep.loop_(f.outer)?.coedges.iter().any(|&c| brep.coedge(c).is_ok_and(|c| rim.edges.contains(&c.edge)));
        return Ok(outer == (work.side > 0.0));
    }
    let mut farthest = (0.0, 0.0);
    for l in brep.face_loops(face)? {
        for &c in &brep.loop_(l)?.coedges {
            let e = brep.edge(brep.coedge(c)?.edge)?;
            for t in [e.t0, 0.5 * (e.t0 + e.t1)] {
                let p = work.frame.to_local(e.curve.point(t));
                let at = Vec2::new(p.x.hypot(p.y), p.z);
                if at.distance(rim.at) > farthest.0 {
                    farthest = (at.distance(rim.at), work.side * (at.x - rim.at.x));
                }
            }
        }
    }
    Ok(farthest.1 < 0.0)
}

/// Bends the flat ring round the axis into a copy of the solid.
struct Graft<'a> {
    part: &'a Brep,
    out: Brep,
    copier: Copier<'a>,
    flat: &'a Flat,
    frame: Frame,
    /// Where the vertices of the ring went, and its edges with whether they run the other way.
    bent: HashMap<VertexId, VertexId>,
    bent_edges: HashMap<EdgeId, (EdgeId, bool)>,
}

/// What a face of the flat ring is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The cut round the core, the two ends of the turn, and what is beyond a shoulder.
    Nothing,
    /// A part of the face at this stop.
    Stop(usize),
    New,
}

pub(super) fn graft(part: &Brep, frame: &Frame, ring: &Ring, flat: &Flat, tol: &Tolerance) -> Result<Brep> {
    let mut g = Graft { part, out: Brep::new(), copier: Copier::new(part), flat, frame: *frame, bent: HashMap::new(), bent_edges: HashMap::new() };
    let turn = TAU * flat.scale;
    // Seams of the faces that stay begin where the turn does.
    for stop in &ring.stops {
        if let Some(p) = stop.seam {
            let q = frame.to_local(p);
            if q.y.abs() > tol.linear || q.x < 0.0 {
                return Err(refuse("the faces at its two ends have their seams at different angles"));
            }
        }
    }
    let mut roles = Vec::new();
    for f in flat.solid.face_ids() {
        roles.push((f, role(&flat.solid, f, ring, turn, tol)?));
    }
    // The vertices of the solid at which seams reach the ring.
    let mut kept: Vec<VertexId> = Vec::new();
    for stop in &ring.stops {
        for &e in &stop.edges {
            let e = part.edge(e)?;
            for v in [e.start, e.end] {
                if stop.seam.is_some_and(|p| part.vertex(v).is_ok_and(|v| v.point == p)) && !kept.contains(&v) {
                    kept.push(v);
                }
            }
        }
    }
    let mut needed: HashSet<VertexId> = HashSet::new();
    for (f, _) in roles.iter().filter(|r| r.1 == Role::New) {
        for l in flat.solid.face_loops(*f)? {
            for &c in &flat.solid.loop_(l)?.coedges {
                needed.insert(flat.solid.coedge_start(c)?);
            }
        }
    }
    g.bend_vertices(&needed, &kept, turn, tol)?;
    // The boundary of each face that stays, where the ring was.
    let mut ends: [Vec<(EdgeId, bool)>; 2] = [Vec::new(), Vec::new()];
    for (i, end) in ends.iter_mut().enumerate() {
        let mut at = roles.iter().filter(|r| r.1 == Role::Stop(i)).map(|r| r.0);
        let (Some(f), None) = (at.next(), at.next()) else { return Err(refuse("its groove cuts the face at its end in pieces")) };
        *end = g.border(f, ring, i, turn, tol)?;
    }
    let mut new = Vec::new();
    for (f, _) in roles.iter().filter(|r| r.1 == Role::New) {
        new.push(g.bend_face(*f)?);
    }
    g.finish(ring, &ends, new)
}

fn corners(brep: &Brep, f: FaceId) -> Result<Vec<Vec3>> {
    let mut out = Vec::new();
    for l in brep.face_loops(f)? {
        for &c in &brep.loop_(l)?.coedges {
            out.push(brep.vertex(brep.coedge_start(c)?)?.point);
        }
    }
    Ok(out)
}

/// The outward normal of a flat face and its distance from the origin.
fn flat_plane(brep: &Brep, f: FaceId) -> Result<(Vec3, f64)> {
    let face = brep.face(f)?;
    let Surface::Plane(p) = &face.surface else { return Err(BrepError::topology("a face of the flat ring is not flat")) };
    let n = if face.same_sense { p.frame.z } else { -p.frame.z };
    Ok((n, n.dot(p.frame.origin)))
}

fn role(brep: &Brep, f: FaceId, ring: &Ring, turn: f64, tol: &Tolerance) -> Result<Role> {
    let points = corners(brep, f)?;
    let (normal, _) = flat_plane(brep, f)?;
    let near = |a: f64, b: f64| (a - b).abs() <= 2.0 * tol.linear;
    let all = |on: &dyn Fn(&Vec3) -> bool| points.iter().all(on);
    if all(&|p| near(p.x, ring.core)) || all(&|p| near(p.y, 0.0)) || all(&|p| near(p.y, turn)) {
        return Ok(Role::Nothing);
    }
    for (i, stop) in ring.stops.iter().enumerate() {
        let corner = ring.end(i);
        let away = if i == 0 { -1.0 } else { 1.0 };
        let past = points.iter().any(|p| away * (p.z - corner.y) > 2.0 * tol.linear);
        // The line of the face at the stop, and the side the material is not on.
        let on = |p: &Vec3, towards: Vec2| {
            let d = towards - corner;
            (Vec2::new(p.x, p.z) - corner).cross(d).abs() <= 2.0 * tol.linear * d.norm()
        };
        if !stop.shoulder {
            if all(&|p| on(p, stop.core)) && normal.z * away > 0.0 {
                return Ok(Role::Stop(i));
            }
        } else if stop.square {
            if all(&|p| near(p.z, corner.y)) {
                return Ok(Role::Stop(i));
            }
            if past {
                return Ok(Role::Nothing);
            }
        } else if past {
            let outer = points
                .iter()
                .map(|p| p.x - corner.x)
                .fold(0.0, |a: f64, b| if b.abs() > a.abs() && (b > 0.0) == (corner.x > ring.core) { b } else { a });
            let steep = Vec2::new(corner.x + outer, corner.y + away * outer.abs());
            return Ok(if outer.abs() > tol.linear && all(&|p| on(p, steep)) { Role::Stop(i) } else { Role::Nothing });
        }
    }
    Ok(Role::New)
}

impl Graft<'_> {
    /// The place of a point of the flat ring: distance from the axis, angle and height.
    fn unrolled(&self, v: VertexId) -> Result<(f64, f64, f64)> {
        let p = self.flat.solid.vertex(v)?.point;
        Ok((p.x, p.y / self.flat.scale, p.z))
    }

    fn place(&self, (r, angle, z): (f64, f64, f64)) -> Point3 {
        let (s, c) = angle.sin_cos();
        self.frame.to_world(Vec3::new(r * c, r * s, z))
    }

    fn bend_vertices(&mut self, needed: &HashSet<VertexId>, kept: &[VertexId], turn: f64, tol: &Tolerance) -> Result<()> {
        let mut begins: Vec<(Vec3, VertexId)> = Vec::new();
        let mut old: Vec<(Point3, VertexId)> = Vec::new();
        for &v in kept {
            old.push((self.part.vertex(v)?.point, self.copier.vertex(&mut self.out, v)?));
        }
        let flat = &self.flat.solid;
        let ends = |v: &VertexId| flat.vertex(*v).is_ok_and(|v| (v.point.y - turn).abs() <= 2.0 * tol.linear);
        let (late, early): (Vec<VertexId>, Vec<VertexId>) = flat.vertex_ids().filter(|v| needed.contains(v)).partition(ends);
        for v in early {
            let at = flat.vertex(v)?.point;
            let p = self.place(self.unrolled(v)?);
            let id = match old.iter().find(|o| o.0.distance(p) <= 4.0 * tol.linear) {
                Some(o) => o.1,
                None => self.out.add_vertex(p)?,
            };
            self.bent.insert(v, id);
            if at.y.abs() <= 2.0 * tol.linear {
                begins.push((at, id));
            }
        }
        // Where the turn ends it is where it began.
        for v in late {
            let at = flat.vertex(v)?.point;
            let same = begins.iter().find(|b| b.0.distance(Vec3::new(at.x, b.0.y, at.z)) <= 4.0 * tol.linear);
            let id = same.ok_or_else(|| BrepError::topology("the two ends of a turn of the thread do not match"))?.1;
            self.bent.insert(v, id);
        }
        Ok(())
    }

    /// The edge that an edge of the flat ring becomes, and whether it runs the other way.
    fn bend_edge(&mut self, e: EdgeId) -> Result<(EdgeId, bool)> {
        if let Some(&done) = self.bent_edges.get(&e) {
            return Ok(done);
        }
        let edge = self.flat.solid.edge(e)?;
        let (a, b) = (self.unrolled(edge.start)?, self.unrolled(edge.end)?);
        let get = |v: VertexId| self.bent.get(&v).copied().ok_or_else(|| BrepError::topology("a vertex of the thread went missing"));
        let (from, to) = (get(edge.start)?, get(edge.end)?);
        let tiny = 1.0e-9;
        let done = if (a.1 - b.1).abs() * self.flat.scale <= Tolerance::DEFAULT.linear && (a.0 - b.0).hypot(a.2 - b.2) > (a.1 - b.1).abs() {
            // Straight, and perhaps on the half-plane where the turn begins and ends.
            let twin = self.bent_edges.values().find_map(|&(id, _)| {
                let e = self.out.edge(id).ok()?;
                let same = matches!(e.curve, Curve::Line(_)) && ((e.start, e.end) == (from, to) || (e.start, e.end) == (to, from));
                same.then_some((id, e.start != from))
            });
            match twin {
                Some(t) => t,
                None => {
                    let (p, q) = (self.out.vertex(from)?.point, self.out.vertex(to)?.point);
                    let (line, length) = Line::through(p, q)?;
                    (self.out.add_edge(Curve::Line(line), 0.0, length, from, to)?, false)
                }
            }
        } else {
            let turned = b.1 < a.1;
            let ((a, from), (b, to)) = if turned { ((b, to), (a, from)) } else { ((a, from), (b, to)) };
            let curve = if (a.0 - b.0).abs() <= tiny && (a.2 - b.2).abs() <= tiny {
                Curve::Circle(Circle::new(Frame { origin: self.frame.origin + self.frame.z * a.2, ..self.frame }, a.0)?)
            } else {
                let (widening, rise) = ((b.0 - a.0) / (b.1 - a.1), (b.2 - a.2) / (b.1 - a.1));
                Curve::Spiral(Box::new(Spiral::new(self.frame, a.0 - widening * a.1, widening, a.2 - rise * a.1, rise)?))
            };
            (self.out.add_edge(curve, a.1, b.1, from, to)?, turned)
        };
        self.bent_edges.insert(e, done);
        Ok(done)
    }

    fn bend_loop(&mut self, l: LoopId) -> Result<LoopId> {
        let mut uses = Vec::new();
        for &c in &self.flat.solid.loop_(l)?.coedges {
            let c = *self.flat.solid.coedge(c)?;
            let (edge, turned) = self.bend_edge(c.edge)?;
            uses.push((edge, c.reversed != turned));
        }
        self.out.add_loop(&uses)
    }

    fn bend_face(&mut self, f: FaceId) -> Result<FaceId> {
        let (n, d) = flat_plane(&self.flat.solid, f)?;
        let frame = self.frame;
        // `n.x · radius + turning · angle + n.z · height = d`.
        let turning = n.y * self.flat.scale;
        let (surface, same_sense) = if n.y.abs() <= FLAT {
            if n.x.abs() <= FLAT {
                let at = frame.origin + frame.z * (d / n.z);
                (Surface::Plane(Plane::new(Frame::new(at, frame.z * n.z.signum(), Some(frame.x))?)?), true)
            } else if n.z.abs() <= FLAT {
                (Surface::Cylinder(Cylinder::new(frame, d / n.x)?), n.x > 0.0)
            } else {
                let widens = -n.z / n.x;
                let apex = Frame::new(frame.origin + frame.z * (d / n.z), frame.z * widens.signum(), Some(frame.x))?;
                (Surface::Cone(Cone::new(apex, widens.abs().atan())?), n.x > 0.0)
            }
        } else {
            let h2 = n.x * n.x + n.z * n.z;
            if h2.sqrt() <= FLAT {
                let turned = frame.rotated_about_z(d / turning);
                (Surface::Plane(Plane::new(Frame::new(frame.origin, turned.y * n.y.signum(), Some(turned.x))?)?), true)
            } else {
                // The natural normal of a helicoid with this line is the outward one.
                let (at, by) = (d / h2, -turning / h2);
                let line = Vec2::new(-n.z, n.x);
                (Surface::Helicoid(Box::new(Helicoid::new(frame, n.x * at, n.x * by, n.z * at, n.z * by, line)?)), true)
            }
        };
        let face = self.flat.solid.face(f)?;
        let outer = self.bend_loop(face.outer)?;
        let inner = face.inner.iter().map(|&l| self.bend_loop(l)).collect::<Result<Vec<_>>>()?;
        self.out.add_face(surface, same_sense, outer, &inner)
    }

    /// The edges where a face that stays now ends, all round, from where the turn begins.
    fn border(&mut self, f: FaceId, ring: &Ring, i: usize, turn: f64, tol: &Tolerance) -> Result<Vec<(EdgeId, bool)>> {
        let flat = &self.flat.solid;
        let face = flat.face(f)?;
        if !face.inner.is_empty() {
            return Err(refuse("its groove cuts a hole into the face at its end"));
        }
        let coedges = flat.loop_(face.outer)?.coedges.clone();
        let corner = ring.end(i);
        let shoulder = ring.stops[i].shoulder;
        let near = |a: f64, b: f64| (a - b).abs() <= 2.0 * tol.linear;
        let mut real = Vec::new();
        for &c in &coedges {
            let (p, q) = (flat.vertex(flat.coedge_start(c)?)?.point, flat.vertex(flat.coedge_end(c)?)?.point);
            let both = |on: &dyn Fn(Vec3) -> bool| on(p) && on(q);
            // Out beyond the corner of a shoulder nothing is real, and neither is the core.
            let out = |v: Vec3| if shoulder { (v.x - corner.x) * (corner.x - ring.core).signum() > 2.0 * tol.linear } else { near(v.x, ring.core) };
            real.push(!(both(&|v| near(v.y, 0.0)) || both(&|v| near(v.y, turn)) || both(&out)));
        }
        let n = coedges.len();
        let first = (0..n).find(|&k| real[k] && !real[(k + n - 1) % n]).ok_or_else(|| BrepError::topology("the end of a thread has no boundary"))?;
        let run: Vec<usize> = (0..n).map(|k| (first + k) % n).take_while(|&k| real[k]).collect();
        if run.len() != real.iter().filter(|r| **r).count() {
            return Err(refuse("its groove cuts the face at its end in pieces"));
        }
        let mut out = Vec::new();
        for k in run {
            let c = *self.flat.solid.coedge(coedges[k])?;
            let (edge, turned) = self.bend_edge(c.edge)?;
            out.push((edge, c.reversed != turned));
        }
        Ok(out)
    }

    /// The solid with the faces of the ring left out and the bent ones in.
    fn finish(self, ring: &Ring, ends: &[Vec<(EdgeId, bool)>; 2], new: Vec<FaceId>) -> Result<Brep> {
        let Graft { mut out, copier, .. } = self;
        let stop = |f: FaceId, e: EdgeId| ring.stops.iter().position(|s| s.face == f && s.edges.contains(&e));
        copier.finish(&mut out, &ring.faces, new, &stop, &|i, _| Ok(ends[i].clone()))?;
        Ok(out)
    }
}
