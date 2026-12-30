// SPDX-License-Identifier: MIT OR Apache-2.0
//! A solid between the file and the kernel.
//!
//! STEP lets a face on a periodic surface be bounded by two loops that each go round it, by one point, or by nothing at all;
//! `nodalia-brep` wants every loop to close in the parameter plane. So before a [`Brep`] is made of it, a face that needs one is
//! given a **seam**: an edge along the surface that joins two such loops, or the whole outline of a ball or a ring. An edge is
//! split where a seam meets it away from a vertex. Nothing else about the shape changes, and the finished `Brep` is only given
//! out when [`Brep::validate`] finds no error in it.

use crate::model::Res;
use nodalia_brep::curve::{Circle, Curve, Line};
use nodalia_brep::mass::shell_volume;
use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::surface::{Sphere, Surface};
use nodalia_brep::topology::{Brep, EdgeId, FaceId, VertexId};
use nodalia_brep::uv::loop_uv;
use nodalia_brep::{Frame, Point3, Tolerance, Vec2, Vec3};
use std::collections::HashMap;
use std::f64::consts::TAU;

/// The use of an edge by a loop: its place in [`Draft::edges`] and whether it is run through backwards.
pub type Use = (usize, bool);

pub struct DraftEdge {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
    pub start: usize,
    pub end: usize,
}

pub struct DraftFace {
    /// The instance the face comes from.
    pub id: u64,
    pub surface: Surface,
    pub same_sense: bool,
    /// The one the file calls the outer first, when it says so.
    pub loops: Vec<Vec<Use>>,
}

#[derive(Default)]
pub struct Draft {
    pub points: Vec<Point3>,
    pub edges: Vec<DraftEdge>,
    pub faces: Vec<DraftFace>,
    /// Faces by place; the outer shell first.
    pub shells: Vec<Vec<usize>>,
    /// The faces that use every edge.
    users: Vec<Vec<usize>>,
}

/// A finished solid.
pub struct Finished {
    pub brep: Brep,
    /// The tolerance within which it is valid.
    pub tolerance: Tolerance,
    /// What had to be changed to make it so.
    pub repairs: Vec<String>,
}

/// The least tolerance a solid is checked with; it is made ten times coarser until the solid passes or the limit is reached.
const FINEST: f64 = 1.0e-6;
/// The coarsest tolerance (mm) whatever the file says, and as a part of the solid's size.
const WORST: f64 = 0.1;
const WORST_OF_SIZE: f64 = 3.0e-4;
/// Vertices nearer (mm) than this to where a seam meets an edge are where it ends.
const SNAP: f64 = 5.0e-7;
/// Longitudes at which a seam is tried besides those of vertices.
const TRIED: usize = 72;
/// Most vertices whose longitude is tried.
const MAX_VERTICES_TRIED: usize = 64;
const BISECTIONS: usize = 60;

fn brep<T>(r: nodalia_brep::Result<T>) -> Res<T> {
    r.map_err(|e| e.to_string())
}

/// A point of a loop in the parameter plane, and the stretch of edge from it to the next.
struct Sample {
    uv: Vec2,
    point: Point3,
    /// Which use of the loop, and the parameters of its edge here and at the next sample.
    at: usize,
    from: f64,
    to: f64,
}

/// A loop followed over the surface.
struct Trace {
    samples: Vec<Sample>,
    /// How far it is from its start when it comes back to it.
    net: Vec2,
    /// It passes through a point where the longitude means nothing.
    pole: bool,
}

/// Where a loop crosses a line of constant longitude (or, round the tube of a torus, latitude).
struct Crossing {
    in_loop: usize,
    at: usize,
    t: f64,
    /// The other parameter.
    along: f64,
    /// The face is on the side of greater `along`.
    upward: bool,
    /// The vertex it is at: that before (`false`) or behind (`true`) the edge as the loop runs.
    vertex: Option<bool>,
    /// Near a vertex but not at it, where a cut would leave a splinter.
    splinter: bool,
}

fn component(p: Vec2, k: usize) -> f64 {
    if k == 0 { p.x } else { p.y }
}

impl Draft {
    pub fn add_edge(&mut self, e: DraftEdge) -> usize {
        self.edges.push(e);
        self.edges.len() - 1
    }

    fn edge(&self, e: usize) -> Res<&DraftEdge> {
        self.edges.get(e).ok_or_else(|| "an edge that is not there".into())
    }

    fn vertex(&self, v: usize) -> Res<Point3> {
        self.points.get(v).copied().ok_or_else(|| "a vertex that is not there".into())
    }

    fn start_of(&self, (e, reversed): Use) -> Res<usize> {
        self.edge(e).map(|e| if reversed { e.end } else { e.start })
    }

    fn face(&self, f: usize) -> Res<&DraftFace> {
        self.faces.get(f).ok_or_else(|| "a face that is not there".into())
    }

    /// Cut an edge at `t` everywhere it is used, and give the new vertex.
    fn split(&mut self, e: usize, t: f64) -> Res<usize> {
        let (point, vertex, second) = (self.edge(e)?.curve.point(t), self.points.len(), self.edges.len());
        let rest = {
            let edge = self.edges.get_mut(e).ok_or("an edge that is not there")?;
            if !(t > edge.t0 && t < edge.t1) {
                return Err("an edge cut outside its ends".into());
            }
            let rest = DraftEdge { curve: edge.curve.clone(), t0: t, t1: edge.t1, start: vertex, end: edge.end };
            (edge.t1, edge.end) = (t, vertex);
            rest
        };
        self.points.push(point);
        self.edges.push(rest);
        let users = self.users.get(e).cloned().unwrap_or_default();
        for &f in &users {
            let Some(face) = self.faces.get_mut(f) else { continue };
            for l in face.loops.iter_mut().filter(|l| l.iter().any(|u| u.0 == e)) {
                *l = l
                    .iter()
                    .flat_map(|&u| match u {
                        (x, false) if x == e => vec![(e, false), (second, false)],
                        (x, true) if x == e => vec![(second, true), (e, true)],
                        other => vec![other],
                    })
                    .collect();
            }
        }
        self.users.push(users);
        Ok(vertex)
    }

    /// The points of a loop as it runs, without the last, which is the first again.
    fn run(&self, uses: &[Use]) -> Res<Vec<(Point3, usize, f64, f64)>> {
        let mut out = Vec::new();
        for (at, &(e, reversed)) in uses.iter().enumerate() {
            let edge = self.edge(e)?;
            let mut ts = brep(edge.curve.sample_params(edge.t0, edge.t1, 1.0e-2))?;
            if !matches!(edge.curve, Curve::Line(_)) {
                ts = ts.windows(2).flat_map(|w| [w[0], 0.5 * (w[0] + w[1])]).chain([edge.t1]).collect();
            }
            if reversed {
                ts.reverse();
            }
            out.extend(ts.windows(2).map(|w| (edge.curve.point(w[0]), at, w[0], w[1])));
        }
        Ok(out)
    }

    fn trace(&self, f: usize, l: usize) -> Res<Trace> {
        let face = self.face(f)?;
        let surface = &face.surface;
        let uses = face.loops.get(l).ok_or("a loop that is not there")?;
        let poles: Vec<Point3> = surface.singular_v().iter().map(|&v| surface.point(0.0, v)).collect();
        let mut out = Trace { samples: Vec::new(), net: Vec2::ZERO, pole: false };
        let mut last: Option<Vec2> = None;
        for (point, at, from, to) in self.run(uses)? {
            let uv = if poles.iter().any(|p| p.distance(point) <= FINEST) {
                out.pole = true;
                match last {
                    Some(l) => l,
                    None => continue,
                }
            } else {
                brep(surface.parameters(point, last))?
            };
            last = Some(uv);
            out.samples.push(Sample { uv, point, at, from, to });
        }
        if let (Some(first), Some(last)) = (out.samples.first(), last) {
            out.net = brep(surface.parameters(first.point, Some(last)))? - first.uv;
        }
        Ok(out)
    }

    /// Give the face the seams it needs and put its outer loop first. What was done is said in the answer.
    fn close(&mut self, f: usize) -> Res<Option<String>> {
        self.turn_ball(f)?;
        let (periods, poles) = {
            let s = &self.face(f)?.surface;
            (s.periods(), s.singular_v())
        };
        if periods == (None, None) {
            self.outer_first(f)?;
            return Ok(None);
        }
        let traces: Vec<Trace> = (0..self.face(f)?.loops.len()).map(|l| self.trace(f, l)).collect::<Res<_>>()?;
        let turns = |x: f64, period: Option<f64>| period.map_or(0, |p| (x / p).round() as i64);
        let winding: Vec<(i64, i64)> =
            traces.iter().map(|t| if t.pole { (0, 0) } else { (turns(t.net.x, periods.0), turns(t.net.y, periods.1)) }).collect();
        let round: Vec<usize> = (0..winding.len()).filter(|&l| winding.get(l).is_some_and(|w| *w != (0, 0))).collect();
        match round[..] {
            [] => {
                if self.outer_first(f)? {
                    return Ok(None);
                }
                // Every loop is a hole: the face is a closed surface without them.
                match poles[..] {
                    [low, high] => self.ball(f, &traces, low, high)?,
                    [] if periods.0.is_some() && periods.1.is_some() => self.ring(f, &traces)?,
                    _ => return Err("the face has no outer boundary, and its surface is not closed".into()),
                }
                Ok(Some("a face on a closed surface without an outline was given a seam".into()))
            }
            [_] if !poles.is_empty() => {
                self.outer_first(f)?;
                Ok(None)
            }
            [a, b] => {
                let (wa, wb) = (winding.get(a).copied().unwrap_or_default(), winding.get(b).copied().unwrap_or_default());
                let k = match (wa, wb) {
                    ((x, 0), (y, 0)) if x == -y && x.abs() == 1 => 0,
                    ((0, x), (0, y)) if x == -y && x.abs() == 1 => 1,
                    _ => return Err(format!("two boundaries that go round the surface {wa:?} and {wb:?} times")),
                };
                self.join(f, &traces, a, b, k)?;
                self.outer_first(f)?;
                Ok(Some("a face with a boundary round its surface at both ends was given a seam".into()))
            }
            _ => Err(format!("{} boundaries go round the surface; a face has two at most", round.len())),
        }
    }

    /// Point the axis of a ball where no boundary of the face is: which way it points is no part of the shape.
    fn turn_ball(&mut self, f: usize) -> Res<()> {
        let face = self.face(f)?;
        let Surface::Sphere(s) = face.surface else { return Ok(()) };
        let mut used: Vec<usize> = face.loops.iter().flatten().map(|u| u.0).collect();
        let all = used.len();
        used.sort_unstable();
        used.dedup();
        if all == 0 || used.len() < all {
            return Ok(());
        }
        let mut directions = Vec::new();
        for l in &face.loops {
            directions.extend(self.run(l)?.iter().filter_map(|p| (p.0 - s.frame.origin).normalized()));
        }
        let clearance = |z: Vec3| directions.iter().map(|d| d.cross(z).norm()).fold(f64::INFINITY, f64::min);
        let mut best = (clearance(s.frame.z), s.frame);
        if best.0 > 0.05 {
            return Ok(());
        }
        for i in -2i32..=2 {
            for j in -2i32..=2 {
                for k in 0i32..=2 {
                    let local = Vec3::new(f64::from(i) + 0.13, f64::from(j) - 0.21, f64::from(k) + 0.07);
                    let Ok(frame) = Frame::new(s.frame.origin, s.frame.to_world(local) - s.frame.origin, None) else { continue };
                    let c = clearance(frame.z);
                    if c > best.0 {
                        best = (c, frame);
                    }
                }
            }
        }
        if let Some(face) = self.faces.get_mut(f) {
            face.surface = Surface::Sphere(brep(Sphere::new(best.1, s.radius))?);
        }
        Ok(())
    }

    /// Put the loop that goes round the face the right way first. `false` when all go the way of holes.
    fn outer_first(&mut self, f: usize) -> Res<bool> {
        let face = self.face(f)?;
        let mut outer = Vec::new();
        for (l, uses) in face.loops.iter().enumerate() {
            let points: Vec<Point3> = self.run(uses)?.into_iter().map(|p| p.0).collect();
            let area = brep(loop_uv(&face.surface, &points, face.same_sense))?.signed_area();
            if (area > 0.0) == face.same_sense {
                outer.push(l);
            }
        }
        // When several go the right way the choice of the file stands, and the check of the finished solid says what is wrong.
        if let [l] = outer[..]
            && let Some(face) = self.faces.get_mut(f)
        {
            face.loops.swap(0, l);
        }
        let closed = match &self.face(f)?.surface {
            Surface::Sphere(_) | Surface::Torus(_) => true,
            Surface::Nurbs(s) => s.poles_v().len() == 2 || matches!(s.periods(), (Some(_), Some(_))),
            _ => false,
        };
        Ok(!outer.is_empty() || (!closed && !self.face(f)?.loops.is_empty()))
    }

    /// Every place where the loops cross the line on which parameter `k` is `c`.
    fn crossings(&self, f: usize, traces: &[Trace], k: usize, c: f64) -> Res<Vec<Crossing>> {
        let face = self.face(f)?;
        let period = if k == 0 { face.surface.periods().0 } else { face.surface.periods().1 }.ok_or("a seam on a surface that does not close")?;
        let mut out = Vec::new();
        for (l, trace) in traces.iter().enumerate() {
            let uses = face.loops.get(l).ok_or("a loop that is not there")?;
            for (i, s) in trace.samples.iter().enumerate() {
                let next = trace.samples.get(i + 1).map_or_else(|| trace.samples.first().map_or(s.uv, |f| f.uv + trace.net), |n| n.uv);
                let (w0, w1) = (component(s.uv, k), component(next, k));
                let turn = ((w0.min(w1) - c) / period).ceil();
                let c = c + turn * period;
                if (w0 >= c) == (w1 >= c) {
                    continue;
                }
                let &(e, _) = uses.get(s.at).ok_or("an edge that is not there")?;
                let edge = self.edge(e)?;
                let (mut a, mut b) = (s.from, s.to);
                let mut uv = s.uv;
                for _ in 0..BISECTIONS {
                    let mid = 0.5 * (a + b);
                    uv = brep(face.surface.parameters(edge.curve.point(mid), Some(s.uv)))?;
                    if (component(uv, k) >= c) == (w0 >= c) {
                        a = mid
                    } else {
                        b = mid
                    }
                    if (b - a).abs() <= 1.0e-15 * (1.0 + a.abs()) {
                        break;
                    }
                }
                let t = 0.5 * (a + b);
                let point = edge.curve.point(t);
                let (first, last) = if s.from <= s.to { (edge.start, edge.end) } else { (edge.end, edge.start) };
                let (to_first, to_last) = (point.distance(self.vertex(first)?), point.distance(self.vertex(last)?));
                let vertex = if to_first <= SNAP {
                    Some(false)
                } else if to_last <= SNAP {
                    Some(true)
                } else {
                    None
                };
                // Towards greater `k` the face is on the left: up for a longitude, back for the latitude of a torus.
                let forward = w1 > w0;
                out.push(Crossing {
                    in_loop: l,
                    at: s.at,
                    t,
                    along: component(uv, 1 - k),
                    upward: (forward == face.same_sense) == (k == 0),
                    vertex,
                    splinter: vertex.is_none() && to_first.min(to_last) < 1.0e-3,
                });
            }
        }
        Ok(out)
    }

    /// Join the loops `a` and `b`, which go round the surface opposite ways, by a seam on which parameter `k` is constant.
    fn join(&mut self, f: usize, traces: &[Trace], a: usize, b: usize, k: usize) -> Res<()> {
        let surface = self.face(f)?.surface.clone();
        let across = if k == 0 { surface.periods().1 } else { surface.periods().0 };
        let mut tried: Vec<f64> = Vec::new();
        for l in [a, b] {
            let Some(t) = traces.get(l) else { continue };
            let mut last = usize::MAX;
            let corners: Vec<f64> = t.samples.iter().filter(|s| std::mem::replace(&mut last, s.at) != s.at).map(|s| component(s.uv, k)).collect();
            let step = corners.len().div_ceil(MAX_VERTICES_TRIED).max(1);
            tried.extend(corners.into_iter().step_by(step));
        }
        let from = tried.first().copied().unwrap_or(0.0);
        let period = if k == 0 { surface.periods().0 } else { surface.periods().1 }.unwrap_or(TAU);
        tried.extend((0..TRIED).map(|i| from + period * (i as f64 + 0.5) / TRIED as f64));
        let mut best: Option<(usize, f64, Crossing, Crossing, f64)> = None;
        for c in tried {
            if best.as_ref().is_some_and(|b| b.0 == 0) {
                break;
            }
            let all = self.crossings(f, traces, k, c)?;
            for (i, x) in all.iter().enumerate().filter(|(_, x)| x.in_loop == a) {
                let away = |y: &Crossing| {
                    let d = if x.upward { y.along - x.along } else { x.along - y.along };
                    across.map_or(d, |p| d.rem_euclid(p))
                };
                let next =
                    all.iter().enumerate().filter(|(j, y)| *j != i && away(y) > 0.0).map(|(_, y)| y).min_by(|p, q| away(p).total_cmp(&away(q)));
                let Some(y) = next.filter(|y| y.in_loop == b && y.upward != x.upward) else { continue };
                let cost = [x, y].iter().map(|z| usize::from(z.vertex.is_none()) + 10 * usize::from(z.splinter)).sum();
                let inside = seam(&surface, k, c, x.along, away(y) * if x.upward { 1.0 } else { -1.0 }).is_ok();
                if inside && best.as_ref().is_none_or(|b| cost < b.0) {
                    let copy = |z: &Crossing| Crossing { ..*z };
                    best = Some((cost, c, copy(x), copy(y), away(y)));
                }
            }
        }
        let (_, c, x, y, distance) = best.ok_or("no seam joins the two boundaries of the face without crossing a hole")?;
        let (vx, ax) = self.opened(f, &x)?;
        let (vy, by) = self.opened(f, &y)?;
        let (curve, t0, t1) = seam(&surface, k, c, x.along, distance * if x.upward { 1.0 } else { -1.0 })?;
        let (start, end) = if x.upward { (vx, vy) } else { (vy, vx) };
        let e = self.add_edge(DraftEdge { curve, t0, t1, start, end });
        self.users.push(vec![f]);
        let face = self.faces.get_mut(f).ok_or("a face that is not there")?;
        let mut whole = ax;
        whole.push((e, !x.upward));
        whole.extend(by);
        whole.push((e, x.upward));
        face.loops = std::iter::once(whole).chain(face.loops.drain(..).enumerate().filter(|(l, _)| *l != a && *l != b).map(|(_, l)| l)).collect();
        Ok(())
    }

    /// The vertex at a crossing, made if there is none, and the loop from it round to it again.
    fn opened(&mut self, f: usize, x: &Crossing) -> Res<(usize, Vec<Use>)> {
        let uses = |d: &Draft| -> Res<Vec<Use>> { d.face(f)?.loops.get(x.in_loop).cloned().ok_or_else(|| "a loop that is not there".into()) };
        let before = uses(self)?;
        let (mut run, at) = match x.vertex {
            Some(behind) => {
                let n = before.len().max(1);
                (before, (x.at + usize::from(behind)) % n)
            }
            None => {
                let &(e, _) = before.get(x.at).ok_or("an edge that is not there")?;
                if before.iter().filter(|u| u.0 == e).count() > 1 {
                    return Err("a seam that meets an edge which bounds the face on both sides".into());
                }
                let v = self.split(e, x.t)?;
                let run = uses(self)?;
                let mut at = 0;
                for (i, &u) in run.iter().enumerate() {
                    if self.start_of(u)? == v {
                        at = i;
                    }
                }
                (run, at)
            }
        };
        let turn = at.min(run.len());
        run.rotate_left(turn);
        let first = *run.first().ok_or("an empty loop")?;
        Ok((self.start_of(first)?, run))
    }

    /// The value of parameter `k` in the middle of the widest gap that no loop crosses.
    fn clear(&self, f: usize, traces: &[Trace], k: usize) -> Res<f64> {
        let surface = &self.face(f)?.surface;
        let period = if k == 0 { surface.periods().0 } else { surface.periods().1 }.ok_or("a seam on a surface that does not close")?;
        let at = |i: usize| period * i as f64 / TRIED as f64;
        let mut free = Vec::with_capacity(TRIED);
        for i in 0..TRIED {
            free.push(self.crossings(f, traces, k, at(i))?.is_empty());
        }
        let run = |from: usize| (0..TRIED).take_while(|j| free.get((from + j) % TRIED) == Some(&true)).count();
        let (from, length) = (0..TRIED).map(|i| (i, run(i))).max_by_key(|r| r.1).unwrap_or((0, 0));
        if length == 0 {
            return Err("the holes of a face on a closed surface leave no room for its seam".into());
        }
        Ok(at(from + (length - 1) / 2))
    }

    /// The outline of a surface with two poles: a meridian up and down again.
    fn ball(&mut self, f: usize, traces: &[Trace], low: f64, high: f64) -> Res<()> {
        let c = if traces.is_empty() { 0.0 } else { self.clear(f, traces, 0)? };
        let surface = self.face(f)?.surface.clone();
        let (curve, t0, t1) = seam(&surface, 0, c, low, high - low)?;
        let start = self.points.len();
        self.points.extend([surface.point(c, low), surface.point(c, high)]);
        let e = self.add_edge(DraftEdge { curve, t0, t1, start, end: start + 1 });
        self.users.push(vec![f]);
        self.outline(f, vec![(e, false), (e, true)])
    }

    /// The outline of a torus: a circle each way.
    fn ring(&mut self, f: usize, traces: &[Trace]) -> Res<()> {
        let (c, d) = if traces.is_empty() { (0.0, 0.0) } else { (self.clear(f, traces, 0)?, self.clear(f, traces, 1)?) };
        let surface = self.face(f)?.surface.clone();
        let (tall, wide) = (surface.periods().1.unwrap_or(TAU), surface.periods().0.unwrap_or(TAU));
        let v = self.points.len();
        self.points.push(surface.point(c, d));
        let mut ends = Vec::new();
        for (k, at, from, by) in [(0, c, d, tall), (1, d, c, wide)] {
            let (curve, t0, t1) = seam(&surface, k, at, from, by)?;
            ends.push(self.add_edge(DraftEdge { curve, t0, t1, start: v, end: v }));
            self.users.push(vec![f]);
        }
        let [up, round] = ends[..] else { return Err("a torus without two circles".into()) };
        let (a, b) = if self.face(f)?.same_sense { (round, up) } else { (up, round) };
        self.outline(f, vec![(a, false), (b, false), (a, true), (b, true)])
    }

    fn outline(&mut self, f: usize, uses: Vec<Use>) -> Res<()> {
        self.faces.get_mut(f).ok_or("a face that is not there")?.loops.insert(0, uses);
        Ok(())
    }

    /// Turn the faces of a shell inside out.
    fn turn_shell(&mut self, s: usize) {
        for &f in self.shells.get(s).into_iter().flatten() {
            if let Some(face) = self.faces.get_mut(f) {
                face.same_sense = !face.same_sense;
                for l in &mut face.loops {
                    l.reverse();
                    l.iter_mut().for_each(|u| u.1 = !u.1);
                }
            }
        }
    }

    fn build(&self) -> Res<Brep> {
        let mut out = Brep::new();
        let mut vertices: HashMap<usize, VertexId> = HashMap::new();
        let mut edges: HashMap<usize, EdgeId> = HashMap::new();
        let mut shells = Vec::new();
        for shell in &self.shells {
            let mut faces: Vec<FaceId> = Vec::new();
            for &f in shell {
                let face = self.face(f)?;
                let mut loops = Vec::new();
                for l in &face.loops {
                    let mut uses = Vec::with_capacity(l.len());
                    for &(e, reversed) in l {
                        let id = match edges.get(&e) {
                            Some(id) => *id,
                            None => {
                                let edge = self.edge(e)?;
                                let mut ends = [edge.start, edge.end].into_iter().map(|v| match vertices.get(&v) {
                                    Some(id) => Ok(*id),
                                    None => {
                                        let id = brep(out.add_vertex(self.vertex(v)?))?;
                                        vertices.insert(v, id);
                                        Ok::<VertexId, String>(id)
                                    }
                                });
                                let (Some(start), Some(end)) = (ends.next(), ends.next()) else { continue };
                                let (start, end) = (start?, end?);
                                let id = brep(out.add_edge(edge.curve.clone(), edge.t0, edge.t1, start, end))?;
                                edges.insert(e, id);
                                id
                            }
                        };
                        uses.push((id, reversed));
                    }
                    loops.push(brep(out.add_loop(&uses))?);
                }
                let (outer, inner) = loops.split_first().ok_or_else(|| format!("face #{}: no boundary", face.id))?;
                faces.push(brep(out.add_face(face.surface.clone(), face.same_sense, *outer, inner))?);
            }
            shells.push(brep(out.add_shell(&faces))?);
        }
        brep(out.add_solid(&shells))?;
        Ok(out)
    }

    /// The diagonal of the box round the vertices.
    fn size(&self) -> f64 {
        let first = self.points.first().copied().unwrap_or(Vec3::ZERO);
        let (low, high) = self.points.iter().fold((first, first), |(a, b), p| {
            (Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), Vec3::new(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z)))
        });
        low.distance(high)
    }

    /// Faces with an edge further than `most` from their surface or from its own vertices.
    fn astray(&self, most: f64) -> Vec<String> {
        let mut wrong = Vec::new();
        for face in &self.faces {
            let mut worst = 0.0f64;
            for edge in face.loops.iter().flatten().filter_map(|u| self.edges.get(u.0)) {
                let at = |k: f64| edge.curve.point(edge.t0 + k * (edge.t1 - edge.t0));
                for (v, end) in [(edge.start, at(0.0)), (edge.end, at(1.0))] {
                    worst = worst.max(self.vertex(v).map_or(f64::INFINITY, |p| p.distance(end)));
                }
                for k in 0..=8 {
                    let p = at(f64::from(k) / 8.0);
                    if let Ok(uv) = face.surface.parameters(p, None) {
                        worst = worst.max(face.surface.point(uv.x, uv.y).distance(p));
                    }
                }
            }
            if !(worst <= most) {
                wrong.push(format!("face #{}: its boundary is up to {worst:.3e} mm away from its surface or its corners", face.id));
            }
        }
        wrong
    }

    /// Take edges that join two vertices over less than `least` out of their loops, and make one vertex of the two.
    fn drop_short(&mut self, least: f64) -> usize {
        let mut dropped = 0;
        for e in 0..self.edges.len() {
            let Some(edge) = self.edges.get(e) else { continue };
            let (start, end) = (edge.start, edge.end);
            let used = self.users.get(e).is_some_and(|u| !u.is_empty());
            let (Ok(a), Ok(b)) = (self.vertex(start), self.vertex(end)) else { continue };
            if !used || start == end || a.distance(b) >= least {
                continue;
            }
            let Ok(ts) = edge.curve.sample_params(edge.t0, edge.t1, 1.0e-2) else { continue };
            let length: f64 = ts.windows(2).map(|w| edge.curve.point(w[0]).distance(edge.curve.point(w[1]))).sum();
            let faces = self.users.get(e).cloned().unwrap_or_default();
            // A loop of nothing else would be left empty.
            let alone = faces.iter().filter_map(|&f| self.faces.get(f)).flat_map(|f| &f.loops).any(|l| !l.is_empty() && l.iter().all(|u| u.0 == e));
            if length >= least || alone {
                continue;
            }
            for f in faces {
                if let Some(face) = self.faces.get_mut(f) {
                    face.loops.iter_mut().for_each(|l| l.retain(|u| u.0 != e));
                }
            }
            if let Some(u) = self.users.get_mut(e) {
                u.clear();
            }
            for other in &mut self.edges {
                for v in [&mut other.start, &mut other.end] {
                    if *v == end {
                        *v = start;
                    }
                }
            }
            dropped += 1;
        }
        dropped
    }

    /// Make the solid. `coarsest` is the greatest tolerance (mm) it should need; one that needs more, within what is still
    /// little for its size, is taken with a word about it. The error lists everything found wrong.
    pub fn finish(mut self, coarsest: f64) -> Result<Finished, Vec<String>> {
        self.users = vec![Vec::new(); self.edges.len()];
        for (f, face) in self.faces.iter().enumerate() {
            for (e, _) in face.loops.iter().flatten() {
                if let Some(u) = self.users.get_mut(*e)
                    && u.last() != Some(&f)
                {
                    u.push(f);
                }
            }
        }
        let (mut wrong, mut done) = (Vec::new(), HashMap::new());
        for f in 0..self.faces.len() {
            match self.close(f) {
                Ok(Some(repair)) => *done.entry(repair).or_insert(0usize) += 1,
                Ok(None) => {}
                Err(e) => wrong.push(format!("face #{}: {e}", self.faces.get(f).map_or(0, |x| x.id))),
            }
        }
        if !wrong.is_empty() {
            return Err(wrong);
        }
        let mut repairs: Vec<String> = done.into_iter().map(|(r, n)| if n == 1 { r } else { format!("{r} ({n} times)") }).collect();
        repairs.sort_unstable();
        let mut out = self.build().map_err(|e| vec![e])?;
        let mut turned = Vec::new();
        for (s, id) in out.shell_ids().enumerate() {
            if shell_volume(&out, id).is_ok_and(|v| (v < 0.0) == (s == 0)) {
                turned.push(s);
            }
        }
        for &s in &turned {
            self.turn_shell(s);
            repairs.push(if s == 0 {
                "the solid was given inside out and was turned".into()
            } else {
                "a void was given inside out and was turned".to_string()
            });
        }
        if !turned.is_empty() {
            out = self.build().map_err(|e| vec![e])?;
        }
        let limit = limit_of(coarsest, self.size());
        // The kernel's check takes its time over boundaries that are nowhere near their surface.
        let astray = self.astray(10.0 * limit);
        if !astray.is_empty() {
            return Err(astray);
        }
        let mut linear = FINEST;
        loop {
            // An edge shorter than what the solid is checked with is a point to it.
            let dropped = self.drop_short(linear);
            if dropped > 0 {
                repairs.push(format!("{dropped} edges shorter than {linear:.0e} mm were taken for points"));
                out = self.build().map_err(|e| vec![e])?;
            }
            let tolerance = Tolerance::new(linear, Tolerance::DEFAULT.angular).map_err(|e| vec![e.to_string()])?;
            let report = out.validate(&tolerance);
            if report.is_valid() {
                if linear > coarsest {
                    repairs.push(format!("its edges and surfaces only meet within {linear:.0e} mm, not within the {coarsest:.0e} mm expected"));
                }
                return Ok(Finished { brep: out, tolerance, repairs });
            }
            if linear >= limit {
                // Name faces as the file does.
                let ids: HashMap<usize, u64> =
                    self.shells.iter().flatten().enumerate().filter_map(|(i, &f)| Some((i, self.faces.get(f)?.id))).collect();
                return Err(report.errors().map(|e| named(&e.message, &ids)).collect());
            }
            linear = (10.0 * linear).min(if linear < coarsest { coarsest } else { limit });
        }
    }
}

/// The tolerance beyond which a solid of this size is not taken.
fn limit_of(coarsest: f64, size: f64) -> f64 {
    coarsest.max((WORST_OF_SIZE * size).min(WORST))
}

/// `face 3: …` with the instance the face comes from.
fn named(message: &str, ids: &HashMap<usize, u64>) -> String {
    let found = message.strip_prefix("face ").and_then(|r| r.split_once(':')).and_then(|(n, rest)| Some((ids.get(&n.parse().ok()?)?, rest)));
    found.map_or_else(|| message.to_string(), |(id, rest)| format!("face #{id}:{rest}"))
}

/// The curve on which parameter `k` of the surface is `c`, from `from` by `by` along the other parameter, with its ends in
/// increasing order.
fn seam(surface: &Surface, k: usize, c: f64, from: f64, by: f64) -> Res<(Curve, f64, f64)> {
    let (a, b) = (from.min(from + by), from.max(from + by));
    if let Surface::Nurbs(s) = surface {
        let (lo, hi) = if k == 0 { s.domain_v() } else { s.domain_u() };
        // The search for its ends is good to a rounding.
        let slack = 1.0e-9 * (hi - lo);
        if !(a >= lo - slack && b <= hi + slack) {
            return Err("a seam over the start of a closed spline surface".into());
        }
        return brep(s.line(k, c)).map(|n| (Curve::Nurbs(n), a.max(lo), b.min(hi)));
    }
    let frame = surface.frame().ok_or("a seam on a surface without an axis")?;
    let radial = frame.x * c.cos() + frame.y * c.sin();
    let straight = |scale: f64| {
        let (origin, end) = (surface.point(c, a), surface.point(c, b));
        brep(Line::through(origin, end)).map(|(l, _)| (Curve::Line(l), 0.0, (b - a) * scale))
    };
    let arc = |origin: Point3, radius: f64| {
        brep(Frame::from_xy(origin, radial, frame.z).and_then(|f| Circle::new(f, radius))).map(|x| (Curve::Circle(x), a, b))
    };
    match (surface, k) {
        (Surface::Cylinder(_) | Surface::Extrusion(_), 0) => straight(1.0),
        (Surface::Cone(s), 0) => straight(1.0 / s.half_angle.cos()),
        (Surface::Sphere(s), 0) => arc(frame.origin, s.radius),
        (Surface::Torus(s), 0) => arc(frame.origin + radial * s.major, s.minor),
        (Surface::Torus(s), _) => {
            let place = Frame { origin: frame.origin + frame.z * (s.minor * c.sin()), ..*frame };
            brep(Circle::new(place, s.major + s.minor * c.cos())).map(|x| (Curve::Circle(x), a, b))
        }
        (Surface::Revolution(s), 0) => {
            let base = s.base.curve();
            let (lo, hi) = base.domain();
            if !(a >= lo && b <= hi) {
                return Err("a seam over the start of a closed spline".into());
            }
            let points = base.control_points().iter().map(|p| frame.origin + radial * p.x + frame.z * p.y).collect();
            brep(NurbsCurve::new(base.degree(), base.knots().to_vec(), points, base.weights().to_vec())).map(|n| (Curve::Nurbs(n), a, b))
        }
        (Surface::Revolution(_), _) => {
            let q = surface.point(0.0, c) - frame.origin;
            let place = Frame { origin: frame.origin + frame.z * q.dot(frame.z), ..*frame };
            brep(Circle::new(place, q.dot(frame.x))).map(|x| (Curve::Circle(x), a, b))
        }
        _ => Err("a seam on a surface of this kind".into()),
    }
}
