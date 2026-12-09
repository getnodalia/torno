// SPDX-License-Identifier: MIT OR Apache-2.0
//! Editing a B-rep: cutting edges and faces, and the exact inverses (milestone M2, experimental).
//!
//! These are the arena operations an imprint step needs to turn intersection curves into
//! topology, each small enough to check on its own:
//!
//! * [`Brep::split_edge`] cuts an edge at a curve parameter: one new vertex, one new edge, and a
//!   new coedge in every loop that used the edge.
//! * [`Brep::split_face`] cuts a face along a [`Chord`] joining two of its boundary vertices: one
//!   new edge, two coedges of opposite orientation, one new face on the same surface.
//! * [`Brep::unsplit_edge`] and [`Brep::unsplit_face`] undo them. The arena never frees entities
//!   in place, so they return a new, compacted `Brep` (ids are renumbered; entities that were not
//!   removed keep their relative order).
//!
//! Every operation checks everything before it changes anything: when it returns an error the
//! `Brep` is exactly as it was. The edits keep a valid B-rep valid ([`Brep::validate`] is clean
//! after them on the tested solids); they are not a license to build invalid ones, and the
//! geometric preconditions that are sampled (a chord lies on its surface and inside its face) are
//! sampled, not proved.
//!
//! Limits, each a clear [`BrepError`]: a chord must join two distinct vertices that each occur
//! exactly once on the face's outer loop; a chord that is a closed curve (an island inside a face)
//! is not supported; a chord may not touch a hole's boundary.

use super::{Brep, Coedge, CoedgeId, Edge, EdgeId, Face, FaceId, Loop, LoopId, MAX_ENTITIES, Vertex, VertexId, get, next_id};
use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::region::FaceRegion;
use crate::tol::Tolerance;
use crate::uv::{coedge_points, curve_run, loop_points};
use std::collections::HashSet;

/// Chord tolerance for sampling a face boundary (the checker's value).
const BOUNDARY_CHORD: f64 = 1.0e-2;
/// Interior samples taken along a chord to check it lies on the surface and inside the face.
const CHORD_SAMPLES: usize = 33;
/// An interior chord sample closer than this many linear tolerances to the boundary is refused.
const CLEARANCE: f64 = 10.0;

/// What [`Brep::split_edge`] made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeSplit {
    /// The new vertex, at the cut.
    pub vertex: VertexId,
    /// The original edge, now covering the part before the cut (same id).
    pub first: EdgeId,
    /// The new edge covering the part after the cut.
    pub second: EdgeId,
}

/// A curve to cut a face along: the edge `curve[t0, t1]` from `start` to `end`.
#[derive(Debug, Clone, PartialEq)]
pub struct Chord {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
    /// The vertex at `curve(t0)`.
    pub start: VertexId,
    /// The vertex at `curve(t1)`.
    pub end: VertexId,
}

/// What [`Brep::split_face`] made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceSplit {
    /// The new edge along the chord, used once by each face.
    pub edge: EdgeId,
    /// The original face (same id), now on the side of the chord that follows `chord.start`
    /// along the loop up to `chord.end`.
    pub kept: FaceId,
    /// The new face on the other side.
    pub added: FaceId,
}

impl Brep {
    /// Cut `edge` at parameter `t` of its curve, strictly inside its interval and at least the
    /// linear tolerance from both end vertices.
    ///
    /// The vertex and the second edge are new; every loop that used the edge gets the second
    /// edge's coedge right after (or, for a reversed use, before) the original's. Works for closed
    /// edges (a full circle, split at one parameter, becomes an arc and an arc sharing both
    /// vertices' positions). Geometry and orientation of every face are unchanged.
    pub fn split_edge(&mut self, edge: EdgeId, t: f64, tol: &Tolerance) -> Result<EdgeSplit> {
        let old = self.edge(edge)?.clone();
        if !t.is_finite() {
            return Err(BrepError::non_finite("split parameter"));
        }
        if !(t > old.t0 && t < old.t1) {
            return Err(BrepError::invalid(format!("split parameter {t} must lie strictly inside the edge's interval ({}, {})", old.t0, old.t1)));
        }
        let at = old.curve.point(t);
        if !at.is_finite() {
            return Err(BrepError::non_finite("the curve point at the split parameter"));
        }
        for end in [old.start, old.end] {
            if tol.same_point(at, self.vertex(end)?.point) {
                return Err(BrepError::degenerate(format!("the split point is within {:e} mm of an end vertex of the edge", tol.linear)));
            }
        }
        // Where each coedge of the edge sits, found before anything changes.
        let mut uses = Vec::new();
        for (i, co) in self.coedges.iter().enumerate() {
            if co.edge == edge {
                let id = CoedgeId(i as u32);
                let lp = get(&self.loops, co.owner.index(), "loop")?;
                if !lp.coedges.contains(&id) {
                    return Err(BrepError::topology(format!("coedge {i} is not in the loop that claims it")));
                }
                uses.push(id);
            }
        }
        check_room(self.vertices.len(), 1, "vertex")?;
        check_room(self.edges.len(), 1, "edge")?;
        check_room(self.coedges.len(), uses.len(), "coedge")?;

        let vertex = VertexId(next_id(self.vertices.len(), "vertex")?);
        self.vertices.push(Vertex { point: at });
        let second = EdgeId(next_id(self.edges.len(), "edge")?);
        self.edges.push(Edge { curve: old.curve.clone(), t0: t, t1: old.t1, start: vertex, end: old.end });
        if let Some(e) = self.edges.get_mut(edge.index()) {
            e.t1 = t;
            e.end = vertex;
        }
        for use_id in uses {
            let Some(co) = self.coedges.get(use_id.index()).copied() else { continue };
            let new_id = CoedgeId(self.coedges.len() as u32);
            self.coedges.push(Coedge { edge: second, reversed: co.reversed, owner: co.owner });
            if let Some(lp) = self.loops.get_mut(co.owner.index())
                && let Some(pos) = lp.coedges.iter().position(|c| *c == use_id)
            {
                lp.coedges.insert(if co.reversed { pos } else { pos + 1 }, new_id);
            }
        }
        Ok(EdgeSplit { vertex, first: edge, second })
    }

    /// Cut `face` along `chord`, making two faces on the same surface with the same sense, in the
    /// same shell.
    ///
    /// `chord.start` and `chord.end` must be distinct vertices that each occur once on the face's
    /// outer loop; the chord's end points must match their vertices, its interior must lie on the
    /// face's surface (within the linear tolerance) and inside the face, clear of the boundary.
    /// Those last checks are sampled. Holes go to the side of the chord they lie on (decided at one
    /// point of each hole's boundary); a chord that comes within the clearance of a hole is refused.
    pub fn split_face(&mut self, face: FaceId, chord: &Chord, tol: &Tolerance) -> Result<FaceSplit> {
        let f = self.face(face)?.clone();
        if !(chord.t0.is_finite() && chord.t1.is_finite() && chord.t0 < chord.t1) {
            return Err(BrepError::invalid(format!("chord interval [{}, {}] must be finite with t0 < t1", chord.t0, chord.t1)));
        }
        if chord.start == chord.end {
            return Err(BrepError::unsupported("a chord that starts and ends at the same vertex (an island inside a face)"));
        }
        let (p_start, p_end) = (self.vertex(chord.start)?.point, self.vertex(chord.end)?.point);
        if !tol.same_point(chord.curve.point(chord.t0), p_start) || !tol.same_point(chord.curve.point(chord.t1), p_end) {
            return Err(BrepError::invalid("the chord's curve does not pass through its start and end vertices"));
        }
        let ids = self.loop_(f.outer)?.coedges.clone();
        let n = ids.len();
        let mut corners = Vec::with_capacity(n);
        for &c in &ids {
            corners.push(self.coedge_end(c)?);
        }
        let a = unique_corner(&corners, chord.start, "start")?;
        let b = unique_corner(&corners, chord.end, "end")?;
        // `start` -> `end` along the loop, and `end` -> `start` the rest of the way round.
        let k1 = (b + n - a) % n;
        if k1 == 0 || k1 >= n {
            return Err(BrepError::topology("the chord's end points do not split the loop"));
        }
        self.check_chord_in_face(&f, chord, tol)?;

        check_room(self.edges.len(), 1, "edge")?;
        check_room(self.coedges.len(), 2, "coedge")?;
        check_room(self.loops.len(), 1, "loop")?;
        check_room(self.faces.len(), 1, "face")?;
        let kept_path = cyclic(&ids, (a + 1) % n, k1)?;
        let moved_path = cyclic(&ids, (b + 1) % n, n - k1)?;
        let (kept_inner, moved_inner) = self.share_holes(&f, &kept_path, chord)?;

        let edge = EdgeId(next_id(self.edges.len(), "edge")?);
        self.edges.push(Edge { curve: chord.curve.clone(), t0: chord.t0, t1: chord.t1, start: chord.start, end: chord.end });
        let kept_co = CoedgeId(next_id(self.coedges.len(), "coedge")?);
        self.coedges.push(Coedge { edge, reversed: true, owner: f.outer });
        let moved_co = CoedgeId(next_id(self.coedges.len(), "coedge")?);
        let new_loop = LoopId(next_id(self.loops.len(), "loop")?);
        self.coedges.push(Coedge { edge, reversed: false, owner: new_loop });
        let added = FaceId(next_id(self.faces.len(), "face")?);

        let mut kept_ids = kept_path;
        kept_ids.push(kept_co);
        let mut moved_ids = moved_path;
        for c in &moved_ids {
            if let Some(co) = self.coedges.get_mut(c.index()) {
                co.owner = new_loop;
            }
        }
        moved_ids.push(moved_co);
        if let Some(lp) = self.loops.get_mut(f.outer.index()) {
            lp.coedges = kept_ids;
        }
        for l in &moved_inner {
            if let Some(lp) = self.loops.get_mut(l.index()) {
                lp.face = Some(added);
            }
        }
        if let Some(face_slot) = self.faces.get_mut(face.index()) {
            face_slot.inner = kept_inner;
        }
        self.loops.push(Loop { coedges: moved_ids, face: Some(added) });
        self.faces.push(Face { surface: f.surface.clone(), same_sense: f.same_sense, outer: new_loop, inner: moved_inner, shell: f.shell });
        if let Some(shell) = f.shell.and_then(|s| self.shells.get_mut(s.index())) {
            shell.faces.push(added);
        }
        Ok(FaceSplit { edge, kept: face, added })
    }

    /// Undo [`Brep::split_edge`]: remove `vertex`, which must be used by exactly two edges that
    /// continue each other along one curve (the first ends at the vertex and the second starts
    /// there, with touching intervals), and merge them into the first. Every loop must hold the
    /// two edges' coedges side by side, in the same orientation.
    ///
    /// Returns a new, compacted `Brep`. `split_edge` followed by `unsplit_edge` on its vertex gives
    /// back the original exactly (the arena compares equal).
    pub fn unsplit_edge(&self, vertex: VertexId) -> Result<Brep> {
        self.vertex(vertex)?;
        let touching: Vec<EdgeId> =
            self.edge_ids().filter(|e| self.edges.get(e.index()).is_some_and(|x| x.start == vertex || x.end == vertex)).collect();
        let [e1, e2] = touching[..] else {
            return Err(BrepError::topology(format!("the vertex is used by {} edges; merging needs exactly two", touching.len())));
        };
        let (x, y) = (self.edge(e1)?, self.edge(e2)?);
        let (first, second) = if x.end == vertex && y.start == vertex && x.start != vertex && y.end != vertex {
            (e1, e2)
        } else if y.end == vertex && x.start == vertex && y.start != vertex && x.end != vertex {
            (e2, e1)
        } else {
            return Err(BrepError::unsupported("the two edges at the vertex do not continue each other in the same direction"));
        };
        let (a, b) = (self.edge(first)?, self.edge(second)?);
        if a.curve != b.curve {
            return Err(BrepError::topology("the two edges lie on different curves"));
        }
        if (a.t1 - b.t0).abs() > 1e-12 * (1.0 + a.t1.abs()) {
            return Err(BrepError::topology("the two edges' parameter intervals do not touch"));
        }
        if let Some(period) = a.curve.period()
            && b.t1 - a.t0 > period * (1.0 + 1e-12)
        {
            return Err(BrepError::topology("merging the edges would cover more than one period of the curve"));
        }
        let uses_a: Vec<CoedgeId> = self.coedge_ids().filter(|c| self.coedges.get(c.index()).is_some_and(|x| x.edge == first)).collect();
        let uses_b: HashSet<CoedgeId> = self.coedge_ids().filter(|c| self.coedges.get(c.index()).is_some_and(|x| x.edge == second)).collect();
        if uses_a.len() != uses_b.len() {
            return Err(BrepError::topology("the two edges are not used the same number of times"));
        }
        let mut out = self.clone();
        let mut gone: HashSet<CoedgeId> = HashSet::new();
        for ca in uses_a {
            let co = *self.coedge(ca)?;
            let lp = self.loop_(co.owner)?;
            let n = lp.coedges.len();
            let pos = lp.coedges.iter().position(|c| *c == ca).ok_or_else(|| BrepError::topology("a coedge is missing from its loop"))?;
            if n < 2 {
                return Err(BrepError::topology("a loop of one coedge cannot hold two edges"));
            }
            let neighbour = *lp
                .coedges
                .get(if co.reversed { (pos + n - 1) % n } else { (pos + 1) % n })
                .ok_or_else(|| BrepError::topology("loop position out of range"))?;
            let nco = self.coedge(neighbour)?;
            if !uses_b.contains(&neighbour) || nco.reversed != co.reversed || !gone.insert(neighbour) {
                return Err(BrepError::topology("a loop does not hold the two edges' coedges side by side"));
            }
            if let Some(l) = out.loops.get_mut(co.owner.index()) {
                l.coedges.retain(|c| *c != neighbour);
            }
        }
        if let Some(e) = out.edges.get_mut(first.index()) {
            e.t1 = b.t1;
            e.end = b.end;
        }
        let dead = Dead {
            vertices: HashSet::from([vertex.index()]),
            edges: HashSet::from([second.index()]),
            coedges: gone.iter().map(|c| c.index()).collect(),
            ..Dead::default()
        };
        out.compacted(&dead)
    }

    /// Undo [`Brep::split_face`]: remove `edge`, which must be used by exactly two coedges of
    /// opposite orientation, in the outer loops of two different faces of one shell that lie on
    /// the same surface with the same sense, and merge the two faces into the first.
    ///
    /// The merged loop is the first face's loop starting just after the edge, then the second's
    /// the same way (so it is the original loop rotated). Returns a new, compacted `Brep`.
    pub fn unsplit_face(&self, edge: EdgeId) -> Result<Brep> {
        self.edge(edge)?;
        let uses: Vec<CoedgeId> = self.coedge_ids().filter(|c| self.coedges.get(c.index()).is_some_and(|x| x.edge == edge)).collect();
        let [c1, c2] = uses[..] else {
            return Err(BrepError::topology(format!("the edge is used {} times; merging faces needs exactly two", uses.len())));
        };
        let (o1, o2) = (*self.coedge(c1)?, *self.coedge(c2)?);
        if o1.reversed == o2.reversed {
            return Err(BrepError::topology("the edge's two uses have the same orientation"));
        }
        let (l1, l2) = (self.loop_(o1.owner)?, self.loop_(o2.owner)?);
        let (Some(fa), Some(fb)) = (l1.face, l2.face) else {
            return Err(BrepError::topology("a loop of the edge belongs to no face"));
        };
        if fa == fb {
            return Err(BrepError::unsupported("the edge has the same face on both sides (a seam or a bridge)"));
        }
        let (a, b) = (self.face(fa)?, self.face(fb)?);
        if a.outer != o1.owner || b.outer != o2.owner {
            return Err(BrepError::unsupported("merging faces across a hole's boundary"));
        }
        if a.surface != b.surface || a.same_sense != b.same_sense {
            return Err(BrepError::topology("the two faces are not on the same surface with the same sense"));
        }
        if a.shell != b.shell {
            return Err(BrepError::topology("the two faces are in different shells"));
        }
        let rest = |l: &Loop, skip: CoedgeId| -> Result<Vec<CoedgeId>> {
            let n = l.coedges.len();
            let pos = l.coedges.iter().position(|c| *c == skip).ok_or_else(|| BrepError::topology("a coedge is missing from its loop"))?;
            cyclic(&l.coedges, (pos + 1) % n, n - 1)
        };
        let mut merged = rest(l1, c1)?;
        let tail = rest(l2, c2)?;
        merged.extend(tail.iter().copied());
        if merged.is_empty() {
            return Err(BrepError::topology("merging would leave a face with no boundary"));
        }
        for (i, &c) in merged.iter().enumerate() {
            let next = merged.get((i + 1) % merged.len()).copied().ok_or_else(|| BrepError::topology("loop position out of range"))?;
            if self.coedge_end(c)? != self.coedge_start(next)? {
                return Err(BrepError::topology("the merged boundary would not close, vertex to vertex"));
            }
        }
        let mut out = self.clone();
        for c in &tail {
            if let Some(co) = out.coedges.get_mut(c.index()) {
                co.owner = o1.owner;
            }
        }
        if let Some(l) = out.loops.get_mut(o1.owner.index()) {
            l.coedges = merged;
        }
        let moved_inner = b.inner.clone();
        if let Some(face) = out.faces.get_mut(fa.index()) {
            face.inner.extend(moved_inner.iter().copied());
        }
        for l in &moved_inner {
            if let Some(lp) = out.loops.get_mut(l.index()) {
                lp.face = Some(fa);
            }
        }
        if let Some(shell) = b.shell.and_then(|s| out.shells.get_mut(s.index())) {
            shell.faces.retain(|f| *f != fb);
        }
        let dead = Dead {
            edges: HashSet::from([edge.index()]),
            coedges: HashSet::from([c1.index(), c2.index()]),
            loops: HashSet::from([o2.owner.index()]),
            faces: HashSet::from([fb.index()]),
            ..Dead::default()
        };
        out.compacted(&dead)
    }

    /// The sampled checks that a chord lies on the face's surface, inside the face, and clear of
    /// its boundary (the outer loop and the holes), apart from at its own end points.
    fn check_chord_in_face(&self, f: &Face, chord: &Chord, tol: &Tolerance) -> Result<()> {
        let sample = |k: usize| {
            let s = k as f64 / (CHORD_SAMPLES + 1) as f64;
            chord.curve.point(chord.t0 + (chord.t1 - chord.t0) * s)
        };
        for k in 0..=CHORD_SAMPLES + 1 {
            let p = sample(k);
            if !p.is_finite() {
                return Err(BrepError::non_finite("a point of the chord"));
            }
            if f.surface.closest_point(p)?.distance > tol.linear {
                return Err(BrepError::invalid("the chord leaves the face's surface"));
            }
        }
        let region = FaceRegion::of_face(self, f, BOUNDARY_CHORD)?;
        for k in 1..=CHORD_SAMPLES {
            let p = sample(k);
            if region.clearance(p) <= CLEARANCE * tol.linear {
                return Err(BrepError::invalid("the chord runs along or through the face's boundary"));
            }
            if !region.contains(p)? {
                return Err(BrepError::invalid("the chord leaves the face"));
            }
        }
        Ok(())
    }

    /// Which of a face's holes lie on the kept side of a chord (the side bounded by `kept_path`
    /// and the chord) and which on the other, decided at one boundary point of each hole.
    fn share_holes(&self, f: &Face, kept_path: &[CoedgeId], chord: &Chord) -> Result<(Vec<LoopId>, Vec<LoopId>)> {
        if f.inner.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let mut pts = Vec::new();
        for &c in kept_path {
            pts.extend(coedge_points(self, c, BOUNDARY_CHORD)?);
        }
        pts.extend(curve_run(&chord.curve, chord.t0, chord.t1, true, self.vertex(chord.end)?.point, BOUNDARY_CHORD)?);
        let kept_side = FaceRegion::from_point_loops(&f.surface, f.same_sense, vec![pts])?;
        let (mut kept, mut moved) = (Vec::new(), Vec::new());
        for &h in &f.inner {
            let probe = *loop_points(self, h, BOUNDARY_CHORD)?.first().ok_or_else(|| BrepError::degenerate("a hole has no points"))?;
            if kept_side.contains(probe)? {
                kept.push(h);
            } else {
                moved.push(h);
            }
        }
        Ok((kept, moved))
    }

    /// Rebuild the arena without the `dead` entities, renumbering the rest in order.
    fn compacted(&self, dead: &Dead) -> Result<Brep> {
        fn map(len: usize, dead: &HashSet<usize>) -> Vec<Option<u32>> {
            let mut next = 0u32;
            (0..len)
                .map(|i| {
                    if dead.contains(&i) {
                        None
                    } else {
                        next += 1;
                        Some(next - 1)
                    }
                })
                .collect()
        }
        fn at(map: &[Option<u32>], index: usize, what: &str) -> Result<u32> {
            map.get(index).copied().flatten().ok_or_else(|| BrepError::topology(format!("a removed {what} (id {index}) is still referenced")))
        }
        let (mv, me, mc, ml, mf) = (
            map(self.vertices.len(), &dead.vertices),
            map(self.edges.len(), &dead.edges),
            map(self.coedges.len(), &dead.coedges),
            map(self.loops.len(), &dead.loops),
            map(self.faces.len(), &dead.faces),
        );
        let mut out = Brep::new();
        for (_, v) in self.vertices.iter().enumerate().filter(|(i, _)| !dead.vertices.contains(i)) {
            out.vertices.push(v.clone());
        }
        for (_, e) in self.edges.iter().enumerate().filter(|(i, _)| !dead.edges.contains(i)) {
            out.edges.push(Edge {
                start: VertexId(at(&mv, e.start.index(), "vertex")?),
                end: VertexId(at(&mv, e.end.index(), "vertex")?),
                ..e.clone()
            });
        }
        for (_, c) in self.coedges.iter().enumerate().filter(|(i, _)| !dead.coedges.contains(i)) {
            out.coedges.push(Coedge {
                edge: EdgeId(at(&me, c.edge.index(), "edge")?),
                reversed: c.reversed,
                owner: LoopId(at(&ml, c.owner.index(), "loop")?),
            });
        }
        for (_, l) in self.loops.iter().enumerate().filter(|(i, _)| !dead.loops.contains(i)) {
            let coedges = l.coedges.iter().map(|c| at(&mc, c.index(), "coedge").map(CoedgeId)).collect::<Result<Vec<_>>>()?;
            let face = l.face.map(|f| at(&mf, f.index(), "face").map(FaceId)).transpose()?;
            out.loops.push(Loop { coedges, face });
        }
        for (_, f) in self.faces.iter().enumerate().filter(|(i, _)| !dead.faces.contains(i)) {
            let inner = f.inner.iter().map(|l| at(&ml, l.index(), "loop").map(LoopId)).collect::<Result<Vec<_>>>()?;
            out.faces.push(Face {
                surface: f.surface.clone(),
                same_sense: f.same_sense,
                outer: LoopId(at(&ml, f.outer.index(), "loop")?),
                inner,
                shell: f.shell,
            });
        }
        for s in &self.shells {
            let faces = s.faces.iter().map(|f| at(&mf, f.index(), "face").map(FaceId)).collect::<Result<Vec<_>>>()?;
            out.shells.push(super::Shell { faces, solid: s.solid });
        }
        out.solids = self.solids.clone();
        Ok(out)
    }
}

/// Entities to drop when compacting, by arena index.
#[derive(Debug, Default)]
struct Dead {
    vertices: HashSet<usize>,
    edges: HashSet<usize>,
    coedges: HashSet<usize>,
    loops: HashSet<usize>,
    faces: HashSet<usize>,
}

fn check_room(len: usize, extra: usize, what: &str) -> Result<()> {
    if len.saturating_add(extra) > MAX_ENTITIES {
        return Err(BrepError::OutOfRange(format!("more than {MAX_ENTITIES} {what}s")));
    }
    Ok(())
}

/// The one position of `v` among a loop's corners, or why there is not exactly one.
fn unique_corner(corners: &[VertexId], v: VertexId, which: &str) -> Result<usize> {
    let mut hits = corners.iter().enumerate().filter(|(_, c)| **c == v).map(|(i, _)| i);
    match (hits.next(), hits.next()) {
        (Some(i), None) => Ok(i),
        (None, _) => Err(BrepError::topology(format!("the chord's {which} vertex is not on the face's outer loop"))),
        _ => {
            Err(BrepError::unsupported(format!("the chord's {which} vertex occurs more than once on the face's outer loop, so the cut is ambiguous")))
        }
    }
}

/// `count` consecutive items of a cyclic list, starting at `from`.
fn cyclic(ids: &[CoedgeId], from: usize, count: usize) -> Result<Vec<CoedgeId>> {
    (0..count).map(|k| ids.get((from + k) % ids.len().max(1)).copied().ok_or_else(|| BrepError::topology("loop position out of range"))).collect()
}
