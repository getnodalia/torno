// SPDX-License-Identifier: MIT OR Apache-2.0
//! From the faces of the result to a B-rep: seams, loops, shells and solids.

use super::cells::{Region, Sets};
use super::scene::{Face, Faces, Rim, Scene};
use super::seam;
use super::sheet::Sheet;
use crate::error::{BrepError, Result};
use crate::math::Point3;
use crate::surface::Surface;
use crate::topology::{Brep, EdgeId, FaceId, VertexId};
use crate::uv::{curve_run, loop_uv};
use std::collections::{BTreeMap, HashMap};

/// Chords at which a boundary is sampled to tell outer boundaries from holes, the first that shows one outer
/// boundary deciding: a thin face has no area at all when it is sampled too coarsely.
const CHORDS: [f64; 4] = [1.0e-2, 3.0e-4, 1.0e-5, 3.0e-7];

/// Build the B-rep of the result.
pub(super) fn assemble(scene: &Scene, faces: &[Region], mut sheet: Sheet) -> Result<Brep> {
    sheet.merge_runs();
    let mut surfaces = Vec::with_capacity(faces.len());
    let mut starts = Vec::with_capacity(faces.len());
    for (f, region) in faces.iter().enumerate() {
        let on = &scene.records[region.record];
        let surface = seam::surface_for(&sheet, &sheet.rings(f), on)?;
        starts.push(seam::close(&mut sheet, f, &surface, on, region.up, scene.tol)?);
        surfaces.push(surface);
    }
    let mut out = Brep::new();
    let edges = add_edges(&mut out, &sheet)?;
    let mut ids: Vec<FaceId> = Vec::with_capacity(faces.len());
    for (f, (surface, region)) in surfaces.into_iter().zip(faces).enumerate() {
        let mut rings = sheet.rings(f);
        for ring in &mut rings {
            if let Some(k) = ring.iter().position(|&i| starts[f] == Some(i)) {
                ring.rotate_left(k);
            }
        }
        let outer = outer_ring(&sheet, &surface, region.up, &rings)?;
        rings.swap(0, outer);
        let mut loops = Vec::with_capacity(rings.len());
        for ring in &rings {
            let mut uses = Vec::with_capacity(ring.len());
            for &i in ring {
                uses.push(edges[i].ok_or_else(|| BrepError::topology("a side of the result has no edge"))?);
            }
            loops.push(out.add_loop(&uses)?);
        }
        let (outer, holes) = loops.split_first().ok_or_else(|| BrepError::topology("a face of the result has no boundary"))?;
        ids.push(out.add_face(surface, region.up, *outer, holes)?);
    }
    for shells in group_shells(scene, faces, &sheet, &out, &ids)? {
        let mut shell_ids = Vec::new();
        for shell in shells {
            let list: Vec<FaceId> = shell.iter().map(|&f| ids[f]).collect();
            shell_ids.push(out.add_shell(&list)?);
        }
        out.add_solid(&shell_ids)?;
    }
    Ok(out)
}

/// The edge of every side and whether the side runs against it.
fn add_edges(out: &mut Brep, sheet: &Sheet) -> Result<Vec<Option<(EdgeId, bool)>>> {
    let corner = sheet.corners();
    let mut vertices: HashMap<usize, VertexId> = HashMap::new();
    let mut edges: Vec<Option<(EdgeId, bool)>> = vec![None; sheet.sides.len()];
    for (i, s) in sheet.sides.iter().enumerate().filter(|(_, s)| s.alive && s.forward) {
        let mut vertex = |out: &mut Brep, side: usize, point: usize| -> Result<VertexId> {
            if let Some(&v) = vertices.get(&corner[side]) {
                return Ok(v);
            }
            let v = out.add_vertex(sheet.points[point])?;
            vertices.insert(corner[side], v);
            Ok(v)
        };
        let (start, end) = (vertex(out, i, s.from)?, vertex(out, s.next, s.to)?);
        let e = out.add_edge(s.span.curve.clone(), s.span.t0, s.span.t1, start, end)?;
        edges[i] = Some((e, false));
        edges[s.mate] = Some((e, true));
    }
    Ok(edges)
}

/// Which of the rings is the outer boundary of a face.
fn outer_ring(sheet: &Sheet, surface: &Surface, up: bool, rings: &[Vec<usize>]) -> Result<usize> {
    if rings.len() == 1 {
        return Ok(0);
    }
    for chord in CHORDS {
        let mut found = Vec::new();
        for (k, ring) in rings.iter().enumerate() {
            let mut points: Vec<Point3> = Vec::new();
            for &i in ring {
                let s = &sheet.sides[i];
                points.extend(curve_run(&s.span.curve, s.span.t0, s.span.t1, !s.forward, sheet.points[s.from], chord)?);
            }
            if points.len() < 2 {
                continue;
            }
            let uv = loop_uv(surface, &points, up)?;
            if (uv.signed_area() > 0.0) == up && uv.signed_area() != 0.0 {
                found.push(k);
            }
        }
        if let [one] = found[..] {
            return Ok(one);
        }
    }
    Err(BrepError::topology("a face of the result has no single outer boundary"))
}

/// The faces of each shell of each solid, the outer shell first.
fn group_shells(scene: &Scene, faces: &[Region], sheet: &Sheet, out: &Brep, ids: &[FaceId]) -> Result<Vec<Vec<Vec<usize>>>> {
    let mut sets = Sets::new(faces.len());
    let mut rims: Vec<Vec<Rim>> = vec![Vec::new(); faces.len()];
    for (i, s) in sheet.sides.iter().enumerate().filter(|(_, s)| s.alive) {
        sets.join(s.face, sheet.sides[s.mate].face);
        if !sheet.is_seam(i) {
            let ends = if s.forward { [s.from, s.to] } else { [s.to, s.from] };
            rims[s.face].push(Rim { span: s.span.clone(), forward: s.forward, ends: ends.map(|e| sheet.points[e]), bounds: s.span.bounds() });
        }
    }
    let mut shells: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for f in 0..faces.len() {
        shells.entry(sets.find(f)).or_default().push(f);
    }
    let (mut solids, mut voids) = (Vec::new(), Vec::new());
    for shell in shells.into_values() {
        let mut volume = 0.0;
        for &f in &shell {
            volume += crate::mass::face_integrals(out, ids[f])?.volume;
        }
        if volume > 0.0 { solids.push((volume, vec![shell])) } else { voids.push(shell) }
    }
    // A void belongs to the smallest solid around it.
    solids.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut outer: Vec<Faces> = Vec::new();
    if !voids.is_empty() {
        for (_, shells) in &solids {
            let shape = |&f: &usize| Face::new(faces[f].record, faces[f].up, std::mem::take(&mut rims[f]), &scene.records[faces[f].record]);
            outer.push(Faces::new(shells[0].iter().map(shape).collect(), scene.records.len()));
        }
    }
    for void in voids {
        let probe = faces[void[0]].probe;
        let mut home = None;
        for (k, solid) in outer.iter().enumerate() {
            if scene.inside(probe, solid)? {
                home = Some(k);
                break;
            }
        }
        let k = home.ok_or_else(|| BrepError::topology("a void of the result is in no solid"))?;
        solids[k].1.push(void);
    }
    Ok(solids.into_iter().map(|(_, shells)| shells).collect())
}
