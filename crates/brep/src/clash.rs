// SPDX-License-Identifier: MIT OR Apache-2.0
//! Whether faces that are each sound meet where they should not.
//!
//! Two faces meet in a curve that either reaches the border of one of them or closes on itself inside both. So every edge of
//! one is held against the other, and the closed curves of their surfaces against both faces. That is as exact as the borders are drawn
//! ([`BORDER_CHORD`]). For pairs whose surfaces have no closed form to meet in (a torus above all), the edges are still held against the
//! faces, and the inside is decided with triangles that are known to be within a chord of the faces: faces that have no corner in common must
//! be proved to keep apart by more than that, or the answer is a refusal.

use crate::boolean::contacts;
use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::intersect::{SurfaceIntersection, intersect};
use crate::math::{Point3, Vec3};
use crate::region::FaceRegion;
use crate::tessellate::tessellate_faces;
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, FaceId, VertexId};

/// How finely the borders of the faces are drawn (mm).
const BORDER_CHORD: f64 = 1.0e-5;
/// The coarsest triangles used (mm), and the finest.
const CHORDS: (f64, f64) = (1.0e-2, 1.0e-4);
/// Points looked at on a closed curve, and on an edge that lies in a surface.
const LOOKS: u32 = 64;

/// A face of a B-rep. Faces of different ones have nothing in common.
#[derive(Clone, Copy)]
pub(crate) struct Piece<'a> {
    pub brep: &'a Brep,
    pub face: FaceId,
}

struct Item<'a> {
    piece: Piece<'a>,
    region: FaceRegion,
    edges: Vec<EdgeId>,
    corners: Vec<VertexId>,
    triangles: Vec<Triangle>,
    low: Vec3,
    high: Vec3,
}

/// Corners with their numbers in the mesh of the B-rep.
#[derive(Clone, Copy)]
struct Triangle {
    at: [Point3; 3],
    ids: [u32; 3],
}

/// An error when two of the faces `a` meet away from their common edges and corners or, when there are any, one of `a` meets one of `b`.
/// `least` is the least distance that is known to be wanted between any of them.
pub(crate) fn clash(a: &[Piece], b: &[Piece], least: f64, tol: &Tolerance) -> Result<()> {
    let chord = (least / 8.0).clamp(CHORDS.1, CHORDS.0);
    let first = items(a, chord)?;
    let second = items(b, chord)?;
    if b.is_empty() {
        for (i, x) in first.iter().enumerate() {
            for y in &first[i + 1..] {
                pair(x, y, chord, tol)?;
            }
        }
        return Ok(());
    }
    first.iter().try_for_each(|x| second.iter().try_for_each(|y| pair(x, y, chord, tol)))
}

fn items<'a>(pieces: &[Piece<'a>], chord: f64) -> Result<Vec<Item<'a>>> {
    let Some(first) = pieces.first() else { return Ok(Vec::new()) };
    let mesh = tessellate_faces(first.brep, chord)?;
    let mut out = Vec::with_capacity(pieces.len());
    for &piece in pieces {
        let (mut edges, mut corners) = (Vec::new(), Vec::new());
        for l in piece.brep.face_loops(piece.face)? {
            for &c in &piece.brep.loop_(l)?.coedges {
                edges.push(piece.brep.coedge(c)?.edge);
                corners.push(piece.brep.coedge_start(c)?);
            }
        }
        edges.sort_unstable();
        edges.dedup();
        let mut triangles = Vec::new();
        let (mut low, mut high) = (Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY), -Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY));
        for (t, _) in mesh.mesh.triangles.iter().zip(&mesh.triangle_face).filter(|t| *t.1 == piece.face) {
            let corner =
                |i: u32| mesh.mesh.vertices.get(i as usize).copied().ok_or_else(|| BrepError::Tessellation("a triangle without corners".into()));
            let at = [corner(t[0])?, corner(t[1])?, corner(t[2])?];
            for p in at {
                low = Vec3::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
                high = Vec3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
            }
            triangles.push(Triangle { at, ids: *t });
        }
        let region = FaceRegion::of_face(piece.brep, piece.brep.face(piece.face)?, BORDER_CHORD)?;
        out.push(Item { piece, region, edges, corners, triangles, low, high });
    }
    Ok(out)
}

fn refuse(x: &Item, y: &Item) -> BrepError {
    BrepError::unsupported(format!(
        "an offset or a wall thicker than the part allows: faces {} and {} would run into each other",
        x.piece.face.index(),
        y.piece.face.index()
    ))
}

fn boxes_apart(a: (Vec3, Vec3), b: (Vec3, Vec3), gap: f64) -> bool {
    let beyond = |low: Vec3, high: Vec3| low.x > high.x + gap || low.y > high.y + gap || low.z > high.z + gap;
    beyond(a.0, b.1) || beyond(b.0, a.1)
}

fn pair(x: &Item, y: &Item, chord: f64, tol: &Tolerance) -> Result<()> {
    if boxes_apart((x.low, x.high), (y.low, y.high), 3.0 * chord) {
        return Ok(());
    }
    let mut shared = Vec::new();
    if std::ptr::eq(x.piece.brep, y.piece.brep) {
        for v in x.corners.iter().filter(|v| y.corners.contains(v)) {
            shared.push(x.piece.brep.vertex(*v)?.point);
        }
    }
    // Faces that are tangent to each other stay within the tolerance for this long from where they part.
    let size = (x.high - x.low).norm().max((y.high - y.low).norm());
    let near = (8.0 * tol.linear * size).sqrt();
    let mut unknown = !edges_clear(x, y, &shared, near, tol)?;
    unknown |= !edges_clear(y, x, &shared, near, tol)?;
    let (a, b) = (&x.piece.brep.face(x.piece.face)?.surface, &y.piece.brep.face(y.piece.face)?.surface);
    let inside = |p: Point3| -> Result<bool> {
        Ok(x.region.contains(p)? && y.region.contains(p)? && x.region.clearance(p) > near && y.region.clearance(p) > near)
    };
    match intersect(a, b, tol) {
        Ok(SurfaceIntersection::Branches(branches)) => {
            for b in branches {
                // A line that is in both faces leaves one through an edge.
                if matches!(b.curve, Curve::Line(_)) {
                    continue;
                }
                let (t0, t1) = b.curve.natural_domain();
                for i in 0..LOOKS {
                    if inside(b.curve.point(t0 + (t1 - t0) * (f64::from(i) + 0.5) / f64::from(LOOKS)))? {
                        return Err(refuse(x, y));
                    }
                }
            }
        }
        Ok(SurfaceIntersection::Point(p)) => {
            if inside(p)? {
                return Err(refuse(x, y));
            }
        }
        Ok(SurfaceIntersection::Empty | SurfaceIntersection::Coincident) => {}
        Err(BrepError::Unsupported(_)) => unknown = true,
        Err(other) => return Err(other),
    }
    if unknown && !triangles_clear(x, y, shared.is_empty(), chord) {
        return Err(refuse(x, y));
    }
    Ok(())
}

/// Hold the edges of `x` against the face `y`. False when that cannot be told of one of them.
fn edges_clear(x: &Item, y: &Item, shared: &[Point3], near: f64, tol: &Tolerance) -> Result<bool> {
    let surface = &y.piece.brep.face(y.piece.face)?.surface;
    let common = |e: &EdgeId| std::ptr::eq(x.piece.brep, y.piece.brep) && y.edges.contains(e);
    let mut known = true;
    for id in x.edges.iter().filter(|e| !common(e)) {
        let e = x.piece.brep.edge(*id)?;
        match contacts(e, surface, tol) {
            Ok(Some(places)) => {
                for p in places.into_iter().map(|t| e.curve.point(t)) {
                    let excused = shared.iter().any(|s| s.distance(p) <= near);
                    if !excused && (y.region.contains(p)? || y.region.clearance(p) <= 2.0 * BORDER_CHORD) {
                        return Err(refuse(x, y));
                    }
                }
            }
            // The edge lies in the surface.
            Ok(None) => {
                for i in 0..LOOKS {
                    let p = e.curve.point(e.t0 + (e.t1 - e.t0) * (f64::from(i) + 0.5) / f64::from(LOOKS));
                    if y.region.contains(p)? && y.region.clearance(p) > near {
                        return Err(refuse(x, y));
                    }
                }
            }
            Err(BrepError::Unsupported(_)) => known = false,
            Err(other) => return Err(other),
        }
    }
    Ok(known)
}

/// Whether no triangles of the two faces meet and, when they have to be `apart`, all are farther from each other than they can be from the faces.
fn triangles_clear(x: &Item, y: &Item, apart: bool, chord: f64) -> bool {
    let gap = if apart { 2.0 * chord } else { 0.0 };
    let bounds = |t: &Triangle| {
        let [a, b, c] = t.at;
        let low = Vec3::new(a.x.min(b.x).min(c.x), a.y.min(b.y).min(c.y), a.z.min(b.z).min(c.z));
        (low, Vec3::new(a.x.max(b.x).max(c.x), a.y.max(b.y).max(c.y), a.z.max(b.z).max(c.z)))
    };
    let others: Vec<_> = y.triangles.iter().map(|t| (t, bounds(t))).filter(|t| !boxes_apart(t.1, (x.low, x.high), gap)).collect();
    x.triangles.iter().all(|s| {
        let around = bounds(s);
        others.iter().all(|(t, other)| {
            boxes_apart(around, *other, gap)
                || (!apart && s.ids.iter().any(|i| t.ids.contains(i)))
                || (!pierces(s, t) && !pierces(t, s) && (!apart || distance(s, t) > gap))
        })
    })
}

/// Whether a side of `s` goes through `t`.
fn pierces(s: &Triangle, t: &Triangle) -> bool {
    let [a, b, c] = t.at;
    let n = (b - a).cross(c - a);
    (0..3).any(|i| {
        let (p, q) = (s.at[i], s.at[(i + 1) % 3]);
        let (h, k) = ((p - a).dot(n), (q - a).dot(n));
        if h * k >= 0.0 {
            return false;
        }
        let m = p + (q - p) * (h / (h - k));
        [(a, b), (b, c), (c, a)].iter().all(|(u, v)| (*v - *u).cross(m - *u).dot(n) >= 0.0)
    })
}

/// The distance between two triangles that do not go through each other.
fn distance(s: &Triangle, t: &Triangle) -> f64 {
    let corner = |s: &Triangle, t: &Triangle| s.at.iter().map(|&p| to_triangle(p, t)).fold(f64::INFINITY, f64::min);
    let mut best = corner(s, t).min(corner(t, s));
    for i in 0..3 {
        for j in 0..3 {
            best = best.min(between((s.at[i], s.at[(i + 1) % 3]), (t.at[j], t.at[(j + 1) % 3])));
        }
    }
    best
}

fn to_triangle(p: Point3, t: &Triangle) -> f64 {
    let [a, b, c] = t.at;
    let n = (b - a).cross(c - a);
    let sides = [(a, b), (b, c), (c, a)];
    if let Some(unit) = n.normalized()
        && sides.iter().all(|(u, v)| (*v - *u).cross(p - *u).dot(n) >= 0.0)
    {
        return (p - a).dot(unit).abs();
    }
    sides.iter().map(|&(u, v)| crate::region::distance_to_segment(p, u, v)).fold(f64::INFINITY, f64::min)
}

/// The distance between two segments: where the lines are nearest when that is within both, or else from an end.
fn between((p, q): (Point3, Point3), (u, v): (Point3, Point3)) -> f64 {
    let ends = |x: Point3, a: Point3, b: Point3| crate::region::distance_to_segment(x, a, b);
    let best = ends(p, u, v).min(ends(q, u, v)).min(ends(u, p, q)).min(ends(v, p, q));
    let (d, e, r) = (q - p, v - u, u - p);
    let n = d.cross(e);
    let square = n.norm_sq();
    if square <= 1.0e-24 * d.norm_sq() * e.norm_sq() {
        return best;
    }
    let (s, t) = (r.cross(e).dot(n) / square, r.cross(d).dot(n) / square);
    if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) { best.min(r.dot(n).abs() / square.sqrt()) } else { best }
}
