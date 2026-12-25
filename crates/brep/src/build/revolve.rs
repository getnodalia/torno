// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids of revolution, by a full turn or part of one.

use super::{MAX_DIM, checked, frame_at, spline_edge, world};
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::mass::shell_volume;
use crate::math::{Frame, Vec2, Vec3};
use crate::profile::{Piece, PieceKind, Profile, Profile2, check_simple};
use crate::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};
use crate::swept::{Revolution, extent_x};
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, FaceId, LoopId, VertexId};
use crate::uv::{loop_points, polygon_area};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// An edge and whether it is used against its direction.
type Use = (EdgeId, bool);

fn turned((e, reversed): Use) -> Use {
    (e, !reversed)
}

/// Revolve a closed profile in the `(x, z)` half-plane of `frame` a full turn about its `z` axis.
/// See [`revolve_by`].
pub fn revolve(profile: &Profile2, frame: &Frame, tol: &Tolerance) -> Result<Brep> {
    revolve_by(&Profile::new(profile.clone()), frame, TAU, tol)
}

/// Revolve a profile in the `(x, z)` half-plane of `frame` (`x ≥ 0` is the distance from the axis) about its `z` axis
/// by `angle` in `(0, 2π]`, counter-clockwise from the half-plane.
///
/// Pieces across the axis make planes, parallel ones cylinders, inclined ones cones. Arcs about a centre on the
/// axis make spheres, others tori ([`Torus::swept`]), also when the circle of the arc touches or crosses the axis as
/// long as the arc does not cross it. Segments on the axis make no face.
///
/// * **A full turn.** Every other piece makes one face. One that touches the axis at an end is bounded by the circle at
///   the other end alone (the axis point is a pole of the surface and not a vertex); one from axis to axis has a
///   seam between two pole vertices; the rest have a seam edge. A cavity on the axis and a hole of the
///   profile make a void.
/// * **Part of a turn** adds two flat ends, which share the segments on the axis as edges. When the ends lie in
///   one plane (half a turn) and share a segment, they are one face.
///
/// Refused: profiles that cross the axis, or cross or touch themselves; an angle so small, or so near a full
/// turn, that a corner of one end is within the tolerance of the same corner of the other.
pub fn revolve_by(profile: &Profile, frame: &Frame, angle: f64, tol: &Tolerance) -> Result<Brep> {
    frame.validate()?;
    if !angle.is_finite() {
        return Err(BrepError::non_finite("angle of revolution"));
    }
    if !(angle > 0.0 && angle <= TAU + 1.0e-12) {
        return Err(BrepError::OutOfRange(format!("angle of revolution {angle} must be within (0, 2π]")));
    }
    let resolved = profile.resolve(tol)?;
    let loops: Vec<&[Piece]> = std::iter::once(&resolved.outer).chain(&resolved.holes).map(Vec::as_slice).collect();
    check_simple(&loops, tol)?;
    let loops = loops.into_iter().map(|l| on_the_half_plane(l, tol)).collect::<Result<Vec<_>>>()?;
    let corners = || loops.iter().flatten().map(|p| p.from.x).filter(|&x| x > 0.0);
    let widest = loops.iter().flatten().map(farthest).fold(0.0, f64::max);
    let extent = loops.iter().flatten().map(|p| p.from.y.abs()).fold(widest, f64::max);
    if extent > MAX_DIM {
        return Err(BrepError::OutOfRange(format!("a profile to revolve must stay within {MAX_DIM:e} of the origin")));
    }
    if widest * (TAU - angle) <= tol.linear {
        return full(&loops, frame, tol);
    }
    if corners().any(|x| 2.0 * x * (0.5 * angle).sin() <= tol.linear) {
        return Err(BrepError::degenerate(format!("a revolution by {angle} leaves its ends within the tolerance of each other")));
    }
    let half = widest * (angle - PI).abs() <= tol.linear;
    partial(&loops, frame, if half { PI } else { angle }, half, tol)
}

/// The largest distance of a piece from the axis.
fn farthest(p: &Piece) -> f64 {
    let ends = p.from.x.max(p.to.x);
    match &p.kind {
        &PieceKind::Arc { center, radius, a0, sweep } if passes(a0, sweep, 0.0) => ends.max(center.x + radius),
        PieceKind::Spline(c) => ends.max(extent_x(c).1),
        _ => ends,
    }
}

/// Whether an arc passes the direction `a`, ends included.
fn passes(a0: f64, sweep: f64, a: f64) -> bool {
    ((a - a0) * sweep.signum()).rem_euclid(TAU) <= sweep.abs()
}

/// A loop made ready to revolve: what is within the tolerance of the axis is on it, no segment on the axis follows
/// another, no arc touches the axis between its ends, and the loop starts on the axis if it reaches it.
fn on_the_half_plane(pieces: &[Piece], tol: &Tolerance) -> Result<Vec<Piece>> {
    let near = |x: f64| x.abs() <= tol.linear;
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len() + 2);
    for p in pieces {
        let mut p = p.clone();
        let mut touches = false;
        let mut least = p.from.x.min(p.to.x);
        if let PieceKind::Spline(c) = &p.kind {
            least = extent_x(c).0;
            if near(least) {
                return Err(BrepError::unsupported("a spline that reaches the axis it is revolved about"));
            }
        }
        if let PieceKind::Arc { center, radius, a0, sweep } = &mut p.kind {
            if near(center.x) {
                center.x = 0.0;
            } else if near(center.x - *radius) {
                center.x = *radius;
            }
            if passes(*a0, *sweep, PI) {
                least = least.min(center.x - *radius);
                touches = near(center.x - *radius);
            }
        }
        if least < -tol.linear {
            return Err(BrepError::Topology("the profile crosses the axis of revolution".into()));
        }
        for end in [&mut p.from, &mut p.to] {
            if near(end.x) {
                end.x = 0.0;
            }
        }
        if let (true, &PieceKind::Arc { center, radius, a0, sweep }) = (touches, &p.kind) {
            let at = Vec2::new(0.0, center.y);
            // The turn from the start to where the arc touches the axis.
            let first = ((PI - a0) * sweep.signum()).rem_euclid(TAU).copysign(sweep);
            let part = |from: Vec2, to: Vec2, a0: f64, sweep: f64| Piece { from, to, kind: PieceKind::Arc { center, radius, a0, sweep } };
            if p.is_full_circle() {
                out.push(part(at, at, PI.copysign(-sweep), sweep));
                continue;
            }
            if at.distance(p.from) > tol.linear && at.distance(p.to) > tol.linear {
                out.extend([part(p.from, at, a0, first), part(at, p.to, a0 + first, sweep - first)]);
                continue;
            }
        }
        out.push(p);
    }
    if let Some(k) = out.iter().position(|p| p.from.x == 0.0 && !on_axis(p)) {
        out.rotate_left(k);
    }
    let mut merged: Vec<Piece> = Vec::with_capacity(out.len());
    for p in out {
        match merged.last_mut() {
            Some(last) if on_axis(last) && on_axis(&p) => last.to = p.to,
            _ => merged.push(p),
        }
    }
    Ok(merged)
}

fn on_axis(p: &Piece) -> bool {
    matches!(p.kind, PieceKind::Line) && p.from.x == 0.0 && p.to.x == 0.0
}

/// The surface a piece sweeps, and whether its natural normal points out of the solid.
fn swept(p: &Piece, frame: &Frame, tol: &Tolerance) -> Result<(Surface, bool)> {
    let on_axis = |z: f64| frame_at(frame, world(frame, 0.0, 0.0, z));
    Ok(match &p.kind {
        PieceKind::Spline(c) => (Surface::Revolution(Arc::new(Revolution::new(*frame, c.as_ref().clone())?)), true),
        PieceKind::Line => {
            let (dx, dz) = (p.to.x - p.from.x, p.to.y - p.from.y);
            if dz.abs() <= tol.linear {
                (Surface::Plane(Plane::new(on_axis(p.from.y)?)?), dx < 0.0)
            } else if dx.abs() <= tol.linear {
                (Surface::Cylinder(Cylinder::new(*frame, p.from.x)?), dz > 0.0)
            } else {
                let apex = p.from.y - p.from.x * dz / dx;
                (Surface::Cone(Cone::new(on_axis(apex)?, (dx / dz).abs().atan())?), dz > 0.0)
            }
        }
        &PieceKind::Arc { center, radius, sweep, .. } => {
            let surface = if center.x == 0.0 {
                Surface::Sphere(Sphere::new(on_axis(center.y)?, radius)?)
            } else {
                Surface::Torus(Torus::swept(on_axis(center.y)?, center.x, radius)?)
            };
            (surface, sweep > 0.0)
        }
    })
}

/// Vertices and edges of a profile put into a half-plane through the axis.
struct End {
    /// `x` away from the axis, `y` along it.
    plane: Frame,
}

impl End {
    fn new(frame: &Frame, angle: f64) -> Result<End> {
        let (s, c) = if angle == PI { (0.0, -1.0) } else { angle.sin_cos() };
        Ok(End { plane: Frame::from_xy(frame.origin, frame.x * c + frame.y * s, frame.z)? })
    }

    fn vertex(&self, brep: &mut Brep, p: Vec2) -> Result<VertexId> {
        brep.add_vertex(self.plane.to_world(Vec3::new(p.x, p.y, 0.0)))
    }

    /// The piece as an edge between two vertices, used in the direction of the profile.
    fn edge(&self, brep: &mut Brep, p: &Piece, from: VertexId, to: VertexId) -> Result<Use> {
        let at = |q: Vec2| self.plane.to_world(Vec3::new(q.x, q.y, 0.0));
        Ok(match &p.kind {
            PieceKind::Spline(c) => (spline_edge(brep, c, &self.plane, from, to)?, false),
            PieceKind::Line => {
                let (line, length) = Line::through(at(p.from), at(p.to))?;
                (brep.add_edge(Curve::Line(line), 0.0, length, from, to)?, false)
            }
            &PieceKind::Arc { center, radius, a0, sweep } => {
                let circle = Curve::Circle(Circle::new(frame_at(&self.plane, at(center))?, radius)?);
                if sweep > 0.0 {
                    (brep.add_edge(circle, a0, a0 + sweep, from, to)?, false)
                } else {
                    (brep.add_edge(circle, a0 + sweep, a0, to, from)?, true)
                }
            }
        })
    }
}

/// The edge that the start of a piece describes, from the first end to the last.
fn parallel(brep: &mut Brep, frame: &Frame, p: Vec2, angle: f64, from: VertexId, to: VertexId) -> Result<EdgeId> {
    let circle = Circle::new(frame_at(frame, world(frame, 0.0, 0.0, p.y))?, p.x)?;
    brep.add_edge(Curve::Circle(circle), 0.0, angle, from, to)
}

fn full(loops: &[Vec<Piece>], frame: &Frame, tol: &Tolerance) -> Result<Brep> {
    let mut brep = Brep::new();
    let end = End::new(frame, 0.0)?;
    // Between two points on the axis the profile bounds one shell, and so does every loop that does not reach the axis.
    let mut shells: Vec<Vec<FaceId>> = Vec::new();
    for pieces in loops {
        let n = pieces.len();
        let mut rings: Vec<Option<(VertexId, EdgeId)>> = Vec::with_capacity(n);
        for p in pieces {
            rings.push(if p.from.x == 0.0 {
                None
            } else {
                let v = end.vertex(&mut brep, p.from)?;
                Some((v, parallel(&mut brep, frame, p.from, TAU, v, v)?))
            });
        }
        shells.push(Vec::new());
        for (i, p) in pieces.iter().enumerate() {
            if p.from.x == 0.0 {
                shells.push(Vec::new());
            }
            if on_axis(p) {
                continue;
            }
            let (surface, same) = swept(p, frame, tol)?;
            let (boundary, hole) = match (rings[i], rings[(i + 1) % n]) {
                (Some((_, a)), Some((_, b))) if matches!(surface, Surface::Plane(_)) => {
                    let ((big, big_use), (small, small_use)) = if p.from.x > p.to.x { ((a, false), (b, true)) } else { ((b, true), (a, false)) };
                    (vec![(big, big_use)], Some((small, small_use)))
                }
                (Some((va, a)), Some((vb, b))) => {
                    let seam = end.edge(&mut brep, p, va, vb)?;
                    (vec![(a, false), seam, (b, true), turned(seam)], None)
                }
                // One end on the axis: the circle at the other is the whole boundary.
                (None, Some((_, b))) => (vec![(b, true)], None),
                (Some((_, a)), None) => (vec![(a, false)], None),
                (None, None) => (pole_to_pole(&mut brep, &end, p, tol)?, None),
            };
            let outer = brep.add_loop(&boundary)?;
            let holes = hole.map(|h| brep.add_loop(&[h])).transpose()?;
            let face = brep.add_face(surface, same, outer, holes.as_slice())?;
            if let Some(shell) = shells.last_mut() {
                shell.push(face);
            }
        }
    }
    let mut ids = Vec::new();
    for faces in shells.iter().filter(|s| !s.is_empty()) {
        let shell = brep.add_shell(faces)?;
        ids.push((shell_volume(&brep, shell)?, shell));
    }
    // The one that encloses the rest first.
    ids.sort_by(|a, b| b.0.total_cmp(&a.0));
    if ids.is_empty() {
        return Err(BrepError::degenerate("the profile makes no faces"));
    }
    brep.add_solid(&ids.iter().map(|x| x.1).collect::<Vec<_>>())?;
    checked(brep, tol)
}

/// The boundary of a face swept by an arc from the axis to the axis: a meridian there and back.
fn pole_to_pole(brep: &mut Brep, end: &End, p: &Piece, tol: &Tolerance) -> Result<Vec<Use>> {
    let (from, to) = (end.vertex(brep, p.from)?, end.vertex(brep, p.to)?);
    let PieceKind::Arc { center, radius, a0, sweep } = p.kind else {
        return Err(BrepError::topology("a straight piece from the axis to the axis"));
    };
    if p.from.distance(p.to) > tol.linear {
        let seam = end.edge(brep, p, from, to)?;
        return Ok(vec![seam, turned(seam)]);
    }
    // A whole horn torus: its poles are two vertices at one point, and an edge between them would be closed.
    let half = 0.5 * sweep;
    let part = |from: Vec2, to: Vec2, a0: f64| Piece { from, to, kind: PieceKind::Arc { center, radius, a0, sweep: half } };
    let middle = p.at(0.5);
    let v = end.vertex(brep, middle)?;
    let one = end.edge(brep, &part(p.from, middle, a0), from, v)?;
    let two = end.edge(brep, &part(middle, p.to, a0 + half), v, to)?;
    Ok(vec![one, two, turned(two), turned(one)])
}

/// One loop of the profile as it is at both ends of a partial revolution.
#[derive(Default)]
struct Track {
    /// Every piece at the first end, and at the last, in the direction of the profile.
    first: Vec<Use>,
    last: Vec<Use>,
}

fn partial(loops: &[Vec<Piece>], frame: &Frame, angle: f64, half: bool, tol: &Tolerance) -> Result<Brep> {
    let mut brep = Brep::new();
    let ends = [End::new(frame, 0.0)?, End::new(frame, angle)?];
    // The ends are one face when they lie in one plane and share an edge.
    let joined = half && loops.iter().flatten().any(on_axis);
    let mut faces: Vec<FaceId> = Vec::new();
    let mut tracks: Vec<Track> = Vec::new();
    for pieces in loops {
        let n = pieces.len();
        let axial = |i: usize| on_axis(&pieces[i % n]);
        // A piece straight across the axis runs on into its image at the other end, with nothing between them.
        let across = |i: usize| {
            let p = &pieces[i];
            let straight = matches!(p.kind, PieceKind::Line) && (p.to.y - p.from.y).abs() <= tol.linear;
            joined && straight && ((p.from.x == 0.0 && axial(i + n - 1)) || (p.to.x == 0.0 && axial(i + 1)))
        };
        let mut corners: Vec<[Option<VertexId>; 2]> = Vec::with_capacity(n);
        for (i, p) in pieces.iter().enumerate() {
            corners.push(if p.from.x > 0.0 {
                [Some(ends[0].vertex(&mut brep, p.from)?), Some(ends[1].vertex(&mut brep, p.from)?)]
            } else if (axial(i) && across((i + n - 1) % n)) || (axial(i + n - 1) && across(i)) {
                [None, None]
            } else {
                let v = ends[0].vertex(&mut brep, p.from)?;
                [Some(v), Some(v)]
            });
        }
        let mut track = Track::default();
        let gone = || BrepError::topology("a corner on the axis has no vertex");
        for (i, p) in pieces.iter().enumerate() {
            let (a, b) = (corners[i], corners[(i + 1) % n]);
            if on_axis(p) {
                // Shared by the two ends, or inside the one face they are.
                if !joined {
                    let e = ends[0].edge(&mut brep, p, a[0].ok_or_else(gone)?, b[0].ok_or_else(gone)?)?;
                    track.first.push(e);
                    track.last.push(e);
                }
                continue;
            }
            if across(i) {
                let (off, x) = if p.from.x > 0.0 { (a, p.from) } else { (b, p.to) };
                let at = |end: &End| end.plane.to_world(Vec3::new(x.x, x.y, 0.0));
                let (mut from, mut to) = ((off[0], at(&ends[0])), (off[1], at(&ends[1])));
                if p.from.x == 0.0 {
                    std::mem::swap(&mut from, &mut to);
                }
                let (line, length) = Line::through(from.1, to.1)?;
                let e = brep.add_edge(Curve::Line(line), 0.0, length, from.0.ok_or_else(gone)?, to.0.ok_or_else(gone)?)?;
                track.first.push((e, false));
                track.last.push((e, true));
            } else {
                track.first.push(ends[0].edge(&mut brep, p, a[0].ok_or_else(gone)?, b[0].ok_or_else(gone)?)?);
                track.last.push(ends[1].edge(&mut brep, p, a[1].ok_or_else(gone)?, b[1].ok_or_else(gone)?)?);
            }
        }
        let mut arcs: Vec<Option<EdgeId>> = Vec::with_capacity(n);
        for (p, c) in pieces.iter().zip(&corners) {
            arcs.push(match c {
                [Some(from), Some(to)] if p.from.x > 0.0 => Some(parallel(&mut brep, frame, p.from, angle, *from, *to)?),
                _ => None,
            });
        }
        let sides = pieces.iter().enumerate().filter(|(_, p)| !joined || !on_axis(p)).zip(track.first.iter().zip(&track.last));
        for ((i, p), (&first, &last)) in sides {
            if on_axis(p) {
                continue;
            }
            let mut boundary = vec![turned(first)];
            boundary.extend(arcs[i].map(|e| (e, false)));
            if last.0 != first.0 {
                boundary.push(last);
            }
            boundary.extend(arcs[(i + 1) % n].map(|e| (e, true)));
            let (surface, same) = swept(p, frame, tol)?;
            let outer = brep.add_loop(&boundary)?;
            faces.push(brep.add_face(surface, same, outer, &[])?);
        }
        tracks.push(track);
    }
    let first = Surface::Plane(Plane::new(ends[0].plane)?);
    if joined {
        let boundaries = joined_ends(&mut brep, loops, &tracks)?;
        let (outer, holes) = outer_first(&brep, boundaries, &ends[0].plane)?;
        faces.push(brep.add_face(first, true, outer, &holes)?);
    } else {
        let mut one = Vec::new();
        let mut other = Vec::new();
        for t in &tracks {
            one.push(brep.add_loop(&t.first)?);
            other.push(brep.add_loop(&t.last.iter().rev().map(|&u| turned(u)).collect::<Vec<_>>())?);
        }
        for (surface, same, list) in [(first, true, one), (Surface::Plane(Plane::new(ends[1].plane)?), false, other)] {
            let (outer, holes) = list.split_first().ok_or_else(|| BrepError::invalid("a profile without a loop"))?;
            faces.push(brep.add_face(surface, same, *outer, holes)?);
        }
    }
    let shell = brep.add_shell(&faces)?;
    brep.add_solid(&[shell])?;
    checked(brep, tol)
}

/// The boundaries of two ends that are one face: along the first end in the direction of the profile, and where
/// that comes to a segment on the axis, back along the last one.
fn joined_ends(brep: &mut Brep, loops: &[Vec<Piece>], tracks: &[Track]) -> Result<Vec<LoopId>> {
    let mut out = Vec::new();
    for (pieces, track) in loops.iter().zip(tracks) {
        // The runs of pieces between segments on the axis: each goes out along one end and back along the other.
        let mut runs: Vec<Vec<usize>> = vec![Vec::new()];
        let mut k = 0;
        for p in pieces {
            if on_axis(p) {
                runs.push(Vec::new());
            } else {
                if let Some(run) = runs.last_mut() {
                    run.push(k);
                }
                k += 1;
            }
        }
        if runs.len() == 1 {
            out.push(brep.add_loop(&track.first)?);
            out.push(brep.add_loop(&track.last.iter().rev().map(|&u| turned(u)).collect::<Vec<_>>())?);
            continue;
        }
        // The last run goes on into the first.
        if let Some(mut tail) = runs.pop() {
            tail.append(&mut runs[0]);
            runs[0] = tail;
        }
        for run in runs.iter().filter(|r| !r.is_empty()) {
            let mut boundary: Vec<Use> = run.iter().map(|&i| track.first[i]).collect();
            for &i in run.iter().rev() {
                let back = turned(track.last[i]);
                if !boundary.contains(&back) {
                    boundary.push(back);
                }
            }
            out.push(brep.add_loop(&boundary)?);
        }
    }
    Ok(out)
}

/// The boundary that encloses the others, and the others.
fn outer_first(brep: &Brep, mut loops: Vec<LoopId>, plane: &Frame) -> Result<(LoopId, Vec<LoopId>)> {
    let mut best = (f64::NEG_INFINITY, 0);
    for (k, &l) in loops.iter().enumerate() {
        let points = loop_points(brep, l, 1.0e-2)?;
        let flat: Vec<Vec2> = points.iter().map(|&p| plane.to_local(p)).map(|p| Vec2::new(p.x, p.y)).collect();
        let area = polygon_area(&flat).abs();
        if area > best.0 {
            best = (area, k);
        }
    }
    if loops.is_empty() {
        return Err(BrepError::topology("a flat end without a boundary"));
    }
    Ok((loops.swap_remove(best.1), loops))
}
