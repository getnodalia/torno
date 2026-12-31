// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tessellation of a B-rep into a watertight triangle mesh.
//!
//! * Every **edge** is sampled once ([`Curve::sample_params`](crate::curve::Curve::sample_params)
//!   at the requested chord tolerance); the samples are shared by the two faces that use it, so
//!   neighbouring faces meet vertex to vertex and the mesh has no cracks or T-junctions.
//! * Every **face** is triangulated in its `(u, v)` plane, scaled by a local metric so that
//!   parameter distances are close to 3D distances, with the exact constrained Delaunay
//!   triangulation of [`crate::cdt`]: the boundary loops are the constraints, holes work through
//!   parity, and for curved surfaces a grid of interior points (spacing derived from the chord
//!   tolerance, kept clear of the boundary) keeps every triangle small enough in the curved
//!   directions.
//! * A loop that closes through a **pole** (a sphere's pole, a cone's apex) gets a run of
//!   coincident pole points and a subdivided meridian on each side; the two meridian copies share
//!   mesh vertices, and the triangles that collapse onto the pole (two corners on the same mesh
//!   vertex) are dropped. A loop that passes through a pole gets the same run of pole points.
//!
//! Orientation: counter-clockwise seen from outside for every face (`same_sense` decides the flip).
//!
//! Guarantee and limit. The mesh is watertight whenever every face triangulates (checked by
//! [`Mesh::check`]); the chord tolerance bounds the deviation of *edge* samples, and the interior
//! grid uses a spacing a safe fraction of it. The tests measure the deviation of triangle
//! interiors against the true surfaces and the volume and area against the exact values; the
//! deviation is not a proved bound for every trimmed face. The grid of a face on a NURBS surface is even in its parameters, so one
//! whose points are bunched up can need more points than are allowed, which is an error.

use crate::cdt::Cdt;
use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec2};
use crate::mesh::Mesh;
use crate::surface::Surface;
use crate::topology::{Brep, EdgeId, FaceId, LoopId, VertexId};
use crate::uv::{EdgeSamples, LoopUv, distance_to_segment, inside_even_odd, loop_uv, shift_holes};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::{FRAC_PI_4, TAU};

/// Most interior grid points per face.
const MAX_GRID_POINTS: usize = 60_000;
/// Most times every face is looked at for edges that have to be cut finer.
const MAX_REFINEMENTS: usize = 7;
/// Fraction of the chord tolerance the interior grid is designed for (triangles deviate more than their edges).
pub(crate) const GRID_SAFETY: f64 = 0.4;
/// A torus grid is this much finer than the sphere's: its diagonals cross a doubly curved patch.
const TORUS_SHRINK: f64 = 0.65;

struct Ctx<'a> {
    brep: &'a Brep,
    chord: f64,
    mesh: Mesh,
    owner: Vec<FaceId>,
    vertex_ids: HashMap<VertexId, u32>,
    edge_ids: HashMap<EdgeId, Vec<u32>>,
    samples: EdgeSamples,
}

impl Ctx<'_> {
    fn new_vertex(&mut self, p: Point3) -> Result<u32> {
        let id = u32::try_from(self.mesh.vertices.len()).map_err(|_| BrepError::OutOfRange("more than 2^32 mesh vertices".into()))?;
        self.mesh.vertices.push(p);
        Ok(id)
    }

    fn vertex(&mut self, v: VertexId) -> Result<u32> {
        if let Some(&id) = self.vertex_ids.get(&v) {
            return Ok(id);
        }
        let p = self.brep.vertex(v)?.point;
        let id = self.new_vertex(p)?;
        self.vertex_ids.insert(v, id);
        Ok(id)
    }

    /// The mesh vertices along an edge in increasing curve parameter, end points included.
    fn edge(&mut self, e: EdgeId) -> Result<Vec<u32>> {
        if let Some(ids) = self.edge_ids.get(&e) {
            return Ok(ids.clone());
        }
        let edge = self.brep.edge(e)?;
        let ts = self.samples.params(self.brep, e)?;
        let mut ids = Vec::with_capacity(ts.len());
        let last = ts.len().saturating_sub(1);
        for (i, &t) in ts.iter().enumerate() {
            ids.push(if i == 0 {
                self.vertex(edge.start)?
            } else if i == last {
                self.vertex(edge.end)?
            } else {
                self.new_vertex(edge.curve.point(t))?
            });
        }
        self.edge_ids.insert(e, ids.clone());
        Ok(ids)
    }

    /// The mesh vertices of a loop in traversal order, the first not repeated at the end.
    fn loop_ids(&mut self, l: LoopId) -> Result<Vec<u32>> {
        let mut out = Vec::new();
        for &c in &self.brep.loop_(l)?.coedges {
            let co = self.brep.coedge(c)?;
            let mut ids = self.edge(co.edge)?;
            if co.reversed {
                ids.reverse();
            }
            ids.pop();
            out.extend(ids);
        }
        Ok(out)
    }
}

/// The largest angle (radians) whose chord sagitta on a circle of `radius` stays within `chord`.
fn angle_step(chord: f64, radius: f64) -> f64 {
    if !(radius > 0.0) || chord >= radius {
        return FRAC_PI_4;
    }
    (2.0 * (1.0 - chord / radius).acos()).clamp(1.0e-4, FRAC_PI_4)
}

/// How a surface's parameter plane is scaled and gridded.
///
/// The scale makes the interior grid cells squares (`sx = 1/hu`, `sy = 1/hv`): the Delaunay
/// triangulation of a stretched grid joins points several columns apart, which is exactly the
/// long chord across a curved direction the chord tolerance forbids.
struct Metric {
    sx: f64,
    sy: f64,
    /// Grid step in `u` (radians); `None` when no interior points are wanted (a plane).
    hu: Option<f64>,
    /// Grid step in `v` (a length for a cylinder or cone, radians for a sphere or torus).
    hv: f64,
}

fn metric(surface: &Surface, chord: f64, lo: Vec2, hi: Vec2) -> Metric {
    let step = |r: f64| angle_step(chord * GRID_SAFETY, r);
    let span_v = (hi.y - lo.y).max(0.0);
    // Rows of a surface that is straight in `v`: cells about as tall as they are wide.
    let straight = |radius: f64, hu: f64, length_per_v: f64| {
        let cell = (radius * hu).max(1.0e-12);
        let rows = ((span_v * length_per_v) / cell).ceil().clamp(1.0, 1.0e6);
        span_v.max(1.0e-12) / rows
    };
    match surface {
        Surface::Plane(_) => Metric { sx: 1.0, sy: 1.0, hu: None, hv: 1.0 },
        Surface::Cylinder(c) => {
            let hu = step(c.radius);
            let hv = straight(c.radius, hu, 1.0);
            Metric { sx: 1.0 / hu, sy: 1.0 / hv, hu: Some(hu), hv }
        }
        Surface::Cone(c) => {
            let t = c.tan();
            let r_max = (lo.y.abs().max(hi.y.abs()) * t).max(1.0e-12);
            let hu = step(r_max);
            let hv = straight(r_max, hu, (1.0 + t * t).sqrt());
            Metric { sx: 1.0 / hu, sy: 1.0 / hv, hu: Some(hu), hv }
        }
        Surface::Sphere(s) => {
            let h = step(s.radius);
            Metric { sx: 1.0 / h, sy: 1.0 / h, hu: Some(h), hv: h }
        }
        Surface::Torus(t) => {
            // Both principal curvatures bend the same way on the outer half, and a diagonal sees their sum.
            let (hu, hv) = (step(t.major + t.minor) * TORUS_SHRINK, step(t.minor) * TORUS_SHRINK);
            Metric { sx: 1.0 / hu, sy: 1.0 / hv, hu: Some(hu), hv }
        }
        Surface::Helicoid(s) => {
            // Straight along `v` and twisted: the middle of a cell is off its diagonal by a quarter of `hu · hv` times the
            // outward part of the line, besides the arc that `hu` cuts off.
            let reach = |p: Vec2| (s.point(p.x, p.y) - s.frame.origin).cross(s.frame.z).norm();
            let widest = [lo, hi, Vec2::new(lo.x, hi.y), Vec2::new(hi.x, lo.y)].into_iter().map(reach).fold(1.0e-9, f64::max);
            let hu = step(widest) * TORUS_SHRINK;
            let hv = straight(widest, hu, 1.0).min((2.0 * chord * GRID_SAFETY / (hu * s.line.x.abs()).max(1.0e-12)).max(1.0e-6));
            Metric { sx: 1.0 / hu, sy: 1.0 / hv, hu: Some(hu), hv }
        }
        Surface::Extrusion(e) => {
            let hu = e.base.step(chord * GRID_SAFETY);
            let hv = straight(e.base.speed(), hu, 1.0);
            Metric { sx: 1.0 / hu, sy: 1.0 / hv, hu: Some(hu), hv }
        }
        Surface::Revolution(r) => {
            let (hu, hv) = (step(r.widest()) * TORUS_SHRINK, r.base.step(chord * GRID_SAFETY) * TORUS_SHRINK);
            Metric { sx: 1.0 / hu, sy: 1.0 / hv, hu: Some(hu), hv }
        }
        Surface::Ruled(r) => {
            let h = r.steps(chord * GRID_SAFETY);
            Metric { sx: 1.0 / h.x, sy: 1.0 / h.y, hu: Some(h.x), hv: h.y }
        }
        Surface::Nurbs(n) => {
            let h = n.steps(chord * GRID_SAFETY) * TORUS_SHRINK;
            Metric { sx: 1.0 / h.x, sy: 1.0 / h.y, hu: Some(h.x), hv: h.y }
        }
    }
}

struct PolyPt {
    uv: Vec2,
    gid: u32,
}

fn extent(points: impl Iterator<Item = Vec2>) -> (Vec2, Vec2) {
    let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for p in points {
        lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    (lo, hi)
}

/// The boundary polygon of an unwrapped loop, with the pole detour (and its subdivided meridians) when it closes through a pole.
fn polygon(ctx: &mut Ctx, surface: &Surface, uv: &LoopUv, gids: &[u32], metric_h: (f64, f64)) -> Result<Vec<PolyPt>> {
    let (hu, hv) = metric_h;
    let pole_steps = |from: f64, to: f64| (((to - from).abs() / hu.max(1.0e-3)).ceil() as usize).clamp(2, 100_000);
    let mut poly: Vec<PolyPt> = Vec::with_capacity(uv.points.len());
    let mut before: Option<(Vec2, usize)> = None;
    for (&at, &i) in uv.points.iter().zip(&uv.source) {
        let gid = *gids.get(i).ok_or_else(|| BrepError::Tessellation("a loop and its samples do not match".into()))?;
        if let Some((from, _)) = before.filter(|b| b.1 == i) {
            // Along a pole the loop passes through, seen from every longitude between.
            let steps = pole_steps(from.x, at.x);
            poly.extend((1..steps).map(|k| PolyPt { uv: from + (at - from) * (k as f64 / steps as f64), gid }));
        }
        poly.push(PolyPt { uv: at, gid });
        before = Some((at, i));
    }
    let (Some(closure), Some(&PolyPt { uv: first, gid: first_gid })) = (uv.closure, poly.first()) else { return Ok(poly) };
    let vp = closure.v_pole;
    let pole = ctx.new_vertex(surface.point(first.x, vp))?;
    let meridian = (((vp - first.y).abs() / hv.max(1.0e-9)).ceil() as usize).clamp(1, 4096);
    let mut mer: Vec<u32> = Vec::with_capacity(meridian.saturating_sub(1));
    for k in 1..meridian {
        let v = first.y + (vp - first.y) * k as f64 / meridian as f64;
        mer.push(ctx.new_vertex(surface.point(first.x, v))?);
    }
    let right_u = closure.first_unwrapped.x;
    // Right side, from the unwrapped copy of the first point up the meridian to the pole.
    poly.push(PolyPt { uv: Vec2::new(right_u, first.y), gid: first_gid });
    for (k, &g) in mer.iter().enumerate() {
        let v = first.y + (vp - first.y) * (k + 1) as f64 / meridian as f64;
        poly.push(PolyPt { uv: Vec2::new(right_u, v), gid: g });
    }
    // The pole, seen from every longitude.
    let steps = pole_steps(right_u, first.x);
    for k in 0..=steps {
        let u = right_u + (first.x - right_u) * k as f64 / steps as f64;
        poly.push(PolyPt { uv: Vec2::new(u, vp), gid: pole });
    }
    // Left side, back down the meridian (the first point itself closes the polygon).
    for (k, &g) in mer.iter().enumerate().rev() {
        let v = first.y + (vp - first.y) * (k + 1) as f64 / meridian as f64;
        poly.push(PolyPt { uv: Vec2::new(first.x, v), gid: g });
    }
    Ok(poly)
}

/// One pass of a loop through a point that the boundary of the face passes several times. The
/// passes may belong to different vertices, so a triangle there takes the vertex of the sector it is in.
struct Pass {
    gid: u32,
    at: Vec2,
    /// The neighbours along the boundary, such that the face lies counter-clockwise from the first to the second.
    first: Vec2,
    second: Vec2,
}

impl Pass {
    /// Whether `p` is in this pass's sector of the face.
    fn faces(&self, p: Vec2) -> bool {
        let base = self.first - self.at;
        let turn = |q: Vec2| {
            let d = q - self.at;
            let a = base.cross(d).atan2(base.dot(d));
            if a < 0.0 { a + TAU } else { a }
        };
        turn(p) < turn(self.second)
    }
}

fn passes_at(polys: &[Vec<PolyPt>], rings: &[Vec<u32>], shared: &HashSet<u32>, same_sense: bool) -> HashMap<u32, Vec<Pass>> {
    let mut out: HashMap<u32, Vec<Pass>> = HashMap::new();
    if shared.is_empty() {
        return out;
    }
    for (poly, ring) in polys.iter().zip(rings) {
        let n = poly.len();
        for (i, (p, idx)) in poly.iter().zip(ring).enumerate() {
            if shared.contains(idx) {
                let (before, after) = (poly[(i + n - 1) % n].uv, poly[(i + 1) % n].uv);
                let (first, second) = if same_sense { (after, before) } else { (before, after) };
                out.entry(*idx).or_default().push(Pass { gid: p.gid, at: p.uv, first, second });
            }
        }
    }
    out
}

/// Two mesh edges with the same ends can only be told apart when one of them has a point of its
/// own. A solid that touches itself can have a diagonal inside a face between the same two
/// vertices as an edge or a diagonal elsewhere: such diagonals are cut at their middle.
fn cut_repeated_diagonals(ctx: &mut Ctx) -> Result<()> {
    let mut uses: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (i, t) in ctx.mesh.triangles.iter().enumerate() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            uses.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let repeated: Vec<((u32, u32), Vec<FaceId>)> = uses
        .into_iter()
        .filter(|(_, tris)| tris.len() > 2)
        .map(|(e, tris)| {
            let mut faces: Vec<FaceId> = tris.iter().filter_map(|&i| ctx.owner.get(i).copied()).collect();
            faces.sort_unstable();
            (e, faces.chunk_by(PartialEq::eq).filter(|c| c.len() == 2).map(|c| c[0]).collect())
        })
        .collect();
    for ((a, b), faces) in repeated {
        for f in faces {
            let surface = &ctx.brep.face(f)?.surface;
            let (Some(&p), Some(&q)) = (ctx.mesh.vertices.get(a as usize), ctx.mesh.vertices.get(b as usize)) else { continue };
            let middle = ctx.new_vertex(surface.closest_point(p.lerp(q, 0.5))?.point)?;
            for i in 0..ctx.mesh.triangles.len() {
                let t = ctx.mesh.triangles[i];
                if ctx.owner[i] != f {
                    continue;
                }
                let Some(k) = (0..3).find(|&k| (t[k], t[(k + 1) % 3]) == (a, b) || (t[k], t[(k + 1) % 3]) == (b, a)) else { continue };
                let (x, y, z) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                ctx.mesh.triangles[i] = [x, middle, z];
                ctx.mesh.triangles.push([middle, y, z]);
                ctx.owner.push(f);
            }
        }
    }
    Ok(())
}

/// The two copies of a seam are one line in space, so a diagonal from one copy to the other can join the
/// same two mesh vertices as the seam does. A pole is one point in space too: a point inside a narrow face can
/// be joined to several of its copies. Such diagonals are cut at their middle; the points this adds are
/// numbered on from the last of `gid_of`.
fn cut_doubled_diagonals(triangles: &mut Vec<[u32; 3]>, gid_of: &[u32], flat: &HashMap<u32, Vec2>) -> Result<Vec<(u32, Vec2)>> {
    let gid = |i: u32| gid_of.get(i as usize).copied();
    // Triangles that collapse onto a pole are dropped, and their edges with them.
    let kept = |t: &[u32; 3]| gid(t[0]) != gid(t[1]) && gid(t[1]) != gid(t[2]) && gid(t[2]) != gid(t[0]);
    let sorted = |a: u32, b: u32| (a.min(b), a.max(b));
    let mut uses: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut joins: BTreeMap<(Option<u32>, Option<u32>), usize> = BTreeMap::new();
    for t in triangles.iter().filter(|t| kept(t)) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *uses.entry(sorted(a, b)).or_default() += 1;
            let (p, q) = (gid(a), gid(b));
            *joins.entry((p.min(q), p.max(q))).or_default() += 1;
        }
    }
    let mut added = Vec::new();
    for (&(a, b), _) in uses.iter().filter(|u| *u.1 == 2) {
        let (p, q) = (gid(a), gid(b));
        if joins.get(&(p.min(q), p.max(q))).is_none_or(|&n| n <= 2) {
            continue;
        }
        let (Some(&from), Some(&to)) = (flat.get(&a), flat.get(&b)) else { continue };
        let next = u32::try_from(gid_of.len() + added.len()).map_err(|_| BrepError::OutOfRange("more than 2^32 mesh vertices".into()))?;
        added.push((next, (from + to) * 0.5));
        for i in 0..triangles.len() {
            let t = triangles[i];
            let Some(k) = (0..3).find(|&k| sorted(t[k], t[(k + 1) % 3]) == (a, b)) else { continue };
            let (x, y, z) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            triangles[i] = [x, next, z];
            triangles.push([next, y, z]);
        }
    }
    Ok(added)
}

fn tessellate_face(ctx: &mut Ctx, f: FaceId) -> Result<()> {
    let brep = ctx.brep;
    let face = brep.face(f)?;
    let surface = &face.surface;
    // Boundary samples and their unwrapped parameters.
    let mut raw: Vec<(LoopUv, Vec<u32>)> = Vec::new();
    let loops = brep.face_loops(f)?;
    for &l in &loops {
        let gids = ctx.loop_ids(l)?;
        let pts: Vec<Point3> = gids.iter().filter_map(|&g| ctx.mesh.vertices.get(g as usize).copied()).collect();
        let uv = loop_uv(surface, &pts, face.same_sense).map_err(|e| BrepError::Tessellation(format!("face {}: {e}", f.index())))?;
        raw.push((uv, gids));
    }
    // A rough extent to choose the metric (closure detours extend it to the pole).
    let (lo, hi) = extent(raw.iter().flat_map(|(uv, _)| uv.polygon()));
    let m = metric(surface, ctx.chord, lo, hi);
    let mut polys: Vec<Vec<PolyPt>> = Vec::new();
    for (uv, gids) in &raw {
        let hu = m.hu.unwrap_or(FRAC_PI_4);
        polys.push(polygon(ctx, surface, uv, gids, (hu, m.hv))?);
    }
    // Shift every hole into the window of the outer loop (the first) on periodic surfaces.
    let mut flat: Vec<Vec<Vec2>> = polys.iter().map(|poly| poly.iter().map(|p| p.uv).collect()).collect();
    shift_holes(&mut flat, surface);
    for (p, uv) in polys.iter_mut().flatten().zip(flat.into_iter().flatten()) {
        p.uv = uv;
    }
    let (lo, hi) = extent(polys.iter().flatten().map(|p| p.uv));
    let scale = |uv: Vec2| Vec2::new(uv.x * m.sx, uv.y * m.sy);
    let scaled: Vec<Vec<Vec2>> = polys.iter().map(|p| p.iter().map(|q| scale(q.uv)).collect()).collect();
    // Interior points for curved surfaces: a grid kept clear of the boundary.
    let mut steiner: Vec<Vec2> = Vec::new();
    if let Some(hu) = m.hu {
        let span = hi - lo;
        let (mut cols, mut rows) = ((span.x / hu).ceil(), (span.y / m.hv).ceil());
        // On a cylinder thinner than the tolerance the border alone is near enough.
        if cols * rows > MAX_GRID_POINTS as f64 && matches!(surface, Surface::Cylinder(c) if 2.0 * c.radius <= ctx.chord) {
            (cols, rows) = (0.0, 0.0);
        }
        if cols * rows > MAX_GRID_POINTS as f64 {
            return Err(BrepError::Tessellation(format!(
                "face {}: the chord tolerance {:e} needs more than {MAX_GRID_POINTS} interior points",
                f.index(),
                ctx.chord
            )));
        }
        let margin = 0.3;
        let refs: Vec<&[Vec2]> = scaled.iter().map(Vec::as_slice).collect();
        let segments: Vec<(Vec2, Vec2)> =
            scaled.iter().flat_map(|poly| poly.iter().enumerate().map(|(i, &a)| (a, poly[(i + 1) % poly.len()]))).collect();
        for j in 0..rows as usize {
            for i in 0..cols as usize {
                let uv = Vec2::new(lo.x + hu * (i as f64 + 0.5), lo.y + m.hv * (j as f64 + 0.5));
                let s = scale(uv);
                if inside_even_odd(&refs, s)? && !segments.iter().any(|&(a, b)| distance_to_segment(s, a, b) < margin) {
                    steiner.push(uv);
                }
            }
        }
    }
    let (slo, shi) = (scale(lo), scale(hi));
    let mut cdt = Cdt::new(slo.to_array(), shi.to_array())?;
    let mut gid_of: Vec<u32> = Vec::new();
    // The points each loop runs through, and the points passed more than once.
    let mut rings: Vec<Vec<u32>> = Vec::new();
    let mut shared: HashSet<u32> = HashSet::new();
    for poly in &polys {
        let mut ring = Vec::with_capacity(poly.len());
        for p in poly {
            let idx = cdt.insert(scale(p.uv).to_array())?;
            if idx as usize == gid_of.len() {
                gid_of.push(p.gid);
            } else {
                shared.insert(idx);
            }
            ring.push(idx);
        }
        rings.push(ring);
    }
    let passes = passes_at(&polys, &rings, &shared, face.same_sense);
    let mut interior: Vec<(u32, Vec2)> = Vec::with_capacity(steiner.len());
    for s in &steiner {
        let idx = cdt.insert(scale(*s).to_array())?;
        if idx as usize != gid_of.len() {
            return Err(BrepError::Tessellation(format!("face {}: an interior point coincides with another point", f.index())));
        }
        gid_of.push(ctx.new_vertex(surface.point(s.x, s.y))?);
        interior.push((idx, *s));
    }
    for ring in &rings {
        for (i, &a) in ring.iter().enumerate() {
            cdt.insert_constraint(a, ring[(i + 1) % ring.len()])?;
        }
    }
    let mut flat: HashMap<u32, Vec2> = polys.iter().zip(&rings).flat_map(|(p, r)| r.iter().zip(p).map(|(&i, q)| (i, q.uv))).chain(interior).collect();
    let mut triangles = cdt.finish()?;
    for (i, uv) in cut_doubled_diagonals(&mut triangles, &gid_of, &flat)? {
        gid_of.push(ctx.new_vertex(surface.point(uv.x, uv.y))?);
        flat.insert(i, uv);
    }
    for t in triangles {
        let mut g: Vec<u32> = t.iter().filter_map(|&i| gid_of.get(i as usize).copied()).collect();
        if t.iter().any(|i| shared.contains(i)) {
            let middle = t.iter().filter_map(|i| flat.get(i)).fold(Vec2::ZERO, |s, &p| s + p) * (1.0 / 3.0);
            for (slot, i) in g.iter_mut().zip(&t) {
                if let Some(pass) = passes.get(i).and_then(|list| list.iter().find(|p| p.faces(middle))) {
                    *slot = pass.gid;
                }
            }
        }
        let [a, b, c] = g[..] else { return Err(BrepError::Tessellation("triangle index out of range".into())) };
        if a == b || b == c || c == a {
            continue; // collapsed onto a pole
        }
        ctx.mesh.triangles.push(if face.same_sense { [a, b, c] } else { [a, c, b] });
        ctx.owner.push(f);
    }
    Ok(())
}

/// A mesh and, for every triangle, the face it tessellates.
#[derive(Debug, Clone, PartialEq)]
pub struct Tessellation {
    pub mesh: Mesh,
    pub triangle_face: Vec<FaceId>,
}

/// Tessellate every face of the B-rep so that edge samples deviate at most `chord` (mm) from
/// their curves, into one mesh whose triangles face outward, remembering each triangle's face.
pub fn tessellate_faces(brep: &Brep, chord: f64) -> Result<Tessellation> {
    if !(chord.is_finite() && chord > 0.0) {
        return Err(BrepError::invalid("chord tolerance must be positive and finite"));
    }
    let mut ctx = Ctx {
        brep,
        chord,
        mesh: Mesh::default(),
        owner: Vec::new(),
        vertex_ids: HashMap::new(),
        edge_ids: HashMap::new(),
        samples: EdgeSamples::new(brep, chord)?,
    };
    // An edge refined for one face can come to cross another's polyline on its other side, so go round
    // until nothing changes.
    for _ in 0..MAX_REFINEMENTS {
        let mut changed = false;
        for f in brep.face_ids() {
            changed |= ctx.samples.settle(brep, f).map_err(|e| BrepError::Tessellation(format!("face {}: {e}", f.index())))?;
        }
        if !changed {
            break;
        }
    }
    for f in brep.face_ids() {
        tessellate_face(&mut ctx, f)?;
    }
    cut_repeated_diagonals(&mut ctx)?;
    Ok(Tessellation { mesh: ctx.mesh, triangle_face: ctx.owner })
}

/// [`tessellate_faces`] without the triangle-to-face map.
pub fn tessellate(brep: &Brep, chord: f64) -> Result<Mesh> {
    Ok(tessellate_faces(brep, chord)?.mesh)
}
