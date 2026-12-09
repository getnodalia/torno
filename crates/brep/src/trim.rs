// SPDX-License-Identifier: MIT OR Apache-2.0
//! Trimming a curve to a face (milestone M2, experimental): the part of a whole intersection
//! curve that lies on the face, with where it enters and leaves.
//!
//! [`trim_to_face`] takes a curve that lies on the face's surface (typically a branch returned
//! by [`crate::intersect::intersect`]) and returns the parameter intervals of it that are inside
//! the face. At each end that is not the curve's own end, it names the boundary edge the curve
//! crosses, the parameter on that edge, the point, and the vertex when the crossing is at one.
//! These are exactly the inputs [`Brep::split_edge`](crate::topology::Brep::split_edge) and
//! [`Brep::split_face`](crate::topology::Brep::split_face) need.
//!
//! # How, and what it does not promise
//!
//! The curve is sampled (at least 512 points, more for faces with long boundaries); each sample
//! is classified inside or outside the face ([`FaceRegion`], exact on the sampled boundary), and
//! every change of class is bisected down to rounding and then **refined against the real edge**
//! by alternating projection between the curve and the edge, so the reported crossing is on the
//! edge to the linear tolerance, not on the polygon that approximates it.
//!
//! * A piece of the curve shorter than the sample spacing between two crossings, and a tangential
//!   touch of the boundary that never crosses it, can be missed. Closed-form crossings for
//!   line and circle pairs will replace the sampling where it matters.
//! * A curve that runs along the boundary (collinear with an edge) is refused as unsupported.
//! * A crossing where the curve meets an edge at a very small angle may not converge; that is
//!   an error, never a guess.

use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::math::Point3;
use crate::region::FaceRegion;
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, FaceId, VertexId};
use std::collections::HashSet;

/// Chord tolerance for sampling the face boundary (mm).
const BOUNDARY_CHORD: f64 = 1.0e-5;
/// The fewest samples taken along the curve.
const MIN_SAMPLES: usize = 512;
/// The most samples taken along the curve.
const MAX_SAMPLES: usize = 16_384;
/// Bisection steps (the bracket shrinks by `2^-80`, far below the rounding of a parameter).
const BISECT_STEPS: usize = 80;
/// Alternating-projection steps allowed per crossing.
const REFINE_STEPS: usize = 200;
/// Consecutive samples this close (in linear tolerances) to the boundary mean "along the boundary".
const ALONG: f64 = 10.0;

/// Where a curve crosses a face's boundary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundaryHit {
    /// The boundary edge crossed.
    pub edge: EdgeId,
    /// The parameter on that edge's curve.
    pub edge_t: f64,
    /// The crossing point, on the edge.
    pub point: Point3,
    /// The vertex of the edge the crossing coincides with (within the linear tolerance), if any.
    pub vertex: Option<VertexId>,
}

/// One end of a piece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PieceEnd {
    /// The curve crosses the face's boundary here.
    Boundary(BoundaryHit),
    /// The curve itself ends here, inside the face (a NURBS curve's end).
    CurveEnd,
}

/// A part of the curve inside the face: `curve(t)` for `t0 <= t <= t1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub t0: f64,
    pub t1: f64,
    pub start: PieceEnd,
    pub end: PieceEnd,
    /// The whole closed curve (one full period) lies inside the face: no crossings.
    pub closed: bool,
}

/// The parts of `curve` that lie inside `face`, in order of increasing parameter (a closed curve
/// may start anywhere and may run past one period). `curve` must lie on the face's surface within
/// the linear tolerance; this is checked at the samples.
pub fn trim_to_face(brep: &Brep, face: FaceId, curve: &Curve, tol: &Tolerance) -> Result<Vec<Piece>> {
    let f = brep.face(face)?;
    let region = FaceRegion::of_face(brep, f, BOUNDARY_CHORD)?;
    let edges = boundary_edges(brep, face)?;
    let (lo, hi, period) = window(curve, &region)?;
    let boundary_points: usize = region.boundary().iter().map(Vec::len).sum();
    let n = (2 * boundary_points).clamp(MIN_SAMPLES, MAX_SAMPLES);
    let step = (hi - lo) / n as f64;
    let count = if period.is_some() { n } else { n + 1 };
    let ts: Vec<f64> = (0..count).map(|k| lo + step * k as f64).collect();

    let mut inside = Vec::with_capacity(count);
    let mut near = 0usize;
    for &t in &ts {
        let p = curve.point(t);
        if !p.is_finite() {
            return Err(BrepError::non_finite("a point of the curve"));
        }
        if f.surface.closest_point(p)?.distance > tol.linear {
            return Err(BrepError::invalid("the curve does not lie on the face's surface"));
        }
        near = if region.clearance(p) <= ALONG * tol.linear { near + 1 } else { 0 };
        if near >= 3 {
            return Err(BrepError::unsupported("a curve that runs along the face's boundary"));
        }
        inside.push(region.contains(p)?);
    }

    let mut pieces = Vec::new();
    match period {
        Some(per) => {
            if inside.iter().all(|&b| b) {
                return Ok(vec![Piece { t0: lo, t1: lo + per, start: PieceEnd::CurveEnd, end: PieceEnd::CurveEnd, closed: true }]);
            }
            let Some(first_out) = inside.iter().position(|&b| !b) else { return Ok(pieces) };
            // Walk once around from the first outside sample so no piece wraps.
            let param = |k: usize| lo + step * k as f64;
            let mut k = first_out;
            let end = first_out + n;
            while k < end {
                if inside.get(k % n).copied().unwrap_or(false) {
                    let run_start = k;
                    while k < end && inside.get(k % n).copied().unwrap_or(false) {
                        k += 1;
                    }
                    // Samples run_start..k are inside; run_start - 1 and k (mod n) are outside.
                    let (ta, a) = crossing(brep, &edges, &region, curve, param(run_start - 1), param(run_start), step, tol)?;
                    let (tb, b) = crossing(brep, &edges, &region, curve, param(k), param(k - 1), step, tol)?;
                    push_piece(&mut pieces, ta, tb, a, b, tol);
                } else {
                    k += 1;
                }
            }
        }
        None => {
            let mut k = 0;
            while k < count {
                if inside.get(k).copied().unwrap_or(false) {
                    let run_start = k;
                    while k < count && inside.get(k).copied().unwrap_or(false) {
                        k += 1;
                    }
                    let start = if run_start == 0 {
                        (ts.first().copied().unwrap_or(lo), PieceEnd::CurveEnd)
                    } else {
                        let (t, h) = crossing(
                            brep,
                            &edges,
                            &region,
                            curve,
                            ts.get(run_start - 1).copied().unwrap_or(lo),
                            ts.get(run_start).copied().unwrap_or(lo),
                            step,
                            tol,
                        )?;
                        (t, PieceEnd::Boundary(h))
                    };
                    let end = if k >= count {
                        (ts.last().copied().unwrap_or(hi), PieceEnd::CurveEnd)
                    } else {
                        let (t, h) = crossing(
                            brep,
                            &edges,
                            &region,
                            curve,
                            ts.get(k).copied().unwrap_or(hi),
                            ts.get(k - 1).copied().unwrap_or(hi),
                            step,
                            tol,
                        )?;
                        (t, PieceEnd::Boundary(h))
                    };
                    if end.0 > start.0 {
                        pieces.push(Piece { t0: start.0, t1: end.0, start: start.1, end: end.1, closed: false });
                    }
                } else {
                    k += 1;
                }
            }
        }
    }
    Ok(pieces)
}

fn push_piece(pieces: &mut Vec<Piece>, ta: f64, tb: f64, a: BoundaryHit, b: BoundaryHit, tol: &Tolerance) {
    // A sliver between two crossings at the same point is a touch, not a piece.
    if tb > ta && a.point.distance(b.point) > tol.linear {
        pieces.push(Piece { t0: ta, t1: tb, start: PieceEnd::Boundary(a), end: PieceEnd::Boundary(b), closed: false });
    }
}

/// The parameter window to scan, and the period when the curve is closed by periodicity.
fn window(curve: &Curve, region: &FaceRegion) -> Result<(f64, f64, Option<f64>)> {
    if let Some(per) = curve.period() {
        return Ok((0.0, per, Some(per)));
    }
    match curve {
        Curve::Line(l) => {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in region.boundary().iter().flatten() {
                let t = (*p - l.origin).dot(l.direction);
                lo = lo.min(t);
                hi = hi.max(t);
            }
            if !(lo.is_finite() && hi.is_finite()) {
                return Err(BrepError::degenerate("the face has no boundary points"));
            }
            let margin = 0.1 * (hi - lo) + 1.0e-3;
            Ok((lo - margin, hi + margin, None))
        }
        _ => {
            let (a, b) = curve.natural_domain();
            if a.is_finite() && b.is_finite() && a < b {
                Ok((a, b, None))
            } else {
                Err(BrepError::unsupported("a curve with an unbounded parameter range other than a line"))
            }
        }
    }
}

fn boundary_edges(brep: &Brep, face: FaceId) -> Result<Vec<EdgeId>> {
    let mut seen = HashSet::new();
    let mut edges = Vec::new();
    for l in brep.face_loops(face)? {
        for &c in &brep.loop_(l)?.coedges {
            let e = brep.coedge(c)?.edge;
            if seen.insert(e) {
                edges.push(e);
            }
        }
    }
    Ok(edges)
}

/// Where the curve crosses the boundary between parameters `outside` and `inside` (one sample
/// each side), refined onto the real edge.
#[allow(clippy::too_many_arguments)]
fn crossing(
    brep: &Brep,
    edges: &[EdgeId],
    region: &FaceRegion,
    curve: &Curve,
    outside: f64,
    inside: f64,
    spacing: f64,
    tol: &Tolerance,
) -> Result<(f64, BoundaryHit)> {
    let (mut out_t, mut in_t) = (outside, inside);
    for _ in 0..BISECT_STEPS {
        let mid = 0.5 * (out_t + in_t);
        if mid == out_t || mid == in_t {
            break;
        }
        if region.contains(curve.point(mid))? {
            in_t = mid;
        } else {
            out_t = mid;
        }
    }
    let mut t = 0.5 * (out_t + in_t);
    // The nearest boundary edge to the bisected point.
    let p0 = curve.point(t);
    let mut best: Option<(EdgeId, f64)> = None;
    for &e in edges {
        let edge = brep.edge(e)?;
        let d = edge.curve.closest_point(p0, edge.t0, edge.t1)?.distance;
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((e, d));
        }
    }
    let (edge_id, _) = best.ok_or_else(|| BrepError::degenerate("the face has no boundary edges"))?;
    let edge = brep.edge(edge_id)?;
    // Alternating projection between the curve and the edge, inside a bracket around the crossing.
    let (mut lo, mut hi) = (t - spacing, t + spacing);
    let (dlo, dhi) = curve.natural_domain();
    lo = lo.max(dlo);
    hi = hi.min(dhi);
    let mut converged = false;
    for _ in 0..REFINE_STEPS {
        let q = edge.curve.closest_point(curve.point(t), edge.t0, edge.t1)?.point;
        let next = curve.closest_point(q, lo, hi)?.t;
        let done = (next - t).abs() <= 1.0e-15 * (1.0 + t.abs());
        t = next;
        if done {
            converged = true;
            break;
        }
    }
    let on_edge = edge.curve.closest_point(curve.point(t), edge.t0, edge.t1)?;
    if on_edge.distance > tol.linear {
        let why = if converged { "ended off the edge" } else { "did not converge" };
        return Err(BrepError::NotConverged(format!(
            "the crossing of the curve with a boundary edge {why} (the curve meets the edge at a very small angle or not at all)"
        )));
    }
    let point = on_edge.point;
    let vertex = [edge.start, edge.end].into_iter().find(|v| brep.vertex(*v).is_ok_and(|vx| tol.same_point(vx.point, point)));
    Ok((t, BoundaryHit { edge: edge_id, edge_t: on_edge.t, point, vertex }))
}
