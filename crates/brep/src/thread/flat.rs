// SPDX-License-Identifier: MIT OR Apache-2.0
//! One turn of the ring laid out flat, with the grooves cut from it.
//!
//! The coordinates are the distance from the axis as `x`, the angle times [`Flat::scale`] as `y` and the height as `z`, which
//! keeps the orientation of space.

use super::graft::Ring;
use super::{Hand, Work, polygon, refuse};
use crate::boolean::{BooleanOp, boolean};
use crate::build;
use crate::curve::{Curve, Line};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Vec2, Vec3};
use crate::profile::Profile;
use crate::surface::{Plane, Surface};
use crate::tol::Tolerance;
use crate::topology::{Brep, VertexId};
use std::f64::consts::TAU;

/// How far past the crests the tool goes, as a share of the pitch.
const PAST_CREST: f64 = 0.1;
/// How far past the crests a groove that runs out of the material has its root at the end of the runout, likewise.
const CLEAR: f64 = 0.05;
/// Where a groove ends or begins (radians), so that nothing is likely to fall on the half-plane where the turn begins.
const PHASES: [f64; 2] = [1.0, 2.3];
/// How far a tool goes past the turn on either side, as a share of it.
const OVERLAP: f64 = 0.02;

/// The ring with its grooves, flat.
pub(super) struct Flat {
    pub solid: Brep,
    /// Length of `y` per radian.
    pub scale: f64,
}

/// A stretch of a groove along which it moves evenly: from one height of its centre line to another, and how far its section is
/// moved out of the material at each.
struct Stretch {
    from: f64,
    to: f64,
    out: [f64; 2],
}

pub(super) fn cut(work: &Work, ring: &Ring, tol: &Tolerance) -> Result<Flat> {
    let scale = work.radius;
    let turn = TAU * scale;
    let slab = |corners: Vec<Vec2>| build::extrude(&Profile::new(polygon(corners)?), &Frame::from_xy(Vec3::Y * turn, Vec3::X, Vec3::Z)?, turn, tol);
    let mut solid = slab(ring.outline())?;
    for tool in tools(work, ring, scale)? {
        solid = boolean(&solid, &tool, BooleanOp::Difference, tol)?;
    }
    for below in ring.beyond_shoulders(work) {
        solid = boolean(&solid, &slab(below)?, BooleanOp::Union, tol)?;
    }
    if solid.solid_count() != 1 {
        return Err(refuse("its groove cuts the part in two"));
    }
    Ok(Flat { solid, scale })
}

/// The grooves as prisms, those that touch each other in different solids.
fn tools(work: &Work, ring: &Ring, scale: f64) -> Result<Vec<Brep>> {
    let t = work.thread;
    let (s, side) = (&t.section, work.side);
    let [back, ahead] = s.flanks.map(f64::tan);
    let half = 0.5 * s.root_width;
    if s.root_width + work.depth * (back + ahead) >= t.pitch * (1.0 - 1.0e-6) {
        return Err(BrepError::invalid("the groove is as wide as the pitch, so nothing is left between its turns"));
    }
    let (low, high) = ring.heights();
    let reach = |tan: f64, past: f64| half + (work.depth + past * t.pitch) * tan;
    let margin = 0.01 * t.pitch;
    // The heights of the centre line where the groove begins and ends.
    let first = low - reach(ahead, 0.0) - margin;
    let through = high + reach(back, 0.0) + margin;
    let shoulder = ring.stops[1].shoulder;
    let last = match work.length {
        Some(l) => l,
        None if t.runout > 0.0 && shoulder => high - reach(ahead, CLEAR),
        None if t.runout > 0.0 => return Err(BrepError::invalid("a groove that runs out needs a shoulder or a length to end at")),
        None => through,
    };
    let clear = work.depth + CLEAR * t.pitch;
    let stretches = if t.runout > 0.0 {
        if last - t.runout <= first {
            return Err(BrepError::invalid("the groove runs out over more than its length"));
        }
        vec![Stretch { from: first, to: last - t.runout, out: [0.0; 2] }, Stretch { from: last - t.runout, to: last, out: [0.0, clear] }]
    } else {
        vec![Stretch { from: first, to: last, out: [0.0; 2] }]
    };
    let lead = t.pitch * t.starts as f64;
    if (last - first) / t.pitch > super::MAX_TURNS {
        return Err(BrepError::OutOfRange(format!("a thread of more than {} turns", super::MAX_TURNS)));
    }
    // The section about its centre line, from the root outwards.
    let section: Vec<Vec2> = [
        (0.0, -half),
        (0.0, half),
        (work.depth, half + work.depth * ahead),
        (work.depth + PAST_CREST * t.pitch, half + work.depth * ahead),
        (work.depth + PAST_CREST * t.pitch, -half - work.depth * back),
        (work.depth, -half - work.depth * back),
    ]
    .map(|(out, z)| Vec2::new(side * out, z))
    .to_vec();
    let hands: &[f64] = match t.hand {
        Hand::Right => &[1.0],
        Hand::Left => &[-1.0],
        Hand::Both => &[1.0, -1.0],
    };
    let mut out = Vec::new();
    for (&hand, phase) in hands.iter().zip(PHASES) {
        let per_height = hand * TAU / lead;
        for stretch in &stretches {
            let mut tool = Brep::new();
            for start in 0..t.starts {
                let phase = phase + TAU * start as f64 / t.starts as f64;
                let angle = |z: f64| phase + (z - last) * per_height;
                prisms(work, stretch, &angle, per_height, &section, scale, &mut tool)?;
            }
            out.push(tool);
        }
    }
    Ok(out)
}

/// A stretch of groove cut into turns, each moved to the first.
fn prisms(work: &Work, stretch: &Stretch, angle: &dyn Fn(f64) -> f64, per_height: f64, section: &[Vec2], scale: f64, tool: &mut Brep) -> Result<()> {
    let at_height = |z: f64| {
        let share = (z - stretch.from) / (stretch.to - stretch.from);
        Vec2::new(work.root(z) + work.side * (stretch.out[0] + (stretch.out[1] - stretch.out[0]) * share), z)
    };
    let (a, b) = (angle(stretch.from), angle(stretch.to));
    let (lo, hi) = (a.min(b), a.max(b));
    let height = |angle: f64| stretch.from + (angle - a) / per_height;
    let (first, last) = ((lo / TAU).floor() as i64, (hi / TAU).ceil() as i64);
    for k in first..last {
        let begins = k as f64 * TAU;
        // To the end of the groove, or a little past the turn.
        let from = if lo > begins { lo } else { begins - OVERLAP * TAU };
        let to = if hi < begins + TAU { hi } else { begins + TAU + OVERLAP * TAU };
        if to - from < 1.0e-9 {
            continue;
        }
        let place = |angle: f64| {
            let c = at_height(height(angle));
            section.iter().map(|p| Vec3::new(c.x + p.x, (angle - begins) * scale, c.y + p.y)).collect::<Vec<_>>()
        };
        prism(tool, &place(from), &place(to))?;
    }
    Ok(())
}

/// The solid between two equal polygons, one moved from the other.
fn prism(brep: &mut Brep, from: &[Vec3], to: &[Vec3]) -> Result<()> {
    let n = from.len();
    let normal = (0..n).map(|i| from[i].cross(from[(i + 1) % n])).fold(Vec3::ZERO, |a, b| a + b);
    let along = to.first().copied().unwrap_or(Vec3::ZERO) - from.first().copied().unwrap_or(Vec3::ZERO);
    // Both polygons run counter-clockwise seen against the direction from the first to the second.
    let order = |points: &[Vec3]| {
        let mut points = points.to_vec();
        if normal.dot(along) < 0.0 {
            points.reverse();
        }
        points
    };
    let (from, to) = (order(from), order(to));
    let mut corners = |points: &[Vec3]| points.iter().map(|&p| brep.add_vertex(p)).collect::<Result<Vec<VertexId>>>();
    let (low, high) = (corners(&from)?, corners(&to)?);
    let mut edge = |a: (Vec3, VertexId), b: (Vec3, VertexId)| {
        let (line, length) = Line::through(a.0, b.0)?;
        brep.add_edge(Curve::Line(line), 0.0, length, a.1, b.1)
    };
    let (mut bottom, mut top, mut up) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..n {
        let j = (i + 1) % n;
        bottom.push(edge((from[i], low[i]), (from[j], low[j]))?);
        top.push(edge((to[i], high[i]), (to[j], high[j]))?);
        up.push(edge((from[i], low[i]), (to[i], high[i]))?);
    }
    let mut faces = Vec::new();
    let mut face = |brep: &mut Brep, corner: [Vec3; 3], uses: &[_]| -> Result<()> {
        // Three corners in the order in which the loop runs through them.
        let frame = Frame::from_xy(corner[0], corner[1] - corner[0], corner[2] - corner[1])?;
        let outer = brep.add_loop(uses)?;
        faces.push(brep.add_face(Surface::Plane(Plane::new(frame)?), true, outer, &[])?);
        Ok(())
    };
    face(brep, [from[2], from[1], from[0]], &bottom.iter().rev().map(|&e| (e, true)).collect::<Vec<_>>())?;
    face(brep, [to[0], to[1], to[2]], &top.iter().map(|&e| (e, false)).collect::<Vec<_>>())?;
    for i in 0..n {
        let j = (i + 1) % n;
        face(brep, [from[i], from[j], to[j]], &[(bottom[i], false), (up[j], false), (top[i], true), (up[i], true)])?;
    }
    let shell = brep.add_shell(&faces)?;
    brep.add_solid(&[shell])?;
    Ok(())
}
