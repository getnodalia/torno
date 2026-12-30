// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where the operands meet: every edge and every curve in which two faces cross, cut into arcs
//! that share nothing but their end points.

use super::apart::apart;
use super::index::Tree;
use super::record::Record;
use super::scene::{Border, Face, Scene};
use super::shape::Span;
use crate::curve::{Circle, Curve, Line};
use crate::error::{BrepError, Result};
use crate::intersect::{Branch, SurfaceIntersection, intersect};
use crate::math::Point3;
use crate::surface::Surface;
use crate::tol::Tolerance;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;

/// Surfaces and curves that come within this part of the tolerance touch: they meet at one point or along one
/// line there, not at two very near each other. It is less than the tolerance so that everything
/// found from different sides of one contact falls on the same point.
const TOUCH: f64 = 0.5;

/// A piece of a curve between two numbered points (`from` is at its smaller parameter).
#[derive(Debug, Clone)]
pub(super) struct Arc {
    pub span: Span,
    pub from: usize,
    pub to: usize,
}

/// Every arc once, whichever faces it was found from.
#[derive(Debug, Default)]
pub(super) struct Arcs {
    pub list: Vec<Arc>,
    by_ends: HashMap<(usize, usize), Vec<usize>>,
}

impl Arcs {
    fn add(&mut self, arc: Arc, tol: f64) -> usize {
        let known = self.by_ends.entry((arc.from.min(arc.to), arc.from.max(arc.to))).or_default();
        if let Some(&i) = known.iter().find(|&&i| self.list[i].span.runs_along(&arc.span, tol)) {
            return i;
        }
        known.push(self.list.len());
        self.list.push(arc);
        self.list.len() - 1
    }
}

/// The arcs that lie on each surface.
pub(super) type Layouts = Vec<BTreeSet<usize>>;

/// Find every point and curve in which the operands meet. The points are added to the scene's pool.
pub(super) fn intersect_operands(scene: &mut Scene) -> Result<(Arcs, Layouts)> {
    add_contacts(scene)?;
    let meetings = meetings(scene)?;
    let points = scene.pool.tree();
    let on = points_on_faces(scene, &points)?;
    let mut arcs = Arcs::default();
    let mut layouts: Layouts = vec![BTreeSet::new(); scene.records.len()];
    for border in scene.operands.iter().flat_map(|o| &o.borders) {
        for arc in cut_border(scene, &points, border)? {
            let i = arcs.add(arc, scene.tol);
            for r in border.records {
                layouts[r].insert(i);
            }
        }
    }
    for m in &meetings {
        for curve in &m.curves {
            for &(one, other) in &m.sides {
                for arc in cut_branch(scene, curve, [(one, m.r), (other, m.s)], &on)? {
                    let i = arcs.add(arc, scene.tol);
                    layouts[m.r].insert(i);
                    layouts[m.s].insert(i);
                }
            }
        }
    }
    // A whole sphere has no sides. One arc anywhere on it gives its only cell something to stand on.
    for (r, layout) in layouts.iter_mut().enumerate() {
        if layout.is_empty() {
            let f = *scene.records[r].frame();
            let radius = scene.records[r].height(f.origin).abs();
            let (o, m) = scene.records[r].path_up(f.origin + f.x * radius).plane();
            let frame = crate::math::Frame::new(o, m, Some(f.x))?;
            let span = Span { curve: Curve::Circle(Circle::new(frame, radius)?), t0: 0.0, t1: 0.5 };
            let (from, to) = (scene.pool.add(span.point(span.t0)), scene.pool.add(span.point(span.t1)));
            layout.insert(arcs.add(Arc { span, from, to }, scene.tol));
        }
    }
    Ok((arcs, layouts))
}

/// Two surfaces with faces that may meet, and the curves the surfaces have in common.
struct Meeting {
    r: usize,
    s: usize,
    /// The operand whose faces on `r` are meant, and the one whose faces on `s` are.
    sides: Vec<(usize, usize)>,
    curves: Vec<Curve>,
}

/// Intersect every two surfaces with faces that come near each other. Single points of contact, and those where two
/// curves of one pair cross, are added to the pool.
fn meetings(scene: &mut Scene) -> Result<Vec<Meeting>> {
    let within = Tolerance { linear: TOUCH * scene.tol, ..Tolerance::DEFAULT };
    // For each two surfaces, whether the first operand has the face on the one with the smaller number, or the second has.
    let mut near: BTreeMap<(usize, usize), [bool; 2]> = BTreeMap::new();
    for f in scene.operands[0].faces.iter() {
        for g in scene.operands[1].faces.near(&f.bounds, scene.tol).filter(|g| g.record != f.record) {
            let pair = (f.record.min(g.record), f.record.max(g.record));
            let side = usize::from(f.record > g.record);
            if near.get(&pair).is_none_or(|known| !known[side]) && may_meet(scene, f, g) {
                near.entry(pair).or_default()[side] = true;
            }
        }
    }
    let mut out = Vec::new();
    for ((r, s), known) in near {
        let sides: Vec<(usize, usize)> = [(0, 1), (1, 0)].into_iter().zip(known).filter(|x| x.1).map(|x| x.0).collect();
        let found = match (&scene.records[r].surface, &scene.records[s].surface) {
            (Surface::Torus(t), other) | (other, Surface::Torus(t)) => crate::tube::meet(t, other, &within)?,
            (one, other) => match crate::intersect::touching_inside(one, other, &within)? {
                // The faces have a corner where the curve crosses itself, so it is cut there, or do not reach it.
                Some((p, curve)) if scene.pool.knows(p) || !(reached(scene, r, p)? && reached(scene, s, p)?) => {
                    SurfaceIntersection::Branches(vec![Branch { curve, tangent: false }])
                }
                _ => intersect(one, other, &within)?,
            },
        };
        match found {
            SurfaceIntersection::Empty => {}
            // Nothing is cut there, but it is a bad place to ask what is on either side.
            SurfaceIntersection::Point(p) => {
                scene.pool.add(p);
            }
            SurfaceIntersection::Coincident => {
                return Err(BrepError::unsupported("two faces that are nearly, but not exactly, on one surface"));
            }
            SurfaceIntersection::Branches(b) => {
                let curves: Vec<Curve> = b.into_iter().map(|b| b.curve).collect();
                for p in crossing_ellipses(&curves, scene.tol) {
                    scene.pool.add(p);
                }
                // A closed spline is cut where it starts.
                for c in &curves {
                    if let Curve::Nurbs(n) = c
                        && n.is_closed()
                    {
                        scene.pool.add(n.point(n.domain().0));
                    }
                }
                out.push(Meeting { r, s, sides, curves });
            }
        }
    }
    Ok(out)
}

/// Whether a face on the surface `r` holds a point of the surface.
fn reached(scene: &Scene, r: usize, p: Point3) -> Result<bool> {
    for f in scene.operands.iter().flat_map(|o| o.faces.on(r)) {
        if f.touches(&scene.records[r], p, scene.tol)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The points two ellipses in different planes have in common.
fn crossing_ellipses(curves: &[Curve], tol: f64) -> Vec<Point3> {
    let [a @ Curve::Ellipse(_), Curve::Ellipse(e)] = curves else { return Vec::new() };
    let whole = |curve: &Curve| Span { curve: curve.clone(), t0: 0.0, t1: TAU };
    let (one, other) = (whole(a), whole(&Curve::Ellipse(*e)));
    let above = (one.point(0.0) - e.frame.origin).dot(e.frame.z);
    let points = one.crossings(e.frame.origin, e.frame.z, above, above).into_iter().map(|t| one.point(t));
    points.filter(|p| other.closest(*p).1 <= tol).collect()
}

/// Whether two faces come within the tolerance of each other, as far as can be told at a glance.
fn may_meet(scene: &Scene, f: &Face, g: &Face) -> bool {
    let (on, other) = (&scene.records[f.record], &scene.records[g.record]);
    let clear = |f: &Face, on: &Record, g: &Face, other: &Record| matches!(&on.surface, Surface::Cone(k) if apart(k, f, g, other, 2.0 * scene.tol));
    f.bounds.near(&g.bounds, scene.tol) && !clear(f, on, g, other) && !clear(g, other, f, on)
}

/// Add the points where an edge of either operand meets a face it does not belong to.
fn add_contacts(scene: &mut Scene) -> Result<()> {
    let tol = scene.tol;
    let mut found = Vec::new();
    for (own, border) in scene.operands.iter().enumerate().flat_map(|(k, o)| o.borders.iter().map(move |b| (k, b))) {
        let mut near: BTreeMap<usize, Vec<&Face>> = BTreeMap::new();
        // The surfaces with faces of the other operand there.
        let mut foreign: BTreeSet<usize> = BTreeSet::new();
        for (k, o) in scene.operands.iter().enumerate() {
            for f in o.faces.near(&border.bounds, tol).filter(|f| !border.records.contains(&f.record)) {
                near.entry(f.record).or_default().push(f);
                if k != own {
                    foreign.insert(f.record);
                }
            }
        }
        for (r, near) in near {
            let record = &scene.records[r];
            let contacts = match border.span.contacts(&record.surface, TOUCH * tol, tol) {
                // The faces of one solid meet its edges at its own vertices, which are known.
                Err(BrepError::Unsupported(_)) if !foreign.contains(&r) => None,
                other => other?,
            };
            for t in contacts.unwrap_or_default() {
                let p = border.span.point(t);
                for f in &near {
                    if f.touches(record, p, tol)? {
                        found.push(p);
                        break;
                    }
                }
            }
        }
    }
    for p in found {
        scene.pool.add(p);
    }
    // The tip of a cone is a point where curves can meet, though no edge ends there.
    for r in 0..scene.records.len() {
        let record = &scene.records[r];
        let tip = record.frame().origin;
        if matches!(record.surface, crate::surface::Surface::Cone(_)) {
            let mut used = false;
            for f in scene.operands.iter().flat_map(|o| o.faces.on(r)) {
                used |= f.touches(record, tip, tol)?;
            }
            if used {
                scene.pool.add(tip);
            }
        }
    }
    Ok(())
}

/// For each operand and surface, the points on its faces there, their sides included.
type OnFaces = [Vec<Vec<usize>>; 2];

fn points_on_faces(scene: &Scene, points: &Tree) -> Result<OnFaces> {
    let mut out: OnFaces = [vec![Vec::new(); scene.records.len()], vec![Vec::new(); scene.records.len()]];
    for (lists, operand) in out.iter_mut().zip(&scene.operands) {
        for f in operand.faces.iter() {
            for i in points.near(&f.bounds, scene.tol) {
                if f.touches(&scene.records[f.record], scene.pool.at(i), scene.tol)? {
                    lists[f.record].push(i);
                }
            }
        }
        for list in lists {
            list.sort_unstable();
            list.dedup();
        }
    }
    Ok(out)
}

/// The edge cut at every point that lies on it.
fn cut_border(scene: &Scene, points: &Tree, border: &Border) -> Result<Vec<Arc>> {
    let [a, b] = border.ends;
    let mut stops = vec![(border.span.t0, a)];
    for i in points.near(&border.bounds, scene.tol) {
        if i != a && i != b {
            let (t, d) = border.span.closest(scene.pool.at(i));
            if d <= scene.tol && t > border.span.t0 && t < border.span.t1 {
                stops.push((t, i));
            }
        }
    }
    stops.push((border.span.t1, b));
    pieces(scene, &border.span.curve, stops)
}

/// The arcs between points in order along a curve. A straight one runs exactly through its points.
fn pieces(scene: &Scene, curve: &Curve, mut stops: Vec<(f64, usize)>) -> Result<Vec<Arc>> {
    stops.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out = Vec::new();
    for w in stops.windows(2) {
        let ((t0, from), (t1, to)) = (w[0], w[1]);
        let span = if matches!(curve, Curve::Line(_)) {
            let (line, length) = Line::through(scene.pool.at(from), scene.pool.at(to))?;
            Span { curve: Curve::Line(line), t0: 0.0, t1: length }
        } else {
            Span { curve: curve.clone(), t0, t1 }
        };
        out.push(Arc { span, from, to });
    }
    Ok(out)
}

/// The parts of an intersection curve that lie on a face of one operand and on a face of the other.
fn cut_branch(scene: &mut Scene, curve: &Curve, sides: [(usize, usize); 2], on: &OnFaces) -> Result<Vec<Arc>> {
    let tol = scene.tol;
    let [(one, r), (other, s)] = sides;
    let closed = curve.period().is_some();
    let (t0, t1) = match curve {
        Curve::Nurbs(n) => n.domain(),
        _ if closed => (0.0, TAU),
        _ => (f64::NEG_INFINITY, f64::INFINITY),
    };
    let whole = Span { curve: curve.clone(), t0, t1 };
    // The point where a closed spline starts is where it ends.
    let start = matches!(curve, Curve::Nurbs(n) if n.is_closed()).then(|| curve.point(t0));
    // The point where a curve crosses itself is on it twice.
    let twice = if let Curve::Quartic(q) = curve { q.crossing() } else { None };
    let mut stops: Vec<(f64, usize)> = Vec::new();
    let (few, many) = if on[one][r].len() <= on[other][s].len() { (&on[one][r], &on[other][s]) } else { (&on[other][s], &on[one][r]) };
    for &i in few.iter().filter(|i| many.binary_search(i).is_ok()) {
        if start.is_some_and(|p| p.distance(scene.pool.at(i)) <= tol) {
            stops.extend([(t0, i), (t1, i)]);
            continue;
        }
        if let Some(both) = twice.filter(|t| curve.point(t[0]).distance(scene.pool.at(i)) <= tol) {
            stops.extend(both.map(|t| (t, i)));
            continue;
        }
        let (t, d) = whole.closest(scene.pool.at(i));
        if d <= tol {
            stops.push((t, i));
        }
    }
    let shared = |scene: &Scene, span: &Span| -> Result<bool> {
        // Nothing starts or ends inside the span, so one point answers for all of it.
        let p = span.middle();
        for (k, record) in sides {
            let on: &Record = &scene.records[record];
            let mut hit = false;
            for f in scene.operands[k].faces.on(record) {
                hit |= f.touches(on, p, tol)?;
            }
            if !hit {
                return Ok(false);
            }
        }
        Ok(true)
    };
    if closed && stops.is_empty() {
        if !shared(scene, &whole)? {
            return Ok(Vec::new());
        }
        let start = 0.7;
        let at = scene.pool.add(curve.point(start));
        return Ok(vec![Arc { span: Span { curve: curve.clone(), t0: start, t1: start + TAU }, from: at, to: at }]);
    }
    if closed {
        stops.sort_by(|x, y| x.0.total_cmp(&y.0));
        let (t, i) = stops[0];
        stops.push((t + TAU, i));
    }
    let mut out = Vec::new();
    for arc in pieces(scene, curve, stops)? {
        if shared(scene, &arc.span)? {
            out.push(arc);
        }
    }
    Ok(out)
}
