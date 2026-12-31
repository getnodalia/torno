// SPDX-License-Identifier: MIT OR Apache-2.0
//! Chamfers: an edge replaced by a flat between a line on each of its two faces.
//!
//! [`chamfer`] makes a wedge for every edge, whose sides are strips of the two faces and the flat between them,
//! and cuts it off the part when the edge is convex or joins it when it is concave. The wedge is
//!
//! * a prism for a straight edge between two planes. At each end it stops at the plane of the third face that meets there, so
//!   nothing beyond the edge is touched. Two chosen edges that meet at a corner overlap there and make a mitre by
//!   themselves, and three make a point. Where the third edge of the corner bends the other way (the inner corner of an
//!   L) the wedges would leave a gap, so both are carried on to the plane of the mitre;
//! * a triangle turned about the axis for a circle between a plane, a cylinder or a cone and another of them. It has to be whole;
//!   where it is cut into several edges, any one of them stands for all.
//!
//! The distances are measured on the faces, square to the edge. Both lines must run their whole length on their faces, and the
//! chamfers of two edges that do not meet must not overlap: a chamfer that would use up a face, run into a hole or cut
//! the part in two is refused
//! and not guessed at.
//!
//! Refused as unsupported too: arcs and other curves, edges that end where there are not exactly three edges and three planar
//! faces, corners where a convex and a concave edge are both chosen, and what [`crate::boolean`] refuses (two cones above all).

use crate::boolean::{BooleanOp, boolean, contacts, share_volume};
use crate::build::revolve;
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec2, Vec3, angle_between};
use crate::profile::Profile2;
use crate::region::FaceRegion;
use crate::surface::{Cylinder, Plane, Surface};
use crate::tol::Tolerance;
use crate::topology::{Brep, CoedgeId, EdgeId, FaceId, VertexId};
use std::f64::consts::{PI, TAU};

/// The least sine of the angle between two faces, or between an edge and the plane it ends at.
pub(crate) const LEAST_SINE: f64 = 1.0e-6;
/// How finely the border of a face is cut to tell whether a point is on it (mm).
const BORDER_CHORD: f64 = 1.0e-5;
/// How far from the end of a wedge its line may meet the border of the face, in linear tolerances.
const END_SLACK: f64 = 10.0;

/// How far a chamfer reaches from its edge, measured on the faces and square to the edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Setback {
    /// The same on both faces.
    Equal(f64),
    /// `distance` on the face `on` and `other` on the other one.
    Sides { on: FaceId, distance: f64, other: f64 },
    /// `distance` on the face `on`, from where the flat goes into the part at `angle` (radians) to that face.
    Angle { on: FaceId, distance: f64, angle: f64 },
}

/// One of the two faces at an edge.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Flank {
    pub face: FaceId,
    /// Along the face, square to the edge and away from it.
    pub inward: Vec3,
    /// How far the chamfer reaches along it.
    pub reach: f64,
}

/// Which way an edge bends, and its faces, seen at one point of it. The reaches are zero.
pub(crate) struct Bend {
    pub flanks: [Flank; 2],
    pub convex: bool,
    /// Between the two faces, on the side where it is less than half a turn.
    pub angle: f64,
}

pub(crate) enum Shape {
    /// From the start of the edge to its end, by its direction.
    Straight {
        ends: [VertexId; 2],
        along: Vec3,
    },
    Round(Circle),
}

pub(crate) struct Chosen {
    pub edge: EdgeId,
    pub flanks: [Flank; 2],
    pub convex: bool,
    pub shape: Shape,
    /// The edge itself, and for a circle all others it consists of.
    pub whole: Vec<EdgeId>,
}

/// The part of a face that a chamfer takes away.
pub(crate) enum Strip {
    /// Corners in order.
    Flat([Point3; 4]),
    /// Between two circles about one centre in a plane.
    Ring { center: Point3, inner: f64, outer: f64 },
    /// Between two heights over a point along the axis of a cylinder or cone.
    Belt { origin: Point3, axis: Vec3, low: f64, high: f64 },
}

/// `brep` with a chamfer at each of the edges. The ids are those of `brep`; all chamfers are made at once, so that they
/// meet at corners. See the [module documentation](self) for what is refused.
pub fn chamfer(brep: &Brep, edges: &[(EdgeId, Setback)], tol: &Tolerance) -> Result<Brep> {
    if edges.is_empty() {
        return Err(BrepError::invalid("a chamfer needs at least one edge"));
    }
    let uses = brep.edge_uses();
    let mut chosen: Vec<Chosen> = Vec::with_capacity(edges.len());
    for &(edge, setback) in edges {
        let next = choose(brep, &uses, edge, setback, tol)?;
        match chosen.iter().find(|c| c.whole.contains(&edge)) {
            None => chosen.push(next),
            // Another edge of the same circle, with the same chamfer.
            Some(c) if c.edge != edge && next.flanks.iter().all(|f| c.flanks.iter().any(|g| (g.face, g.reach) == (f.face, f.reach))) => {}
            Some(_) => return Err(BrepError::invalid(format!("edge {} is given twice", edge.index()))),
        }
    }
    let mut wedges = Vec::with_capacity(chosen.len());
    let mut strips: Vec<[(FaceId, Strip); 2]> = Vec::with_capacity(chosen.len());
    for c in &chosen {
        let (wedge, strip) = match &c.shape {
            Shape::Straight { ends, along } => straight(brep, &uses, &chosen, c, *ends, *along, tol)?,
            Shape::Round(circle) => round(brep, &uses, c, circle, tol)?,
        };
        wedges.push((c.convex, wedge));
        strips.push(strip);
    }
    // Those of a convex and a concave edge are on different sides of a face between them, so they can share a strip and no volume.
    let all = || chosen.iter().zip(&strips).zip(&wedges);
    for (i, ((a, sa), (_, wa))) in all().enumerate() {
        for ((b, sb), (_, wb)) in all().skip(i + 1) {
            if !meet(a, b) && (overlap(sa, sb, tol) || share_volume(wa, wb, tol)?) {
                return Err(BrepError::unsupported(format!("the chamfers of edges {} and {} overlap", a.edge.index(), b.edge.index())));
            }
        }
    }
    let mut part = brep.clone();
    for (convex, wedge) in &wedges {
        part = boolean(&part, wedge, if *convex { BooleanOp::Difference } else { BooleanOp::Union }, tol)?;
    }
    if part.solid_count() != brep.solid_count() {
        return Err(BrepError::unsupported("a chamfer that cuts through the part or joins two of its solids"));
    }
    Ok(part)
}

/// The two faces of an edge at the point of it with parameter `t`.
pub(crate) fn bend(brep: &Brep, uses: &[Vec<CoedgeId>], edge: EdgeId, t: f64) -> Result<Bend> {
    let e = brep.edge(edge)?;
    let Some(&[first, second]) = uses.get(edge.index()).map(Vec::as_slice) else {
        return Err(BrepError::topology(format!("edge {} is not shared by two faces", edge.index())));
    };
    let p = e.curve.point(t);
    let ahead = e.curve.derivative(t).normalized().ok_or_else(|| BrepError::degenerate("an edge that stops"))?;
    let flank = |c: CoedgeId| -> Result<(Flank, Vec3)> {
        let c = brep.coedge(c)?;
        let face = brep.loop_(c.owner)?.face.ok_or_else(|| BrepError::topology("a loop without a face"))?;
        let f = brep.face(face)?;
        let uv = f.surface.closest_point(p)?.uv;
        let normal = f.surface.normal(uv.x, uv.y).ok_or_else(|| BrepError::degenerate("a face without a normal at its edge"))?;
        let normal = if f.same_sense { normal } else { -normal };
        // The face lies to the left of its loop.
        let inward = normal.cross(if c.reversed { -ahead } else { ahead });
        Ok((Flank { face, inward, reach: 0.0 }, normal))
    };
    let ((a, normal), (b, _)) = (flank(first)?, flank(second)?);
    if a.face == b.face {
        return Err(BrepError::unsupported(format!("edge {} has the same face on both sides", edge.index())));
    }
    let angle = angle_between(a.inward, b.inward).ok_or_else(|| BrepError::degenerate("a face without a direction at its edge"))?;
    if angle.sin() < LEAST_SINE {
        return Err(BrepError::unsupported(format!(
            "the faces at edge {} are tangent to each other: there is nothing to round or to cut off",
            edge.index()
        )));
    }
    Ok(Bend { flanks: [a, b], convex: normal.dot(b.inward) < 0.0, angle })
}

fn choose(brep: &Brep, uses: &[Vec<CoedgeId>], edge: EdgeId, setback: Setback, tol: &Tolerance) -> Result<Chosen> {
    let e = brep.edge(edge)?;
    let Bend { mut flanks, convex, angle } = bend(brep, uses, edge, 0.5 * (e.t0 + e.t1))?;
    let [first, second] = &mut flanks;
    let mut reaches = |on: FaceId, distance: f64, other: f64| -> Result<()> {
        (first.reach, second.reach) = match on {
            on if on == first.face => (distance, other),
            on if on == second.face => (other, distance),
            _ => return Err(BrepError::invalid(format!("face {} is not at edge {}", on.index(), edge.index()))),
        };
        Ok(())
    };
    match setback {
        Setback::Equal(d) => (first.reach, second.reach) = (d, d),
        Setback::Sides { on, distance, other } => reaches(on, distance, other)?,
        Setback::Angle { on, distance, angle: slope } => {
            if !(slope > 0.0 && slope + angle < PI) {
                return Err(BrepError::OutOfRange(format!(
                    "a chamfer at {slope} rad to a face never meets the other face, which is at {angle} rad to it"
                )));
            }
            // The law of sines in the triangle of the edge and the two lines.
            reaches(on, distance, distance * slope.sin() / (slope + angle).sin())?;
        }
    }
    for reach in flanks.iter().map(|f| f.reach) {
        if !reach.is_finite() {
            return Err(BrepError::non_finite("chamfer distance"));
        }
        if !(reach > tol.linear && reach <= crate::tol::MAX_MODEL_EXTENT) {
            return Err(BrepError::OutOfRange(format!("a chamfer distance of {reach} mm")));
        }
    }
    let surfaces = [&brep.face(flanks[0].face)?.surface, &brep.face(flanks[1].face)?.surface];
    let mut whole = vec![edge];
    let shape = match &e.curve {
        Curve::Line(l) if surfaces.iter().all(|s| matches!(s, Surface::Plane(_))) => Shape::Straight { ends: [e.start, e.end], along: l.direction },
        Curve::Circle(c)
            if surfaces.iter().all(|s| matches!(s, Surface::Plane(_) | Surface::Cylinder(_) | Surface::Cone(_)))
                && let Some(arcs) = circle_of(brep, uses, c, [flanks[0].face, flanks[1].face], tol)? =>
        {
            whole = arcs;
            Shape::Round(*c)
        }
        _ => {
            return Err(BrepError::unsupported(format!(
                "a chamfer of edge {}: only straight edges between planes and circles that go all the way round between planes, cylinders and cones",
                edge.index()
            )));
        }
    };
    Ok(Chosen { edge, flanks, convex, shape, whole })
}

/// The edges between two faces that make up the whole of a circle, if they do.
pub(crate) fn circle_of(brep: &Brep, uses: &[Vec<CoedgeId>], c: &Circle, faces: [FaceId; 2], tol: &Tolerance) -> Result<Option<Vec<EdgeId>>> {
    let mut arcs = Vec::new();
    let mut turn = 0.0;
    for id in brep.edge_ids() {
        let e = brep.edge(id)?;
        let Curve::Circle(o) = &e.curve else { continue };
        let same = tol.same_point(o.frame.origin, c.frame.origin)
            && (o.radius - c.radius).abs() <= tol.linear
            && o.frame.z.cross(c.frame.z).norm() * c.radius <= tol.linear;
        if !same {
            continue;
        }
        let Some(&[a, b]) = uses.get(id.index()).map(Vec::as_slice) else { continue };
        let face = |u: CoedgeId| -> Result<Option<FaceId>> { Ok(brep.loop_(brep.coedge(u)?.owner)?.face) };
        let (a, b) = (face(a)?, face(b)?);
        if [a, b] == faces.map(Some) || [b, a] == faces.map(Some) {
            arcs.push(id);
            turn += e.t1 - e.t0;
        }
    }
    Ok(((turn - TAU).abs() * c.radius <= tol.linear).then_some(arcs))
}

/// Whether two edges end at one vertex.
fn meet(a: &Chosen, b: &Chosen) -> bool {
    match (&a.shape, &b.shape) {
        (Shape::Straight { ends: x, .. }, Shape::Straight { ends: y, .. }) => x.iter().any(|v| y.contains(v)),
        _ => false,
    }
}

/// The plane (a point and a normal) at which the wedge of `c` stops at its end `v`.
pub(crate) fn stop(brep: &Brep, uses: &[Vec<CoedgeId>], chosen: &[Chosen], c: &Chosen, v: VertexId) -> Result<(Point3, Vec3)> {
    let refuse = || BrepError::unsupported(format!("a chamfer or round that ends at vertex {}, which is no corner of three planes", v.index()));
    let mut others = Vec::new();
    for id in brep.edge_ids() {
        let e = brep.edge(id)?;
        if id != c.edge && (e.start == v || e.end == v) {
            others.push(id);
        }
    }
    let &[p, q] = others.as_slice() else { return Err(refuse()) };
    let at = brep.vertex(v)?.point;
    // The other two edges by the face of `c` they lie on, with the third face on their other side.
    let mut third = None;
    let mut sides = Vec::with_capacity(2);
    for id in [p, q] {
        let e = brep.edge(id)?;
        let b = bend(brep, uses, id, 0.5 * (e.t0 + e.t1))?;
        let own = b.flanks.iter().find(|f| c.flanks.iter().any(|g| g.face == f.face)).ok_or_else(refuse)?;
        let far = b.flanks.iter().find(|f| f.face != own.face).ok_or_else(refuse)?;
        if e.start == e.end || third.is_some_and(|t| t != far.face) {
            return Err(refuse());
        }
        third = Some(far.face);
        let mate = chosen.iter().find(|m| m.edge == id);
        if mate.is_some() && b.convex != c.convex {
            return Err(BrepError::unsupported(format!("chamfers or rounds of a convex and a concave edge that meet at vertex {}", v.index())));
        }
        sides.push((own.face, id, b.convex, mate));
    }
    let Surface::Plane(end) = &brep.face(third.ok_or_else(refuse)?)?.surface else { return Err(refuse()) };
    if sides[0].0 == sides[1].0 {
        return Err(refuse());
    }
    // Two chosen edges that bend one way, and a third that bends the other way.
    for (i, (shared, _, _, mate)) in sides.iter().enumerate() {
        let (_, corner, convex, _) = &sides[1 - i];
        if let Some(mate) = mate
            && *convex != c.convex
        {
            return mitre(brep, c, mate, *shared, *corner, v);
        }
    }
    Ok((at, end.frame.z))
}

/// The plane in which the wedges of `a` and `b` meet at the vertex `v`, when both have `shared` for a face and the edge `corner`
/// is between their other two faces.
fn mitre(brep: &Brep, a: &Chosen, b: &Chosen, shared: FaceId, corner: EdgeId, v: VertexId) -> Result<(Point3, Vec3)> {
    let at = brep.vertex(v)?.point;
    let e = brep.edge(corner)?;
    let down = brep.vertex(if e.start == v { e.end } else { e.start })?.point - at;
    let down = down.normalized().ok_or_else(|| BrepError::degenerate("an edge without a length"))?;
    let refuse = |why: &str| BrepError::unsupported(format!("chamfers or rounds that meet at vertex {} {why}", v.index()));
    // On the shared face, and how far down the corner the other line gets.
    let split = |c: &Chosen| -> Result<(Flank, f64)> {
        let on = c.flanks.iter().find(|f| f.face == shared).ok_or_else(|| refuse("without a common face"))?;
        let off = c.flanks.iter().find(|f| f.face != shared).ok_or_else(|| refuse("without a common face"))?;
        let slope = down.dot(off.inward);
        if slope < LEAST_SINE {
            return Err(refuse("on a face that turns back there"));
        }
        Ok((*on, off.reach / slope))
    };
    let ((f, depth), (g, other)) = (split(a)?, split(b)?);
    if (depth - other).abs() > Tolerance::DEFAULT.linear {
        return Err(refuse("at different depths in an inner corner"));
    }
    let c = f.inward.dot(g.inward);
    let s = 1.0 - c * c;
    if s < LEAST_SINE {
        return Err(refuse("in line with each other"));
    }
    let inner = f.inward * ((f.reach - c * g.reach) / s) + g.inward * ((g.reach - c * f.reach) / s);
    let normal = inner.cross(down).normalized().ok_or_else(|| refuse("in one plane"))?;
    Ok((at, normal))
}

type Wedge = (Brep, [(FaceId, Strip); 2]);

fn straight(brep: &Brep, uses: &[Vec<CoedgeId>], chosen: &[Chosen], c: &Chosen, ends: [VertexId; 2], along: Vec3, tol: &Tolerance) -> Result<Wedge> {
    let [a, b] = &c.flanks;
    let from = brep.vertex(ends[0])?.point;
    let section = |v: VertexId| -> Result<[Point3; 3]> {
        let (at, normal) = stop(brep, uses, chosen, c, v)?;
        let slope = along.dot(normal);
        if slope.abs() < LEAST_SINE {
            return Err(BrepError::unsupported("an edge that ends at a face along it"));
        }
        let meets = |p: Point3| p + along * ((at - p).dot(normal) / slope);
        Ok([brep.vertex(v)?.point, meets(from + a.inward * a.reach), meets(from + b.inward * b.reach)])
    };
    let (low, high) = (section(ends[0])?, section(ends[1])?);
    if low.iter().zip(&high).any(|(p, q)| (*q - *p).dot(along) <= tol.linear) {
        return Err(BrepError::unsupported(format!("a chamfer that comes to a point before the end of edge {}", c.edge.index())));
    }
    for (i, f) in [(1, a), (2, b)] {
        let across = Surface::Plane(Plane::new(Frame::new(low[i], f.inward, None)?)?);
        let length = (high[i] - low[i]).dot(along);
        let slack = END_SLACK * tol.linear;
        let within = |p: Point3| (p - low[i]).dot(along) > slack && (p - low[i]).dot(along) < length - slack;
        on_face(brep, uses, f.face, low[i].lerp(high[i], 0.5), &across, &within, tol)?;
    }
    let strip = |i: usize| Strip::Flat([low[0], high[0], high[i], low[i]]);
    Ok((prism(&low, &high)?, [(a.face, strip(1)), (b.face, strip(2))]))
}

/// The solid between two triangles in planes that cross the lines between their corners.
fn prism(low: &[Point3; 3], high: &[Point3; 3]) -> Result<Brep> {
    let mut out = Brep::new();
    let points = [low[0], low[1], low[2], high[0], high[1], high[2]];
    let mut ids = Vec::with_capacity(6);
    for p in points {
        ids.push(out.add_vertex(p)?);
    }
    let normal_of = |ring: &[usize]| {
        let origin = points[ring[0]];
        let sum = ring.windows(2).fold(Vec3::ZERO, |n, w| n + (points[w[0]] - origin).cross(points[w[1]] - origin));
        sum.normalized().ok_or_else(|| BrepError::degenerate("a chamfer without a width"))
    };
    let mut rings: [Vec<usize>; 5] = [vec![0, 1, 2], vec![3, 5, 4], vec![0, 3, 4, 1], vec![1, 4, 5, 2], vec![2, 5, 3, 0]];
    if normal_of(&rings[0])?.dot(high[0] - low[0]) > 0.0 {
        rings.iter_mut().for_each(|r| r.reverse());
    }
    let mut edges: Vec<(usize, usize, EdgeId)> = Vec::with_capacity(9);
    let mut faces = Vec::with_capacity(5);
    for ring in &rings {
        let mut uses = Vec::with_capacity(ring.len());
        for (k, &i) in ring.iter().enumerate() {
            let j = ring[(k + 1) % ring.len()];
            let known = edges.iter().find(|e| (e.0, e.1) == (j, i)).map(|e| e.2);
            uses.push(match known {
                Some(e) => (e, true),
                None => {
                    let (line, length) = Line::through(points[i], points[j])?;
                    let e = out.add_edge(Curve::Line(line), 0.0, length, ids[i], ids[j])?;
                    edges.push((i, j, e));
                    (e, false)
                }
            });
        }
        let frame = Frame::new(points[ring[0]], normal_of(ring)?, Some(points[ring[1]] - points[ring[0]]))?;
        let outline = out.add_loop(&uses)?;
        faces.push(out.add_face(Surface::Plane(Plane::new(frame)?), true, outline, &[])?);
    }
    let shell = out.add_shell(&faces)?;
    out.add_solid(&[shell])?;
    Ok(out)
}

fn round(brep: &Brep, uses: &[Vec<CoedgeId>], c: &Chosen, circle: &Circle, tol: &Tolerance) -> Result<Wedge> {
    let f = &circle.frame;
    // The flanks were found opposite the seam, half a turn on, or wherever the middle of the edge is.
    let e = brep.edge(c.edge)?;
    let out = (e.curve.point(0.5 * (e.t0 + e.t1)) - f.origin).normalized().ok_or_else(|| BrepError::degenerate("a circle without a radius"))?;
    let corner = |k: &Flank| Vec2::new(circle.radius + k.inward.dot(out) * k.reach, k.inward.dot(f.z) * k.reach);
    let mut section = vec![Vec2::new(circle.radius, 0.0)];
    let mut strips = Vec::with_capacity(2);
    for k in &c.flanks {
        let q = corner(k);
        if q.x <= tol.linear {
            return Err(BrepError::unsupported("a chamfer that reaches the axis of its circle"));
        }
        let level = Frame { origin: f.origin + f.z * q.y, ..*f };
        let (strip, across) = match &brep.face(k.face)?.surface {
            Surface::Plane(_) => {
                let (inner, outer) = (q.x.min(circle.radius), q.x.max(circle.radius));
                (Strip::Ring { center: f.origin, inner, outer }, Surface::Cylinder(Cylinder::new(level, q.x)?))
            }
            _ => {
                let (low, high) = (q.y.min(0.0), q.y.max(0.0));
                (Strip::Belt { origin: f.origin, axis: f.z, low, high }, Surface::Plane(Plane::new(level)?))
            }
        };
        on_face(brep, uses, k.face, level.origin + out * q.x, &across, &|_| true, tol)?;
        strips.push(strip);
        section.push(q);
    }
    let wedge = revolve(&Profile2::polygon(&section)?, f, tol)?;
    let mut strips = strips.into_iter();
    match (strips.next(), strips.next()) {
        (Some(a), Some(b)) => Ok((wedge, [(c.flanks[0].face, a), (c.flanks[1].face, b)])),
        _ => Err(BrepError::topology("an edge without two faces")),
    }
}

/// That a line on the surface of a face lies on the face itself: `middle`, a point of it, does, and no edge of the face meets it.
/// The line is where the surface meets `across`, as far as it is `within`.
pub(crate) fn on_face(
    brep: &Brep,
    uses: &[Vec<CoedgeId>],
    face: FaceId,
    middle: Point3,
    across: &Surface,
    within: &dyn Fn(Point3) -> bool,
    tol: &Tolerance,
) -> Result<()> {
    let refuse = || BrepError::unsupported(format!("a chamfer or round that is wider than face {}, or runs into a hole in it", face.index()));
    for l in brep.face_loops(face)? {
        for &c in &brep.loop_(l)?.coedges {
            let id = brep.coedge(c)?.edge;
            // A seam has the face on both sides and is no border.
            let mut seam = true;
            for &u in uses.get(id.index()).into_iter().flatten() {
                seam &= brep.loop_(brep.coedge(u)?.owner)?.face == Some(face);
            }
            if seam {
                continue;
            }
            let e = brep.edge(id)?;
            let met = match contacts(e, across, tol)? {
                Some(places) => places.into_iter().any(|t| within(e.curve.point(t))),
                // On the line: one that covers a part of it ends there or passes its middle.
                None => {
                    let nearest = e.curve.closest_point(middle, e.t0, e.t1)?.point;
                    [e.curve.point(e.t0), e.curve.point(e.t1), nearest].into_iter().any(within)
                }
            };
            if met {
                return Err(refuse());
            }
        }
    }
    if FaceRegion::of_face(brep, brep.face(face)?, BORDER_CHORD)?.contains(middle)? { Ok(()) } else { Err(refuse()) }
}

/// Whether two chamfers take or touch a common part of a face.
pub(crate) fn overlap(a: &[(FaceId, Strip); 2], b: &[(FaceId, Strip); 2], tol: &Tolerance) -> bool {
    a.iter().any(|(f, x)| b.iter().any(|(g, y)| f == g && !apart(x, y, tol.linear)))
}

/// Whether two strips of one face are more than `gap` apart.
fn apart(a: &Strip, b: &Strip, gap: f64) -> bool {
    match (a, b) {
        (Strip::Flat(p), Strip::Flat(q)) => {
            // Convex outlines in one plane: apart when a side of one has all of the other beyond it.
            let beyond = |p: &[Point3; 4], q: &[Point3; 4]| {
                let normal = (p[2] - p[0]).cross(p[3] - p[1]);
                (0..4).any(|i| {
                    let out = (p[(i + 1) % 4] - p[i]).cross(normal).normalized();
                    out.is_some_and(|out| q.iter().all(|x| (*x - p[i]).dot(out) > gap))
                })
            };
            beyond(p, q) || beyond(q, p)
        }
        (Strip::Ring { center, inner, outer }, Strip::Ring { center: c, inner: i, outer: o }) => {
            let d = center.distance(*c);
            d > outer + o + gap || *inner > d + o + gap || *i > d + outer + gap
        }
        (Strip::Ring { center, inner, outer }, Strip::Flat(p)) | (Strip::Flat(p), Strip::Ring { center, inner, outer }) => {
            let farthest = p.iter().map(|x| x.distance(*center)).fold(0.0, f64::max);
            let normal = (p[2] - p[0]).cross(p[3] - p[1]);
            let within = (0..4).all(|i| (p[(i + 1) % 4] - p[i]).cross(normal).dot(*center - p[i]) <= 0.0);
            let nearest = (0..4).map(|i| crate::region::distance_to_segment(*center, p[i], p[(i + 1) % 4])).fold(f64::INFINITY, f64::min);
            farthest + gap < *inner || (!within && nearest > outer + gap)
        }
        (Strip::Belt { origin, axis, low, high }, Strip::Belt { origin: o, axis: d, low: l, high: h }) => {
            let at = (*o - *origin).dot(*axis);
            let (l, h) = if axis.dot(*d) > 0.0 { (at + l, at + h) } else { (at - h, at - l) };
            l > high + gap || *low > h + gap
        }
        // A belt is on a round face and the others are on planes.
        (Strip::Belt { .. }, _) | (_, Strip::Belt { .. }) => false,
    }
}
