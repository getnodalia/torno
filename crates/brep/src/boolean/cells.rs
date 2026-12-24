// SPDX-License-Identifier: MIT OR Apache-2.0
//! The cells into which the arcs cut each surface, and the ones that bound the result.

use super::BooleanOp;
use super::arcs::{Arc, Arcs};
use super::index::Tree;
use super::record::{Path, Record};
use super::scene::{Bounds, Scene};
use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec3};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

/// Curves that leave a point in one direction part by their curvature. They are told apart at this fraction
/// of the length over which two such curves can stay within the tolerance of each other.
const REACH: f64 = 0.3;
/// Curves that leave a point within this angle of each other, curvature included, cannot be ordered.
const SAME_WAY: f64 = 1.0e-13;
/// How far beside a path, as an angle, the cell is looked for in which it leaves or reaches a point.
const ASIDE: f64 = 1.0e-5;
/// Middles of arcs tried in search of the roomiest point of a cell.
const PROBES: usize = 12;

/// A face of the result: one connected region of one surface.
#[derive(Debug)]
pub(super) struct Region {
    pub record: usize,
    /// The outward normal is the surface's natural normal.
    pub up: bool,
    /// The sides of every boundary, as numbers of uses, with the region on the left seen against the natural
    /// normal. None at all for a whole sphere.
    pub rings: Vec<Vec<usize>>,
    /// A point well inside the face.
    pub probe: Point3,
}

/// What the numbers of uses mean, and which uses are each other's neighbours.
#[derive(Debug, Default)]
pub(super) struct Uses {
    /// The arc of each pair of uses: use `2k` runs along it, `2k + 1` back.
    pub arcs: Vec<usize>,
    pub mates: Vec<usize>,
}

/// The faces of the result, surface by surface.
pub(super) fn select(scene: &Scene, arcs: &Arcs, layouts: &super::arcs::Layouts, op: BooleanOp) -> Result<(Vec<Region>, Uses)> {
    let mut all = Vec::new();
    let mut uses = Uses::default();
    // For every arc, the half-edges along it whose left cell bounds the result.
    let mut around: Vec<Vec<Half>> = vec![Vec::new(); arcs.list.len()];
    let points = scene.pool.tree();
    for (record, layout) in layouts.iter().enumerate() {
        let ids: Vec<usize> = layout.iter().copied().collect();
        let first = 2 * uses.arcs.len();
        let cells = Cells::new(scene, &points, record, ids.iter().map(|&i| &arcs.list[i]).collect(), op)?;
        for (h, up) in cells.up.iter().enumerate() {
            if let Some(up) = *up {
                around[ids[h / 2]].push(Half { number: first + h, record, up });
            }
        }
        uses.arcs.extend(ids);
        all.push((first, cells));
    }
    uses.mates = (0..2 * uses.arcs.len()).collect();
    for (arc, list) in arcs.list.iter().zip(&around) {
        pair(scene, arc, list, &mut uses.mates)?;
    }
    let mut out = Vec::new();
    for (first, cells) in all {
        cells.regions(first, &mut uses.mates, &mut out)?;
    }
    Ok((out, uses))
}

/// A half-edge with a cell that bounds the result on its left.
#[derive(Debug, Clone, Copy)]
struct Half {
    number: usize,
    record: usize,
    up: bool,
}

impl Half {
    /// Whether the half-edge runs along its arc.
    fn along(self) -> bool {
        self.number.is_multiple_of(2)
    }
    /// Whether the boundary of the face, seen from outside, runs along the arc.
    fn forward(self) -> bool {
        self.along() == self.up
    }
}

/// How far each of several curves or surfaces that bend by `curvatures` turns over the length on which they are
/// compared, counted from the one that bends least: only the differences part them.
fn turns(tol: f64, curvatures: &[f64]) -> Vec<f64> {
    let (lo, hi) = curvatures.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
    let reach = if hi > lo { REACH * (2.0 * tol / (hi - lo)).sqrt() } else { 0.0 };
    curvatures.iter().map(|k| 0.5 * (k - lo) * reach).collect()
}

/// The angle in `(−π, π]`.
fn wrapped(a: f64) -> f64 {
    let a = a.rem_euclid(TAU);
    if a > PI { a - TAU } else { a }
}

/// Pair the uses of an arc. Where more than two cells meet, the two that bound the same wedge of
/// material are a pair, so material that only touches along the arc stays apart.
fn pair(scene: &Scene, arc: &Arc, list: &[Half], mates: &mut [usize]) -> Result<()> {
    let open = || BrepError::topology("the faces of the result do not close at an edge");
    if list.is_empty() {
        return Ok(());
    }
    let mut fan: Vec<(f64, Half)> = Vec::with_capacity(list.len());
    if list.len() == 2 {
        fan.extend(list.iter().map(|&h| (0.0, h)));
    } else {
        let t = arc.span.at(0.5);
        let (axis, at) = (arc.span.bend(t).0, arc.span.point(t));
        // The direction from the arc into each cell, and how fast the surface turns about the arc from there.
        let into: Vec<(Vec3, f64)> = list
            .iter()
            .map(|h| {
                let on = &scene.records[h.record];
                let n = on.normal(at);
                let d = n.cross(if h.along() { axis } else { -axis });
                (d, on.curvature(at, d) * n.dot(axis.cross(d)))
            })
            .collect();
        let turns = turns(scene.tol, &into.iter().map(|x| x.1).collect::<Vec<_>>());
        let x = into[0].0;
        let y = axis.cross(x);
        fan.extend(into.iter().zip(turns).zip(list).map(|((&(d, _), turn), &h)| (wrapped(d.dot(y).atan2(d.dot(x)) + turn), h)));
        fan.sort_by(|a, b| a.0.total_cmp(&b.0));
        if fan.windows(2).any(|w| w[1].0 - w[0].0 < SAME_WAY) {
            return Err(BrepError::unsupported("two faces that leave an edge along one another"));
        }
    }
    // Turning counter-clockwise about the arc, material starts at a backward use and ends at a forward one.
    for (k, &(_, h)) in fan.iter().enumerate() {
        let next = fan[(k + 1) % fan.len()].1;
        if h.forward() == next.forward() {
            return Err(open());
        }
        if next.forward() {
            (mates[h.number], mates[next.number]) = (next.number, h.number);
        }
    }
    Ok(())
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

/// The subdivision of one surface by arcs that meet only at their ends.
///
/// Half-edge `2k` runs along arc `k`, `2k + 1` back.
struct Cells<'a> {
    scene: &'a Scene,
    /// The points of the scene.
    points: &'a Tree,
    on: &'a Record,
    record: usize,
    arcs: Vec<&'a Arc>,
    tree: Tree,
    /// The half-edge that follows in the boundary of the cell on the left.
    next: Vec<usize>,
    /// Turning clockwise about the start point, the next half-edge that starts there.
    clockwise: Vec<usize>,
    /// The half-edges that start at each point, counter-clockwise, with their directions.
    fans: BTreeMap<usize, Fan>,
    /// The boundary cycle each half-edge is in.
    cycle: Vec<usize>,
    /// Cycles bounding the same cell; the last element is what lies above everything.
    cells: Sets,
    /// For each cell, the best interior point found and how good it is.
    probes: BTreeMap<usize, (f64, Point3)>,
    /// Whether the cell on the left of each half-edge bounds the result, and if so whether its
    /// outward normal is the surface's.
    up: Vec<Option<bool>>,
}

/// The half-edges that start at a point.
struct Fan {
    x: Vec3,
    y: Vec3,
    order: Vec<(f64, usize)>,
}

impl Fan {
    /// The half-edge that has the direction `d` in the cell on its left.
    fn sector(&self, d: Vec3) -> usize {
        let a = d.dot(self.y).atan2(d.dot(self.x));
        let before = self.order.iter().rev().find(|o| o.0 <= a);
        before.or(self.order.last()).map_or(0, |o| o.1)
    }
}

/// Where a path first meets an arc.
struct Hit {
    ahead: f64,
    /// The half-edge whose left cell the path arrives through.
    from: usize,
}

impl<'a> Cells<'a> {
    fn new(scene: &'a Scene, points: &'a Tree, record: usize, arcs: Vec<&'a Arc>, op: BooleanOp) -> Result<Cells<'a>> {
        let on = &scene.records[record];
        let n = 2 * arcs.len();
        let mut leaving: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for h in 0..n {
            leaving.entry(start_of(&arcs, h)).or_default().push(h);
        }
        let mut clockwise = vec![0; n];
        let mut fans = BTreeMap::new();
        for (p, list) in leaving {
            let fan = sort_around(scene, on, p, &arcs, &list)?;
            for (i, &(_, h)) in fan.order.iter().enumerate() {
                clockwise[fan.order[(i + 1) % fan.order.len()].1] = h;
            }
            fans.insert(p, fan);
        }
        let next: Vec<usize> = (0..n).map(|h| clockwise[h ^ 1]).collect();
        let mut cycle = vec![usize::MAX; n];
        let mut cycles = 0;
        for start in 0..n {
            let mut h = start;
            while cycle[h] == usize::MAX {
                cycle[h] = cycles;
                h = next[h];
            }
            cycles += usize::from(cycle[start] == cycles);
        }
        let cells = Sets::new(cycles + 1);
        let tree = Tree::new(arcs.iter().map(|a| a.span.bounds()).collect());
        let mut out = Cells { scene, points, on, record, arcs, tree, next, clockwise, fans, cycle, cells, probes: BTreeMap::new(), up: Vec::new() };
        out.link(cycles)?;
        out.probe();
        out.classify(op, cycles)?;
        Ok(out)
    }

    fn at(&self, i: usize) -> Point3 {
        self.scene.pool.at(i)
    }

    /// The first arc that `path` meets, leaving out those that `skip` names. `own` is the arc the path starts
    /// from the middle of.
    fn first_hit(&self, path: &Path, own: Option<usize>, skip: &dyn Fn(usize) -> bool) -> Option<Hit> {
        let (o, m) = path.plane();
        // A path can run straight along arcs and through the points where they end. All such points count as on the side
        // of the path that `m` looks to, which is as if the path ran a little to the other side.
        let off = |i: usize| Some((self.at(i) - o).dot(m)).filter(|g| g.abs() > 0.01 * self.scene.tol).unwrap_or(0.0);
        let mut best: Option<(f64, usize, f64)> = None;
        for k in self.tree.across(o, m, self.scene.tol).into_iter().filter(|&k| !skip(k)) {
            let arc = self.arcs[k];
            let (g0, g1) = (off(arc.from), off(arc.to));
            let mut ts = arc.span.crossings(o, m, g0, g1);
            if own == Some(k) {
                // The path starts here: that is not a meeting.
                let middle = arc.span.at(0.5);
                let nearest = (0..ts.len()).min_by(|&i, &j| (ts[i] - middle).abs().total_cmp(&(ts[j] - middle).abs()));
                if let Some(i) = nearest.filter(|&i| (ts[i] - middle).abs() < 0.25 * (arc.span.t1 - arc.span.t0)) {
                    ts.remove(i);
                }
            }
            for t in ts {
                if let Some(d) = path.ahead(arc.span.point(t)).filter(|&d| d > 0.0 && d <= path.limit())
                    && best.is_none_or(|b| d < b.0)
                {
                    best = Some((d, k, t));
                }
            }
        }
        let (ahead, k, t) = best?;
        let arc = self.arcs[k];
        let q = arc.span.point(t);
        let travel = path.direction(q);
        // Next to a point where arcs meet the path is in one of the sectors there; which one is
        // decided about the point and not by the order of crossings that are almost in one place.
        for end in [arc.from, arc.to] {
            if self.at(end).distance(q) <= 4.0 * self.scene.tol
                && let Some(fan) = self.fans.get(&end)
            {
                return Some(Hit { ahead, from: fan.sector(-travel - m * ASIDE) });
            }
        }
        let left = self.on.normal(q).cross(arc.span.bend(t).0);
        Some(Hit { ahead, from: 2 * k + usize::from(left.dot(travel) > 0.0) })
    }

    /// Join the boundary cycles of each cell: straight above the topmost point of each connected
    /// set of arcs is another set of them, or nothing.
    fn link(&mut self, above: usize) -> Result<()> {
        let up = self.on.up();
        let mut parts = Sets::new(self.arcs.len());
        let mut at: BTreeMap<usize, usize> = BTreeMap::new();
        for (k, a) in self.arcs.iter().enumerate() {
            for end in [a.from, a.to] {
                parts.join(k, *at.entry(end).or_insert(k));
            }
        }
        let mut tops: BTreeMap<usize, (f64, usize, f64)> = BTreeMap::new();
        for (k, a) in self.arcs.iter().enumerate() {
            let (h, t) = a.span.highest(up);
            let top = tops.entry(parts.find(k)).or_insert((h, k, t));
            if h > top.0 {
                *top = (h, k, t);
            }
        }
        let part: Vec<usize> = (0..self.arcs.len()).map(|k| parts.find(k)).collect();
        for (&name, &(_, k, t)) in &tops {
            let arc = self.arcs[k];
            let mut p = arc.span.point(t);
            let mut own = None;
            for end in [arc.from, arc.to] {
                if self.at(end).distance(p) <= 4.0 * self.scene.tol {
                    p = self.at(end);
                    own = self.fans.get(&end);
                }
            }
            let path = self.on.path_up(p);
            let travel = path.direction(p);
            let here = match own {
                Some(fan) => fan.sector(travel - path.plane().1 * ASIDE),
                None => 2 * k + usize::from(self.on.normal(p).cross(arc.span.bend(t).0).dot(travel) < 0.0),
            };
            let there = self.first_hit(&path, None, &|j| part[j] == name).map_or(above, |hit| self.cycle[hit.from]);
            self.cells.join(self.cycle[here], there);
        }
        Ok(())
    }

    /// Find a roomy point of every cell: half-way from the middle of a side to what lies opposite.
    fn probe(&mut self) {
        let mut sides: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for h in 0..2 * self.arcs.len() {
            sides.entry(self.cells.find(self.cycle[h])).or_default().push(h);
        }
        for (cell, mut list) in sides {
            // The longest sides first.
            let length = |h: usize| {
                let s = &self.arcs[h / 2].span;
                s.point(s.t0).distance(s.middle()) + s.middle().distance(s.point(s.t1))
            };
            list.sort_by(|&a, &b| length(b).total_cmp(&length(a)));
            let mut best: Option<(f64, Point3)> = None;
            for (tried, h) in list.into_iter().enumerate() {
                if tried >= PROBES && best.is_some_and(|b| b.0 > 10.0 * self.scene.tol) {
                    break;
                }
                let span = &self.arcs[h / 2].span;
                let (t, q) = (span.at(0.5), span.middle());
                let tangent = span.bend(t).0 * if h.is_multiple_of(2) { 1.0 } else { -1.0 };
                let path = self.on.path_towards(q, self.on.normal(q).cross(tangent));
                let far = self.first_hit(&path, Some(h / 2), &|_| false).map_or(path.limit(), |hit| hit.ahead);
                if !far.is_finite() {
                    continue; // the cell has no end: nothing is there
                }
                for along in [0.5 * far, 0.31 * far] {
                    let p = path.point(along);
                    let room = self.tree.nearest(p, along, self.scene.tol, |k| self.arcs[k].span.closest(p).1);
                    // Points where a solid only touches the surface are to be kept away from too.
                    let room = self.points.nearest(p, room, 0.0, |i| {
                        let lone = !self.fans.contains_key(&i) && self.on.height(self.at(i)).abs() <= self.scene.tol;
                        if lone { self.at(i).distance(p) } else { f64::INFINITY }
                    });
                    if best.is_none_or(|b| room > b.0) {
                        best = Some((room, p));
                    }
                }
            }
            if let Some(b) = best {
                self.probes.insert(cell, b);
            }
        }
    }

    /// Whether operand `k` has material just above and just below a point of the surface.
    fn sides(&self, k: usize, q: Point3) -> Result<Option<(bool, bool)>> {
        let mut hit = None;
        for f in self.scene.operands[k].faces.on(self.record) {
            if f.contains(self.on, q)? {
                let (above, below) = hit.unwrap_or((false, false));
                hit = Some((above || !f.up, below || f.up));
            }
        }
        Ok(hit)
    }

    /// Like [`Cells::sides`], for a face on another surface that runs within the tolerance of this one all over the
    /// cell around `q`, whose sides have the middles `round`; and the number of that surface.
    fn near_sides(&self, k: usize, q: Point3, round: &[Point3]) -> Result<Option<(bool, bool, usize)>> {
        let tol = self.scene.tol;
        let at = Bounds::of(std::iter::once(q));
        for f in self.scene.operands[k].faces.near(&at, tol).filter(|f| f.record != self.record) {
            let other = &self.scene.records[f.record];
            if f.touches(other, q, tol)? && round.iter().all(|&p| other.height(p).abs() <= tol) {
                let same = other.normal(q).dot(self.on.normal(q)) > 0.0;
                return Ok(Some((same != f.up, same == f.up, f.record)));
            }
        }
        Ok(None)
    }

    /// What the cell around `q` is in the result: no boundary, or a face with its outward normal up or down.
    fn face_at(&self, q: Point3, round: &[Point3], op: BooleanOp) -> Result<Option<bool>> {
        let mut sides = [self.sides(0, q)?, self.sides(1, q)?];
        if sides == [None, None] {
            return Ok(None);
        }
        for (k, side) in sides.iter_mut().enumerate() {
            if side.is_some() {
                continue;
            }
            if let Some((above, below, other)) = self.near_sides(k, q, round)? {
                if other < self.record {
                    return Ok(None); // the cell on the other surface stands for both
                }
                *side = Some((above, below));
            } else {
                let inside = self.scene.inside(q, &self.scene.operands[k].faces)?;
                *side = Some((inside, inside));
            }
        }
        let [Some((above_a, below_a)), Some((above_b, below_b))] = sides else { return Ok(None) };
        let (above, below) = (op.keeps(above_a, above_b), op.keeps(below_a, below_b));
        Ok((above != below).then_some(below))
    }

    fn classify(&mut self, op: BooleanOp, above: usize) -> Result<()> {
        let mut known: BTreeMap<usize, Option<Option<bool>>> = BTreeMap::new();
        let mut round: BTreeMap<usize, Vec<Point3>> = BTreeMap::new();
        for h in 0..self.next.len() {
            round.entry(self.cells.find(self.cycle[h])).or_default().push(self.arcs[h / 2].span.middle());
        }
        let nothing = (!self.on.is_sphere()).then(|| self.cells.find(above));
        for h in 0..self.next.len() {
            let cell = self.cells.find(self.cycle[h]);
            if let std::collections::btree_map::Entry::Vacant(slot) = known.entry(cell) {
                slot.insert(match self.probes.get(&cell) {
                    _ if Some(cell) == nothing => Some(None),
                    None => Some(None),
                    Some(&(room, q)) if room > 0.1 * self.scene.tol => Some(self.face_at(q, round.get(&cell).map_or(&[], Vec::as_slice), op)?),
                    Some(_) => None,
                });
            }
        }
        for h in 0..self.next.len() {
            let (left, right) = (self.cells.find(self.cycle[h]), self.cells.find(self.cycle[h ^ 1]));
            self.up.push(match known.get(&left).copied().flatten() {
                Some(up) => up,
                None if left == right => None,
                None => return Err(BrepError::unsupported("the solids leave a sliver thinner than the tolerance")),
            });
        }
        Ok(())
    }

    /// The faces of the result on this surface, whose half-edges are the uses from `first` on.
    ///
    /// Cells whose uses of an arc are paired with each other are one face. Where the arc
    /// is a pinch instead (the material on the inner side is cut to nothing there), the two cells
    /// are different faces, unless they are joined around the end of the arc: then the pinch
    /// only touches the face and the pairing is changed to say so.
    fn regions(mut self, first: usize, mates: &mut [usize], out: &mut Vec<Region>) -> Result<()> {
        let n = self.next.len();
        let cell: Vec<usize> = (0..n).map(|h| self.cells.find(self.cycle[h])).collect();
        let mut merged = Sets::new(self.cells.0.len());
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
        // Every region, those without a boundary included, with its best interior point.
        let mut found: BTreeMap<usize, (Region, f64)> = BTreeMap::new();
        for (h, up) in self.up.iter().enumerate() {
            let (Some(up), Some(&(room, probe))) = (*up, self.probes.get(&cell[h])) else { continue };
            let entry = found.entry(merged.find(cell[h])).or_insert((Region { record: self.record, up, rings: Vec::new(), probe }, room));
            if room > entry.1 {
                (entry.0.probe, entry.1) = (probe, room);
            }
        }
        let mut done = vec![false; n];
        for start in (0..n).filter(|&h| kept[h]) {
            let mut ring = Vec::new();
            let mut h = start;
            while !done[h] {
                done[h] = true;
                ring.push(first + h);
                h = self.next[h];
                let mut turns = 0;
                while !kept[h] {
                    h = self.clockwise[h];
                    turns += 1;
                    if turns > n {
                        return Err(BrepError::topology("the boundary of a face does not close"));
                    }
                }
                if self.up[h] != self.up[start] {
                    return Err(BrepError::topology("the boundary of a face runs into another"));
                }
            }
            if !ring.is_empty() {
                let entry = found.get_mut(&merged.find(cell[start]));
                entry.ok_or_else(|| BrepError::topology("a face of the result has no interior point"))?.0.rings.push(ring);
            }
        }
        for (region, _) in found.into_values() {
            if region.rings.is_empty() && !self.on.is_sphere() {
                return Err(BrepError::topology("a face of the result has no boundary"));
            }
            out.push(region);
        }
        Ok(())
    }
}

fn start_of(arcs: &[&Arc], h: usize) -> usize {
    let a = arcs[h / 2];
    if h.is_multiple_of(2) { a.from } else { a.to }
}

/// The half-edges of `list`, which start at point `p`, in counter-clockwise order seen against the natural normal.
/// Those that leave in the same direction are in the order in which they bend away.
fn sort_around(scene: &Scene, on: &Record, p: usize, arcs: &[&Arc], list: &[usize]) -> Result<Fan> {
    let n = on.normal(scene.pool.at(p));
    let away: Vec<(Vec3, Vec3)> = list.iter().map(|&h| arcs[h / 2].span.departure(h.is_multiple_of(2))).collect();
    let flat = |v: Vec3| v - n * v.dot(n);
    let x = away.first().and_then(|a| flat(a.0).normalized()).ok_or_else(|| BrepError::degenerate("a curve that leaves its surface"))?;
    let y = n.cross(x);
    let bend: Vec<f64> = away.iter().map(|&(t, k)| k.dot(n.cross(flat(t).normalized().unwrap_or(x)))).collect();
    let mut order: Vec<(f64, usize)> =
        away.iter().zip(turns(scene.tol, &bend)).zip(list).map(|((a, turn), &h)| (wrapped(a.0.dot(y).atan2(a.0.dot(x)) + turn), h)).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let round = order.first().zip(order.last()).filter(|_| order.len() > 1).map_or(TAU, |(a, b)| a.0 + TAU - b.0);
    if round < SAME_WAY || order.windows(2).any(|w| w[1].0 - w[0].0 < SAME_WAY) {
        return Err(BrepError::unsupported("two curves that leave a point along one another"));
    }
    Ok(Fan { x, y, order })
}
