// SPDX-License-Identifier: MIT OR Apache-2.0
//! Threads in the operands of a boolean, which the rest of it does not know: put aside before and put back after.
//!
//! A zone is a set of faces around a thread: those on helicoids, those with a spiral edge, and those among them. When it is bordered by
//! one circle or two, a cone with the same border can stand in for it: it goes to an apex, or from one circle to the other. The two are
//! surfaces with one border within one box, so a point out of that box is inside the solid with the thread exactly if it is inside the one
//! with the stand-in: whatever a ray crosses on one closed surface made of the two it crosses an even number of times. The other operand
//! is wholly out of the box, or the operation is refused. So the operation is the same for the two solids, and the thread
//! goes back between the same circles, where the stand-in has to be found again whole.

use super::BooleanOp;
use super::scene::{Bounds, extent};
use crate::copier::Copier;
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec3};
use crate::surface::{Cone, Cylinder, Surface};
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, FaceId, VertexId};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// How far the other operand has to be from the zone, in tolerances.
const APART: f64 = 10.0;

/// The operands with stand-ins for their threads.
pub(super) struct Aside<'a> {
    operands: [Operand<'a>; 2],
    tol: f64,
}

struct Operand<'a> {
    whole: &'a Brep,
    /// The operand with the stand-ins, if it has threads.
    plain: Option<Brep>,
    zones: Vec<Zone>,
}

/// The faces around a thread.
struct Zone {
    faces: Vec<FaceId>,
    rings: Vec<Ring>,
    bounds: Bounds,
    /// A point on the stand-in away from its border.
    probe: Point3,
}

/// A whole circle at the border of a zone.
struct Ring {
    circle: Circle,
    /// Its edges in the order in which the zone uses them, and whether it does backwards.
    sides: Vec<(EdgeId, bool)>,
}

fn refuse(why: &str) -> BrepError {
    BrepError::unsupported(format!("a boolean of a part with a thread {why}"))
}

fn has_thread(brep: &Brep) -> Result<bool> {
    for f in brep.face_ids() {
        if matches!(brep.face(f)?.surface, Surface::Helicoid(_)) {
            return Ok(true);
        }
    }
    Ok(false)
}

impl<'a> Aside<'a> {
    /// The operands without their threads, or nothing when they have none.
    pub fn of(a: &'a Brep, b: &'a Brep, tol: &Tolerance) -> Result<Option<Aside<'a>>> {
        if !has_thread(a)? && !has_thread(b)? {
            return Ok(None);
        }
        let operands = [Operand::read(a, tol)?, Operand::read(b, tol)?];
        let mut boxes = Vec::new();
        for (o, what) in operands.iter().zip(["the first operand", "the second operand"]) {
            let plain = extent(o.plain.as_ref().unwrap_or(o.whole), what, tol)?;
            boxes.push(o.zones.iter().fold(plain, |b, z| b.join(&z.bounds)));
        }
        for (o, other) in operands.iter().zip(boxes.iter().rev()) {
            if o.zones.iter().any(|z| z.bounds.near(other, APART * tol.linear)) {
                return Err(refuse("that is not clear of the other part"));
            }
        }
        Ok(Some(Aside { operands, tol: tol.linear }))
    }

    pub fn first(&self) -> &Brep {
        self.operands[0].plain.as_ref().unwrap_or(self.operands[0].whole)
    }

    pub fn second(&self) -> &Brep {
        self.operands[1].plain.as_ref().unwrap_or(self.operands[1].whole)
    }

    /// The result with the threads that are left in it.
    pub fn put_back(&self, mut out: Brep, op: BooleanOp) -> Result<Brep> {
        // The zones are out of the other operand.
        for (o, stays) in self.operands.iter().zip([op.keeps(true, false), op.keeps(false, true)]) {
            for zone in &o.zones {
                match (zone.stand_in(&out, self.tol)?, stays) {
                    (Some(face), true) => out = zone.back(o.whole, &out, face, self.tol)?,
                    (None, false) => {}
                    _ => return Err(refuse("that did not come out of it whole")),
                }
            }
        }
        Ok(out)
    }
}

impl<'a> Operand<'a> {
    fn read(whole: &'a Brep, tol: &Tolerance) -> Result<Operand<'a>> {
        if !has_thread(whole)? {
            return Ok(Operand { whole, plain: None, zones: Vec::new() });
        }
        if !whole.is_marked_valid(tol) {
            let report = whole.validate(tol);
            if !report.is_valid() {
                return Err(BrepError::invalid(format!("an operand with a thread is not a valid solid:\n{report}")));
            }
        }
        let sides = sides(whole)?;
        let mut zones = Vec::new();
        for faces in components(whole, &sides)? {
            zones.push(Zone::new(whole, faces, &sides, tol)?);
        }
        let mut part = None;
        // One zone after the other, each found again in the copy by its place among the faces that are left.
        for zone in &zones {
            let from: &Brep = part.as_ref().unwrap_or(whole);
            let faces = match &part {
                None => zone.faces.clone(),
                Some(p) => {
                    let sides = self::sides(p)?;
                    let same = |z: &Zone| z.bounds.middle().distance(zone.bounds.middle()) <= tol.linear;
                    let mut found = Vec::new();
                    for faces in components(p, &sides)? {
                        let z = Zone::new(p, faces, &sides, tol)?;
                        if same(&z) {
                            found = z.faces;
                        }
                    }
                    found
                }
            };
            let sides = self::sides(from)?;
            let here = Zone::new(from, faces, &sides, tol)?;
            part = Some(here.without(from)?);
        }
        Ok(Operand { whole, plain: part, zones })
    }
}

/// The two faces at every edge, with whether they use it backwards.
fn sides(brep: &Brep) -> Result<HashMap<EdgeId, Vec<(FaceId, bool)>>> {
    let mut out: HashMap<EdgeId, Vec<(FaceId, bool)>> = HashMap::new();
    for (e, uses) in brep.edge_ids().zip(brep.edge_uses()) {
        for c in uses {
            let c = brep.coedge(c)?;
            if let Some(f) = brep.loop_(c.owner)?.face {
                out.entry(e).or_default().push((f, c.reversed));
            }
        }
    }
    Ok(out)
}

/// The zones of a solid.
fn components(brep: &Brep, sides: &HashMap<EdgeId, Vec<(FaceId, bool)>>) -> Result<Vec<Vec<FaceId>>> {
    let mut beside: HashMap<FaceId, Vec<FaceId>> = HashMap::new();
    let mut zone: HashSet<FaceId> = HashSet::new();
    for e in brep.edge_ids() {
        let faces: Vec<FaceId> = sides.get(&e).into_iter().flatten().map(|s| s.0).collect();
        for &f in &faces {
            beside.entry(f).or_default().extend(faces.iter().filter(|&&g| g != f));
        }
        if matches!(brep.edge(e)?.curve, Curve::Spiral(_)) {
            zone.extend(faces);
        }
    }
    for f in brep.face_ids() {
        // The square end of a groove has no spiral edge, but nothing else beside it either.
        let mut square = matches!(brep.face(f)?.surface, Surface::Plane(_)) && beside.get(&f).is_some_and(|b| b.iter().all(|g| zone.contains(g)));
        for l in brep.face_loops(f)? {
            for &c in &brep.loop_(l)?.coedges {
                square &= matches!(brep.edge(brep.coedge(c)?.edge)?.curve, Curve::Line(_));
            }
        }
        if square || matches!(brep.face(f)?.surface, Surface::Helicoid(_)) {
            zone.insert(f);
        }
    }
    let mut out = Vec::new();
    for f in brep.face_ids() {
        if !zone.remove(&f) {
            continue;
        }
        let mut list = vec![f];
        let mut k = 0;
        while let Some(&g) = list.get(k) {
            list.extend(beside.get(&g).into_iter().flatten().filter(|h| zone.remove(h)));
            k += 1;
        }
        out.push(list);
    }
    Ok(out)
}

impl Zone {
    fn new(brep: &Brep, faces: Vec<FaceId>, sides: &HashMap<EdgeId, Vec<(FaceId, bool)>>, tol: &Tolerance) -> Result<Zone> {
        let within: HashSet<FaceId> = faces.iter().copied().collect();
        let mut axis = None;
        for &f in &faces {
            if let Surface::Helicoid(h) = &brep.face(f)?.surface {
                axis = Some(h.frame);
            }
        }
        let axis = axis.ok_or_else(|| BrepError::topology("a spiral edge without a thread"))?;
        let mut border = Vec::new();
        let (mut radius, mut low, mut high) = (0.0f64, f64::INFINITY, f64::NEG_INFINITY);
        for e in brep.edge_ids() {
            let Some(uses) = sides.get(&e) else { continue };
            let inside: Vec<bool> = uses.iter().filter(|u| within.contains(&u.0)).map(|u| u.1).collect();
            if inside.is_empty() {
                continue;
            }
            let edge = brep.edge(e)?;
            // Every face of the zone is a plane, a cylinder or a cone about the axis or a helicoid, on which the farthest and the
            // highest point is on the border.
            let (mut lowest, mut highest, mut farthest) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
            let mut take = |p: Point3, out: f64, up: f64| {
                let p = axis.to_local(p);
                (lowest, highest, farthest) = (lowest.min(p.z - up), highest.max(p.z + up), farthest.max(p.x.hypot(p.y) + out));
            };
            match &edge.curve {
                Curve::Spiral(s) => {
                    let wide = s.widest(edge.t0, edge.t1);
                    for t in [edge.t0, edge.t1] {
                        take(s.frame.origin + s.frame.z * (s.height + s.rise * t), wide, 0.0);
                    }
                }
                Curve::Circle(c) => take(c.frame.origin, c.radius, c.radius * c.frame.z.cross(axis.z).norm()),
                Curve::Line(_) => [edge.t0, edge.t1].into_iter().for_each(|t| take(edge.curve.point(t), 0.0, 0.0)),
                _ => return Err(refuse("whose groove cuts a face with a curved border")),
            }
            (low, high, radius) = (low.min(lowest), high.max(highest), radius.max(farthest));
            if let [backwards] = inside[..] {
                border.push((e, backwards));
            }
        }
        for &f in &faces {
            if !matches!(brep.face(f)?.surface, Surface::Plane(_) | Surface::Cylinder(_) | Surface::Cone(_) | Surface::Helicoid(_)) {
                return Err(refuse("that cuts a curved face"));
            }
        }
        let rings = rings(brep, border, tol)?;
        let (half, mid) = (0.5 * (high - low), axis.origin + axis.z * (0.5 * (high + low)));
        let reach = |a: f64| radius * (1.0 - a * a).max(0.0).sqrt() + half * a.abs();
        let reach = Vec3::new(reach(axis.z.x), reach(axis.z.y), reach(axis.z.z));
        let bounds = Bounds::of([mid - reach, mid + reach].into_iter());
        let probe = match &rings[..] {
            [one] => apex(one, mid).lerp(one.circle.frame.origin + one.circle.frame.x * one.circle.radius, 0.5),
            [one, other] => {
                let (a, b) = (&one.circle.frame, &other.circle.frame);
                if a.z.cross(b.z).norm() > 1.0e-9 || a.z.cross(b.origin - a.origin).norm() > tol.linear {
                    return Err(refuse("that ends in two circles about different axes"));
                }
                let x = one.circle.frame.x;
                (one.circle.frame.origin + x * one.circle.radius).lerp(other.circle.frame.origin + x * other.circle.radius, 0.5)
            }
            _ => return Err(refuse("that goes on over the ends of the part or into more than two faces beside it")),
        };
        Ok(Zone { faces, rings, bounds, probe })
    }

    /// The solid with a cone in place of the zone.
    fn without(&self, whole: &Brep) -> Result<Brep> {
        let mut out = Brep::new();
        let mut copier = Copier::new(whole);
        let mut ends = Vec::new();
        for ring in &self.rings {
            let mut uses = Vec::new();
            for &(e, backwards) in &ring.sides {
                uses.extend(copier.sides(&mut out, e, backwards)?);
            }
            ends.push(uses);
        }
        // Where the seam starts on each circle, and the straight line of the face there.
        let first = |k: usize, i: usize| -> Result<(Point3, VertexId)> {
            let (e, backwards) = self.rings[k].sides[i];
            let e = whole.edge(e)?;
            let v = if backwards { e.end } else { e.start };
            Ok((whole.vertex(v)?.point, v))
        };
        let on = &self.rings[0].circle;
        let axis = on.frame.z;
        let (mut from, mut turn) = (first(0, 0)?, 0);
        let (to, end);
        match self.rings.get(1) {
            None => {
                to = apex(&self.rings[0], self.bounds.middle());
                end = out.add_vertex(to)?;
            }
            Some(other) => {
                let out_of = |p: Point3| (p - on.frame.origin - axis * axis.dot(p - on.frame.origin)).normalized();
                let mut found = None;
                for i in 0..self.rings[0].sides.len() {
                    for j in 0..other.sides.len() {
                        let (p, q) = (first(0, i)?, first(1, j)?);
                        if let (Some(a), Some(b)) = (out_of(p.0), out_of(q.0))
                            && a.distance(b) <= 1.0e-9
                        {
                            found = found.or(Some((p, i, q, j)));
                        }
                    }
                }
                let (p, i, q, j) = found.ok_or_else(|| refuse("that ends in two circles which begin at different angles"))?;
                (from, turn) = (p, i);
                to = q.0;
                end = copier.vertex(&mut out, q.1)?;
                ends[1].rotate_left(j);
            }
        }
        ends[0].rotate_left(turn);
        let begin = copier.vertex(&mut out, from.1)?;
        let (line, length) = Line::through(from.0, to)?;
        let seam = out.add_edge(Curve::Line(line), 0.0, length, begin, end)?;
        let mut uses = ends[0].clone();
        uses.push((seam, false));
        uses.extend(ends.get(1).into_iter().flatten());
        uses.push((seam, true));
        // Which side is out: the face is on the left of its border.
        let (e, backwards) = self.rings[0].sides[turn];
        let edge = whole.edge(e)?;
        let along = edge.curve.derivatives(if backwards { edge.t1 } else { edge.t0 }, 1).get(1).copied().unwrap_or(Vec3::ZERO)
            * if backwards { -1.0 } else { 1.0 };
        let outward = along.cross(to - from.0);
        let foot = |p: Point3| on.frame.origin + axis * axis.dot(p - on.frame.origin);
        let (r0, r1) = (from.0.distance(foot(from.0)), to.distance(foot(to)));
        let rise = axis.dot(to - from.0);
        let surface = if (r1 - r0).abs() <= 1.0e-9 * r0 {
            Surface::Cylinder(Cylinder::new(on.frame, r0)?)
        } else if rise.abs() <= 1.0e-6 * r0 {
            return Err(refuse("that ends in two circles in one plane"));
        } else {
            let tan = (r1 - r0) / rise;
            let top = Frame::new(foot(from.0) - axis * (r0 / tan), axis * tan.signum(), Some(on.frame.x))?;
            Surface::Cone(Cone::new(top, tan.abs().atan())?)
        };
        let at = surface.closest_point(from.0.lerp(to, 0.5))?;
        let natural = surface.normal(at.uv.x, at.uv.y).ok_or_else(|| BrepError::topology("the middle of a cone without a normal"))?;
        let border = out.add_loop(&uses)?;
        let face = out.add_face(surface, natural.dot(outward) > 0.0, border, &[])?;
        copier.finish(&mut out, &self.faces, vec![face], &|_, _| None, &|_, _| Ok(Vec::new()))?;
        Ok(out)
    }

    /// The stand-in among the faces of a result.
    fn stand_in(&self, brep: &Brep, tol: f64) -> Result<Option<FaceId>> {
        let mut found = None;
        for f in brep.face_ids() {
            let face = brep.face(f)?;
            if !matches!(face.surface, Surface::Cone(_) | Surface::Cylinder(_)) || face.surface.closest_point(self.probe)?.distance > 2.0 * tol {
                continue;
            }
            let mut sweeps = vec![0.0; self.rings.len()];
            let mut others = Vec::new();
            for l in brep.face_loops(f)? {
                for &c in &brep.loop_(l)?.coedges {
                    let id = brep.coedge(c)?.edge;
                    let e = brep.edge(id)?;
                    match self.rings.iter().position(|r| r.holds(&e.curve, tol)) {
                        Some(i) => sweeps[i] += e.t1 - e.t0,
                        None => others.push(id),
                    }
                }
            }
            // A seam is there twice.
            let seams = others.iter().all(|e| others.iter().filter(|o| *o == e).count() == 2);
            if seams && sweeps.iter().all(|s| (s - TAU).abs() <= 1.0e-6) {
                if found.is_some() {
                    return Err(refuse("whose place is taken by two faces"));
                }
                found = Some(f);
            }
        }
        Ok(found)
    }

    /// `part` with the zone in place of `stand_in`.
    fn back(&self, whole: &Brep, part: &Brep, stand_in: FaceId, tol: f64) -> Result<Brep> {
        let mut out = Brep::new();
        let mut thread = Copier::new(whole);
        // The edges of the circles in the result and the vertices on them that others use.
        let mut number: HashMap<EdgeId, usize> = HashMap::new();
        let mut own: Vec<EdgeId> = Vec::new();
        for l in part.face_loops(stand_in)? {
            for &c in &part.loop_(l)?.coedges {
                let id = part.coedge(c)?.edge;
                own.push(id);
                let e = part.edge(id)?;
                if let Some(i) = self.rings.iter().position(|r| r.holds(&e.curve, tol)) {
                    number.insert(id, i);
                }
            }
        }
        let mut corners: Vec<(VertexId, usize)> = Vec::new();
        for id in part.edge_ids().filter(|e| !own.contains(e)) {
            let e = part.edge(id)?;
            for v in [e.start, e.end] {
                for (&r, &i) in &number {
                    let r = part.edge(r)?;
                    if (r.start == v || r.end == v) && !corners.contains(&(v, i)) {
                        corners.push((v, i));
                    }
                }
            }
        }
        // The border of the zone gets the ones it has not.
        for (i, ring) in self.rings.iter().enumerate() {
            for &(e, _) in &ring.sides {
                let edge = whole.edge(e)?;
                let ends = [whole.vertex(edge.start)?.point, whole.vertex(edge.end)?.point];
                let mut at = Vec::new();
                for &(v, _) in corners.iter().filter(|c| c.1 == i) {
                    let p = part.vertex(v)?.point;
                    let Curve::Circle(c) = &edge.curve else { continue };
                    let q = c.frame.to_local(p);
                    let t = edge.t0 + (q.y.atan2(q.x) - edge.t0).rem_euclid(TAU);
                    if t < edge.t1 && ends.iter().all(|e| e.distance(p) > 2.0 * tol) {
                        at.push(t);
                    }
                }
                at.sort_by(f64::total_cmp);
                thread.split(&mut out, e, &at)?;
            }
        }
        let mut faces = Vec::new();
        for &f in &self.faces {
            faces.push(thread.face(&mut out, f, &|_, _| None, &|_, _| Ok(Vec::new()))?);
        }
        // The border as the faces beside it use it: the other way round.
        let mut chains = Vec::new();
        for ring in &self.rings {
            let mut chain = Vec::new();
            for &(e, backwards) in ring.sides.iter().rev() {
                for (piece, backwards) in thread.sides(&mut out, e, !backwards)? {
                    let edge = out.edge(piece)?;
                    let start = if backwards { edge.end } else { edge.start };
                    chain.push(((piece, backwards), out.vertex(start)?.point, start));
                }
            }
            chains.push(chain);
        }
        let mut copier = Copier::new(part);
        for &(v, i) in &corners {
            let p = part.vertex(v)?.point;
            let same = chains[i].iter().find(|c| c.1.distance(p) <= 2.0 * tol);
            copier.identify(v, same.ok_or_else(|| refuse("whose border was cut"))?.2);
        }
        let run = |_: FaceId, e: EdgeId| number.get(&e).copied();
        let chain = |i: usize, [from, to]: [VertexId; 2]| -> Result<Vec<(EdgeId, bool)>> {
            let chain = &chains[i];
            let at = |v: VertexId| -> Result<Option<usize>> {
                let p = part.vertex(v)?.point;
                Ok(chain.iter().position(|c| c.1.distance(p) <= 2.0 * tol))
            };
            let n = chain.len();
            let (first, count) = match (at(from)?, at(to)?) {
                (Some(a), Some(b)) => (a, if a == b { n } else { (b + n - a) % n }),
                _ if from == to => (0, n),
                _ => return Err(refuse("whose border was cut")),
            };
            Ok((0..count).map(|k| chain[(first + k) % n].0).collect())
        };
        copier.finish(&mut out, &[stand_in], faces, &run, &chain)?;
        Ok(out)
    }
}

impl Ring {
    fn holds(&self, curve: &Curve, tol: f64) -> bool {
        let (Curve::Circle(c), own) = (curve, &self.circle) else { return false };
        c.frame.origin.distance(own.frame.origin) <= 2.0 * tol
            && (c.radius - own.radius).abs() <= 2.0 * tol
            && c.frame.z.cross(own.frame.z).norm() * own.radius <= 2.0 * tol
    }
}

/// The edges at the border of a zone as whole circles.
fn rings(brep: &Brep, mut border: Vec<(EdgeId, bool)>, tol: &Tolerance) -> Result<Vec<Ring>> {
    let ends = |&(e, backwards): &(EdgeId, bool)| -> Result<(VertexId, VertexId)> {
        let e = brep.edge(e)?;
        Ok(if backwards { (e.end, e.start) } else { (e.start, e.end) })
    };
    let mut out: Vec<Ring> = Vec::new();
    while let Some(first) = border.pop() {
        let Curve::Circle(circle) = &brep.edge(first.0)?.curve else { return Err(refuse("whose groove cuts a face with a border of its own")) };
        let mut ring = Ring { circle: *circle, sides: vec![first] };
        let (start, mut at) = ends(&first)?;
        let mut sweep = brep.edge(first.0)?.t1 - brep.edge(first.0)?.t0;
        while at != start {
            let mut next = None;
            for (k, side) in border.iter().enumerate() {
                if ends(side)?.0 == at && ring.holds(&brep.edge(side.0)?.curve, tol.linear) {
                    next = Some(k);
                }
            }
            let side = border.swap_remove(next.ok_or_else(|| refuse("that does not end in a whole circle"))?);
            sweep += brep.edge(side.0)?.t1 - brep.edge(side.0)?.t0;
            at = ends(&side)?.1;
            ring.sides.push(side);
        }
        if (sweep - TAU).abs() > 1.0e-6 {
            return Err(refuse("that does not end in a whole circle"));
        }
        out.push(ring);
    }
    Ok(out)
}

/// The apex of the cone that stands in for a zone with one circle at its border: on its side of the circle and within its box.
fn apex(ring: &Ring, middle: Point3) -> Point3 {
    let c = &ring.circle;
    let side = c.frame.z.dot(middle - c.frame.origin);
    c.frame.origin + c.frame.z * (side.signum() * side.abs().min(c.radius))
}
