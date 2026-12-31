// SPDX-License-Identifier: MIT OR Apache-2.0
//! A FreeCAD sketch as a Torno sketch: its geometry with shared points, and as many of its constraints as hold the
//! geometry exactly where FreeCAD stored it.

use std::f64::consts::PI;

use nodalia_fcstd::history::{Element, Object};
use solidcore_record::Vec2;
use torno_doc::Document;
use torno_sketch::{ConstraintKind, CurveKind, Sketch, solve};

use super::number;

/// Most geometry entries, or active constraints, of one sketch.
const MAX_ENTRIES: usize = 2000;
/// Curve ends closer than this (mm) are one point.
const SAME_END: f64 = 1.0e-7;
/// A coincidence joins two points already this close (mm).
const SAME_POINT: f64 = 1.0e-6;
/// How far (mm) a constraint may move a point or change a radius.
const MOVE: f64 = 1.0e-6;
/// FreeCAD's "no geometry".
const NONE: i64 = -2000;

/// A sketch rebuilt, with how many of its constraints came over.
pub(super) struct Built {
    pub sketch: Sketch,
    pub total: usize,
    pub kept: usize,
}

/// One entry of the geometry list, by the positions of its points in the list of points.
#[derive(Clone, Copy)]
enum Shape {
    Point(usize),
    Line {
        start: usize,
        end: usize,
    },
    Circle {
        center: usize,
        radius: f64,
    },
    /// `flipped`: FreeCAD's start is the arc's counter-clockwise end.
    Arc {
        center: usize,
        first: usize,
        last: usize,
        flipped: bool,
    },
}

struct Geometry {
    shape: Shape,
    construction: bool,
}

#[derive(Clone, Copy)]
struct Constrain {
    kind: i64,
    value: f64,
    first: (i64, i64),
    second: (i64, i64),
    third: (i64, i64),
    driving: bool,
}

fn attribute(e: &Element, name: &str, label: &str) -> Result<f64, String> {
    e.number(name).ok_or_else(|| format!("{label}: its sketch geometry has no {name}"))
}

fn words(kind: &str) -> &str {
    match kind {
        "Part::GeomEllipse" => "ellipse",
        "Part::GeomArcOfEllipse" => "elliptic arc",
        "Part::GeomBSplineCurve" => "B-spline",
        "Part::GeomArcOfHyperbola" => "hyperbolic arc",
        "Part::GeomArcOfParabola" => "parabolic arc",
        other => other.strip_prefix("Part::Geom").unwrap_or(other),
    }
}

/// The geometry list, and the points it uses in FreeCAD's sketch coordinates. Point 0 is the origin.
fn geometry(object: &Object, label: &str) -> Result<(Vec<Geometry>, Vec<[f64; 2]>), String> {
    let elements = object.property("Geometry");
    let mut entries = Vec::new();
    let mut points = vec![[0.0, 0.0]];
    let mut at = 0;
    while let Some(head) = elements.get(at) {
        at += 1;
        if head.tag != "Geometry" {
            continue;
        }
        if entries.len() >= MAX_ENTRIES {
            return Err(format!("{label}: a sketch too large to rebuild"));
        }
        let kind = head.get("type").unwrap_or("geometry");
        let children: Vec<&Element> = elements.iter().skip(at).take_while(|e| e.depth > head.depth).collect();
        let construction = children.iter().any(|e| e.tag == "Construction" && e.get("value") == Some("1"));
        let child = |tag: &str| children.iter().find(|e| e.tag == tag).copied().ok_or_else(|| format!("{label}: its sketch geometry is incomplete"));
        let mut point = |x: f64, y: f64| {
            points.push([x, y]);
            points.len() - 1
        };
        let shape = match kind {
            "Part::GeomPoint" => {
                let e = child("GeomPoint")?;
                Shape::Point(point(attribute(e, "X", label)?, attribute(e, "Y", label)?))
            }
            "Part::GeomLineSegment" => {
                let e = child("LineSegment")?;
                let start = point(attribute(e, "StartX", label)?, attribute(e, "StartY", label)?);
                let end = point(attribute(e, "EndX", label)?, attribute(e, "EndY", label)?);
                Shape::Line { start, end }
            }
            "Part::GeomCircle" => {
                let e = child("Circle")?;
                let center = point(attribute(e, "CenterX", label)?, attribute(e, "CenterY", label)?);
                Shape::Circle { center, radius: attribute(e, "Radius", label)? }
            }
            "Part::GeomArcOfCircle" => {
                let e = child("ArcOfCircle")?;
                let (cx, cy, radius) = (attribute(e, "CenterX", label)?, attribute(e, "CenterY", label)?, attribute(e, "Radius", label)?);
                let flipped = e.number("NormalZ").is_some_and(|z| z < 0.0);
                let turn = e.number("AngleXU").unwrap_or(0.0);
                let (from, to) = (attribute(e, "StartAngle", label)?, attribute(e, "EndAngle", label)?);
                let (from, to) = if flipped { (PI - turn - to, PI - turn - from) } else { (turn + from, turn + to) };
                let center = point(cx, cy);
                let first = point(cx + radius * from.cos(), cy + radius * from.sin());
                let last = point(cx + radius * to.cos(), cy + radius * to.sin());
                Shape::Arc { center, first, last, flipped }
            }
            other => return Err(format!("{label}: a sketch {} is not rebuilt yet", words(other))),
        };
        entries.push(Geometry { shape, construction });
    }
    Ok((entries, points))
}

fn constraints(object: &Object, label: &str) -> Result<Vec<Constrain>, String> {
    let mut out = Vec::new();
    for e in object.property("Constraints").iter().filter(|e| e.tag == "Constrain") {
        let flag = |name: &str| !matches!(e.get(name), Some("0" | "false"));
        if !flag("IsActive") {
            continue;
        }
        if out.len() >= MAX_ENTRIES {
            return Err(format!("{label}: a sketch too large to rebuild"));
        }
        let geo = |name: &str| e.integer(name).unwrap_or(NONE);
        let position = |name: &str| e.integer(name).unwrap_or(0);
        out.push(Constrain {
            kind: e.integer("Type").unwrap_or(0),
            value: e.number("Value").unwrap_or(0.0),
            first: (geo("First"), position("FirstPos")),
            second: (geo("Second"), position("SecondPos")),
            third: (geo("Third"), position("ThirdPos")),
            driving: flag("IsDriving"),
        });
    }
    Ok(out)
}

/// The list position of the point a constraint names.
fn listed(entries: &[Geometry], (geo, position): (i64, i64)) -> Option<usize> {
    // Both axes start at the origin.
    if geo == -1 || geo == -2 {
        return (position == 1).then_some(0);
    }
    let entry = entries.get(usize::try_from(geo).ok()?)?;
    match (entry.shape, position) {
        (Shape::Point(p), 1) => Some(p),
        (Shape::Line { start, .. }, 1) => Some(start),
        (Shape::Line { end, .. }, 2) => Some(end),
        (Shape::Circle { center, .. } | Shape::Arc { center, .. }, 3) => Some(center),
        (Shape::Arc { first, last, flipped, .. }, 1) => Some(if flipped { last } else { first }),
        (Shape::Arc { first, last, flipped, .. }, 2) => Some(if flipped { first } else { last }),
        _ => None,
    }
}

fn root(of: &mut [usize], mut i: usize) -> usize {
    while let Some(&up) = of.get(i).filter(|&&up| up != i) {
        if let Some(&above) = of.get(up)
            && let Some(slot) = of.get_mut(i)
        {
            *slot = above;
        }
        i = up;
    }
    i
}

fn join(of: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(of, a), root(of, b));
    // The lower position stays: the origin, then the first in the file.
    if let Some(slot) = of.get_mut(a.max(b)) {
        *slot = a.min(b);
    }
}

fn close(points: &[[f64; 2]], a: usize, b: usize, within: f64) -> bool {
    match (points.get(a), points.get(b)) {
        (Some(p), Some(q)) => (p[0] - q[0]).hypot(p[1] - q[1]) <= within,
        _ => false,
    }
}

/// Which points are one: curve ends that meet, and coincidences.
fn shared(entries: &[Geometry], points: &[[f64; 2]], constraints: &[Constrain]) -> Vec<usize> {
    let mut of: Vec<usize> = (0..points.len()).collect();
    let mut ends: Vec<usize> = entries
        .iter()
        .flat_map(|e| match e.shape {
            Shape::Line { start, end } => vec![start, end],
            Shape::Arc { first, last, .. } => vec![first, last],
            Shape::Point(_) | Shape::Circle { .. } => Vec::new(),
        })
        .collect();
    let x = |i: usize| points.get(i).map_or(0.0, |p| p[0]);
    ends.sort_by(|&a, &b| x(a).total_cmp(&x(b)));
    for (k, &a) in ends.iter().enumerate() {
        for &b in ends.iter().skip(k + 1).take_while(|&&b| x(b) - x(a) <= SAME_END) {
            if close(points, a, b, SAME_END) {
                join(&mut of, a, b);
            }
        }
    }
    for c in constraints.iter().filter(|c| c.kind == 1) {
        if let (Some(a), Some(b)) = (listed(entries, c.first), listed(entries, c.second))
            && close(points, a, b, SAME_POINT)
        {
            join(&mut of, a, b);
        }
    }
    of
}

/// The sketch being built, with where FreeCAD's entries went.
struct Builder<'a> {
    doc: &'a mut Document,
    sketch: Sketch,
    /// The degrees of freedom left.
    dof: usize,
    entries: Vec<Geometry>,
    /// The Torno point of each listed point.
    points: Vec<usize>,
    /// The Torno curve of each entry.
    curves: Vec<Option<usize>>,
}

impl Builder<'_> {
    fn point(&self, at: (i64, i64)) -> Option<usize> {
        self.points.get(listed(&self.entries, at)?).copied()
    }

    fn curve(&self, geo: i64) -> Option<usize> {
        self.curves.get(usize::try_from(geo).ok()?).copied().flatten()
    }

    fn line(&self, geo: i64) -> Option<usize> {
        let c = self.curve(geo)?;
        matches!(self.sketch.curves.get(c)?.kind, CurveKind::Line { .. }).then_some(c)
    }

    fn round(&self, geo: i64) -> Option<usize> {
        let c = self.curve(geo)?;
        matches!(self.sketch.curves.get(c)?.kind, CurveKind::Circle { .. } | CurveKind::Arc { .. }).then_some(c)
    }

    fn ends(&self, line: usize) -> Option<(usize, usize)> {
        match self.sketch.curves.get(line)?.kind {
            CurveKind::Line { a, b } => Some((a, b)),
            _ => None,
        }
    }

    /// Whether `trial` leaves every point and radius where the sketch has them.
    fn unmoved(&self, trial: &Sketch) -> bool {
        let points = self.sketch.points.iter().zip(&trial.points);
        let circles = self.sketch.curves.iter().zip(&trial.curves);
        points.map(|(a, b)| (a.pos.x - b.pos.x).hypot(a.pos.y - b.pos.y)).all(|d| d <= MOVE)
            && circles
                .map(|(a, b)| match (&a.kind, &b.kind) {
                    (CurveKind::Circle { r: a, .. }, CurveKind::Circle { r: b, .. }) => (a - b).abs(),
                    _ => 0.0,
                })
                .all(|d| d <= MOVE)
    }

    /// Adds the constraint if the sketch then solves, loses freedom and moves nothing. `parameter` is the value and
    /// unit of the model parameter a dimension takes.
    fn add(&mut self, kind: ConstraintKind, parameter: Option<(f64, &str)>) -> bool {
        let parameter = parameter.map(|(value, unit)| self.doc.new_model_param(&format!("{} {unit}", number(value)), unit));
        let mut with = self.sketch.clone();
        let added = with.add_constraint(kind, parameter.clone()).is_ok();
        if added {
            let mut trial = with.clone();
            let report = solve(&mut trial);
            if report.ok() && report.dof < self.dof && self.unmoved(&trial) {
                // FreeCAD's positions are kept, not the solver's.
                self.sketch = with;
                self.dof = report.dof;
                return true;
            }
        }
        if let Some(name) = parameter {
            // Nothing uses it, so it goes.
            let _ = self.doc.remove_param(&name);
        }
        false
    }

    /// The first of `kinds` that is accepted.
    fn first(&mut self, kinds: impl IntoIterator<Item = ConstraintKind>, parameter: Option<(f64, &str)>) -> bool {
        kinds.into_iter().any(|k| self.add(k, parameter))
    }

    fn try_constraint(&mut self, c: &Constrain) -> bool {
        let alone = c.second.0 == NONE;
        let named = [c.first.0, c.second.0, c.third.0];
        // Geometry projected from elsewhere is not drawn, so nothing can refer to it.
        if named.iter().any(|&g| g <= -3 && g != NONE) {
            return false;
        }
        let (first, second) = (c.first.0, c.second.0);
        let value = c.value.abs();
        let length = Some((value, "mm"));
        match c.kind {
            2 | 3 => {
                let horizontal = c.kind == 2;
                if c.first.1 == 0 && alone {
                    let Some(l) = self.line(first) else { return false };
                    return self.add(if horizontal { ConstraintKind::Horizontal { l } } else { ConstraintKind::Vertical { l } }, None);
                }
                let (Some(p), Some(q)) = (self.point(c.first), self.point(c.second)) else { return false };
                let kind = if horizontal { ConstraintKind::HorizontalPoints { p, q } } else { ConstraintKind::VerticalPoints { p, q } };
                self.add(kind, None)
            }
            4 => match (self.line(first), self.line(second)) {
                (Some(a), Some(b)) => self.add(ConstraintKind::Parallel { a, b }, None),
                _ => false,
            },
            5 => match (self.curve(first), self.curve(second)) {
                (Some(a), Some(b)) if self.line(first).is_some() && self.line(second).is_some() => self.add(ConstraintKind::Collinear { a, b }, None),
                (Some(a), Some(b)) => self.add(ConstraintKind::Tangent { a, b }, None),
                _ => false,
            },
            10 => match (self.curve(first), self.curve(second)) {
                (Some(a), Some(b)) => self.add(ConstraintKind::Perpendicular { a, b }, None),
                _ => false,
            },
            12 => match (self.curve(first), self.curve(second)) {
                (Some(a), Some(b)) => self.add(ConstraintKind::Equal { a, b }, None),
                _ => false,
            },
            14 => self.symmetric(c),
            13 => {
                let Some(p) = self.point(c.first) else { return false };
                let kind = match second {
                    -1 => ConstraintKind::HorizontalPoints { p, q: 0 },
                    -2 => ConstraintKind::VerticalPoints { p, q: 0 },
                    _ => match self.curve(second) {
                        Some(curve) => ConstraintKind::PointOnCurve { p, c: curve },
                        None => return false,
                    },
                };
                self.add(kind, None)
            }
            17 => {
                if c.first.1 == 0
                    && let Some((a, b)) = self.line(first).and_then(|l| self.ends(l))
                {
                    let one = self.add(ConstraintKind::Fix { p: a }, None);
                    let two = self.add(ConstraintKind::Fix { p: b }, None);
                    return one || two;
                }
                match self.point(c.first) {
                    Some(p) => self.add(ConstraintKind::Fix { p }, None),
                    None => false,
                }
            }
            11 | 18 => {
                let Some(curve) = self.round(first) else { return false };
                let kind = if c.kind == 11 { ConstraintKind::Radius { c: curve, value } } else { ConstraintKind::Diameter { c: curve, value } };
                self.add(kind, length)
            }
            7 | 8 => {
                let points = match (c.first.1, alone) {
                    (0, true) => self.line(first).and_then(|l| self.ends(l)),
                    (_, true) => self.point(c.first).map(|p| (0, p)),
                    _ => self.point(c.first).zip(self.point(c.second)),
                };
                let Some((p, q)) = points else { return false };
                let kind = if c.kind == 7 { ConstraintKind::DistanceX { p, q, value } } else { ConstraintKind::DistanceY { p, q, value } };
                self.add(kind, length)
            }
            6 => {
                if alone {
                    let Some(l) = self.line(first).filter(|_| c.first.1 == 0) else { return false };
                    return self.add(ConstraintKind::Length { l, value }, length);
                }
                let kind = match (c.first.1, c.second.1) {
                    (0, 0) => return false,
                    (_, 0) => self.point(c.first).zip(self.line(second)).map(|(p, l)| ConstraintKind::PointLineDistance { p, l, value }),
                    (0, _) => self.point(c.second).zip(self.line(first)).map(|(p, l)| ConstraintKind::PointLineDistance { p, l, value }),
                    _ => self.point(c.first).zip(self.point(c.second)).map(|(p, q)| ConstraintKind::Distance { p, q, value }),
                };
                match kind {
                    Some(kind) => self.add(kind, length),
                    None => false,
                }
            }
            9 => self.angle(c),
            _ => false,
        }
    }

    fn symmetric(&mut self, c: &Constrain) -> bool {
        let (third, position) = c.third;
        if position != 0 {
            // A point in the middle of a line's two ends.
            let (Some(p), Some(l)) = (self.point(c.third), self.line(c.first.0)) else { return false };
            return c.first.0 == c.second.0 && self.add(ConstraintKind::Midpoint { p, l }, None);
        }
        let (Some(p), Some(q)) = (self.point(c.first), self.point(c.second)) else { return false };
        let kind = match third {
            -1 => ConstraintKind::VerticalPoints { p, q },
            -2 => ConstraintKind::HorizontalPoints { p, q },
            _ => match self.line(third) {
                Some(l) => ConstraintKind::Symmetric { p, q, l },
                None => return false,
            },
        };
        self.add(kind, None)
    }

    fn angle(&mut self, c: &Constrain) -> bool {
        let v = c.value;
        let degrees = Some((v.to_degrees(), "deg"));
        let against = |geo: i64| geo == NONE || geo == -1 || geo == -2;
        if against(c.second.0) || against(c.first.0) {
            let (line, axis) = if against(c.second.0) { (c.first.0, c.second.0) } else { (c.second.0, c.first.0) };
            let Some(l) = self.line(line) else { return false };
            let base = if axis == -2 { v + PI / 2.0 } else { v };
            return [base, -base, PI - base, base - PI]
                .into_iter()
                .any(|a| self.add(ConstraintKind::LineAngle { l, value: a }, Some((a.to_degrees(), "deg"))));
        }
        let (Some(a), Some(b)) = (self.line(c.first.0), self.line(c.second.0)) else { return false };
        [(v, false), (v, true), (-v, false), (-v, true)].into_iter().any(|(t, flip)| {
            let value = t.abs();
            let parameter = degrees.map(|(d, unit)| (d.abs(), unit));
            let mut kinds = vec![ConstraintKind::Angle { a, b, value, flip }];
            if t < 0.0 {
                kinds.push(ConstraintKind::Angle { a: b, b: a, value, flip });
            }
            self.first(kinds, parameter)
        })
    }
}

/// The sketch of `object`, its dimensions as model parameters of `doc`.
pub(super) fn build(object: &Object, label: &str, doc: &mut Document) -> Result<Built, String> {
    let (entries, listed_points) = geometry(object, label)?;
    let constraints = constraints(object, label)?;
    let of = shared(&entries, &listed_points, &constraints);

    let fail = |e: &dyn std::fmt::Display| format!("{label}: {e}");
    let mut sketch = Sketch::new();
    let mut of = of;
    let mut points = Vec::with_capacity(listed_points.len());
    let mut placed: std::collections::HashMap<usize, usize> = std::collections::HashMap::from([(root(&mut of, 0), 0)]);
    for i in 0..listed_points.len() {
        let class = root(&mut of, i);
        let at = match placed.get(&class) {
            Some(&at) => at,
            None => {
                let [x, y] = listed_points.get(class).copied().unwrap_or_default();
                let at = sketch.add_point(Vec2::new(x, y), None).map_err(|e| fail(&e))?;
                placed.insert(class, at);
                at
            }
        };
        points.push(at);
    }

    let torno = |i: usize| points.get(i).copied().unwrap_or(0);
    let mut curves = Vec::with_capacity(entries.len());
    for entry in &entries {
        let kind = match entry.shape {
            Shape::Point(_) => None,
            // A line of no length is nothing to draw.
            Shape::Line { start, end } => (torno(start) != torno(end)).then(|| CurveKind::Line { a: torno(start), b: torno(end) }),
            Shape::Circle { center, radius } => Some(CurveKind::Circle { c: torno(center), r: radius }),
            Shape::Arc { center, first, last, .. } => Some(CurveKind::Arc { c: torno(center), a: torno(first), b: torno(last) }),
        };
        let curve = match kind {
            Some(kind) => {
                let at = sketch.add_curve(kind, None).map_err(|e| fail(&e))?;
                if let Some(c) = sketch.curves.get_mut(at) {
                    c.construction = entry.construction;
                }
                Some(at)
            }
            None => None,
        };
        curves.push(curve);
    }

    let dof = solve(&mut sketch.clone()).dof;
    let mut builder = Builder { doc, sketch, dof, entries, points, curves };
    let (mut total, mut kept) = (0, 0);
    for c in constraints.iter().filter(|c| c.kind != 1) {
        total += 1;
        if c.driving && builder.try_constraint(c) {
            kept += 1;
        }
    }
    Ok(Built { sketch: builder.sketch, total, kept })
}
