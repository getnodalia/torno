// SPDX-License-Identifier: MIT OR Apache-2.0
//! Imprinting a curve on a face (milestone M2, experimental): cut the face along every part of
//! the curve that lies inside it, splitting the boundary edges at the crossings so that the
//! neighbouring faces stay watertight.
//!
//! [`Brep::imprint_curve`] is [`trim_to_face`] followed by [`Brep::split_edge`] at each crossing
//! and [`Brep::split_face`] along each piece. It is the building block of booleans: imprint the
//! intersection curves of two solids on both, then classify the resulting faces.
//!
//! The operation is transactional: if any step is refused the B-rep is left exactly as it was.
//!
//! # What it does not do
//!
//! * A closed piece (a whole circle inside a face) needs an island, which is a new inner loop,
//!   and is refused as unsupported; so is a piece that ends inside the face.
//! * A piece must join two distinct vertices on the *outer* loop of the face it lies in. A piece
//!   that ends on a hole, or that starts and ends at one vertex, is refused.
//! * Several pieces of one curve are fine; several *curves* are imprinted one call at a time, and
//!   the caller finds the faces the earlier calls produced (see [`Imprint::faces`]).

use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::region::FaceRegion;
use crate::tol::Tolerance;
use crate::topology::{Brep, Chord, EdgeId, FaceId, VertexId};
use crate::trim::{BoundaryHit, PieceEnd, trim_to_face};

/// Chord tolerance for deciding which sub-face a piece lies in (mm).
const REGION_CHORD: f64 = 1.0e-5;

/// What an imprint changed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imprint {
    /// The faces the original face became, the original id first. One face when the curve
    /// does not cross it.
    pub faces: Vec<FaceId>,
    /// The new edges along the curve, one per piece.
    pub edges: Vec<EdgeId>,
    /// The vertices created by splitting boundary edges (crossings that were already vertices are
    /// not listed).
    pub vertices: Vec<VertexId>,
}

impl Brep {
    /// Cut `face` along the parts of `curve` inside it. `curve` must lie on the face's surface.
    ///
    /// On success the face keeps its id and the other faces are listed in the result; boundary
    /// edges crossed by the curve are split in every face that uses them. On error nothing changes.
    pub fn imprint_curve(&mut self, face: FaceId, curve: &Curve, tol: &Tolerance) -> Result<Imprint> {
        let mut work = self.clone();
        let out = work.imprint_in_place(face, curve, tol)?;
        *self = work;
        Ok(out)
    }

    /// Imprint every curve of `curves` on `face` in turn. A later curve is imprinted on each of the
    /// faces the earlier ones made, so it may end on an earlier chord (the chord is a boundary
    /// edge by then and is split at the crossing). The result lists every face `face` became, the
    /// original id first. On error nothing changes.
    pub fn imprint_curves(&mut self, face: FaceId, curves: &[Curve], tol: &Tolerance) -> Result<Imprint> {
        let mut work = self.clone();
        let mut out = Imprint { faces: vec![face], ..Imprint::default() };
        for curve in curves {
            for f in out.faces.clone() {
                let r = work.imprint_in_place(f, curve, tol)?;
                out.faces.extend(r.faces.into_iter().skip(1));
                out.edges.extend(r.edges);
                out.vertices.extend(r.vertices);
            }
        }
        *self = work;
        Ok(out)
    }

    fn imprint_in_place(&mut self, face: FaceId, curve: &Curve, tol: &Tolerance) -> Result<Imprint> {
        let pieces = trim_to_face(self, face, curve, tol)?;
        let mut out = Imprint { faces: vec![face], ..Imprint::default() };
        for piece in pieces {
            let (PieceEnd::Boundary(a), PieceEnd::Boundary(b)) = (piece.start, piece.end) else {
                return Err(BrepError::unsupported("a piece of curve that ends inside the face"));
            };
            if piece.closed {
                return Err(BrepError::unsupported("a closed curve inside a face (an island needs an inner loop)"));
            }
            let target = self.sub_face_containing(&out.faces, curve.point(0.5 * (piece.t0 + piece.t1)))?;
            let start = self.vertex_at_hit(target, &a, tol, &mut out.vertices)?;
            let end = self.vertex_at_hit(target, &b, tol, &mut out.vertices)?;
            let chord = Chord { curve: curve.clone(), t0: piece.t0, t1: piece.t1, start, end };
            let split = self.split_face(target, &chord, tol)?;
            out.edges.push(split.edge);
            out.faces.push(split.added);
        }
        Ok(out)
    }

    /// The one of `faces` that contains `p`.
    fn sub_face_containing(&self, faces: &[FaceId], p: crate::math::Point3) -> Result<FaceId> {
        for &f in faces {
            if FaceRegion::of_face(self, self.face(f)?, REGION_CHORD)?.contains(p)? {
                return Ok(f);
            }
        }
        Err(BrepError::topology("a piece of curve lies in none of the faces the imprint has made"))
    }

    /// The vertex at a crossing: an existing one within the tolerance, else a new one made by
    /// splitting the boundary edge of `face` the crossing lies on.
    fn vertex_at_hit(&mut self, face: FaceId, hit: &BoundaryHit, tol: &Tolerance, created: &mut Vec<VertexId>) -> Result<VertexId> {
        if let Some(v) = self.vertex_ids().find(|v| self.vertex(*v).is_ok_and(|x| tol.same_point(x.point, hit.point))) {
            return Ok(v);
        }
        for l in self.face_loops(face)? {
            let coedges = self.loop_(l)?.coedges.clone();
            for c in coedges {
                let id = self.coedge(c)?.edge;
                let e = self.edge(id)?.clone();
                let Some(t) = param_within(&e.curve, hit.edge_t, e.t0, e.t1) else { continue };
                if !tol.same_point(e.curve.point(t), hit.point) {
                    continue;
                }
                let split = self.split_edge(id, t, tol)?;
                created.push(split.vertex);
                return Ok(split.vertex);
            }
        }
        Err(BrepError::topology("a crossing lies on no boundary edge of the face"))
    }
}

/// `t` or its image one period away that falls inside `[t0, t1]` (to rounding), if any.
fn param_within(curve: &Curve, t: f64, t0: f64, t1: f64) -> Option<f64> {
    let slack = 1.0e-12 * (1.0 + t0.abs().max(t1.abs()));
    let inside = |x: f64| x >= t0 - slack && x <= t1 + slack;
    let mut candidates = vec![t];
    if let Some(p) = curve.period() {
        candidates.extend([t + p, t - p]);
    }
    candidates.into_iter().find(|&x| inside(x)).map(|x| x.clamp(t0, t1))
}
