// SPDX-License-Identifier: MIT OR Apache-2.0
//! A face as a region of its surface: which points are inside it, and how near the boundary is.
//!
//! The face's loops are sampled into 3D polylines (cut at a chord tolerance) and unwrapped into
//! the surface's parameter plane. A point is inside when it lies inside the outer loop and in no
//! hole, by the exact even-odd test on the polygons (the sample points themselves are rounded).
//! The answer is therefore exact for the *sampled* boundary: a point within about the chord
//! tolerance of a curved edge can be classified the wrong way. Callers that need more refine
//! against the edges themselves (see [`crate::trim`]).

use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec2};
use crate::surface::Surface;
use crate::topology::{Brep, Face};
use crate::uv::{inside_even_odd, loop_points, loop_uv};

/// The nudge, as a fraction of a period, that makes a point on a seam count as inside.
const SEAM_NUDGE: f64 = 1.0e-9;

/// A face's boundary sampled and unwrapped.
#[derive(Debug, Clone)]
pub struct FaceRegion {
    surface: Surface,
    outer: Vec<Vec2>,
    holes: Vec<Vec<Vec2>>,
    /// Every loop's sample points in 3D, for distance queries.
    boundary: Vec<Vec<Point3>>,
    hint: Vec2,
}

impl FaceRegion {
    /// The region of `face`, its loops sampled at chord tolerance `chord`.
    pub fn of_face(brep: &Brep, face: &Face, chord: f64) -> Result<FaceRegion> {
        let mut loops = Vec::new();
        for l in std::iter::once(face.outer).chain(face.inner.iter().copied()) {
            loops.push(loop_points(brep, l, chord)?);
        }
        FaceRegion::from_point_loops(&face.surface, face.same_sense, loops)
    }

    /// The region bounded by these sampled loops (the first is the outer loop, the rest holes),
    /// each in traversal order with the first point not repeated.
    pub fn from_point_loops(surface: &Surface, same_sense: bool, loops: Vec<Vec<Point3>>) -> Result<FaceRegion> {
        let mut polys = Vec::with_capacity(loops.len());
        for pts in &loops {
            polys.push(loop_uv(surface, pts, same_sense)?.polygon());
        }
        let mut it = polys.into_iter();
        let outer = it.next().ok_or_else(|| BrepError::degenerate("a face region needs an outer loop"))?;
        let hint = *outer.first().ok_or_else(|| BrepError::degenerate("the outer loop has no points"))?;
        Ok(FaceRegion { surface: surface.clone(), outer, holes: it.collect(), boundary: loops, hint })
    }

    /// Whether `p`, a point of the surface, is inside the face.
    pub fn contains(&self, p: Point3) -> Result<bool> {
        let uv = self.surface.parameters(p, Some(self.hint))?;
        let (pu, pv) = self.surface.periods();
        // A periodic parameter is tried one period either way, and nudged by a hair so that a
        // point exactly on a seam (which belongs to the face) is not lost between the two sides.
        let inside = |poly: &[Vec2]| -> Result<bool> {
            let shifts = |period: Option<f64>| {
                period.map_or(vec![0.0], |per| {
                    let eps = SEAM_NUDGE * per;
                    vec![-per, -per - eps, -per + eps, 0.0, -eps, eps, per, per - eps, per + eps]
                })
            };
            for du in shifts(pu) {
                for dv in shifts(pv) {
                    if inside_even_odd(&[poly], Vec2::new(uv.x + du, uv.y + dv))? {
                        return Ok(true);
                    }
                }
            }
            Ok(false)
        };
        if !inside(&self.outer)? {
            return Ok(false);
        }
        for h in &self.holes {
            if inside(h)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The distance from `p` to the sampled boundary (infinite when there is none).
    pub fn clearance(&self, p: Point3) -> f64 {
        let mut best = f64::INFINITY;
        for pts in &self.boundary {
            for i in 0..pts.len() {
                if let (Some(&a), Some(&b)) = (pts.get(i), pts.get((i + 1) % pts.len())) {
                    best = best.min(distance_to_segment(p, a, b));
                }
            }
        }
        best
    }

    /// The sampled boundary loops, outer first.
    pub fn boundary(&self) -> &[Vec<Point3>] {
        &self.boundary
    }
}

/// The distance from `p` to the segment `ab`.
pub fn distance_to_segment(p: Point3, a: Point3, b: Point3) -> f64 {
    let ab = b - a;
    let len2 = ab.dot(ab);
    let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}
