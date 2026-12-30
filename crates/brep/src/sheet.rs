// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sheet metal: flat panels of one thickness, joined by bends.
//!
//! A [`Sheet`] is kept as it lies flat. Every panel is an outline in the plane of the base, where it was cut from,
//! and every panel but the base hangs on another by a bend: a strip `angle · (radius + k · thickness)` wide between the two, by
//! the rule of the neutral line, which lies `k · thickness` from the inner face and keeps its length. The folded solid is
//! built from that, so unfolding and folding again lose nothing, and the flat pattern is the outline itself.
//!
//! * [`Sheet::flange`] turns up edges of a panel. The outer faces of the panel and of the flange would meet on the picked
//!   edge if they were not rounded, so the panel is cut back by `(radius + thickness) · tan(angle / 2)` and the flange is as much
//!   shorter. Neighbouring edges bent in one call are closed at their corner: the ends of both flanges keep half the gap
//!   from the plane that halves their inner faces. What is cut there from the panel and the bends is a [`Relief`].
//! * [`Sheet::hem`] folds a strip back under an edge.
//! * [`Sheet::fold`] bends a panel along a line across it.
//! * [`Sheet::hole`] drills a panel.
//!
//! Panels are bounded by lines and arcs; edges to bend are straight and end at straight neighbours. Holes and other
//! bends in the way of a bend are refused, and so is a sheet that runs into itself.

use crate::boolean::{BooleanOp, boolean};
use crate::build;
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Transform, Vec2, Vec3};
use crate::profile::{Piece, PieceKind, Profile, Profile2, Seg, check_simple, signed_area};
use crate::tol::Tolerance;
use crate::topology::Brep;
use std::f64::consts::PI;

mod glue;

/// Most panels of one sheet.
const MAX_PANELS: usize = 4096;

/// What holds for a whole sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    pub thickness: f64,
    /// Of the inner face of a bend.
    pub bend_radius: f64,
    /// Where the line that keeps its length lies in a bend, as a part of the thickness from the inner face.
    pub k_factor: f64,
    /// Between flanges that meet at a corner.
    pub gap: f64,
}

/// What is cut where two bends meet at a corner of a panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Relief {
    /// Nothing: the bends end square at the corner.
    Notch,
    /// A round about the corner, of this diameter.
    Round(f64),
    /// A square with its middle at the corner, this wide.
    Rectangular(f64),
    /// Nothing, and the bends run on slanting to where their flanges end.
    Tear,
}

/// The faces of a panel: the top is the one the thickness was given to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Top,
    Bottom,
}

/// A piece of an outline: a line, or an arc by its centre and sweep.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rim {
    from: Vec2,
    to: Vec2,
    arc: Option<(Vec2, f64)>,
}

/// The strip between a panel and the one it hangs on.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bend {
    parent: usize,
    /// Where it starts: a line from here, on the rim of the parent, which is to its left.
    from: Vec2,
    along: Vec2,
    length: f64,
    angle: f64,
    radius: f64,
    /// The side it bends to.
    side: Side,
    /// How far its other end runs past the start and the end of that line.
    past: [f64; 2],
}

#[derive(Debug, Clone, PartialEq)]
struct Panel {
    rim: Vec<Rim>,
    holes: Vec<Profile2>,
    bend: Option<Bend>,
}

/// A part made from one sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    rule: Rule,
    frame: Frame,
    /// The first is the base. Each comes after the one it hangs on.
    panels: Vec<Panel>,
    unfolded: bool,
    tol: Tolerance,
}

/// The outline of a sheet laid flat.
#[derive(Debug, Clone, PartialEq)]
pub struct FlatPattern {
    pub area: f64,
    /// Opposite corners of the box around it, in the plane of the base.
    pub min: Vec2,
    pub max: Vec2,
    /// The middle lines of the bends, one for each.
    pub bend_lines: Vec<[Vec2; 2]>,
}

fn positive(x: f64, what: &str) -> Result<f64> {
    if !x.is_finite() {
        return Err(BrepError::non_finite(what));
    }
    if !(x > 0.0) {
        return Err(BrepError::OutOfRange(format!("{what} {x} must be positive")));
    }
    Ok(x)
}

/// To the right of a direction, which is out of an outline that runs counter-clockwise.
fn right(d: Vec2) -> Vec2 {
    Vec2::new(d.y, -d.x)
}

fn up(p: Vec2, z: f64) -> Vec3 {
    Vec3::new(p.x, p.y, z)
}

impl Rim {
    fn line(from: Vec2, to: Vec2) -> Rim {
        Rim { from, to, arc: None }
    }

    fn direction(&self) -> Result<Vec2> {
        let d = self.to - self.from;
        let l = d.norm();
        if self.arc.is_some() || !(l > 0.0) {
            return Err(BrepError::invalid("only a straight edge can be bent"));
        }
        Ok(d * (1.0 / l))
    }
}

/// The outline as a profile.
fn outline(rim: &[Rim]) -> Result<Profile2> {
    let start = rim.first().ok_or_else(|| BrepError::degenerate("a panel without an outline"))?.from;
    let seg = |r: &Rim| match r.arc {
        None => Seg::Line { to: r.to },
        Some((center, sweep)) => Seg::Arc { center, sweep },
    };
    Ok(Profile2 { start, segs: rim.iter().map(seg).collect() })
}

/// Where the lines through `p` along `d` and through `q` along `e` cross.
fn crossing(p: Vec2, d: Vec2, q: Vec2, e: Vec2) -> Result<Vec2> {
    let sine = d.cross(e);
    if sine.abs() < 1.0e-6 {
        return Err(BrepError::unsupported("a bend beside an edge in line with it"));
    }
    Ok(p + d * ((q - p).cross(e) / sine))
}

impl Bend {
    fn out(&self) -> Vec2 {
        right(self.along)
    }

    fn width(&self, rule: &Rule) -> f64 {
        self.angle * (self.radius + rule.k_factor * rule.thickness)
    }

    /// The four corners of the strip laid flat, counter-clockwise.
    fn strip(&self, rule: &Rule) -> [Vec2; 4] {
        let (a, b) = (self.from, self.from + self.along * self.length);
        let across = self.out() * self.width(rule);
        [b, a, a + across - self.along * self.past[0], b + across + self.along * self.past[1]]
    }

    /// The axis it bends about, and from there the direction to where it starts.
    fn axis(&self, rule: &Rule) -> (Vec3, Vec3) {
        match self.side {
            Side::Top => (up(self.from, rule.thickness + self.radius), -Vec3::Z),
            Side::Bottom => (up(self.from, -self.radius), Vec3::Z),
        }
    }

    /// Where bending takes what lies flat past it, with the panel it hangs on in place.
    fn lift(&self, rule: &Rule) -> Result<Transform> {
        let (at, down) = self.axis(rule);
        let out = up(self.out(), 0.0);
        let turn = Transform::rotation(at, down.cross(out), self.angle)?;
        Ok(turn.after(&Transform::translation(out * -self.width(rule))))
    }

    /// Whether an end of the strip is slanted.
    fn torn(&self, tol: &Tolerance) -> bool {
        self.past.iter().any(|x| x.abs() > tol.linear)
    }

    /// The bent strip, with the panel it hangs on in place.
    fn solid(&self, rule: &Rule, tol: &Tolerance) -> Result<Brep> {
        let (at, down) = self.axis(rule);
        let turn = down.cross(up(self.out(), 0.0));
        if self.torn(tol) {
            return glue::torn_bend(self, rule, &Frame::new(at, turn, Some(down))?);
        }
        let start = if turn.dot(up(self.along, 0.0)) > 0.0 { at } else { at + up(self.along, 0.0) * self.length };
        let section = Profile2::rectangle(self.radius, 0.0, self.radius + rule.thickness, self.length)?;
        build::revolve_by(&Profile::new(section), &Frame::new(start, turn, Some(down))?, self.angle, tol)
    }
}

impl Panel {
    fn profile(&self) -> Result<Profile> {
        Ok(Profile { outer: outline(&self.rim)?, holes: self.holes.clone() })
    }

    /// Its loops, if they are apart from each other and the holes inside.
    fn loops(&self, tol: &Tolerance) -> Result<Vec<Vec<Piece>>> {
        let resolved = self.profile()?.resolve(tol)?;
        let loops: Vec<Vec<Piece>> = std::iter::once(resolved.outer).chain(resolved.holes).collect();
        check_simple(&loops.iter().map(Vec::as_slice).collect::<Vec<_>>(), tol)?;
        Ok(loops)
    }
}

/// The least and the greatest value of `n · p` on a piece.
fn reach(piece: &Piece, n: Vec2) -> (f64, f64) {
    let (a, b) = (n.dot(piece.from), n.dot(piece.to));
    match &piece.kind {
        PieceKind::Arc { center, radius, .. } => {
            // The arc's ends and, where it passes them, the ends of its circle across the direction.
            let mut out = (a.min(b), a.max(b));
            for s in [1.0, -1.0] {
                let p = *center + n * (s * radius);
                if piece.nearest(p).distance(p) <= 1.0e-9 * radius {
                    out = (out.0.min(n.dot(p)), out.1.max(n.dot(p)));
                }
            }
            out
        }
        _ => (a.min(b), a.max(b)),
    }
}

impl Sheet {
    /// A flat plate: `outline` in the `xy` plane of `frame`, thick towards its `z`.
    pub fn base(rule: Rule, profile: &Profile, frame: &Frame, tol: &Tolerance) -> Result<Sheet> {
        frame.validate()?;
        positive(rule.thickness, "sheet thickness")?;
        positive(rule.gap, "gap at a corner")?;
        if !(rule.bend_radius.is_finite() && rule.bend_radius >= 0.0 && (0.0..=1.0).contains(&rule.k_factor)) {
            return Err(BrepError::OutOfRange("a bend radius must be at least 0 and a K factor within [0, 1]".into()));
        }
        let mut rim = Vec::new();
        for p in profile.resolve(tol)?.outer {
            let arc = match p.kind {
                PieceKind::Line => None,
                PieceKind::Arc { center, sweep, .. } => Some((center, sweep)),
                PieceKind::Spline(_) => return Err(BrepError::unsupported("a sheet bounded by a spline")),
            };
            rim.push(Rim { from: p.from, to: p.to, arc });
        }
        let panel = Panel { rim, holes: profile.holes.clone(), bend: None };
        panel.loops(tol)?;
        Ok(Sheet { rule, frame: *frame, panels: vec![panel], unfolded: false, tol: *tol })
    }

    /// Where each panel is.
    fn places(&self) -> Result<Vec<Transform>> {
        let base = Transform::between_frames(&Frame::WORLD, &self.frame);
        let mut places: Vec<Transform> = Vec::with_capacity(self.panels.len());
        for p in &self.panels {
            let place = match &p.bend {
                Some(b) if !self.unfolded => place_of(&places, b.parent)?.after(&b.lift(&self.rule)?),
                _ => base,
            };
            places.push(place);
        }
        Ok(places)
    }

    /// The panels with a face through `p`, with the point in the panel's own plane.
    fn faces_at(&self, p: Point3) -> Result<Vec<(usize, Side, Vec2)>> {
        if !p.is_finite() {
            return Err(BrepError::non_finite("picked point"));
        }
        let mut out = Vec::new();
        for (i, place) in self.places()?.iter().enumerate() {
            let l = place.inverse().ok_or_else(|| BrepError::degenerate("a panel without a place"))?.point(p);
            for (side, z) in [(Side::Top, self.rule.thickness), (Side::Bottom, 0.0)] {
                if (l.z - z).abs() <= self.tol.linear {
                    out.push((i, side, Vec2::new(l.x, l.y)));
                }
            }
        }
        Ok(out)
    }

    fn panel(&self, i: usize) -> Result<&Panel> {
        self.panels.get(i).ok_or_else(|| BrepError::invalid(format!("there is no panel {i}")))
    }

    /// The straight edge of a panel's face through `p`: the panel, the piece of its rim and the face.
    fn edge_at(&self, p: Point3) -> Result<(usize, usize, Side)> {
        let mut found = Vec::new();
        for (i, side, at) in self.faces_at(p)? {
            for (k, r) in self.panel(i)?.rim.iter().enumerate() {
                let Ok(d) = r.direction() else { continue };
                let (along, off) = ((at - r.from).dot(d), (at - r.from).cross(d));
                if off.abs() <= self.tol.linear && along > self.tol.linear && along < r.from.distance(r.to) - self.tol.linear {
                    found.push((i, k, side));
                }
            }
        }
        match found[..] {
            [one] => Ok(one),
            [] => Err(BrepError::invalid(format!("no straight edge of a panel passes through {:?}", p.to_array()))),
            _ => Err(BrepError::invalid(format!("several edges pass through {:?}", p.to_array()))),
        }
    }

    /// The bends that touch panel `i`, as lines on its rim.
    fn joints(&self, i: usize) -> Vec<(Vec2, Vec2)> {
        let own = self.panels.get(i).and_then(|p| p.bend).map(|b| {
            let [_, _, a, b] = b.strip(&self.rule);
            (a, b)
        });
        let hanging = self.panels.iter().filter_map(|p| p.bend).filter(|b| b.parent == i);
        own.into_iter().chain(hanging.map(|b| (b.from, b.from + b.along * b.length))).collect()
    }

    /// Whether a bend starts or ends somewhere on the piece `r`.
    fn is_joined(&self, i: usize, r: &Rim) -> bool {
        self.joints(i).iter().any(|&(a, b)| {
            let middle = (a + b) * 0.5;
            r.direction().is_ok_and(|d| {
                let along = (middle - r.from).dot(d);
                (middle - r.from).cross(d).abs() <= self.tol.linear && along > 0.0 && along < r.from.distance(r.to)
            })
        })
    }

    fn push(&mut self, panel: Panel) -> Result<()> {
        if self.panels.len() >= MAX_PANELS {
            return Err(BrepError::OutOfRange(format!("a sheet of more than {MAX_PANELS} panels")));
        }
        panel.loops(&self.tol)?;
        self.panels.push(panel);
        Ok(())
    }

    /// Bend up the edges through `edges`, all of one panel: each on the face that it bends towards. `height` is measured on
    /// the outer face from where that meets the outer face of the panel, `angle` is what the sheet turns by.
    pub fn flange(&self, edges: &[Point3], height: f64, angle: f64, relief: Relief) -> Result<Sheet> {
        let rule = self.rule;
        positive(height, "flange height")?;
        positive(angle, "bend angle")?;
        if angle > PI - 1.0e-3 {
            return Err(BrepError::OutOfRange("a flange turns by less than half a turn; fold it back with a hem".into()));
        }
        let back = (rule.bend_radius + rule.thickness) * (0.5 * angle).tan();
        let leg = height - back;
        if leg <= self.tol.linear {
            return Err(BrepError::OutOfRange(format!("a flange must be higher than its bend, {back}")));
        }
        let cut = match relief {
            Relief::Round(d) | Relief::Rectangular(d) => 0.5 * positive(d, "corner relief")?,
            Relief::Notch | Relief::Tear => 0.0,
        };
        let picked = edges.iter().map(|&p| self.edge_at(p)).collect::<Result<Vec<_>>>()?;
        let &(at, _, side) = picked.first().ok_or_else(|| BrepError::invalid("no edge to bend"))?;
        if picked.iter().any(|&(p, _, s)| p != at || s != side) {
            return Err(BrepError::unsupported("a flange on edges of several panels or faces at once"));
        }
        let rim = &self.panel(at)?.rim;
        let n = rim.len();
        let bent = |k: usize| picked.iter().any(|p| p.1 == k % n);
        // The rim with the bent edges moved in.
        let shifted = |k: usize| -> Result<(Vec2, Vec2)> {
            let r = rim[k % n];
            let d = r.direction().map_err(|_| BrepError::unsupported("a bend that ends at a round edge"))?;
            Ok((r.from - right(d) * if bent(k) { back } else { 0.0 }, d))
        };
        let mut corners = Vec::with_capacity(n);
        for (k, r) in rim.iter().enumerate() {
            let before = k + n - 1;
            corners.push(if bent(k) || bent(before) {
                if self.is_joined(at, r) || self.is_joined(at, &rim[before % n]) {
                    return Err(BrepError::unsupported("a bend next to another one (bend both edges in one step)"));
                }
                let ((p, d), (q, e)) = (shifted(before)?, shifted(k)?);
                if bent(k) && bent(before) && d.cross(e) < 0.0 {
                    return Err(BrepError::unsupported("two bends that meet at an inner corner"));
                }
                crossing(p, d, q, e)?
            } else {
                r.from
            });
        }
        let mut out = self.clone();
        let mut left = Vec::new();
        let mut bends: Vec<Option<Bend>> = vec![None; n];
        for (k, r) in rim.iter().enumerate() {
            let (from, to) = (corners[k], corners[(k + 1) % n]);
            let moved = Rim { from, to, ..*r };
            if !bent(k) {
                if moved.arc.is_none() && (to - from).dot(r.to - r.from) <= 0.0 {
                    return Err(BrepError::degenerate("a bend that uses up the edge beside it"));
                }
                left.push(moved);
                continue;
            }
            let along = r.direction()?;
            let (first, last) = (if bent(k + n - 1) { cut } else { 0.0 }, if bent(k + 1) { cut } else { 0.0 });
            let length = (to - from).dot(along) - first - last;
            if length <= self.tol.linear {
                return Err(BrepError::degenerate("a bend that uses up its own edge"));
            }
            let (a, b) = (from + along * first, to - along * last);
            left.push(Rim::line(a, b));
            if last > 0.0 {
                let next = rim[(k + 1) % n].direction()?;
                let c = to + next * last;
                match relief {
                    Relief::Round(_) => {
                        left.push(Rim { from: b, to: c, arc: Some((to, crate::math::wrap_pi(along.cross(next).atan2(along.dot(next)) - PI))) })
                    }
                    _ if along.dot(next).abs() > 1.0e-9 => {
                        return Err(BrepError::unsupported("a rectangular relief at a corner that is not square"));
                    }
                    _ => left.extend([Rim::line(b, b + next * last), Rim::line(b + next * last, c)]),
                }
            }
            bends[k] = Some(Bend { parent: at, from: a, along, length, angle, radius: rule.bend_radius, side, past: [0.0; 2] });
        }
        if let Some(p) = out.panels.get_mut(at) {
            p.rim = left;
            p.loops(&self.tol)?;
        }
        for (k, bend) in bends.iter().enumerate() {
            let Some(mut bend) = *bend else { continue };
            let strip = bend.strip(&rule);
            let mut foot = [strip[2], strip[3]];
            let mut tip = foot.map(|p| p + bend.out() * leg);
            for (end, other) in [(0, k + n - 1), (1, k + 1)] {
                let Some(other) = bends[other % n].filter(|_| n > 2) else { continue };
                let (normal, least) = closing(&bend, &other, &rule)?;
                let across = Vec2::new(-normal.y, normal.x);
                let on = normal * (least / normal.dot(normal));
                foot[end] = crossing(foot[end], bend.along, on, across)?;
                tip[end] = crossing(tip[end], bend.along, on, across)?;
            }
            if [foot, tip].iter().any(|[a, b]| (*b - *a).dot(bend.along) <= self.tol.linear) {
                return Err(BrepError::degenerate("a flange that has no room between its neighbours"));
            }
            if relief == Relief::Tear {
                bend.past = [(strip[2] - foot[0]).dot(bend.along), (foot[1] - strip[3]).dot(bend.along)];
            }
            let ring = [foot[1], foot[0], tip[0], tip[1]];
            let rim = (0..4).map(|i| Rim::line(ring[i], ring[(i + 1) % 4])).collect();
            out.push(Panel { rim, holes: Vec::new(), bend: Some(bend) })?;
        }
        Ok(out)
    }

    /// Fold a strip back under the face that the edge through `edge` is picked on, `gap` from it. `length` is measured to the
    /// outside of the bend.
    pub fn hem(&self, edge: Point3, length: f64, gap: f64) -> Result<Sheet> {
        let radius = positive(gap, "gap of a hem")?;
        let leg = positive(length, "length of a hem")? - radius - self.rule.thickness;
        if leg <= self.tol.linear {
            return Err(BrepError::OutOfRange("a hem must be longer than its bend".into()));
        }
        let (at, k, side) = self.edge_at(edge)?;
        let r = self.panel(at)?.rim.get(k).copied().ok_or_else(|| BrepError::invalid("an edge that does not exist"))?;
        if self.is_joined(at, &r) {
            return Err(BrepError::invalid("the edge is bent already"));
        }
        let side = if side == Side::Top { Side::Bottom } else { Side::Top };
        let bend = Bend { parent: at, from: r.from, along: r.direction()?, length: r.from.distance(r.to), angle: PI, radius, side, past: [0.0; 2] };
        let [_, _, a, b] = bend.strip(&self.rule);
        let ring = [b, a, a + bend.out() * leg, b + bend.out() * leg];
        let mut out = self.clone();
        out.push(Panel { rim: (0..4).map(|i| Rim::line(ring[i], ring[(i + 1) % 4])).collect(), holes: Vec::new(), bend: Some(bend) })?;
        Ok(out)
    }

    /// Bend a panel by `angle` along the line through `a` and `b`, two points on one of its faces, towards that face. The
    /// strip that bends has the line in its middle. The part that hangs on the rest of the sheet stays, or else the larger one.
    pub fn fold(&self, a: Point3, b: Point3, angle: f64) -> Result<Sheet> {
        positive(angle, "bend angle")?;
        if angle > PI {
            return Err(BrepError::OutOfRange("a fold turns by half a turn at most".into()));
        }
        let ends = self.faces_at(b)?;
        let on_both = |&(i, side, p): &(usize, Side, Vec2)| ends.iter().find(|e| e.0 == i && e.1 == side).map(|e| (i, side, p, e.2));
        let mut whole = Vec::new();
        for (i, side, p, q) in self.faces_at(a)?.iter().filter_map(on_both) {
            let d = q - p;
            let l = d.norm();
            if l <= self.tol.linear {
                return Err(BrepError::degenerate("a fold line without a length"));
            }
            let d = d * (1.0 / l);
            // The middle of the line has to lie on this panel.
            let n = right(d);
            let middle = p.dot(d) + 0.5 * l;
            if let Ok((_, (from, to))) = clip(&self.panel(i)?.rim, n, n.dot(p))
                && (from.dot(d) - middle) * (to.dot(d) - middle) < 0.0
            {
                whole.push((i, side, p, d));
            }
        }
        let [(i, side, p, d)] = whole[..] else {
            return Err(BrepError::invalid("the fold line must lie on one face of one panel and cross it"));
        };
        let radius = self.rule.bend_radius;
        let half = 0.5 * angle * (radius + self.rule.k_factor * self.rule.thickness);
        let panel = self.panel(i)?;
        let loops = panel.loops(&self.tol)?;
        // The part to the left of the line, and the one to its right.
        let mut parts = Vec::new();
        for n in [-right(d), right(d)] {
            parts.push((n, clip(&panel.rim, n, n.dot(p) + half)?));
        }
        let area = |rim: &[Rim]| -> Result<f64> { Ok(signed_area(&outline(rim)?.resolve(&self.tol)?).abs()) };
        let joints = self.joints(i);
        let within = |n: Vec2, (a, b): (Vec2, Vec2)| n.dot(a - p).min(n.dot(b - p)) >= half - self.tol.linear;
        let own = panel.bend.and_then(|_| joints.first().copied());
        let keep = match own {
            Some(j) => parts.iter().position(|&(n, _)| within(n, j)).ok_or_else(|| BrepError::unsupported("a fold across another bend"))?,
            None => usize::from(area(&parts[1].1.0)? > area(&parts[0].1.0)?),
        };
        let ((n, (stays, (from, to))), (m, (goes, (far, near)))) = (parts[keep].clone(), parts[1 - keep].clone());
        let along = Rim::line(from, to).direction()?;
        let shift = right(along) * (2.0 * half);
        let bend = Bend {
            parent: i,
            from,
            along,
            length: from.distance(to),
            angle,
            radius,
            side,
            past: [(from + shift - near).dot(along), (far - to - shift).dot(along)],
        };
        let mut holes = [Vec::new(), Vec::new()];
        for (hole, pieces) in panel.holes.iter().zip(loops.iter().skip(1)) {
            let low = |n: Vec2| pieces.iter().map(|q| reach(q, n).0).fold(f64::INFINITY, f64::min) - n.dot(p);
            let to = if low(n) > half {
                0
            } else if low(m) > half {
                1
            } else {
                return Err(BrepError::unsupported("a fold through a hole"));
            };
            holes[to].push(hole.clone());
        }
        let [kept, gone] = holes;
        let mut out = self.clone();
        for q in out.panels.iter_mut().filter_map(|q| q.bend.as_mut()).filter(|q| q.parent == i) {
            let line = (q.from, q.from + q.along * q.length);
            if within(m, line) {
                // The new panel comes last, and those that hang on it would come before it.
                return Err(BrepError::unsupported("a fold between a panel and what hangs on it"));
            }
            if !within(n, line) {
                return Err(BrepError::unsupported("a fold across another bend"));
            }
        }
        if let Some(q) = out.panels.get_mut(i) {
            (q.rim, q.holes) = (stays, kept);
            q.loops(&self.tol)?;
        }
        out.push(Panel { rim: goes, holes: gone, bend: Some(bend) })?;
        Ok(out)
    }

    /// A round hole through the panel that has a face at `at`, with its middle there.
    pub fn hole(&self, at: Point3, diameter: f64) -> Result<Sheet> {
        let radius = 0.5 * positive(diameter, "hole diameter")?;
        let mut why = BrepError::invalid("the middle of a hole must lie on a face of a panel");
        for (i, _, p) in self.faces_at(at)? {
            let mut out = self.clone();
            let Some(panel) = out.panels.get_mut(i) else { continue };
            panel.holes.push(Profile2::circle(p, radius)?);
            match panel.loops(&self.tol) {
                Ok(_) => return Ok(out),
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    /// The sheet with every bend laid flat, in the plane of the base.
    pub fn unfold(&self) -> Sheet {
        Sheet { unfolded: true, ..self.clone() }
    }

    /// The sheet with every bend as it was made.
    pub fn refold(&self) -> Sheet {
        Sheet { unfolded: false, ..self.clone() }
    }

    /// The solid.
    pub fn body(&self) -> Result<Brep> {
        let (rule, tol) = (&self.rule, &self.tol);
        let places = self.places()?;
        let mut pieces = Vec::new();
        for (p, place) in self.panels.iter().zip(&places) {
            if let Some(b) = &p.bend {
                pieces.push(if self.unfolded {
                    build::extrude(&Profile::new(Profile2::polygon(&b.strip(rule))?), &Frame::WORLD, rule.thickness, tol)?.moved(place)?
                } else {
                    b.solid(rule, tol)?.moved(place_of(&places, b.parent)?)?
                });
            }
            pieces.push(build::extrude(&p.profile()?, &Frame::WORLD, rule.thickness, tol)?.moved(place)?);
        }
        if !self.unfolded && self.panels.iter().filter_map(|p| p.bend).any(|b| b.torn(tol)) {
            return glue::glue(&pieces, tol);
        }
        let volume = |b: &Brep| -> Result<f64> { b.solid_ids().map(|s| Ok(crate::mass::solid_properties(b, s)?.volume)).sum() };
        let mut apart = 0.0;
        let mut out: Option<Brep> = None;
        for p in pieces {
            apart += volume(&p)?;
            out = Some(match out {
                None => p,
                Some(o) => boolean(&o, &p, BooleanOp::Union, tol)?,
            });
        }
        let out = out.ok_or_else(|| BrepError::degenerate("a sheet without a panel"))?;
        if (volume(&out)? - apart).abs() > 1.0e-9 * apart {
            return Err(BrepError::topology("the folded sheet runs into itself"));
        }
        Ok(out)
    }

    /// The sheet laid flat, as an outline.
    pub fn flat_pattern(&self) -> Result<FlatPattern> {
        let mut out = FlatPattern {
            area: 0.0,
            min: Vec2::new(f64::INFINITY, f64::INFINITY),
            max: Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
            bend_lines: Vec::new(),
        };
        for p in &self.panels {
            let loops = p.loops(&self.tol)?;
            out.area += loops.iter().map(|l| signed_area(l)).sum::<f64>();
            for piece in loops.iter().flatten() {
                let ((x0, x1), (y0, y1)) = (reach(piece, Vec2::new(1.0, 0.0)), reach(piece, Vec2::new(0.0, 1.0)));
                out.min = Vec2::new(out.min.x.min(x0), out.min.y.min(y0));
                out.max = Vec2::new(out.max.x.max(x1), out.max.y.max(y1));
            }
            if let Some(b) = &p.bend {
                let [end, start, far_start, far_end] = b.strip(&self.rule);
                out.area += b.width(&self.rule) * (b.length + 0.5 * (b.past[0] + b.past[1]));
                out.bend_lines.push([(start + far_start) * 0.5, (end + far_end) * 0.5]);
            }
        }
        Ok(out)
    }
}

fn place_of(places: &[Transform], i: usize) -> Result<&Transform> {
    places.get(i).ok_or_else(|| BrepError::topology("a panel hangs on one that comes after it"))
}

/// What the end of the flange on `bend` keeps from the one on `other`: `n · p ≥ c` for its points laid flat.
fn closing(bend: &Bend, other: &Bend, rule: &Rule) -> Result<(Vec2, f64)> {
    // The inner faces in the frame of the panel both hang on, by a point and the normal out of the sheet.
    let inner = |b: &Bend| -> Result<(Transform, Vec3, Vec3)> {
        let lift = b.lift(rule)?;
        let (z, out) = if b.side == Side::Top { (rule.thickness, Vec3::Z) } else { (0.0, -Vec3::Z) };
        Ok((lift, lift.point(up(b.from + b.out() * b.width(rule), z)), lift.vector(out)))
    };
    let ((lift, p, m), (_, q, l)) = (inner(bend)?, inner(other)?);
    // How far a point is on this flange's side of the plane that halves them.
    let normal = (l - m).normalized().ok_or_else(|| BrepError::unsupported("flanges beside each other in one plane"))?;
    let scale = 1.0 / (l - m).norm();
    let side = |x: Vec3| (l.dot(x - q) - m.dot(x - p)) * scale;
    let slope = [Vec3::X, Vec3::Y, Vec3::Z].map(|e| normal.dot(lift.vector(e)));
    let level = side(lift.point(Vec3::ZERO)) + (slope[2] * rule.thickness).min(0.0);
    Ok((Vec2::new(slope[0], slope[1]), 0.5 * rule.gap - level))
}

/// The part of an outline with `n · p ≥ c`, and the line it is cut along, from and to, as it runs round the part.
fn clip(rim: &[Rim], n: Vec2, c: f64) -> Result<(Vec<Rim>, (Vec2, Vec2))> {
    let refuse = || BrepError::unsupported("a fold that does not cross exactly two straight edges");
    let (mut out, mut leaves, mut enters) = (Vec::new(), Vec::new(), Vec::new());
    for r in rim {
        let (a, b) = (n.dot(r.from) - c, n.dot(r.to) - c);
        if let Some((centre, _)) = r.arc {
            if (n.dot(centre) - c).abs() <= centre.distance(r.from) {
                return Err(BrepError::unsupported("a fold through a round edge"));
            }
        } else if (a >= 0.0) != (b >= 0.0) {
            let at = r.from + (r.to - r.from) * (a / (a - b));
            if a >= 0.0 {
                leaves.push(at);
                out.push(Rim::line(r.from, at));
                // The cut comes next in the ring, closed below.
                out.push(Rim::line(at, at));
            } else {
                enters.push(at);
                out.push(Rim::line(at, r.to));
            }
            continue;
        }
        if a >= 0.0 {
            out.push(*r);
        }
    }
    let ([from], [to]) = (&leaves[..], &enters[..]) else { return Err(refuse()) };
    for r in &mut out {
        if r.from == *from && r.to == *from {
            r.to = *to;
        }
    }
    Ok((out, (*from, *to)))
}
