// SPDX-License-Identifier: MIT OR Apache-2.0
//! A solid somewhere else: moved, turned or mirrored.
//!
//! Only motions that keep every length are taken ([`Transform::is_isometry`]), because they are the ones under which each
//! curve and surface stays the kind it is. The copy has the same entities under the same ids, and every edge
//! keeps its parameters.
//!
//! A mirror turns a right-handed frame into a left-handed one, and a [`Frame`] is right-handed. A curve's frame gets the
//! opposite `z`, on which none of its points depend. A surface's frame gets the opposite `y`: `u` runs the other way round,
//! and since the mirror also turns `Sᵤ × Sᵥ` round, the natural normal still points out of a cylinder or a ball. Where the parameters
//! are those of splines they stay, the natural normal changes sides and so does the face's `same_sense`. Seen from outside,
//! a mirrored loop runs backwards, so all loops are turned round.

use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::error::{BrepError, Result};
use crate::helix::{Helicoid, Spiral};
use crate::math::{Frame, Mat3, Transform, Vec3};
use crate::nurbs::NurbsCurve;
use crate::ruled::Ruled;
use crate::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};
use crate::swept::{Extrusion, Revolution};
use crate::topology::{Brep, EdgeId, FaceId, LoopId, ShellId, VertexId};
use std::sync::Arc;

/// How far the images of the axes may be from orthonormal. Over a kilometre it is a millionth of the linear tolerance.
const ISOMETRY: f64 = 1.0e-12;

impl Transform {
    /// The mirror image in the plane through `origin` with this normal.
    pub fn mirror(origin: Vec3, normal: Vec3) -> Result<Transform> {
        if !origin.is_finite() || !normal.is_finite() {
            return Err(BrepError::non_finite("mirror plane"));
        }
        let n = normal.normalized().ok_or_else(|| BrepError::degenerate("the normal of a mirror plane has zero length"))?;
        let image = |a: Vec3| a - n * (2.0 * a.dot(n));
        let (x, y, z) = (image(Vec3::X), image(Vec3::Y), image(Vec3::Z));
        let linear = Mat3 { m: [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]] };
        Ok(Transform { linear, translation: n * (2.0 * origin.dot(n)) })
    }

    /// Whether every length stays what it is: a motion, or one after a mirror.
    pub fn is_isometry(&self) -> bool {
        let square = self.linear.transpose().mul_mat(&self.linear);
        let near = square.m.iter().flatten().zip(Mat3::IDENTITY.m.iter().flatten()).all(|(a, b)| (a - b).abs() <= ISOMETRY);
        near && self.translation.is_finite()
    }
}

/// An isometry, and whether it mirrors.
struct Motion<'a> {
    by: &'a Transform,
    mirrors: bool,
}

impl Motion<'_> {
    /// The frame of a curve: its `x` and `y` go where the motion takes them.
    fn of_curve(&self, f: &Frame) -> Frame {
        let z = self.by.vector(f.z);
        Frame { origin: self.by.point(f.origin), x: self.by.vector(f.x), y: self.by.vector(f.y), z: if self.mirrors { -z } else { z } }
    }

    /// The frame of a surface: its `x` and `z` go where the motion takes them.
    fn of_surface(&self, f: &Frame) -> Frame {
        let y = self.by.vector(f.y);
        Frame { origin: self.by.point(f.origin), x: self.by.vector(f.x), y: if self.mirrors { -y } else { y }, z: self.by.vector(f.z) }
    }

    fn curve(&self, c: &Curve) -> Result<Curve> {
        Ok(match c {
            Curve::Line(l) => Curve::Line(Line { origin: self.by.point(l.origin), direction: self.by.vector(l.direction) }),
            Curve::Circle(c) => Curve::Circle(Circle::new(self.of_curve(&c.frame), c.radius)?),
            Curve::Ellipse(e) => Curve::Ellipse(Ellipse::new(self.of_curve(&e.frame), e.major, e.minor)?),
            Curve::Quartic(q) => Curve::Quartic(Box::new(q.moved(self.by))),
            Curve::Spiral(s) => {
                // The frame of a mirrored curve has its axis the other way round.
                let way = if self.mirrors { -1.0 } else { 1.0 };
                Curve::Spiral(Box::new(Spiral::new(self.of_curve(&s.frame), s.radius, s.widening, way * s.height, way * s.rise)?))
            }
            Curve::Nurbs(n) => Curve::Nurbs(n.moved(self.by)?),
        })
    }

    /// The image of a surface, and whether its natural normal is on the other side.
    fn surface(&self, s: &Surface) -> Result<(Surface, bool)> {
        let place = |f: &Frame| self.of_surface(f);
        Ok(match s {
            Surface::Plane(s) => (Surface::Plane(Plane::new(place(&s.frame))?), false),
            Surface::Cylinder(s) => (Surface::Cylinder(Cylinder::new(place(&s.frame), s.radius)?), false),
            Surface::Cone(s) => (Surface::Cone(Cone::new(place(&s.frame), s.half_angle)?), false),
            Surface::Sphere(s) => (Surface::Sphere(Sphere::new(place(&s.frame), s.radius)?), false),
            Surface::Torus(s) => (Surface::Torus(Torus::swept(place(&s.frame), s.major, s.minor)?), false),
            Surface::Helicoid(s) => {
                // A mirror turns the angle round, and the natural normal with it, which is then where the mirror takes it.
                let way = if self.mirrors { -1.0 } else { 1.0 };
                let image = Helicoid::new(place(&s.frame), s.radius, way * s.widening, s.height, way * s.rise, s.line)?;
                (Surface::Helicoid(Box::new(image)), false)
            }
            Surface::Revolution(s) => (Surface::Revolution(Arc::new(Revolution::new(place(&s.frame), s.base.curve().clone())?)), false),
            Surface::Extrusion(s) => {
                let base = s.base.curve();
                let base: NurbsCurve = if self.mirrors {
                    let side = |p: &Vec3| Vec3::new(p.x, -p.y, p.z);
                    let points = base.control_points().iter().map(side).collect();
                    NurbsCurve::new(base.degree(), base.knots().to_vec(), points, base.weights().to_vec())?
                } else {
                    base.clone()
                };
                (Surface::Extrusion(Arc::new(Extrusion::new(place(&s.frame), base)?)), self.mirrors)
            }
            Surface::Ruled(s) => (Surface::Ruled(Arc::new(Ruled::new(&s.low().moved(self.by)?, &s.high().moved(self.by)?)?)), self.mirrors),
            Surface::Nurbs(s) => (Surface::Nurbs(Box::new(s.moved(self.by)?)), self.mirrors),
        })
    }
}

impl Brep {
    /// This B-rep moved by `by`, which must keep every length: a translation, a rotation, a mirror
    /// ([`Transform::mirror`]) or any of them after another.
    pub fn moved(&self, by: &Transform) -> Result<Brep> {
        if !by.is_isometry() {
            return Err(BrepError::invalid("a solid can only be moved, turned and mirrored, not scaled or skewed"));
        }
        let motion = Motion { by, mirrors: by.reverses_orientation() };
        let mut out = Brep::new();
        let vertices: Vec<VertexId> = self.vertex_ids().map(|v| out.add_vertex(by.point(self.vertex(v)?.point))).collect::<Result<_>>()?;
        let mut edges: Vec<EdgeId> = Vec::with_capacity(self.edge_count());
        for e in self.edge_ids() {
            let e = self.edge(e)?;
            let curve = motion.curve(&e.curve)?;
            edges.push(out.add_edge(curve, e.t0, e.t1, image(&vertices, e.start.index())?, image(&vertices, e.end.index())?)?);
        }
        let mut loops: Vec<LoopId> = Vec::with_capacity(self.loop_count());
        for l in self.loop_ids() {
            let mut uses = Vec::new();
            for &c in &self.loop_(l)?.coedges {
                let c = self.coedge(c)?;
                uses.push((image(&edges, c.edge.index())?, c.reversed != motion.mirrors));
            }
            if motion.mirrors {
                uses.reverse();
            }
            loops.push(out.add_loop(&uses)?);
        }
        let mut faces: Vec<FaceId> = Vec::with_capacity(self.face_count());
        for f in self.face_ids() {
            let f = self.face(f)?;
            let (surface, turned) = motion.surface(&f.surface)?;
            let inner = f.inner.iter().map(|l| image(&loops, l.index())).collect::<Result<Vec<_>>>()?;
            faces.push(out.add_face(surface, f.same_sense != turned, image(&loops, f.outer.index())?, &inner)?);
        }
        let mut shells: Vec<ShellId> = Vec::with_capacity(self.shell_count());
        for s in self.shell_ids() {
            let list = self.shell(s)?.faces.iter().map(|f| image(&faces, f.index())).collect::<Result<Vec<_>>>()?;
            shells.push(out.add_shell(&list)?);
        }
        for s in self.solid_ids() {
            let list = self.solid(s)?.shells.iter().map(|s| image(&shells, s.index())).collect::<Result<Vec<_>>>()?;
            out.add_solid(&list)?;
        }
        Ok(out)
    }
}

fn image<T: Copy>(images: &[T], i: usize) -> Result<T> {
    images.get(i).copied().ok_or_else(|| BrepError::topology(format!("entity {i} is used and does not exist")))
}
