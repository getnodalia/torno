// SPDX-License-Identifier: MIT OR Apache-2.0
//! Face boundaries in parameter space.
//!
//! The validity checker, the mass-property integrals and the tessellator all need a face's loops
//! as closed polygons in the surface's `(u, v)` plane. Periodic surfaces make that delicate: a
//! loop around a cylinder must be followed continuously (`u` running from `0` to `2π`, not
//! jumping back), and a loop around a sphere's pole or a cone's apex does not close in `(u, v)`
//! at all, because the pole is a whole line of the plane collapsed to a point.
//!
//! This module unwraps a sampled 3D loop into a continuous `(u, v)` path and decides what kind of
//! loop it is:
//!
//! * **closed**: the path returns to its start (every loop of a plane, cylinder or torus face made
//!   of a disk, a seam-cut rectangle, ...);
//! * **around a pole**: on a sphere, a cone or a torus that reaches its axis the path advances by exactly `±2π` in `u`; the loop
//!   is closed through the pole, a vertical run up to the pole, a horizontal run across, and a
//!   vertical run back. Which of two poles is decided by the loop's direction and the face's
//!   sense (the face lies to the left of its boundary);
//! * **through a pole**: a loop with a sample at a pole arrives there on one meridian and leaves
//!   on another. In the plane that is a horizontal run along the pole's line, whose direction
//!   follows from the face lying to the left of its boundary. A whole sphere is the extreme case:
//!   its boundary goes up one meridian and back down the same one, and unwraps to a rectangle;
//! * anything else is refused: a loop that winds the wrong way round a cylinder or torus cannot
//!   be represented and says so.

use crate::error::{BrepError, Result};
use crate::math::Vec2;
use crate::robust::{Sign, orient2d, segments_cross_properly};
use crate::surface::Surface;
use crate::tessellate::GRID_SAFETY;
use crate::tol::Tolerance;
use crate::topology::{Brep, EdgeId, FaceId, LoopId, VertexId};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// How near (in parameter units) a loop sample may come to a pole without being at it.
const POLE_REFUSAL: f64 = 1e-7;
/// How close to a whole turn the winding of a pole loop must be.
const WINDING_TOLERANCE: f64 = 1e-6;

/// A loop that wraps once around a pole, closed through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoleClosure {
    /// The first point again, unwrapped one turn along (`u₀ ± 2π`).
    pub first_unwrapped: Vec2,
    /// The `v` of the pole the loop closes through.
    pub v_pole: f64,
}

/// A loop in parameter space.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopUv {
    /// The unwrapped sample points, first point not repeated. A sample at a pole is here twice in a
    /// row, with the longitude the loop arrives at and the one it leaves at. The first point is the
    /// first sample that is not at a pole.
    pub points: Vec<Vec2>,
    /// For every point, the index of the sample it comes from.
    pub source: Vec<usize>,
    pub closure: Option<PoleClosure>,
}

impl LoopUv {
    /// The runs along a pole: where each one starts and ends.
    pub fn pole_runs(&self) -> impl Iterator<Item = (Vec2, Vec2)> {
        self.points.windows(2).zip(self.source.windows(2)).filter(|(_, s)| s[0] == s[1]).map(|(p, _)| (p[0], p[1]))
    }
    /// The closed polygon: the points, followed by the pole detour when there is one.
    pub fn polygon(&self) -> Vec<Vec2> {
        let mut poly = self.points.clone();
        if let (Some(c), Some(first)) = (&self.closure, self.points.first()) {
            poly.push(c.first_unwrapped);
            poly.push(Vec2::new(c.first_unwrapped.x, c.v_pole));
            poly.push(Vec2::new(first.x, c.v_pole));
        }
        poly
    }
    /// Signed area of the polygon (positive when counter-clockwise in `(u, v)`).
    pub fn signed_area(&self) -> f64 {
        polygon_area(&self.polygon())
    }
}

/// The shoelace area of a closed polygon, about its first vertex (so it is accurate for polygons
/// far from the origin).
pub fn polygon_area(poly: &[Vec2]) -> f64 {
    let Some(&o) = poly.first() else { return 0.0 };
    let mut sum = 0.0;
    for w in poly.windows(2) {
        sum += (w[0] - o).cross(w[1] - o);
    }
    0.5 * sum
}

/// Unwrap the 3D points of a loop (in traversal order, the first point not repeated at the end)
/// into the parameter plane of `surface`. `same_sense` is the face's sense, used to pick the
/// pole of a sphere and the way round a pole the loop passes through.
pub fn loop_uv(surface: &Surface, pts: &[crate::math::Point3], same_sense: bool) -> Result<LoopUv> {
    if pts.len() < 2 {
        return Err(BrepError::degenerate("a loop needs at least two sample points"));
    }
    let singular = surface.singular_v();
    let (period_u, period_v) = surface.periods();
    // Which samples are a pole.
    let mut poles: Vec<Option<f64>> = Vec::with_capacity(pts.len());
    for &p in pts {
        poles.push(pole_at(surface, &singular, p)?);
    }
    // The sides of a NURBS surface on which it is `v` that means nothing.
    let sides: Vec<(f64, crate::math::Point3)> = match surface {
        Surface::Nurbs(s) => s.poles_u().into_iter().map(|u| (u, s.point(u, s.domain_v().0))).collect(),
        _ => Vec::new(),
    };
    let side_at = |p: crate::math::Point3| sides.iter().find(|s| s.1.distance(p) <= Tolerance::DEFAULT.linear).map(|s| s.0);
    // The two poles of a horn torus are one point.
    let one_point = matches!(singular[..], [a, b] if surface.point(0.0, a).distance(surface.point(0.0, b)) <= Tolerance::DEFAULT.linear);
    // Start at a sample that has a longitude.
    let Some(start) = (0..pts.len()).find(|&i| poles[i].is_none() && side_at(pts[i]).is_none()) else {
        return Err(BrepError::unsupported("a boundary has no sample off the poles of its surface"));
    };
    let n = pts.len();
    let first = surface.parameters(pts[start], None)?;
    let mut uv: Vec<Vec2> = vec![first];
    let mut source: Vec<usize> = vec![start];
    let mut last = first;
    // The pole just reached, and the sample it was reached with.
    let mut at_pole: Option<(f64, usize)> = None;
    let mut passed: Vec<f64> = Vec::new();
    for k in 1..=n {
        let i = (start + k) % n;
        if let Some(mut vp) = poles[i] {
            if at_pole.is_some() {
                return Err(BrepError::unsupported("two boundary samples in a row are at a pole of the surface"));
            }
            if one_point {
                // Both poles are here: it is the one on the side the loop comes from.
                vp = if last.y < 0.0 { -vp.abs() } else { vp.abs() };
            }
            at_pole = Some((vp, i));
            continue;
        }
        if let Some(u) = side_at(pts[i]) {
            // Straight along the side, from where the loop comes to where it goes.
            let after = (1..n).map(|j| pts[(i + j) % n]).find(|p| side_at(*p).is_none()).unwrap_or(pts[start]);
            let to = surface.parameters(after, Some(last))?;
            uv.extend([Vec2::new(u, last.y), Vec2::new(u, to.y)]);
            source.extend([i, i]);
            last = Vec2::new(u, to.y);
            continue;
        }
        let mut next = surface.parameters(pts[i], Some(last))?;
        if let Some((vp, at)) = at_pole.take() {
            let below = last.y < vp;
            if (next.y < vp) != below {
                return Err(BrepError::unsupported("a boundary passes through the apex to the other side of its cone"));
            }
            if one_point && (next.y < 0.0) != (last.y < 0.0) {
                return Err(BrepError::unsupported("a boundary passes from one cusp of a horn torus to the other"));
            }
            let Some(per) = period_u else {
                // A side of a NURBS surface with two ends: the way along it is known.
                uv.extend([Vec2::new(last.x, vp), Vec2::new(next.x, vp)]);
                source.extend([at, at]);
                passed.push(vp);
                last = next;
                if k < n {
                    uv.push(next);
                    source.push(i);
                }
                continue;
            };
            // The face is on the left of its boundary (seen in (u, v), on the right when the sense is reversed), so the
            // way along the pole is known; how far is known up to a turn. Leaving where it came means all the way round.
            let way = if below == same_sense { -1.0 } else { 1.0 };
            let mut turn = ((next.x - last.x) * way).rem_euclid(per);
            let near = WINDING_TOLERANCE * per / TAU;
            if turn < near || turn > per - near {
                turn = per;
            }
            next.x = last.x + way * turn;
            uv.extend([Vec2::new(last.x, vp), Vec2::new(next.x, vp)]);
            source.extend([at, at]);
            passed.push(vp);
        }
        last = next;
        if k < n {
            uv.push(next);
            source.push(i);
        }
    }
    let first_unwrapped = last;
    let net = first_unwrapped - first;
    // The parameters of a NURBS surface have any scale.
    let (unit_u, unit_v) = match surface {
        Surface::Nurbs(s) => (s.domain_u().1 - s.domain_u().0, s.domain_v().1 - s.domain_v().0),
        _ => (1.0, 1.0),
    };
    let scale_ok = |x: f64, unit: f64| x.abs() < WINDING_TOLERANCE * unit;
    if scale_ok(net.x, unit_u) && scale_ok(net.y, unit_v) {
        return Ok(LoopUv { points: uv, source, closure: None });
    }
    let winds_u = period_u.is_some_and(|per| scale_ok(net.x.abs() - per, unit_u)) && scale_ok(net.y, unit_v);
    if winds_u && !singular.is_empty() {
        let v_pole = match singular[..] {
            [south, north] => {
                if (net.x > 0.0) == same_sense {
                    north
                } else {
                    south
                }
            }
            _ => singular[0],
        };
        if passed.contains(&v_pole) {
            return Err(BrepError::topology("a loop passes through a pole of its surface and also goes round it"));
        }
        return Ok(LoopUv { points: uv, source, closure: Some(PoleClosure { first_unwrapped, v_pole }) });
    }
    let _ = period_v;
    Err(BrepError::topology(format!(
        "a loop does not close in the parameter plane (it advances by ({:.6}, {:.6}) around the surface): a face on a periodic surface needs seam edges",
        net.x, net.y
    )))
}

/// The `v` of the pole that `p` is at, if it is at one. A point so near a pole that its longitude
/// is not to be trusted, but not at it, is refused.
fn pole_at(surface: &Surface, singular: &[f64], p: crate::math::Point3) -> Result<Option<f64>> {
    if singular.is_empty() {
        return Ok(None);
    }
    let v = surface.parameters(p, None)?.y;
    for &vs in singular {
        if surface.point(0.0, vs).distance(p) <= Tolerance::DEFAULT.linear {
            return Ok(Some(vs));
        }
        // On a NURBS surface the longitude comes from a search and is good to a rounding of the size over the distance.
        if (v - vs).abs() < POLE_REFUSAL && !matches!(surface, Surface::Nurbs(_)) {
            return Err(BrepError::unsupported("a boundary passes next to a pole of its surface (a pole or an apex)"));
        }
    }
    Ok(None)
}

/// Whether `p` is inside the polygons taken together under the even-odd rule: an exact test (the
/// sign of every crossing comes from [`orient2d`]). Points exactly on an edge may go either way.
pub fn inside_even_odd(polygons: &[&[Vec2]], p: Vec2) -> Result<bool> {
    let mut inside = false;
    for poly in polygons {
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            if (a.y <= p.y) != (b.y <= p.y) {
                // Orientation of (a, b, p) relative to the edge's direction decides which side p is on.
                let s = orient2d(a.to_array(), b.to_array(), p.to_array())?;
                let upward = b.y > a.y;
                if (upward && s == Sign::Positive) || (!upward && s == Sign::Negative) {
                    inside = !inside;
                }
            }
        }
    }
    Ok(inside)
}

/// A segment of one of several polygons: the polygon and the point the segment starts at.
pub type Segment = (usize, usize);

/// Every pair of segments that cross properly (exactly: see [`segments_cross_properly`]), or `None` when more than
/// `most` pairs would have to be compared.
pub fn crossing_segments(polygons: &[&[Vec2]], most: usize) -> Result<Option<Vec<(Segment, Segment)>>> {
    // Sweep along u: only segments whose boxes overlap are compared.
    let mut all: Vec<(Vec2, Vec2, Vec2, Vec2, Segment)> = Vec::new();
    for (k, poly) in polygons.iter().enumerate() {
        for (i, &a) in poly.iter().enumerate() {
            let b = poly[(i + 1) % poly.len()];
            all.push((Vec2::new(a.x.min(b.x), a.y.min(b.y)), Vec2::new(a.x.max(b.x), a.y.max(b.y)), a, b, (k, i)));
        }
    }
    all.sort_by(|p, q| p.0.x.total_cmp(&q.0.x));
    let (mut out, mut compared) = (Vec::new(), 0usize);
    let mut open: Vec<usize> = Vec::new();
    for (n, &(lo, hi, a, b, name)) in all.iter().enumerate() {
        open.retain(|&m| !(all[m].1.x < lo.x));
        compared = compared.saturating_add(open.len());
        if compared > most {
            return Ok(None);
        }
        for &m in &open {
            let (other_lo, other_hi, c, d, other) = all[m];
            if !(other_lo.y > hi.y || other_hi.y < lo.y) && segments_cross_properly(a.to_array(), b.to_array(), c.to_array(), d.to_array())? {
                out.push((other, name));
            }
        }
        open.push(n);
    }
    Ok(Some(out))
}

/// Move every polygon but the first (the outer boundary) by whole periods to where the first is.
pub fn shift_holes(polygons: &mut [Vec<Vec2>], surface: &Surface) {
    let (per_u, per_v) = surface.periods();
    let centre = |poly: &[Vec2]| {
        let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
        for p in poly {
            lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        (lo + hi) * 0.5
    };
    let Some((outer, holes)) = polygons.split_first_mut() else { return };
    let oc = centre(outer);
    for poly in holes {
        let hc = centre(poly);
        let shift = Vec2::new(per_u.map_or(0.0, |p| ((oc.x - hc.x) / p).round() * p), per_v.map_or(0.0, |p| ((oc.y - hc.y) / p).round() * p));
        for p in poly.iter_mut() {
            *p += shift;
        }
    }
}

/// Most rounds of [`EdgeSamples::settle`]; each halves the segments that are in the way.
const MAX_ROUNDS: usize = 40;
/// Most segments halved in one face. Curves that run into each other over a length would go on for ever.
const MAX_HALVED: usize = 4096;
/// Most pairs of segments compared in one round.
const MAX_PAIRS: usize = 20_000_000;

/// The parameters at which the edges of a B-rep are cut into segments: by a chord tolerance, and finer
/// where another edge of the same face is nearer than that.
///
/// Two curves nearer to each other than the chord tolerance can have polylines that cross though the curves do
/// not, and a small hole can fall outside the polyline round it. [`EdgeSamples::settle`] halves the segments
/// at fault until neither happens. Curves that really cross do so however finely they are cut.
#[derive(Debug, Clone)]
pub struct EdgeSamples {
    chord: f64,
    /// Edges with the same two ends as another.
    twins: HashSet<EdgeId>,
    refined: HashMap<EdgeId, Vec<f64>>,
}

/// The samples of a loop, and the stretch of edge that follows each of them.
type LoopSamples = (Vec<crate::math::Point3>, Vec<(EdgeId, f64, f64)>);

impl EdgeSamples {
    pub fn new(brep: &Brep, chord: f64) -> Result<EdgeSamples> {
        let mut by_ends: HashMap<(VertexId, VertexId), Vec<EdgeId>> = HashMap::new();
        for e in brep.edge_ids() {
            if let Ok(edge) = brep.edge(e) {
                by_ends.entry((edge.start.min(edge.end), edge.start.max(edge.end))).or_default().push(e);
            }
        }
        let twins = by_ends.into_values().filter(|list| list.len() > 1).flatten().collect();
        let mut refined: HashMap<EdgeId, Vec<f64>> = HashMap::new();
        // A straight edge of a twisted face is cut like the inside of the face: what bends is the surface next to it.
        for f in brep.face_ids() {
            let Surface::Ruled(s) = &brep.face(f)?.surface else { continue };
            let steps = s.steps(chord * GRID_SAFETY);
            for l in brep.face_loops(f)? {
                for &c in &brep.loop_(l)?.coedges {
                    let e = brep.coedge(c)?.edge;
                    let edge = brep.edge(e)?;
                    if !matches!(edge.curve, crate::curve::Curve::Line(_)) {
                        continue;
                    }
                    let across = s.nearest(edge.curve.point(edge.t1)) - s.nearest(edge.curve.point(edge.t0));
                    let parts = (across.x / steps.x).abs().max((across.y / steps.y).abs()).ceil().clamp(1.0, 1.0e4) as usize;
                    if parts > 1 && refined.get(&e).is_none_or(|ts| ts.len() <= parts) {
                        let at = |k: usize| if k == parts { edge.t1 } else { edge.t0 + (edge.t1 - edge.t0) * k as f64 / parts as f64 };
                        refined.insert(e, (0..=parts).map(at).collect());
                    }
                }
            }
        }
        Ok(EdgeSamples { chord, twins, refined })
    }

    /// The parameters at which an edge is cut, from its start to its end.
    pub fn params(&self, brep: &Brep, e: EdgeId) -> Result<Vec<f64>> {
        if let Some(ts) = self.refined.get(&e) {
            return Ok(ts.clone());
        }
        let edge = brep.edge(e)?;
        let ts = edge.curve.sample_params(edge.t0, edge.t1, self.chord)?;
        if ts.len() == 2 && self.twins.contains(&e) {
            // A middle point of its own tells it from the other edges with the same ends.
            return Ok(vec![edge.t0, 0.5 * (edge.t0 + edge.t1), edge.t1]);
        }
        Ok(ts)
    }

    /// Like [`loop_points`].
    pub fn loop_points(&self, brep: &Brep, loop_id: LoopId) -> Result<Vec<crate::math::Point3>> {
        Ok(self.loop_samples(brep, loop_id)?.0)
    }

    fn loop_samples(&self, brep: &Brep, loop_id: LoopId) -> Result<LoopSamples> {
        let (mut points, mut after) = (Vec::new(), Vec::new());
        for &c in &brep.loop_(loop_id)?.coedges {
            let co = brep.coedge(c)?;
            let edge = brep.edge(co.edge)?;
            let mut ts = self.params(brep, co.edge)?;
            if co.reversed {
                ts.reverse();
            }
            let start = brep.vertex(brep.coedge_start(c)?)?.point;
            for (i, w) in ts.windows(2).enumerate() {
                points.push(if i == 0 { start } else { edge.curve.point(w[0]) });
                after.push((co.edge, w[0].min(w[1]), w[0].max(w[1])));
            }
        }
        Ok((points, after))
    }

    /// Cut the edges of a face finer until its loops, as polygons, neither cross nor leave a hole outside. Says
    /// whether anything changed; a face for which it does not help keeps what was tried.
    pub fn settle(&mut self, brep: &Brep, f: FaceId) -> Result<bool> {
        let face = brep.face(f)?;
        let (mut changed, mut halved) = (false, 0);
        for _ in 0..MAX_ROUNDS {
            let mut polygons: Vec<Vec<Vec2>> = Vec::new();
            // For every point of a polygon, the stretch of edge that leaves it.
            let mut stretches: Vec<Vec<Option<(EdgeId, f64, f64)>>> = Vec::new();
            for l in brep.face_loops(f)? {
                let (points, after) = self.loop_samples(brep, l)?;
                let uv = loop_uv(&face.surface, &points, face.same_sense)?;
                stretches.push(uv.source.iter().map(|&i| after.get(i).copied()).collect());
                polygons.push(uv.polygon());
            }
            shift_holes(&mut polygons, &face.surface);
            let views: Vec<&[Vec2]> = polygons.iter().map(Vec::as_slice).collect();
            let Some(found) = crossing_segments(&views, MAX_PAIRS)? else { return Ok(changed) };
            // The chords of a thin loop can have it inside out without one of them crossing another.
            let turned = |(k, l): (usize, &&[Vec2])| (polygon_area(l) > 0.0) != (face.same_sense == (k == 0));
            let inside_out = if found.is_empty() { views.iter().enumerate().position(turned) } else { None };
            // Of two segments that cross, the one whose curve lies farther from the other than its chord does: cutting
            // that one parts them. When both are cut, two circles that touch from inside can stay crossed for ever.
            let stretch = |(k, i): Segment| stretches.get(k).and_then(|s| s.get(i).copied().flatten());
            let mut faults: Vec<Segment> = Vec::new();
            faults.extend(inside_out.into_iter().flat_map(|k| (0..views[k].len()).map(move |i| (k, i))));
            for (a, b) in found {
                let mut helps = [false; 2];
                for (help, (one, other)) in helps.iter_mut().zip([(a, b), (b, a)]) {
                    let (Some((e, lo, hi)), Some((g, _, _))) = (stretch(one), stretch(other)) else { continue };
                    let (edge, against) = (brep.edge(e)?, brep.edge(g)?);
                    let (k, i) = one;
                    let chord = (views[k][i] + views[k][(i + 1) % views[k].len()]) * 0.5;
                    let middle = edge.curve.point(0.5 * (lo + hi));
                    let at = face.surface.parameters(middle, Some(chord))?;
                    let near = against.curve.closest_point(middle, against.t0, against.t1)?.point;
                    let apart = at - face.surface.parameters(near, Some(at))?;
                    *help = (at - chord).dot(apart) > 0.0;
                }
                let neither = helps == [false; 2];
                faults.extend([a, b].into_iter().zip(helps).filter(|&(_, h)| h || neither).map(|(s, _)| s));
            }
            if let (true, Some((outer, holes))) = (faults.is_empty(), views.split_first()) {
                for hole in holes {
                    if let Some(&p) = hole.first()
                        && !inside_even_odd(&[outer], p)?
                    {
                        let away = |i: usize| distance_to_segment(p, outer[i], outer[(i + 1) % outer.len()]);
                        faults.extend((0..outer.len()).min_by(|&i, &j| away(i).total_cmp(&away(j))).map(|i| (0, i)));
                    }
                }
            }
            let mut again = false;
            faults.sort_unstable();
            faults.dedup();
            for (k, i) in faults {
                let Some((e, lo, hi)) = stretches.get(k).and_then(|s| s.get(i).copied().flatten()) else { continue };
                let middle = 0.5 * (lo + hi);
                if matches!(brep.edge(e)?.curve, crate::curve::Curve::Line(_)) || !(lo < middle && middle < hi) {
                    continue;
                }
                let ts = self.params(brep, e)?;
                let ts = self.refined.entry(e).or_insert(ts);
                let at = ts.partition_point(|&t| t < middle);
                if ts.get(at) != Some(&middle) {
                    ts.insert(at, middle);
                    halved += 1;
                    again = true;
                }
            }
            changed |= again;
            if !again || halved > MAX_HALVED {
                break;
            }
        }
        Ok(changed)
    }
}

/// The distance from `p` to the segment `ab`.
pub fn distance_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let len2 = ab.dot(ab);
    let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).norm()
}

/// Samples needed by callers to tell whether a loop winds once around the axis of a periodic
/// surface: a full turn is `2π`.
pub const FULL_TURN: f64 = TAU;

/// The 3D sample points of a loop: every coedge cut at `chord` tolerance, endpoints taken from
/// the vertices, the final point of each coedge left out (it starts the next one).
pub fn loop_points(brep: &Brep, loop_id: LoopId, chord: f64) -> Result<Vec<crate::math::Point3>> {
    let lp = brep.loop_(loop_id)?;
    let mut pts = Vec::new();
    for &c in &lp.coedges {
        pts.extend(coedge_points(brep, c, chord)?);
    }
    Ok(pts)
}

/// The sample points of one coedge in its traversal direction, from its start vertex, the
/// final point (the next coedge's start) left out.
pub fn coedge_points(brep: &Brep, coedge: crate::topology::CoedgeId, chord: f64) -> Result<Vec<crate::math::Point3>> {
    let co = brep.coedge(coedge)?;
    let edge = brep.edge(co.edge)?;
    let start = brep.vertex(brep.coedge_start(coedge)?)?.point;
    curve_run(&edge.curve, edge.t0, edge.t1, co.reversed, start, chord)
}

/// The sample points of `curve` over `[t0, t1]` (reversed when asked), cut at `chord` tolerance,
/// the first point replaced by `start` and the last left out.
pub fn curve_run(
    curve: &crate::curve::Curve,
    t0: f64,
    t1: f64,
    reversed: bool,
    start: crate::math::Point3,
    chord: f64,
) -> Result<Vec<crate::math::Point3>> {
    let mut ts = curve.sample_params(t0, t1, chord)?;
    if reversed {
        ts.reverse();
    }
    let last = ts.len().saturating_sub(1);
    Ok(ts.iter().enumerate().take(last).map(|(i, &t)| if i == 0 { start } else { curve.point(t) }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Frame, Vec3};
    use crate::surface::{Cone, Cylinder, Plane, Sphere};
    use std::f64::consts::{FRAC_PI_2, PI};

    fn circle_pts(r: f64, z: f64, n: usize, ccw: bool) -> Vec<Vec3> {
        (0..n)
            .map(|i| {
                let a = TAU * i as f64 / n as f64 * if ccw { 1.0 } else { -1.0 };
                Vec3::new(r * a.cos(), r * a.sin(), z)
            })
            .collect()
    }

    #[test]
    fn plane_loops_close_and_have_the_orientation_of_their_points() {
        let s = Surface::Plane(Plane::new(Frame::WORLD).unwrap());
        let ccw = loop_uv(&s, &circle_pts(2.0, 0.0, 32, true), true).unwrap();
        assert!(ccw.closure.is_none());
        assert!((ccw.signed_area() - 0.5 * 32.0 * 4.0 * (TAU / 32.0).sin()).abs() < 1e-12);
        let cw = loop_uv(&s, &circle_pts(2.0, 0.0, 32, false), true).unwrap();
        assert!(cw.signed_area() < 0.0);
    }

    #[test]
    fn a_cylinder_loop_with_a_seam_closes_as_a_rectangle() {
        let s = Surface::Cylinder(Cylinder::new(Frame::WORLD, 1.0).unwrap());
        let n = 16;
        let height = 1.5;
        // Bottom circle forward, the seam point again (u = 2π), up the seam, the top circle
        // backward, and the loop closes down the seam (u = 0) onto the first point.
        let mut pts = circle_pts(1.0, 0.0, n, true);
        pts.push(Vec3::new(1.0, 0.0, 0.0));
        pts.push(Vec3::new(1.0, 0.0, height));
        let mut top = circle_pts(1.0, height, n, true);
        top.reverse();
        pts.extend(top);
        let uv = loop_uv(&s, &pts, true).unwrap();
        assert!(uv.closure.is_none());
        let width = uv.points.iter().map(|p| p.x).fold(f64::MIN, f64::max) - uv.points.iter().map(|p| p.x).fold(f64::MAX, f64::min);
        assert!((width - TAU).abs() < 1e-12, "{width}");
        assert!((uv.signed_area() - TAU * height).abs() < 1e-12, "{}", uv.signed_area());
    }

    #[test]
    fn a_cylinder_equator_alone_is_refused() {
        let s = Surface::Cylinder(Cylinder::new(Frame::WORLD, 1.0).unwrap());
        let err = loop_uv(&s, &circle_pts(1.0, 0.0, 16, true), true).unwrap_err();
        assert!(matches!(err, BrepError::Topology(_)), "{err}");
    }

    #[test]
    fn a_hemisphere_loop_closes_through_the_pole_its_direction_and_sense_select() {
        let s = Surface::Sphere(Sphere::new(Frame::WORLD, 2.0).unwrap());
        let eq = circle_pts(2.0, 0.0, 32, true);
        let north = loop_uv(&s, &eq, true).unwrap();
        assert!((north.closure.unwrap().v_pole - FRAC_PI_2).abs() < 1e-15);
        assert!(north.signed_area() > 0.0);
        let south = loop_uv(&s, &circle_pts(2.0, 0.0, 32, false), true).unwrap();
        assert!((south.closure.unwrap().v_pole + FRAC_PI_2).abs() < 1e-15);
        assert!(south.signed_area() > 0.0);
        // An inside-out hemisphere (same_sense false) traversed the same way is the other cap, CW in (u, v).
        let flipped = loop_uv(&s, &eq, false).unwrap();
        assert!((flipped.closure.unwrap().v_pole + FRAC_PI_2).abs() < 1e-15);
        assert!(flipped.signed_area() < 0.0);
    }

    #[test]
    fn a_cone_loop_closes_through_the_apex() {
        let s = Surface::Cone(Cone::new(Frame::WORLD, 0.5).unwrap());
        let r = 2.0;
        let z = r / 0.5f64.tan();
        let ring = circle_pts(r, z, 32, true);
        let uv = loop_uv(&s, &ring, true).unwrap();
        assert_eq!(uv.closure.unwrap().v_pole, 0.0);
        // The ring runs right at v = v_ring and the pole detour comes back along v = 0: a
        // rectangle of width 2π traversed clockwise when the ring is at positive v.
        let v_ring = uv.points[0].y;
        assert!(v_ring > 0.0);
        assert!((uv.signed_area() + TAU * v_ring).abs() < 1e-9, "{}", uv.signed_area());
    }

    #[test]
    fn a_loop_through_a_pole_runs_along_it_on_the_side_of_the_face() {
        let s = Surface::Sphere(Sphere::new(Frame::WORLD, 1.0).unwrap());
        // An octant: the pole takes a quarter turn.
        let pts = [Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)];
        let octant = loop_uv(&s, &pts, true).unwrap();
        assert!(octant.closure.is_none());
        assert_eq!(octant.source, [1, 2, 0, 0]);
        assert!((octant.signed_area() - FRAC_PI_2 * FRAC_PI_2).abs() < 1e-12);
        // The same loop as the boundary of an inward face: everything but the octant, round the south pole.
        let rest = loop_uv(&s, &pts, false).unwrap();
        assert!((rest.closure.unwrap().v_pole + FRAC_PI_2).abs() < 1e-15);
        assert!((rest.signed_area() + 2.0 * PI * PI - FRAC_PI_2 * FRAC_PI_2).abs() < 1e-12, "{}", rest.signed_area());
        // Up a meridian and back down it: the whole sphere, either way out.
        let meridian = [Vec3::new(0.0, 0.0, -1.0), Vec3::X, Vec3::Z, Vec3::X];
        for (sense, sign) in [(true, 1.0), (false, -1.0)] {
            let whole = loop_uv(&s, &meridian, sense).unwrap();
            assert!((whole.signed_area() - sign * TAU * PI).abs() < 1e-12, "{}", whole.signed_area());
            assert_eq!(whole.pole_runs().count(), 2);
        }
    }

    #[test]
    fn loops_that_cannot_be_unwrapped_at_a_pole_are_refused() {
        let s = Surface::Sphere(Sphere::new(Frame::WORLD, 1000.0).unwrap());
        let (north, x, y) = (Vec3::new(0.0, 0.0, 1000.0), Vec3::new(1000.0, 0.0, 0.0), Vec3::new(0.0, 1000.0, 0.0));
        assert!(loop_uv(&s, &[north], true).is_err());
        assert!(matches!(loop_uv(&s, &[north, -north], true), Err(BrepError::Unsupported(_))));
        assert!(matches!(loop_uv(&s, &[north, north, x, y], true), Err(BrepError::Unsupported(_))));
        // 0.01 micrometres is at the pole; 0.05 mm at this radius is a longitude to be trusted; between them, neither.
        for (off, fine) in [(1e-8, true), (5e-5, false), (5e-3, true)] {
            assert_eq!(loop_uv(&s, &[north + Vec3::X * off, x, y], true).is_ok(), fine, "{off}");
        }
        let cone = Surface::Cone(Cone::new(Frame::WORLD, 0.5).unwrap());
        let through = [Vec3::ZERO, Vec3::new(0.5f64.tan(), 0.0, 1.0), Vec3::new(0.0, 0.5f64.tan(), 1.0)];
        assert!(loop_uv(&cone, &through, false).is_ok());
        let both = [Vec3::ZERO, through[1], -through[2]];
        assert!(loop_uv(&cone, &both, true).is_err());
    }

    #[test]
    fn crossing_segments_are_named_and_counted() {
        let square = [Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0), Vec2::new(4.0, 4.0), Vec2::new(0.0, 4.0)];
        let inner = [Vec2::new(1.0, 1.0), Vec2::new(2.0, 1.0), Vec2::new(1.0, 2.0)];
        assert_eq!(crossing_segments(&[&square, &inner], 1000).unwrap(), Some(Vec::new()));
        let through = [Vec2::new(1.0, 1.0), Vec2::new(5.0, 1.0), Vec2::new(1.0, 2.0)];
        let mut found = crossing_segments(&[&square, &through], 1000).unwrap().unwrap();
        for pair in &mut found {
            *pair = (pair.0.min(pair.1), pair.0.max(pair.1));
        }
        found.sort_unstable();
        assert_eq!(found, [((0, 1), (1, 0)), ((0, 1), (1, 1))]);
        // Touching at a corner is not crossing, and a limit that is too low is said.
        let touching = [Vec2::new(4.0, 4.0), Vec2::new(6.0, 4.0), Vec2::new(6.0, 6.0)];
        assert_eq!(crossing_segments(&[&square, &touching], 1000).unwrap(), Some(Vec::new()));
        assert_eq!(crossing_segments(&[&square, &through], 3).unwrap(), None);
    }

    #[test]
    fn even_odd_inside_test_with_a_hole() {
        let outer = [Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0), Vec2::new(4.0, 4.0), Vec2::new(0.0, 4.0)];
        let hole = [Vec2::new(1.0, 1.0), Vec2::new(1.0, 3.0), Vec2::new(3.0, 3.0), Vec2::new(3.0, 1.0)];
        let polys: [&[Vec2]; 2] = [&outer, &hole];
        assert!(inside_even_odd(&polys, Vec2::new(0.5, 0.5)).unwrap());
        assert!(!inside_even_odd(&polys, Vec2::new(2.0, 2.0)).unwrap());
        assert!(!inside_even_odd(&polys, Vec2::new(5.0, 2.0)).unwrap());
        assert!(!inside_even_odd(&polys, Vec2::new(-1.0, 2.0)).unwrap());
        assert!(inside_even_odd(&polys, Vec2::new(f64::NAN, 2.0)).is_err());
    }
}
