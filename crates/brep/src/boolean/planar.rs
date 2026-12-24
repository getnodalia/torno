// SPDX-License-Identifier: MIT OR Apache-2.0
//! The operands of a planar boolean as numbered points, planes and polygons.

use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec2, Vec3};
use crate::surface::{Plane, Surface};
use crate::tol::Tolerance;
use crate::topology::Brep;
use crate::uv::{inside_even_odd, polygon_area};
use std::collections::{BTreeSet, HashMap};

/// The 2D axes of a plane are turned by this angle from its frame, so that the edges of ordinary
/// parts are not parallel to the scan lines of the arrangement.
const SCAN_TURN: f64 = 0.7391;
/// Two planes that agree over a whole face but whose normals differ by more than this (sine) are
/// not the same plane: the face is only small.
const COPLANAR_SINE: f64 = 1.0e-3;
/// A ray that passes within this many tolerances of an edge is replaced by another. When no ray
/// keeps the first distance (the point itself is that near a face), the next is tried. A wrong
/// answer would leave the result open at some edge, which is refused later.
const GRAZES: [f64; 3] = [20.0, 3.0, 0.2];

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

    fn cell(&self, p: Point3) -> [i64; 3] {
        let size = 4.0 * self.tol;
        p.to_array().map(|x| (x / size).floor() as i64)
    }

    /// The number of the nearest known point within the tolerance, or of `p` as a new one.
    pub fn add(&mut self, p: Point3) -> usize {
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
        if let Some((_, i)) = best {
            return i;
        }
        self.points.push(p);
        self.grid.entry([cx, cy, cz]).or_default().push(self.points.len() - 1);
        self.points.len() - 1
    }

    pub fn len(&self) -> usize {
        self.points.len()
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
    pub fn of(points: impl Iterator<Item = Point3>) -> Bounds {
        let mut b = Bounds { lo: Vec3::new(f64::MAX, f64::MAX, f64::MAX), hi: Vec3::new(f64::MIN, f64::MIN, f64::MIN) };
        for p in points {
            b.lo = Vec3::new(b.lo.x.min(p.x), b.lo.y.min(p.y), b.lo.z.min(p.z));
            b.hi = Vec3::new(b.hi.x.max(p.x), b.hi.y.max(p.y), b.hi.z.max(p.z));
        }
        b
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

/// A plane that holds faces of either operand, with 2D axes of its own (`u × v` is the normal).
#[derive(Debug)]
pub(super) struct PlaneRecord {
    pub plane: Plane,
    u: Vec3,
    v: Vec3,
}

impl PlaneRecord {
    fn new(plane: Plane) -> PlaneRecord {
        let (s, c) = SCAN_TURN.sin_cos();
        let f = &plane.frame;
        PlaneRecord { plane, u: f.x * c + f.y * s, v: f.y * c - f.x * s }
    }

    pub fn normal(&self) -> Vec3 {
        self.plane.frame.z
    }

    /// The signed distance of `p` above the plane.
    pub fn height(&self, p: Point3) -> f64 {
        (p - self.plane.frame.origin).dot(self.normal())
    }

    pub fn flat(&self, p: Point3) -> Vec2 {
        let d = p - self.plane.frame.origin;
        Vec2::new(d.dot(self.u), d.dot(self.v))
    }

    pub fn lift(&self, q: Vec2) -> Point3 {
        self.plane.frame.origin + self.u * q.x + self.v * q.y
    }
}

/// A polygon with holes in a numbered plane.
#[derive(Debug, Clone)]
pub(super) struct Polygon {
    /// The plane, as an index into [`Scene::planes`].
    pub plane: usize,
    /// The outward normal is the plane's own normal.
    pub up: bool,
    /// Pool points, outer loop first, with the material on the left seen from outside.
    pub loops: Vec<Vec<usize>>,
    flat: Vec<Vec<Vec2>>,
    pub bounds: Bounds,
}

impl Polygon {
    pub fn new(plane: usize, up: bool, loops: Vec<Vec<usize>>, record: &PlaneRecord, pool: &Pool) -> Polygon {
        let flat = loops.iter().map(|l| l.iter().map(|&i| record.flat(pool.at(i))).collect()).collect();
        let bounds = Bounds::of(loops.iter().flatten().map(|&i| pool.at(i)));
        Polygon { plane, up, loops, flat, bounds }
    }

    /// The area enclosed (positive for a well oriented polygon).
    pub fn area(&self) -> f64 {
        let sum: f64 = self.flat.iter().map(|l| polygon_area(l)).sum();
        if self.up { sum } else { -sum }
    }

    /// Exact for the coordinates given; a point on the boundary may go either way.
    pub fn contains(&self, q: Vec2) -> Result<bool> {
        let refs: Vec<&[Vec2]> = self.flat.iter().map(Vec::as_slice).collect();
        inside_even_odd(&refs, q)
    }

    pub fn clearance(&self, q: Vec2) -> f64 {
        let mut best = f64::INFINITY;
        for l in &self.flat {
            for (i, &a) in l.iter().enumerate() {
                best = best.min(segment_distance(q, a, l[(i + 1) % l.len()]));
            }
        }
        best
    }

    /// Inside, or within `tol` of the boundary.
    pub fn touches(&self, q: Vec2, tol: f64) -> Result<bool> {
        Ok(self.clearance(q) <= tol || self.contains(q)?)
    }

    /// The directed sides of every loop.
    pub fn sides(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.loops.iter().flat_map(|l| l.iter().enumerate().map(|(i, &a)| (a, l[(i + 1) % l.len()])))
    }
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let len2 = ab.dot(ab);
    let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).norm()
}

/// One operand.
#[derive(Debug)]
pub(super) struct Operand {
    pub faces: Vec<Polygon>,
    /// The edges as pool points, lower number first.
    pub edges: Vec<(usize, usize)>,
}

/// Both operands on one set of points and planes.
#[derive(Debug)]
pub(super) struct Scene {
    pub pool: Pool,
    pub planes: Vec<PlaneRecord>,
    pub operands: [Operand; 2],
    pub tol: f64,
}

/// A face as read, before it has a plane number.
struct RawFace {
    operand: usize,
    plane: Plane,
    same_sense: bool,
    loops: Vec<Vec<usize>>,
    size: f64,
}

impl Scene {
    /// Number the points and planes of both operands. Refuses what planar booleans cannot take.
    pub fn read(a: &Brep, b: &Brep, tol: &Tolerance) -> Result<Scene> {
        let mut pool = Pool::new(tol.linear);
        let mut raw = Vec::new();
        for (operand, (brep, what)) in [(a, "the first operand"), (b, "the second operand")].into_iter().enumerate() {
            read_faces(brep, operand, what, tol, &mut pool, &mut raw)?;
        }
        // The largest face defines a shared plane: its normal is the best determined.
        raw.sort_by(|x, y| y.size.total_cmp(&x.size));
        let mut planes: Vec<PlaneRecord> = Vec::new();
        let mut faces: [Vec<Polygon>; 2] = [Vec::new(), Vec::new()];
        for f in raw {
            let normal = f.plane.frame.z;
            let lies_in = |r: &PlaneRecord| {
                r.normal().cross(normal).norm() <= COPLANAR_SINE && f.loops.iter().flatten().all(|&i| r.height(pool.at(i)).abs() <= tol.linear)
            };
            let index = planes.iter().position(lies_in).unwrap_or_else(|| {
                planes.push(PlaneRecord::new(f.plane));
                planes.len() - 1
            });
            let up = f.same_sense == (planes[index].normal().dot(normal) > 0.0);
            faces[f.operand].push(Polygon::new(index, up, f.loops, &planes[index], &pool));
        }
        let operands = faces.map(|faces| {
            let edges: BTreeSet<(usize, usize)> = faces.iter().flat_map(Polygon::sides).map(|(p, q)| (p.min(q), p.max(q))).collect();
            Operand { faces, edges: edges.into_iter().collect() }
        });
        Ok(Scene { pool, planes, operands, tol: tol.linear })
    }

    /// Whether `p` is inside the solids bounded by `faces`, by the parity of the crossings of a
    /// ray; another ray is tried when one passes too near an edge to be sure. `p` must not be on a face.
    pub fn inside(&self, p: Point3, faces: &[&Polygon]) -> Result<bool> {
        'rays: for (graze, k) in GRAZES.iter().flat_map(|g| (0..48).map(move |k| (g * self.tol, k))) {
            let d = ray_direction(k);
            let mut crossings = 0usize;
            for f in faces {
                let record = &self.planes[f.plane];
                let along = d.dot(record.normal());
                let height = record.height(p);
                if along.abs() < 1.0e-6 {
                    if height.abs() <= graze {
                        continue 'rays;
                    }
                    continue;
                }
                let t = -height / along;
                if t < -self.tol {
                    continue;
                }
                let hit = p + d * t;
                if !f.bounds.near_point(hit, graze) {
                    continue;
                }
                let q = record.flat(hit);
                if f.clearance(q) <= graze {
                    continue 'rays;
                }
                if f.contains(q)? {
                    if t <= self.tol {
                        return Err(BrepError::unsupported("two faces that are nearly, but not exactly, in one plane"));
                    }
                    crossings += 1;
                }
            }
            return Ok(crossings % 2 == 1);
        }
        Err(BrepError::unsupported("no ray avoids the edges of the other solid"))
    }
}

/// The `k`-th ray direction: points spread over the sphere, none of them along an axis.
fn ray_direction(k: usize) -> Vec3 {
    let z = 1.0 - 2.0 * ((k as f64 * 0.618_033_988_749_895 + 0.137).fract() * 0.96 + 0.02);
    let r = (1.0 - z * z).max(0.0).sqrt();
    let (s, c) = (k as f64 * 2.399_963_229_728_653 + 0.543).sin_cos();
    Vec3::new(r * c, r * s, z)
}

fn read_faces(brep: &Brep, operand: usize, what: &str, tol: &Tolerance, pool: &mut Pool, out: &mut Vec<RawFace>) -> Result<()> {
    for f in brep.face_ids() {
        if !matches!(brep.face(f)?.surface, Surface::Plane(_)) {
            return Err(BrepError::unsupported(format!("{what} has a face that is not planar")));
        }
    }
    for e in brep.edge_ids() {
        if !matches!(brep.edge(e)?.curve, Curve::Line(_)) {
            return Err(BrepError::unsupported(format!("{what} has an edge that is not straight")));
        }
    }
    let report = brep.validate(tol);
    if !report.is_valid() {
        return Err(BrepError::invalid(format!("{what} is not a valid solid:\n{report}")));
    }
    for f in brep.face_ids() {
        let face = brep.face(f)?;
        let Surface::Plane(plane) = &face.surface else { continue };
        let mut loops = Vec::new();
        for l in brep.face_loops(f)? {
            let mut ring = Vec::new();
            for &c in &brep.loop_(l)?.coedges {
                ring.push(pool.add(brep.vertex(brep.coedge_start(c)?)?.point));
            }
            let collapsed = ring.iter().enumerate().any(|(i, &p)| p == ring[(i + 1) % ring.len()]);
            if collapsed || ring.len() < 3 {
                return Err(BrepError::unsupported(format!("{what} has an edge about as short as the tolerance")));
            }
            loops.push(ring);
        }
        let b = Bounds::of(loops.iter().flatten().map(|&i| pool.at(i)));
        out.push(RawFace { operand, plane: *plane, same_sense: face.same_sense, loops, size: b.hi.distance(b.lo) });
    }
    Ok(())
}
