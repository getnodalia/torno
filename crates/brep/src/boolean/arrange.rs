// SPDX-License-Identifier: MIT OR Apache-2.0
//! The planar arrangements: where the operands meet, the cells they cut each plane into, and the
//! cells that bound the result.

use super::BooleanOp;
use super::planar::{Bounds, Polygon, Scene};
use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec2};
use crate::robust::{Sign, orient2d};
use std::collections::{BTreeMap, BTreeSet};

/// What lies in one plane.
#[derive(Debug, Clone, Default)]
pub(super) struct Layout {
    /// The segments that cut the plane, as pool points with the lower number first.
    segments: BTreeSet<(usize, usize)>,
    /// The pool points on the faces in the plane, those no segment ends at included.
    points: BTreeSet<usize>,
}

/// A face of the result: one connected region of one plane.
#[derive(Debug)]
pub(super) struct Region {
    pub polygon: Polygon,
    /// For each side of each loop of the polygon, the number of the use it comes from.
    pub uses: Vec<Vec<usize>>,
    /// A point well inside the face.
    pub probe: Point3,
}

/// Add every crossing of the two operands to the pool and return what lies in each plane.
pub(super) fn intersect(scene: &mut Scene) -> Result<Vec<Layout>> {
    add_crossings(scene)?;
    let tol = scene.tol;
    // The pool points on each face, its boundary included.
    let mut on_face: [Vec<Vec<usize>>; 2] = [Vec::new(), Vec::new()];
    for (list, operand) in on_face.iter_mut().zip(&scene.operands) {
        for f in &operand.faces {
            let record = &scene.planes[f.plane];
            let mut on = Vec::new();
            for i in 0..scene.pool.len() {
                let p = scene.pool.at(i);
                if f.bounds.near_point(p, tol) && record.height(p).abs() <= tol && f.touches(record.flat(p), tol)? {
                    on.push(i);
                }
            }
            list.push(on);
        }
    }
    let mut layouts: Vec<Layout> = vec![Layout::default(); scene.planes.len()];
    for (list, operand) in on_face.iter().zip(&scene.operands) {
        for (on, f) in list.iter().zip(&operand.faces) {
            layouts[f.plane].points.extend(on);
        }
    }
    // Every edge in every plane it lies in: the boundaries of the faces there, and edges that touch them.
    let everything: BTreeSet<usize> = (0..scene.pool.len()).collect();
    for &(a, b) in scene.operands.iter().flat_map(|o| &o.edges) {
        for (p, q) in pieces(scene, &everything, a, b) {
            for layout in &mut layouts {
                if layout.points.contains(&p) && layout.points.contains(&q) {
                    layout.segments.insert((p, q));
                }
            }
        }
    }
    let [a, b] = &scene.operands;
    for (fa, on_a) in a.faces.iter().zip(&on_face[0]) {
        for (fb, on_b) in b.faces.iter().zip(&on_face[1]) {
            if fa.plane == fb.plane || !fa.bounds.near(&fb.bounds, tol) {
                continue;
            }
            for (p, q) in common_segments(scene, fa, on_a, fb, on_b)? {
                for plane in [fa.plane, fb.plane] {
                    let cut = pieces(scene, &layouts[plane].points, p, q);
                    layouts[plane].segments.extend(cut);
                }
            }
        }
    }
    Ok(layouts)
}

/// Add the points where edges of one operand cross faces of the other, and where any two edges meet.
fn add_crossings(scene: &mut Scene) -> Result<()> {
    let tol = scene.tol;
    let mut found = Vec::new();
    let segment = |&(i, j): &(usize, usize)| {
        let (p, q) = (scene.pool.at(i), scene.pool.at(j));
        (p, q, Bounds::of([p, q].into_iter()))
    };
    for (one, other) in [(0, 1), (1, 0)] {
        for edge in &scene.operands[one].edges {
            let (p, q, bounds) = segment(edge);
            for f in &scene.operands[other].faces {
                if !f.bounds.near(&bounds, tol) {
                    continue;
                }
                let record = &scene.planes[f.plane];
                let (hp, hq) = (record.height(p), record.height(q));
                if !((hp > tol && hq < -tol) || (hp < -tol && hq > tol)) {
                    continue; // an end on the plane is in the pool already
                }
                let x = p + (q - p) * (hp / (hp - hq));
                if f.touches(record.flat(x), tol)? {
                    found.push(x);
                }
            }
        }
    }
    // Edges of one operand can meet too, where it touches itself.
    let edges: Vec<_> = scene.operands.iter().flat_map(|o| &o.edges).map(|e| (*e, segment(e))).collect();
    for (k, &((i, j), (p, q, bounds))) in edges.iter().enumerate() {
        for &((m, n), (r, s, other)) in &edges[k + 1..] {
            if i != m
                && i != n
                && j != m
                && j != n
                && bounds.near(&other, tol)
                && let Some(x) = edge_crossing(p, q, r, s, tol)
            {
                found.push(x);
            }
        }
    }
    for x in found {
        scene.pool.add(x);
    }
    Ok(())
}

/// Where the segments `pq` and `rs` meet within the tolerance, unless they are parallel (then the ends say it all).
fn edge_crossing(p: Point3, q: Point3, r: Point3, s: Point3, tol: f64) -> Option<Point3> {
    let (d, e, w) = (q - p, s - r, p - r);
    let (dd, ee, de) = (d.dot(d), e.dot(e), d.dot(e));
    let det = dd * ee - de * de;
    if !(det > 1.0e-16 * dd * ee) {
        return None;
    }
    let (dw, ew) = (d.dot(w), e.dot(w));
    let t = (de * ew - ee * dw) / det;
    let u = (dd * ew - de * dw) / det;
    let (slack_t, slack_u) = (tol / dd.sqrt(), tol / ee.sqrt());
    if t < -slack_t || t > 1.0 + slack_t || u < -slack_u || u > 1.0 + slack_u {
        return None;
    }
    let (x, y) = (p + d * t.clamp(0.0, 1.0), r + e * u.clamp(0.0, 1.0));
    (x.distance(y) <= tol).then_some(x)
}

/// The segments that two faces in different planes have in common.
fn common_segments(scene: &Scene, fa: &Polygon, on_a: &[usize], fb: &Polygon, on_b: &[usize]) -> Result<Vec<(usize, usize)>> {
    let common: Vec<usize> = on_a.iter().copied().filter(|i| on_b.binary_search(i).is_ok()).collect();
    if common.len() < 2 {
        return Ok(Vec::new());
    }
    let (ra, rb) = (&scene.planes[fa.plane], &scene.planes[fb.plane]);
    let Some(d) = ra.normal().cross(rb.normal()).normalized() else {
        return Err(BrepError::unsupported("two faces that are nearly, but not exactly, in one plane"));
    };
    let mut order: Vec<(f64, usize)> = common.iter().map(|&i| (scene.pool.at(i).dot(d), i)).collect();
    order.sort_by(|x, y| x.0.total_cmp(&y.0));
    let origin = scene.pool.at(order[0].1);
    if common.iter().any(|&i| (scene.pool.at(i) - origin).cross(d).norm() > 10.0 * scene.tol) {
        return Err(BrepError::unsupported("two faces that are nearly, but not exactly, in one plane"));
    }
    let mut out = Vec::new();
    for w in order.windows(2) {
        let (p, q) = (w[0].1, w[1].1);
        let mid = scene.pool.at(p).lerp(scene.pool.at(q), 0.5);
        if fa.touches(ra.flat(mid), scene.tol)? && fb.touches(rb.flat(mid), scene.tol)? {
            out.push((p, q));
        }
    }
    Ok(out)
}

/// The segment `ab` cut at every point of `points` that lies on it, each piece with the lower number first.
fn pieces(scene: &Scene, points: &BTreeSet<usize>, a: usize, b: usize) -> Vec<(usize, usize)> {
    let (pa, pb) = (scene.pool.at(a), scene.pool.at(b));
    let ab = pb - pa;
    let len2 = ab.dot(ab);
    let bounds = Bounds::of([pa, pb].into_iter());
    let mut stops = vec![(0.0, a), (1.0, b)];
    for &i in points {
        let p = scene.pool.at(i);
        if i == a || i == b || !bounds.near_point(p, scene.tol) {
            continue;
        }
        let t = (p - pa).dot(ab) / len2;
        if t > 0.0 && t < 1.0 && p.distance(pa + ab * t) <= scene.tol {
            stops.push((t, i));
        }
    }
    stops.sort_by(|x, y| x.0.total_cmp(&y.0));
    stops.windows(2).map(|w| (w[0].1.min(w[1].1), w[0].1.max(w[1].1))).collect()
}

/// The faces of the result, plane by plane, and for every use of a segment by a face the use it
/// is paired with ([`Region::uses`] numbers them).
pub(super) fn select(scene: &Scene, layouts: &[Layout], op: BooleanOp) -> Result<(Vec<Region>, Vec<usize>)> {
    let mut planes = Vec::new();
    let mut uses: Vec<Option<Use>> = Vec::new();
    for (plane, layout) in layouts.iter().enumerate() {
        let arrangement = Arrangement::new(scene, plane, layout, op)?;
        let first = uses.len();
        for h in 0..arrangement.from.len() {
            uses.push(arrangement.up[h].map(|up| {
                let (from, to) = (arrangement.from[h], arrangement.from[h ^ 1]);
                Use { from: if up { from } else { to }, to: if up { to } else { from }, plane, up }
            }));
        }
        planes.push((first, arrangement));
    }
    let mut mates = pair_uses(scene, &uses)?;
    let mut out = Vec::new();
    for (first, arrangement) in planes {
        arrangement.regions(first, &mut mates, &mut out)?;
    }
    Ok((out, mates))
}

/// A segment used by a cell that bounds the result, with the cell on its left seen from outside.
#[derive(Debug, Clone, Copy)]
struct Use {
    from: usize,
    to: usize,
    plane: usize,
    up: bool,
}

/// Pair the uses of every segment. Where more than two cells meet, the two that bound the same
/// wedge of material are a pair, so material that only touches along the segment stays apart.
fn pair_uses(scene: &Scene, uses: &[Option<Use>]) -> Result<Vec<usize>> {
    let open = || BrepError::topology("the faces of the result do not close at an edge");
    let mut at: BTreeMap<(usize, usize), Vec<(usize, Use)>> = BTreeMap::new();
    for (i, u) in uses.iter().enumerate() {
        if let Some(u) = u {
            at.entry((u.from.min(u.to), u.from.max(u.to))).or_default().push((i, *u));
        }
    }
    let mut mates: Vec<usize> = (0..uses.len()).collect();
    for ((p, q), list) in at {
        let forward = |u: &Use| u.from == p;
        let mut fan: Vec<(f64, usize, bool)> = Vec::with_capacity(list.len());
        if list.len() == 2 {
            fan.extend(list.iter().map(|(i, u)| (0.0, *i, forward(u))));
            fan.sort_by_key(|f| f.2);
        } else {
            let axis = (scene.pool.at(q) - scene.pool.at(p)).normalized().ok_or_else(open)?;
            // The direction from the segment into each cell.
            let into = |u: &Use| {
                let normal = scene.planes[u.plane].normal() * if u.up { 1.0 } else { -1.0 };
                normal.cross(if forward(u) { axis } else { -axis })
            };
            let x = into(&list[0].1);
            let y = axis.cross(x);
            fan.extend(list.iter().map(|(i, u)| (into(u).dot(y).atan2(into(u).dot(x)), *i, forward(u))));
            fan.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        // Turning counter-clockwise about the segment, material starts at a backward use and ends at a forward one.
        for (k, &(_, i, starts_forward)) in fan.iter().enumerate() {
            let (_, j, ends_forward) = fan[(k + 1) % fan.len()];
            if starts_forward == ends_forward {
                return Err(open());
            }
            if ends_forward {
                (mates[i], mates[j]) = (j, i);
            }
        }
    }
    Ok(mates)
}

/// A disjoint-set forest.
#[derive(Debug)]
pub(super) struct Sets(Vec<usize>);

impl Sets {
    pub fn new(n: usize) -> Sets {
        Sets((0..n).collect())
    }
    pub fn find(&mut self, x: usize) -> usize {
        let mut root = x;
        while self.0[root] != root {
            root = self.0[root];
        }
        let mut at = x;
        while self.0[at] != root {
            at = std::mem::replace(&mut self.0[at], root);
        }
        root
    }
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// The subdivision of one plane by segments that meet only at their ends.
///
/// Half-edge `2k` runs along segment `k` from its first to its second point, `2k + 1` back.
struct Arrangement<'a> {
    scene: &'a Scene,
    plane: usize,
    /// The point each half-edge starts at.
    from: Vec<usize>,
    /// The half-edge that follows in the boundary of the cell on the left.
    next: Vec<usize>,
    /// Turning clockwise about the start point, the next half-edge that starts there.
    clockwise: Vec<usize>,
    /// The boundary cycle each half-edge is in.
    cycle: Vec<usize>,
    /// Cycles bounding the same cell; the last element is the unbounded cell.
    cells: Sets,
    /// For each cycle's cell, the best interior point found and how good it is.
    probes: Vec<Option<(f64, Vec2)>>,
    /// Whether the cell on the left of each half-edge bounds the result, and if so whether its
    /// outward normal is the plane's.
    up: Vec<Option<bool>>,
}

impl<'a> Arrangement<'a> {
    fn new(scene: &'a Scene, plane: usize, layout: &Layout, op: BooleanOp) -> Result<Arrangement<'a>> {
        let record = &scene.planes[plane];
        let at = |i: usize| record.flat(scene.pool.at(i));
        let from: Vec<usize> = layout.segments.iter().flat_map(|&(p, q)| [p, q]).collect();
        let n = from.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&h| from[h]);
        let mut clockwise = vec![0; n];
        for fan in order.chunk_by(|&g, &h| from[g] == from[h]) {
            let around = sort_around(at(from[fan[0]]), fan.iter().map(|&h| (h, at(from[h ^ 1]))).collect())?;
            for (i, &h) in around.iter().enumerate() {
                clockwise[around[(i + 1) % around.len()]] = h;
            }
        }
        let next: Vec<usize> = (0..n).map(|h| clockwise[h ^ 1]).collect();
        let mut cycle = vec![usize::MAX; n];
        let mut cycles = 0;
        for start in 0..n {
            if cycle[start] != usize::MAX {
                continue;
            }
            let mut h = start;
            while cycle[h] == usize::MAX {
                cycle[h] = cycles;
                h = next[h];
            }
            cycles += 1;
        }
        let (cells, probes) = (Sets::new(cycles + 1), vec![None; cycles + 1]);
        let mut out = Arrangement { scene, plane, from, next, clockwise, cycle, cells, probes, up: Vec::new() };
        out.scan(cycles, &layout.points);
        out.classify(op)?;
        Ok(out)
    }

    /// Sweep scan lines through every strip between point heights. Two segments next to each
    /// other on a scan line bound the same cell, which joins the holes of a cell to its outer
    /// boundary, and the middle between them is inside it. The strips end at the lone points too,
    /// so the middle is never where a corner of a solid touches the plane.
    fn scan(&mut self, outside: usize, points: &BTreeSet<usize>) {
        let record = &self.scene.planes[self.plane];
        let ends: Vec<Vec2> = self.from.iter().map(|&i| record.flat(self.scene.pool.at(i))).collect();
        let mut heights: Vec<f64> = points.iter().map(|&i| record.flat(self.scene.pool.at(i)).y).collect();
        heights.sort_by(f64::total_cmp);
        heights.dedup();
        for w in heights.windows(2) {
            // In a strip this thin the order of the crossings could be rounding noise.
            if w[1] - w[0] < 0.5 * self.scene.tol {
                continue;
            }
            let y = 0.5 * (w[0] + w[1]);
            // Where the scan line crosses, and the half-edge there that has its left on the right of the line.
            let mut hits: Vec<(f64, usize)> = Vec::new();
            for (k, &[p, q]) in ends.as_chunks::<2>().0.iter().enumerate() {
                if (p.y < y) != (q.y < y) {
                    let x = p.x + (q.x - p.x) * ((y - p.y) / (q.y - p.y));
                    hits.push((x, if q.y < p.y { 2 * k } else { 2 * k + 1 }));
                }
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let (Some(first), Some(last)) = (hits.first(), hits.last()) {
                self.cells.join(self.cycle[first.1 ^ 1], outside);
                self.cells.join(self.cycle[last.1], outside);
            }
            for pair in hits.windows(2) {
                let ((x0, down), (x1, h)) = (pair[0], pair[1]);
                let cell = self.cycle[down];
                self.cells.join(cell, self.cycle[h ^ 1]);
                let score = (x1 - x0).min(w[1] - w[0]);
                if self.probes[cell].is_none_or(|(s, _)| score > s) {
                    self.probes[cell] = Some((score, Vec2::new(0.5 * (x0 + x1), y)));
                }
            }
        }
        for c in 0..self.probes.len() {
            let (root, probe) = (self.cells.find(c), self.probes[c]);
            if let Some((s, _)) = probe
                && self.probes[root].is_none_or(|(t, _)| s > t)
            {
                self.probes[root] = probe;
            }
        }
    }

    /// Whether operand `k` has material just above and just below a point of the plane.
    fn sides(&self, k: usize, q: Vec2) -> Result<Option<(bool, bool)>> {
        let mut hit = None;
        for f in self.scene.operands[k].faces.iter().filter(|f| f.plane == self.plane) {
            if f.contains(q)? {
                let (above, below) = hit.unwrap_or((false, false));
                hit = Some((above || !f.up, below || f.up));
            }
        }
        Ok(hit)
    }

    /// What the cell around `q` is in the result: no boundary, or a face with its outward normal up or down.
    fn face_at(&self, q: Vec2, op: BooleanOp) -> Result<Option<bool>> {
        let mut sides = [self.sides(0, q)?, self.sides(1, q)?];
        if sides == [None, None] {
            return Ok(None);
        }
        for (k, side) in sides.iter_mut().enumerate() {
            if side.is_none() {
                let faces: Vec<&Polygon> = self.scene.operands[k].faces.iter().collect();
                let inside = self.scene.inside(self.scene.planes[self.plane].lift(q), &faces)?;
                *side = Some((inside, inside));
            }
        }
        let [Some((above_a, below_a)), Some((above_b, below_b))] = sides else { return Ok(None) };
        let (above, below) = (op.keeps(above_a, above_b), op.keeps(below_a, below_b));
        Ok((above != below).then_some(below))
    }

    fn classify(&mut self, op: BooleanOp) -> Result<()> {
        let outside = self.cells.find(self.probes.len() - 1);
        let mut known: BTreeMap<usize, Option<Option<bool>>> = BTreeMap::new();
        for h in 0..self.from.len() {
            let cell = self.cells.find(self.cycle[h]);
            if let std::collections::btree_map::Entry::Vacant(slot) = known.entry(cell) {
                slot.insert(match self.probes[cell] {
                    _ if cell == outside => Some(None),
                    Some((_, q)) => Some(self.face_at(q, op)?),
                    None => None,
                });
            }
        }
        for h in 0..self.from.len() {
            let (left, right) = (self.cells.find(self.cycle[h]), self.cells.find(self.cycle[h ^ 1]));
            self.up.push(match known.get(&left).copied().flatten() {
                Some(up) => up,
                None if left == right => None, // a loose segment level with the scan lines
                None => return Err(BrepError::unsupported("the solids leave a sliver thinner than the tolerance")),
            });
        }
        Ok(())
    }

    /// The faces of the result in this plane, whose half-edges are the uses from `first` on.
    ///
    /// Cells whose uses of a segment are paired with each other are one face. Where the segment
    /// is a pinch instead (the material on the inner side is cut to nothing there), the two cells
    /// are different faces, unless they are joined around the end of the segment: then the pinch
    /// only touches the face and the pairing is changed to say so.
    fn regions(mut self, first: usize, mates: &mut [usize], out: &mut Vec<Region>) -> Result<()> {
        let n = self.from.len();
        let cell: Vec<usize> = (0..n).map(|h| self.cells.find(self.cycle[h])).collect();
        let mut merged = Sets::new(self.probes.len());
        for h in 0..n {
            if self.up[h].is_some() && mates[first + h] == first + (h ^ 1) {
                merged.join(cell[h], cell[h ^ 1]);
            }
        }
        for h in (0..n).step_by(2) {
            let (g, k) = (first + h, first + h + 1);
            if self.up[h].is_some() && self.up[h] == self.up[h + 1] && mates[g] != k && merged.find(cell[h]) == merged.find(cell[h + 1]) {
                let (a, b) = (mates[g], mates[k]);
                (mates[a], mates[b]) = (b, a);
                (mates[g], mates[k]) = (k, g);
            }
        }
        let kept: Vec<bool> = (0..n).map(|h| self.up[h].is_some() && mates[first + h] != first + (h ^ 1)).collect();
        // Walk the boundary of each merged region.
        let mut found: BTreeMap<usize, (bool, Vec<Vec<usize>>)> = BTreeMap::new();
        let mut done = vec![false; n];
        for start in (0..n).filter(|&h| kept[h]) {
            let Some(up) = self.up[start] else { continue };
            let mut ring = Vec::new();
            let mut h = start;
            while !done[h] {
                done[h] = true;
                ring.push(h);
                h = self.next[h];
                let mut turns = 0;
                while !kept[h] {
                    h = self.clockwise[h];
                    turns += 1;
                    if turns > n {
                        return Err(BrepError::topology("the boundary of a face does not close"));
                    }
                }
                if self.up[h] != Some(up) {
                    return Err(BrepError::topology("the boundary of a face runs into another"));
                }
            }
            if !ring.is_empty() {
                found.entry(merged.find(cell[start])).or_insert_with(|| (up, Vec::new())).1.push(ring);
            }
        }
        let record = &self.scene.planes[self.plane];
        for (region, (up, rings)) in found {
            let area = |ring: &Vec<usize>| {
                let flat: Vec<Vec2> = ring.iter().map(|&h| record.flat(self.scene.pool.at(self.from[h]))).collect();
                crate::uv::polygon_area(&flat)
            };
            let (mut rings, holes): (Vec<_>, Vec<_>) = rings.into_iter().partition(|r| area(r) > 0.0);
            if rings.len() != 1 {
                return Err(BrepError::topology("a face of the result has no single outer boundary"));
            }
            rings.extend(holes);
            // Seen from outside, a face that looks down runs the other way.
            let mut loops = Vec::new();
            for ring in &mut rings {
                if up {
                    loops.push(ring.iter().map(|&h| self.from[h]).collect());
                } else {
                    ring.reverse();
                    loops.push(ring.iter().map(|&h| self.from[h ^ 1]).collect());
                }
                for h in ring {
                    *h += first;
                }
            }
            // The best interior point of the cells that were merged.
            let mut probe: Option<(f64, Vec2)> = None;
            for c in 0..self.probes.len() {
                if merged.find(c) == region
                    && let Some((s, q)) = self.probes[c]
                    && probe.is_none_or(|(t, _)| s > t)
                {
                    probe = Some((s, q));
                }
            }
            let (_, q) = probe.ok_or_else(|| BrepError::topology("a face of the result has no interior point"))?;
            out.push(Region { polygon: Polygon::new(self.plane, up, loops, record, &self.scene.pool), uses: rings, probe: record.lift(q) });
        }
        Ok(())
    }
}

/// `fan` (names and points around `centre`) in counter-clockwise order, compared exactly.
fn sort_around(centre: Vec2, mut fan: Vec<(usize, Vec2)>) -> Result<Vec<usize>> {
    let upper = |p: Vec2| (p.y, p.x) > (centre.y, centre.x);
    let mut failed = None;
    fan.sort_by(|&(_, p), &(_, q)| {
        upper(q).cmp(&upper(p)).then_with(|| match orient2d(centre.to_array(), p.to_array(), q.to_array()) {
            Ok(Sign::Positive) => std::cmp::Ordering::Less,
            Ok(Sign::Negative) => std::cmp::Ordering::Greater,
            Ok(_) => std::cmp::Ordering::Equal,
            Err(e) => {
                failed = Some(e);
                std::cmp::Ordering::Equal
            }
        })
    });
    match failed {
        Some(e) => Err(e),
        None => Ok(fan.into_iter().map(|(h, _)| h).collect()),
    }
}
