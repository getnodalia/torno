// SPDX-License-Identifier: MIT OR Apache-2.0
//! Offset faces: faces of a solid moved along their normals, with the faces around them stretched or cut to meet them again.
//!
//! [`offset_faces`] moves the surface of every face it is given (a plane is shifted, a cylinder, cone, sphere or torus grows or
//! shrinks), and keeps the way the faces are joined:
//!
//! * an edge between faces that meet at an angle is where their moved surfaces meet, so corners stay sharp, at convex and
//!   at concave edges;
//! * an edge along which faces run on into each other, and a seam, moves along their common normal. Such faces have to move
//!   together;
//! * a vertex is where all of those meet;
//! * a round that shrinks to nothing (a ball of radius 1 moved in by 2) is left out, and the faces beside it meet in a sharp
//!   edge. The pieces of its chain, balls in corners included, go with it.
//!
//! Nothing else may change: when an edge would come to nothing, a hole would close or run into a side, or two parts of the boundary
//! would meet, the move is refused. That is checked on the result: every edge is held against every face, and every
//! curve in which the surfaces of two faces meet against both ([`crate::clash`]).
//!
//! Refused as unsupported: faces on splines and ruled surfaces that move, edges after the move that [`crate::intersect`] has no
//! closed form for, and corners at the apex of a cone where other faces end.

use crate::check::Report;
use crate::clash::{Piece, clash};
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::intersect::{SurfaceIntersection, intersect};
use crate::math::{Point3, Vec3};
use crate::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};
use crate::tessellate::tessellate_faces;
use crate::tol::{MAX_MODEL_EXTENT, Tolerance};
use crate::topology::{Brep, CoedgeId, Edge, EdgeId, FaceId, LoopId, VertexId};
use std::f64::consts::PI;

/// The largest distance between the unit normals of two faces that run on into each other.
const SMOOTH: f64 = 1.0e-6;
/// How far from the start of an edge its faces are looked at, as parts of it.
const LOOKS: [f64; 3] = [0.2, 0.5, 0.8];
/// Steps to the point where the surfaces at a vertex meet.
const STEPS: usize = 100;
/// Added to the normal equations, so that a vertex that may slide along a curve stays where it is.
const DAMPING: f64 = 1.0e-9;
/// How finely shells are drawn to tell which is inside which (mm).
pub(crate) const NEST_CHORDS: (f64, f64) = (1.0e-4, 1.0e-2);
/// How far a vertex may be from the curves and surfaces that meet there, in linear tolerances.
const SLACK: f64 = 0.5;

/// `brep` with each of the faces moved by a distance along its outward normal (mm; a negative one moves it into the material).
/// The ids are those of `brep`; all faces are moved at once. See the [module documentation](self) for what is refused.
pub fn offset_faces(brep: &Brep, moves: &[(FaceId, f64)], tol: &Tolerance) -> Result<Brep> {
    if moves.is_empty() {
        return Err(BrepError::invalid("an offset needs at least one face"));
    }
    let mut by = vec![0.0; brep.face_count()];
    for (i, &(face, distance)) in moves.iter().enumerate() {
        brep.face(face)?;
        if moves[..i].iter().any(|m| m.0 == face) {
            return Err(BrepError::invalid(format!("face {} is given twice", face.index())));
        }
        if !distance.is_finite() {
            return Err(BrepError::non_finite("offset distance"));
        }
        if distance.abs() > MAX_MODEL_EXTENT {
            return Err(BrepError::OutOfRange(format!("an offset of {distance} mm")));
        }
        if let Some(slot) = by.get_mut(face.index()) {
            *slot = distance;
        }
    }
    Ok(moved(brep, &by, tol)?.brep)
}

/// A solid with moved faces, and what became of its faces.
pub(crate) struct Moved {
    pub brep: Brep,
    /// By the old face; nothing for one that shrank away.
    pub faces: Vec<Option<FaceId>>,
}

fn too_far(what: impl std::fmt::Display) -> BrepError {
    BrepError::unsupported(format!("an offset or a wall thicker than the part allows: {what}"))
}

pub(crate) fn sound(brep: &Brep, tol: &Tolerance) -> Result<()> {
    if brep.is_marked_valid(tol) {
        return Ok(());
    }
    let report = brep.validate(tol);
    if report.is_valid() { Ok(()) } else { Err(BrepError::invalid(format!("the solid is not valid:\n{report}"))) }
}

/// Every face moved by its distance. The result is valid and does not meet itself.
pub(crate) fn moved(brep: &Brep, by: &[f64], tol: &Tolerance) -> Result<Moved> {
    sound(brep, tol)?;
    let out = Plan::new(brep, by, tol)?.build()?;
    let report: Report = out.brep.validate(tol);
    if !report.is_valid() {
        return Err(too_far(format!("its boundary would cross itself ({})", report.errors().next().map_or("", |f| f.message.as_str()))));
    }
    let faces: Vec<Piece> = out.brep.face_ids().map(|face| Piece { brep: &out.brep, face }).collect();
    let least = by.iter().map(|d| d.abs()).filter(|&d| d > 0.0).fold(f64::INFINITY, f64::min);
    clash(&faces, &[], least, tol)?;
    let chord = least.clamp(NEST_CHORDS.0, NEST_CHORDS.1);
    if nesting(brep, chord)? != nesting(&out.brep, chord)? {
        return Err(too_far("a void would leave the part or another void"));
    }
    let mut out = out;
    out.brep.mark_valid(tol);
    Ok(out)
}

/// For every two shells, whether the first goes round the second, once outwards or inwards. They do not meet, so any point of the second tells.
pub(crate) fn nesting(brep: &Brep, chord: f64) -> Result<Vec<i8>> {
    if brep.shell_count() < 2 {
        return Ok(Vec::new());
    }
    let mesh = tessellate_faces(brep, chord)?;
    let mut triangles: Vec<Vec<[Point3; 3]>> = vec![Vec::new(); brep.shell_count()];
    for (t, &f) in mesh.mesh.triangles.iter().zip(&mesh.triangle_face) {
        let corner = |i: u32| at(&mesh.mesh.vertices, i as usize);
        if let Some(list) = brep.face(f)?.shell.and_then(|s| triangles.get_mut(s.index())) {
            list.push([corner(t[0])?, corner(t[1])?, corner(t[2])?]);
        }
    }
    let mut out = Vec::new();
    for (i, round) in triangles.iter().enumerate() {
        for (j, other) in triangles.iter().enumerate() {
            // Seen from most of a shell that is a hair away from another, the triangles are on the same side as the faces.
            let points = other.iter().step_by((other.len() / 15).max(1)).map(|t| (t[0] + t[1] + t[2]) / 3.0);
            let mut votes: Vec<i8> = if i == j { Vec::new() } else { points.map(|p| turns(round, p)).collect() };
            votes.sort_unstable();
            out.push(votes.get(votes.len() / 2).copied().unwrap_or(0));
        }
    }
    Ok(out)
}

/// How often closed triangles go round a point: the sum of the solid angles they are seen under (van Oosterom and Strackee, 1983).
fn turns(triangles: &[[Point3; 3]], p: Point3) -> i8 {
    let angle = |t: &[Point3; 3]| {
        let [a, b, c] = t.map(|q| q - p);
        let (x, y, z) = (a.norm(), b.norm(), c.norm());
        2.0 * a.dot(b.cross(c)).atan2(x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y)
    };
    (triangles.iter().map(angle).sum::<f64>() / (4.0 * PI)).round() as i8
}

/// What becomes of an edge.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Fate {
    /// It stays, between surfaces that cross.
    Sharp,
    /// It stays, along a line where its faces are tangent or are one.
    Smooth,
    /// Beside a round that is left out: it becomes one with those on the other side of that, or they with it.
    Spring,
    /// It shrinks to a point with a round that is left out.
    Gone,
}

/// A surface or a curve that goes through a vertex.
enum Through<'a> {
    Surface(&'a Surface),
    Curve(&'a Curve),
}

struct Plan<'a> {
    brep: &'a Brep,
    by: &'a [f64],
    tol: &'a Tolerance,
    uses: Vec<Vec<CoedgeId>>,
    /// The moved surface of each face, or nothing when it shrinks away.
    surfaces: Vec<Option<Surface>>,
    fates: Vec<Fate>,
    /// The curves of the smooth edges, moved.
    lines: Vec<Option<Curve>>,
    /// The edges on the other side of a round that is left out, which a face beside it has instead of this one and those that run on
    /// from it, in the direction in which it went along them.
    instead: Vec<Option<Vec<(EdgeId, bool)>>>,
    /// The face that an edge beside such a round gets in place of the round.
    across: Vec<Option<FaceId>>,
    /// Which vertex stands for each.
    vertices: Vec<usize>,
}

impl<'a> Plan<'a> {
    fn new(brep: &'a Brep, by: &'a [f64], tol: &'a Tolerance) -> Result<Plan<'a>> {
        let surfaces = brep.face_ids().map(|f| moved_surface(brep, f, at(by, f.index())?, tol)).collect::<Result<Vec<_>>>()?;
        if surfaces.iter().all(Option::is_none) {
            return Err(too_far("nothing is left of it"));
        }
        let mut plan = Plan {
            brep,
            by,
            tol,
            uses: brep.edge_uses(),
            surfaces,
            fates: Vec::new(),
            lines: Vec::new(),
            instead: vec![None; brep.edge_count()],
            across: vec![None; brep.edge_count()],
            vertices: (0..brep.vertex_count()).collect(),
        };
        for e in brep.edge_ids() {
            let (fate, line) = plan.fate(e)?;
            plan.fates.push(fate);
            plan.lines.push(line);
        }
        plan.close_rounds()?;
        Ok(plan)
    }

    /// The faces to the two sides of an edge.
    fn sides(&self, e: EdgeId) -> Result<[(FaceId, CoedgeId); 2]> {
        let Some(&[a, b]) = self.uses.get(e.index()).map(Vec::as_slice) else {
            return Err(BrepError::topology(format!("edge {} is not shared by two faces", e.index())));
        };
        let face = |c: CoedgeId| -> Result<(FaceId, CoedgeId)> {
            let owner = self.brep.coedge(c)?.owner;
            Ok((self.brep.loop_(owner)?.face.ok_or_else(|| BrepError::topology("a loop without a face"))?, c))
        };
        Ok([face(a)?, face(b)?])
    }

    fn kept(&self, f: FaceId) -> Option<&Surface> {
        self.surfaces.get(f.index()).and_then(Option::as_ref)
    }

    fn by(&self, f: FaceId) -> Result<f64> {
        at(self.by, f.index())
    }

    /// The fate of an edge, as far as it can be told without the rounds that go; and its curve, moved, when it is smooth.
    fn fate(&self, id: EdgeId) -> Result<(Fate, Option<Curve>)> {
        let [(f, _), (g, _)] = self.sides(id)?;
        let e = self.brep.edge(id)?;
        let smooth = f == g || self.is_smooth(e, f, g)?;
        if smooth && self.by(f)? != self.by(g)? {
            return Err(BrepError::unsupported(format!(
                "face {} moves by another distance than face {}, which it runs on into at edge {}",
                f.index(),
                g.index(),
                id.index()
            )));
        }
        Ok(match (self.kept(f), self.kept(g)) {
            (None, None) => (Fate::Gone, None),
            (Some(_), Some(_)) if smooth => (Fate::Smooth, Some(self.along_normal(e, f)?)),
            (Some(_), Some(_)) => (Fate::Sharp, None),
            _ if smooth => (Fate::Spring, None),
            _ => (Fate::Gone, None),
        })
    }

    fn outward(&self, f: FaceId, p: Point3) -> Result<Vec3> {
        outward(self.brep, f, p)
    }

    fn is_smooth(&self, e: &Edge, f: FaceId, g: FaceId) -> Result<bool> {
        let mut tangent = 0;
        for s in LOOKS {
            let p = e.curve.point(e.t0 + (e.t1 - e.t0) * s);
            tangent += usize::from(self.outward(f, p)?.distance(self.outward(g, p)?) <= SMOOTH);
        }
        match tangent {
            0 => Ok(false),
            n if n == LOOKS.len() => Ok(true),
            _ => Err(BrepError::unsupported(format!("faces {} and {} are tangent at one point of their edge", f.index(), g.index()))),
        }
    }

    /// The curve of a smooth edge moved along the normal of its face.
    fn along_normal(&self, e: &Edge, f: FaceId) -> Result<Curve> {
        let d = self.by(f)?;
        if d == 0.0 {
            return Ok(e.curve.clone());
        }
        let refuse = || BrepError::unsupported("the offset of faces that run on into each other along a curve that is no line and no circle");
        let looks = LOOKS.map(|s| e.curve.point(e.t0 + (e.t1 - e.t0) * s));
        let normals = [self.outward(f, looks[0])?, self.outward(f, looks[1])?, self.outward(f, looks[2])?];
        match &e.curve {
            Curve::Line(l) => {
                if normals.iter().any(|n| n.distance(normals[1]) > SMOOTH) {
                    return Err(refuse());
                }
                Ok(Curve::Line(Line { origin: l.origin + normals[1] * d, ..*l }))
            }
            Curve::Circle(c) => {
                // The normal seen from the circle: outwards in its plane, and along its axis.
                let seen = |p: Point3, n: Vec3| ((p - c.frame.origin).dot(n) / c.radius, n.dot(c.frame.z));
                let (out, up) = seen(looks[1], normals[1]);
                let same = looks.iter().zip(&normals).all(|(&p, &n)| {
                    let (o, u) = seen(p, n);
                    (o - out).abs() <= SMOOTH && (u - up).abs() <= SMOOTH
                });
                if !same || (out.hypot(up) - 1.0).abs() > SMOOTH {
                    return Err(refuse());
                }
                let mut frame = c.frame;
                frame.origin += frame.z * (up * d);
                let radius = c.radius + out * d;
                if radius <= self.tol.linear {
                    return Err(too_far("a circle on it shrinks to nothing"));
                }
                Ok(Curve::Circle(Circle::new(frame, radius)?))
            }
            _ => Err(refuse()),
        }
    }

    /// Leave out the rounds that shrink to nothing: what is along each of their two sides becomes one and all other edges points.
    fn close_rounds(&mut self) -> Result<()> {
        for f in self.brep.face_ids() {
            if self.kept(f).is_some() {
                continue;
            }
            let refuse = || too_far(format!("face {} would shrink to nothing", f.index()));
            // The edges along it as it goes round them, with the faces on their other sides.
            let (mut springs, mut ends) = (Vec::new(), 0);
            let loops = self.brep.face_loops(f)?;
            for &l in &loops {
                for &c in &self.brep.loop_(l)?.coedges {
                    let c = self.brep.coedge(c)?;
                    let stays = self.sides(c.edge)?.into_iter().map(|s| s.0).find(|&g| self.kept(g).is_some());
                    match (at(&self.fates, c.edge.index())?, stays) {
                        (Fate::Spring, Some(g)) => springs.push((c.edge, c.reversed, g)),
                        (_, Some(_)) => ends += 1,
                        _ => {}
                    }
                }
            }
            if springs.is_empty() && ends == 0 {
                continue;
            }
            // First all of one side and then all of the other.
            let turned = (0..springs.len()).find(|&i| springs[i].2 != springs[(i + springs.len() - 1) % springs.len()].2);
            springs.rotate_left(turned.unwrap_or(0));
            let one = springs.iter().take_while(|s| Some(s.2) == springs.first().map(|s| s.2)).count();
            let (one, other) = springs.split_at(one);
            let (Some(&(first, _, face)), Some(&(_, _, opposite))) = (one.first(), other.first()) else { return Err(refuse()) };
            if loops.len() != 1 || opposite == face || other.iter().any(|s| s.2 != opposite) {
                return Err(refuse());
            }
            // A side that no other edge meets on its way can be left out for the other one.
            let (one, other, first, face) = if self.is_plain(one)? {
                (one, other, first, face)
            } else if let (true, Some(s)) = (self.is_plain(other)?, other.first()) {
                (other, one, s.0, opposite)
            } else {
                return Err(BrepError::unsupported(format!("edges end at both sides of face {}, which would shrink to nothing", f.index())));
            };
            for s in other {
                if let Some(slot) = self.across.get_mut(s.0.index()) {
                    *slot = Some(face);
                }
            }
            for s in one {
                if let Some(slot) = self.instead.get_mut(s.0.index()) {
                    *slot = Some(if s.0 == first { other.iter().map(|s| (s.0, s.1)).collect() } else { Vec::new() });
                }
            }
        }
        for id in self.brep.edge_ids() {
            if at(&self.fates, id.index())? == Fate::Gone {
                let e = self.brep.edge(id)?;
                let (a, b) = (self.stands_for(e.start), self.stands_for(e.end));
                for v in &mut self.vertices {
                    if *v == b {
                        *v = a;
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether nothing else ends where these edges, as they are gone along, run into each other.
    fn is_plain(&self, side: &[(EdgeId, bool, FaceId)]) -> Result<bool> {
        for &(id, reversed, _) in side.iter().take(side.len() - 1) {
            let e = self.brep.edge(id)?;
            let v = if reversed { e.start } else { e.end };
            let mut others = 0;
            for o in self.brep.edge_ids() {
                let o = self.brep.edge(o)?;
                others += usize::from(o.start == v || o.end == v);
            }
            if others != 2 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The number of the vertex that a vertex has become one with.
    fn stands_for(&self, v: VertexId) -> usize {
        self.vertices.get(v.index()).copied().unwrap_or(v.index())
    }

    /// The new places of the vertices, by the vertex that stands for each.
    fn places(&self) -> Result<Vec<Option<Point3>>> {
        let n = self.brep.vertex_count();
        let mut faces: Vec<Vec<FaceId>> = vec![Vec::new(); n];
        let mut lines: Vec<Vec<&Curve>> = vec![Vec::new(); n];
        for id in self.brep.edge_ids() {
            if at(&self.instead, id.index())?.is_some() {
                continue;
            }
            let e = self.brep.edge(id)?;
            let beside = self.beside(id)?;
            for v in [self.stands_for(e.start), self.stands_for(e.end)] {
                for &f in &beside {
                    if let Some(list) = faces.get_mut(v)
                        && !list.contains(&f)
                    {
                        list.push(f);
                    }
                }
                if let (Some(list), Some(Some(line))) = (lines.get_mut(v), self.lines.get(id.index())) {
                    list.push(line);
                }
            }
        }
        let mut sums = vec![(Vec3::ZERO, 0.0); n];
        for v in self.brep.vertex_ids() {
            if let Some(s) = sums.get_mut(self.stands_for(v)) {
                *s = (s.0 + self.brep.vertex(v)?.point, s.1 + 1.0);
            }
        }
        let mut out = Vec::with_capacity(n);
        for ((faces, lines), (sum, count)) in faces.iter().zip(&lines).zip(sums) {
            out.push(if faces.is_empty() { None } else { Some(self.place(sum / count, faces, lines)?) });
        }
        Ok(out)
    }

    /// Where the vertex at `p` goes, at which these faces and moved smooth edges meet.
    fn place(&self, p: Point3, faces: &[FaceId], lines: &[&Curve]) -> Result<Point3> {
        for &f in faces {
            let old = &self.brep.face(f)?.surface;
            let apex = matches!(old, Surface::Cone(c) if c.frame.origin.distance(p) <= self.tol.linear);
            match (faces.len(), self.kept(f)) {
                (1, Some(Surface::Cone(c))) if apex => return Ok(c.frame.origin),
                (1, _) => return Ok(p + self.outward(f, p)? * self.by(f)?),
                _ if apex && self.by(f)? != 0.0 => return Err(BrepError::unsupported("the offset of a corner at the apex of a cone")),
                _ => {}
            }
        }
        if faces.iter().all(|&f| self.by(f) == Ok(0.0)) {
            return Ok(p);
        }
        let mut through: Vec<Through> = faces.iter().filter_map(|&f| self.kept(f)).map(Through::Surface).collect();
        through.extend(lines.iter().map(|&c| Through::Curve(c)));
        meeting(p, &through, self.tol)
    }

    /// The curve of an edge that stays between the faces `f` and `g`, and its ends in the direction of the old one, from `p` to `q`.
    fn curve(&self, id: EdgeId, [f, g]: [FaceId; 2], [p, q]: [Point3; 2]) -> Result<Curve> {
        let e = self.brep.edge(id)?;
        if let Some(Some(line)) = self.lines.get(id.index()) {
            return Ok(line.clone());
        }
        if self.by(f)? == 0.0 && self.by(g)? == 0.0 && at(&self.fates, id.index())? == Fate::Sharp {
            return Ok(e.curve.clone());
        }
        let (Some(a), Some(b)) = (self.kept(f), self.kept(g)) else { return Err(BrepError::topology("an edge beside a face that is gone")) };
        let SurfaceIntersection::Branches(branches) = intersect(a, b, self.tol)? else {
            return Err(too_far(format!("faces {} and {} no longer meet along an edge", f.index(), g.index())));
        };
        let middle = e.curve.point(0.5 * (e.t0 + e.t1));
        let mut best: Option<(f64, Curve)> = None;
        for b in branches {
            let on = [p, q].iter().map(|&p| Ok(nearest(&b.curve, p)?.1)).collect::<Result<Vec<f64>>>()?;
            if b.tangent || on.iter().any(|&d| d > self.tol.linear) {
                continue;
            }
            let far = nearest(&b.curve, middle)?.1;
            if best.as_ref().is_none_or(|x| far < x.0) {
                best = Some((far, b.curve));
            }
        }
        best.map(|b| b.1).ok_or_else(|| too_far(format!("faces {} and {} no longer meet along an edge", f.index(), g.index())))
    }

    /// The interval of `curve` from `p` to `q` in the direction of the old edge, and whether that is against the curve's own.
    fn interval(&self, id: EdgeId, curve: &Curve, p: Point3, q: Point3) -> Result<(f64, f64, bool)> {
        let e = self.brep.edge(id)?;
        let vanishes = || too_far(format!("edge {} would shrink to nothing", id.index()));
        let ((a, _), (b, _)) = (nearest(curve, p)?, nearest(curve, q)?);
        let along = |t: f64, old: f64| curve.derivative(t).dot(e.curve.derivative(old));
        let back = along(a, e.t0) + along(b, e.t1) < 0.0;
        let (from, to) = if back { (b, a) } else { (a, b) };
        let closed = self.stands_for(e.start) == self.stands_for(e.end);
        match curve.period() {
            Some(period) if closed => Ok((from, from + period, back)),
            Some(period) => {
                let turn = (to - from).rem_euclid(period);
                // What was a short arc and is now nearly a whole turn has shrunk past nothing.
                let old = e.curve.period().map(|p| (e.t1 - e.t0) * period / p);
                if turn * curve.derivative(from).norm() <= self.tol.linear || old.is_some_and(|old| (turn - old).abs() > PI) {
                    return Err(vanishes());
                }
                Ok((from, from + turn, back))
            }
            None if closed => {
                let (from, to) = curve.natural_domain();
                if from.is_finite() && to.is_finite() { Ok((from, to, back)) } else { Err(vanishes()) }
            }
            None if (to - from) * curve.derivative(from).norm() <= self.tol.linear => Err(vanishes()),
            None => Ok((from, to, back)),
        }
    }

    fn build(&self) -> Result<Moved> {
        let mut out = Brep::new();
        let places = self.places()?;
        let mut vertices: Vec<Option<VertexId>> = Vec::with_capacity(places.len());
        for (v, place) in places.iter().enumerate() {
            let stands = self.vertices.get(v) == Some(&v);
            vertices.push(match place {
                Some(p) if stands => Some(out.add_vertex(*p)?),
                _ => None,
            });
        }
        // The new edge and whether it runs against the old one.
        let mut edges: Vec<Option<(EdgeId, bool)>> = vec![None; self.brep.edge_count()];
        for id in self.brep.edge_ids() {
            if at(&self.fates, id.index())? == Fate::Gone || at(&self.instead, id.index())?.is_some() {
                continue;
            }
            let e = self.brep.edge(id)?;
            let &[f, g] = self.beside(id)?.as_slice() else {
                return Err(BrepError::topology(format!("edge {} would not have two faces", id.index())));
            };
            let end = |v: VertexId| -> Result<(VertexId, Point3)> {
                let v = self.stands_for(v);
                match (at(&vertices, v)?, at(&places, v)?) {
                    (Some(id), Some(p)) => Ok((id, p)),
                    _ => Err(BrepError::topology("an edge without an end")),
                }
            };
            let ((from, p), (to, q)) = (end(e.start)?, end(e.end)?);
            let curve = self.curve(id, [f, g], [p, q])?;
            let (t0, t1, back) = self.interval(id, &curve, p, q)?;
            let (from, to) = if back { (to, from) } else { (from, to) };
            if let Some(slot) = edges.get_mut(id.index()) {
                *slot = Some((out.add_edge(curve, t0, t1, from, to)?, back));
            }
        }
        let mut faces: Vec<Option<FaceId>> = Vec::with_capacity(self.brep.face_count());
        for f in self.brep.face_ids() {
            let Some(surface) = self.kept(f) else {
                faces.push(None);
                continue;
            };
            let old = self.brep.face(f)?;
            let outer = self.ring(&mut out, old.outer, &edges)?;
            let inner = old.inner.iter().map(|&l| self.ring(&mut out, l, &edges)).collect::<Result<Vec<_>>>()?;
            faces.push(Some(out.add_face(surface.clone(), old.same_sense, outer, &inner)?));
        }
        for s in self.brep.solid_ids() {
            let mut shells = Vec::new();
            for &s in &self.brep.solid(s)?.shells {
                let list: Vec<FaceId> = self.brep.shell(s)?.faces.iter().filter_map(|f| faces.get(f.index()).copied().flatten()).collect();
                if list.is_empty() {
                    return Err(too_far("nothing is left of one of its shells"));
                }
                shells.push(out.add_shell(&list)?);
            }
            out.add_solid(&shells)?;
        }
        Ok(Moved { brep: out, faces })
    }

    /// The faces that stay beside an edge, twice the same at a seam.
    fn beside(&self, id: EdgeId) -> Result<Vec<FaceId>> {
        let mut out: Vec<FaceId> = self.sides(id)?.into_iter().map(|s| s.0).filter(|&f| self.kept(f).is_some()).collect();
        out.extend(at(&self.across, id.index())?);
        Ok(out)
    }

    /// A loop with the edges that stay.
    fn ring(&self, out: &mut Brep, l: LoopId, edges: &[Option<(EdgeId, bool)>]) -> Result<LoopId> {
        let mut uses = Vec::new();
        for &c in &self.brep.loop_(l)?.coedges {
            let c = self.brep.coedge(c)?;
            if at(&self.fates, c.edge.index())? == Fate::Gone {
                continue;
            }
            for (edge, reversed) in at(&self.instead, c.edge.index())?.unwrap_or_else(|| vec![(c.edge, c.reversed)]) {
                let (edge, back) = at(edges, edge.index())?.ok_or_else(|| BrepError::topology("an edge that is gone"))?;
                uses.push((edge, reversed != back));
            }
        }
        if uses.is_empty() {
            return Err(too_far("the border of a face shrinks to nothing"));
        }
        out.add_loop(&uses)
    }
}

fn at<T: Clone>(list: &[T], i: usize) -> Result<T> {
    list.get(i).cloned().ok_or_else(|| BrepError::topology(format!("entity {i} is used and does not exist")))
}

/// The outward normal of a face at a point of it.
pub(crate) fn outward(brep: &Brep, f: FaceId, p: Point3) -> Result<Vec3> {
    let face = brep.face(f)?;
    let uv = face.surface.closest_point(p)?.uv;
    let n = face.surface.normal(uv.x, uv.y).ok_or_else(|| BrepError::unsupported("the offset of a face at a point where it has no normal"))?;
    Ok(if face.same_sense { n } else { -n })
}

/// The surface of a face moved by `d` along its outward normal, or nothing when it shrinks away.
fn moved_surface(brep: &Brep, id: FaceId, d: f64, tol: &Tolerance) -> Result<Option<Surface>> {
    let face = brep.face(id)?;
    if d == 0.0 {
        return Ok(Some(face.surface.clone()));
    }
    let s = if face.same_sense { d } else { -d };
    let left = |r: f64| (r > tol.linear).then_some(r);
    Ok(match &face.surface {
        Surface::Plane(p) => {
            let mut frame = p.frame;
            frame.origin += frame.z * s;
            Some(Surface::Plane(Plane::new(frame)?))
        }
        Surface::Cylinder(c) => left(c.radius + s).map(|r| Cylinder::new(c.frame, r)).transpose()?.map(Surface::Cylinder),
        Surface::Sphere(c) => left(c.radius + s).map(|r| Sphere::new(c.frame, r)).transpose()?.map(Surface::Sphere),
        Surface::Torus(t) => left(t.minor + s).map(|r| Torus::swept(t.frame, t.major, r)).transpose()?.map(Surface::Torus),
        Surface::Cone(c) => {
            // The side of the apex on which the face is.
            let mut far = 0.0f64;
            for l in brep.face_loops(id)? {
                for &k in &brep.loop_(l)?.coedges {
                    let e = brep.edge(brep.coedge(k)?.edge)?;
                    for t in [e.t0, 0.5 * (e.t0 + e.t1)] {
                        let h = (e.curve.point(t) - c.frame.origin).dot(c.frame.z);
                        if h.abs() > far.abs() {
                            far = h;
                        }
                    }
                }
            }
            let mut frame = c.frame;
            frame.origin -= frame.z * (far.signum() * s / c.half_angle.sin());
            Some(Surface::Cone(Cone::new(frame, c.half_angle)?))
        }
        _ => return Err(BrepError::unsupported(format!("the offset of face {}, which is on a spline or a ruled surface", id.index()))),
    })
}

/// The parameter of the nearest point of a whole curve, and its distance.
fn nearest(curve: &Curve, p: Point3) -> Result<(f64, f64)> {
    if let Curve::Line(l) = curve {
        let t = (p - l.origin).dot(l.direction);
        return Ok((t, curve.point(t).distance(p)));
    }
    let (t0, t1) = curve.natural_domain();
    let q = curve.closest_point(p, t0, t1)?;
    Ok((q.t, q.distance))
}

/// The point near `p` where surfaces and curves meet: Gauss–Newton steps on the distances from all of them.
fn meeting(p: Point3, through: &[Through], tol: &Tolerance) -> Result<Point3> {
    let mut x = p;
    let mut worst = f64::INFINITY;
    for _ in 0..STEPS {
        // Unit normals and the distances along them.
        let mut rows: Vec<(Vec3, f64)> = Vec::with_capacity(through.len() + 2);
        for t in through {
            match t {
                Through::Surface(s) => {
                    let q = s.closest_point(x)?;
                    let n = s.normal(q.uv.x, q.uv.y).ok_or_else(|| BrepError::unsupported("the offset of a corner at a point without a normal"))?;
                    rows.push((n, (x - q.point).dot(n)));
                }
                Through::Curve(c) => {
                    let (t, _) = nearest(c, x)?;
                    let ahead = c.derivative(t).normalized().ok_or_else(|| BrepError::degenerate("an edge that stops"))?;
                    let n = ahead.any_perpendicular().ok_or_else(|| BrepError::degenerate("an edge that stops"))?;
                    let off = x - c.point(t);
                    rows.extend([n, ahead.cross(n)].map(|n| (n, off.dot(n))));
                }
            }
        }
        worst = rows.iter().map(|r| r.1.abs()).fold(0.0, f64::max);
        // The columns of the normal equations, by Cramer's rule.
        let column = |k: Vec3| rows.iter().fold(k * DAMPING, |s, r| s + r.0 * r.0.dot(k));
        let (a, b, c) = (column(Vec3::X), column(Vec3::Y), column(Vec3::Z));
        let right = rows.iter().fold(Vec3::ZERO, |s, r| s - r.0 * r.1);
        let det = a.dot(b.cross(c));
        let step = Vec3::new(right.dot(b.cross(c)), a.dot(right.cross(c)), a.dot(b.cross(right))) / det;
        if !step.is_finite() {
            return Err(BrepError::unsupported("the offset of a corner whose faces run along each other"));
        }
        x += step;
        if step.norm() <= 1.0e-14 * (1.0 + x.norm()) {
            break;
        }
    }
    if worst > SLACK * tol.linear {
        return Err(too_far("the faces at one of its corners no longer meet in a point"));
    }
    Ok(x)
}
