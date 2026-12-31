// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rounds: an edge replaced by the surface that a ball rolling along both of its faces leaves.
//!
//! [`fillet`] takes constant radii. The edges are put together into chains, in which one edge runs on into the next without a
//! corner and between faces that do the same. For every chain a wedge is made, between strips of the faces and the tube that
//! the ball sweeps, and cut off the part where the edges are convex or joined to it where they are concave. Along a
//! straight edge between two planes the tube is a cylinder; along a circle between planes, cylinders and cones about its axis it is
//! a torus.
//!
//! What happens at the end of a chain depends on the corner of three planes there:
//!
//! * the wedge stops at the plane of the third face. Two rounded edges that meet there make a mitre by themselves;
//! * when all three edges are rounded, with one radius, the ball stops in the corner, and a piece of a sphere fills it (refused when the
//!   corner leans over so far that the ball never gets level with it);
//! * when the third edge bends the other way than two rounded ones, both stop at the plane of their mitre;
//! * when the edge runs on without a corner into an arc that is not rounded, the tube goes straight on until it is out of the
//!   material.
//!
//! [`fillet_variable`] rounds one straight edge with a radius that changes in proportion to the way along it. All those balls touch one
//! cone, which is the face made.
//!
//! [`tangent_chain`] gives the edges that an edge runs on into, which most callers want rounded with it.
//!
//! Refused as unsupported: a ball that is too large for the faces, other edges (between a plane and a cylinder along it,
//! ellipses and other curves), three rounded edges with different radii or of which one bends the other way, rounds
//! that overlap without meeting, ends at round faces, and what [`crate::boolean`] refuses. Corners set back or
//! with continuous curvature are not made.

use crate::boolean::{BooleanOp, boolean, share_volume};
use crate::build::revolve;
use crate::chamfer::{Bend, Chosen, Flank, LEAST_SINE, Shape, Strip, bend, circle_of, on_face, overlap, stop};
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::intersect::{SurfaceIntersection, intersect};
use crate::math::{Frame, Point3, Vec2, Vec3};
use crate::profile::{Profile2, Seg};
use crate::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};
use crate::tol::Tolerance;
use crate::topology::{Brep, CoedgeId, EdgeId, FaceId, VertexId};
use std::f64::consts::TAU;

/// The largest distance between the unit directions of two edges, or of two faces, that run on into each other.
const SMOOTH: f64 = 1.0e-6;
/// How far from the ends of a round its border may meet the border of the face, in linear tolerances.
const END_SLACK: f64 = 10.0;

fn too_large(edge: EdgeId) -> BrepError {
    BrepError::unsupported(format!("the fillet is larger than the faces beside its edges allow, at edge {}", edge.index()))
}

fn check_radius(r: f64, tol: &Tolerance) -> Result<()> {
    if !r.is_finite() {
        return Err(BrepError::non_finite("fillet radius"));
    }
    if !(r > tol.linear && r <= crate::tol::MAX_MODEL_EXTENT) {
        return Err(BrepError::OutOfRange(format!("a fillet radius of {r} mm")));
    }
    Ok(())
}

/// A ball that touches both faces, seen in the plane square to the edge at the point `v` of it.
#[derive(Debug, Clone, Copy)]
struct Section {
    v: Point3,
    /// Where it touches the first face and the second.
    a: Point3,
    b: Point3,
    centre: Point3,
}

impl Section {
    fn new(v: Point3, [a, b]: [Vec3; 2], angle: f64, r: f64) -> Result<Section> {
        let half = 0.5 * angle;
        let middle = (a + b).normalized().ok_or_else(|| BrepError::degenerate("an edge between faces that are tangent"))?;
        let reach = r / half.tan();
        Ok(Section { v, a: v + a * reach, b: v + b * reach, centre: v + middle * (r / half.sin()) })
    }

    fn corners(&self) -> [Point3; 3] {
        [self.v, self.a, self.b]
    }

    /// Moved along `d` onto the plane through `at` with the normal `n`.
    fn onto(&self, d: Vec3, (at, n): (Point3, Vec3)) -> Result<Section> {
        let slope = d.dot(n);
        if slope.abs() < LEAST_SINE {
            return Err(BrepError::unsupported("an edge that ends at a face along it"));
        }
        let moved = |p: Point3| p + d * ((at - p).dot(n) / slope);
        Ok(Section { v: moved(self.v), a: moved(self.a), b: moved(self.b), centre: moved(self.centre) })
    }
}

/// The way along an edge.
#[derive(Debug, Clone, Copy)]
enum Way {
    Straight(Vec3),
    /// Counter-clockwise about an axis, through this angle.
    Round {
        origin: Point3,
        axis: Vec3,
        turn: f64,
    },
}

impl Way {
    fn direction(&self, p: Point3) -> Vec3 {
        match *self {
            Way::Straight(d) => d,
            Way::Round { origin, axis, .. } => axis.cross(p - origin).normalized().unwrap_or(axis),
        }
    }
}

/// An edge to be rounded, taken in the direction of its chain. Its first face is the one on whose side the turn from it to the second is
/// counter-clockwise seen against the direction.
#[derive(Debug, Clone)]
struct Run {
    edge: EdgeId,
    radius: f64,
    convex: bool,
    angle: f64,
    ends: [VertexId; 2],
    faces: [FaceId; 2],
    way: Way,
    /// At the start and at the end.
    sections: [Section; 2],
    /// The directions into the faces at the start and at the end.
    inward: [[Vec3; 2]; 2],
}

impl Run {
    fn new(brep: &Brep, uses: &[Vec<CoedgeId>], edge: EdgeId, radius: f64) -> Result<Run> {
        let e = brep.edge(edge)?;
        // The faces are not tangent at the middle of the edge, which has been seen to.
        let at = |t: f64| {
            bend(brep, uses, edge, t)
                .map_err(|_| BrepError::unsupported(format!("a round of edge {}, whose faces become tangent at its end", edge.index())))
        };
        let (from, to) = (at(e.t0)?, at(e.t1)?);
        let surfaces = [&brep.face(from.flanks[0].face)?.surface, &brep.face(from.flanks[1].face)?.surface];
        let way = match &e.curve {
            Curve::Line(l) if surfaces.iter().all(|s| matches!(s, Surface::Plane(_))) => Way::Straight(l.direction),
            Curve::Circle(c) if surfaces.iter().all(|s| turns_about(s, c)) => {
                Way::Round { origin: c.frame.origin, axis: c.frame.z, turn: e.t1 - e.t0 }
            }
            _ => {
                return Err(BrepError::unsupported(format!(
                    "a round of edge {}: only straight edges between planes and circles between planes, cylinders and cones about their axis",
                    edge.index()
                )));
            }
        };
        let ends = [brep.vertex(e.start)?.point, brep.vertex(e.end)?.point];
        let mut run = Run {
            edge,
            radius,
            convex: from.convex,
            angle: from.angle,
            ends: [e.start, e.end],
            faces: from.flanks.map(|f| f.face),
            way,
            sections: [
                Section::new(ends[0], from.flanks.map(|f| f.inward), from.angle, radius)?,
                Section::new(ends[1], to.flanks.map(|f| f.inward), from.angle, radius)?,
            ],
            inward: [from.flanks.map(|f| f.inward), to.flanks.map(|f| f.inward)],
        };
        if let Way::Round { origin, axis, .. } = way {
            // The ball and the points where it touches have to stay on their side of the axis.
            let out = ends[0] - origin;
            let s = run.sections[0];
            if [s.a, s.b, s.centre].iter().any(|&p| (p - origin - axis * (p - origin).dot(axis)).dot(out) <= Tolerance::DEFAULT.linear * out.norm()) {
                return Err(too_large(edge));
            }
        }
        if run.inward[0][0].cross(run.inward[0][1]).dot(run.direction(0)) < 0.0 {
            run.faces.reverse();
            for s in &mut run.sections {
                (s.a, s.b) = (s.b, s.a);
            }
            run.inward.iter_mut().for_each(|i| i.reverse());
        }
        Ok(run)
    }

    /// The direction of the way at the start (0) or the end (1).
    fn direction(&self, end: usize) -> Vec3 {
        self.way.direction(self.sections[end].v)
    }

    fn reversed(mut self) -> Run {
        self.ends.reverse();
        self.sections.reverse();
        self.inward.reverse();
        // Seen the other way the faces are on the other sides.
        self.faces.reverse();
        for s in &mut self.sections {
            (s.a, s.b) = (s.b, s.a);
        }
        self.inward.iter_mut().for_each(|i| i.reverse());
        self.way = match self.way {
            Way::Straight(d) => Way::Straight(-d),
            Way::Round { origin, axis, turn } => Way::Round { origin, axis: -axis, turn },
        };
        self
    }

    /// Whether `next` starts where this ends and goes on between the same faces, or faces that go on from them.
    fn runs_into(&self, next: &Run) -> bool {
        self.ends[1] == next.ends[0]
            && self.direction(1).distance(next.direction(0)) <= SMOOTH
            && self.convex == next.convex
            && (0..2).all(|i| self.inward[1][i].distance(next.inward[0][i]) <= SMOOTH)
    }

    /// As the chamfers see it.
    fn chosen(&self) -> Chosen {
        let reach = self.radius / (0.5 * self.angle).tan();
        let flank = |i: usize| Flank { face: self.faces[i], inward: self.inward[0][i], reach };
        let along = self.direction(0);
        Chosen {
            edge: self.edge,
            flanks: [flank(0), flank(1)],
            convex: self.convex,
            shape: Shape::Straight { ends: self.ends, along },
            whole: vec![self.edge],
        }
    }
}

/// Whether a surface goes round the axis of a circle on it, with a straight profile.
fn turns_about(s: &Surface, c: &Circle) -> bool {
    let z = c.frame.z;
    match s {
        Surface::Plane(p) => p.frame.z.cross(z).norm() <= SMOOTH,
        Surface::Cylinder(Cylinder { frame, .. }) | Surface::Cone(Cone { frame, .. }) => {
            let d = c.frame.origin - frame.origin;
            frame.z.cross(z).norm() <= SMOOTH && (d - frame.z * d.dot(frame.z)).norm() <= 10.0 * Tolerance::DEFAULT.linear
        }
        _ => false,
    }
}

/// Edges that run on into each other, in order.
struct Chain {
    runs: Vec<Run>,
    closed: bool,
}

/// `edge` and all the edges it runs on into at both ends without a corner, as long as their faces do not run on into each other
/// too, in order. A closed chain has every edge once.
pub fn tangent_chain(brep: &Brep, edge: EdgeId) -> Result<Vec<EdgeId>> {
    let uses = brep.edge_uses();
    let e = brep.edge(edge)?;
    let mut chain = vec![edge];
    if e.start == e.end {
        return Ok(chain);
    }
    for forward in [true, false] {
        let (mut at, mut last) = (if forward { e.end } else { e.start }, edge);
        while let Some((next, end)) = runs_on(brep, &uses, last, at)? {
            if chain.contains(&next) {
                break;
            }
            if forward {
                chain.push(next)
            } else {
                chain.insert(0, next)
            }
            (at, last) = (end, next);
        }
    }
    Ok(chain)
}

/// The direction in which an edge leaves its end `v`.
fn leaves(brep: &Brep, edge: EdgeId, v: VertexId) -> Result<Vec3> {
    let e = brep.edge(edge)?;
    let d = if e.start == v { e.curve.derivative(e.t0) } else { -e.curve.derivative(e.t1) };
    d.normalized().ok_or_else(|| BrepError::degenerate("an edge that stops"))
}

/// The edge that `edge` runs on into at `v`, and the other end of it.
fn runs_on(brep: &Brep, uses: &[Vec<CoedgeId>], edge: EdgeId, v: VertexId) -> Result<Option<(EdgeId, VertexId)>> {
    let back = leaves(brep, edge, v)?;
    for id in brep.edge_ids() {
        let e = brep.edge(id)?;
        if id == edge || e.start == e.end || (e.start != v && e.end != v) || leaves(brep, id, v)?.distance(-back) > SMOOTH {
            continue;
        }
        // Where its faces are tangent, or are one, there is no edge to go on along.
        if bend(brep, uses, id, 0.5 * (e.t0 + e.t1)).is_ok() {
            return Ok(Some((id, if e.start == v { e.end } else { e.start })));
        }
    }
    Ok(None)
}

/// Put the edges together into chains.
fn chains(mut runs: Vec<Run>) -> Result<Vec<Chain>> {
    let mut out = Vec::new();
    while let Some(first) = runs.pop() {
        let mut chain = vec![first];
        let mut closed = false;
        for forward in [true, false] {
            while !closed {
                let (head, tail) = (&chain[0], &chain[chain.len() - 1]);
                if chain.len() > 1 && tail.runs_into(head) {
                    closed = true;
                    break;
                }
                let fits = |r: &Run| if forward { tail.runs_into(r) } else { r.runs_into(head) };
                let next = runs.iter().enumerate().find_map(|(i, r)| {
                    let turned = r.clone().reversed();
                    if fits(r) { Some((i, r.clone())) } else { fits(&turned).then_some((i, turned)) }
                });
                let Some((i, next)) = next else { break };
                if next.radius != chain[0].radius {
                    return Err(BrepError::unsupported("two radii along edges that run on into each other"));
                }
                runs.swap_remove(i);
                if forward { chain.push(next) } else { chain.insert(0, next) }
            }
        }
        out.push(Chain { runs: chain, closed });
    }
    // In the order the edges were given.
    out.reverse();
    Ok(out)
}

/// A solid to take away or to add.
struct Wedge {
    convex: bool,
    solid: Brep,
    /// The vertices of the part at which it ends.
    ends: Vec<VertexId>,
    strips: Vec<[(FaceId, Strip); 2]>,
    edge: EdgeId,
}

/// `brep` with a round of the given radius at each of the edges. The ids are those of `brep`; all rounds are made at once,
/// so that they meet at corners. See the [module documentation](self) for what is refused.
pub fn fillet(brep: &Brep, edges: &[(EdgeId, f64)], tol: &Tolerance) -> Result<Brep> {
    if edges.is_empty() {
        return Err(BrepError::invalid("a fillet needs at least one edge"));
    }
    let uses = brep.edge_uses();
    let mut wedges = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut circles: Vec<(Vec<EdgeId>, f64)> = Vec::new();
    for (i, &(edge, radius)) in edges.iter().enumerate() {
        check_radius(radius, tol)?;
        if edges[..i].iter().any(|e| e.0 == edge) {
            return Err(BrepError::invalid(format!("edge {} is given twice", edge.index())));
        }
        let e = brep.edge(edge)?;
        let at = bend(brep, &uses, edge, 0.5 * (e.t0 + e.t1))?;
        // Another edge of a circle that is rounded already.
        if let Some((_, r)) = circles.iter().find(|c| c.0.contains(&edge)) {
            if *r == radius {
                continue;
            }
            return Err(BrepError::invalid(format!("two radii for the circle of edge {}", edge.index())));
        }
        if let Curve::Circle(c) = &e.curve
            && let Some(whole) = circle_of(brep, &uses, c, at.flanks.map(|f| f.face), tol)?
        {
            let f = brep.face(at.flanks[0].face)?;
            let g = brep.face(at.flanks[1].face)?;
            if turns_about(&f.surface, c) && turns_about(&g.surface, c) {
                wedges.push(whole_turn(brep, &uses, edge, c, &at, radius, tol)?);
                circles.push((whole, radius));
                continue;
            }
        }
        runs.push(Run::new(brep, &uses, edge, radius)?);
    }
    runs.reverse();
    let chosen: Vec<Chosen> = runs.iter().map(Run::chosen).collect();
    let all = runs.clone();
    let mut corners: Vec<VertexId> = Vec::new();
    for chain in chains(runs)? {
        wedges.push(along(brep, &uses, &all, &chosen, &chain, &mut corners, tol)?);
    }
    for (i, a) in wedges.iter().enumerate() {
        for b in &wedges[i + 1..] {
            if a.ends.iter().any(|v| b.ends.contains(v)) {
                continue;
            }
            let strips = a.convex != b.convex && a.strips.iter().any(|s| b.strips.iter().any(|t| overlap(s, t, tol)));
            if strips || share_volume(&a.solid, &b.solid, tol)? {
                return Err(BrepError::unsupported(format!("the rounds of edges {} and {} overlap", a.edge.index(), b.edge.index())));
            }
        }
    }
    for v in corners {
        wedges.push(ball_corner(brep, &all, v)?);
    }
    apply(brep, &wedges, tol)
}

fn apply(brep: &Brep, wedges: &[Wedge], tol: &Tolerance) -> Result<Brep> {
    let mut part = brep.clone();
    for w in wedges {
        part = boolean(&part, &w.solid, if w.convex { BooleanOp::Difference } else { BooleanOp::Union }, tol)?;
    }
    if part.solid_count() != brep.solid_count() {
        return Err(BrepError::unsupported("a fillet that cuts through the part or joins two of its solids"));
    }
    Ok(part)
}

/// The wedge of a circle all the way round.
fn whole_turn(brep: &Brep, uses: &[Vec<CoedgeId>], edge: EdgeId, circle: &Circle, at: &Bend, r: f64, tol: &Tolerance) -> Result<Wedge> {
    let f = &circle.frame;
    let e = brep.edge(edge)?;
    let v = e.curve.point(0.5 * (e.t0 + e.t1));
    let out = (v - f.origin).normalized().ok_or_else(|| BrepError::degenerate("a circle without a radius"))?;
    let s = Section::new(v, at.flanks.map(|k| k.inward), at.angle, r)?;
    let flat = |p: Point3| Vec2::new((p - f.origin).dot(out), (p - f.origin).dot(f.z));
    let [v2, a, b] = s.corners().map(flat);
    let centre = flat(s.centre);
    if a.x.min(b.x).min(centre.x) <= tol.linear {
        return Err(too_large(edge));
    }
    let (from, to) = (a - centre, b - centre);
    let sweep = from.cross(to).atan2(from.dot(to));
    let section = Profile2 { start: v2, segs: vec![Seg::Line { to: a }, Seg::Arc { center: centre, sweep }, Seg::Line { to: v2 }] };
    let mut strips = Vec::with_capacity(2);
    for (k, p) in at.flanks.iter().zip([s.a, s.b]) {
        strips.push((k.face, touching(brep, uses, k.face, (f.origin, f.z), v, p, &|_| true, tol)?));
    }
    let strips = <[_; 2]>::try_from(strips).map_err(|_| BrepError::topology("an edge without two faces"))?;
    Ok(Wedge { convex: at.convex, solid: revolve(&section, f, tol)?, ends: Vec::new(), strips: vec![strips], edge })
}

/// That a face reaches as far as the circle about an axis through `p`, as far as it is `within`; the strip between that and the edge at `v`.
fn touching(
    brep: &Brep,
    uses: &[Vec<CoedgeId>],
    face: FaceId,
    (origin, axis): (Point3, Vec3),
    v: Point3,
    p: Point3,
    within: &dyn Fn(Point3) -> bool,
    tol: &Tolerance,
) -> Result<Strip> {
    let far = |p: Point3| (p - origin - axis * (p - origin).dot(axis)).norm();
    let high = |p: Point3| (p - origin).dot(axis);
    let level = Frame::new(origin + axis * high(p), axis, None)?;
    let (strip, across) = match &brep.face(face)?.surface {
        Surface::Plane(_) => {
            let (inner, outer) = (far(p).min(far(v)), far(p).max(far(v)));
            (Strip::Ring { center: origin + axis * high(v), inner, outer }, Surface::Cylinder(Cylinder::new(level, far(p))?))
        }
        _ => (Strip::Belt { origin, axis, low: high(p).min(high(v)), high: high(p).max(high(v)) }, Surface::Plane(Plane::new(level)?)),
    };
    on_face(brep, uses, face, p, &across, within, tol)?;
    Ok(strip)
}

/// The plane at which a wedge stops, as a point and a normal.
type Stop = (Point3, Vec3);

/// The wedge of a chain. The corners that three rounds share are added to `corners`.
fn along(
    brep: &Brep,
    uses: &[Vec<CoedgeId>],
    all: &[Run],
    chosen: &[Chosen],
    chain: &Chain,
    corners: &mut Vec<VertexId>,
    tol: &Tolerance,
) -> Result<Wedge> {
    let mut runs = chain.runs.clone();
    let mut strips = Vec::with_capacity(runs.len());
    let mut ends = Vec::new();
    // Where the wedge goes on beyond the edge, how far it has to go to be out of the part.
    let mut beyond: [Option<Point3>; 2] = [None, None];
    if !chain.closed {
        for end in [0, 1] {
            let k = if end == 0 { 0 } else { runs.len() - 1 };
            let v = runs[k].ends[end];
            ends.push(v);
            let stop = match goes_on(brep, uses, &runs[k], end)? {
                Some((clear, stop)) => {
                    beyond[end] = Some(clear);
                    stop
                }
                None => stop_at(brep, uses, all, chosen, &runs[k], v, corners)?,
            };
            let run = &mut runs[k];
            match run.way {
                Way::Straight(d) => run.sections[end] = run.sections[end].onto(d, stop)?,
                // The third face has to go through the axis, as the section does.
                Way::Round { .. } if run.direction(end).cross(stop.1).norm() <= SMOOTH => {}
                Way::Round { .. } => return Err(BrepError::unsupported(format!("a round of an arc that ends at a slant, at vertex {}", v.index()))),
            }
        }
    }
    for (k, run) in runs.iter().enumerate() {
        let [low, high] = run.sections.map(|s| s.corners());
        let direction = run.direction(0);
        if matches!(run.way, Way::Straight(_)) && low.iter().zip(&high).any(|(p, q)| (*q - *p).dot(direction) <= tol.linear) {
            return Err(too_large(run.edge));
        }
        // Beyond the edge there is no face.
        let was = &chain.runs[k];
        let part =
            [0, 1].map(|i| if beyond[i].is_some() && k == if i == 0 { 0 } else { runs.len() - 1 } { was.sections[i] } else { run.sections[i] });
        strips.push(on_both(brep, uses, run, &part, tol)?);
    }
    let first = &runs[0];
    let (convex, edge) = (first.convex, first.edge);
    for end in [0, 1] {
        if let Some(clear) = beyond[end] {
            // The far part of it has to be out of the material altogether.
            let mut rest = runs[if end == 0 { 0 } else { runs.len() - 1 }].clone();
            let d = rest.direction(0);
            rest.sections[1 - end] = rest.sections[end].onto(d, (clear, d))?;
            if share_volume(brep, &sweep(brep, &[rest], false)?, tol)? {
                return Err(BrepError::unsupported("a round that goes on beyond its edge into another part of the solid"));
            }
        }
    }
    Ok(Wedge { convex, solid: sweep(brep, &runs, chain.closed)?, ends, strips, edge })
}

/// That both lines along which the ball touches are on the faces, between two sections; the strips they bound.
fn on_both(brep: &Brep, uses: &[Vec<CoedgeId>], run: &Run, part: &[Section; 2], tol: &Tolerance) -> Result<[(FaceId, Strip); 2]> {
    let slack = END_SLACK * tol.linear;
    let mut out = Vec::with_capacity(2);
    for i in [0, 1] {
        let touch = |s: &Section| if i == 0 { s.a } else { s.b };
        let (from, to) = (touch(&part[0]), touch(&part[1]));
        let strip = match run.way {
            Way::Straight(_) => {
                straight_touch(brep, uses, run.faces[i], from, to, tol).map_err(|e| larger(run.edge, e))?;
                Strip::Flat([part[0].v, part[1].v, to, from])
            }
            Way::Round { origin, axis, turn } => {
                let x = from - origin - axis * (from - origin).dot(axis);
                let least = slack / x.norm();
                let within = |p: Point3| {
                    let a = (p - origin).dot(axis.cross(x)).atan2((p - origin).dot(x)).rem_euclid(TAU);
                    a > least && a < turn - least
                };
                let middle = origin + (from - origin).rotated(axis, 0.5 * turn);
                touching(brep, uses, run.faces[i], (origin, axis), part[0].v, middle, &within, tol).map_err(|e| larger(run.edge, e))?
            }
        };
        out.push((run.faces[i], strip));
    }
    <[_; 2]>::try_from(out).map_err(|_| BrepError::topology("an edge without two faces"))
}

/// A refusal because a line is not on its face, in words that say what to do about it.
fn larger(edge: EdgeId, e: BrepError) -> BrepError {
    match e {
        BrepError::Unsupported(why) => BrepError::Unsupported(format!("{} ({why})", too_large(edge))),
        other => other,
    }
}

/// That the line between two points of the plane of a face is on the face.
fn straight_touch(brep: &Brep, uses: &[Vec<CoedgeId>], face: FaceId, from: Point3, to: Point3, tol: &Tolerance) -> Result<()> {
    let slack = END_SLACK * tol.linear;
    let (line, length) = Line::through(from, to)?;
    let normal = brep.face(face)?.surface.frame().ok_or_else(|| BrepError::unsupported("a round beside a free surface"))?.z;
    let across = Surface::Plane(Plane::new(Frame::new(from, normal.cross(line.direction), None)?)?);
    let within = |p: Point3| (p - from).dot(line.direction) > slack && (p - from).dot(line.direction) < length - slack;
    on_face(brep, uses, face, from.lerp(to, 0.5), &across, &within, tol)
}

/// Where the wedge of `run` stops at its end `v`, which is a corner of three planes.
fn stop_at(brep: &Brep, uses: &[Vec<CoedgeId>], all: &[Run], chosen: &[Chosen], run: &Run, v: VertexId, corners: &mut Vec<VertexId>) -> Result<Stop> {
    let mates: Vec<&Run> = all.iter().filter(|r| r.edge != run.edge && r.ends.contains(&v)).collect();
    let own = chosen.iter().find(|c| c.edge == run.edge).ok_or_else(|| BrepError::topology("a round without an edge"))?;
    if let [p, q] = mates[..]
        && p.convex == run.convex
        && q.convex == run.convex
    {
        if p.radius != run.radius || q.radius != run.radius {
            return Err(BrepError::unsupported(format!("three rounds with different radii that meet at vertex {}", v.index())));
        }
        // That the corner is one of three planes is seen to here.
        stop(brep, uses, chosen, own, v)?;
        if !corners.contains(&v) {
            corners.push(v);
        }
        return Ok((corner_ball(brep, &[run, p, q], v)?.0, run.direction(0)));
    }
    let end = stop(brep, uses, chosen, own, v)?;
    if let [mate] = mates[..]
        && (mate.radius != run.radius || (mate.angle - run.angle).abs() > SMOOTH)
        && !lies_in_third_face(brep, uses, run, v, end)?
    {
        return Err(BrepError::unsupported(format!("rounds of different shapes that meet in the inner corner at vertex {}", v.index())));
    }
    Ok(end)
}

/// Whether the plane at which a wedge stops is that of a face, and not that of a mitre.
fn lies_in_third_face(brep: &Brep, uses: &[Vec<CoedgeId>], run: &Run, v: VertexId, end: Stop) -> Result<bool> {
    for id in brep.edge_ids() {
        let e = brep.edge(id)?;
        if id == run.edge || (e.start != v && e.end != v) {
            continue;
        }
        for f in bend(brep, uses, id, 0.5 * (e.t0 + e.t1))?.flanks {
            if !run.faces.contains(&f.face)
                && let Some(frame) = brep.face(f.face)?.surface.frame()
                && frame.z.cross(end.1).norm() <= SMOOTH
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The centre of the ball that touches the three planes at a corner, and the three faces with their outward normals.
fn corner_ball(brep: &Brep, runs: &[&Run; 3], v: VertexId) -> Result<(Point3, Vec<(FaceId, Vec3)>)> {
    let mut faces: Vec<(FaceId, Vec3)> = Vec::with_capacity(3);
    for r in runs {
        for f in r.faces {
            if !faces.iter().any(|g| g.0 == f) {
                let face = brep.face(f)?;
                let Surface::Plane(p) = &face.surface else { return Err(BrepError::unsupported("a corner of rounds beside a round face")) };
                faces.push((f, if face.same_sense { p.frame.z } else { -p.frame.z }));
            }
        }
    }
    let &[(_, a), (_, b), (_, c)] = &faces[..] else { return Err(BrepError::unsupported("a corner of rounds that is not one of three planes")) };
    let det = a.dot(b.cross(c));
    if det.abs() < LEAST_SINE {
        return Err(BrepError::unsupported("a corner of rounds between planes that nearly have a line in common"));
    }
    // On the inner side of all three when the edges are convex, on the outer side when they are concave.
    let depth = if runs[0].convex { -runs[0].radius } else { runs[0].radius };
    Ok((brep.vertex(v)?.point + (b.cross(c) + c.cross(a) + a.cross(b)) * (depth / det), faces))
}

/// What is left between a ball in a corner, the three planes and the ends of the three wedges.
fn ball_corner(brep: &Brep, all: &[Run], v: VertexId) -> Result<Wedge> {
    let refuse = || BrepError::unsupported("a corner of rounds that is not one of three planes");
    let runs: Vec<&Run> = all.iter().filter(|r| r.ends.contains(&v)).collect();
    let runs = <[&Run; 3]>::try_from(runs).map_err(|_| refuse())?;
    let (centre, faces) = corner_ball(brep, &runs, v)?;
    let (at, r, convex) = (brep.vertex(v)?.point, runs[0].radius, runs[0].convex);
    let mut out = Brep::new();
    let tip = out.add_vertex(at)?;
    // Where the ball touches each face, and the foot of the centre on each edge.
    let depth = if convex { r } else { -r };
    let mut touch = Vec::with_capacity(3);
    for (_, n) in &faces {
        let p = centre + *n * depth;
        touch.push((p, out.add_vertex(p)?));
    }
    let mut feet = Vec::with_capacity(3);
    for i in 0..3 {
        // The edge between the faces i and i + 1.
        let pair = [faces[i].0, faces[(i + 1) % 3].0];
        let run = runs.iter().find(|r| pair.iter().all(|f| r.faces.contains(f))).ok_or_else(refuse)?;
        let d = if run.ends[0] == v { run.direction(0) } else { -run.direction(1) };
        let along = (centre - at).dot(d);
        // In a corner that leans over far enough the ball never gets level with it.
        if along <= END_SLACK * Tolerance::DEFAULT.linear {
            return Err(BrepError::unsupported(format!("three rounds in the corner at vertex {}, which leans over too far", v.index())));
        }
        let foot = at + d * along;
        feet.push((foot, out.add_vertex(foot)?));
    }
    let straight = |out: &mut Brep, a: (Point3, VertexId), b: (Point3, VertexId)| -> Result<EdgeId> {
        let (line, length) = Line::through(a.0, b.0)?;
        out.add_edge(Curve::Line(line), 0.0, length, a.1, b.1)
    };
    let (mut down, mut before, mut after, mut arcs) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..3 {
        let j = (i + 1) % 3;
        down.push(straight(&mut out, (at, tip), feet[i])?);
        before.push(straight(&mut out, touch[i], feet[i])?);
        after.push(straight(&mut out, feet[i], touch[j])?);
        let (curve, sweep) = arc(centre, touch[i].0, touch[j].0)?;
        arcs.push(out.add_edge(curve, 0.0, sweep, touch[i].1, touch[j].1)?);
    }
    let middle = (at + touch.iter().fold(Vec3::ZERO, |sum, t| sum + t.0)) / 4.0;
    let flat = |out: &mut Brep, ring: Vec<(EdgeId, bool)>, points: [Point3; 3]| -> Result<FaceId> {
        let n = (points[1] - points[0]).cross(points[2] - points[1]);
        let frame = Frame::new(points[0], n, None)?;
        // The rings are made to run counter-clockwise about these normals; the solid is to be on the other side.
        let outward = frame.z.dot(points[1] - middle) > 0.0;
        let (ring, frame) = if outward { (ring, frame) } else { (ring.into_iter().rev().map(|(e, back)| (e, !back)).collect(), frame.flipped()) };
        let outline = out.add_loop(&ring)?;
        out.add_face(Surface::Plane(Plane::new(frame)?), true, outline, &[])
    };
    let mut shell = Vec::with_capacity(7);
    for i in 0..3 {
        let j = (i + 1) % 3;
        // Face j has the corner, the foot on the edge before it, its own point, and the foot on the edge after it.
        let ring = vec![(down[i], false), (after[i], false), (before[j], false), (down[j], true)];
        shell.push(flat(&mut out, ring, [feet[i].0, touch[j].0, feet[j].0])?);
        let ring = vec![(before[i], false), (after[i], false), (arcs[i], true)];
        shell.push(flat(&mut out, ring, [touch[i].0, feet[i].0, touch[j].0])?);
    }
    // Seen from the centre, which is outside of the solid, the ball's outline has to run counter-clockwise.
    let [a, b, c] = [touch[0].0 - centre, touch[1].0 - centre, touch[2].0 - centre];
    let clockwise = a.dot(b.cross(c)) > 0.0;
    let ring: Vec<(EdgeId, bool)> =
        if clockwise { arcs.iter().rev().map(|&e| (e, true)).collect() } else { arcs.iter().map(|&e| (e, false)).collect() };
    let outline = out.add_loop(&ring)?;
    // Keep the poles of the ball away from its outline.
    let pole = (a + b + c).any_perpendicular().ok_or_else(refuse)?;
    let ball = Sphere::new(Frame::new(centre, pole, Some(a + b + c))?, r)?;
    shell.push(out.add_face(Surface::Sphere(ball), false, outline, &[])?);
    let shell = out.add_shell(&shell)?;
    out.add_solid(&[shell])?;
    Ok(Wedge { convex, solid: out, ends: vec![v], strips: Vec::new(), edge: runs[0].edge })
}

/// The shorter arc about `centre` from `a` to `b`: its circle, on which it starts at zero, and how far it goes.
fn arc(centre: Point3, a: Point3, b: Point3) -> Result<(Curve, f64)> {
    let (x, y) = (a - centre, b - centre);
    let frame = Frame::new(centre, x.cross(y), Some(x))?;
    Ok((Curve::Circle(Circle::new(frame, x.norm())?), x.cross(y).norm().atan2(x.dot(y))))
}

/// When a straight edge runs on into an arc at its end `end`: a point as far on as the tube still meets the part, and where the wedge
/// stops, which is beyond that.
///
/// The arc bends away from the direction of the edge in the plane of one of the faces, and the other face goes on as a cylinder about its
/// axis. The tube is out of the part where the arc has gone down as far as the ball touches the first face.
fn goes_on(brep: &Brep, uses: &[Vec<CoedgeId>], run: &Run, end: usize) -> Result<Option<(Point3, Stop)>> {
    let v = run.ends[end];
    let Some((next, _)) = runs_on(brep, uses, run.edge, v)? else { return Ok(None) };
    let refuse = || BrepError::unsupported(format!("a round that ends at vertex {}, where its edge runs on into another", v.index()));
    let e = brep.edge(next)?;
    let (Curve::Circle(c), Way::Straight(_)) = (&e.curve, run.way) else { return Err(refuse()) };
    let at = run.sections[end].v;
    let down = (c.frame.origin - at) / c.radius;
    let i = (0..2).find(|&i| down.distance(run.inward[end][i]) <= SMOOTH).ok_or_else(refuse)?;
    let shared = bend(brep, uses, next, 0.5 * (e.t0 + e.t1))?;
    let depth = run.radius / (0.5 * run.angle).tan();
    if !run.convex || !shared.convex || !shared.flanks.iter().any(|f| f.face == run.faces[i]) || depth >= c.radius - Tolerance::DEFAULT.linear {
        return Err(refuse());
    }
    let on = (depth * (2.0 * c.radius - depth)).sqrt();
    if (e.t1 - e.t0) < (on / c.radius).asin() {
        return Err(refuse());
    }
    let out = if end == 0 { -run.direction(0) } else { run.direction(1) };
    let slack = END_SLACK * Tolerance::DEFAULT.linear;
    Ok(Some((at + out * (on + slack), (at + out * (0.5 * (on + c.radius)), out))))
}

/// The edge along which a surface meets the plane of a section, from `a` to `b` on the side of `v`, and whether it runs from `b` to `a`.
fn section_edge(out: &mut Brep, tube: &Surface, plane: &Plane, v: Point3, a: (Point3, VertexId), b: (Point3, VertexId)) -> Result<(EdgeId, bool)> {
    let refuse = || BrepError::unsupported("a round whose end is not an ellipse");
    let SurfaceIntersection::Branches(found) = intersect(tube, &Surface::Plane(*plane), &Tolerance::DEFAULT)? else { return Err(refuse()) };
    let curve = found.into_iter().map(|b| b.curve).find(|c| matches!(c, Curve::Circle(_) | Curve::Ellipse(_))).ok_or_else(refuse)?;
    let place = |p: Point3| -> Result<f64> {
        let q = curve.closest_point(p, 0.0, TAU)?;
        if q.distance > Tolerance::DEFAULT.linear { Err(refuse()) } else { Ok(q.t) }
    };
    let (s, t) = (place(a.0)?, place(b.0)?);
    let (on, back) = ((t - s).rem_euclid(TAU), (s - t).rem_euclid(TAU));
    let near = |start: f64, turn: f64| curve.point(start + 0.5 * turn).distance(v);
    if near(s, on) < near(t, back) {
        Ok((out.add_edge(curve, s, s + on, a.1, b.1)?, false))
    } else {
        Ok((out.add_edge(curve, t, t + back, b.1, a.1)?, true))
    }
}

/// The surface that the ball touches all along a run.
fn tube_of(run: &Run) -> Result<Surface> {
    let c = run.sections[0].centre;
    match run.way {
        Way::Straight(d) => Ok(Surface::Cylinder(Cylinder::new(Frame::new(c, d, None)?, run.radius)?)),
        Way::Round { origin, axis, .. } => {
            let h = (c - origin).dot(axis);
            let centre = origin + axis * h;
            let out = c - centre;
            Ok(Surface::Torus(Torus::swept(Frame::new(centre, axis, Some(out))?, out.norm(), run.radius)?))
        }
    }
}

/// The solid between the faces and the tube along runs that follow each other, with flat ends unless it is closed.
fn sweep(brep: &Brep, runs: &[Run], closed: bool) -> Result<Brep> {
    let mut tubes = Vec::with_capacity(runs.len());
    for r in runs {
        tubes.push(tube_of(r)?);
    }
    build_wedge(brep, runs, &tubes, closed, false)
}

/// [`sweep`] with the tubes given; with `pointed` the last run ends at one point.
fn build_wedge(brep: &Brep, runs: &[Run], tubes: &[Surface], closed: bool, pointed: bool) -> Result<Brep> {
    type Uses = [(EdgeId, bool); 3];
    let turned = |(e, back): (EdgeId, bool)| (e, !back);
    let mut out = Brep::new();
    let n = runs.len();
    let mut corners: Vec<[(Point3, VertexId); 3]> = Vec::with_capacity(n + 1);
    let mut sides: Vec<Option<Uses>> = Vec::with_capacity(n + 1);
    for i in 0..=n {
        if closed && i == n {
            corners.push(corners[0]);
            sides.push(sides[0]);
            break;
        }
        // At a joint both runs have the same section.
        let (k, end) = if i < n { (i, 0) } else { (n - 1, 1) };
        let s = &runs[k].sections[end];
        if pointed && i == n {
            let tip = (s.v, out.add_vertex(s.v)?);
            corners.push([tip; 3]);
            sides.push(None);
            break;
        }
        let mut c = Vec::with_capacity(3);
        for p in s.corners() {
            c.push((p, out.add_vertex(p)?));
        }
        let &[v, a, b] = &c[..] else { return Err(BrepError::topology("a section without three corners")) };
        let mut straight = |a: (Point3, VertexId), b: (Point3, VertexId)| -> Result<(EdgeId, bool)> {
            let (line, length) = Line::through(a.0, b.0)?;
            Ok((out.add_edge(Curve::Line(line), 0.0, length, a.1, b.1)?, false))
        };
        let (va, bv) = (straight(v, a)?, straight(b, v)?);
        let square = (a.0 - v.0).cross(b.0 - v.0).normalized().is_some_and(|z| z.cross(runs[k].direction(end)).norm() <= 1.0e-9);
        let ab = if square && !matches!(tubes[k], Surface::Cone(_)) {
            let (curve, turn) = arc(s.centre, a.0, b.0)?;
            (out.add_edge(curve, 0.0, turn, a.1, b.1)?, false)
        } else {
            let plane = Plane::new(Frame::new(v.0, (a.0 - v.0).cross(b.0 - v.0), None)?)?;
            section_edge(&mut out, &tubes[k], &plane, v.0, a, b)?
        };
        corners.push([v, a, b]);
        sides.push(Some([va, ab, bv]));
    }
    let mut shell = Vec::with_capacity(3 * n + 2);
    for (k, run) in runs.iter().enumerate() {
        let (low, high) = (corners[k], corners[k + 1]);
        let mut rails = Vec::with_capacity(3);
        for ((p, from), (q, to)) in low.into_iter().zip(high) {
            rails.push(match run.way {
                Way::Straight(_) => {
                    let (line, length) = Line::through(p, q)?;
                    out.add_edge(Curve::Line(line), 0.0, length, from, to)?
                }
                Way::Round { origin, axis, turn } => {
                    let centre = origin + axis * (p - origin).dot(axis);
                    let circle = Circle::new(Frame::new(centre, axis, Some(p - centre))?, (p - centre).norm())?;
                    out.add_edge(Curve::Circle(circle), 0.0, turn, from, to)?
                }
            });
        }
        let Some(start) = sides[k] else { return Err(BrepError::topology("a round without a start")) };
        // From the edge to the first face, over the tube to the second, and back: seen against the way that is counter-clockwise.
        let (d, [v, a, b]) = (run.direction(0), low.map(|c| c.0));
        let surfaces = [brep.face(run.faces[0])?.surface.clone(), tubes[k].clone(), brep.face(run.faces[1])?.surface.clone()];
        let outward = [(a - v).cross(d), run.sections[0].centre - a.lerp(b, 0.5), (v - b).cross(d)];
        let samples = [v.lerp(a, 0.5), a, b.lerp(v, 0.5)];
        for (i, surface) in surfaces.into_iter().enumerate() {
            let j = (i + 1) % 3;
            let mut ring = vec![start[i], (rails[j], false)];
            if let Some(end) = &sides[k + 1] {
                ring.push(turned(end[i]));
            }
            ring.push((rails[i], true));
            let uv = surface.closest_point(samples[i])?.uv;
            let natural = surface.normal(uv.x, uv.y).ok_or_else(|| BrepError::degenerate("a face without a normal beside a round"))?;
            let outline = out.add_loop(&ring)?;
            shell.push(out.add_face(surface, natural.dot(outward[i]) > 0.0, outline, &[])?);
        }
    }
    if !closed {
        for i in [0, n] {
            let Some(uses) = sides[i] else { continue };
            let [v, a, b] = corners[i].map(|c| c.0);
            let frame = Frame::new(v, (a - v).cross(b - v), None)?;
            // The section runs counter-clockwise about its normal, which looks along the way.
            let last = i == n;
            let ring: Vec<(EdgeId, bool)> = if last { uses.to_vec() } else { uses.iter().rev().map(|&u| turned(u)).collect() };
            let outline = out.add_loop(&ring)?;
            shell.push(out.add_face(Surface::Plane(Plane::new(if last { frame } else { frame.flipped() })?), true, outline, &[])?);
        }
    }
    let shell = out.add_shell(&shell)?;
    out.add_solid(&[shell])?;
    Ok(out)
}

/// `brep` with a round at a straight edge between two planes whose radius changes evenly from `from` at its end `start` to `to` at the other
/// end, where one of them may be zero: then the round comes to a point there.
///
/// The face is the cone that all the balls touch. It ends at the planes of the third faces at both ends, and counts from the
/// balls that touch at the ends of the edge itself.
pub fn fillet_variable(brep: &Brep, edge: EdgeId, start: VertexId, from: f64, to: f64, tol: &Tolerance) -> Result<Brep> {
    if from == to {
        return fillet(brep, &[(edge, from)], tol);
    }
    for r in [from, to] {
        if r != 0.0 {
            check_radius(r, tol)?;
        }
    }
    let uses = brep.edge_uses();
    let large = from.max(to);
    let mut run = Run::new(brep, &uses, edge, large)?;
    // From the larger radius to the smaller.
    let first = if from > to { Some(start) } else { run.ends.into_iter().find(|&v| v != start) };
    if !run.ends.contains(&start) {
        return Err(BrepError::invalid(format!("vertex {} is not an end of edge {}", start.index(), edge.index())));
    }
    if first != Some(run.ends[0]) {
        run = run.reversed();
    }
    let Way::Straight(d) = run.way else { return Err(BrepError::unsupported("a round of an arc with a radius that changes")) };
    let small = from.min(to);
    let length = (run.sections[1].v - run.sections[0].v).dot(d);
    let tip = run.sections[0].v + d * (length * large / (large - small));
    let axis = run.sections[0].centre - tip;
    let half_angle = (large / axis.norm()).clamp(0.0, 1.0).asin();
    let cone = Surface::Cone(Cone::new(Frame::new(tip, axis, None)?, half_angle)?);
    let own = run.chosen();
    // The section of the cone in the plane of a third face, along the lines through its tip.
    let at = run.sections[0];
    let cut = |v: VertexId| -> Result<Section> {
        let (p, n) = stop(brep, &uses, std::slice::from_ref(&own), &own, v)?;
        let meets = |q: Point3| -> Result<Point3> {
            let way = tip - q;
            let slope = way.dot(n);
            if slope.abs() < LEAST_SINE * way.norm() {
                return Err(BrepError::unsupported("an edge that ends at a face along it"));
            }
            Ok(q + way * ((p - q).dot(n) / slope))
        };
        Ok(Section { v: meets(at.v)?, a: meets(at.a)?, b: meets(at.b)?, centre: meets(at.centre)? })
    };
    let pointed = small == 0.0;
    let end = run.sections[1].v;
    run.sections = [cut(run.ends[0])?, if pointed { Section { v: end, a: end, b: end, centre: end } } else { cut(run.ends[1])? }];
    let [low, high] = run.sections.map(|s| s.corners());
    if low.iter().zip(&high).any(|(p, q)| (*q - *p).dot(d) <= tol.linear) {
        return Err(too_large(edge));
    }
    let strips = [0, 1].map(|i| straight_touch(brep, &uses, run.faces[i], low[i + 1], high[i + 1], tol).map_err(|e| larger(edge, e)));
    for s in strips {
        s?;
    }
    let solid = build_wedge(brep, std::slice::from_ref(&run), &[cone], false, pointed)?;
    apply(brep, &[Wedge { convex: run.convex, solid, ends: Vec::new(), strips: Vec::new(), edge }], tol)
}
