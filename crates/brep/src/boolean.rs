// SPDX-License-Identifier: MIT OR Apache-2.0
//! Boolean operations on planar solids (milestone M3, experimental).
//!
//! [`boolean`] takes two B-reps bounded by planar faces with straight edges and returns their
//! regularised union, intersection or difference as a new, validated [`Brep`]. Coplanar faces,
//! collinear edges and features that touch at an edge or a vertex are ordinary input: nothing
//! assumes general position, or that anything is parallel to an axis.
//!
//! # How it works
//!
//! 1. **One pool of points** ([`planar`]). Every vertex of both operands, every crossing of an edge
//!    of one with a face of the other and every crossing of two edges goes into one pool where
//!    points within the linear tolerance are the same point. Faces of both operands that lie in
//!    one plane (either way up) share one plane record. Every later decision is made on pool and
//!    plane numbers, so all the planes that meet at a point agree about it.
//! 2. **Arrange each plane** ([`arrange`]). In each plane, the edges of the faces lying in it and the
//!    segments where the other operand's faces cross them cut the plane into cells. For
//!    each cell four facts are found: is the material of `a` just above it, just below it, and the
//!    same for `b`. A face of an operand in this plane answers by its orientation; otherwise a ray
//!    cast from inside the cell does.
//! 3. **Select.** The operation is applied to those facts on each side of the cell. The cell
//!    is boundary of the result exactly when the result has material on one side and not on the other,
//!    and the outward normal points to the empty side. Coplanar faces with the same or opposite
//!    orientation need no rule of their own, and films of zero thickness cannot occur.
//! 4. **Pair and merge.** Around every segment the cells of the result are paired across the
//!    material between them, so each side of a face has exactly one neighbour and the shells are
//!    always manifold. Two cells of one plane that are each other's neighbour are one face, so the
//!    edge between them is never made: coplanar pieces come out merged, with holes where they belong.
//! 5. **Assemble** ([`assemble`]). Pieces that only touch along an edge or at a point become
//!    separate solids, and a solid that touches itself has coincident but distinct edges and
//!    vertices there. Straight runs of edges are merged, and shells are sorted into solids and
//!    voids by volume and containment.
//! 6. **Check.** The result goes through [`Brep::validate`]; a result that fails is an error, never a
//!    returned solid.
//!
//! # Limits
//!
//! * Curved faces and curved edges are refused as unsupported.
//! * An operand that does not pass [`Brep::validate`] is refused.
//! * An empty result (nothing in common, or everything cut away) is an error, because a `Brep`
//!   without a solid is not valid.
//! * Decisions compare distances with the linear tolerance. Features near that size (gaps, steps
//!   or slivers of a few tolerances, faces tilted against each other by about the tolerance over
//!   their length) are snapped together or refused.
//! * The solids inside one operand must not overlap each other; that is not checked.

use crate::error::{BrepError, Result};
use crate::tol::Tolerance;
use crate::topology::Brep;

mod arrange;
mod assemble;
mod planar;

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

/// `a op b`, as one B-rep holding every solid of the result. See the [module
/// documentation](self) for how it works and what is refused.
pub fn boolean(a: &Brep, b: &Brep, op: BooleanOp, tol: &Tolerance) -> Result<Brep> {
    let mut scene = planar::Scene::read(a, b, tol)?;
    let layouts = arrange::intersect(&mut scene)?;
    let (faces, mates) = arrange::select(&scene, &layouts, op)?;
    if faces.is_empty() {
        return Err(BrepError::degenerate("the result of the operation is empty"));
    }
    let out = assemble::assemble(&scene, &faces, &mates)?;
    let report = out.validate(tol);
    if !report.is_valid() {
        return Err(BrepError::topology(format!("the boolean result is not a valid solid:\n{report}")));
    }
    Ok(out)
}
