// SPDX-License-Identifier: MIT OR Apache-2.0
//! The curves of a file, with their own parameters, and the exact pieces of them that edges and surfaces use.

use crate::MAX_DEPTH;
use crate::budget::Budget;
use crate::chunk::{Reader, Result};
use crate::class;
use nodalia_brep::curve::{Circle as KernelCircle, Curve as KernelCurve, Line as KernelLine};
use nodalia_brep::math::{Frame, Transform, Vec3};
use nodalia_brep::nurbs::{MAX_DEGREE, NurbsCurve};
use std::f64::consts::TAU;

/// Parameters closer than this share of their range are the same.
const SAME: f64 = 1.0e-9;

fn kernel<T>(r: nodalia_brep::Result<T>) -> Result<T> {
    r.map_err(|e| e.to_string())
}

/// An arc of a circle: `center + radius (cos a x + sin a y)` for `a` from `from` to `to` (`from < to`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Arc {
    pub center: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub radius: f64,
    pub from: f64,
    pub to: f64,
}

impl Arc {
    pub fn point(&self, a: f64) -> Vec3 {
        let (s, c) = a.sin_cos();
        self.center + (self.x * c + self.y * s) * self.radius
    }

    pub fn derivative(&self, a: f64) -> Vec3 {
        let (s, c) = a.sin_cos();
        (self.y * c - self.x * s) * self.radius
    }

    pub fn normal(&self) -> Vec3 {
        self.x.cross(self.y)
    }

    pub fn frame(&self) -> Result<Frame> {
        kernel(Frame::from_xy(self.center, self.x, self.y))
    }
}

/// A whole curve as the file has it.
#[derive(Debug, Clone)]
pub(crate) enum Curve {
    Line { from: Vec3, to: Vec3, domain: [f64; 2] },
    Arc { arc: Arc, domain: [f64; 2] },
    Polyline { points: Vec<Vec3>, params: Vec<f64> },
    Poly { params: Vec<f64>, segments: Vec<Curve> },
    Nurbs(Box<NurbsCurve>),
}

/// An exact piece of a curve, from its start to its end.
#[derive(Debug, Clone)]
pub(crate) enum Piece {
    Line { a: Vec3, b: Vec3 },
    Arc(Arc),
    Spline { curve: Box<NurbsCurve>, t0: f64, t1: f64 },
}

fn increasing(params: &[f64]) -> bool {
    params.windows(2).all(|w| w[0] < w[1])
}

/// The span of `params` that `t` falls in.
fn span(params: &[f64], t: f64) -> usize {
    params.partition_point(|&p| p <= t).saturating_sub(1).min(params.len().saturating_sub(2))
}

fn lerp(a: f64, b: f64, s: f64) -> f64 {
    a * (1.0 - s) + b * s
}

impl Curve {
    pub fn domain(&self) -> [f64; 2] {
        match self {
            Curve::Line { domain, .. } | Curve::Arc { domain, .. } => *domain,
            Curve::Polyline { params, .. } | Curve::Poly { params, .. } => {
                [params.first().copied().unwrap_or(0.0), params.last().copied().unwrap_or(0.0)]
            }
            Curve::Nurbs(n) => {
                let (a, b) = n.domain();
                [a, b]
            }
        }
    }

    /// The point and the derivative at `t`.
    pub fn eval(&self, t: f64) -> (Vec3, Vec3) {
        match self {
            Curve::Line { from, to, domain } => {
                let k = 1.0 / (domain[1] - domain[0]);
                (from.lerp(*to, (t - domain[0]) * k), (*to - *from) * k)
            }
            Curve::Arc { arc, domain } => {
                let k = (arc.to - arc.from) / (domain[1] - domain[0]);
                let a = arc.from + (t - domain[0]) * k;
                (arc.point(a), arc.derivative(a) * k)
            }
            Curve::Polyline { points, params } => {
                let i = span(params, t);
                let (a, b) = (points.get(i).copied().unwrap_or(Vec3::ZERO), points.get(i + 1).copied().unwrap_or(Vec3::ZERO));
                let (lo, hi) = (params.get(i).copied().unwrap_or(0.0), params.get(i + 1).copied().unwrap_or(1.0));
                let k = 1.0 / (hi - lo);
                (a.lerp(b, (t - lo) * k), (b - a) * k)
            }
            Curve::Poly { params, segments } => {
                let i = span(params, t);
                let Some(segment) = segments.get(i) else { return (Vec3::ZERO, Vec3::ZERO) };
                let (lo, hi) = (params.get(i).copied().unwrap_or(0.0), params.get(i + 1).copied().unwrap_or(1.0));
                let [a, b] = segment.domain();
                let k = (b - a) / (hi - lo);
                let (p, d) = segment.eval(a + (t - lo) * k);
                (p, d * k)
            }
            Curve::Nurbs(n) => {
                let d = n.derivatives(t, 1);
                (d.first().copied().unwrap_or(Vec3::ZERO), d.get(1).copied().unwrap_or(Vec3::ZERO))
            }
        }
    }

    /// The exact piece between two parameters, `p0 < p1`.
    pub fn piece(&self, p0: f64, p1: f64) -> Result<Piece> {
        let [lo, hi] = self.domain();
        let slack = SAME * (hi - lo).abs().max(lo.abs()).max(hi.abs()).max(1.0);
        if !(p0 >= lo - slack && p1 <= hi + slack) {
            return Err("an edge uses a part of its curve that is not there".to_owned());
        }
        let (p0, p1) = (p0.max(lo), p1.min(hi));
        if !(p0 < p1) {
            return Err("an edge with an empty parameter range".to_owned());
        }
        Ok(match self {
            Curve::Line { .. } => Piece::Line { a: self.eval(p0).0, b: self.eval(p1).0 },
            Curve::Arc { arc, domain } => {
                let k = (arc.to - arc.from) / (domain[1] - domain[0]);
                Piece::Arc(Arc { from: arc.from + (p0 - domain[0]) * k, to: arc.from + (p1 - domain[0]) * k, ..*arc })
            }
            Curve::Polyline { points, params } => {
                let (i, j) = (span(params, p0 + slack), span(params, p1 - slack));
                if i == j {
                    Piece::Line { a: self.eval(p0).0, b: self.eval(p1).0 }
                } else {
                    let mut through = vec![self.eval(p0).0];
                    let mut at = vec![p0];
                    for k in i + 1..=j {
                        through.push(*points.get(k).ok_or("a polyline with too few points")?);
                        at.push(*params.get(k).ok_or("a polyline with too few parameters")?);
                    }
                    through.push(self.eval(p1).0);
                    at.push(p1);
                    let mut knots = vec![p0];
                    knots.extend(&at);
                    knots.push(p1);
                    let weights = vec![1.0; through.len()];
                    Piece::Spline { curve: Box::new(kernel(NurbsCurve::new(1, knots, through, weights))?), t0: p0, t1: p1 }
                }
            }
            Curve::Poly { params, segments } => {
                let (i, j) = (span(params, p0 + slack), span(params, p1 - slack));
                let mut parts = Vec::new();
                for k in i..=j {
                    let segment = segments.get(k).ok_or("a polycurve with too few segments")?;
                    let (from, to) = (params.get(k).copied().unwrap_or(0.0), params.get(k + 1).copied().unwrap_or(0.0));
                    let [a, b] = segment.domain();
                    let map = |t: f64| lerp(a, b, ((t - from) / (to - from)).clamp(0.0, 1.0));
                    let (s0, s1) = (map(p0.max(from)), map(p1.min(to)));
                    if s0 < s1 {
                        parts.push((segment.piece(s0, s1)?, [p0.max(from), p1.min(to)]));
                    }
                }
                match parts.len() {
                    0 => return Err("an edge with an empty parameter range".to_owned()),
                    1 => parts.remove(0).0,
                    _ => join(parts)?,
                }
            }
            Curve::Nurbs(n) => {
                // An end a rounding away from a knot would leave a span of no length, which the kernel takes for a
                // boundary that crosses itself.
                let near = (hi - lo).abs() * 1.0e-9;
                let at_knot = |t: f64| n.knots().iter().copied().find(|k| (k - t).abs() <= near).unwrap_or(t);
                let (p0, p1) = (at_knot(p0), at_knot(p1));
                if n.degree() == 1 && n.control_points().len() == 2 {
                    Piece::Line { a: n.point(p0), b: n.point(p1) }
                } else {
                    Piece::Spline { curve: n.clone(), t0: p0, t1: p1 }
                }
            }
        })
    }

    pub fn whole(&self) -> Result<Piece> {
        let [a, b] = self.domain();
        self.piece(a, b)
    }

    /// The smooth pieces the curve is made of, for a profile.
    pub fn smooth_pieces(&self, out: &mut Vec<Piece>, depth: usize, budget: &mut Budget) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err("curves nest too deeply".to_owned());
        }
        budget.records(1)?;
        match self {
            Curve::Poly { segments, .. } => {
                for s in segments {
                    s.smooth_pieces(out, depth + 1, budget)?;
                }
            }
            Curve::Polyline { points, .. } => {
                budget.records(points.len())?;
                out.extend(points.windows(2).map(|w| Piece::Line { a: w[0], b: w[1] }));
            }
            Curve::Nurbs(n) => {
                let (lo, hi) = n.domain();
                let p = n.degree();
                let knots = n.knots();
                let mut breaks = vec![lo];
                let mut i = 0;
                while let Some(&k) = knots.get(i) {
                    let run = knots.get(i..).map_or(1, |r| r.iter().take_while(|&&x| x == k).count()).max(1);
                    if k > lo && k < hi && run >= p {
                        // A kink only where the direction changes.
                        let h = (hi - lo) * 1.0e-9;
                        let (a, b) = (n.derivatives(k - h, 1), n.derivatives(k + h, 1));
                        let turned = match (a.get(1), b.get(1)) {
                            (Some(a), Some(b)) => nodalia_brep::math::angle_between(*a, *b).is_none_or(|x| x > 1.0e-5),
                            _ => true,
                        };
                        if p == 1 || turned {
                            breaks.push(k);
                        }
                    }
                    i += run;
                }
                breaks.push(hi);
                budget.records(breaks.len())?;
                for w in breaks.windows(2) {
                    if breaks.len() == 2 {
                        out.push(self.whole()?);
                    } else if p == 1 {
                        out.push(Piece::Line { a: n.point(w[0]), b: n.point(w[1]) });
                    } else {
                        budget.points(n.control_points().len())?;
                        let part = kernel(n.part(w[0], w[1]))?;
                        out.push(Piece::Spline { t0: w[0], t1: w[1], curve: Box::new(part) });
                    }
                }
            }
            Curve::Line { .. } | Curve::Arc { .. } => out.push(self.whole()?),
        }
        Ok(())
    }

    /// The curve moved by a similarity or a mirrored one.
    pub fn moved(&self, by: &Transform, scale: f64) -> Result<Curve> {
        Ok(match self {
            Curve::Line { from, to, domain } => Curve::Line { from: by.point(*from), to: by.point(*to), domain: *domain },
            Curve::Arc { arc, domain } => Curve::Arc { arc: move_arc(arc, by, scale)?, domain: *domain },
            Curve::Polyline { points, params } => Curve::Polyline { points: points.iter().map(|&p| by.point(p)).collect(), params: params.clone() },
            Curve::Poly { params, segments } => {
                Curve::Poly { params: params.clone(), segments: segments.iter().map(|s| s.moved(by, scale)).collect::<Result<_>>()? }
            }
            Curve::Nurbs(n) => Curve::Nurbs(Box::new(kernel(n.moved(by))?)),
        })
    }

    pub fn size(&self) -> usize {
        match self {
            Curve::Line { .. } | Curve::Arc { .. } => 2,
            Curve::Polyline { points, .. } => points.len(),
            Curve::Poly { segments, .. } => segments.iter().map(Curve::size).sum(),
            Curve::Nurbs(n) => n.control_points().len(),
        }
    }
}

fn move_arc(arc: &Arc, by: &Transform, scale: f64) -> Result<Arc> {
    let unit = |v: Vec3| by.vector(v).normalized().ok_or_else(|| "an arc flattened by its placement".to_owned());
    Ok(Arc { center: by.point(arc.center), x: unit(arc.x)?, y: unit(arc.y)?, radius: arc.radius * scale, ..*arc })
}

impl Piece {
    pub fn start(&self) -> Vec3 {
        match self {
            Piece::Line { a, .. } => *a,
            Piece::Arc(c) => c.point(c.from),
            Piece::Spline { curve, t0, .. } => curve.point(*t0),
        }
    }

    pub fn end(&self) -> Vec3 {
        match self {
            Piece::Line { b, .. } => *b,
            Piece::Arc(c) => c.point(c.to),
            Piece::Spline { curve, t1, .. } => curve.point(*t1),
        }
    }

    /// The point and derivative at the share `s` of the way.
    pub fn at(&self, s: f64) -> (Vec3, Vec3) {
        match self {
            Piece::Line { a, b } => (a.lerp(*b, s), *b - *a),
            Piece::Arc(c) => {
                let t = lerp(c.from, c.to, s);
                (c.point(t), c.derivative(t) * (c.to - c.from))
            }
            Piece::Spline { curve, t0, t1 } => {
                let d = curve.derivatives(lerp(*t0, *t1, s), 1);
                (d.first().copied().unwrap_or(Vec3::ZERO), d.get(1).copied().unwrap_or(Vec3::ZERO) * (t1 - t0))
            }
        }
    }

    pub fn reversed(&self) -> Result<Piece> {
        Ok(match self {
            Piece::Line { a, b } => Piece::Line { a: *b, b: *a },
            Piece::Arc(c) => Piece::Arc(Arc { y: -c.y, from: -c.to, to: -c.from, ..*c }),
            Piece::Spline { curve, t0, t1 } => {
                let (lo, hi) = curve.domain();
                let turned = kernel(curve.reversed())?;
                Piece::Spline { curve: Box::new(turned), t0: lo + (hi - t1), t1: lo + (hi - t0) }
            }
        })
    }

    pub fn moved(&self, by: &Transform, scale: Option<f64>) -> Result<Piece> {
        Ok(match (self, scale) {
            (Piece::Line { a, b }, _) => Piece::Line { a: by.point(*a), b: by.point(*b) },
            (Piece::Arc(c), Some(s)) => Piece::Arc(move_arc(c, by, s)?),
            (Piece::Arc(_), None) => self.spline()?.moved(by, None)?,
            (Piece::Spline { curve, t0, t1 }, _) => Piece::Spline { curve: Box::new(kernel(curve.moved(by))?), t0: *t0, t1: *t1 },
        })
    }

    /// The same points as a rational spline clamped at both ends.
    pub fn nurbs(&self) -> Result<NurbsCurve> {
        match self {
            Piece::Line { a, b } => kernel(NurbsCurve::new(1, vec![0.0, 0.0, 1.0, 1.0], vec![*a, *b], vec![1.0, 1.0])),
            Piece::Arc(c) => kernel(NurbsCurve::arc(&c.frame()?, c.radius, c.from, (c.to - c.from).min(TAU))),
            Piece::Spline { curve, t0, t1 } => {
                let (lo, hi) = curve.domain();
                let (a, b) = (t0.max(lo), t1.min(hi));
                kernel(curve.part(a, b))
            }
        }
    }

    pub fn spline(&self) -> Result<Piece> {
        let curve = self.nurbs()?;
        let (t0, t1) = curve.domain();
        Ok(Piece::Spline { curve: Box::new(curve), t0, t1 })
    }

    /// The curve of the kernel and the parameters of the two ends on it.
    pub fn kernel(&self) -> Result<(KernelCurve, f64, f64)> {
        Ok(match self {
            Piece::Line { a, b } => {
                let (line, length) = kernel(KernelLine::through(*a, *b))?;
                (KernelCurve::Line(line), 0.0, length)
            }
            Piece::Arc(c) => {
                let circle = kernel(KernelCircle::new(c.frame()?, c.radius))?;
                let sweep = c.to - c.from;
                let sweep = if (sweep - TAU).abs() < 1.0e-9 { TAU } else { sweep };
                (KernelCurve::Circle(circle), c.from, c.from + sweep)
            }
            Piece::Spline { curve, t0, t1 } => {
                let (lo, hi) = curve.domain();
                (KernelCurve::Nurbs((**curve).clone()), t0.max(lo), t1.min(hi))
            }
        })
    }

    pub fn size(&self) -> usize {
        match self {
            Piece::Line { .. } | Piece::Arc(_) => 2,
            Piece::Spline { curve, .. } => curve.control_points().len(),
        }
    }
}

/// The control points of a clamped spline raised to `degree`, piece by piece, as Bézier points in homogeneous form, and
/// the share of its domain at which each piece ends.
fn beziers(curve: &NurbsCurve, degree: usize) -> Result<Vec<(Vec<(Vec3, f64)>, f64)>> {
    let p = curve.degree();
    let (lo, hi) = curve.domain();
    let inner: Vec<f64> = curve.knots().iter().copied().filter(|&k| k > lo && k < hi).collect();
    let split = kernel(curve.with_breaks(&inner))?;
    // Every inner knot now appears `p` times, so every `p`-th control point starts a piece.
    let points: Vec<(Vec3, f64)> = split.control_points().iter().zip(split.weights()).map(|(q, &w)| (*q * w, w)).collect();
    let mut ends = inner;
    ends.dedup();
    ends.push(hi);
    let mut out = Vec::with_capacity(ends.len());
    for (i, end) in ends.into_iter().enumerate() {
        let mut bezier = points.get(i * p..=i * p + p).ok_or("a spline that cannot be cut into pieces")?.to_vec();
        for d in p..degree {
            let mut raised = Vec::with_capacity(d + 2);
            raised.extend(bezier.first().copied());
            for k in 1..=d {
                let s = k as f64 / (d + 1) as f64;
                if let (Some(a), Some(b)) = (bezier.get(k - 1), bezier.get(k)) {
                    raised.push((a.0 * s + b.0 * (1.0 - s), a.1 * s + b.1 * (1.0 - s)));
                }
            }
            raised.extend(bezier.last().copied());
            bezier = raised;
        }
        out.push((bezier, (end - lo) / (hi - lo)));
    }
    Ok(out)
}

/// Pieces that follow one another as one spline; each comes with the parameters it takes in the whole.
fn join(parts: Vec<(Piece, [f64; 2])>) -> Result<Piece> {
    let splines: Vec<(NurbsCurve, [f64; 2])> = parts.iter().map(|(p, r)| Ok((p.nurbs()?, *r))).collect::<Result<_>>()?;
    let degree = splines.iter().map(|s| s.0.degree()).max().unwrap_or(1);
    if degree > MAX_DEGREE {
        return Err("a curve of too high a degree".to_owned());
    }
    let (Some(first), Some(last)) = (splines.first(), splines.last()) else { return Err("nothing to join".to_owned()) };
    let (t0, t1) = (first.1[0], last.1[1]);
    let mut knots = vec![t0; degree + 1];
    let mut points: Vec<Vec3> = Vec::new();
    let mut weights: Vec<f64> = Vec::new();
    for (curve, [a, b]) in &splines {
        let mut from = 0.0;
        for (bezier, to) in beziers(curve, degree)? {
            let end = lerp(*a, *b, to);
            if !(end > lerp(*a, *b, from)) {
                continue;
            }
            from = to;
            // A common factor of all weights of a piece does not change it: the joint keeps one weight.
            let scale = match (weights.last(), bezier.first()) {
                (Some(&w), Some(q)) => w / q.1,
                _ => 1.0,
            };
            for (i, (q, w)) in bezier.iter().enumerate() {
                let (point, weight) = (*q / *w, *w * scale);
                if i == 0
                    && let Some(joint) = points.last_mut()
                {
                    *joint = (*joint + point) * 0.5;
                    continue;
                }
                points.push(point);
                weights.push(weight);
            }
            knots.extend(std::iter::repeat_n(end, degree));
        }
    }
    knots.push(t1);
    let curve = kernel(NurbsCurve::new(degree, knots, points, weights))?;
    Ok(Piece::Spline { curve: Box::new(curve), t0, t1 })
}

/// Control points as the file has them: `dim` numbers and a weight for rational ones, weighted.
pub(crate) fn control_points(r: &mut Reader, count: usize, dim: usize, rational: bool) -> Result<(Vec<Vec3>, Vec<f64>)> {
    let mut points = Vec::with_capacity(count);
    let mut weights = Vec::with_capacity(count);
    for _ in 0..count {
        let mut p = [0.0; 3];
        for slot in p.iter_mut().take(dim) {
            *slot = r.number()?;
        }
        let w = if rational { r.number()? } else { 1.0 };
        if !(w > 0.0) {
            return Err("a spline with a weight that is not positive".to_owned());
        }
        points.push(Vec3::new(p[0] / w, p[1] / w, p[2] / w));
        weights.push(w);
    }
    Ok((points, weights))
}

/// The knots of the file leave out the first and the last.
pub(crate) fn knots(r: &mut Reader, order: usize, count: usize) -> Result<Vec<f64>> {
    let k = r.count(8)?;
    if order.checked_add(count).is_none_or(|n| n < 2 || k != n - 2) {
        return Err("a spline with a wrong number of knots".to_owned());
    }
    let mut knots = Vec::with_capacity(k + 2);
    for _ in 0..k {
        knots.push(r.number()?);
    }
    let (first, last) = (*knots.first().ok_or("a spline without knots")?, *knots.last().ok_or("a spline without knots")?);
    knots.insert(0, first);
    knots.push(last);
    Ok(knots)
}

fn nurbs(r: &mut Reader, budget: &mut Budget) -> Result<NurbsCurve> {
    let dim = r.i32()?;
    let rational = r.i32()? != 0;
    let order = r.i32()?;
    let count = r.i32()?;
    r.skip(8 + 48)?;
    if !(2..=3).contains(&dim) || !(2..=MAX_DEGREE as i32 + 1).contains(&order) || count < order {
        return Err("a spline of an unsupported kind".to_owned());
    }
    let (dim, order, count) = (dim as usize, order as usize, count as usize);
    let knots = knots(r, order, count)?;
    if usize::try_from(r.i32()?) != Ok(count) || count > r.left() / (8 * (dim + usize::from(rational))) {
        return Err("a spline with a wrong number of points".to_owned());
    }
    budget.points(count)?;
    let (points, weights) = control_points(r, count, dim, rational)?;
    kernel(NurbsCurve::new(order - 1, knots, points, weights))
}

/// A curve from a serialized object.
pub(crate) fn read(r: &mut Reader, depth: usize, budget: &mut Budget) -> Result<Curve> {
    let (id, mut data) = r.object()?.ok_or("a curve that is missing")?;
    data_of(&id, &mut data, depth, budget)
}

pub(crate) fn data_of(id: &[u8; 16], r: &mut Reader, depth: usize, budget: &mut Budget) -> Result<Curve> {
    if depth > MAX_DEPTH {
        return Err("curves nest too deeply".to_owned());
    }
    budget.records(1)?;
    r.version()?;
    let domain = |r: &mut Reader| {
        let d = r.interval()?;
        if d[0] < d[1] { Ok(d) } else { Err("a curve with an empty domain".to_owned()) }
    };
    Ok(if class::LINE_CURVE.contains(id) {
        let (from, to) = (r.point()?, r.point()?);
        Curve::Line { from, to, domain: domain(r)? }
    } else if class::ARC_CURVE.contains(id) {
        let [center, x, y, _] = r.plane()?;
        let radius = r.number()?;
        r.skip(72)?;
        let angles = r.interval()?;
        let domain = domain(r)?;
        let unit = |v: Vec3| v.normalized().ok_or_else(|| "an arc without a plane".to_owned());
        let (x, y) = (unit(x)?, unit(y)?);
        if !(radius > 0.0 && angles[1] > angles[0] && angles[1] - angles[0] <= TAU + 1.0e-9) {
            return Err("an arc with no length or more than a turn".to_owned());
        }
        Curve::Arc { arc: Arc { center, x, y, radius, from: angles[0], to: angles[1] }, domain }
    } else if class::POLYLINE_CURVE.contains(id) {
        let n = r.count(24)?;
        budget.points(n)?;
        let points = (0..n).map(|_| r.point()).collect::<Result<Vec<_>>>()?;
        let m = r.count(8)?;
        let params = (0..m).map(|_| r.number()).collect::<Result<Vec<_>>>()?;
        if n != m || n < 2 || !increasing(&params) {
            return Err("a polyline whose points and parameters do not match".to_owned());
        }
        Curve::Polyline { points, params }
    } else if class::POLY_CURVE.contains(id) {
        let n = r.count(12)?;
        r.skip(8 + 48)?;
        let m = r.count(8)?;
        let params = (0..m).map(|_| r.number()).collect::<Result<Vec<_>>>()?;
        if n == 0 || m != n + 1 || !params.windows(2).all(|w| w[0] <= w[1]) {
            return Err("a polycurve whose segments and parameters do not match".to_owned());
        }
        let mut kept = vec![params[0]];
        let mut segments = Vec::new();
        for i in 0..n {
            let segment = read(r, depth + 1, budget)?;
            // Old files have segments of no length.
            if params[i + 1] > params[i] {
                segments.push(segment);
                kept.push(params[i + 1]);
            }
        }
        if segments.is_empty() {
            return Err("an empty polycurve".to_owned());
        }
        Curve::Poly { params: kept, segments }
    } else if class::NURBS_CURVE.contains(id) {
        Curve::Nurbs(Box::new(nurbs(r, budget)?))
    } else {
        return Err("a curve of an unknown kind".to_owned());
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Files write the end of an edge a rounding away from a knot of its curve; taking it as written leaves a span
    /// of no length, and the face that uses the edge fails the kernel's check.
    #[test]
    fn an_end_a_rounding_away_from_a_knot_is_on_it() {
        let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0];
        let points = (0..5).map(|i| Vec3::new(f64::from(i), f64::from(i % 2), 0.0)).collect();
        let curve = Curve::Nurbs(Box::new(NurbsCurve::new(2, knots, points, vec![1.0; 5]).unwrap()));
        let Ok(Piece::Spline { t0, .. }) = curve.piece(1.0 - f64::EPSILON, 2.0) else { panic!("not a spline") };
        assert_eq!(t0.to_bits(), 1.0_f64.to_bits());
    }
}
