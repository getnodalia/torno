// SPDX-License-Identifier: MIT OR Apache-2.0
//! A shape of the file as B-reps of the kernel: one for each solid and for each sheet.

use crate::budget::Budget;
use crate::chunk::Result;
use crate::shape::{Face, Shape};
use crate::surface::Surface;
use nodalia_brep::check::Severity;
use nodalia_brep::math::Vec3;
use nodalia_brep::surface::Surface as KernelSurface;
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::{Brep, EdgeId, LoopId, ShellId, VertexId};
use nodalia_brep::{Tolerance, mass};
use std::collections::HashMap;

/// One solid or one sheet.
#[derive(Debug)]
pub(crate) struct Converted {
    pub brep: Brep,
    /// Why a body that looks closed is not a solid.
    pub doubt: Option<&'static str>,
    /// The first fault the kernel finds in it.
    pub fault: Option<String>,
}

fn kernel<T>(r: nodalia_brep::Result<T>) -> Result<T> {
    r.map_err(|e| e.to_string())
}

/// The kernel takes no vertex farther from the origin than this, and no surface should be.
const FARTHEST: f64 = 1.0e9;
/// The widest tolerance a body is checked with, in millimetres.
const LOOSEST: f64 = 1.0;

/// How far apart the file's edges and vertices are, and the tolerance its bodies are checked with.
#[derive(Clone, Copy)]
struct Tolerances {
    gap: f64,
    linear: f64,
}

/// A surface of the kernel, and whether its natural normal is that of the file's surface.
struct Made {
    surface: KernelSurface,
    agrees: bool,
}

/// Compares the two natural normals at a few places.
fn agrees(file: &Surface, surface: &KernelSurface) -> Result<bool> {
    let [u, v] = file.domain();
    let mut vote = 0i32;
    for (a, b) in [(0.37, 0.61), (0.71, 0.29), (0.13, 0.47), (0.53, 0.83), (0.89, 0.11), (0.5, 0.5), (0.23, 0.97)] {
        let (p, du, dv) = file.eval(u[0] + (u[1] - u[0]) * a, v[0] + (v[1] - v[0]) * b);
        let Some(n) = du.cross(dv).normalized() else { continue };
        let Ok(at) = surface.parameters(p, None) else { continue };
        let Some(m) = surface.normal(at.x, at.y) else { continue };
        let cos = n.dot(m);
        // Away from the surface, or across it: this place tells nothing.
        if cos.abs() < 0.5 {
            continue;
        }
        vote += if cos > 0.0 { 1 } else { -1 };
        if vote.abs() >= 2 {
            break;
        }
    }
    if vote == 0 { Err("a surface whose side cannot be told".to_owned()) } else { Ok(vote > 0) }
}

fn made(surface: &Surface, budget: &mut Budget) -> Result<Made> {
    let made = surface.made(budget)?;
    let agrees = match made.agrees {
        Some(a) => a,
        None => agrees(surface, &made.surface)?,
    };
    Ok(Made { surface: made.surface, agrees })
}

/// The B-rep of the faces of each shell; a solid of them all when `solid`.
fn build(shape: &Shape, faces: &[Face], made: &[Made], shells: &[&[usize]], solid: bool) -> Result<(Brep, Vec<ShellId>)> {
    let mut brep = Brep::new();
    let mut vertices: HashMap<usize, VertexId> = HashMap::new();
    let mut edges: HashMap<usize, EdgeId> = HashMap::new();
    let mut shell_ids = Vec::with_capacity(shells.len());
    for shell in shells {
        let mut face_ids = Vec::with_capacity(shell.len());
        for &f in *shell {
            let (Some(face), Some(made)) = (faces.get(f), made.get(f)) else { return Err("a face that is not there".to_owned()) };
            let mut loops: Vec<LoopId> = Vec::with_capacity(face.loops.len());
            for outline in &face.loops {
                let mut uses = Vec::with_capacity(outline.len());
                for &(e, reversed) in outline {
                    let id = match edges.get(&e) {
                        Some(&id) => id,
                        None => {
                            let edge = shape.edges.get(e).ok_or("an edge that is not there")?;
                            let mut vertex = |v: usize, brep: &mut Brep| -> Result<VertexId> {
                                if let Some(&id) = vertices.get(&v) {
                                    return Ok(id);
                                }
                                let id = kernel(brep.add_vertex(*shape.vertices.get(v).ok_or("a vertex that is not there")?))?;
                                vertices.insert(v, id);
                                Ok(id)
                            };
                            let (start, end) = (vertex(edge.start, &mut brep)?, vertex(edge.end, &mut brep)?);
                            let (curve, t0, t1) = edge.piece.kernel()?;
                            let id = kernel(brep.add_edge(curve, t0, t1, start, end))?;
                            edges.insert(e, id);
                            id
                        }
                    };
                    uses.push((id, reversed));
                }
                loops.push(kernel(brep.add_loop(&uses))?);
            }
            let (&outer, inner) = loops.split_first().ok_or("a face without a boundary")?;
            face_ids.push(kernel(brep.add_face(made.surface.clone(), made.agrees != face.flip, outer, inner))?);
        }
        shell_ids.push(kernel(brep.add_shell(&face_ids))?);
    }
    if solid {
        kernel(brep.add_solid(&shell_ids))?;
    }
    Ok((brep, shell_ids))
}

/// Faces that share edges, each group in the order of the file.
fn pieces(faces: &[Face], edges: usize) -> Vec<Vec<usize>> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while let Some(&p) = parent.get(i) {
            if p == i {
                break;
            }
            let above = parent.get(p).copied().unwrap_or(p);
            parent[i] = above;
            i = above;
        }
        i
    }
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    let mut first: Vec<Option<usize>> = vec![None; edges];
    for (f, face) in faces.iter().enumerate() {
        for &(e, _) in face.loops.iter().flatten() {
            match first.get(e).copied().flatten() {
                Some(g) => {
                    let (a, b) = (root(&mut parent, f), root(&mut parent, g));
                    if a != b {
                        parent[a.max(b)] = a.min(b);
                    }
                }
                None => {
                    if let Some(slot) = first.get_mut(e) {
                        *slot = Some(f);
                    }
                }
            }
        }
    }
    let mut at: HashMap<usize, usize> = HashMap::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    for f in 0..faces.len() {
        let r = root(&mut parent, f);
        let i = *at.entry(r).or_insert_with(|| {
            out.push(Vec::new());
            out.len() - 1
        });
        out[i].push(f);
    }
    out
}

/// Whether the faces close up with no edge left over, or why they do not.
fn closed(faces: &[Face], group: &[usize]) -> (bool, Option<&'static str>) {
    let mut uses: HashMap<usize, (usize, usize)> = HashMap::new();
    for &f in group {
        for &(e, reversed) in faces.get(f).iter().flat_map(|f| f.loops.iter().flatten()) {
            let count = uses.entry(e).or_default();
            if reversed {
                count.1 += 1;
            } else {
                count.0 += 1;
            }
        }
    }
    if uses.values().any(|&(a, b)| a + b > 2) {
        (false, Some("more than two faces meet at an edge"))
    } else if uses.values().any(|&(a, b)| a + b < 2) {
        (false, None)
    } else if uses.values().any(|&(a, b)| a != b) {
        (false, Some("neighbouring faces are turned against each other"))
    } else {
        (true, None)
    }
}

/// The box around a shell's mesh, for telling a void from a solid turned inside out.
fn bounds(brep: &Brep, size: f64) -> Option<[Vec3; 2]> {
    let mesh = [1.0e-3, 1.0e-2, 5.0e-2].into_iter().find_map(|share| tessellate(brep, (size * share).max(1.0e-4)).ok())?;
    let first = *mesh.vertices.first()?;
    Some(mesh.vertices.iter().fold([first, first], |[lo, hi], &p| {
        [Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)), Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z))]
    }))
}

fn within(inner: &[Vec3; 2], outer: &[Vec3; 2]) -> bool {
    let (a, b) = (inner[0] - outer[0], outer[1] - inner[1]);
    [a.x, a.y, a.z, b.x, b.y, b.z].iter().all(|&d| d >= 0.0)
}

/// How far edges end from their vertices.
fn gap(shape: &Shape) -> f64 {
    let ends = shape.edges.iter().flat_map(|e| [(e.piece.start(), e.start), (e.piece.end(), e.end)]);
    ends.filter_map(|(p, v)| shape.vertices.get(v).map(|q| p.distance(*q))).fold(0.0, f64::max)
}

/// The tolerance a shape is checked with: what its edges and vertices need, else the model's, but never so loose
/// that it swallows the shape's shortest edge.
fn linear(shape: &Shape, model: f64, gap: f64) -> f64 {
    let ends = shape.edges.iter().filter(|e| e.start != e.end);
    let shortest = ends.filter_map(|e| Some(shape.vertices.get(e.start)?.distance(*shape.vertices.get(e.end)?))).fold(f64::INFINITY, f64::min);
    (2.0 * model).min(shortest / 2.0).max(2.0 * shape.tolerance.max(gap)).clamp(1.0e-6, LOOSEST)
}

/// The closed pieces as solids, each the list of its shells: those inside out are turned the right way, and a void
/// is listed with the solid around it.
fn solids(shape: &Shape, faces: &mut [Face], made: &[Made], groups: &[Vec<usize>]) -> Vec<Result<Vec<usize>>> {
    // One piece whose faces are known to point outward needs no measuring, which is slow on curved faces.
    if shape.oriented && groups.len() == 1 {
        return vec![Ok(vec![0])];
    }
    let volumes: Vec<Result<(Brep, Option<f64>)>> = groups
        .iter()
        .map(|g| {
            let (brep, shells) = build(shape, faces, made, &[g], false)?;
            let volume = shells.first().and_then(|&s| mass::shell_volume(&brep, s).ok());
            Ok((brep, volume))
        })
        .collect();
    let inside_out = |i: usize| matches!(volumes.get(i), Some(Ok((_, Some(v)))) if *v < 0.0);
    let mut voids: Vec<Vec<usize>> = vec![Vec::new(); groups.len()];
    let mut taken = vec![false; groups.len()];
    if groups.len() > 1 && (0..groups.len()).any(inside_out) {
        let first = shape.vertices.first().copied().unwrap_or(Vec3::ZERO);
        let size = shape.vertices.iter().map(|p| p.distance(first)).fold(1.0, f64::max);
        let boxes: Vec<Option<[Vec3; 2]>> = volumes.iter().map(|v| v.as_ref().ok().and_then(|(b, _)| bounds(b, size))).collect();
        let extent = |b: &[Vec3; 2]| (b[1] - b[0]).norm();
        for i in (0..groups.len()).filter(|&i| inside_out(i)) {
            let Some(Some(inner)) = boxes.get(i) else { continue };
            // The smallest solid around it.
            let around = (0..groups.len())
                .filter(|&j| !inside_out(j))
                .filter_map(|j| boxes.get(j).copied().flatten().map(|b| (j, b)))
                .filter(|(_, b)| within(inner, b))
                .min_by(|a, b| extent(&a.1).total_cmp(&extent(&b.1)));
            if let Some((j, _)) = around {
                voids[j].push(i);
                taken[i] = true;
            }
        }
    }
    let mut out = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        if taken[i] {
            continue;
        }
        match volumes.get(i) {
            Some(Err(why)) => {
                out.push(Err(why.clone()));
                continue;
            }
            Some(Ok((_, Some(v)))) if *v < 0.0 => {
                for &f in group {
                    if let Some(face) = faces.get_mut(f) {
                        face.turn_inside_out();
                    }
                }
            }
            _ => {}
        }
        let mut shells = vec![i];
        shells.extend(&voids[i]);
        out.push(Ok(shells));
    }
    out
}

/// The bodies of a shape. A part that cannot be converted is an error of its own.
pub(crate) fn bodies(shape: &Shape, tolerance: f64, budget: &mut Budget) -> Result<Vec<Result<Converted>>> {
    if shape.reach() > FARTHEST {
        return Err("its geometry lies more than a thousand kilometres out".to_owned());
    }
    let mut faces = shape.faces.clone();
    let made = faces.iter().map(|f| made(&f.surface, budget)).collect::<Result<Vec<_>>>()?;
    let gap = gap(shape);
    let tolerance = Tolerances { gap, linear: linear(shape, tolerance, gap) };
    let mut out = Vec::new();
    let mut shut = Vec::new();
    for group in pieces(&faces, shape.edges.len()) {
        let (is_closed, doubt) = closed(&faces, &group);
        if is_closed {
            shut.push(group);
        } else {
            out.push(build(shape, &faces, &made, &[&group], false).map(|(brep, _)| checked(brep, true, tolerance, doubt)));
        }
    }
    for solid in solids(shape, &mut faces, &made, &shut) {
        out.push(solid.and_then(|shells| {
            let shells: Vec<&[usize]> = shells.iter().filter_map(|&i| shut.get(i).map(Vec::as_slice)).collect();
            let (brep, _) = build(shape, &faces, &made, &shells, true)?;
            let body = checked(brep, false, tolerance, None);
            // The file's word on which way the faces point was wrong.
            if shape.oriented && body.fault.as_ref().is_some_and(|f| f.contains("faces point inward")) {
                for &f in shells.iter().copied().flatten() {
                    if let Some(face) = faces.get_mut(f) {
                        face.turn_inside_out();
                    }
                }
                let (brep, _) = build(shape, &faces, &made, &shells, true)?;
                return Ok(checked(brep, false, tolerance, None));
            }
            Ok(body)
        }));
    }
    Ok(out)
}

/// What every open sheet has: no solid, edges with one face only, and counts that only fit a closed shell.
fn is_open(message: &str) -> bool {
    message.contains("no solid") || message.contains("used by 1 coedges") || message.contains("violates Euler")
}

/// A body with the first fault the kernel finds in it.
fn checked(brep: Brep, sheet: bool, tolerance: Tolerances, doubt: Option<&'static str>) -> Converted {
    // No tolerance covers such a gap, and the kernel's check of geometry that far apart can take minutes.
    if tolerance.gap > LOOSEST {
        let fault = Some(format!("an edge ends {:.3} mm away from its vertex", tolerance.gap));
        return Converted { brep, doubt, fault };
    }
    let report = brep.validate(&Tolerance::new(tolerance.linear, 1.0e-9).unwrap_or(Tolerance::DEFAULT));
    let mut errors = report.findings.iter().filter(|f| f.severity == Severity::Error).filter(|f| !(sheet && is_open(&f.message)));
    let fault = errors.next().map(|first| {
        let more = errors.count();
        if more == 0 { first.message.clone() } else { format!("{} (and {more} more)", first.message) }
    });
    Converted { brep, doubt, fault }
}
