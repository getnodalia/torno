// SPDX-License-Identifier: MIT OR Apache-2.0
//! The surfaces that hold faces, and simple paths on them.
//!
//! Every question about regions of a surface ("which cell is above this one?", "is this point in that face?") is
//! answered by walking along a path and looking for the first curve it crosses. The paths used are the
//! sections of a surface by one plane (straight lines of a plane; meridians and parallels of the others), so
//! where a line, circle or ellipse crosses a path has a closed form. On an extruded spline they are its rulings
//! and the spline itself.

use super::shape::{Span, gradient, height, normal_curvature};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec3};
use crate::surface::{Cone, Sphere, Surface, Torus};
use crate::swept::Extrusion;
use std::f64::consts::{FRAC_PI_2, TAU};

/// The "up" of a plane is turned by this angle from its frame, so that paths do not run along the
/// edges of ordinary parts; a sphere's axis is tilted for the same reason.
const TURN: f64 = 0.7391;

/// Whatever is on the ruling of an extruded spline that a path follows is within this distance of it (mm). Two rulings
/// of one spline are farther apart.
pub(super) const ON_RULING: f64 = 2.0e-6;

/// The least part of the way round the tube of a torus that its faces have to leave free (radians).
const LEAST_FREE: f64 = 0.05;

/// A surface that holds faces of either operand.
#[derive(Debug)]
pub(super) struct Record {
    /// The surface; a sphere has a frame of its own here, a cone always its upper nappe in use.
    pub surface: Surface,
    /// The surface as the operand had it.
    pub original: Surface,
    frame: Frame,
    up: Vec3,
    /// The part of the way round the tube of a torus that no face covers: where it starts and how long it is. In its middle the
    /// tube counts as cut open, so that it has a bottom and a top.
    free: (f64, f64),
}

impl Record {
    pub fn new(surface: &Surface, reference: Point3) -> Result<Record> {
        let frame = *surface.frame().ok_or_else(|| BrepError::unsupported("booleans of faces on NURBS surfaces"))?;
        let (s, c) = TURN.sin_cos();
        let mut out = Record { surface: surface.clone(), original: surface.clone(), frame, up: frame.z, free: (0.0, 0.0) };
        match surface {
            Surface::Plane(_) => out.up = frame.x * c + frame.y * s,
            Surface::Sphere(b) => {
                let z = frame.x * 0.36 + frame.y * 0.48 + frame.z * 0.8;
                out.frame = Frame::new(frame.origin, z, Some(frame.x * c + frame.y * s))?;
                out.surface = Surface::Sphere(Sphere { frame: out.frame, radius: b.radius });
                out.up = out.frame.z;
            }
            Surface::Cone(k) if (reference - frame.origin).dot(frame.z) < 0.0 => {
                out.frame = frame.flipped();
                out.surface = Surface::Cone(Cone { frame: out.frame, half_angle: k.half_angle });
                (out.original, out.up) = (out.surface.clone(), out.frame.z);
            }
            Surface::Cylinder(_) | Surface::Cone(_) | Surface::Extrusion(_) => {}
            Surface::Torus(t) if t.major > 0.0 => {}
            _ => {
                return Err(BrepError::unsupported(
                    "booleans of faces on tori without a hole or a neck, revolved splines, twisted lines and NURBS surfaces",
                ));
            }
        }
        Ok(out)
    }

    /// Keep a part of the way round the tube of a torus free of faces, beside what is free already unless this is the first.
    pub fn keep_free(&mut self, free: (f64, f64), first: bool) -> Result<()> {
        if first {
            self.free = free;
        } else {
            let (start, length) = self.free;
            // One of the two starts inside the other, if they have anything in common.
            let (ahead, back) = ((free.0 - start).rem_euclid(TAU), (start - free.0).rem_euclid(TAU));
            let one = (free.0, (length - ahead).min(free.1));
            let other = (start, (free.1 - back).min(length));
            self.free = if one.1 > other.1 { one } else { other };
        }
        if self.free.1 < LEAST_FREE {
            return Err(BrepError::unsupported("booleans of faces that go all the way round the tube of a torus"));
        }
        Ok(())
    }

    /// Where the tube of a torus is cut open.
    pub fn cut(&self) -> f64 {
        self.free.0 + 0.5 * self.free.1
    }

    /// How far round its tube a point of a torus is, from where the tube is cut open.
    pub fn round_tube(&self, t: &Torus, p: Point3) -> f64 {
        let l = self.frame.to_local(p);
        (l.z.atan2(l.x.hypot(l.y) - t.major) - self.cut()).rem_euclid(TAU)
    }

    /// The largest height of a curve on the surface, as far as heights are counted on it, and where it is.
    pub fn summit(&self, span: &Span) -> (f64, f64) {
        let Surface::Torus(t) = &self.surface else { return span.highest(self.up) };
        // On a torus only circles round the axis and round the tube are drawn.
        let mut best = (f64::NEG_INFINITY, span.t0);
        for i in 0..=8 {
            let s = span.at(f64::from(i) / 8.0);
            let h = self.round_tube(t, span.point(s));
            if h > best.0 {
                best = (h, s);
            }
        }
        best
    }

    pub fn is_plane(&self) -> bool {
        matches!(self.surface, Surface::Plane(_))
    }

    pub fn is_sphere(&self) -> bool {
        matches!(self.surface, Surface::Sphere(_))
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// The signed distance of `p`, positive on the side of the natural normal.
    pub fn height(&self, p: Point3) -> f64 {
        height(&self.surface, p)
    }

    /// The natural normal. At the apex of a cone it is the direction out of the tip.
    pub fn normal(&self, p: Point3) -> Vec3 {
        let d = p - self.frame.origin;
        if matches!(self.surface, Surface::Cone(_)) && (d - self.frame.z * d.dot(self.frame.z)).norm() <= 1.0e-9 {
            return -self.frame.z;
        }
        gradient(&self.surface, p)
    }

    pub fn curvature(&self, p: Point3, w: Vec3) -> f64 {
        normal_curvature(&self.surface, p, w)
    }

    /// Outwards from the axis at `p`.
    fn side(&self, p: Point3) -> Vec3 {
        let d = p - self.frame.origin;
        (d - self.frame.z * d.dot(self.frame.z)).normalized().unwrap_or(self.frame.x)
    }

    /// The path straight up from `q`.
    pub fn path_up(&self, q: Point3) -> Path<'_> {
        if self.is_plane() { self.straight(q, self.up) } else { self.meridian(q, 1.0) }
    }

    /// A path that leaves `q` on the side of the tangent direction `w`.
    pub fn path_towards(&self, q: Point3, w: Vec3) -> Path<'_> {
        if self.is_plane() {
            return self.straight(q, w);
        }
        let climb = w.dot(self.meridian(q, 1.0).direction(q));
        if climb.abs() > 0.6 {
            return self.meridian(q, climb.signum());
        }
        if let Surface::Extrusion(e) = &self.surface {
            let uv = e.nearest(q);
            let sign = w.dot(e.partials(uv.x, uv.y).0).signum();
            return Path::Following { on: e, from: q, u: uv.x, v: uv.y, sign, speed: e.base.speed() };
        }
        let d = q - self.frame.origin;
        let side = self.side(q);
        let across = self.frame.z.cross(side);
        let centre = self.frame.origin + self.frame.z * d.dot(self.frame.z);
        let radius = d.dot(side);
        // A torus has another circle at the same height, as far on the other side of the middle of the tube.
        let room = if let Surface::Torus(t) = &self.surface { (radius - t.major).abs() } else { f64::INFINITY };
        Path::Parallel { centre, axis: self.frame.z, side, across: across * w.dot(across).signum(), radius, room }
    }

    fn straight(&self, from: Point3, dir: Vec3) -> Path<'_> {
        Path::Straight { from, dir, m: self.frame.z.cross(dir) }
    }

    fn meridian(&self, q: Point3, sign: f64) -> Path<'_> {
        let (o, z, side) = (self.frame.origin, self.frame.z, self.side(q));
        let m = z.cross(side);
        match &self.surface {
            Surface::Extrusion(e) => {
                let normal = e.bend(q).0;
                Path::Riser { from: q, dir: z * sign, normal, m: z.cross(normal) }
            }
            Surface::Sphere(s) => {
                let d = q - o;
                Path::Turning { o, z, side, m, sign, from: d.dot(z).atan2(d.dot(side)), radius: s.radius }
            }
            Surface::Cone(k) => {
                let (si, co) = k.half_angle.sin_cos();
                Path::Ruling { from: q, dir: (z * co + side * si) * sign, o, side, m, limit: if sign < 0.0 { q.distance(o) } else { f64::INFINITY } }
            }
            Surface::Torus(t) => {
                let from = self.round_tube(t, q);
                Path::Tube { o, centre: o + side * t.major, z, side, m, sign, from, cut: self.cut(), radius: t.minor }
            }
            _ => Path::Ruling { from: q, dir: z * sign, o, side, m, limit: f64::INFINITY },
        }
    }

    /// Whether the natural normal of `other`, which holds the same faces, is this one's: of a plane and of an extruded spline
    /// it depends on how they were made.
    pub fn faces_like(&self, other: &Record, p: Point3) -> bool {
        match &self.surface {
            Surface::Plane(_) => self.frame.z.dot(other.frame.z) > 0.0,
            Surface::Extrusion(_) => self.normal(p).dot(other.normal(p)) > 0.0,
            _ => true,
        }
    }

    /// Whether `other` holds the same faces: every one of `points` lies here too, facing the same line.
    pub fn holds(&self, other: &Surface, points: &[Point3], tol: f64) -> bool {
        match (&self.surface, other) {
            (Surface::Sphere(a), Surface::Sphere(b)) => a.frame.origin.distance(b.frame.origin) + (a.radius - b.radius).abs() <= tol,
            (Surface::Plane(_), Surface::Plane(_)) | (Surface::Cylinder(_), Surface::Cylinder(_)) | (Surface::Cone(_), Surface::Cone(_)) => {
                let aligned = |p: Point3| self.normal(p).cross(gradient(other, p)).norm() <= 1.0e-3;
                let tip = |p: Point3| matches!(self.surface, Surface::Cone(_)) && p.distance(self.frame.origin) <= 2.0 * tol;
                points.iter().all(|&p| self.height(p).abs() <= tol && (aligned(p) || tip(p)))
            }
            (Surface::Extrusion(a), Surface::Extrusion(b)) => a.is_same(b, tol),
            (Surface::Torus(a), Surface::Torus(b)) => {
                let turned = a.frame.z.cross(b.frame.z).norm() * (a.major + a.minor);
                a.frame.origin.distance(b.frame.origin) + (a.major - b.major).abs() + (a.minor - b.minor).abs() + turned <= tol
            }
            _ => false,
        }
    }
}

/// A path on a surface, the section of the surface by one plane.
#[derive(Debug, Clone, Copy)]
pub(super) enum Path<'a> {
    /// On a plane.
    Straight { from: Point3, dir: Vec3, m: Vec3 },
    /// Along a ruling of a cylinder or cone.
    Ruling { from: Point3, dir: Vec3, o: Point3, side: Vec3, m: Vec3, limit: f64 },
    /// Along a meridian of a sphere, from latitude `from` up or down.
    Turning { o: Point3, z: Vec3, side: Vec3, m: Vec3, sign: f64, from: f64, radius: f64 },
    /// Round the tube of a torus about `centre`, from the angle `from` counted from the `cut`.
    Tube { o: Point3, centre: Point3, z: Vec3, side: Vec3, m: Vec3, sign: f64, from: f64, cut: f64, radius: f64 },
    /// Round the axis. What is `room` or more from the circle is not on it.
    Parallel { centre: Point3, axis: Vec3, side: Vec3, across: Vec3, radius: f64, room: f64 },
    /// Along a ruling of an extruded spline, which the plane across the spline meets elsewhere too.
    Riser { from: Point3, dir: Vec3, normal: Vec3, m: Vec3 },
    /// Along an extruded spline at one height, from the parameter `u`; the way is counted at the spline's greatest speed.
    Following { on: &'a Extrusion, from: Point3, u: f64, v: f64, sign: f64, speed: f64 },
}

impl Path<'_> {
    /// A point and the normal of the plane that holds the path.
    pub fn plane(&self) -> (Point3, Vec3) {
        match *self {
            Path::Straight { from, m, .. } => (from, m),
            Path::Ruling { o, m, .. } | Path::Turning { o, m, .. } | Path::Tube { o, m, .. } => (o, m),
            Path::Parallel { centre, axis, .. } => (centre, axis),
            Path::Riser { from, m, .. } => (from, m),
            Path::Following { on, from, .. } => (from, on.frame.z),
        }
    }

    /// How far along the path `p` is, for a point of the plane; negative or `None` when it is not ahead.
    pub fn ahead(&self, p: Point3) -> Option<f64> {
        match *self {
            Path::Straight { from, dir, .. } => Some((p - from).dot(dir)),
            Path::Ruling { from, dir, o, side, .. } => ((p - o).dot(side) > 0.0).then(|| (p - from).dot(dir)),
            Path::Turning { o, z, side, sign, from, radius, .. } => {
                let d = p - o;
                (d.dot(side) > 0.0).then(|| sign * (d.dot(z).atan2(d.dot(side)) - from) * radius)
            }
            Path::Tube { o, centre, z, side, sign, from, cut, radius, .. } => {
                let d = p - centre;
                let round = (d.dot(z).atan2(d.dot(side)) - cut).rem_euclid(TAU);
                ((p - o).dot(side) > 0.0).then_some(sign * (round - from) * radius)
            }
            Path::Parallel { centre, side, across, radius, room, .. } => {
                let d = p - centre;
                if (d.norm() - radius).abs() >= room {
                    return None;
                }
                Some(d.dot(across).atan2(d.dot(side)).rem_euclid(TAU) * radius)
            }
            Path::Riser { from, dir, normal, .. } => ((p - from).dot(normal).abs() <= ON_RULING).then(|| (p - from).dot(dir)),
            Path::Following { on, u, sign, speed, .. } => {
                let along = sign * (on.nearest(p).x - u);
                Some(on.base.period().map_or(along, |period| along.rem_euclid(period)) * speed)
            }
        }
    }

    /// Where the path ends or comes back to its start.
    pub fn limit(&self) -> f64 {
        match *self {
            Path::Straight { .. } => f64::INFINITY,
            Path::Ruling { limit, .. } => limit,
            Path::Turning { sign, from, radius, .. } => (FRAC_PI_2 - sign * from) * radius,
            Path::Parallel { radius, .. } => TAU * radius,
            Path::Riser { .. } | Path::Tube { .. } => f64::INFINITY,
            Path::Following { on, speed, .. } => on.base.period().map_or(f64::INFINITY, |period| period * speed),
        }
    }

    pub fn point(&self, along: f64) -> Point3 {
        match *self {
            Path::Straight { from, dir, .. } | Path::Ruling { from, dir, .. } | Path::Riser { from, dir, .. } => from + dir * along,
            Path::Following { on, u, v, sign, speed, .. } => on.point(u + sign * along / speed, v),
            Path::Turning { o, z, side, sign, from, radius, .. } => {
                let (s, c) = (from + sign * along / radius).sin_cos();
                o + (side * c + z * s) * radius
            }
            Path::Tube { centre, z, side, sign, from, cut, radius, .. } => {
                let (s, c) = (cut + from + sign * along / radius).sin_cos();
                centre + (side * c + z * s) * radius
            }
            Path::Parallel { centre, side, across, radius, .. } => {
                let (s, c) = (along / radius).sin_cos();
                centre + (side * c + across * s) * radius
            }
        }
    }

    /// The unit direction of travel at `p`, a point of the path.
    pub fn direction(&self, p: Point3) -> Vec3 {
        match *self {
            Path::Straight { dir, .. } | Path::Ruling { dir, .. } | Path::Riser { dir, .. } => dir,
            Path::Following { on, sign, .. } => {
                let d = on.partials(on.nearest(p).x, 0.0).0;
                d * (sign / d.norm())
            }
            Path::Turning { o, z, side, sign, .. } => {
                let d = p - o;
                let (s, c) = d.dot(z).atan2(d.dot(side)).sin_cos();
                (z * c - side * s) * sign
            }
            Path::Tube { centre, z, side, sign, .. } => {
                let d = p - centre;
                let (s, c) = d.dot(z).atan2(d.dot(side)).sin_cos();
                (z * c - side * s) * sign
            }
            Path::Parallel { centre, side, across, .. } => {
                let d = p - centre;
                let (s, c) = d.dot(across).atan2(d.dot(side)).sin_cos();
                across * c - side * s
            }
        }
    }
}
