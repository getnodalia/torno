// SPDX-License-Identifier: MIT OR Apache-2.0
//! From the faces of the result to a B-rep: giving each fan of faces its own vertex, merging
//! straight runs of edges, sorting shells into solids.

use super::arrange::{Region, Sets};
use super::planar::{Polygon, Scene};
use crate::curve::{Curve, Line};
use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec3};
use crate::surface::Surface;
use crate::topology::{Brep, EdgeId, FaceId, VertexId};
use std::collections::{BTreeMap, HashMap};

/// One side of one face: a directed segment with the face on its left, seen from outside.
#[derive(Debug, Clone)]
struct Side {
    face: usize,
    ring: usize,
    from: usize,
    to: usize,
    next: usize,
    prev: usize,
    /// The side of the neighbouring face that runs the other way along the same segment.
    mate: usize,
    /// The points merged out of the middle of this side.
    merged: Vec<usize>,
    alive: bool,
}

/// Build the B-rep of the result from its faces and the pairing of their uses of segments.
pub(super) fn assemble(scene: &Scene, faces: &[Region], mates: &[usize]) -> Result<Brep> {
    let mut sides = list_sides(faces, mates)?;
    let mut corner = corners(&sides);
    merge_straight_runs(scene, &mut corner, &mut sides);
    let solids = group_shells(scene, faces, &sides)?;
    build(scene, faces, &sides, &corner, &solids)
}

fn list_sides(faces: &[Region], mates: &[usize]) -> Result<Vec<Side>> {
    let mut sides = Vec::new();
    let mut side_of: HashMap<usize, usize> = HashMap::new();
    let mut uses = Vec::new();
    for (face, region) in faces.iter().enumerate() {
        for (ring, (points, ring_uses)) in region.polygon.loops.iter().zip(&region.uses).enumerate() {
            let (base, n) = (sides.len(), points.len());
            for (i, (&from, &u)) in points.iter().zip(ring_uses).enumerate() {
                let (next, prev) = (base + (i + 1) % n, base + (i + n - 1) % n);
                side_of.insert(u, sides.len());
                uses.push(u);
                sides.push(Side { face, ring, from, to: points[(i + 1) % n], next, prev, mate: 0, merged: Vec::new(), alive: true });
            }
        }
    }
    for (s, u) in sides.iter_mut().zip(uses) {
        s.mate = *side_of.get(&mates[u]).ok_or_else(|| BrepError::topology("a side of the result has no neighbour"))?;
    }
    Ok(sides)
}

/// For every side, the vertex it starts at. The sides that start at one point share a vertex only
/// when their faces are joined through edges around it, so each vertex has one fan of faces.
fn corners(sides: &[Side]) -> Vec<usize> {
    let mut sets = Sets::new(sides.len());
    for (i, s) in sides.iter().enumerate() {
        // This side starts where its mate ends.
        sets.join(i, sides[s.mate].next);
    }
    (0..sides.len()).map(|i| sets.find(i)).collect()
}

/// Remove the vertices where just two edges meet in a straight line.
fn merge_straight_runs(scene: &Scene, corner: &mut [usize], sides: &mut [Side]) {
    let mut degree = vec![0usize; sides.len()];
    // How often a face passes a point, counting every loop.
    let mut passes: HashMap<(usize, usize), usize> = HashMap::new();
    for (i, s) in sides.iter().enumerate() {
        degree[corner[i]] += 1;
        *passes.entry((s.face, s.from)).or_insert(0) += 1;
    }
    for i in 0..sides.len() {
        let mate = sides[i].mate;
        let (before, after) = (sides[i].prev, sides[mate].next);
        // `before` then `i` on one face; `mate` then `after` on the other.
        if !sides[i].alive || degree[corner[i]] != 2 || sides[before].mate != after {
            continue;
        }
        // Where a face touches itself, its boundary has to keep the point on both passes.
        if [i, mate].iter().any(|&k| passes.get(&(sides[k].face, sides[i].from)) != Some(&1)) {
            continue;
        }
        // A loop never drops below three sides.
        if sides[sides[i].next].next == before || sides[sides[after].next].next == mate {
            continue;
        }
        let middle: Vec<usize> = [&sides[before].merged[..], &[sides[i].from], &sides[i].merged].concat();
        let (p, q) = (scene.pool.at(sides[before].from), scene.pool.at(sides[i].to));
        if !middle.iter().all(|&m| between(scene.pool.at(m), p, q, scene.tol)) {
            continue;
        }
        // `before` and `after` take over the whole run.
        let (next, prev) = (sides[i].next, sides[mate].prev);
        (sides[before].to, sides[before].next, sides[next].prev) = (sides[i].to, next, before);
        (sides[after].from, sides[after].prev, sides[prev].next) = (sides[mate].from, prev, after);
        corner[after] = corner[mate];
        (sides[before].merged, sides[after].merged) = (middle.clone(), middle);
        (sides[i].alive, sides[mate].alive) = (false, false);
    }
}

/// Whether `m` lies on the segment `pq`, clear of its ends.
fn between(m: Point3, p: Point3, q: Point3, tol: f64) -> bool {
    let d = q - p;
    let len2 = d.dot(d);
    let t = (m - p).dot(d) / len2;
    t > 0.0 && t < 1.0 && m.distance(p + d * t) <= tol
}

/// The faces of each shell of each solid, the outer shell first.
fn group_shells(scene: &Scene, faces: &[Region], sides: &[Side]) -> Result<Vec<Vec<Vec<usize>>>> {
    let mut sets = Sets::new(faces.len());
    for s in sides {
        sets.join(s.face, sides[s.mate].face);
    }
    let mut shells: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for f in 0..faces.len() {
        shells.entry(sets.find(f)).or_default().push(f);
    }
    // Heights are measured from a point of the result, so a part far from the origin loses nothing.
    let origin = faces.first().map_or(Vec3::ZERO, |f| f.probe);
    let volume = |shell: &[usize]| -> f64 {
        shell
            .iter()
            .map(|&f| {
                let p = &faces[f].polygon;
                let height = -scene.planes[p.plane].height(origin) * if p.up { 1.0 } else { -1.0 };
                height * p.area() / 3.0
            })
            .sum()
    };
    let (mut solids, mut voids) = (Vec::new(), Vec::new());
    for shell in shells.into_values() {
        let v = volume(&shell);
        if v > 0.0 { solids.push((v, vec![shell])) } else { voids.push(shell) }
    }
    // A void belongs to the smallest solid around it.
    solids.sort_by(|a, b| a.0.total_cmp(&b.0));
    for void in voids {
        let probe = faces[void[0]].probe;
        let mut home = None;
        for (k, (_, shells)) in solids.iter().enumerate() {
            let outer: Vec<&Polygon> = shells[0].iter().map(|&f| &faces[f].polygon).collect();
            if scene.inside(probe, &outer)? {
                home = Some(k);
                break;
            }
        }
        let k = home.ok_or_else(|| BrepError::topology("a void of the result is in no solid"))?;
        solids[k].1.push(void);
    }
    Ok(solids.into_iter().map(|(_, shells)| shells).collect())
}

fn build(scene: &Scene, faces: &[Region], sides: &[Side], corner: &[usize], solids: &[Vec<Vec<usize>>]) -> Result<Brep> {
    let mut out = Brep::new();
    let mut vertices: HashMap<usize, VertexId> = HashMap::new();
    let mut edges: Vec<Option<(EdgeId, bool)>> = vec![None; sides.len()];
    let mut rings: Vec<Vec<Option<usize>>> = faces.iter().map(|f| vec![None; f.polygon.loops.len()]).collect();
    for (i, s) in sides.iter().enumerate().filter(|(_, s)| s.alive) {
        rings[s.face][s.ring].get_or_insert(i);
        if edges[i].is_some() {
            continue;
        }
        let mut ends = [None; 2];
        for (slot, k) in ends.iter_mut().zip([i, s.next]) {
            *slot = Some(match vertices.get(&corner[k]) {
                Some(&v) => v,
                None => {
                    let v = out.add_vertex(scene.pool.at(sides[k].from))?;
                    vertices.insert(corner[k], v);
                    v
                }
            });
        }
        let [Some(start), Some(end)] = ends else { continue };
        let (line, length) = Line::through(scene.pool.at(s.from), scene.pool.at(s.to))?;
        let e = out.add_edge(Curve::Line(line), 0.0, length, start, end)?;
        edges[i] = Some((e, false));
        edges[s.mate] = Some((e, true));
    }
    let mut ids: Vec<Option<FaceId>> = vec![None; faces.len()];
    for (f, region) in faces.iter().enumerate() {
        let mut loops = Vec::new();
        for start in &rings[f] {
            let start = start.ok_or_else(|| BrepError::topology("a boundary of the result vanished"))?;
            let mut uses = Vec::new();
            let mut i = start;
            loop {
                uses.push(edges[i].ok_or_else(|| BrepError::topology("a side of the result has no edge"))?);
                i = sides[i].next;
                if i == start {
                    break;
                }
            }
            loops.push(out.add_loop(&uses)?);
        }
        let Some((outer, holes)) = loops.split_first() else { continue };
        let plane = scene.planes[region.polygon.plane].plane;
        ids[f] = Some(out.add_face(Surface::Plane(plane), region.polygon.up, *outer, holes)?);
    }
    for shells in solids {
        let mut shell_ids = Vec::new();
        for shell in shells {
            let list: Vec<FaceId> = shell.iter().filter_map(|&f| ids[f]).collect();
            shell_ids.push(out.add_shell(&list)?);
        }
        out.add_solid(&shell_ids)?;
    }
    Ok(out)
}
