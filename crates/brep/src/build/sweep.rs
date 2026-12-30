// SPDX-License-Identifier: MIT OR Apache-2.0
//! A profile swept along a planar spline, always square to it.
//!
//! The section stays in the plane square to the path, one of its axes on the normal of the path's plane, which is the sweep that turns
//! no more than the path does. A line of the profile parallel to the plane of the path sweeps a plane. Any other piece
//! sweeps a surface that is no NURBS surface when the path bends, because the offset of a spline is none; it is made as one that
//! has the piece itself, exactly, for its sections, and whose control points run along cubics between these: position and
//! direction are exact at every section, and there are so many that half-way the surface is within
//! [`CLOSENESS`] of the tolerance.

use super::{checked, frame_at, ring};
use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Transform, Vec2, Vec3};
use crate::nurbs::{NurbsCurve, NurbsSurface};
use crate::profile::{Piece, Profile, check_simple};
use crate::surface::{Plane, Surface};
use crate::tol::Tolerance;
use crate::topology::Brep;
use std::f64::consts::PI;

/// How far a swept surface may be from the true one, as a part of the linear tolerance.
const CLOSENESS: f64 = 0.05;
/// Most sections on one piece of the path.
const MAX_SECTIONS: usize = 512;
/// The least bending radius of the inmost line of a sweep, as a part of its distance from the path's centre of curvature.
const LEAST_ROOM: f64 = 1.0e-6;

/// A path in a plane.
struct Path<'a> {
    curve: &'a NurbsCurve,
    /// The normal of its plane.
    across: Vec3,
}

/// Where the section is at one parameter: its place, the axes that carry it, and how all of them move.
struct Station {
    at: Point3,
    side: Vec3,
    ahead: Vec3,
    at_rate: Vec3,
    side_rate: Vec3,
}

impl Path<'_> {
    fn new<'a>(curve: &'a NurbsCurve, tol: &Tolerance) -> Result<Path<'a>> {
        if !(curve.evenness() >= 1.0e-4) {
            return Err(BrepError::unsupported("a sweep along a path that stops or turns a corner"));
        }
        if curve.is_closed() {
            return Err(BrepError::unsupported("a sweep along a closed path"));
        }
        let points = curve.control_points();
        let origin = points.first().copied().unwrap_or(Vec3::ZERO);
        let first = curve.derivatives(curve.domain().0, 1)[1];
        let normal = points.iter().map(|&p| first.cross(p - origin)).max_by(|a, b| a.norm_sq().total_cmp(&b.norm_sq())).unwrap_or(Vec3::ZERO);
        let size = points.iter().map(|p| p.distance(origin)).fold(0.0, f64::max);
        let across = if normal.norm() > tol.angular * first.norm() * size { normal.normalized() } else { first.any_perpendicular() };
        let across = across.ok_or_else(|| BrepError::degenerate("a path without a direction"))?;
        if points.iter().any(|&p| (p - origin).dot(across).abs() > tol.linear) {
            return Err(BrepError::unsupported("a sweep along a path that is not in a plane"));
        }
        Ok(Path { curve, across })
    }

    fn station(&self, t: f64) -> Result<Station> {
        let d = self.curve.derivatives(t, 2);
        let speed = d[1].norm();
        let ahead = d[1].normalized().ok_or_else(|| BrepError::degenerate("a path that stops"))?;
        let turning = (d[2] - ahead * ahead.dot(d[2])) / speed;
        Ok(Station { at: d[0], side: self.across.cross(ahead), ahead, at_rate: d[1], side_rate: self.across.cross(turning) })
    }

    /// The place of the point `q` of the section (along the side and across), and how it moves.
    fn carried(&self, s: &Station, q: Vec2) -> (Point3, Vec3) {
        (s.at + s.side * q.x + self.across * q.y, s.at_rate + s.side_rate * q.x)
    }

    /// The parameters of the sections, close enough for a section that reaches from `lo` to `hi` on its side.
    fn sections(&self, lo: f64, hi: f64, tol: &Tolerance) -> Result<Vec<f64>> {
        let ends = [Vec2::new(lo, 0.0), Vec2::new(hi, 0.0)];
        let mut out = Vec::new();
        for piece in self.curve.pieces() {
            let at = |i: usize, n: usize| piece.from + (piece.to - piece.from) * i as f64 / n as f64;
            let mut n = 2;
            loop {
                let mut worst = 0.0f64;
                for i in 0..n {
                    let (a, b) = (at(i, n), at(i + 1, n));
                    let [s, m, e] = [self.station(a)?, self.station(0.5 * (a + b))?, self.station(b)?];
                    for q in ends {
                        // It would run backwards beyond the centre that the path turns about.
                        let (_, rate) = self.carried(&m, q);
                        if !(rate.dot(m.ahead) > LEAST_ROOM * m.at_rate.norm())
                            || !(self.carried(&s, q).1.dot(s.ahead) > LEAST_ROOM * s.at_rate.norm())
                        {
                            return Err(BrepError::unsupported("a sweep round a bend that is tighter than its section is wide"));
                        }
                        let ((p0, d0), (p1, d1)) = (self.carried(&s, q), self.carried(&e, q));
                        let middle = (p0 + p1) * 0.5 + (d0 - d1) * ((b - a) / 8.0);
                        worst = worst.max(middle.distance(self.carried(&m, q).0));
                    }
                }
                if worst <= CLOSENESS * tol.linear {
                    break;
                }
                n *= 2;
                if n > MAX_SECTIONS {
                    return Err(BrepError::NotConverged("a sweep along a path that turns too fast to follow".into()));
                }
            }
            out.extend((0..n).map(|i| at(i, n)));
        }
        out.push(self.curve.domain().1);
        Ok(out)
    }

    /// The control points of the way of `q`: a cubic from every section to the next.
    fn way(&self, stops: &[f64], q: Vec2) -> Result<Vec<Point3>> {
        let mut out = Vec::with_capacity(3 * stops.len());
        for w in stops.windows(2) {
            let third = (w[1] - w[0]) / 3.0;
            let ((p0, d0), (p1, d1)) = (self.carried(&self.station(w[0])?, q), self.carried(&self.station(w[1])?, q));
            if out.is_empty() {
                out.push(p0);
            }
            out.extend([p0 + d0 * third, p1 - d1 * third, p1]);
        }
        Ok(out)
    }

    /// Refuse a path that comes back to within the reach of the section.
    fn keeps_apart(&self, stops: &[f64], reach: f64) -> Result<()> {
        let points: Vec<Point3> = stops.iter().map(|&t| self.curve.point(t)).collect();
        let mut run = vec![0.0];
        let mut step = 0.0f64;
        for w in points.windows(2) {
            let d = w[0].distance(w[1]);
            step = step.max(d);
            run.push(run.last().copied().unwrap_or(0.0) + d);
        }
        for (i, p) in points.iter().enumerate() {
            for (j, q) in points.iter().enumerate().skip(i + 1) {
                if run[j] - run[i] > PI * reach && p.distance(*q) <= 2.0 * reach + step {
                    return Err(BrepError::unsupported("a sweep along a path that comes back to itself"));
                }
            }
        }
        Ok(())
    }
}

/// Knots of cubics from stop to stop, each with its own control points.
fn knots(stops: &[f64]) -> Vec<f64> {
    let last = stops.len().saturating_sub(1);
    stops.iter().enumerate().flat_map(|(i, &t)| std::iter::repeat_n(t, if i == 0 || i == last { 4 } else { 3 })).collect()
}

/// Sweep `profile`, in the `xy` plane of `frame`, along `path`: a smooth, open spline in a plane that starts square to that
/// plane, on the side of the frame's `z`. The profile keeps its place to the path, which it need not surround.
///
/// Refused: paths that are not in a plane, that close or have a corner, that turn tighter than the section is wide, or that
/// come back to within reach of it.
pub fn sweep(profile: &Profile, frame: &Frame, path: &NurbsCurve, tol: &Tolerance) -> Result<Brep> {
    frame.validate()?;
    let resolved = profile.resolve(tol)?;
    let loops: Vec<&[Piece]> = std::iter::once(&resolved.outer).chain(&resolved.holes).map(Vec::as_slice).collect();
    check_simple(&loops, tol)?;
    let path = Path::new(path, tol)?;
    let start = path.station(path.curve.domain().0)?;
    if !tol.parallel(start.ahead, frame.z, false) {
        return Err(BrepError::unsupported("a sweep along a path that does not start square to its profile"));
    }
    // The section's own axes: to the side in the path's plane, and across it.
    let own = |p: Vec3| {
        let d = frame.to_world(Vec3::new(p.x, p.y, 0.0)) - start.at;
        Vec2::new(d.dot(start.side), d.dot(path.across))
    };
    if (frame.origin - start.at).dot(start.ahead).abs() > tol.linear {
        return Err(BrepError::unsupported("a sweep along a path that does not start in the plane of its profile"));
    }
    let curves = loops.iter().map(|l| l.iter().map(Piece::curve).collect::<Result<Vec<_>>>()).collect::<Result<Vec<_>>>()?;
    let corners = || curves.iter().flatten().flat_map(|c| c.control_points()).map(|&p| own(p));
    let (lo, hi) = corners().fold((0.0f64, 0.0f64), |(lo, hi), q| (lo.min(q.x), hi.max(q.x)));
    let reach = corners().map(|q| q.norm()).fold(0.0, f64::max);
    let stops = path.sections(lo, hi, tol)?;
    path.keeps_apart(&stops, lo.abs().max(hi).min(reach))?;
    let knots = knots(&stops);
    let count = 3 * (stops.len() - 1) + 1;

    let end = path.station(path.curve.domain().1)?;
    let placed = |s: &Station| Frame { origin: s.at, x: s.side, y: path.across, z: s.ahead };
    let there = Transform::between_frames(&placed(&start), &placed(&end));
    let above = Frame::from_xy(there.point(frame.origin), there.vector(frame.x), there.vector(frame.y))?;
    let mut brep = Brep::new();
    let (mut faces, mut below, mut on_top) = (Vec::new(), Vec::new(), Vec::new());
    for (pieces, curves) in loops.iter().zip(&curves) {
        let n = pieces.len();
        let bottom = ring(&mut brep, frame, pieces, 0.0)?;
        let top = ring(&mut brep, &above, pieces, 0.0)?;
        let mut rails = Vec::with_capacity(n);
        for (i, p) in pieces.iter().enumerate() {
            let way = path.way(&stops, own(Vec3::new(p.from.x, p.from.y, 0.0)))?;
            let curve = NurbsCurve::new(3, knots.clone(), way, vec![1.0; count])?;
            let (a, b) = curve.domain();
            rails.push(brep.add_edge(Curve::Nurbs(curve), a, b, bottom.verts[i], top.verts[i])?);
        }
        for (i, curve) in curves.iter().enumerate() {
            let j = (i + 1) % n;
            let ((eb, rb), (et, rt)) = (bottom.uses[i], top.uses[i]);
            let side = brep.add_loop(&[(eb, rb), (rails[j], false), (et, !rt), (rails[i], true)])?;
            let corners: Vec<Vec2> = curve.control_points().iter().map(|&p| own(p)).collect();
            let level = corners.first().map_or(0.0, |q| q.y);
            let flat = curve.degree() == 1 && corners.iter().all(|q| (q.y - level).abs() <= 1.0e-3 * tol.linear);
            let surface = if flat {
                let (from, to) = (path.carried(&start, corners[0]).0, path.carried(&start, corners[corners.len() - 1]).0);
                Surface::Plane(Plane::new(Frame::from_xy(from, to - from, start.ahead)?)?)
            } else {
                let mut points = Vec::with_capacity(corners.len() * count);
                for &q in &corners {
                    points.extend(path.way(&stops, q)?);
                }
                let weights = curve.weights().iter().flat_map(|&w| std::iter::repeat_n(w, count)).collect();
                let s = NurbsSurface::new(curve.degree(), 3, curve.knots().to_vec(), knots.clone(), corners.len(), count, points, weights)?;
                Surface::Nurbs(Box::new(s))
            };
            faces.push(brep.add_face(surface, true, side, &[])?);
        }
        below.push(brep.add_loop(&bottom.uses.iter().rev().map(|&(e, r)| (e, !r)).collect::<Vec<_>>())?);
        on_top.push(brep.add_loop(&top.uses)?);
    }
    for (loops, frame, up) in [(&below, frame, false), (&on_top, &above, true)] {
        if let Some((outer, holes)) = loops.split_first() {
            faces.push(brep.add_face(Surface::Plane(Plane::new(frame_at(frame, frame.origin)?)?), up, *outer, holes)?);
        }
    }
    let shell = brep.add_shell(&faces)?;
    brep.add_solid(&[shell])?;
    checked(brep, tol)
}
