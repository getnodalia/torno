// SPDX-License-Identifier: MIT OR Apache-2.0
//! The boundary of one object of a file, before the kernel has it: vertices, edges on exact curves and faces on
//! surfaces, with every loop as it is seen from outside the material.

use crate::budget::Budget;
use crate::chunk::Result;
use crate::curve::Piece;
use crate::surface::Surface;
use nodalia_brep::math::{Mat3, Transform, Vec3};
use nodalia_brep::nurbs::NurbsCurve;

#[derive(Debug, Clone)]
pub(crate) struct Edge {
    /// From the vertex `start` to the vertex `end`.
    pub piece: Piece,
    pub start: usize,
    pub end: usize,
}

/// A loop: its edges in order, each with whether it is followed backwards.
pub(crate) type Loop = Vec<(usize, bool)>;

#[derive(Debug, Clone)]
pub(crate) struct Face {
    pub surface: Surface,
    /// The outward normal is the natural normal of the surface turned round.
    pub flip: bool,
    /// As seen from outside: the outer one first, running counter-clockwise, and the holes clockwise.
    pub loops: Vec<Loop>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Shape {
    pub vertices: Vec<Vec3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    /// The largest tolerance the file states for a vertex or an edge.
    pub tolerance: f64,
    /// The faces are known to point out of the material, so closed pieces need no look at their volume.
    pub oriented: bool,
}

/// The stretch of a transform that keeps shapes, or `None` for one that does not.
fn similarity(linear: &Mat3) -> Option<f64> {
    let columns = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| linear.mul_vec(a));
    let size = columns[0].norm();
    let near = 1.0e-9 * size;
    let same = columns.iter().all(|c| (c.norm() - size).abs() <= near);
    let square = [(0, 1), (1, 2), (2, 0)].iter().all(|&(i, j)| columns[i].dot(columns[j]).abs() <= near * size);
    (same && square && size > 0.0).then_some(size)
}

/// Turns a loop round.
pub(crate) fn turned(l: &mut Loop) {
    l.reverse();
    for u in l.iter_mut() {
        u.1 = !u.1;
    }
}

impl Face {
    pub fn turn_inside_out(&mut self) {
        self.flip = !self.flip;
        self.loops.iter_mut().for_each(turned);
    }
}

impl Shape {
    /// How much there is to copy, for the limit on repeated instances.
    pub fn size(&self) -> usize {
        let edges: usize = self.edges.iter().map(|e| e.piece.size()).sum();
        let faces: usize = self.faces.iter().map(|f| f.surface.size().saturating_add(f.loops.iter().map(Vec::len).sum())).sum();
        self.vertices.len().saturating_add(edges).saturating_add(faces)
    }

    /// The farthest any vertex or control point of a surface or edge is from the origin, along one axis.
    pub fn reach(&self) -> f64 {
        let far = |p: Vec3| p.x.abs().max(p.y.abs()).max(p.z.abs());
        let mut out = self.vertices.iter().copied().map(far).fold(0.0, f64::max);
        for e in &self.edges {
            if let Piece::Spline { curve, .. } = &e.piece {
                out = curve.control_points().iter().copied().map(far).fold(out, f64::max);
            }
        }
        for f in &self.faces {
            out = match &f.surface {
                Surface::Nurbs(s) => s.control_points().iter().copied().map(far).fold(out, f64::max),
                Surface::Plane { origin, extent, .. } => out.max(far(*origin)).max(extent.iter().flatten().fold(0.0, |a, b| a.max(b.abs()))),
                Surface::Rev { from, profile, .. } => out.max(far(*from)).max(far(profile.eval(profile.domain()[0]).0)),
                Surface::Sum { base, a, c } => out.max(far(*base + a.eval(a.domain()[0]).0 + c.eval(c.domain()[0]).0)),
            };
        }
        out
    }

    /// The same shape placed by an affine transform.
    pub fn moved(&self, by: &Transform, budget: &mut Budget) -> Result<Shape> {
        if *by == Transform::IDENTITY {
            return Ok(self.clone());
        }
        let size = by.determinant();
        if !(size.is_finite() && size.abs() > 1.0e-18 && by.translation.is_finite()) {
            return Err("its placement flattens it".to_owned());
        }
        let scale = similarity(&by.linear);
        let mirrored = by.reverses_orientation();
        budget.points(self.size())?;
        let edges = self.edges.iter().map(|e| Ok(Edge { piece: e.piece.moved(by, scale)?, ..*e })).collect::<Result<_>>()?;
        let mut faces = Vec::with_capacity(self.faces.len());
        for f in &self.faces {
            let surface = match scale {
                Some(s) => f.surface.moved_similar(by, s)?,
                None => Surface::Nurbs(Box::new(f.surface.nurbs(budget)?.moved(by).map_err(|e| e.to_string())?)),
            };
            let mut face = Face { surface, flip: f.flip, loops: f.loops.clone() };
            if mirrored {
                // Seen in a mirror, natural normals point the other way and loops run backwards.
                face.turn_inside_out();
            }
            faces.push(face);
        }
        let stretch = scale.unwrap_or_else(|| [Vec3::X, Vec3::Y, Vec3::Z].iter().map(|&a| by.vector(a).norm()).fold(0.0, f64::max));
        let vertices = self.vertices.iter().map(|&p| by.point(p)).collect();
        Ok(Shape { vertices, edges, faces, tolerance: self.tolerance * stretch, oriented: self.oriented })
    }

    fn corner(&mut self, p: Vec3, near: f64) -> usize {
        match self.vertices.iter().position(|q| q.distance(p) <= near) {
            Some(i) => i,
            None => {
                self.vertices.push(p);
                self.vertices.len() - 1
            }
        }
    }

    fn side(&mut self, curve: &NurbsCurve, ends: [usize; 2]) -> usize {
        let (t0, t1) = curve.domain();
        let piece = match curve.control_points() {
            [a, b] if curve.degree() == 1 => Piece::Line { a: *a, b: *b },
            _ => Piece::Spline { curve: Box::new(curve.clone()), t0, t1 },
        };
        self.edges.push(Edge { piece, start: ends[0], end: ends[1] });
        self.edges.len() - 1
    }

    /// The sheet of a surface that stands alone: bounded by the rectangle of its parameters.
    pub fn of_surface(surface: Surface, budget: &mut Budget) -> Result<Shape> {
        let s = surface.nurbs(budget)?;
        let ((u0, u1), (v0, v1)) = (s.domain_u(), s.domain_v());
        let points = s.control_points();
        let first = points.first().copied().unwrap_or(Vec3::ZERO);
        let size = points.iter().map(|p| p.distance(first)).fold(0.0, f64::max);
        let near = 1.0e-8 * size;
        let same = |a: &NurbsCurve, b: &NurbsCurve| {
            (0..=8).all(|i| {
                let t = f64::from(i) / 8.0;
                let at = |c: &NurbsCurve| {
                    let (lo, hi) = c.domain();
                    c.point(lo + (hi - lo) * t)
                };
                at(a).distance(at(b)) <= near
            })
        };
        let point = |c: &NurbsCurve| c.control_points().iter().all(|p| p.distance(c.control_points().first().copied().unwrap_or(*p)) <= near);
        let kernel = |r: nodalia_brep::Result<NurbsCurve>| r.map_err(|e| e.to_string());
        let (south, north) = (kernel(s.along_u(v0))?, kernel(s.along_u(v1))?);
        let (west, east) = (kernel(s.along_v(u0))?, kernel(s.along_v(u1))?);
        let (closed_u, closed_v) = (same(&west, &east), same(&south, &north));

        let mut shape = Shape::default();
        let c00 = shape.corner(s.point(u0, v0), near);
        let c10 = shape.corner(s.point(u1, v0), near);
        let c11 = shape.corner(s.point(u1, v1), near);
        let c01 = shape.corner(s.point(u0, v1), near);
        let mut outline = Loop::new();
        let bottom = (!point(&south)).then(|| shape.side(&south, [c00, c10]));
        outline.extend(bottom.map(|e| (e, false)));
        let right = (!point(&east)).then(|| shape.side(&east, [c10, c11]));
        outline.extend(right.map(|e| (e, false)));
        if !point(&north) {
            let top = match bottom.filter(|_| closed_v) {
                Some(e) => e,
                None => shape.side(&north, [c01, c11]),
            };
            outline.push((top, true));
        }
        if !point(&west) {
            let left = match right.filter(|_| closed_u) {
                Some(e) => e,
                None => shape.side(&west, [c00, c01]),
            };
            outline.push((left, true));
        }
        if outline.is_empty() {
            return Err("a surface without any extent".to_owned());
        }
        shape.faces.push(Face { surface, flip: false, loops: vec![outline] });
        Ok(shape)
    }
}
