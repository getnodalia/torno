// SPDX-License-Identifier: MIT OR Apache-2.0
//! Seams: making every face a region of its surface's parameter plane.
//!
//! A face that goes all the way round its axis is not one: its boundary does not close there. Such a
//! face has exactly two things that part it from the rest of the axis, each a boundary that goes round or a pole
//! (of a sphere, or the tip of a cone) inside the face. A single boundary round a pole closes through the
//! pole; in all other cases the two are joined by a seam along a meridian, an edge with the face on both sides.

use super::record::Record;

use super::shape::Span;
use super::sheet::{Sheet, Side};
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec3};
use crate::surface::{Sphere, Surface};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Meridians tried for a seam.
const MERIDIANS: usize = 64;
/// The least sine of the angle at which a seam may meet a boundary.
const STEEP: f64 = 0.05;
/// A sphere keeps its own axis when no boundary comes within this angle of its poles.
const POLE_ROOM: f64 = 0.1;
/// Axes tried for a sphere whose own axis is no good.
const AXES: usize = 150;

/// What a seam can end at.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    Ring(usize),
    South,
    North,
}

/// A boundary met by a meridian.
#[derive(Debug, Clone, Copy)]
struct Crossing {
    /// The height, or the latitude on a sphere.
    v: f64,
    side: usize,
    t: f64,
    ring: usize,
    /// Whether the face is above.
    above: bool,
    /// `+1` when the boundary runs towards larger longitudes.
    turn: i32,
}

/// The meridian half-planes of a surface.
struct Meridians {
    frame: Frame,
    /// Radius of a sphere.
    ball: Option<f64>,
    /// `(sin, cos)` of the half angle of a cone, `(0, 1)` for a cylinder.
    slope: (f64, f64),
    tip: bool,
    /// What is this near to the tip of a cone is not met by one meridian more than by another.
    blunt: f64,
}

impl Meridians {
    fn of(surface: &Surface, tol: f64) -> Option<Meridians> {
        let frame = *surface.frame()?;
        let (ball, slope, tip) = match surface {
            Surface::Cylinder(_) => (None, (0.0, 1.0), false),
            Surface::Cone(c) => (None, c.half_angle.sin_cos(), true),
            Surface::Sphere(s) => (Some(s.radius), (0.0, 1.0), false),
            _ => return None,
        };
        Some(Meridians { frame, ball, slope, tip, blunt: if tip { 2.0 * tol } else { 0.0 } })
    }

    fn v(&self, p: Point3, side: Vec3) -> f64 {
        let d = p - self.frame.origin;
        if self.ball.is_some() { d.dot(self.frame.z).atan2(d.dot(side)) } else { d.dot(self.frame.z) }
    }

    /// Up along the meridian at height `v`.
    fn upwards(&self, v: f64, side: Vec3) -> Vec3 {
        let (s, c) = if self.ball.is_some() { (-v.sin(), v.cos()) } else { self.slope };
        self.frame.z * c + side * s
    }

    /// Everything the meridian on the side `side` of the axis meets, from the bottom up, and the least sine of an
    /// angle at which it does.
    fn crossings(&self, sheet: &Sheet, rings: &[Vec<usize>], outward: f64, side: Vec3) -> (Vec<Crossing>, f64) {
        let (o, m) = (self.frame.origin, self.frame.z.cross(side));
        let (mut out, mut steep) = (Vec::new(), 1.0f64);
        for (ring, list) in rings.iter().enumerate() {
            for &i in list {
                let s = &sheet.sides[i];
                let ends = if s.forward { [s.from, s.to] } else { [s.to, s.from] };
                let [g0, g1] = ends.map(|e| (sheet.points[e] - o).dot(m));
                for t in s.span.crossings(o, m, g0, g1) {
                    let p = s.span.point(t);
                    if (p - o).dot(side) <= 0.0 || p.distance(o) <= self.blunt {
                        continue;
                    }
                    let along = s.span.bend(t).0 * if s.forward { 1.0 } else { -1.0 };
                    let v = self.v(p, side);
                    let up = self.upwards(v, side);
                    // The natural normal is `across × up`; the face is on the left seen from outside.
                    let left = m.cross(up).cross(along) * outward;
                    steep = steep.min(along.dot(m).abs());
                    out.push(Crossing { v, side: i, t, ring, above: left.dot(up) > 0.0, turn: if along.dot(m) > 0.0 { 1 } else { -1 } });
                }
            }
        }
        out.sort_by(|a, b| a.v.total_cmp(&b.v));
        (out, steep)
    }

    /// The seam between two places on the meridian.
    fn span(&self, side: Vec3, lo: (f64, Point3), hi: (f64, Point3)) -> Result<Span> {
        match self.ball {
            Some(radius) => {
                let frame = Frame::new(self.frame.origin, side.cross(self.frame.z), Some(side))?;
                Ok(Span { curve: Curve::Circle(Circle::new(frame, radius)?), t0: lo.0, t1: hi.0 })
            }
            None => {
                let (line, length) = Line::through(lo.1, hi.1)?;
                Ok(Span { curve: Curve::Line(line), t0: 0.0, t1: length })
            }
        }
    }

    /// The two things that part the face from the rest of the axis, given the crossings of one meridian; none
    /// when the face does not go round.
    fn parts(&self, crossings: &[Crossing], rings: usize) -> Option<Vec<End>> {
        let mut winding = vec![0; rings];
        for c in crossings {
            winding[c.ring] += c.turn;
        }
        if winding.iter().any(|w| w.abs() > 1) {
            return None;
        }
        // The face lies in every other gap.
        if crossings.windows(2).any(|w| w[0].above == w[1].above) {
            return None;
        }
        let mut out: Vec<End> = winding.iter().enumerate().filter(|(_, w)| **w != 0).map(|(i, _)| End::Ring(i)).collect();
        let south = crossings.first().map_or(rings == 0, |c| !c.above);
        let north = crossings.last().map_or(rings == 0, |c| c.above);
        if south {
            out.push(End::South);
        }
        if north {
            out.push(End::North);
        }
        let poles = [self.ball.is_some() || self.tip, self.ball.is_some()];
        ((out.is_empty() || out.len() == 2) && (!south || poles[0]) && (!north || poles[1])).then_some(out)
    }
}

/// The surface of a face as the result has it: a sphere gets an axis that keeps clear of the boundary.
pub(super) fn surface_for(sheet: &Sheet, rings: &[Vec<usize>], on: &Record) -> Result<Surface> {
    let Surface::Sphere(ball) = &on.original else { return Ok(on.original.clone()) };
    let sides: Vec<&Side> = rings.iter().flatten().map(|&i| &sheet.sides[i]).collect();
    let room = |z: Vec3| {
        let poles = [ball.frame.origin + z * ball.radius, ball.frame.origin - z * ball.radius];
        poles.iter().flat_map(|&p| sides.iter().map(move |s| s.span.closest(p).1)).fold(f64::INFINITY, f64::min) / ball.radius
    };
    if room(ball.frame.z) >= POLE_ROOM {
        return Ok(on.original.clone());
    }
    let mut best = (0.0, ball.frame.z);
    for k in 0..AXES {
        let z = ((k as f64 + 0.5) / AXES as f64).clamp(0.0, 1.0);
        let (s, c) = (k as f64 * 2.399_963_229_728_653).sin_cos();
        let r = (1.0 - z * z).sqrt();
        let axis = ball.frame.x * (r * c) + ball.frame.y * (r * s) + ball.frame.z * z;
        let clear = room(axis);
        if clear > best.0 {
            best = (clear, axis);
        }
    }
    Ok(Surface::Sphere(Sphere::new(Frame::new(ball.frame.origin, best.1, None)?, ball.radius)?))
}

/// Give a face the seams it needs, and return the side its outer boundary has to start with, if that matters.
pub(super) fn close(sheet: &mut Sheet, face: usize, surface: &Surface, up: bool, tol: f64) -> Result<Option<usize>> {
    let Some(meridians) = Meridians::of(surface, tol) else { return Ok(None) };
    let rings = sheet.rings(face);
    let outward = if up { 1.0 } else { -1.0 };
    // A boundary through the tip of a cone says itself how it goes round the tip.
    let tip = meridians.tip.then_some(meridians.frame.origin);
    let at_tip = |ring: &Vec<usize>| tip.is_some_and(|tip| ring.iter().any(|&i| sheet.points[sheet.sides[i].from].distance(tip) <= meridians.blunt));
    let through: Vec<bool> = rings.iter().map(at_tip).collect();
    let by_tip = through.contains(&true);
    if by_tip && rings.len() == 1 {
        return Ok(None);
    }
    let side_at = |u: f64| meridians.frame.x * u.cos() + meridians.frame.y * u.sin();
    let mut best: Option<(f64, Vec3, Vec<Crossing>, Vec<End>)> = None;
    let mut goes_round = None;
    // The first one tried is where the operands have their seams.
    let spread = (0..MERIDIANS).map(|k| side_at(TAU * ((k as f64 * 0.618_033_988_749_895).fract() + if k == 0 { 0.0 } else { 0.003 })));
    let aimed = rings.iter().filter_map(|ring| towards(sheet, &meridians, ring));
    for (k, side) in spread.chain(aimed).enumerate() {
        if k >= MERIDIANS && goes_round.is_some() && best.is_some() {
            break;
        }
        let (crossings, steep) = meridians.crossings(sheet, &rings, outward, side);
        if steep < STEEP || (crossings.is_empty() && !rings.is_empty()) {
            continue;
        }
        // Through a corner it is not clear what is crossed.
        let room = roominess(sheet, &meridians, &crossings);
        if room <= 2.0 * tol {
            continue;
        }
        let Some(ends) = meridians.parts(&crossings, rings.len()) else { continue };
        if by_tip && (ends.is_empty() || ends.contains(&End::South)) {
            // On this side of the tip the face goes round only if a boundary clear of the tip does.
            let other = ends.iter().any(|e| matches!(e, End::Ring(r) if !through[*r]));
            goes_round = Some(other || goes_round == Some(true));
            continue;
        }
        goes_round = Some(!ends.is_empty());
        if ends.is_empty() {
            break;
        }
        let steps = crossings.len() as f64;
        let score = steep * room / (1.0 + steps * steps);
        if room > 20.0 * tol && best.as_ref().is_none_or(|b| score > 1.5 * b.0) {
            best = Some((score, side, crossings, ends));
        }
    }
    match goes_round {
        Some(false) => return Ok(None),
        Some(true) => {}
        // Small faces are often met by no meridian squarely.
        None => return if winds(sheet, &meridians, &rings) { Err(lost()) } else { Ok(None) },
    }
    let (_, side, crossings, ends) = best.ok_or_else(lost)?;
    if let ([ring], [End::Ring(_), End::South | End::North]) = (&rings[..], &ends[..])
        && let Some(start) = ring.iter().copied().find(|&i| starts_clear(sheet, &meridians, &rings, outward, i, tol))
    {
        return Ok(Some(start));
    }
    insert(sheet, face, &meridians, side, crossings, &ends)?;
    Ok(None)
}

/// The side of the axis that a boundary is on, as seen from its middle: a small one is met there or nowhere.
fn towards(sheet: &Sheet, meridians: &Meridians, ring: &[usize]) -> Option<Vec3> {
    let f = &meridians.frame;
    let middle = ring.iter().fold(Vec3::ZERO, |sum, &i| {
        let s = &sheet.sides[i].span;
        (0..16).fold(sum, |sum, k| sum + s.point(s.at((f64::from(k) + 0.5) / 16.0)) - f.origin)
    });
    (middle - f.z * middle.dot(f.z)).normalized()
}

fn lost() -> BrepError {
    BrepError::unsupported("a face goes round its axis in a way no seam can open")
}

/// Whether a boundary goes round the axis, by adding up the angles between its samples.
fn winds(sheet: &Sheet, meridians: &Meridians, rings: &[Vec<usize>]) -> bool {
    let f = &meridians.frame;
    rings.iter().any(|ring| {
        let mut total = 0.0;
        for &i in ring {
            let s = &sheet.sides[i];
            let points: Vec<Vec3> = (0..=64).map(|k| s.span.point(s.span.at(f64::from(k) / 64.0)) - f.origin).collect();
            let turn: f64 = points
                .windows(2)
                .map(|w| {
                    let (a, b) = ((w[0].dot(f.x), w[0].dot(f.y)), (w[1].dot(f.x), w[1].dot(f.y)));
                    (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1)
                })
                .sum();
            total += if s.forward { turn } else { -turn };
        }
        total.abs() > 1.0
    })
}

/// The least distance between the crossings of a meridian, and from them to the ends of the sides crossed.
fn roominess(sheet: &Sheet, meridians: &Meridians, crossings: &[Crossing]) -> f64 {
    let scale = meridians.ball.unwrap_or(1.0);
    let mut room = f64::INFINITY;
    for c in crossings {
        let s = &sheet.sides[c.side];
        let p = s.span.point(c.t);
        room = room.min(p.distance(sheet.points[s.from])).min(p.distance(sheet.points[s.to]));
        if meridians.ball.is_some() {
            room = room.min((FRAC_PI_2 - c.v.abs()) * scale);
        } else if meridians.tip {
            room = room.min(c.v);
        }
    }
    crossings.windows(2).map(|w| (w[1].v - w[0].v) * scale).fold(room, f64::min).min(1.0e6)
}

/// Whether the meridian through the start of side `i` meets the boundary only there, and squarely.
fn starts_clear(sheet: &Sheet, meridians: &Meridians, rings: &[Vec<usize>], outward: f64, i: usize, tol: f64) -> bool {
    let (s, p) = (&sheet.sides[i], sheet.points[sheet.sides[i].from]);
    let before = &sheet.sides[s.prev];
    let f = &meridians.frame;
    let d = p - f.origin;
    let Some(side) = (d - f.z * d.dot(f.z)).normalized() else { return false };
    let m = f.z.cross(side);
    let leaves = s.span.departure(s.forward).0.dot(m);
    let arrives = -before.span.departure(!before.forward).0.dot(m);
    if leaves.abs() < STEEP || arrives.abs() < STEEP || leaves * arrives < 0.0 {
        return false;
    }
    let (crossings, _) = meridians.crossings(sheet, rings, outward, side);
    crossings.iter().all(|c| sheet.sides[c.side].span.point(c.t).distance(p) <= 10.0 * tol)
}

/// Join the two `ends` along the meridian, through whatever holes lie between them.
fn insert(sheet: &mut Sheet, face: usize, meridians: &Meridians, side: Vec3, mut crossings: Vec<Crossing>, ends: &[End]) -> Result<()> {
    let &[from, goal] = ends else { return Err(lost()) };
    // The stretches of the meridian inside the face, by the numbers of the crossings they lie between.
    let n = crossings.len();
    let mut gaps: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    if crossings.first().is_none_or(|c| !c.above) {
        gaps.push((None, if n > 0 { Some(0) } else { None }));
    }
    for (i, _) in crossings.iter().enumerate().filter(|(_, c)| c.above) {
        gaps.push((Some(i), if i + 1 < n { Some(i + 1) } else { None }));
    }
    let end = |c: Option<usize>, pole: End| c.map_or(pole, |i| End::Ring(crossings[i].ring));
    // Breadth first from one end to the other.
    let mut reached: Vec<(End, Option<(usize, usize)>)> = vec![(from, None)];
    let mut k = 0;
    while k < reached.len() && !reached.iter().any(|r| r.0 == goal) {
        let here = reached[k].0;
        for (g, &(lo, hi)) in gaps.iter().enumerate() {
            let (a, b) = (end(lo, End::South), end(hi, End::North));
            for (x, y) in [(a, b), (b, a)] {
                if x == here && !reached.iter().any(|r| r.0 == y) {
                    reached.push((y, Some((k, g))));
                }
            }
        }
        k += 1;
    }
    let mut at = reached.iter().position(|r| r.0 == goal).ok_or_else(lost)?;
    let mut chosen = Vec::new();
    while let Some((before, gap)) = reached[at].1 {
        chosen.push(gaps[gap]);
        at = before;
    }
    let radius = meridians.ball.unwrap_or(0.0);
    for (lo, hi) in chosen {
        // Cut the boundary at both ends: the side that arrives there and the one that leaves.
        let mut cut = |sheet: &mut Sheet, c: Option<usize>, pole: f64| -> (f64, usize, Option<(usize, usize)>) {
            let Some(i) = c else {
                sheet.points.push(meridians.frame.origin + meridians.frame.z * (radius * pole));
                return (pole * FRAC_PI_2, sheet.points.len() - 1, None);
            };
            let Crossing { v, side, t, .. } = crossings[i];
            let second = sheet.split(side, t);
            let s = &sheet.sides[second];
            for other in &mut crossings {
                if other.side == side && other.t >= s.span.t0 && other.t <= s.span.t1 {
                    other.side = second;
                }
            }
            (v, s.from, Some((side, second)))
        };
        let (v0, p0, below) = cut(sheet, lo, -1.0);
        let (v1, p1, over) = cut(sheet, hi, 1.0);
        let span = meridians.span(side, (v0, sheet.points[p0]), (v1, sheet.points[p1]))?;
        let (up, down) = (sheet.sides.len(), sheet.sides.len() + 1);
        for (forward, from, to, mate) in [(true, p0, p1, down), (false, p1, p0, up)] {
            sheet.sides.push(Side { face, span: span.clone(), forward, from, to, next: 0, prev: 0, mate, alive: true });
        }
        let mut link = |a: usize, b: usize| (sheet.sides[a].next, sheet.sides[b].prev) = (b, a);
        match over {
            Some((arrives, leaves)) => {
                link(up, leaves);
                link(arrives, down);
            }
            None => link(up, down),
        }
        match below {
            Some((arrives, leaves)) => {
                link(down, leaves);
                link(arrives, up);
            }
            None => link(down, up),
        }
    }
    Ok(())
}
