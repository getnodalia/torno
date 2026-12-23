// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clearing a block down to a part of any shape, level by level: at each level the tool goes round
//! the part along its walls and then ring after ring, one stepover further from them each.
//!
//! Where the tool's axis may be at a level is where the cutter let down there stops no higher
//! ([`Drop`]). That is asked at the nodes of a grid and, between two that differ, by halving. The
//! rings further in follow the distance to that edge, measured on the same grid.

use std::collections::HashMap;

use crate::drop::Drop;
use crate::offset::{Chain, seg_dist};
use crate::ops::{Entry, run_chain_from};
use crate::parallel::TOLERANCE;
use crate::{CamError, Cut, Move, P, Surface, Tool, Toolpath, check_moves, invalid};

/// How much further than asked the tool keeps from the part, mm: more than its straight moves
/// stray from the curve they stand for.
const SKIN: f64 = 0.003;
/// How far the middle of a move along a wall may lie inside the curve, mm.
const CHORD: f64 = 0.002;
/// How far a point left out of a ring may be from it, mm.
const THIN: f64 = 5e-4;
/// What a height may exceed a level by and still be at it, mm.
const LEVEL: f64 = 1e-4;
/// How little of the tool reaches over the part's edges where nothing else says where to go, mm.
const HOLD: f64 = 0.05;
/// Most nodes of the grid.
const MAX_NODES: f64 = 6e6;
/// Most depths, those of the part's own level faces among them.
const MAX_LEVELS: usize = crate::MAX_PASSES;

/// How a part is gone over level by level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// Material to leave all over the part, mm.
    pub leave: f64,
    /// Where the tool's axis may go, `[min_x, min_y, max_x, max_y]`; without it, over all the part
    /// and past its edges as far as the tool still cuts.
    pub area: Option<[f64; 4]>,
    /// How the tool goes down to each level.
    pub entry: Entry,
}

/// Clears what stands over `part` (its coordinates the program's, the stock's top at `z = 0`) down to
/// `cut.depth`, in levels at most `cut.step_down` apart with one on each level face of the part. Given
/// up with [`CamError::Stopped`] soon after `wanted` says no.
pub fn rough(tool: &Tool, cut: &Cut, how: &Levels, part: &Surface, wanted: &dyn Fn() -> bool) -> Result<Toolpath, CamError> {
    let radius = tool.diameter / 2.0;
    // At half the tool, what is left in the middle of the last ring would be out of reach by rounding.
    let pitch = (tool.diameter * cut.stepover).min(0.95 * radius);
    let ready = Ready::new(tool, cut, how, part, radius - HOLD.min(radius / 10.0), (radius / 8.0).min(pitch / 4.0), wanted)?;

    let mut tp = Toolpath::default();
    let mut above = 0.0;
    for z in levels(cut, part, how.leave, radius * radius)? {
        let level = ready.level(z);
        let rings = level.rings(&ready.heights, pitch, wanted)?;
        let start = tp.moves.len();
        level.run(&mut tp, rings, above, tool, cut.safe_z, how.entry, pitch)?;
        ready.kept_out(&mut tp, start);
        check_moves(tp.moves.len() as f64)?;
        above = z;
        if !wanted() {
            return Err(CamError::Stopped);
        }
    }
    if tp.moves.is_empty() {
        return Err(CamError::Unsupported("There is nothing to clear there: the tool fits nowhere beside the part.".to_string()));
    }
    Ok(tp)
}

/// What both ways of going over a part in levels ask of it.
struct Ready {
    /// The cutter let down on the part, and one a little wider that keeps the moves off it.
    exact: Drop,
    wide: Drop,
    grid: Grid,
    /// How low the wider one can come at each node of the grid.
    heights: Vec<f64>,
    radius: f64,
    leave: f64,
    plunge: f64,
}

impl Ready {
    /// `past`: how far beyond the part's edges the axis goes where no area is given; `most`: how far
    /// apart the grid's nodes may be.
    fn new(tool: &Tool, cut: &Cut, how: &Levels, part: &Surface, past: f64, most: f64, wanted: &dyn Fn() -> bool) -> Result<Ready, CamError> {
        tool.check()?;
        cut.check()?;
        how.entry.check()?;
        let radius = tool.diameter / 2.0;
        if !(how.leave >= 0.0 && how.leave <= 100.0) {
            return Err(invalid("The material to leave must be between 0 and 100 mm."));
        }
        // As in the passes side by side, a cutter larger by what is to be left stands for the leaving.
        let round = tool.corner.min(radius) + how.leave;
        let exact = Drop::new(part, radius + how.leave, round, wanted)?;
        let wide = Drop::new(part, radius + how.leave + SKIN, round + SKIN, wanted)?;
        if exact.high[2] + how.leave > cut.safe_z {
            return Err(CamError::Unsupported("The part stands higher than the tool travels; raise the safe height.".to_string()));
        }
        let area = how.area.unwrap_or([exact.low[0] - past, exact.low[1] - past, exact.high[0] + past, exact.high[1] + past]);
        if area.iter().any(|v| !(v.is_finite() && v.abs() < 1e7)) || area[0] >= area[2] || area[1] >= area[3] {
            return Err(invalid("The area to mill needs its lower corner first, and some size."));
        }
        let near = how.area.is_none().then_some(([exact.low[0], exact.low[1], exact.high[0], exact.high[1]], past));
        let grid = Grid::new(area, near, most)?;
        let heights = grid.heights(&wide, how.leave, wanted)?;
        Ok(Ready { exact, wide, grid, heights, radius, leave: how.leave, plunge: tool.plunge_feed })
    }

    fn level(&self, z: f64) -> Level<'_> {
        Level { grid: &self.grid, wide: &self.wide, radius: self.radius, leave: self.leave, z }
    }

    fn kept_out(&self, tp: &mut Toolpath, start: usize) {
        kept_out(tp, start, &self.exact, self.leave, self.plunge, (8.0 * self.radius * TOLERANCE).sqrt() / 4.0);
    }
}

/// The depths to clear at: one for each level face of the part of at least `least` mm², and between
/// those as many as the step down asks for.
fn levels(cut: &Cut, part: &Surface, leave: f64, least: f64) -> Result<Vec<f64>, CamError> {
    let mut faces: HashMap<i64, (f64, f64)> = HashMap::new();
    for t in part.triangles {
        let [Some(a), Some(b), Some(c)] = t.map(|n| part.points.get(n as usize)) else { continue };
        if (a[2] - b[2]).abs() < 1e-6 && (a[2] - c[2]).abs() < 1e-6 {
            let size = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0;
            let face = faces.entry((a[2] * 1e4).round() as i64).or_insert((a[2], 0.0));
            *face = (face.0.max(a[2]), face.1 + size);
        }
    }
    let mut stops: Vec<f64> = faces.into_values().filter(|(_, size)| *size >= least).map(|(z, _)| z + leave).collect();
    stops.retain(|z| *z < -0.01 && *z > -cut.depth + 0.01);
    stops.push(-cut.depth);
    stops.sort_by(|a, b| b.total_cmp(a));
    // Two faces a hair apart are one: the tool stops at the higher.
    stops.dedup_by(|lower, higher| *higher - *lower < 0.01);
    let mut out = Vec::new();
    let mut from = 0.0;
    for stop in stops {
        let n = ((from - stop) / cut.step_down - 1e-6).ceil().max(1.0) as usize;
        if out.len() + n > MAX_LEVELS {
            return Err(CamError::TooLarge(format!("More than {MAX_LEVELS} depth passes; raise the step down.")));
        }
        out.extend((1..n).map(|i| from + (stop - from) * i as f64 / n as f64));
        out.push(stop);
        from = stop;
    }
    Ok(out)
}

/// Places in rows over the area, its edges on the last of each, and one more all round that is out of it.
struct Grid {
    area: [f64; 4],
    /// A box, and how far from it the area goes, its corners rounded.
    near: Option<([f64; 4], f64)>,
    step: P,
    nx: usize,
    ny: usize,
}

impl Grid {
    fn new(area: [f64; 4], near: Option<([f64; 4], f64)>, most: f64) -> Result<Grid, CamError> {
        let count = |k: usize| ((area[k + 2] - area[k]) / most).ceil().max(1.0);
        let (x, y) = (count(0), count(1));
        if (x + 3.0) * (y + 3.0) > MAX_NODES {
            return Err(CamError::TooLarge("The area is too large for so small a tool or stepover; clear a smaller one.".to_string()));
        }
        let step = [(area[2] - area[0]) / x, (area[3] - area[1]) / y];
        Ok(Grid { area, near, step, nx: x as usize + 3, ny: y as usize + 3 })
    }

    fn place(&self, n: usize) -> P {
        let at = |i: usize, k: usize, last: usize| if i == last { self.area[k + 2] } else { self.area[k] + (i as f64 - 1.0) * self.step[k] };
        [at(n % self.nx, 0, self.nx - 2), at(n / self.nx, 1, self.ny - 2)]
    }

    /// The last node of a square's lower corner is one short of the last in each row.
    fn squares(&self) -> impl Iterator<Item = [usize; 4]> {
        let nx = self.nx;
        (0..self.ny - 1).flat_map(move |j| (0..nx - 1).map(move |i| j * nx + i)).map(move |n| [n, n + 1, n + nx + 1, n + nx])
    }

    fn holds(&self, p: P) -> bool {
        let off = |b: &[f64; 4], k: usize| (b[k] - p[k]).max(p[k] - b[k + 2]).max(0.0);
        let near = self.near.is_none_or(|(b, far)| off(&b, 0).hypot(off(&b, 1)) <= far + 1e-9);
        near && off(&self.area, 0).max(off(&self.area, 1)) <= 1e-9
    }

    /// How low the tool's tip can come at each node: nowhere out of the area.
    fn heights(&self, drop: &Drop, leave: f64, wanted: &dyn Fn() -> bool) -> Result<Vec<f64>, CamError> {
        let mut out = vec![f64::INFINITY; self.nx * self.ny];
        for (n, z) in out.iter_mut().enumerate() {
            if n.is_multiple_of(4096) && !wanted() {
                return Err(CamError::Stopped);
            }
            let p = self.place(n);
            if self.holds(p) {
                *z = drop.at(p).map_or(f64::NEG_INFINITY, |z| z + leave);
            }
        }
        Ok(out)
    }
}

/// A place between two nodes that differ, by the nodes: the lower first.
type Edge = (usize, usize);

/// Loops round the nodes that are `free`, those on their left, as the edges they pass through.
#[derive(Default)]
struct Loops {
    next: HashMap<Edge, Edge>,
    order: Vec<Edge>,
}

impl Loops {
    fn add(&mut self, square: [usize; 4], free: [bool; 4]) {
        let edge = |k: usize| {
            let (a, b) = (square[k % 4], square[(k + 1) % 4]);
            (a.min(b), a.max(b))
        };
        for k in 0..4 {
            // Where the free corners end, going round; the loop crosses to where they began.
            if free[k] && !free[(k + 1) % 4] {
                let began = (1..4).map(|back| k + 4 - back).find(|e| !free[e % 4]);
                if let Some(e) = began {
                    self.next.insert(edge(k), edge(e));
                    self.order.push(edge(k));
                }
            }
        }
    }

    fn all(mut self) -> Vec<Vec<Edge>> {
        let mut out = Vec::new();
        for first in self.order {
            let mut ring = Vec::new();
            let mut at = first;
            while let Some(next) = self.next.remove(&at) {
                ring.push(at);
                at = next;
            }
            if ring.len() >= 3 {
                out.push(ring);
            }
        }
        out
    }
}

struct Level<'a> {
    grid: &'a Grid,
    wide: &'a Drop,
    /// The tool's.
    radius: f64,
    leave: f64,
    z: f64,
}

impl Level<'_> {
    fn free(&self, p: P) -> bool {
        self.grid.holds(p) && !self.wide.over(p, self.z + LEVEL - self.leave)
    }

    /// The last free place on the way from `free` to `other`, which is not, and one past it.
    fn last_free(&self, free: P, other: P) -> [P; 2] {
        let (mut a, mut b) = (free, other);
        for _ in 0..14 {
            let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if self.free(m) { a = m } else { b = m }
        }
        [a, b]
    }

    /// The loops round where the tool may be, with the last free place on each of their edges and
    /// whether it is the part that ends it there and not the area.
    #[allow(clippy::type_complexity)]
    fn loops(&self, free: &[bool], wanted: &dyn Fn() -> bool) -> Result<Vec<(Vec<Edge>, Vec<(P, bool)>)>, CamError> {
        let mut loops = Loops::default();
        for square in self.grid.squares() {
            loops.add(square, square.map(|n| free[n]));
        }
        let mut out = Vec::new();
        for ring in loops.all() {
            let mut places = Vec::with_capacity(ring.len());
            for (n, edge) in ring.iter().enumerate() {
                if n.is_multiple_of(256) && !wanted() {
                    return Err(CamError::Stopped);
                }
                let (a, b) = if free[edge.0] { *edge } else { (edge.1, edge.0) };
                let [last, past] = self.last_free(self.grid.place(a), self.grid.place(b));
                places.push((last, self.grid.holds(past)));
            }
            out.push((ring, places));
        }
        Ok(out)
    }

    /// Which nodes the tool may be at.
    fn open(&self, heights: &[f64]) -> Vec<bool> {
        heights.iter().map(|z| *z <= self.z + LEVEL).collect()
    }

    /// The rings to follow: along the edge of where the tool may be, then further and further from it.
    fn rings(&self, heights: &[f64], pitch: f64, wanted: &dyn Fn() -> bool) -> Result<Vec<Vec<P>>, CamError> {
        let free = self.open(heights);
        let mut out: Vec<Vec<P>> = Vec::new();
        let mut edge = Outline::default();
        for (ring, places) in self.loops(&free, wanted)? {
            let places: Vec<P> = places.into_iter().map(|(p, _)| p).collect();
            edge.add(&ring, &places);
            let ring = self.fine(&places, true, false);
            if ring.len() >= 2 {
                out.push(ring);
            }
        }

        let far = edge.distances(self.grid, &free);
        let most = far.iter().copied().fold(0.0, f64::max);
        let mut inner: Vec<Loops> = (0..(most / pitch) as usize + 1).map(|_| Loops::default()).collect();
        for square in self.grid.squares() {
            let d = square.map(|n| far[n]);
            let (lo, hi) = d.iter().fold((f64::INFINITY, 0.0_f64), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            for k in ((lo / pitch) as usize).max(1)..=(hi / pitch) as usize {
                if let Some(loops) = inner.get_mut(k) {
                    loops.add(square, d.map(|v| v > k as f64 * pitch));
                }
            }
        }
        let spare = (0.9 * self.radius - pitch).min(pitch / 4.0);
        for (k, loops) in inner.into_iter().enumerate() {
            let at = k as f64 * pitch;
            for ring in loops.all() {
                let place = |e: &Edge| {
                    let (a, b, t) = (self.grid.place(e.0), self.grid.place(e.1), (at - far[e.0]) / (far[e.1] - far[e.0]));
                    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
                };
                let ring = thinned(&ring.iter().map(place).collect::<Vec<_>>(), (pitch / 50.0).min(0.02), true);
                // What so small a ring is round is still cut from the one before it.
                let [lo, hi] = crate::open::reach_of(&ring);
                let small = (hi[0] - lo[0]).hypot(hi[1] - lo[1]) / 2.0 < spare;
                if ring.len() >= 2 && !small {
                    out.push(ring);
                }
            }
        }
        Ok(out)
    }

    /// The way along `places` and, if `closed`, back to the first, kept to the free side; `into` the
    /// corners between them too, where the free side goes further than the straight way.
    fn fine(&self, places: &[P], closed: bool, into: bool) -> Vec<P> {
        let mut fine = Vec::with_capacity(places.len() * 2);
        for (n, a) in places.iter().enumerate() {
            fine.push(*a);
            if closed || n + 1 < places.len() {
                self.round(*a, places[(n + 1) % places.len()], into, 0, &mut fine);
            }
        }
        thinned(&fine, THIN, closed)
    }

    /// Adds the places needed between `a` and `b` for the way there to keep to the free side.
    fn round(&self, a: P, b: P, into: bool, deep: usize, out: &mut Vec<P>) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if deep > 8 || len < 4.0 * CHORD {
            return;
        }
        let side = [-dy / len, dx / len];
        let off = |t: f64, by: f64| [a[0] + dx * t + side[0] * by, a[1] + dy * t + side[1] * by];
        // The middle first: where the way bends evenly it strays most there.
        let blocked = [0.5, 0.25, 0.75, 0.125, 0.375, 0.625, 0.875].into_iter().find(|t| !self.free(off(*t, 0.0)) && !self.free(off(*t, CHORD)));
        // Off to the left until it is clear, or to the right until it is not.
        let (t, way) = if let Some(t) = blocked {
            (t, 1.0)
        } else if let Some(t) = [0.5, 0.25, 0.75].into_iter().find(|t| into && self.free(off(*t, -2.0 * CHORD))) {
            (t, -1.0)
        } else {
            return;
        };
        let mut by = 2.0 * CHORD;
        while by < len && self.free(off(t, way * by)) != (way > 0.0) {
            by *= 2.0;
        }
        if by >= len {
            return;
        }
        let (free, other) = if way > 0.0 { (by, 0.0) } else { (-by / 2.0, -by) };
        let [m, _] = self.last_free(off(t, free), off(t, other));
        self.round(a, m, into, deep + 1, out);
        out.push(m);
        self.round(m, b, into, deep + 1, out);
    }

    /// Follows the rings, going on from one to the next without lifting where that is one stepover away.
    #[allow(clippy::too_many_arguments)]
    fn run(&self, tp: &mut Toolpath, rings: Vec<Vec<P>>, above: f64, tool: &Tool, safe_z: f64, entry: Entry, pitch: f64) -> Result<(), CamError> {
        let boxes: Vec<[P; 2]> = rings.iter().map(|r| crate::open::reach_of(r)).collect();
        let mut left: Vec<Option<Vec<P>>> = rings.into_iter().map(Some).collect();
        for n in 0..left.len() {
            let Some(mut points) = left.get_mut(n).and_then(Option::take) else { continue };
            // Begun, and so ended, where another ring runs nearest.
            let mut best = (1.5 * pitch, 0, points[0]);
            for (i, a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                if let Some(near) = closest(&left, &boxes, n + 1, mid, best.0 - 1e-6) {
                    best = (near.far, i + 1, mid);
                }
            }
            if best.1 > 0 {
                let first = best.1 % points.len();
                points.rotate_left(first);
                points.insert(0, best.2);
            }
            run_chain_from(tp, &Chain { points, closed: true }, above, self.z, tool, safe_z, entry);
            check_moves(tp.moves.len() as f64)?;
            // The last move lifts the tool off where it ended.
            while let Some(at) = tp.moves.last().map(|m| m.end()) {
                let at = [at[0], at[1]];
                let Some(Near { far, ring: m, from: i, place: p }) = closest(&left, &boxes, n + 1, at, 1.5 * pitch) else { break };
                let clear = (1..8).all(|k| self.free([at[0] + (p[0] - at[0]) * k as f64 / 8.0, at[1] + (p[1] - at[1]) * k as f64 / 8.0]));
                if !clear && far > SKIN {
                    break;
                }
                let Some(ring) = left.get_mut(m).and_then(Option::take) else { break };
                tp.moves.pop();
                tp.feed([p[0], p[1], self.z], tool.feed);
                for q in (1..=ring.len()).map(|k| ring[(i + k) % ring.len()]).chain([p]) {
                    tp.feed([q[0], q[1], self.z], tool.feed);
                }
                tp.rapid([p[0], p[1], safe_z]);
                check_moves(tp.moves.len() as f64)?;
            }
        }
        Ok(())
    }
}

/// The nearest place of the rings still to follow.
struct Near {
    far: f64,
    ring: usize,
    /// The place is after this point of the ring.
    from: usize,
    place: P,
}

/// The place of the rings of `left` from `first` on that is nearest `p`, if it is within `far`.
fn closest(left: &[Option<Vec<P>>], boxes: &[[P; 2]], first: usize, p: P, far: f64) -> Option<Near> {
    let mut best: Option<Near> = None;
    for (n, (ring, [lo, hi])) in left.iter().zip(boxes).enumerate().skip(first) {
        let within = best.as_ref().map_or(far, |b| b.far);
        let Some(ring) = ring.as_ref().filter(|_| (0..2).all(|k| p[k] >= lo[k] - within && p[k] <= hi[k] + within)) else { continue };
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let d = seg_dist(p, *a, b);
            if d < best.as_ref().map_or(far, |b| b.far) {
                best = Some(Near { far: d, ring: n, from: i, place: nearest(p, *a, b) });
            }
        }
    }
    best
}

/// Lifts the tool over whatever of the part the moves from `start` on would reach into: something
/// so small that it fell between the grid's nodes.
fn kept_out(tp: &mut Toolpath, start: usize, exact: &Drop, leave: f64, plunge: f64, step: f64) {
    let over = |p: [f64; 3]| {
        let at = [p[0], p[1]];
        exact.over(at, p[2] + TOLERANCE - leave).then(|| exact.at(at).map(|z| z + leave)).flatten()
    };
    let new = tp.moves.split_off(start);
    let mut at = new.first().map_or([0.0; 3], |m| m.end());
    for m in new {
        if let Move::Feed(to, feed) = m {
            let n = ((to[0] - at[0]).hypot(to[1] - at[1]) / step).ceil().max(1.0) as usize;
            // The place before, and how high the tool was over it when it had to be lifted.
            let mut last = (at, None);
            for k in 1..=n {
                let t = k as f64 / n as f64;
                let p = [0, 1, 2].map(|i| at[i] + (to[i] - at[i]) * t);
                let up = over(p);
                if up.is_some() || last.1.is_some() {
                    // Up before going on, and down only once there.
                    let high = up.unwrap_or(p[2]).max(last.1.unwrap_or(last.0[2]));
                    let low = up.unwrap_or(p[2]);
                    for (q, feed) in [([last.0[0], last.0[1], high], feed), ([p[0], p[1], high], feed), ([p[0], p[1], low], plunge)] {
                        if tp.moves.last().map(|m| m.end()) != Some(q) {
                            tp.feed(q, feed);
                        }
                    }
                } else if k == n {
                    tp.feed(p, feed);
                }
                last = (p, up);
            }
        } else {
            tp.moves.push(m);
        }
        at = m.end();
    }
}

fn nearest(p: P, a: P, b: P) -> P {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    [a[0] + dx * t, a[1] + dy * t]
}

/// The loops round where the tool may be, as the places where they pass between two nodes.
#[derive(Default)]
struct Outline {
    places: Vec<P>,
    /// The nodes on either side of each place.
    edges: Vec<Edge>,
    /// The place after each and the one before it.
    beside: Vec<[usize; 2]>,
}

impl Outline {
    fn add(&mut self, edges: &[Edge], places: &[P]) {
        let (base, n) = (self.places.len(), places.len());
        self.places.extend(places);
        self.edges.extend(edges);
        self.beside.extend((0..n).map(|i| [base + (i + 1) % n, base + (i + n - 1) % n]));
    }

    /// How far `p` is from the loop near its place `n`.
    fn near(&self, p: P, n: usize) -> f64 {
        let mut best = f64::INFINITY;
        for way in 0..2 {
            let mut at = n;
            for _ in 0..4 {
                let next = self.beside[at][way];
                best = best.min(seg_dist(p, self.places[at], self.places[next]));
                at = next;
            }
        }
        best
    }

    /// How far each free node is from the loops; 0 for the rest.
    fn distances(&self, grid: &Grid, free: &[bool]) -> Vec<f64> {
        let nearest = nearest_places(grid, &self.places, &self.edges);
        let to = |(n, place): (usize, &Option<usize>)| place.filter(|_| free[n]).map_or(0.0, |m| self.near(grid.place(n), m));
        nearest.iter().enumerate().map(to).collect()
    }
}

/// The place about nearest each node: off by no more than the nodes are apart.
fn nearest_places(grid: &Grid, places: &[P], edges: &[Edge]) -> Vec<Option<usize>> {
    let count = grid.nx * grid.ny;
    // How far the nearest place known to each node is, squared: first for the nodes beside one,
    // then along the rows, then along the columns.
    let mut place: Vec<Option<usize>> = vec![None; count];
    let mut far = vec![f64::INFINITY; count];
    for (m, (edge, p)) in edges.iter().zip(places).enumerate() {
        for n in [edge.0, edge.1] {
            let q = grid.place(n);
            let d = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
            if d < far[n] {
                (far[n], place[n]) = (d, Some(m));
            }
        }
    }
    let mut lines = |lines: usize, along: usize, first: usize, next: usize, step: f64| {
        let mut hull: Vec<(usize, f64)> = Vec::new();
        for line in 0..lines {
            let node = |i: usize| line * first + i * next;
            // The lowest of the parabolas that stand on the nodes (Felzenszwalb and Huttenlocher).
            hull.clear();
            for i in 0..along {
                let height = far[node(i)];
                if !height.is_finite() {
                    continue;
                }
                let from = loop {
                    let Some(&(j, start)) = hull.last() else { break f64::NEG_INFINITY };
                    let (x, y) = (i as f64 * step, j as f64 * step);
                    let meet = ((height + x * x) - (far[node(j)] + y * y)) / (2.0 * (x - y));
                    if meet > start {
                        break meet;
                    }
                    hull.pop();
                };
                hull.push((i, from));
            }
            let old: Vec<(f64, Option<usize>)> = (0..along).map(|i| (far[node(i)], place[node(i)])).collect();
            let mut at = 0;
            for i in 0..along {
                let x = i as f64 * step;
                while hull.get(at + 1).is_some_and(|h| h.1 <= x) {
                    at += 1;
                }
                if let Some(&(j, _)) = hull.get(at) {
                    let (d, p) = old[j];
                    far[node(i)] = d + (x - j as f64 * step).powi(2);
                    place[node(i)] = p;
                }
            }
        }
    };
    lines(grid.ny, grid.nx, grid.nx, 1, grid.step[0]);
    lines(grid.nx, grid.ny, 1, grid.nx, grid.step[1]);
    place
}

/// A ring, or an open way, without the points nearer than `by` to the straight line past them.
fn thinned(ring: &[P], by: f64, closed: bool) -> Vec<P> {
    let n = ring.len();
    if n < 3 {
        return ring.to_vec();
    }
    let at = |i: usize| ring[i % n];
    let off = |i: usize| (at(i)[0] - at(0)[0]).hypot(at(i)[1] - at(0)[1]);
    let far = if closed { (1..n).max_by(|a, b| off(*a).total_cmp(&off(*b))) } else { Some(n - 1) };
    let mut keep = vec![false; n];
    keep[0] = true;
    let mut todo = Vec::new();
    if let Some(far) = far {
        keep[far] = true;
        todo.push((0, far));
        if closed {
            todo.push((far, n));
        }
    }
    while let Some((a, b)) = todo.pop() {
        let mut worst = (by, 0);
        for i in a + 1..b {
            let d = seg_dist(at(i), at(a), at(b));
            if d > worst.0 {
                worst = (d, i);
            }
        }
        if worst.1 > 0 {
            keep[worst.1] = true;
            todo.extend([(a, worst.1), (worst.1, b)]);
        }
    }
    let mut out: Vec<P> = ring.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect();
    out.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    out
}

#[path = "waterline.rs"]
mod waterline;
pub use waterline::waterline;

#[cfg(test)]
#[path = "rough_tests.rs"]
mod tests;
