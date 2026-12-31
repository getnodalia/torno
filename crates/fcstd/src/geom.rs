// SPDX-License-Identifier: MIT OR Apache-2.0
//! The curves and surfaces of a BREP as the file says them, where they are on themselves (for the parameter curves of
//! faces), and their exact forms in `nodalia-brep`.
//!
//! The kernel keeps no parameters of faces, so an exact form only has to be the same set of points; on which side its
//! normal is, is compared afterwards with the side of the file's own normal.

use crate::brp::MAX_RECORDS;
use nodalia_brep::curve::{Circle, Curve as KernelCurve, Ellipse, Line};
use nodalia_brep::math::{Frame, Transform, Vec2, Vec3};
use nodalia_brep::nurbs::{NurbsCurve, NurbsSurface};
use nodalia_brep::surface::{Cone, Cylinder, Plane, Sphere, Surface as KernelSurface, Torus};
use nodalia_brep::swept::{Extrusion, Revolution};
use std::f64::consts::TAU;
use std::sync::Arc;

type Result<T> = std::result::Result<T, String>;

/// Where lengths and directions count as equal.
const SAME: f64 = 1.0e-7;
/// Most times round a periodic spline that one piece of it may go.
const MAX_TURNS: f64 = 4.0;

fn kernel<T>(r: nodalia_brep::Result<T>) -> Result<T> {
    r.map_err(|e| e.to_string())
}

fn unit(v: Vec3) -> Result<Vec3> {
    v.normalized().ok_or_else(|| "a direction has no length".to_owned())
}

/// A motion, mirror or uniform scale, and the factor of the scale.
pub(crate) fn scale_of(t: &Transform) -> Result<f64> {
    let s = t.determinant().abs().cbrt();
    if !(s > 1.0e-9 && s < 1.0e9) {
        return Err("a placement flattens or blows up the shape".to_owned());
    }
    let square = t.linear.transpose().mul_mat(&t.linear);
    let even = (0..3).all(|i| (0..3).all(|j| (square.m[i][j] - if i == j { s * s } else { 0.0 }).abs() <= 1.0e-6 * s * s));
    if even && t.translation.is_finite() { Ok(s) } else { Err("a placement that stretches unevenly is not supported".to_owned()) }
}

/// The flat knots of one direction of a spline: of the whole direction, or of one turn of a periodic one.
#[derive(Debug, Clone)]
pub(crate) struct Knots {
    degree: usize,
    flat: Vec<f64>,
    /// Set for a periodic direction: the length of a turn and the multiplicity of the first knot.
    periodic: Option<(f64, usize)>,
}

/// The knots and, for every control point of the result, which of the file's it is.
struct Unrolled {
    knots: Vec<f64>,
    points: Vec<usize>,
}

impl Knots {
    fn new(degree: usize, periodic: bool, values: &[f64], mults: &[usize], points: usize) -> Result<Knots> {
        if values.len() < 2 || values.len() != mults.len() || values.windows(2).any(|w| !(w[0] < w[1])) {
            return Err("the knots of a spline do not increase".to_owned());
        }
        let used = if periodic { values.len() - 1 } else { values.len() };
        let flat: Vec<f64> = values.iter().zip(mults).take(used).flat_map(|(&k, &m)| std::iter::repeat_n(k, m)).collect();
        let expected = if periodic { points } else { points + degree + 1 };
        if flat.len() != expected || points == 0 {
            return Err("a spline has not as many knots as its control points need".to_owned());
        }
        let periodic = periodic.then(|| (values[values.len() - 1] - values[0], mults[0]));
        Ok(Knots { degree, flat, periodic })
    }

    fn bezier(degree: usize) -> Knots {
        let mut flat = vec![0.0; degree + 1];
        flat.extend(vec![1.0; degree + 1]);
        Knots { degree, flat, periodic: None }
    }

    /// The knots that cover the parameters from `a` to `b`. A periodic direction asked for a whole turn or more gives
    /// exactly one turn, which closes on itself.
    fn over(&self, a: f64, b: f64) -> Result<Unrolled> {
        let Some((period, first)) = self.periodic else {
            let n = self.flat.len() - self.degree - 1;
            return Ok(Unrolled { knots: self.flat.clone(), points: (0..n).collect() });
        };
        let n = self.flat.len() as i64;
        let p = self.degree as i64;
        if !(a.is_finite() && b.is_finite() && period > 0.0 && b - a <= MAX_TURNS * period && a.abs() <= 1.0e4 * period) {
            return Err("a periodic spline is used over an impossible range".to_owned());
        }
        let knot = |j: i64| self.flat[j.rem_euclid(n) as usize] + (j.div_euclid(n)) as f64 * period;
        let tiny = 1.0e-9 * period;
        let (a, b) = if b - a >= period - tiny { (self.flat[0], self.flat[0] + period) } else { (a, b) };
        // The last knot at or before `x`.
        let span = |x: f64| {
            let mut j = (((x - self.flat[0]) / period).floor() as i64 - 1) * n;
            for _ in 0..3 * n + 8 {
                if knot(j + 1) > x {
                    break;
                }
                j += 1;
            }
            j
        };
        let low = span(a + tiny);
        let high = span(b - tiny).max(low);
        let offset = p + 1 - first as i64;
        Ok(Unrolled {
            knots: (low - p..=high + p + 1).map(knot).collect(),
            points: (low - p..=high).map(|j| (j + offset).rem_euclid(n) as usize).collect(),
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Spline {
    knots: Knots,
    points: Vec<Vec3>,
    weights: Vec<f64>,
}

impl Spline {
    pub(crate) fn new(degree: usize, periodic: bool, points: Vec<Vec3>, weights: Vec<f64>, values: &[f64], mults: &[usize]) -> Result<Spline> {
        let knots = Knots::new(degree, periodic, values, mults, points.len())?;
        Ok(Spline { knots, points, weights })
    }

    pub(crate) fn bezier(degree: usize, points: Vec<Vec3>, weights: Vec<f64>) -> Spline {
        Spline { knots: Knots::bezier(degree), points, weights }
    }

    fn nurbs(&self, a: f64, b: f64, by: &Transform) -> Result<NurbsCurve> {
        let u = self.knots.over(a, b)?;
        let points = u.points.iter().map(|&i| by.point(self.points[i])).collect();
        let weights = u.points.iter().map(|&i| self.weights[i]).collect();
        kernel(NurbsCurve::new(self.knots.degree, u.knots, points, weights))
    }
}

/// A curve in space, or in the parameter plane of a surface (with `z` zero).
#[derive(Debug, Clone)]
pub(crate) enum Curve {
    Line {
        origin: Vec3,
        direction: Vec3,
    },
    /// A circle when the semi-axes are equal.
    Ellipse {
        origin: Vec3,
        x: Vec3,
        y: Vec3,
        major: f64,
        minor: f64,
    },
    Parabola {
        origin: Vec3,
        x: Vec3,
        y: Vec3,
        focal: f64,
    },
    Hyperbola {
        origin: Vec3,
        x: Vec3,
        y: Vec3,
        major: f64,
        minor: f64,
    },
    Spline(Spline),
    Trimmed {
        first: f64,
        last: f64,
        base: Box<Curve>,
    },
    Offset {
        distance: f64,
        direction: Vec3,
        base: Box<Curve>,
    },
}

/// A curve made ready to be evaluated between two parameters.
pub(crate) enum Walker<'a> {
    Plain(&'a Curve),
    Nurbs(NurbsCurve),
    Offset(Box<Walker<'a>>, f64, Vec3),
}

impl Walker<'_> {
    pub(crate) fn point(&self, t: f64) -> Vec3 {
        match self {
            Walker::Nurbs(n) => n.point(t),
            Walker::Offset(base, distance, direction) => {
                let h = 1.0e-6 * (1.0 + t.abs());
                let ahead = base.point(t + h) - base.point(t - h);
                base.point(t) + ahead.cross(*direction).normalized().unwrap_or(Vec3::ZERO) * *distance
            }
            Walker::Plain(c) => match c {
                Curve::Line { origin, direction } => *origin + *direction * t,
                Curve::Ellipse { origin, x, y, major, minor } => *origin + *x * (major * t.cos()) + *y * (minor * t.sin()),
                Curve::Parabola { origin, x, y, focal } => *origin + *x * (t * t / (4.0 * focal)) + *y * t,
                Curve::Hyperbola { origin, x, y, major, minor } => *origin + *x * (major * t.cosh()) + *y * (minor * t.sinh()),
                // Not reached: `walker` replaces these.
                Curve::Spline(_) | Curve::Trimmed { .. } | Curve::Offset { .. } => Vec3::ZERO,
            },
        }
    }
}

impl Curve {
    pub(crate) fn walker(&self, a: f64, b: f64) -> Result<Walker<'_>> {
        Ok(match self {
            Curve::Spline(s) => Walker::Nurbs(s.nurbs(a, b, &Transform::IDENTITY)?),
            Curve::Trimmed { base, .. } => base.walker(a, b)?,
            Curve::Offset { distance, direction, base } => Walker::Offset(Box::new(base.walker(a, b)?), *distance, *direction),
            Curve::Parabola { focal, .. } if !(*focal > 0.0) => return Err("a parabola has no focal length".to_owned()),
            c => Walker::Plain(c),
        })
    }

    /// The piece from `a` to `b` as a curve of the kernel, moved by `by`, and the ends of its parameters there.
    pub(crate) fn kernel(&self, a: f64, b: f64, by: &Transform) -> Result<(KernelCurve, f64, f64)> {
        let s = scale_of(by)?;
        if !(a.is_finite() && b.is_finite() && a < b) {
            return Err("an edge has no length in its parameter".to_owned());
        }
        Ok(match self {
            Curve::Line { origin, direction } => {
                let line = kernel(Line::new(by.point(*origin), by.vector(*direction)))?;
                let stretch = by.vector(*direction).norm();
                (KernelCurve::Line(line), a * stretch, b * stretch)
            }
            Curve::Ellipse { origin, x, y, major, minor } => {
                let frame = kernel(Frame::from_xy(by.point(*origin), by.vector(*x), by.vector(*y)))?;
                let b = b.min(a + TAU);
                let curve = if (major - minor).abs() <= 1.0e-12 * major.abs() {
                    KernelCurve::Circle(kernel(Circle::new(frame, major * s))?)
                } else {
                    KernelCurve::Ellipse(kernel(Ellipse::new(frame, major * s, minor * s))?)
                };
                (curve, a, b)
            }
            Curve::Parabola { .. } => {
                // A quadratic in its parameter: exactly the Bézier curve with these control points, over the same parameters.
                let w = self.walker(a, b)?;
                let (p, q) = (w.point(a), w.point(b));
                let slope = match self {
                    Curve::Parabola { x, y, focal, .. } => *x * (a / (2.0 * focal)) + *y,
                    _ => Vec3::ZERO,
                };
                let points = vec![by.point(p), by.point(p + slope * (0.5 * (b - a))), by.point(q)];
                (KernelCurve::Nurbs(kernel(NurbsCurve::new(2, vec![a, a, a, b, b, b], points, vec![1.0; 3]))?), a, b)
            }
            Curve::Hyperbola { origin, x, y, major, minor } => {
                let (mid, half) = (0.5 * (a + b), 0.5 * (b - a));
                if !(half <= 20.0) {
                    return Err("a hyperbola runs too far".to_owned());
                }
                let w = self.walker(a, b)?;
                let top = *origin + (*x * (major * mid.cosh()) + *y * (minor * mid.sinh())) / half.cosh();
                let points = vec![by.point(w.point(a)), by.point(top), by.point(w.point(b))];
                let curve = kernel(NurbsCurve::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], points, vec![1.0, half.cosh(), 1.0]))?;
                (KernelCurve::Nurbs(curve), 0.0, 1.0)
            }
            Curve::Spline(spline) => {
                let curve = spline.nurbs(a, b, by)?;
                let (lo, hi) = curve.domain();
                let (a, b) = (a.max(lo), b.min(hi));
                (KernelCurve::Nurbs(curve), a, b)
            }
            Curve::Trimmed { base, .. } => base.kernel(a, b, by)?,
            Curve::Offset { distance, direction, base } => match base.as_ref() {
                // The offset of a line or of a circle in its plane is a line or a circle.
                Curve::Line { origin, direction: along } => {
                    let side = unit(along.cross(*direction))?;
                    Curve::Line { origin: *origin + side * *distance, direction: *along }.kernel(a, b, by)?
                }
                Curve::Ellipse { origin, x, y, major, minor } if (major - minor).abs() <= 1.0e-12 * major.abs() => {
                    let turn = x.cross(*y).dot(*direction);
                    if (turn.abs() - direction.norm()).abs() > SAME {
                        return Err("an offset of a circle out of its plane is not supported".to_owned());
                    }
                    let r = major + distance * turn.signum();
                    Curve::Ellipse { origin: *origin, x: *x, y: *y, major: r, minor: r }.kernel(a, b, by)?
                }
                _ => return Err("an offset curve is not supported".to_owned()),
            },
        })
    }

    /// The piece from `a` to `b` as a NURBS curve (any parametrisation), to be swept into a surface.
    fn as_nurbs(&self, a: f64, b: f64) -> Result<NurbsCurve> {
        let by = Transform::IDENTITY;
        match self {
            Curve::Ellipse { origin, x, y, major, minor } => {
                // A unit circle stretched onto the axes; control points go with affine maps.
                let (from, sweep) = (a, (b - a).min(TAU));
                let arc = kernel(NurbsCurve::arc(&Frame::WORLD, 1.0, from, sweep))?;
                let points = arc.control_points().iter().map(|p| *origin + *x * (p.x * major) + *y * (p.y * minor)).collect();
                kernel(NurbsCurve::new(arc.degree(), arc.knots().to_vec(), points, arc.weights().to_vec()))
            }
            Curve::Trimmed { base, .. } => base.as_nurbs(a, b),
            c => match c.kernel(a, b, &by)? {
                (KernelCurve::Line(l), t0, t1) => {
                    let ends = vec![l.origin + l.direction * t0, l.origin + l.direction * t1];
                    kernel(NurbsCurve::new(1, vec![t0, t0, t1, t1], ends, vec![1.0; 2]))
                }
                (KernelCurve::Circle(c), t0, t1) => kernel(NurbsCurve::arc(&c.frame, c.radius, t0, (t1 - t0).min(TAU))),
                (KernelCurve::Nurbs(n), t0, t1) => {
                    let (lo, hi) = n.domain();
                    if t0 > lo + 1.0e-12 * (hi - lo) || t1 < hi - 1.0e-12 * (hi - lo) { kernel(n.part(t0, t1)) } else { Ok(n) }
                }
                _ => Err("a curve of this kind cannot be swept".to_owned()),
            },
        }
    }

    /// The whole of the curve: the range it is bounded by, or `None` for a line.
    fn range(&self) -> Option<(f64, f64)> {
        match self {
            Curve::Ellipse { .. } => Some((0.0, TAU)),
            Curve::Spline(s) => {
                let k = &s.knots;
                Some(match k.periodic {
                    Some((period, _)) => (*k.flat.first()?, k.flat.first()? + period),
                    None => (*k.flat.get(k.degree)?, *k.flat.get(k.flat.len().checked_sub(k.degree + 1)?)?),
                })
            }
            Curve::Trimmed { first, last, .. } => Some((*first, *last)),
            Curve::Offset { base, .. } => base.range(),
            Curve::Line { .. } | Curve::Parabola { .. } | Curve::Hyperbola { .. } => None,
        }
    }

    /// How much there is to copy when it is evaluated.
    pub(crate) fn size(&self) -> usize {
        match self {
            Curve::Spline(s) => s.points.len() + s.knots.flat.len(),
            Curve::Trimmed { base, .. } | Curve::Offset { base, .. } => base.size(),
            _ => 1,
        }
    }

    fn base(&self) -> &Curve {
        match self {
            Curve::Trimmed { base, .. } => base.base(),
            c => c,
        }
    }
}

/// The frame of an elementary surface as written: `x` and `y` may be left-handed about `axis`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    pub origin: Vec3,
    pub axis: Vec3,
    pub x: Vec3,
    pub y: Vec3,
}

impl Place {
    fn radial(&self, u: f64) -> Vec3 {
        self.x * u.cos() + self.y * u.sin()
    }

    /// The kernel's frame about the moved axis, `x` where it was.
    fn frame(&self, origin: Vec3, axis: Vec3, by: &Transform) -> Result<Frame> {
        kernel(Frame::new(by.point(origin), by.vector(axis), Some(by.vector(self.x))))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SplineSurface {
    u: Knots,
    v: Knots,
    /// Row by row: point `(i, j)` is at `i * columns + j`.
    points: Vec<Vec3>,
    weights: Vec<f64>,
    columns: usize,
}

impl SplineSurface {
    pub(crate) fn new(
        degrees: [usize; 2],
        periodic: [bool; 2],
        count: [usize; 2],
        points: Vec<Vec3>,
        weights: Vec<f64>,
        knots: [(Vec<f64>, Vec<usize>); 2],
    ) -> Result<SplineSurface> {
        let [(uk, um), (vk, vm)] = knots;
        let u = Knots::new(degrees[0], periodic[0], &uk, &um, count[0])?;
        let v = Knots::new(degrees[1], periodic[1], &vk, &vm, count[1])?;
        Ok(SplineSurface { u, v, points, weights, columns: count[1] })
    }

    pub(crate) fn bezier(du: usize, dv: usize, points: Vec<Vec3>, weights: Vec<f64>) -> SplineSurface {
        SplineSurface { u: Knots::bezier(du), v: Knots::bezier(dv), points, weights, columns: dv + 1 }
    }

    fn nurbs(&self, range: &UvBox, by: &Transform) -> Result<NurbsSurface> {
        let u = self.u.over(range.low.x, range.high.x)?;
        let v = self.v.over(range.low.y, range.high.y)?;
        if u.points.len().saturating_mul(v.points.len()) > MAX_RECORDS {
            return Err("a spline surface has too many control points".to_owned());
        }
        let (mut points, mut weights) = (Vec::new(), Vec::new());
        for &i in &u.points {
            for &j in &v.points {
                let k = i * self.columns + j;
                points.push(by.point(*self.points.get(k).ok_or("a spline surface is missing control points")?));
                weights.push(*self.weights.get(k).ok_or("a spline surface is missing weights")?);
            }
        }
        kernel(NurbsSurface::new(self.u.degree, self.v.degree, u.knots, v.knots, u.points.len(), v.points.len(), points, weights))
    }
}

/// The part of the parameter plane a face uses.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UvBox {
    pub low: Vec2,
    pub high: Vec2,
}

impl UvBox {
    pub(crate) fn empty() -> UvBox {
        UvBox { low: Vec2::new(f64::INFINITY, f64::INFINITY), high: Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY) }
    }

    pub(crate) fn add(&mut self, p: Vec2) {
        self.low = Vec2::new(self.low.x.min(p.x), self.low.y.min(p.y));
        self.high = Vec2::new(self.high.x.max(p.x), self.high.y.max(p.y));
    }

    fn is_finite(&self) -> bool {
        self.low.x <= self.high.x && self.low.y <= self.high.y && self.low.is_finite() && self.high.is_finite()
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Surface {
    Plane(Place),
    Cylinder(Place, f64),
    /// `radius` at `v = 0`, growing by `sin(angle)` along the surface.
    Cone {
        place: Place,
        radius: f64,
        angle: f64,
    },
    Sphere(Place, f64),
    Torus {
        place: Place,
        major: f64,
        minor: f64,
    },
    Extrusion {
        direction: Vec3,
        base: Box<Curve>,
    },
    Revolution {
        origin: Vec3,
        direction: Vec3,
        base: Box<Curve>,
    },
    Spline(Box<SplineSurface>),
    Offset {
        distance: f64,
        base: Box<Surface>,
    },
}

/// A surface made ready to be evaluated.
pub(crate) enum Sheet<'a> {
    Plain(&'a Surface),
    Extrusion(Walker<'a>, Vec3),
    Revolution(Walker<'a>, Vec3, Vec3),
    Nurbs(Box<NurbsSurface>),
    Offset(Box<Sheet<'a>>, f64),
}

impl Sheet<'_> {
    pub(crate) fn point(&self, at: Vec2) -> Vec3 {
        let (u, v) = (at.x, at.y);
        match self {
            Sheet::Extrusion(c, d) => c.point(u) + *d * v,
            Sheet::Revolution(c, o, d) => *o + (c.point(v) - *o).rotated(*d, u),
            Sheet::Nurbs(s) => s.point(u, v),
            Sheet::Offset(base, distance) => base.point(at) + base.normal(at).unwrap_or(Vec3::ZERO) * *distance,
            Sheet::Plain(s) => match s {
                Surface::Plane(p) => p.origin + p.x * u + p.y * v,
                Surface::Cylinder(p, r) => p.origin + p.radial(u) * *r + p.axis * v,
                Surface::Cone { place: p, radius, angle } => p.origin + p.radial(u) * (radius + v * angle.sin()) + p.axis * (v * angle.cos()),
                Surface::Sphere(p, r) => p.origin + (p.radial(u) * v.cos() + p.axis * v.sin()) * *r,
                Surface::Torus { place: p, major, minor } => p.origin + p.radial(u) * (major + minor * v.cos()) + p.axis * (minor * v.sin()),
                // Not reached: `sheet` replaces these.
                Surface::Extrusion { .. } | Surface::Revolution { .. } | Surface::Spline(_) | Surface::Offset { .. } => Vec3::ZERO,
            },
        }
    }

    /// The unit natural normal `Sᵤ × Sᵥ`, or `None` where the surface is singular.
    pub(crate) fn normal(&self, at: Vec2) -> Option<Vec3> {
        let h = |x: f64| 1.0e-6 * (1.0 + x.abs());
        let (hu, hv) = (h(at.x), h(at.y));
        let du = (self.point(Vec2::new(at.x + hu, at.y)) - self.point(Vec2::new(at.x - hu, at.y))) / (2.0 * hu);
        let dv = (self.point(Vec2::new(at.x, at.y + hv)) - self.point(Vec2::new(at.x, at.y - hv))) / (2.0 * hv);
        let n = du.cross(dv);
        (n.norm() > 1.0e-6 * du.norm() * dv.norm()).then(|| n.normalized()).flatten()
    }
}

impl Surface {
    pub(crate) fn sheet(&self, range: &UvBox) -> Result<Sheet<'_>> {
        if !range.is_finite() {
            return Err("a face has no boundary in its parameters".to_owned());
        }
        Ok(match self {
            Surface::Extrusion { direction, base } => Sheet::Extrusion(base.walker(range.low.x, range.high.x)?, unit(*direction)?),
            Surface::Revolution { origin, direction, base } => Sheet::Revolution(base.walker(range.low.y, range.high.y)?, *origin, unit(*direction)?),
            Surface::Spline(s) => Sheet::Nurbs(Box::new(s.nurbs(range, &Transform::IDENTITY)?)),
            Surface::Offset { distance, base } => Sheet::Offset(Box::new(base.sheet(range)?), *distance),
            s => Sheet::Plain(s),
        })
    }

    /// How much there is to copy when it is evaluated.
    pub(crate) fn size(&self) -> usize {
        match self {
            Surface::Extrusion { base, .. } | Surface::Revolution { base, .. } => base.size(),
            Surface::Spline(s) => s.points.len() + s.u.flat.len() + s.v.flat.len(),
            Surface::Offset { base, .. } => base.size(),
            _ => 1,
        }
    }

    pub(crate) fn periods(&self) -> (Option<f64>, Option<f64>) {
        match self {
            Surface::Plane(_) => (None, None),
            Surface::Cylinder(..) | Surface::Cone { .. } | Surface::Sphere(..) => (Some(TAU), None),
            Surface::Torus { .. } => (Some(TAU), Some(TAU)),
            Surface::Extrusion { base, .. } => (curve_period(base), None),
            Surface::Revolution { base, .. } => (Some(TAU), curve_period(base)),
            Surface::Spline(s) => (s.u.periodic.map(|p| p.0), s.v.periodic.map(|p| p.0)),
            Surface::Offset { base, .. } => base.periods(),
        }
    }

    /// The same points as a surface of the kernel, moved by `by`. `range` is what the face uses of the parameters, and
    /// `inside` one place of it.
    pub(crate) fn kernel(&self, range: &UvBox, inside: Vec2, by: &Transform) -> Result<KernelSurface> {
        let s = scale_of(by)?;
        if !range.is_finite() {
            return Err("a face has no boundary in its parameters".to_owned());
        }
        Ok(match self {
            Surface::Plane(p) => {
                let z = unit(p.x.cross(p.y))?;
                KernelSurface::Plane(kernel(Plane::new(p.frame(p.origin, z, by)?))?)
            }
            Surface::Cylinder(p, r) => KernelSurface::Cylinder(kernel(Cylinder::new(p.frame(p.origin, p.axis, by)?, r * s))?),
            Surface::Cone { place: p, radius, angle } => {
                let (sin, cos) = angle.sin_cos();
                if sin.abs() < 1.0e-9 {
                    return Surface::Cylinder(*p, *radius).kernel(range, inside, by);
                }
                let apex = p.origin - p.axis * (radius * cos / sin);
                let axis = p.axis * sin.signum();
                KernelSurface::Cone(kernel(Cone::new(p.frame(apex, axis, by)?, angle.abs()))?)
            }
            Surface::Sphere(p, r) => KernelSurface::Sphere(kernel(Sphere::new(p.frame(p.origin, p.axis, by)?, r * s))?),
            Surface::Torus { place: p, major, minor } => {
                let frame = p.frame(p.origin, p.axis, by)?;
                let (major, minor) = (major * s, minor * s);
                if major > minor {
                    KernelSurface::Torus(kernel(Torus::new(frame, major, minor))?)
                } else {
                    // A torus that reaches its axis has two sheets: the outer one and the lemon inside it.
                    let at = frame.to_local(by.point(self.sheet(range)?.point(inside)));
                    let (rho, h) = (at.x.hypot(at.y), at.z);
                    let off = |centre: f64| (((rho - centre).hypot(h)) - minor).abs();
                    let signed = if off(major) <= off(-major) { major } else { -major };
                    KernelSurface::Torus(kernel(Torus::swept(frame, signed, minor))?)
                }
            }
            Surface::Extrusion { direction, base } => self.extrusion(unit(*direction)?, base, range, by)?,
            Surface::Revolution { origin, direction, base } => revolution(*origin, unit(*direction)?, base, range, inside, by)?,
            Surface::Spline(spline) => KernelSurface::Nurbs(Box::new(spline.nurbs(range, by)?)),
            Surface::Offset { distance, base } => {
                // The offsets of the elementary surfaces are elementary surfaces.
                let outward = |p: &Place| distance * p.x.cross(p.y).dot(p.axis).signum();
                let moved = match base.as_ref() {
                    Surface::Plane(p) => Surface::Plane(Place { origin: p.origin + unit(p.x.cross(p.y))? * *distance, ..*p }),
                    Surface::Cylinder(p, r) => Surface::Cylinder(*p, r + outward(p)),
                    Surface::Sphere(p, r) => Surface::Sphere(*p, r + outward(p)),
                    Surface::Torus { place, major, minor } => Surface::Torus { place: *place, major: *major, minor: minor + outward(place) },
                    Surface::Cone { place, radius, angle } => {
                        let d = outward(place);
                        let origin = place.origin - place.axis * (d * angle.sin());
                        Surface::Cone { place: Place { origin, ..*place }, radius: radius + d * angle.cos(), angle: *angle }
                    }
                    _ => return Err("an offset of a free surface is not supported".to_owned()),
                };
                moved.kernel(range, inside, by)?
            }
        })
    }

    fn extrusion(&self, direction: Vec3, base: &Curve, range: &UvBox, by: &Transform) -> Result<KernelSurface> {
        let parallel = |a: Vec3, b: Vec3| a.cross(b).norm() <= SAME;
        match base.base() {
            Curve::Line { origin, direction: along } => {
                let z = unit(along.cross(direction))?;
                return Ok(KernelSurface::Plane(kernel(Plane::new(kernel(Frame::new(by.point(*origin), by.vector(z), Some(by.vector(*along))))?))?));
            }
            Curve::Ellipse { origin, x, y, major, minor } if major == minor && parallel(x.cross(*y), direction) => {
                let frame = kernel(Frame::new(by.point(*origin), by.vector(direction), Some(by.vector(*x))))?;
                return Ok(KernelSurface::Cylinder(kernel(Cylinder::new(frame, major * scale_of(by)?))?));
            }
            _ => {}
        }
        // The stretch of the curve the face uses, the whole of a closed one.
        let (mut a, mut b) = (range.low.x, range.high.x);
        if let Some((lo, hi)) = base.range() {
            if curve_period(base).is_none() {
                (a, b) = (lo, hi);
            } else if b - a >= hi - lo - 1.0e-9 {
                (a, b) = (lo, lo + (hi - lo));
            }
        }
        let curve = base.as_nurbs(a, b)?;
        let curve = kernel(curve.moved(by))?;
        let along = unit(by.vector(direction))?;
        // A flat spline swept square to its plane has a form of its own, which is measured exactly.
        let heights: Vec<f64> = curve.control_points().iter().map(|p| p.dot(along)).collect();
        let (low, high) = heights.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &x| (l.min(x), h.max(x)));
        if high - low <= SAME
            && curve.degree() > 1
            && let Some(origin) = curve.control_points().first().copied()
        {
            let frame = kernel(Frame::new(origin, along, None))?;
            let flat: Vec<Vec3> = curve.control_points().iter().map(|&p| frame.to_local(p)).map(|p| Vec3::new(p.x, p.y, 0.0)).collect();
            let flat = kernel(NurbsCurve::new(curve.degree(), curve.knots().to_vec(), flat, curve.weights().to_vec()))?;
            if let Ok(swept) = Extrusion::new(frame, flat) {
                return Ok(KernelSurface::Extrusion(Arc::new(swept)));
            }
        }
        let s = scale_of(by)?;
        let margin = 0.01 * (range.high.y - range.low.y) + 1.0e-3;
        let (from, to) = (range.low.y - margin, range.high.y + margin);
        let shifted = kernel(curve.moved(&Transform::translation(along * (from * s))))?;
        Ok(KernelSurface::Nurbs(Box::new(kernel(NurbsSurface::extruded(&shifted, along * ((to - from) * s)))?)))
    }
}

fn curve_period(c: &Curve) -> Option<f64> {
    match c {
        Curve::Ellipse { .. } => Some(TAU),
        Curve::Spline(s) => s.knots.periodic.map(|p| p.0),
        Curve::Trimmed { base, .. } | Curve::Offset { base, .. } => curve_period(base),
        _ => None,
    }
}

/// A curve turned about an axis.
fn revolution(origin: Vec3, axis: Vec3, base: &Curve, range: &UvBox, inside: Vec2, by: &Transform) -> Result<KernelSurface> {
    let s = scale_of(by)?;
    // Where a point is: its height along the axis and the vector from the axis to it.
    let split = |p: Vec3| {
        let h = (p - origin).dot(axis);
        (h, p - origin - axis * h)
    };
    let frame_at = |h: f64, z: Vec3, x: Vec3| kernel(Frame::new(by.point(origin + axis * h), by.vector(z), Some(by.vector(x))));
    let side = axis.any_perpendicular().ok_or("an axis has no length")?;
    match base.base() {
        Curve::Line { origin: from, direction } => {
            let d = unit(*direction)?;
            let climb = d.dot(axis);
            let (h, out) = split(*from);
            if d.cross(axis).norm() <= SAME {
                let frame = frame_at(0.0, axis, out.normalized().unwrap_or(side))?;
                return Ok(KernelSurface::Cylinder(kernel(Cylinder::new(frame, out.norm() * s))?));
            }
            if climb.abs() <= SAME {
                return Ok(KernelSurface::Plane(kernel(Plane::new(frame_at(h, axis, side)?))?));
            }
            // A line that meets the axis sweeps a cone; one that passes it by sweeps a hyperboloid.
            let across = unit(d - axis * climb)?;
            if out.cross(across).norm() <= SAME * (1.0 + out.norm()) {
                let t = -out.dot(across) / (d - axis * climb).norm();
                let apex = h + climb * t;
                let half = (d - axis * climb).norm().atan2(climb.abs());
                // The nappe the face is on.
                let height = split(*from + d * inside.y).0;
                let up = if height >= apex { axis } else { -axis };
                return Ok(KernelSurface::Cone(kernel(Cone::new(frame_at(apex, up, side)?, half))?));
            }
        }
        Curve::Ellipse { origin: centre, x, y, major, minor } if major == minor => {
            let normal = unit(x.cross(*y))?;
            let (h, out) = split(*centre);
            // In a plane that holds the axis.
            if normal.dot(axis).abs() <= SAME && out.dot(normal).abs() <= SAME * (1.0 + out.norm()) {
                if out.norm() <= SAME {
                    let frame = frame_at(h, axis, side)?;
                    return Ok(KernelSurface::Sphere(kernel(Sphere::new(frame, major * s))?));
                }
                let e = unit(out)?;
                // Which side of the axis the arc is on.
                let there = split(base.walker(inside.y, inside.y)?.point(inside.y)).1.dot(e);
                let ring = if there >= 0.0 { out.norm() } else { -out.norm() };
                let frame = frame_at(h, axis, e)?;
                return Ok(KernelSurface::Torus(kernel(Torus::swept(frame, ring * s, major * s))?));
            }
        }
        _ => {}
    }
    let (mut a, mut b) = (range.low.y, range.high.y);
    if let Some((lo, hi)) = base.range() {
        if curve_period(base).is_none() {
            (a, b) = (lo, hi);
        } else if b - a >= hi - lo - 1.0e-9 {
            (a, b) = (lo, lo + (hi - lo));
        }
    }
    let curve = base.as_nurbs(a, b)?;
    // A flat spline in a half plane of the axis has a form of its own.
    let farthest = curve.control_points().iter().map(|&p| split(p).1).fold(Vec3::ZERO, |m, o| if o.norm() > m.norm() { o } else { m });
    if let Some(e) = farthest.normalized() {
        let n = unit(axis.cross(e))?;
        let flat = curve.control_points().iter().all(|&p| (p - origin).dot(n).abs() <= SAME);
        if flat && curve.degree() > 1 {
            let local = curve.control_points().iter().map(|&p| Vec3::new((p - origin).dot(e) * s, (p - origin).dot(axis) * s, 0.0));
            let local = kernel(NurbsCurve::new(curve.degree(), curve.knots().to_vec(), local.collect(), curve.weights().to_vec()))?;
            if by.determinant() > 0.0
                && let Ok(swept) = Revolution::new(frame_at(0.0, axis, e)?, local)
            {
                return Ok(KernelSurface::Revolution(Arc::new(swept)));
            }
        }
    }
    let frame = kernel(Frame::new(by.point(origin), by.vector(axis), Some(by.vector(side))))?;
    let curve = kernel(curve.moved(by))?;
    Ok(KernelSurface::Nurbs(Box::new(kernel(NurbsSurface::revolved(&curve, &frame, TAU))?)))
}
