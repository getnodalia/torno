// SPDX-License-Identifier: MIT OR Apache-2.0
//! Copying a solid with some of its faces replaced.

use crate::error::{BrepError, Result};
use crate::topology::{Brep, EdgeId, FaceId, VertexId};
use std::collections::HashMap;

/// The sides of a loop in place of a run of edges, given which run it is and the vertices of the solid it goes between.
type Chain<'a> = &'a dyn Fn(usize, [VertexId; 2]) -> Result<Vec<(EdgeId, bool)>>;

/// Copies parts of `from` and knows what has been copied. Only what faces use is.
pub(crate) struct Copier<'a> {
    from: &'a Brep,
    vertices: HashMap<VertexId, VertexId>,
    /// The pieces of every edge from its start to its end.
    edges: HashMap<EdgeId, Vec<EdgeId>>,
}

impl<'a> Copier<'a> {
    pub fn new(from: &'a Brep) -> Copier<'a> {
        Copier { from, vertices: HashMap::new(), edges: HashMap::new() }
    }

    /// Makes `v` the vertex `to` of the copy.
    pub fn identify(&mut self, v: VertexId, to: VertexId) {
        self.vertices.insert(v, to);
    }

    pub fn vertex(&mut self, out: &mut Brep, v: VertexId) -> Result<VertexId> {
        if let Some(&id) = self.vertices.get(&v) {
            return Ok(id);
        }
        let id = out.add_vertex(self.from.vertex(v)?.point)?;
        self.vertices.insert(v, id);
        Ok(id)
    }

    /// Cuts an edge at `at`, ascending parameters inside it, before it is copied.
    pub fn split(&mut self, out: &mut Brep, e: EdgeId, at: &[f64]) -> Result<()> {
        let edge = self.from.edge(e)?.clone();
        let (mut from, to) = (self.vertex(out, edge.start)?, self.vertex(out, edge.end)?);
        let mut pieces = Vec::new();
        let mut t0 = edge.t0;
        for &t in at {
            let next = out.add_vertex(edge.curve.point(t))?;
            pieces.push(out.add_edge(edge.curve.clone(), t0, t, from, next)?);
            (from, t0) = (next, t);
        }
        pieces.push(out.add_edge(edge.curve, t0, edge.t1, from, to)?);
        self.edges.insert(e, pieces);
        Ok(())
    }

    /// The copies of the pieces of an edge, as a loop that uses it backwards or not does.
    pub fn sides(&mut self, out: &mut Brep, e: EdgeId, backwards: bool) -> Result<Vec<(EdgeId, bool)>> {
        if !self.edges.contains_key(&e) {
            self.split(out, e, &[])?;
        }
        let mut sides: Vec<(EdgeId, bool)> = self.edges.get(&e).into_iter().flatten().map(|&p| (p, backwards)).collect();
        if backwards {
            sides.reverse();
        }
        Ok(sides)
    }

    /// A face, in which each run of edges that `run` gives a number to is replaced by the sides from `chain`.
    pub fn face(&mut self, out: &mut Brep, f: FaceId, run: &dyn Fn(FaceId, EdgeId) -> Option<usize>, chain: Chain) -> Result<FaceId> {
        let face = self.from.face(f)?.clone();
        let mut loops = Vec::new();
        for l in self.from.face_loops(f)? {
            let mut sides = Vec::new();
            for &c in &self.from.loop_(l)?.coedges {
                sides.push((c, *self.from.coedge(c)?));
            }
            let numbers: Vec<Option<usize>> = sides.iter().map(|s| run(f, s.1.edge)).collect();
            let n = sides.len();
            // From where a run starts or none is.
            let first = (0..n).find(|&k| numbers[k] != numbers[(k + n - 1) % n] || numbers[k].is_none()).unwrap_or(0);
            let mut uses = Vec::new();
            let mut k = 0;
            while k < n {
                let (c, side) = sides[(first + k) % n];
                let number = numbers[(first + k) % n];
                let Some(i) = number else {
                    uses.extend(self.sides(out, side.edge, side.reversed)?);
                    k += 1;
                    continue;
                };
                let long = (k..n).take_while(|&j| numbers[(first + j) % n] == number).count();
                let last = sides[(first + k + long - 1) % n].0;
                uses.extend(chain(i, [self.from.coedge_start(c)?, self.from.coedge_end(last)?])?);
                k += long;
            }
            loops.push(out.add_loop(&uses)?);
        }
        let (Some(&outer), Some(inner)) = (loops.first(), loops.get(1..)) else { return Err(BrepError::topology("a face without a loop")) };
        out.add_face(face.surface, face.same_sense, outer, inner)
    }

    /// Every face but those of `dropped`, with `new` in the shell they were in, as solids.
    pub fn finish(
        mut self,
        out: &mut Brep,
        dropped: &[FaceId],
        new: Vec<FaceId>,
        run: &dyn Fn(FaceId, EdgeId) -> Option<usize>,
        chain: Chain,
    ) -> Result<()> {
        for s in self.from.solid_ids() {
            let mut shells = Vec::new();
            for &shell in &self.from.solid(s)?.shells {
                let mut list = Vec::new();
                let mut here = false;
                for &f in &self.from.shell(shell)?.faces {
                    if dropped.contains(&f) {
                        here = true;
                    } else {
                        list.push(self.face(out, f, run, chain)?);
                    }
                }
                if here {
                    list.extend(&new);
                }
                shells.push(out.add_shell(&list)?);
            }
            out.add_solid(&shells)?;
        }
        Ok(())
    }
}
