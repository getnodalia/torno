// SPDX-License-Identifier: MIT OR Apache-2.0
//! A B-rep of the file: curves, surfaces and the records that tie them.

use crate::budget::Budget;
use crate::chunk::{ANONYMOUS, Reader, Result};
use crate::curve::{self, Curve};
use crate::shape::{Edge, Face, Loop, Shape, turned};
use crate::surface::{self, Surface};

/// The versions of a file that change what a record holds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Versions {
    pub archive: u32,
    pub opennurbs: u32,
}

impl Versions {
    /// Edges and trims have a parameter range of their own.
    fn own_interval(self) -> bool {
        self.archive >= 3 && self.opennurbs >= 200_206_180
    }
}

/// The objects of an array; an absent or unreadable one is kept in its place with the reason.
fn objects<T>(r: &mut Reader, budget: &mut Budget, read: impl Fn(&[u8; 16], &mut Reader, &mut Budget) -> Result<T>) -> Result<Vec<Result<T>>> {
    let mut a = r.expect(ANONYMOUS)?;
    if a.version()?.0 != 1 {
        return Err("an array of objects of an unknown version".to_owned());
    }
    let n = a.count(4)?;
    budget.records(n)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(if a.i32()? == 0 {
            Err("a part of it is missing from the file".to_owned())
        } else {
            match a.object()? {
                Some((id, mut data)) => read(&id, &mut data, budget),
                None => Err("a part of it is missing from the file".to_owned()),
            }
        });
    }
    Ok(out)
}

/// The records of an array, and the reader left after them. `None` for a deleted record.
fn records<'a, T>(
    r: &mut Reader<'a>,
    budget: &mut Budget,
    size: usize,
    mut read: impl FnMut(&mut Reader<'a>, &mut Budget) -> Result<T>,
) -> Result<Vec<Option<T>>> {
    let mut a = r.expect(ANONYMOUS)?;
    if a.version()?.0 != 1 {
        return Err("an array of records of an unknown version".to_owned());
    }
    let n = a.count(size)?;
    budget.records(n)?;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let index = a.i32()?;
        let record = read(&mut a, budget)?;
        out.push(match index {
            -1 => None,
            k if usize::try_from(k) == Ok(i) => Some(record),
            _ => return Err("records out of order".to_owned()),
        });
    }
    Ok(out)
}

fn index(i: i32) -> Result<usize> {
    usize::try_from(i).map_err(|_| "a reference to a part that is not there".to_owned())
}

fn get<T>(list: &[Option<T>], i: i32) -> Result<&T> {
    list.get(index(i)?).and_then(Option::as_ref).ok_or_else(|| "a reference to a part that is not there".to_owned())
}

fn part<T>(list: &[Result<T>], i: i32) -> Result<&T> {
    list.get(index(i)?).ok_or("a reference to a part that is not there")?.as_ref().map_err(Clone::clone)
}

struct EdgeRecord {
    curve: i32,
    reversed: bool,
    part: [f64; 2],
    vertices: [i32; 2],
    tolerance: f64,
}

struct TrimRecord {
    edge: i32,
    reversed: bool,
    kind: i32,
}

/// A tolerance of the file, which may be unset.
fn tolerance(r: &mut Reader) -> Result<f64> {
    let t = r.f64()?;
    Ok(if t > 0.0 && t < 1.0e6 { t } else { 0.0 })
}

pub(crate) fn read(r: &mut Reader, versions: Versions, budget: &mut Budget) -> Result<Shape> {
    let (major, minor) = r.version()?;
    match major {
        3 => {}
        2 => return Err("it was written by Rhino 2, whose B-reps are not supported yet".to_owned()),
        _ => return Err("a B-rep of an unknown version".to_owned()),
    }
    // Curves in the parameter space of the faces: the kernel makes its own.
    r.expect(ANONYMOUS)?;
    let curves: Vec<Result<Curve>> = objects(r, budget, |id, data, budget| curve::data_of(id, data, 0, budget))?;
    let surfaces: Vec<Result<Surface>> = objects(r, budget, |id, data, budget| surface::data_of(id, data, 0, budget))?;

    let mut shape = Shape::default();
    let vertices = records(r, budget, 40, |r, _| {
        let point = r.point()?;
        r.indices()?;
        Ok((point, tolerance(r)?))
    })?;
    let mut vertex_of = Vec::with_capacity(vertices.len());
    for v in &vertices {
        vertex_of.push(v.map(|(p, t)| {
            shape.tolerance = shape.tolerance.max(t);
            shape.vertices.push(p);
            shape.vertices.len() - 1
        }));
    }
    let edges = records(r, budget, 48, |r, _| {
        let curve = r.i32()?;
        let reversed = r.i32()? != 0;
        let part = r.interval()?;
        let vertices = [r.i32()?, r.i32()?];
        r.indices()?;
        let tolerance = tolerance(r)?;
        if versions.own_interval() {
            r.skip(16)?;
        }
        Ok(EdgeRecord { curve, reversed, part, vertices, tolerance })
    })?;
    let trims = records(r, budget, 112, |r, _| {
        r.skip(4 + 16)?;
        let edge = r.i32()?;
        r.skip(8)?;
        let reversed = r.i32()? != 0;
        let kind = r.i32()?;
        // Iso flag, loop, two tolerances; then what only reparameterising needs.
        r.skip(4 + 4 + 16 + 64)?;
        Ok(TrimRecord { edge, reversed, kind })
    })?;
    let loops = records(r, budget, 16, |r, _| {
        let trims = r.indices()?;
        let kind = r.i32()?;
        r.i32()?;
        Ok((trims, kind))
    })?;
    let faces = records(r, budget, 20, |r, _| {
        let loops = r.indices()?;
        let surface = r.i32()?;
        let reversed = r.i32()? != 0;
        r.i32()?;
        Ok((loops, surface, reversed))
    })?;
    let mut solid = 0;
    if minor >= 2 && versions.opennurbs >= 20_021_002 {
        // A hint only: whatever goes wrong in what comes after the faces leaves it unknown.
        solid = (|| -> Result<i32> {
            r.skip(48)?;
            r.chunk()?;
            r.chunk()?;
            r.i32()
        })()
        .unwrap_or(0);
    }

    let mut edge_of: Vec<Option<usize>> = vec![None; edges.len()];
    for face in faces.iter().flatten() {
        let (face_loops, surface, reversed) = face;
        let surface = part(&surfaces, *surface)?.clone();
        budget.points(surface.size())?;
        let mut outlines: Vec<(bool, Loop)> = Vec::new();
        for &l in face_loops {
            let (loop_trims, kind) = get(&loops, l)?;
            if *kind >= 3 {
                continue;
            }
            budget.records(loop_trims.len())?;
            let mut outline = Loop::new();
            for &t in loop_trims {
                let trim = get(&trims, t)?;
                // A singular trim is a side of the surface collapsed to a point: no edge.
                if trim.edge < 0 || trim.kind == 4 {
                    continue;
                }
                let at = index(trim.edge)?;
                let made = match edge_of.get(at).copied().flatten() {
                    Some(e) => e,
                    None => {
                        let record = get(&edges, trim.edge)?;
                        let curve = part(&curves, record.curve)?;
                        budget.points(curve.size())?;
                        let mut piece = curve.piece(record.part[0], record.part[1])?;
                        if record.reversed {
                            piece = piece.reversed()?;
                        }
                        let vertex = |i: i32| {
                            vertex_of.get(index(i)?).copied().flatten().ok_or_else(|| "an edge ends at a vertex that is not there".to_owned())
                        };
                        let edge = Edge { piece, start: vertex(record.vertices[0])?, end: vertex(record.vertices[1])? };
                        shape.tolerance = shape.tolerance.max(record.tolerance);
                        shape.edges.push(edge);
                        let e = shape.edges.len() - 1;
                        if let Some(slot) = edge_of.get_mut(at) {
                            *slot = Some(e);
                        }
                        e
                    }
                };
                outline.push((made, trim.reversed));
            }
            if outline.is_empty() {
                continue;
            }
            // Loops are given as seen along the surface's own normal.
            if *reversed {
                turned(&mut outline);
            }
            outlines.push((*kind == 1, outline));
        }
        outlines.sort_by_key(|(outer, _)| !outer);
        if outlines.is_empty() {
            return Err("a face without a boundary".to_owned());
        }
        shape.faces.push(Face { surface, flip: *reversed, loops: outlines.into_iter().map(|(_, l)| l).collect() });
    }
    if shape.faces.is_empty() {
        return Err("it has no faces".to_owned());
    }
    // A solid says which way its faces point; one that points inward is turned here.
    shape.oriented = solid == 1 || solid == 2;
    if solid == 2 {
        shape.faces.iter_mut().for_each(Face::turn_inside_out);
    }
    Ok(shape)
}
