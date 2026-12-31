// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids between profiles in parallel planes.

use super::{MAX_DIM, checked, frame_at, revolve, ring, world};
use crate::curve::{Curve, Line};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Vec2, Vec3};
use crate::nurbs::NurbsCurve;
use crate::profile::{Piece, PieceKind, Profile2, Seg, check_simple, reverse_loop, signed_area};
use crate::ruled::{Ruled, winds_once};
use crate::surface::{Cone, Cylinder, Plane, Surface};
use crate::tol::Tolerance;
use crate::topology::Brep;
use std::f64::consts::TAU;
use std::sync::Arc;

/// The solid through `sections`, each a profile in the `xy` plane of `frame` and the height at which it is, in increasing
/// order.
///
/// * **Two sections** are joined by straight lines between points at equal parameters of their segments (an arc's being
///   those of the rational curve that it is, not its angles), the first segment of one with the first of the other and so on, so they need as many segments and starts that belong
///   together. A full circle takes the number of segments of the other section: it is cut where it is seen from its centre in the
///   directions of the other's corners. Sides are planes, cones and cylinders where the lines make one, ruled surfaces elsewhere.
/// * **Three circles** about one axis are joined by the surface whose radius is the square function of the height
///   through the three.
///
/// Refused: other sections, closed splines among the sections of two, and two sections for which it is not shown that no
/// section between them meets itself: every segment has to run the same way round its section's centre of area, seen from
/// there, and the two sections must not be turned too far against each other.
pub fn loft(sections: &[(f64, Profile2)], frame: &Frame, tol: &Tolerance) -> Result<Brep> {
    frame.validate()?;
    if sections.iter().any(|s| !s.0.is_finite()) {
        return Err(BrepError::non_finite("height of a section"));
    }
    if sections.iter().any(|s| s.0.abs() > MAX_DIM) || sections.windows(2).any(|w| !(w[1].0 - w[0].0 > tol.linear)) {
        return Err(BrepError::OutOfRange("the sections of a loft must be at increasing heights".into()));
    }
    let mut loops = Vec::with_capacity(sections.len());
    for (_, section) in sections {
        let pieces = section.resolve(tol)?;
        check_simple(&[&pieces], tol)?;
        loops.push(if signed_area(&pieces) < 0.0 { reverse_loop(&pieces)? } else { pieces });
    }
    match (sections, loops.as_slice()) {
        ([(z0, _), (z1, _)], [low, high]) => {
            let (low, high) = matched(low, high)?;
            checked(between(&low, &high, &frame_at(frame, world(frame, 0.0, 0.0, *z0))?, z1 - z0)?, tol)
        }
        ([(z0, _), (z1, _), (z2, _)], [a, b, c]) => {
            let (Some(a), Some(b), Some(c)) = (circle(a), circle(b), circle(c)) else {
                return Err(BrepError::unsupported("a loft through three sections that are not circles"));
            };
            if a.0.distance(b.0).max(a.0.distance(c.0)) > tol.linear {
                return Err(BrepError::unsupported("a loft through three circles that are not about one axis"));
            }
            // The square function of the height through the three radii, as a Bézier curve of the same.
            let s = (z1 - z0) / (z2 - z0);
            let middle = (b.1 - a.1 * (1.0 - s) * (1.0 - s) - c.1 * s * s) / (2.0 * s * (1.0 - s));
            let (from, to) = (Vec2::new(a.1, *z0), Vec2::new(c.1, *z2));
            if middle <= 0.0 && middle * middle >= a.1 * c.1 {
                return Err(BrepError::unsupported("a loft through three circles that narrows to nothing between them"));
            }
            let side = Seg::bezier(from, &[Vec2::new(middle, 0.5 * (z0 + z2)), to])?;
            let segs = vec![side, Seg::Line { to: Vec2::new(0.0, *z2) }, Seg::Line { to: Vec2::new(0.0, *z0) }, Seg::Line { to: from }];
            revolve(&Profile2 { start: from, segs }, &frame_at(frame, world(frame, a.0.x, a.0.y, 0.0))?, tol)
        }
        _ => Err(BrepError::unsupported(format!("a loft through {} sections (two, or three circles)", sections.len()))),
    }
}

/// The centre and radius of a loop that is one full circle.
fn circle(pieces: &[Piece]) -> Option<(Vec2, f64)> {
    match pieces {
        [p] if p.is_full_circle() => match p.kind {
            PieceKind::Arc { center, radius, .. } => Some((center, radius)),
            _ => None,
        },
        _ => None,
    }
}

/// Two loops of as many pieces.
fn matched(low: &[Piece], high: &[Piece]) -> Result<(Vec<Piece>, Vec<Piece>)> {
    let (low, high) = match (circle(low), circle(high)) {
        (Some((c, r)), None) => (cut_circle(c, r, high)?, high.to_vec()),
        (None, Some((c, r))) => (low.to_vec(), cut_circle(c, r, low)?),
        // Two circles are joined straight up, wherever they start.
        (Some(_), Some((center, radius))) => {
            let a0 = low.first().and_then(|p| if let PieceKind::Arc { a0, .. } = p.kind { Some(a0) } else { None }).unwrap_or(0.0);
            let from = center + Vec2::new(radius * a0.cos(), radius * a0.sin());
            (low.to_vec(), vec![Piece { from, to: from, kind: PieceKind::Arc { center, radius, a0, sweep: TAU } }])
        }
        _ => (low.to_vec(), high.to_vec()),
    };
    if low.len() != high.len() {
        return Err(BrepError::unsupported(format!("a loft between sections of {} and {} segments", low.len(), high.len())));
    }
    Ok((low, high))
}

/// The circle cut in the directions of the corners of `like`.
fn cut_circle(center: Vec2, radius: f64, like: &[Piece]) -> Result<Vec<Piece>> {
    let around = centre(like);
    let angles: Vec<f64> = like.iter().map(|p| p.from - around).map(|d| d.y.atan2(d.x)).collect();
    let mut out = Vec::with_capacity(like.len());
    let mut total = 0.0;
    let at = |a: f64| center + Vec2::new(radius * a.cos(), radius * a.sin());
    for (i, &a0) in angles.iter().enumerate() {
        let next = angles[(i + 1) % angles.len()];
        let sweep = if angles.len() == 1 { TAU } else { (next - a0).rem_euclid(TAU) };
        total += sweep;
        out.push(Piece { from: at(a0), to: at(next), kind: PieceKind::Arc { center, radius, a0, sweep } });
    }
    if (total - TAU).abs() > 1.0e-9 || out.iter().any(|p| p.from.distance(p.to) <= Tolerance::DEFAULT.linear) {
        return Err(BrepError::unsupported("a loft between a circle and a section whose corners do not go round it once"));
    }
    Ok(out)
}

/// The mean of the pieces' ends and middles, near the middle of the loop.
fn centre(pieces: &[Piece]) -> Vec2 {
    pieces.iter().fold(Vec2::ZERO, |sum, p| sum + p.from + p.at(0.5)) * (0.5 / pieces.len() as f64)
}

/// A piece as a curve over `[0, 1]` in the `xy` plane.
fn unit_curve(p: &Piece) -> Result<NurbsCurve> {
    let c = p.curve()?;
    let (lo, hi) = c.domain();
    if (lo, hi) == (0.0, 1.0) {
        return Ok(c.as_ref().clone());
    }
    let knots = c.knots().iter().map(|k| if *k == hi { 1.0 } else { (k - lo) / (hi - lo) }).collect();
    NurbsCurve::new(c.degree(), knots, c.control_points().to_vec(), c.weights().to_vec())
}

/// The surface of the lines between two pieces `height` apart.
fn side(low: &Piece, high: &Piece, curves: &(NurbsCurve, NurbsCurve), frame: &Frame, height: f64) -> Result<Surface> {
    match (&low.kind, &high.kind) {
        (PieceKind::Line, PieceKind::Line) => {
            let (d, e) = (low.to - low.from, high.to - high.from);
            if d.cross(e).abs() <= Tolerance::DEFAULT.angular * d.norm() * e.norm() && d.dot(e) > 0.0 {
                let up = high.from - low.from;
                let frame = Frame::from_xy(
                    world(frame, low.from.x, low.from.y, 0.0),
                    frame.x * d.x + frame.y * d.y,
                    frame.to_world(Vec3::new(up.x, up.y, height)) - frame.origin,
                )?;
                return Ok(Surface::Plane(Plane::new(frame)?));
            }
        }
        (&PieceKind::Arc { center: c, radius: r, a0: a, sweep: s }, &PieceKind::Arc { center: k, radius: q, a0: b, sweep: t }) => {
            let same = |x: f64| x.abs() * r.max(q) <= 1.0e-3 * Tolerance::DEFAULT.linear;
            if s > 0.0 && c.distance(k) <= 1.0e-3 * Tolerance::DEFAULT.linear && same(crate::math::wrap_pi(a - b)) && same(s - t) {
                if (q - r).abs() <= 1.0e-3 * Tolerance::DEFAULT.linear {
                    return Ok(Surface::Cylinder(Cylinder::new(frame_at(frame, world(frame, c.x, c.y, 0.0))?, r)?));
                }
                let apex = world(frame, c.x, c.y, height * r / (r - q));
                return Ok(Surface::Cone(Cone::new(frame_at(frame, apex)?, ((q - r).abs() / height).atan())?));
            }
        }
        _ => {}
    }
    let placed =
        |c: &NurbsCurve, z: f64| c.moved(&crate::math::Transform::between_frames(&Frame::WORLD, &frame_at(frame, world(frame, 0.0, 0.0, z))?));
    Ok(Surface::Ruled(Arc::new(Ruled::new(&placed(&curves.0, 0.0)?, &placed(&curves.1, height)?)?)))
}

fn between(low: &[Piece], high: &[Piece], frame: &Frame, height: f64) -> Result<Brep> {
    let mut curves = Vec::with_capacity(low.len());
    for (a, b) in low.iter().zip(high) {
        let (a, b) = (unit_curve(a)?, unit_curve(b)?);
        let breaks = |c: &NurbsCurve| c.pieces().iter().skip(1).map(|b| b.from).collect::<Vec<_>>();
        curves.push((a.with_breaks(&breaks(&b))?, b.with_breaks(&breaks(&a))?));
    }
    if !winds_once(&curves, (centre(low), centre(high))) {
        return Err(BrepError::unsupported("a loft between sections that turn back round their middle, or are turned against each other"));
    }
    let mut brep = Brep::new();
    let n = low.len();
    let (bottom, top) = (ring(&mut brep, frame, low, 0.0)?, ring(&mut brep, frame, high, height)?);
    let mut lines = Vec::with_capacity(n);
    for (i, (a, b)) in low.iter().zip(high).enumerate() {
        let (line, length) = Line::through(world(frame, a.from.x, a.from.y, 0.0), world(frame, b.from.x, b.from.y, height))?;
        lines.push(brep.add_edge(Curve::Line(line), 0.0, length, bottom.verts[i], top.verts[i])?);
    }
    let mut faces = Vec::with_capacity(n + 2);
    for (i, (a, b)) in low.iter().zip(high).enumerate() {
        let ((eb, rb), (et, rt)) = (bottom.uses[i], top.uses[i]);
        let boundary = brep.add_loop(&[(eb, rb), (lines[(i + 1) % n], false), (et, !rt), (lines[i], true)])?;
        faces.push(brep.add_face(side(a, b, &curves[i], frame, height)?, true, boundary, &[])?);
    }
    let floor = brep.add_loop(&bottom.uses.iter().rev().map(|&(e, r)| (e, !r)).collect::<Vec<_>>())?;
    faces.push(brep.add_face(Surface::Plane(Plane::new(*frame)?), false, floor, &[])?);
    let roof = brep.add_loop(&top.uses)?;
    faces.push(brep.add_face(Surface::Plane(Plane::new(frame_at(frame, world(frame, 0.0, 0.0, height))?)?), true, roof, &[])?);
    let shell = brep.add_shell(&faces)?;
    brep.add_solid(&[shell])?;
    Ok(brep)
}
