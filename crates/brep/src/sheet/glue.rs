// SPDX-License-Identifier: MIT OR Apache-2.0
//! Torn corners: a bent strip with slanting ends, and solids put together along whole faces.
//!
//! The end of a strip that is cut slanting while it is flat becomes, bent, the surface of a line that turns about the
//! axis of the bend and moves along it evenly, a [`Helicoid`]. Booleans do not take those, but here they need not: a torn
//! bend shares whole faces with the panels on both sides, so the pieces are sewn together along them.

use super::{Bend, Rule, up};
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::helix::{Helicoid, Spiral};
use crate::math::{Frame, Point3, Vec2, Vec3};
use crate::surface::{Cylinder, Plane, Surface};
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, VertexId};

/// The bent strip. `frame` has the axis for its `z`, the way it turns, and its `x` from there to where the strip starts.
pub(super) fn torn_bend(bend: &Bend, rule: &Rule, frame: &Frame) -> Result<Brep> {
    if bend.radius <= 0.0 {
        return Err(BrepError::unsupported("a torn corner of bends without a radius"));
    }
    let (inner, outer) = (bend.radius, bend.radius + rule.thickness);
    let angle = bend.angle;
    // Heights and rises along the axis, of the lower end and the upper one.
    let [first, last] = [(0.0, -bend.past[0] / angle), (bend.length, bend.past[1] / angle)];
    let ends = if up(bend.along, 0.0).dot(frame.z) > 0.0 { [first, last] } else { [(-last.0, -last.1), (-first.0, -first.1)] };
    let point = |r: f64, u: f64, end: (f64, f64)| -> Point3 { frame.to_world(Vec3::new(r * u.cos(), r * u.sin(), end.0 + end.1 * u)) };
    let mut out = Brep::new();
    // By the end, the radius and the angle, the lesser one first.
    let mut corners: Vec<VertexId> = Vec::with_capacity(8);
    for end in ends {
        for r in [inner, outer] {
            for u in [0.0, angle] {
                corners.push(out.add_vertex(point(r, u, end))?);
            }
        }
    }
    let corner = |end: usize, r: usize, u: usize| corners[4 * end + 2 * r + u];
    let straight = |out: &mut Brep, a: VertexId, b: VertexId| -> Result<EdgeId> {
        let (line, length) = Line::through(out.vertex(a)?.point, out.vertex(b)?.point)?;
        out.add_edge(Curve::Line(line), 0.0, length, a, b)
    };
    let (mut round, mut out_of, mut along) = (Vec::new(), Vec::new(), Vec::new());
    for (e, end) in ends.into_iter().enumerate() {
        for (k, r) in [inner, outer].into_iter().enumerate() {
            let curve = if end.1 == 0.0 {
                Curve::Circle(Circle::new(Frame { origin: frame.origin + frame.z * end.0, ..*frame }, r)?)
            } else {
                Curve::Spiral(Box::new(Spiral::new(*frame, r, 0.0, end.0, end.1)?))
            };
            round.push(out.add_edge(curve, 0.0, angle, corner(e, k, 0), corner(e, k, 1))?);
        }
        for u in 0..2 {
            out_of.push(straight(&mut out, corner(e, 0, u), corner(e, 1, u))?);
        }
    }
    for k in 0..2 {
        for u in 0..2 {
            along.push(straight(&mut out, corner(0, k, u), corner(1, k, u))?);
        }
    }
    let round = |end: usize, r: usize| round[2 * end + r];
    let out_of = |end: usize, u: usize| out_of[2 * end + u];
    let along = |r: usize, u: usize| along[2 * r + u];
    let mut faces = Vec::new();
    // The two round faces.
    for (k, r) in [inner, outer].into_iter().enumerate() {
        let ring = if k == 1 {
            [(round(0, k), false), (along(k, 1), false), (round(1, k), true), (along(k, 0), true)]
        } else {
            [(along(k, 0), false), (round(1, k), false), (along(k, 1), true), (round(0, k), true)]
        };
        let l = out.add_loop(&ring)?;
        faces.push(out.add_face(Surface::Cylinder(Cylinder::new(*frame, r)?), k == 1, l, &[])?);
    }
    // The two that the flat strip was cut along.
    for (e, end) in ends.into_iter().enumerate() {
        let ring = if e == 1 {
            [(out_of(e, 0), false), (round(e, 1), false), (out_of(e, 1), true), (round(e, 0), true)]
        } else {
            [(round(e, 0), false), (out_of(e, 1), false), (round(e, 1), true), (out_of(e, 0), true)]
        };
        let l = out.add_loop(&ring)?;
        faces.push(if end.1 == 0.0 {
            out.add_face(Surface::Plane(Plane::new(Frame { origin: frame.origin + frame.z * end.0, ..*frame })?), e == 1, l, &[])?
        } else {
            // Its natural normal is down the axis.
            let s = Helicoid::new(*frame, 0.0, 0.0, end.0, end.1, Vec2::new(1.0, 0.0))?;
            out.add_face(Surface::Helicoid(Box::new(s)), e == 0, l, &[])?
        });
    }
    // The two to its neighbours.
    for (u, a) in [0.0, angle].into_iter().enumerate() {
        let ring = if u == 0 {
            [(out_of(0, u), false), (along(1, u), false), (out_of(1, u), true), (along(0, u), true)]
        } else {
            [(along(0, u), false), (out_of(1, u), false), (along(1, u), true), (out_of(0, u), true)]
        };
        let l = out.add_loop(&ring)?;
        let e = frame.x * a.cos() + frame.y * a.sin();
        let at = point(inner, a, ends[0]);
        let plane = if u == 0 { Frame::from_xy(at, e, frame.z)? } else { Frame::from_xy(at, frame.z, e)? };
        faces.push(out.add_face(Surface::Plane(Plane::new(plane)?), true, l, &[])?);
    }
    let shell = out.add_shell(&faces)?;
    out.add_solid(&[shell])?;
    Ok(out)
}

struct SharedEdge {
    curve: Curve,
    range: (f64, f64),
    ends: (usize, usize),
    middle: Point3,
}

struct SharedFace {
    surface: Surface,
    same_sense: bool,
    /// The outer one first: edges and whether they are run backwards.
    loops: Vec<Vec<(usize, bool)>>,
}

/// One solid made of pieces that touch along whole faces. What touches anywhere else makes no valid solid and is an error.
pub(super) fn glue(pieces: &[Brep], tol: &Tolerance) -> Result<Brep> {
    let mut points: Vec<Point3> = Vec::new();
    let mut edges: Vec<SharedEdge> = Vec::new();
    let mut faces: Vec<Option<SharedFace>> = Vec::new();
    for piece in pieces {
        let mut vertex = Vec::with_capacity(piece.vertex_count());
        for v in piece.vertex_ids() {
            let p = piece.vertex(v)?.point;
            vertex.push(points.iter().position(|q| tol.same_point(*q, p)).unwrap_or_else(|| {
                points.push(p);
                points.len() - 1
            }));
        }
        let missing = || BrepError::topology("an edge without its ends");
        // Every edge by its number among all, and whether it runs the other way there.
        let mut edge = Vec::with_capacity(piece.edge_count());
        for e in piece.edge_ids() {
            let e = piece.edge(e)?;
            let ends = (*vertex.get(e.start.index()).ok_or_else(missing)?, *vertex.get(e.end.index()).ok_or_else(missing)?);
            let middle = e.curve.point(0.5 * (e.t0 + e.t1));
            let same = |o: &SharedEdge| (o.ends == ends || o.ends == (ends.1, ends.0)) && tol.same_point(o.middle, middle);
            edge.push(match edges.iter().position(same) {
                Some(k) => (k, edges[k].ends != ends),
                None => {
                    edges.push(SharedEdge { curve: e.curve.clone(), range: (e.t0, e.t1), ends, middle });
                    (edges.len() - 1, false)
                }
            });
        }
        for f in piece.face_ids() {
            let mut loops = Vec::new();
            for l in piece.face_loops(f)? {
                let mut uses = Vec::new();
                for &c in &piece.loop_(l)?.coedges {
                    let c = piece.coedge(c)?;
                    let &(k, turned) = edge.get(c.edge.index()).ok_or_else(missing)?;
                    uses.push((k, c.reversed != turned));
                }
                loops.push(uses);
            }
            // The same face from its other side.
            let opposite = |o: &Option<SharedFace>| {
                o.as_ref().is_some_and(|o| {
                    let [mine] = &loops[..] else { return false };
                    let [other] = &o.loops[..] else { return false };
                    mine.len() == other.len() && mine.iter().all(|&(k, r)| other.contains(&(k, !r)))
                })
            };
            if let Some(slot) = faces.iter_mut().find(|o| opposite(o)) {
                *slot = None;
                continue;
            }
            let f = piece.face(f)?;
            faces.push(Some(SharedFace { surface: f.surface.clone(), same_sense: f.same_sense, loops }));
        }
    }
    let mut out = Brep::new();
    let mut vertex: Vec<Option<VertexId>> = vec![None; points.len()];
    let mut edge: Vec<Option<EdgeId>> = vec![None; edges.len()];
    let mut list = Vec::new();
    for f in faces.into_iter().flatten() {
        let mut loops = Vec::new();
        for uses in &f.loops {
            let mut ring = Vec::new();
            for &(k, reversed) in uses {
                let e = &edges[k];
                let id = match edge[k] {
                    Some(id) => id,
                    None => {
                        let mut end = |v: usize| -> Result<VertexId> {
                            let id = vertex[v].map_or_else(|| out.add_vertex(points[v]), Ok)?;
                            vertex[v] = Some(id);
                            Ok(id)
                        };
                        let (a, b) = (end(e.ends.0)?, end(e.ends.1)?);
                        out.add_edge(e.curve.clone(), e.range.0, e.range.1, a, b)?
                    }
                };
                edge[k] = Some(id);
                ring.push((id, reversed));
            }
            loops.push(out.add_loop(&ring)?);
        }
        let Some((first, rest)) = loops.split_first() else { return Err(BrepError::topology("a face without a boundary")) };
        list.push(out.add_face(f.surface, f.same_sense, *first, rest)?);
    }
    let shell = out.add_shell(&list)?;
    out.add_solid(&[shell])?;
    let report = out.validate(tol);
    if !report.is_valid() {
        return Err(BrepError::topology(format!("the pieces of a torn sheet do not make one solid:\n{report}")));
    }
    Ok(out)
}
