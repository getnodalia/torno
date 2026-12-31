// SPDX-License-Identifier: MIT OR Apache-2.0
//! Boolean operations on solids with planar, cylindrical, conical and spherical faces, and with faces of
//! extruded splines (milestone M3, experimental).
//!
//! [`boolean`] takes two B-reps and returns their regularised union, intersection or difference as a
//! new, validated [`Brep`]. Faces that coincide, edges that overlap, tangent faces and features that
//! only touch are ordinary input: nothing assumes general position, or that anything is parallel to
//! an axis, and planar solids take the same path as curved ones.
//!
//! # How it works
//!
//! 1. **One pool of points, one record per surface** ([`scene`], [`record`]). Points within the linear
//!    tolerance of each other are one point, and faces of either operand that lie on one surface
//!    (either way round) share one record. Every later decision is made on pool and record numbers,
//!    so all the surfaces that meet at a point agree about it. The seams of the operands' faces
//!    are parametrisation, not geometry, and are dropped.
//! 2. **Arcs** ([`arcs`]). Every pair of surfaces is intersected in closed form
//!    ([`crate::intersect`]). Those curves and the borders of the faces are cut at the points of the
//!    pool that lie on them. Arcs with the same ends that run along each other are one arc.
//! 3. **Arrange each surface** ([`cells`]). The arcs in a surface cut it into cells; around a point
//!    they are ordered by direction and, where they are tangent, by curvature. For each
//!    cell four facts are found: is the material of `a` just above it, just below it, and the
//!    same for `b`. A face of an operand on this surface answers by its orientation; otherwise a ray
//!    cast from the roomiest point of the cell does.
//! 4. **Select.** The operation is applied to those facts on each side of the cell. The cell
//!    is boundary of the result exactly when the result has material on one side and not on the other,
//!    and the outward normal points to the empty side. Coincident faces with the same or opposite
//!    orientation need no rule of their own. Where two *different* surfaces run within the tolerance
//!    of each other all over a cell (a tangent sliver), one of them stands for both.
//! 5. **Pair and merge** ([`cells`], [`sheet`]). Around every arc the cells of the result are paired
//!    across the material between them, so each side of a face has exactly one neighbour and the
//!    shells are always manifold. Two cells of one surface that are each other's neighbour are one
//!    face, so the arc between them is never an edge.
//! 6. **Seams** ([`seam`]). A face that goes all the way round a cylinder, cone or sphere is cut
//!    along a meridian, and one that holds a pole is given an edge to it, which is the form the rest of
//!    the crate builds and checks.
//! 7. **Assemble** ([`assemble`]). Pieces that only touch along an edge or at a point become
//!    separate solids, and a solid that touches itself has coincident but distinct edges and
//!    vertices there. Shells are sorted into solids and voids by volume and containment.
//! 8. **Check.** The result goes through [`Brep::validate`]; a result that fails is an error, never a
//!    returned solid.
//!
//! # Limits
//!
//! * Two surfaces whose intersection has no closed form in [`crate::intersect`] are refused as
//!   unsupported as soon as faces on them are near each other: cylinders that touch from inside at one point and cross
//!   elsewhere (unless the faces have a corner there, as where a round meets another, or do not reach it), a cone off the axis of a cylinder or sphere, a plane that cuts a cone in a parabola or
//!   hyperbola, and two cones. Near is by their boxes and, for a cone, by the distances from its axis.
//! * An extruded spline meets planes, cylinders along the extrusion and itself. A sphere, a cone, a cylinder in another
//!   direction and another spline are refused unless they are proved to keep apart from it.
//! * Faces on a torus that do not go all the way round its tube, which rounds of circles make, meet surfaces about the torus's axis
//!   and planes through it. Anything else near them is refused, and so are whole tubes.
//! * A thread ([`crate::thread`]) is put aside before the operation and put back after it ([`aside`]). So it must be out of the box of
//!   the other operand, together with every face that its groove cuts, and end in one or two circles.
//! * Faces on revolved splines, ruled surfaces and general NURBS surfaces are refused.
//! * An operand that does not pass [`Brep::validate`] is refused. A result of this function has passed it and is not
//!   checked again, unless it was changed or the tolerance is another.
//! * An empty result (nothing in common, or everything cut away) is an error, because a `Brep`
//!   without a solid is not valid.
//! * Decisions compare distances with the linear tolerance. Features near that size (gaps, steps
//!   or slivers of a few tolerances, faces tilted against each other by about the tolerance over
//!   their length, contacts that are almost but not quite tangent) are snapped together or refused.
//! * The solids inside one operand must not overlap each other; that is not checked.

use crate::error::{BrepError, Result};
use crate::surface::Surface;
use crate::tol::Tolerance;
use crate::topology::{Brep, Edge};

mod apart;
mod arcs;
mod aside;
mod assemble;
mod cells;
mod index;
mod record;
mod scene;
mod seam;
mod shape;
mod sheet;

pub(crate) use shape::height;

/// Where an edge meets a surface, or `None` when it lies on it (see [`shape`]).
pub(crate) fn contacts(edge: &Edge, surface: &Surface, tol: &Tolerance) -> Result<Option<Vec<f64>>> {
    shape::Span { curve: edge.curve.clone(), t0: edge.t0, t1: edge.t1 }.contacts(surface, tol.linear, tol.linear)
}

/// Which boolean operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOp {
    /// Everything in `a` or `b`.
    Union,
    /// Everything in both.
    Intersection,
    /// Everything in `a` and not in `b`.
    Difference,
}

impl BooleanOp {
    /// Whether a point is in the result, given whether it is in each operand.
    fn keeps(self, in_a: bool, in_b: bool) -> bool {
        match self {
            BooleanOp::Union => in_a || in_b,
            BooleanOp::Intersection => in_a && in_b,
            BooleanOp::Difference => in_a && !in_b,
        }
    }
}

/// Whether two solids have any volume in common.
pub(crate) fn share_volume(a: &Brep, b: &Brep, tol: &Tolerance) -> Result<bool> {
    // Threads are clear of the other operand, so they do not matter.
    let aside = aside::Aside::of(a, b, tol)?;
    let (a, b) = aside.as_ref().map_or((a, b), |x| (x.first(), x.second()));
    Ok(!is_empty(a, b, BooleanOp::Intersection, tol)?)
}

/// Whether all of `a`, which has no thread, is within `b`.
pub(crate) fn within(a: &Brep, b: &Brep, tol: &Tolerance) -> Result<bool> {
    let aside = aside::Aside::of(a, b, tol)?;
    let (a, b) = aside.as_ref().map_or((a, b), |x| (x.first(), x.second()));
    is_empty(a, b, BooleanOp::Difference, tol)
}

fn is_empty(a: &Brep, b: &Brep, op: BooleanOp, tol: &Tolerance) -> Result<bool> {
    let mut scene = scene::Scene::read(a, b, tol)?;
    let (arcs, layouts) = arcs::intersect_operands(&mut scene)?;
    Ok(cells::select(&scene, &arcs, &layouts, op)?.0.is_empty())
}

/// `a op b`, as one B-rep holding every solid of the result. See the [module
/// documentation](self) for how it works and what is refused.
pub fn boolean(a: &Brep, b: &Brep, op: BooleanOp, tol: &Tolerance) -> Result<Brep> {
    if let Some(aside) = aside::Aside::of(a, b, tol)? {
        let mut out = aside.put_back(plain(aside.first(), aside.second(), op, tol)?, op)?;
        let report = out.validate(tol);
        if !report.is_valid() {
            return Err(BrepError::topology(format!("the boolean result with its threads put back is not a valid solid:\n{report}")));
        }
        out.mark_valid(tol);
        return Ok(out);
    }
    plain(a, b, op, tol)
}

/// [`boolean`] of operands without threads.
fn plain(a: &Brep, b: &Brep, op: BooleanOp, tol: &Tolerance) -> Result<Brep> {
    let mut scene = scene::Scene::read(a, b, tol)?;
    let (arcs, layouts) = arcs::intersect_operands(&mut scene)?;
    let (faces, uses) = cells::select(&scene, &arcs, &layouts, op)?;
    if faces.is_empty() {
        return Err(BrepError::degenerate("the result of the operation is empty"));
    }
    let mut out = assemble::assemble(&scene, &faces, sheet::Sheet::new(&scene, &arcs, &faces, &uses)?)?;
    let report = out.validate(tol);
    if !report.is_valid() {
        return Err(BrepError::topology(format!("the boolean result is not a valid solid:\n{report}")));
    }
    out.mark_valid(tol);
    Ok(out)
}
