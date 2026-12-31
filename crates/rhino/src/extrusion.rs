// SPDX-License-Identifier: MIT OR Apache-2.0
//! An extrusion object: a profile swept along a straight path, with its ends possibly mitred and capped.

use crate::budget::Budget;
use crate::chunk::{Reader, Result};
use crate::curve::{self, Arc, Curve, Piece};
use crate::shape::{Edge, Face, Loop, Shape};
use crate::surface::Surface;
use nodalia_brep::math::{Mat3, Transform, Vec3};

/// The frame and the two ends of an extrusion.
struct Sweep {
    /// Profile x and y, and the way of the path: a right-handed frame.
    axes: [Vec3; 3],
    ends: [Vec3; 2],
    /// Normals of the two ends in that frame.
    normals: [Vec3; 2],
}

impl Sweep {
    fn world(&self, local: Vec3) -> Vec3 {
        self.axes[0] * local.x + self.axes[1] * local.y + self.axes[2] * local.z
    }

    /// From the plane of the profile to end `k`, before the mitre.
    fn place(&self, k: usize) -> Transform {
        let [x, y, t] = self.axes;
        let linear = Mat3 { m: [[x.x, y.x, t.x], [x.y, y.y, t.y], [x.z, y.z, t.z]] };
        Transform { linear, translation: self.ends[k] }
    }

    fn mitred(&self, k: usize) -> bool {
        self.normals[k].x != 0.0 || self.normals[k].y != 0.0
    }

    /// Slides a placed profile along the path onto the plane of end `k`.
    fn shear(&self, k: usize) -> Transform {
        let (n, t) = (self.normals[k], self.axes[2]);
        let m = self.world(Vec3::new(n.x / n.z, n.y / n.z, 0.0));
        let row = |a: f64, i: usize| {
            let mut r = [-a * m.x, -a * m.y, -a * m.z];
            r[i] += 1.0;
            r
        };
        Transform { linear: Mat3 { m: [row(t.x, 0), row(t.y, 1), row(t.z, 2)] }, translation: t * m.dot(self.ends[k]) }
    }

    fn end_piece(&self, piece: &Piece, k: usize) -> Result<Piece> {
        let placed = piece.moved(&self.place(k), Some(1.0))?;
        if self.mitred(k) { placed.moved(&self.shear(k), None) } else { Ok(placed) }
    }

    fn cap(&self, k: usize, size: f64) -> Surface {
        let out = self.world(self.normals[k]) * if k == 0 { -1.0 } else { 1.0 };
        let n = out.normalized().unwrap_or(self.axes[2]);
        let x = n.any_perpendicular().unwrap_or(self.axes[0]);
        Surface::Plane { origin: self.ends[k], x, y: n.cross(x), domain: [[0.0, size]; 2], extent: [[0.0, size]; 2] }
    }
}

/// A piece of the profile as a whole curve.
fn whole(piece: &Piece) -> Result<Curve> {
    Ok(match piece {
        Piece::Line { a, b } => Curve::Line { from: *a, to: *b, domain: [0.0, 1.0] },
        Piece::Arc(arc) => Curve::Arc { arc: Arc { ..*arc }, domain: [arc.from, arc.to] },
        Piece::Spline { curve, t0, t1 } => {
            let (lo, hi) = curve.domain();
            Curve::Nurbs(Box::new(curve.part(t0.max(lo), t1.min(hi)).map_err(|e| e.to_string())?))
        }
    })
}

/// Twice the area the loop encloses in the plane of the profile, positive when it runs counter-clockwise.
fn turning(pieces: &[Piece]) -> f64 {
    let points: Vec<Vec3> = pieces.iter().flat_map(|p| (0..16).map(|i| p.at(f64::from(i) / 16.0).0)).collect();
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(a, b)| a.x * b.y - a.y * b.x).sum()
}

pub(crate) fn read(r: &mut Reader, tolerance: f64, budget: &mut Budget) -> Result<Shape> {
    let (major, minor, mut a) = r.versioned()?;
    if major != 1 {
        return Err("an extrusion of an unknown version".to_owned());
    }
    let profile = curve::read(&mut a, 0, budget)?;
    let (from, to) = (a.point()?, a.point()?);
    let [t0, t1] = a.interval()?;
    let up = a.point()?;
    let have = [a.bool()?, a.bool()?];
    let normals = [a.point()?, a.point()?];
    a.skip(16 + 1)?;
    let count = if minor >= 1 { a.i32()? } else { 1 };
    let caps = if minor >= 2 { [a.bool()?, a.bool()?] } else { [true; 2] };

    let path = to - from;
    let t = path.normalized().ok_or("an extrusion along a path without a length")?;
    let y = (up - t * up.dot(t)).normalized().ok_or("an extrusion whose up direction follows its path")?;
    if !(t0 >= 0.0 && t1 <= 1.0 && t1 > t0) {
        return Err("an extrusion with a wrong path interval".to_owned());
    }
    let mut sweep = Sweep { axes: [y.cross(t), y, t], ends: [from + path * t0, from + path * t1], normals: [Vec3::Z; 2] };
    for k in 0..2 {
        if have[k] {
            let n = normals[k].normalized().filter(|n| n.z > 1.0 / 64.0).ok_or("an extrusion with a mitre too steep")?;
            sweep.normals[k] = n;
        }
    }
    let height = sweep.ends[0].distance(sweep.ends[1]);

    let parts: Vec<&Curve> = match &profile {
        _ if count <= 1 => vec![&profile],
        Curve::Poly { segments, .. } if usize::try_from(count) == Ok(segments.len()) => segments.iter().collect(),
        _ => return Err("an extrusion whose profile does not match its number of loops".to_owned()),
    };
    let mut loops = Vec::with_capacity(parts.len());
    for (i, part) in parts.into_iter().enumerate() {
        let mut pieces = Vec::new();
        part.smooth_pieces(&mut pieces, 0, budget)?;
        let (Some(first), Some(last)) = (pieces.first().map(Piece::start), pieces.last().map(Piece::end)) else {
            return Err("an extrusion with an empty profile".to_owned());
        };
        let size = pieces.iter().map(|p| p.at(0.5).0.distance(first).max(p.end().distance(first))).fold(0.0, f64::max);
        let near = tolerance.max(1.0e-8 * size);
        let closed = first.distance(last) <= near;
        if closed && (turning(&pieces) > 0.0) != (i == 0) {
            pieces.reverse();
            for p in &mut pieces {
                *p = p.reversed()?;
            }
        }
        loops.push((pieces, closed, size));
    }
    let closed = loops.iter().all(|l| l.1);
    let size = loops.iter().map(|l| l.2).fold(0.0, f64::max);
    // How far a mitre takes a wall beyond its ends.
    let slack = (0..2).map(|k| sweep.normals[k].x.hypot(sweep.normals[k].y) / sweep.normals[k].z).fold(0.0, f64::max) * size * 4.0;

    // Walls and caps are built facing outward.
    let mut shape = Shape { oriented: true, tolerance: 0.0, ..Shape::default() };
    let mut outlines: [Vec<Loop>; 2] = [Vec::new(), Vec::new()];
    for (pieces, closed, _) in &loops {
        let n = pieces.len();
        budget.records(n.saturating_mul(3))?;
        let corners = if *closed { n } else { n + 1 };
        let mut vertices: [Vec<usize>; 2] = [Vec::with_capacity(corners), Vec::with_capacity(corners)];
        let mut rims: [Vec<usize>; 2] = [Vec::with_capacity(n), Vec::with_capacity(n)];
        let mut sides = Vec::with_capacity(corners);
        for k in 0..2 {
            let placed = pieces.iter().map(|p| sweep.end_piece(p, k)).collect::<Result<Vec<_>>>()?;
            for p in &placed {
                vertices[k].push(shape.vertices.len());
                shape.vertices.push(p.start());
            }
            if let (false, Some(last)) = (*closed, placed.last()) {
                vertices[k].push(shape.vertices.len());
                shape.vertices.push(last.end());
            }
            for (i, piece) in placed.into_iter().enumerate() {
                rims[k].push(shape.edges.len());
                shape.edges.push(Edge { piece, start: vertices[k][i], end: vertices[k][(i + 1) % corners] });
            }
        }
        for ends in vertices[0].iter().zip(&vertices[1]).map(|(&a, &b)| [a, b]) {
            let (Some(&a), Some(&b)) = (shape.vertices.get(ends[0]), shape.vertices.get(ends[1])) else {
                return Err("an extrusion with an empty profile".to_owned());
            };
            sides.push(shape.edges.len());
            shape.edges.push(Edge { piece: Piece::Line { a, b }, start: ends[0], end: ends[1] });
        }
        for (i, piece) in pieces.iter().enumerate() {
            let placed = piece.moved(&sweep.place(0), Some(1.0))?;
            let surface = match &placed {
                Piece::Line { a, b } => {
                    let length = a.distance(*b);
                    let x = (*b - *a).normalized().ok_or("an extrusion with an edge without a length")?;
                    let range = [[0.0, length], [0.0, height]];
                    Surface::Plane { origin: *a, x, y: sweep.axes[2], domain: range, extent: range }
                }
                _ => {
                    let along = Curve::Line { from: sweep.axes[2] * -slack, to: sweep.axes[2] * (height + slack), domain: [-slack, height + slack] };
                    Surface::Sum { base: Vec3::ZERO, a: Box::new(whole(&placed)?), c: Box::new(along) }
                }
            };
            let next = (i + 1) % corners;
            let outline = vec![(rims[0][i], false), (sides[next], false), (rims[1][i], true), (sides[i], true)];
            shape.faces.push(Face { surface, flip: false, loops: vec![outline] });
        }
        if *closed {
            outlines[0].push(rims[0].iter().rev().map(|&e| (e, true)).collect());
            outlines[1].push(rims[1].iter().map(|&e| (e, false)).collect());
        }
    }
    if closed {
        for (k, loops) in outlines.into_iter().enumerate() {
            if caps[k] {
                shape.faces.push(Face { surface: sweep.cap(k, size), flip: false, loops });
            }
        }
    }
    Ok(shape)
}
