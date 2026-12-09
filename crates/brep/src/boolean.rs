// SPDX-License-Identifier: MIT OR Apache-2.0
//! Boolean operations on planar solids in general position (milestone M3, experimental, first
//! step).
//!
//! [`boolean`] takes two solids bounded by planar faces without holes and returns their union,
//! intersection or difference as a new, validated [`Brep`]. It follows the design in
//! `docs/brep-roadmap.md`: imprint, classify, select, stitch, check.
//!
//! 1. **Imprint.** Every face of one solid is cut along the line where its plane meets the plane
//!    of each face of the other solid that the line passes through ([`Brep::imprint_curves`]).
//!    Cutting along the whole line, not only where the other face is, makes more pieces than
//!    needed (two pieces of one face that end up on the same side stay separate); that is valid
//!    and the extra edges between coplanar pieces are harmless.
//! 2. **Classify.** One interior point of each piece is classified against the other solid by a
//!    ray cast (parity of the crossings), retrying other directions when a ray grazes an edge.
//! 3. **Select.** Union keeps the pieces outside the other solid; intersection those inside;
//!    difference keeps the pieces of `a` outside `b` and the pieces of `b` inside `a`, reversed.
//! 4. **Stitch.** The kept pieces are rebuilt in a fresh arena with shared vertices and edges;
//!    an edge is split wherever another piece has a vertex on it, so the two sides agree.
//! 5. **Check.** The result goes through [`Brep::validate`]; a result that fails is an error,
//!    never a returned solid.
//!
//! # What it does not do
//!
//! Only straight-edged planar faces without holes; anything else is refused as unsupported. The
//! operands must be in **general position**: no two faces coplanar, no vertex of one on a face
//! or edge of the other, no edge of one on an edge of the other. Those are the degenerate
//! classes of ladder tier 02, which this step does **not** handle (a coplanar pair is refused;
//! a touching vertex or edge may be refused or, rarely, misclassified, which `validate`
//! usually, but not always, catches). Each operand must be one solid with one shell, and so must
//! the result: a union of disjoint solids, a difference that cuts the stock in two or leaves a
//! cavity, and an empty intersection are refused with an error.

use crate::curve::{Curve, Line};
use crate::error::{BrepError, Result};
use crate::intersect::{SurfaceIntersection, intersect};
use crate::math::{Point3, Vec2, Vec3};
use crate::region::FaceRegion;
use crate::surface::{Plane, Surface};
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, FaceId};
use crate::trim::trim_to_face;
use std::collections::HashMap;

/// Chord tolerance for the face regions used to classify (the faces are polygons, so exact).
const REGION_CHORD: f64 = 1.0e-5;
/// A ray hit this near a face boundary is ambiguous and the ray is replaced.
const GRAZE: f64 = 1.0e-7;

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

/// Where a piece lies relative to the other solid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Inside,
    Outside,
}

/// A kept face piece: its surface and sense, and the vertices of its outer loop in traversal order.
struct Poly {
    surface: Surface,
    same_sense: bool,
    pts: Vec<Point3>,
}

/// `a op b`. See the [module documentation](self) for what is supported.
pub fn boolean(a: &Brep, b: &Brep, op: BooleanOp, tol: &Tolerance) -> Result<Brep> {
    check_operand(a, "the first operand")?;
    check_operand(b, "the second operand")?;
    let a_cut = imprint_against(a, b, tol)?;
    let b_cut = imprint_against(b, a, tol)?;
    let (keep_a, keep_b, reverse_b) = match op {
        BooleanOp::Union => (Side::Outside, Side::Outside, false),
        BooleanOp::Intersection => (Side::Inside, Side::Inside, false),
        BooleanOp::Difference => (Side::Outside, Side::Inside, true),
    };
    // Classify against the original operands: imprinting only adds edges, it moves no face.
    let mut polys = pieces(&a_cut, b, keep_a, false, tol)?;
    polys.extend(pieces(&b_cut, a, keep_b, reverse_b, tol)?);
    stitch(polys, tol)
}

fn check_operand(b: &Brep, what: &str) -> Result<()> {
    if b.solid_count() != 1 {
        return Err(BrepError::unsupported(format!("{what} must hold exactly one solid")));
    }
    for f in b.face_ids() {
        let face = b.face(f)?;
        if !matches!(face.surface, Surface::Plane(_)) {
            return Err(BrepError::unsupported(format!("{what} has a face that is not planar")));
        }
        if !face.inner.is_empty() {
            return Err(BrepError::unsupported(format!("{what} has a face with a hole")));
        }
    }
    for e in b.edge_ids() {
        if !matches!(b.edge(e)?.curve, Curve::Line(_)) {
            return Err(BrepError::unsupported(format!("{what} has an edge that is not straight")));
        }
    }
    Ok(())
}

/// A copy of `a` with each face cut along the lines where its plane meets the faces of `b`.
fn imprint_against(a: &Brep, b: &Brep, tol: &Tolerance) -> Result<Brep> {
    let mut out = a.clone();
    let faces: Vec<FaceId> = a.face_ids().collect();
    for fa in faces {
        let sa = a.face(fa)?.surface.clone();
        let mut lines: Vec<Curve> = Vec::new();
        for fb in b.face_ids() {
            let sb = &b.face(fb)?.surface;
            let branches = match intersect(&sa, sb, tol)? {
                SurfaceIntersection::Empty | SurfaceIntersection::Point(_) => continue,
                SurfaceIntersection::Coincident => return Err(BrepError::unsupported("two coplanar faces (a degenerate class)")),
                SurfaceIntersection::Branches(br) => br,
            };
            for br in branches {
                if br.tangent {
                    return Err(BrepError::unsupported("faces that touch along a line (a degenerate class)"));
                }
                if trim_to_face(b, fb, &br.curve, tol)?.is_empty() {
                    continue;
                }
                if !lines.iter().any(|l| same_line(l, &br.curve, tol)) {
                    lines.push(br.curve);
                }
            }
        }
        out.imprint_curves(fa, &lines, tol)?;
    }
    Ok(out)
}

fn same_line(a: &Curve, b: &Curve, tol: &Tolerance) -> bool {
    let (Curve::Line(x), Curve::Line(y)) = (a, b) else { return false };
    x.direction.cross(y.direction).norm() < 1.0e-9 && (y.origin - x.origin).cross(x.direction).norm() <= tol.linear
}

/// The pieces of `cut` that lie on `side` of `other`, as polygons (reversed when asked).
fn pieces(cut: &Brep, other: &Brep, side: Side, reverse: bool, tol: &Tolerance) -> Result<Vec<Poly>> {
    let mut regions = Vec::new();
    for f in other.face_ids() {
        let face = other.face(f)?;
        let Surface::Plane(plane) = &face.surface else { return Err(BrepError::unsupported("a non-planar face")) };
        regions.push((*plane, FaceRegion::of_face(other, face, REGION_CHORD)?));
    }
    let mut out = Vec::new();
    for f in cut.face_ids() {
        let face = cut.face(f)?;
        let Surface::Plane(plane) = &face.surface else { return Err(BrepError::unsupported("a non-planar face")) };
        let pts = outer_points(cut, f)?;
        let probe = interior_point(plane, &pts)?;
        if classify(probe, &regions, tol)? != side {
            continue;
        }
        let poly = if reverse {
            Poly { surface: face.surface.clone(), same_sense: !face.same_sense, pts: pts.into_iter().rev().collect() }
        } else {
            Poly { surface: face.surface.clone(), same_sense: face.same_sense, pts }
        };
        out.push(poly);
    }
    Ok(out)
}

/// The start points of the outer loop's coedges, in traversal order.
fn outer_points(b: &Brep, f: FaceId) -> Result<Vec<Point3>> {
    let face = b.face(f)?;
    let mut pts = Vec::new();
    for &c in &b.loop_(face.outer)?.coedges {
        let co = *b.coedge(c)?;
        let e = b.edge(co.edge)?;
        let v = if co.reversed { e.end } else { e.start };
        pts.push(b.vertex(v)?.point);
    }
    Ok(pts)
}

/// A point strictly inside the polygon: the centroid of its largest ear.
fn interior_point(plane: &Plane, pts: &[Point3]) -> Result<Point3> {
    let f = &plane.frame;
    let poly: Vec<Vec2> = pts.iter().map(|p| Vec2::new((*p - f.origin).dot(f.x), (*p - f.origin).dot(f.y))).collect();
    let n = poly.len();
    let area: f64 = (0..n).map(|i| cross2(poly[i], poly[(i + 1) % n])).sum();
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut best: Option<(f64, Vec2)> = None;
    for i in 0..n {
        let (a, b, c) = (poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]);
        let turn = cross2(b - a, c - b) * sign;
        if turn <= 1.0e-12 {
            continue;
        }
        let blocked = poly.iter().enumerate().any(|(j, &q)| j != i && j != (i + n - 1) % n && j != (i + 1) % n && in_triangle(q, a, b, c));
        if blocked {
            continue;
        }
        if best.is_none_or(|(t, _)| turn > t) {
            best = Some((turn, Vec2::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0)));
        }
    }
    let (_, q) = best.ok_or_else(|| BrepError::degenerate("a face piece has no interior point"))?;
    Ok(f.origin + f.x * q.x + f.y * q.y)
}

fn cross2(a: Vec2, b: Vec2) -> f64 {
    a.x * b.y - a.y * b.x
}

fn in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let (d1, d2, d3) = (cross2(b - a, p - a), cross2(c - b, p - b), cross2(a - c, p - c));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// Inside or outside the solid whose planar faces are `regions`, by the parity of the crossings of
/// a ray; another direction is tried when a ray grazes an edge or runs in a face's plane.
fn classify(p: Point3, regions: &[(Plane, FaceRegion)], tol: &Tolerance) -> Result<Side> {
    const DIRECTIONS: [(f64, f64, f64); 6] = [
        (0.5773, 0.3719, 0.7312),
        (-0.2113, 0.8231, 0.5279),
        (0.7013, -0.4143, 0.5757),
        (-0.6013, -0.5129, -0.6141),
        (0.1318, -0.9007, 0.4131),
        (0.3331, 0.2417, -0.9102),
    ];
    'dirs: for (dx, dy, dz) in DIRECTIONS {
        let Some(d) = Vec3::new(dx, dy, dz).normalized() else { continue };
        let mut crossings = 0usize;
        for (plane, region) in regions {
            let n = plane.frame.z;
            let denom = d.dot(n);
            let height = (p - plane.frame.origin).dot(n);
            if denom.abs() < 1.0e-9 {
                if height.abs() <= tol.linear {
                    continue 'dirs;
                }
                continue;
            }
            let t = -height / denom;
            let hit = p + d * t;
            if t < -tol.linear {
                continue;
            }
            if region.clearance(hit) < GRAZE {
                continue 'dirs;
            }
            if t > tol.linear && region.contains(hit)? {
                crossings += 1;
            } else if t.abs() <= tol.linear && region.contains(hit)? {
                return Err(BrepError::unsupported("a face piece lies on the other solid's boundary (a degenerate class)"));
            }
        }
        return Ok(if crossings % 2 == 1 { Side::Inside } else { Side::Outside });
    }
    Err(BrepError::unsupported("no ray direction avoids the other solid's edges"))
}

/// Rebuild the kept polygons in a fresh arena with shared vertices and edges.
fn stitch(polys: Vec<Poly>, tol: &Tolerance) -> Result<Brep> {
    if polys.is_empty() {
        return Err(BrepError::degenerate("the result of the operation is empty"));
    }
    let mut out = Brep::new();
    let mut points: Vec<Point3> = Vec::new();
    let mut ids = Vec::new();
    let mut find_or_add = |out: &mut Brep, points: &mut Vec<Point3>, p: Point3| -> Result<usize> {
        if let Some(i) = points.iter().position(|q| tol.same_point(*q, p)) {
            return Ok(i);
        }
        ids.push(out.add_vertex(p)?);
        points.push(p);
        Ok(points.len() - 1)
    };
    for poly in &polys {
        for &p in &poly.pts {
            find_or_add(&mut out, &mut points, p)?;
        }
    }
    let vertex_ids = ids.clone();
    let mut edges: HashMap<(usize, usize), EdgeId> = HashMap::new();
    let mut faces = Vec::new();
    for poly in &polys {
        let mut path: Vec<usize> = Vec::new();
        let n = poly.pts.len();
        for i in 0..n {
            let (a, b) = (poly.pts[i], poly.pts[(i + 1) % n]);
            let ia = points.iter().position(|q| tol.same_point(*q, a)).ok_or_else(|| BrepError::topology("lost a vertex"))?;
            let ib = points.iter().position(|q| tol.same_point(*q, b)).ok_or_else(|| BrepError::topology("lost a vertex"))?;
            // Vertices of other pieces that lie on this edge split it, nearest to `a` first.
            let ab = b - a;
            let len2 = ab.dot(ab);
            let mut between: Vec<(f64, usize)> = Vec::new();
            for (k, q) in points.iter().enumerate() {
                if k == ia || k == ib {
                    continue;
                }
                if crate::region::distance_to_segment(*q, a, b) <= tol.linear && len2 > 0.0 {
                    between.push(((*q - a).dot(ab) / len2, k));
                }
            }
            between.sort_by(|x, y| x.0.total_cmp(&y.0));
            path.push(ia);
            path.extend(between.into_iter().map(|(_, k)| k));
        }
        path.dedup();
        if path.first() == path.last() && path.len() > 1 {
            path.pop();
        }
        let mut uses = Vec::new();
        for i in 0..path.len() {
            let (from, to) = (path[i], path[(i + 1) % path.len()]);
            if from == to {
                continue;
            }
            let (lo, hi) = if from < to { (from, to) } else { (to, from) };
            let edge = match edges.get(&(lo, hi)) {
                Some(&e) => e,
                None => {
                    let (line, len) = Line::through(points[lo], points[hi])?;
                    let (va, vb) = (vertex_ids[lo], vertex_ids[hi]);
                    let e = out.add_edge(Curve::Line(line), 0.0, len, va, vb)?;
                    edges.insert((lo, hi), e);
                    e
                }
            };
            uses.push((edge, from > to));
        }
        let outer = out.add_loop(&uses)?;
        faces.push(out.add_face(poly.surface.clone(), poly.same_sense, outer, &[])?);
    }
    let shell = out.add_shell(&faces)?;
    out.add_solid(&[shell])?;
    let report = out.validate(tol);
    if !report.is_valid() {
        return Err(BrepError::topology(format!("the boolean result is not a valid solid:\n{report}")));
    }
    Ok(out)
}
