// SPDX-License-Identifier: MIT OR Apache-2.0
//! Constructors: extrusion, revolution and the primitive solids built from them.
//!
//! Every solid is built as a closed shell whose faces follow the orientation convention of
//! [`crate::topology`] and is meant to pass [`Brep::validate`](crate::check). The tests build
//! each primitive and check it with the validity checker and the mass properties.
//!
//! * [`extrude`]: a [`Profile`] (outer loop with holes, lines, arcs and splines) swept along its frame's
//!   `z` by `height`. Line pieces make plane faces, arc pieces cylinder faces, splines extruded ones; a full circle
//!   or a closed spline gets a seam edge so that its side face is a rectangle in `(u, v)`.
//! * [`extrude_tapered`]: the same with the sides at a draft angle. Lines make planes, arcs cones.
//! * [`loft`]: a solid between two profiles in parallel planes, or through three circles.
//! * [`revolve`] and [`revolve_by`]: a profile in the `(x, z)` half-plane (`x` is the distance from the
//!   axis, `z` along it) turned about the frame's `z`, all the way or by any angle. See [`revolve_by`].
//!
//! Dimensions are checked, and every limit is a clear [`BrepError`], never a panic.

use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Transform, Vec2, Vec3};
use crate::nurbs::NurbsCurve;
use crate::profile::{Piece, PieceKind, Profile, Profile2, Seg, check_simple};
use crate::surface::{Cone, Cylinder, Plane, Surface};
use crate::swept::Extrusion;
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, LoopId, VertexId};
use std::f64::consts::PI;
use std::sync::Arc;

mod loft;
mod revolve;
mod sweep;
mod taper;

pub use loft::loft;
pub use revolve::{revolve, revolve_by};
pub use sweep::sweep;
pub use taper::extrude_tapered;

/// Largest extent accepted for a constructor's dimensions.
const MAX_DIM: f64 = 1.0e6;

fn dimension(x: f64, what: &str) -> Result<f64> {
    if !x.is_finite() {
        return Err(BrepError::non_finite(what));
    }
    if !(x > 0.0 && x <= MAX_DIM) {
        return Err(BrepError::OutOfRange(format!("{what} {x} must be within (0, {MAX_DIM:e}]")));
    }
    Ok(x)
}

fn world(frame: &Frame, x: f64, y: f64, z: f64) -> Point3 {
    frame.to_world(Vec3::new(x, y, z))
}

/// A frame with this frame's axes and a new origin.
fn frame_at(frame: &Frame, origin: Point3) -> Result<Frame> {
    Frame::from_xy(origin, frame.x, frame.y)
}

/// The finished solid, if it is one: whatever a constructor did not foresee ends here as an error.
fn checked(brep: Brep, tol: &Tolerance) -> Result<Brep> {
    let report = brep.validate(tol);
    if !report.is_valid() || report.shells.iter().any(|s| s.volume.is_none()) {
        return Err(BrepError::Topology(format!("the profile does not make a valid solid:\n{report}")));
    }
    Ok(brep)
}

/// A curve in the `xy` plane as the edge it is in the plane of `frame`.
fn spline_edge(brep: &mut Brep, c: &NurbsCurve, frame: &Frame, from: VertexId, to: VertexId) -> Result<EdgeId> {
    let (lo, hi) = c.domain();
    brep.add_edge(Curve::Nurbs(c.moved(&Transform::between_frames(&Frame::WORLD, frame))?), lo, hi, from, to)
}

struct Ring {
    verts: Vec<VertexId>,
    /// `uses[i]` is piece `i` traversed in the profile's direction.
    uses: Vec<(EdgeId, bool)>,
}

/// The vertices and edges of a profile loop placed at height `z` in `frame`.
fn ring(brep: &mut Brep, frame: &Frame, pieces: &[Piece], z: f64) -> Result<Ring> {
    let mut verts = Vec::with_capacity(pieces.len());
    for p in pieces {
        verts.push(brep.add_vertex(world(frame, p.from.x, p.from.y, z))?);
    }
    let n = pieces.len();
    let mut uses = Vec::with_capacity(n);
    for (i, p) in pieces.iter().enumerate() {
        let (va, vb) = (verts[i], verts[(i + 1) % n]);
        uses.push(match &p.kind {
            PieceKind::Spline(c) => (spline_edge(brep, c, &frame_at(frame, world(frame, 0.0, 0.0, z))?, va, vb)?, false),
            PieceKind::Line => {
                let (line, len) = Line::through(world(frame, p.from.x, p.from.y, z), world(frame, p.to.x, p.to.y, z))?;
                (brep.add_edge(Curve::Line(line), 0.0, len, va, vb)?, false)
            }
            &PieceKind::Arc { center, radius, a0, sweep } => {
                let circle = Circle::new(frame_at(frame, world(frame, center.x, center.y, z))?, radius)?;
                if sweep > 0.0 {
                    (brep.add_edge(Curve::Circle(circle), a0, a0 + sweep, va, vb)?, false)
                } else {
                    (brep.add_edge(Curve::Circle(circle), a0 + sweep, a0, vb, va)?, true)
                }
            }
        });
    }
    Ok(Ring { verts, uses })
}

/// Sweep `profile` (in the `x`–`y` plane of `frame`) along the frame's `z` by `height`.
pub fn extrude(profile: &Profile, frame: &Frame, height: f64, tol: &Tolerance) -> Result<Brep> {
    frame.validate()?;
    let height = dimension(height, "extrusion height")?;
    let resolved = profile.resolve(tol)?;
    let loops: Vec<&[Piece]> = std::iter::once(&resolved.outer).chain(&resolved.holes).map(Vec::as_slice).collect();
    if loops.iter().flat_map(|l| l.iter()).any(|p| matches!(p.kind, PieceKind::Spline(_))) {
        check_simple(&loops, tol)?;
    }
    let loops: Vec<(&[Piece], Vec<Piece>)> = loops.into_iter().map(|l| (l, l.to_vec())).collect();
    prism(&loops, frame, height, 0.0)
}

/// The solid between loops at the bottom and as many at `height`, the outer one first, which match piece by piece.
/// Away from the material, the top is `lean · height` further out.
fn prism(loops: &[(&[Piece], Vec<Piece>)], frame: &Frame, height: f64, lean: f64) -> Result<Brep> {
    let mut brep = Brep::new();
    let mut faces = Vec::new();
    let mut bottom_loops: Vec<LoopId> = Vec::new();
    let mut top_loops: Vec<LoopId> = Vec::new();
    for (pieces, above) in loops {
        let n = pieces.len();
        let bottom = ring(&mut brep, frame, pieces, 0.0)?;
        let top = ring(&mut brep, frame, above, height)?;
        let mut verticals = Vec::with_capacity(n);
        for (i, (low, high)) in pieces.iter().zip(above).enumerate() {
            let (pb, pt) = (world(frame, low.from.x, low.from.y, 0.0), world(frame, high.from.x, high.from.y, height));
            let (line, len) = Line::through(pb, pt)?;
            verticals.push(brep.add_edge(Curve::Line(line), 0.0, len, bottom.verts[i], top.verts[i])?);
        }
        for (i, piece) in pieces.iter().enumerate() {
            let j = (i + 1) % n;
            let (eb, rb) = bottom.uses[i];
            let (et, rt) = top.uses[i];
            let side = brep.add_loop(&[(eb, rb), (verticals[j], false), (et, !rt), (verticals[i], true)])?;
            let (surface, same_sense) = match &piece.kind {
                PieceKind::Spline(_) if lean != 0.0 => return Err(BrepError::unsupported("a draft angle on a spline")),
                PieceKind::Spline(c) => (Surface::Extrusion(Arc::new(Extrusion::new(*frame, NurbsCurve::clone(c))?)), true),
                PieceKind::Line => {
                    let d = frame.x * (piece.to.x - piece.from.x) + frame.y * (piece.to.y - piece.from.y);
                    let up = frame.z + d.cross(frame.z) * (lean / d.norm());
                    (Surface::Plane(Plane::new(Frame::from_xy(world(frame, piece.from.x, piece.from.y, 0.0), d, up)?)?), true)
                }
                &PieceKind::Arc { center, radius, sweep, .. } if lean != 0.0 => {
                    let apex = world(frame, center.x, center.y, -radius / (sweep.signum() * lean));
                    (Surface::Cone(Cone::new(frame_at(frame, apex)?, lean.abs().atan())?), sweep > 0.0)
                }
                &PieceKind::Arc { center, radius, sweep, .. } => {
                    (Surface::Cylinder(Cylinder::new(frame_at(frame, world(frame, center.x, center.y, 0.0))?, radius)?), sweep > 0.0)
                }
            };
            faces.push(brep.add_face(surface, same_sense, side, &[])?);
        }
        bottom_loops.push(brep.add_loop(&bottom.uses.iter().rev().map(|&(e, r)| (e, !r)).collect::<Vec<_>>())?);
        top_loops.push(brep.add_loop(&top.uses)?);
    }
    let plane_at = |z: f64| -> Result<Surface> { Ok(Surface::Plane(Plane::new(frame_at(frame, world(frame, 0.0, 0.0, z))?)?)) };
    if let Some((outer, holes)) = bottom_loops.split_first() {
        faces.push(brep.add_face(plane_at(0.0)?, false, *outer, holes)?);
    }
    if let Some((outer, holes)) = top_loops.split_first() {
        faces.push(brep.add_face(plane_at(height)?, true, *outer, holes)?);
    }
    let shell = brep.add_shell(&faces)?;
    brep.add_solid(&[shell])?;
    Ok(brep)
}

/// The box with one corner at the frame's origin and extents `dx`, `dy`, `dz` along its axes.
pub fn cuboid(frame: &Frame, dx: f64, dy: f64, dz: f64, tol: &Tolerance) -> Result<Brep> {
    let (dx, dy, dz) = (dimension(dx, "box width")?, dimension(dy, "box depth")?, dimension(dz, "box height")?);
    extrude(&Profile::new(Profile2::rectangle(0.0, 0.0, dx, dy)?), frame, dz, tol)
}

/// The cylinder of the given radius and height, its axis the frame's `z` from the origin.
pub fn cylinder(frame: &Frame, radius: f64, height: f64, tol: &Tolerance) -> Result<Brep> {
    let radius = dimension(radius, "cylinder radius")?;
    extrude(&Profile::new(Profile2::circle(Vec2::ZERO, radius)?), frame, dimension(height, "cylinder height")?, tol)
}

/// The cone or frustum with radius `r0` at the frame's origin and `r1` at `height` along `z`
/// (one of them may be zero, not both).
pub fn cone(frame: &Frame, r0: f64, r1: f64, height: f64, tol: &Tolerance) -> Result<Brep> {
    let height = dimension(height, "cone height")?;
    for (r, what) in [(r0, "cone base radius"), (r1, "cone top radius")] {
        if !r.is_finite() {
            return Err(BrepError::non_finite(what));
        }
        if !(0.0..=MAX_DIM).contains(&r) {
            return Err(BrepError::OutOfRange(format!("{what} {r} must be within [0, {MAX_DIM:e}]")));
        }
    }
    if r0 == 0.0 && r1 == 0.0 {
        return Err(BrepError::degenerate("a cone needs a non-zero radius at one end"));
    }
    let mut pts = vec![Vec2::ZERO];
    if r0 > 0.0 {
        pts.push(Vec2::new(r0, 0.0));
    }
    if r1 > 0.0 {
        pts.push(Vec2::new(r1, height));
    }
    pts.push(Vec2::new(0.0, height));
    revolve(&Profile2::polygon(&pts)?, frame, tol)
}

/// A sphere centred on the frame's origin: one face, bounded by a meridian run up and back down (its
/// seam, in the frame's `xz` plane), with a vertex at each pole.
pub fn sphere(frame: &Frame, radius: f64, tol: &Tolerance) -> Result<Brep> {
    let r = dimension(radius, "sphere radius")?;
    let profile =
        Profile2 { start: Vec2::new(0.0, -r), segs: vec![Seg::Arc { center: Vec2::ZERO, sweep: PI }, Seg::Line { to: Vec2::new(0.0, -r) }] };
    revolve(&profile, frame, tol)
}

/// A ring torus about the frame's `z` axis (`major > minor`).
pub fn torus(frame: &Frame, major: f64, minor: f64, tol: &Tolerance) -> Result<Brep> {
    let (major, minor) = (dimension(major, "torus major radius")?, dimension(minor, "torus minor radius")?);
    if major <= minor {
        return Err(BrepError::Unsupported("a torus needs major radius greater than minor radius (spindle and apple tori are not supported)".into()));
    }
    revolve(&Profile2::circle(Vec2::new(major, 0.0), minor)?, frame, tol)
}
