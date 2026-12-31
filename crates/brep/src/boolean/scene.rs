// SPDX-License-Identifier: MIT OR Apache-2.0
//! The operands of a boolean as numbered points, surfaces, curves and faces.

use super::index::Tree;
use super::record::Record;
use super::shape::{Span, ray_hits};
use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec3};
use crate::region::FaceRegion;
use crate::surface::{Surface, Torus};
use crate::tol::Tolerance;
use crate::topology::{Brep, Face as Side, FaceId};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// A ray that passes within this many tolerances of an edge is replaced by another; when no ray keeps the
/// first distance (the point itself is that near a face), the next is tried.
const GRAZES: [f64; 4] = [20.0, 3.0, 0.2, 0.01];
/// Rays tried at each of the distances above.
const RAYS: usize = 24;
/// A point this near a face (mm) is not known to be on either side of it.
const ON_FACE: f64 = 1.0e-10;

/// A face on a torus that comes this near a pole of it, as an angle round the tube, is refused.
const NEAR_POLE: f64 = 1.0e-3;
/// Points of a side of a face on a torus looked at to see how far round the face goes.
const TURNS: u32 = 32;
/// How finely the border of a face on a torus is cut to see which side of it the face is on (mm).
const BORDER_CHORD: f64 = 1.0e-3;

/// Points, where two within the tolerance are the same point.
#[derive(Debug)]
pub(super) struct Pool {
    points: Vec<Point3>,
    grid: HashMap<[i64; 3], Vec<usize>>,
    tol: f64,
}

impl Pool {
    fn new(tol: f64) -> Pool {
        Pool { points: Vec::new(), grid: HashMap::new(), tol }
    }

    /// The number of the nearest known point within the tolerance, or of `p` as a new one.
    pub fn add(&mut self, p: Point3) -> usize {
        if let Some(i) = self.nearest(p) {
            return i;
        }
        self.points.push(p);
        self.grid.entry(self.cell(p)).or_default().push(self.points.len() - 1);
        self.points.len() - 1
    }

    fn cell(&self, p: Point3) -> [i64; 3] {
        let size = 4.0 * self.tol;
        p.to_array().map(|x| (x / size).floor() as i64)
    }

    fn nearest(&self, p: Point3) -> Option<usize> {
        let [cx, cy, cz] = self.cell(p);
        let mut best: Option<(f64, usize)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let key = [cx.saturating_add(dx), cy.saturating_add(dy), cz.saturating_add(dz)];
                    for &i in self.grid.get(&key).map_or(&[][..], Vec::as_slice) {
                        let d = self.points[i].distance(p);
                        if d <= self.tol && best.is_none_or(|(b, _)| d < b) {
                            best = Some((d, i));
                        }
                    }
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Whether a point is known within the tolerance of `p`.
    pub fn knows(&self, p: Point3) -> bool {
        self.nearest(p).is_some()
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// An index of the points there are now.
    pub fn tree(&self) -> Tree {
        Tree::new(self.points.iter().map(|&p| Bounds { lo: p, hi: p }).collect())
    }

    pub fn at(&self, i: usize) -> Point3 {
        self.points[i]
    }
}

/// An axis-aligned box.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bounds {
    lo: Point3,
    hi: Point3,
}

impl Bounds {
    /// A box without an end.
    fn everywhere() -> Bounds {
        let far = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        Bounds { lo: -far, hi: far }
    }

    pub fn of(points: impl Iterator<Item = Point3>) -> Bounds {
        let mut b = Bounds { lo: Vec3::new(f64::MAX, f64::MAX, f64::MAX), hi: Vec3::new(f64::MIN, f64::MIN, f64::MIN) };
        for p in points {
            b.take(p);
        }
        b
    }

    fn take(&mut self, p: Point3) {
        self.lo = Vec3::new(self.lo.x.min(p.x), self.lo.y.min(p.y), self.lo.z.min(p.z));
        self.hi = Vec3::new(self.hi.x.max(p.x), self.hi.y.max(p.y), self.hi.z.max(p.z));
    }

    pub fn join(mut self, o: &Bounds) -> Bounds {
        self.take(o.lo);
        self.take(o.hi);
        self
    }

    pub fn size(&self) -> f64 {
        self.hi.distance(self.lo)
    }

    pub fn middle(&self) -> Point3 {
        (self.lo + self.hi) * 0.5
    }

    /// The lengths of the sides.
    pub fn sides(&self) -> Vec3 {
        self.hi - self.lo
    }

    /// How far `p` is from the box; nothing inside it.
    pub fn distance(&self, p: Point3) -> f64 {
        let off = |lo: f64, hi: f64, x: f64| (lo - x).max(x - hi).max(0.0);
        Vec3::new(off(self.lo.x, self.hi.x, p.x), off(self.lo.y, self.hi.y, p.y), off(self.lo.z, self.hi.z, p.z)).norm()
    }

    /// Whether the ray from `p` in the direction `d` meets the box with `gap` added on every side.
    pub fn is_met(&self, p: Point3, d: Vec3, gap: f64) -> bool {
        let (lo, hi, p, d) = (self.lo.to_array(), self.hi.to_array(), p.to_array(), d.to_array());
        let (mut from, mut to) = (0.0f64, f64::INFINITY);
        for ((lo, hi), (p, d)) in lo.into_iter().zip(hi).zip(p.into_iter().zip(d)) {
            let (lo, hi) = (lo - gap - p, hi + gap - p);
            if d == 0.0 {
                if lo > 0.0 || hi < 0.0 {
                    return false;
                }
                continue;
            }
            let (a, b) = (lo / d, hi / d);
            (from, to) = (from.max(a.min(b)), to.min(a.max(b)));
        }
        from <= to
    }

    /// Whether the boxes come within `gap` of each other.
    pub fn near(&self, o: &Bounds, gap: f64) -> bool {
        let apart = |alo: f64, ahi: f64, blo: f64, bhi: f64| alo > bhi + gap || blo > ahi + gap;
        !(apart(self.lo.x, self.hi.x, o.lo.x, o.hi.x) || apart(self.lo.y, self.hi.y, o.lo.y, o.hi.y) || apart(self.lo.z, self.hi.z, o.lo.z, o.hi.z))
    }

    pub fn near_point(&self, p: Point3, gap: f64) -> bool {
        self.near(&Bounds { lo: p, hi: p }, gap)
    }
}

/// One side of a face: a curve with the face on its left, seen from outside.
#[derive(Debug, Clone)]
pub(super) struct Rim {
    pub span: Span,
    pub forward: bool,
    /// The points at the start and the end of the span, as the curves that meet there share them.
    pub ends: [Point3; 2],
    pub bounds: Bounds,
}

/// A region of a numbered surface. Seams (curves with the same face on both sides) are left out.
#[derive(Debug, Clone)]
pub(super) struct Face {
    /// The surface, as an index into [`Scene::records`].
    pub record: usize,
    /// The outward normal is the surface's natural normal.
    pub up: bool,
    pub rims: Vec<Rim>,
    pub bounds: Bounds,
}

impl Face {
    pub fn new(record: usize, up: bool, rims: Vec<Rim>, on: &Record) -> Face {
        let mut bounds = Bounds::of(std::iter::empty());
        for r in &rims {
            bounds = bounds.join(&r.bounds);
        }
        // A face of a plane or cylinder is spanned by its boundary, one of a cone by its boundary and the
        // apex; a face of a sphere can bulge beyond its own.
        let o = on.frame().origin;
        match &on.surface {
            Surface::Cone(_) => bounds.take(o),
            Surface::Sphere(s) => {
                let r = Vec3::new(s.radius, s.radius, s.radius);
                bounds = Bounds { lo: o - r, hi: o + r };
            }
            _ => {}
        }
        let mut face = Face { record, up, rims, bounds };
        if let Surface::Torus(t) = &on.surface {
            face.bounds = Bounds::everywhere();
            face.bounds = face.patch(on, t);
        }
        face
    }

    /// The box of a face of a torus: that of the part of the torus as far round the axis and the tube as the face goes.
    fn patch(&self, on: &Record, t: &Torus) -> Bounds {
        let f = on.frame();
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut round: Vec<f64> = Vec::new();
        for r in &self.rims {
            for i in 0..=TURNS {
                let p = r.span.point(r.span.at(f64::from(i) / f64::from(TURNS)));
                let w = on.round_tube(t, p);
                (low, high) = (low.min(w), high.max(w));
                let l = f.to_local(p);
                round.push(l.y.atan2(l.x).rem_euclid(TAU));
            }
        }
        round.sort_by(f64::total_cmp);
        let point = |u: f64, w: f64| Surface::Torus(*t).point(u, w + on.cut());
        // Round the axis it leaves out the widest gap between points of its sides, if that is not a part of it.
        let gaps = round.iter().zip(round.iter().cycle().skip(1)).map(|(&a, &b)| (a, (b - a).rem_euclid(TAU)));
        let (mut start, mut turn) = (0.0, TAU);
        if let Some((a, gap)) = gaps.max_by(|x, y| x.1.total_cmp(&y.1))
            && gap > 0.5 / f64::from(TURNS)
            && matches!(self.contains(on, point(a + 0.5 * gap, 0.5 * (low + high))), Ok(false))
        {
            (start, turn) = (a + gap, TAU - gap);
        }
        let within = |a: f64, start: f64, turn: f64| (a - start).rem_euclid(TAU) <= turn;
        // Along any direction the farthest point is at an end or where the surface is square to the direction.
        let mut points = Vec::new();
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let side = axis.dot(f.y).atan2(axis.dot(f.x));
            for u in [start, start + turn, side, side + PI] {
                if u != start + turn && !within(u, start, turn) {
                    continue;
                }
                let (s, c) = u.sin_cos();
                let tube = axis.dot(f.z).atan2(axis.dot(f.x * c + f.y * s)) - on.cut();
                points.extend([low, high].map(|w| point(u, w)));
                points.extend([tube, tube + PI].into_iter().filter(|&w| within(w, low, high - low)).map(|w| point(u, w)));
            }
        }
        Bounds::of(points.into_iter())
    }

    /// The distance from `p` to the nearest side.
    pub fn clearance(&self, p: Point3, enough: f64) -> f64 {
        self.rims.iter().filter(|r| r.bounds.near_point(p, enough)).map(|r| r.span.closest(p).1).fold(f64::INFINITY, f64::min)
    }

    /// Whether `q`, a point of the surface, is in the face. Right to rounding; a point on the boundary may go either way.
    pub fn contains(&self, on: &Record, q: Point3) -> Result<bool> {
        if on.is_sphere() {
            return self.contains_round(on, q);
        }
        // How many sides the path up from `q` crosses: every face ends somewhere above.
        let path = on.path_up(q);
        let (o, m) = path.plane();
        let mut crossings = 0;
        for r in &self.rims {
            let [g0, g1] = r.ends.map(|e| (e - o).dot(m));
            for t in r.span.crossings(o, m, g0, g1) {
                crossings += usize::from(path.ahead(r.span.point(t)).is_some_and(|d| d > 0.0));
            }
        }
        Ok(crossings % 2 == 1)
    }

    /// On a sphere no direction leads out for sure: go along a great circle to a side of the face, and
    /// look which way the first side met on the way faces.
    fn contains_round(&self, on: &Record, q: Point3) -> Result<bool> {
        if self.rims.is_empty() {
            return Ok(true);
        }
        let o = on.frame().origin;
        let Some(start) = (q - o).normalized() else { return Err(BrepError::degenerate("a point at the centre of a sphere")) };
        for fraction in [0.5, 0.29, 0.77, 0.13, 0.91] {
            'targets: for target in &self.rims {
                let to = target.span.point(target.span.at(fraction)) - o;
                let Some(m) = start.cross(to).normalized().filter(|_| start.cross(to).norm() > 1.0e-6 * to.norm()) else { continue };
                let ahead = m.cross(start);
                let mut first: Option<(f64, f64)> = None;
                for r in &self.rims {
                    let [g0, g1] = r.ends.map(|e| (e - o).dot(m));
                    for t in r.span.crossings(o, m, g0, g1) {
                        let p = r.span.point(t);
                        let angle = (p - o).dot(ahead).atan2((p - o).dot(start)).rem_euclid(TAU);
                        if first.is_some_and(|(a, _)| a < angle) {
                            continue;
                        }
                        let tangent = r.span.bend(t).0 * if r.forward { 1.0 } else { -1.0 };
                        let outward = (p - o).normalized().unwrap_or(start) * if self.up { 1.0 } else { -1.0 };
                        // The face is on this side of the curve when its inner side looks back along the path.
                        let back = -outward.cross(tangent).dot(m.cross((p - o).normalized().unwrap_or(start)));
                        if back.abs() < 1.0e-4 || r.ends.iter().any(|e| e.distance(p) < 1.0e-7 * (q - o).norm()) {
                            // Too near a corner or a tangent to be sure, unless something else comes first.
                            first = Some((angle, 0.0));
                            continue;
                        }
                        first = Some((angle, back));
                    }
                }
                match first {
                    Some((_, back)) if back != 0.0 => return Ok(back > 0.0),
                    _ => continue 'targets,
                }
            }
        }
        Err(BrepError::unsupported("a face on a sphere whose sides cannot be told apart"))
    }

    /// Whether `p` is within `tol` of the face.
    pub fn touches(&self, on: &Record, p: Point3, tol: f64) -> Result<bool> {
        Ok(self.bounds.near_point(p, tol) && on.height(p).abs() <= tol && (self.clearance(p, tol) <= tol || self.contains(on, p)?))
    }
}

/// Faces that can be asked for by the surface they are on and by where they are.
#[derive(Debug, Default)]
pub(super) struct Faces {
    list: Vec<Face>,
    tree: Tree,
    /// The faces on each surface.
    on: Vec<Vec<usize>>,
}

impl Faces {
    /// Faces on surfaces with numbers below `records`.
    pub fn new(list: Vec<Face>, records: usize) -> Faces {
        let mut on = vec![Vec::new(); records];
        for (i, f) in list.iter().enumerate() {
            on[f.record].push(i);
        }
        Faces { tree: Tree::new(list.iter().map(|f| f.bounds).collect()), list, on }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Face> {
        self.list.iter()
    }

    /// The faces on a surface.
    pub fn on(&self, record: usize) -> impl Iterator<Item = &Face> {
        self.on[record].iter().map(|&i| &self.list[i])
    }

    /// The faces with boxes within `gap` of `b`.
    pub fn near(&self, b: &Bounds, gap: f64) -> impl Iterator<Item = &Face> {
        self.tree.near(b, gap).into_iter().map(|i| &self.list[i])
    }

    /// The faces with boxes within `gap` of a ray.
    fn ahead(&self, p: Point3, d: Vec3, gap: f64) -> impl Iterator<Item = &Face> {
        self.tree.ahead(p, d, gap).into_iter().map(|i| &self.list[i])
    }
}

/// An edge of an operand between two different faces.
#[derive(Debug)]
pub(super) struct Border {
    pub span: Span,
    pub ends: [usize; 2],
    /// The surfaces on both sides.
    pub records: [usize; 2],
    pub bounds: Bounds,
}

/// One operand.
#[derive(Debug, Default)]
pub(super) struct Operand {
    pub faces: Faces,
    pub borders: Vec<Border>,
}

/// Both operands on one set of points and surfaces.
#[derive(Debug)]
pub(super) struct Scene {
    pub pool: Pool,
    pub records: Vec<Record>,
    pub operands: [Operand; 2],
    pub tol: f64,
}

/// A face as read, before it has a surface number.
struct RawFace {
    operand: usize,
    id: FaceId,
    on: Record,
    same_sense: bool,
    rims: Vec<Rim>,
    size: f64,
    /// The part of the way round the tube of a torus that the face leaves free.
    free: Option<(f64, f64)>,
}

/// Points spread along the sides of a face, or anywhere on it when it has none.
fn witnesses(rims: &[Rim], on: &Record) -> Vec<Point3> {
    let mut out: Vec<Point3> = rims.iter().flat_map(|r| (0..8).map(|i| r.span.point(r.span.at(f64::from(i) / 8.0)))).collect();
    out.push(on.surface.point(0.3, 0.2));
    if !rims.is_empty() {
        out.pop();
    }
    out
}

impl Scene {
    /// Number the points and surfaces of both operands. Refuses what booleans cannot take.
    pub fn read(a: &Brep, b: &Brep, tol: &Tolerance) -> Result<Scene> {
        let mut pool = Pool::new(tol.linear);
        let mut raw = Vec::new();
        let breps = [(a, "the first operand"), (b, "the second operand")];
        for (operand, (brep, what)) in breps.into_iter().enumerate() {
            read_faces(brep, operand, what, tol, &mut pool, &mut raw)?;
        }
        // The largest face defines a shared surface: it is the best determined.
        raw.sort_by(|x, y| y.size.total_cmp(&x.size));
        let mut records: Vec<Record> = Vec::new();
        let mut faces = [Vec::new(), Vec::new()];
        let mut record_of: HashMap<(usize, FaceId), usize> = HashMap::new();
        for f in raw {
            let points = witnesses(&f.rims, &f.on);
            let mut up = f.same_sense;
            let index = match records.iter().position(|r| r.holds(&f.on.surface, &points, tol.linear)) {
                Some(i) => {
                    if let Some(free) = f.free {
                        records[i].keep_free(free, false)?;
                    }
                    up = up == records[i].faces_like(&f.on, points[0]);
                    i
                }
                None => {
                    records.push(f.on);
                    records.len() - 1
                }
            };
            record_of.insert((f.operand, f.id), index);
            faces[f.operand].push(Face::new(index, up, f.rims, &records[index]));
        }
        let mut operands = faces.map(|list| Operand { faces: Faces::new(list, records.len()), borders: Vec::new() });
        for (operand, (brep, _)) in breps.into_iter().enumerate() {
            for (e, uses) in brep.edge_ids().zip(brep.edge_uses()) {
                let mut sides = Vec::new();
                for &c in &uses {
                    if let Some(face) = brep.loop_(brep.coedge(c)?.owner)?.face {
                        sides.push(face);
                    }
                }
                let [f, g] = sides[..] else { return Err(BrepError::topology("an edge without two faces")) };
                if f == g {
                    continue;
                }
                let (Some(&one), Some(&other)) = (record_of.get(&(operand, f)), record_of.get(&(operand, g))) else { continue };
                let edge = brep.edge(e)?;
                let ends = [pool.add(brep.vertex(edge.start)?.point), pool.add(brep.vertex(edge.end)?.point)];
                let span = Span { curve: edge.curve.clone(), t0: edge.t0, t1: edge.t1 };
                let bounds = span.bounds();
                operands[operand].borders.push(Border { span, ends, records: [one, other], bounds });
            }
        }
        Ok(Scene { pool, records, operands, tol: tol.linear })
    }

    /// Whether `p` is inside the solids bounded by `faces`, by the parity of the crossings of a ray. Rays that
    /// graze a face or an edge are not used, and two rays have to agree. `p` must not be on a face.
    pub fn inside(&self, p: Point3, faces: &Faces) -> Result<bool> {
        let mut answer: Option<bool> = None;
        for (graze, k) in GRAZES.iter().flat_map(|g| (0..RAYS).map(move |k| (g * self.tol, k))) {
            let Some(found) = self.cast(p, ray_direction(k), faces, graze)? else { continue };
            match answer {
                None => answer = Some(found),
                Some(a) if a == found => return Ok(a),
                Some(_) => return Err(BrepError::unsupported("a point that is inside by one ray and outside by another")),
            }
        }
        Err(BrepError::unsupported("no ray avoids the edges of the other solid"))
    }

    /// One ray of [`Scene::inside`], or `None` when it cannot be trusted.
    fn cast(&self, p: Point3, d: Vec3, faces: &Faces, graze: f64) -> Result<Option<bool>> {
        let mut crossings = 0usize;
        for f in faces.ahead(p, d, graze) {
            let on = &self.records[f.record];
            let Some(hits) = ray_hits(&on.surface, p, d) else {
                if on.is_plane() && on.height(p).abs() > graze.max(2.0e-6 * (f.bounds.size() + f.bounds.lo.distance(p))) {
                    continue;
                }
                return Ok(None);
            };
            for t in hits {
                let hit = p + d * t;
                let steep = d.dot(on.normal(hit)).abs();
                if t * steep < -ON_FACE || !f.bounds.near_point(hit, graze) {
                    continue;
                }
                if steep < 1.0e-4 || f.clearance(hit, graze) <= graze {
                    return Ok(None);
                }
                if f.contains(on, hit)? {
                    if t * steep <= ON_FACE {
                        return Err(BrepError::unsupported("two faces that are nearly, but not exactly, on one surface"));
                    }
                    crossings += 1;
                }
            }
        }
        Ok(Some(crossings % 2 == 1))
    }
}

/// The `k`-th ray direction: points spread over the sphere, none of them along an axis.
fn ray_direction(k: usize) -> Vec3 {
    let z = 1.0 - 2.0 * ((k as f64 * 0.618_033_988_749_895 + 0.137).fract() * 0.96 + 0.02);
    let r = (1.0 - z * z).max(0.0).sqrt();
    let (s, c) = (k as f64 * 2.399_963_229_728_653 + 0.543).sin_cos();
    Vec3::new(r * c, r * s, z)
}

/// The part of the way round the tube of a torus that a face leaves free (where it starts and how long it is).
fn free_of(brep: &Brep, face: &Side, t: &Torus, rims: &[Rim]) -> Result<(f64, f64)> {
    let refuse = || BrepError::unsupported("booleans of faces that go all the way round the tube of a torus or reach its axis");
    let mut round = Vec::new();
    for r in rims {
        for i in 0..=TURNS {
            let l = t.frame.to_local(r.span.point(r.span.at(f64::from(i) / f64::from(TURNS))));
            round.push(l.z.atan2(l.x.hypot(l.y) - t.major));
        }
    }
    round.sort_by(f64::total_cmp);
    let (Some(&low), Some(&high)) = (round.first(), round.last()) else { return Err(refuse()) };
    let region = FaceRegion::of_face(brep, face, BORDER_CHORD)?;
    let covered = |v: f64| region.contains(Surface::Torus(*t).point(0.0, v));
    if let Some(pole) = t.pole() {
        // Nothing of the torus is beyond its poles.
        if low + pole < NEAR_POLE || pole - high < NEAR_POLE || covered(0.5 * (low - pole))? || covered(0.5 * (high + pole))? {
            return Err(refuse());
        }
        return Ok((high, TAU - (high - low)));
    }
    let mut gaps: Vec<(f64, f64)> = round.windows(2).map(|w| (w[0], w[1] - w[0])).collect();
    gaps.push((high, low + TAU - high));
    gaps.sort_by(|a, b| b.1.total_cmp(&a.1));
    // No side of the face is in a gap, so that the face covers all of it or nothing.
    for (start, length) in gaps.into_iter().take_while(|g| g.1 > 2.0 * TAU / f64::from(TURNS)) {
        if !covered(start + 0.5 * length)? {
            return Ok((start, length));
        }
    }
    Err(refuse())
}

/// A box around a solid.
pub(super) fn extent(brep: &Brep, what: &str, tol: &Tolerance) -> Result<Bounds> {
    let mut raw = Vec::new();
    read_faces(brep, 0, what, tol, &mut Pool::new(tol.linear), &mut raw)?;
    let boxes = raw.into_iter().map(|f| Face::new(0, true, f.rims, &f.on).bounds);
    boxes.reduce(|a, b| a.join(&b)).ok_or_else(|| BrepError::invalid(format!("{what} has no faces")))
}

fn read_faces(brep: &Brep, operand: usize, what: &str, tol: &Tolerance, pool: &mut Pool, out: &mut Vec<RawFace>) -> Result<()> {
    for f in brep.face_ids() {
        if matches!(brep.face(f)?.surface, Surface::Helicoid(_)) {
            return Err(BrepError::unsupported(format!("{what} has a thread, which only a boolean with a solid away from it takes")));
        }
        if matches!(brep.face(f)?.surface, Surface::Revolution(_) | Surface::Ruled(_) | Surface::Nurbs(_)) {
            return Err(BrepError::unsupported(format!("{what} has a face on a surface made of revolved splines or twisted lines")));
        }
    }
    if !brep.is_marked_valid(tol) {
        let report = brep.validate(tol);
        if !report.is_valid() {
            return Err(BrepError::invalid(format!("{what} is not a valid solid:\n{report}")));
        }
    }
    let uses = brep.edge_uses();
    for f in brep.face_ids() {
        let face = brep.face(f)?;
        let mut rims = Vec::new();
        for l in brep.face_loops(f)? {
            for &c in &brep.loop_(l)?.coedges {
                let co = brep.coedge(c)?;
                let mut owners = Vec::new();
                for &u in uses.get(co.edge.index()).map_or(&[][..], Vec::as_slice) {
                    owners.push(brep.loop_(brep.coedge(u)?.owner)?.face);
                }
                if owners.iter().all(|&o| o == Some(f)) {
                    continue; // a seam
                }
                let edge = brep.edge(co.edge)?;
                let ends = [pool.add(brep.vertex(edge.start)?.point), pool.add(brep.vertex(edge.end)?.point)];
                if ends[0] == ends[1] && edge.start != edge.end {
                    return Err(BrepError::unsupported(format!("{what} has an edge about as short as the tolerance")));
                }
                let span = Span { curve: edge.curve.clone(), t0: edge.t0, t1: edge.t1 };
                let bounds = span.bounds();
                rims.push(Rim { span, forward: !co.reversed, ends: ends.map(|i| pool.at(i)), bounds });
            }
        }
        let reference = rims.first().map_or(Vec3::ZERO, |r| r.span.middle());
        let mut on = Record::new(&face.surface, reference)?;
        let mut free = None;
        if let Surface::Torus(t) = &face.surface {
            let left = free_of(brep, face, t, &rims)?;
            on.keep_free(left, true)?;
            free = Some(left);
        }
        let size = Face::new(0, true, rims.clone(), &on).bounds.size();
        out.push(RawFace { operand, id: f, on, same_sense: face.same_sense, rims, size, free });
    }
    Ok(())
}
