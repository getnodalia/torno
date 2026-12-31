// SPDX-License-Identifier: MIT OR Apache-2.0
//! The surfaces of a file, with their own parameters, and the kernel surface each one is.

use crate::budget::Budget;
use crate::chunk::{Reader, Result};
use crate::class;
use crate::curve::{self, Curve, Piece, control_points, knots};
use nodalia_brep::math::{Frame, Transform, Vec3};
use nodalia_brep::nurbs::{MAX_DEGREE, NurbsCurve, NurbsSurface};
use nodalia_brep::surface::{Cone, Cylinder, Plane, Sphere, Surface as KernelSurface, Torus};
use nodalia_brep::swept::Revolution;
use std::sync::Arc;

/// Geometry that agrees within this share of its size is taken to be the same.
const SAME: f64 = 1.0e-9;

fn kernel<T>(r: nodalia_brep::Result<T>) -> Result<T> {
    r.map_err(|e| e.to_string())
}

#[derive(Debug, Clone)]
pub(crate) enum Surface {
    Plane {
        origin: Vec3,
        x: Vec3,
        y: Vec3,
        /// Domains of `u` and `v`, and the lengths along `x` and `y` they run over.
        domain: [[f64; 2]; 2],
        extent: [[f64; 2]; 2],
    },
    Rev {
        from: Vec3,
        to: Vec3,
        angle: [f64; 2],
        /// The parameters of the angle.
        param: [f64; 2],
        profile: Box<Curve>,
        transposed: bool,
    },
    Sum {
        base: Vec3,
        a: Box<Curve>,
        c: Box<Curve>,
    },
    Nurbs(Box<NurbsSurface>),
}

/// What a surface is in the kernel.
pub(crate) struct Made {
    pub surface: KernelSurface,
    /// Whether the natural normal of the kernel's surface is that of the file's, when that is known without looking.
    pub agrees: Option<bool>,
}

fn nurbs_made(s: NurbsSurface) -> Made {
    // The kernel's poles are sides on which `v` is constant.
    let turned = !s.poles_u().is_empty() && s.poles_v().is_empty();
    let s = if turned { s.transposed() } else { s };
    Made { surface: KernelSurface::Nurbs(Box::new(s)), agrees: Some(!turned) }
}

fn found(surface: KernelSurface) -> Made {
    Made { surface, agrees: None }
}

/// The part of `p` across the axis, and along it.
fn split(p: Vec3, from: Vec3, z: Vec3) -> (Vec3, f64) {
    let d = p - from;
    let h = d.dot(z);
    (d - z * h, h)
}

impl Surface {
    pub fn domain(&self) -> [[f64; 2]; 2] {
        match self {
            Surface::Plane { domain, .. } => *domain,
            Surface::Rev { param, profile, transposed, .. } => {
                if *transposed {
                    [profile.domain(), *param]
                } else {
                    [*param, profile.domain()]
                }
            }
            Surface::Sum { a, c, .. } => [a.domain(), c.domain()],
            Surface::Nurbs(s) => {
                let (u, v) = (s.domain_u(), s.domain_v());
                [[u.0, u.1], [v.0, v.1]]
            }
        }
    }

    /// The point and the two derivatives at `(u, v)`; the natural normal is `du × dv`.
    pub fn eval(&self, u: f64, v: f64) -> (Vec3, Vec3, Vec3) {
        match self {
            Surface::Plane { origin, x, y, domain, extent } => {
                let at = |t: f64, k: usize| {
                    let (d, e) = (domain[k], extent[k]);
                    let slope = (e[1] - e[0]) / (d[1] - d[0]);
                    (e[0] + (t - d[0]) * slope, slope)
                };
                let ((a, da), (b, db)) = (at(u, 0), at(v, 1));
                (*origin + *x * a + *y * b, *x * da, *y * db)
            }
            Surface::Rev { from, to, angle, param, profile, transposed } => {
                let (t, s) = if *transposed { (v, u) } else { (u, v) };
                let slope = (angle[1] - angle[0]) / (param[1] - param[0]);
                let theta = angle[0] + (t - param[0]) * slope;
                let k = (*to - *from).normalized().unwrap_or(Vec3::Z);
                let (p, d) = profile.eval(s);
                let q = (p - *from).rotated(k, theta);
                let (round, along) = (k.cross(q) * slope, d.rotated(k, theta));
                if *transposed { (*from + q, along, round) } else { (*from + q, round, along) }
            }
            Surface::Sum { base, a, c } => {
                let ((p, du), (q, dv)) = (a.eval(u), c.eval(v));
                (*base + p + q, du, dv)
            }
            Surface::Nurbs(s) => {
                let j = s.jet(u, v);
                (j.p, j.u, j.v)
            }
        }
    }

    pub fn size(&self) -> usize {
        match self {
            Surface::Plane { .. } => 4,
            Surface::Rev { profile, .. } => profile.size().saturating_mul(9),
            Surface::Sum { a, c, .. } => a.size().saturating_mul(c.size()),
            Surface::Nurbs(s) => s.control_points().len(),
        }
    }

    /// The surface moved by a similarity or a mirrored one. `scale` is its stretch.
    pub fn moved_similar(&self, by: &Transform, scale: f64) -> Result<Surface> {
        let mirrored = by.reverses_orientation();
        let unit = |v: Vec3| by.vector(v).normalized().ok_or_else(|| "a plane flattened by its placement".to_owned());
        Ok(match self {
            Surface::Plane { origin, x, y, domain, extent } => Surface::Plane {
                origin: by.point(*origin),
                x: unit(*x)?,
                y: unit(*y)?,
                domain: *domain,
                extent: extent.map(|e| e.map(|v| v * scale)),
            },
            Surface::Rev { from, to, angle, param, profile, transposed } => {
                // Seen in a mirror a turn goes the other way round: the same turn about the axis turned round.
                let (from, to) = if mirrored { (by.point(*to), by.point(*from)) } else { (by.point(*from), by.point(*to)) };
                Surface::Rev { from, to, angle: *angle, param: *param, profile: Box::new(profile.moved(by, scale)?), transposed: *transposed }
            }
            Surface::Sum { base, a, c } => {
                Surface::Sum { base: by.vector(*base) - by.translation, a: Box::new(a.moved(by, scale)?), c: Box::new(c.moved(by, scale)?) }
            }
            Surface::Nurbs(s) => Surface::Nurbs(Box::new(kernel(s.moved(by))?)),
        })
    }

    /// The same points as a rational spline surface, `u` and `v` running the same way.
    pub fn nurbs(&self, budget: &mut Budget) -> Result<NurbsSurface> {
        budget.points(self.size())?;
        Ok(match self {
            Surface::Plane { domain, .. } => {
                let points: Vec<Vec3> = [(0, 0), (0, 1), (1, 0), (1, 1)].iter().map(|&(i, j)| self.eval(domain[0][i], domain[1][j]).0).collect();
                let knots = vec![0.0, 0.0, 1.0, 1.0];
                kernel(NurbsSurface::new(1, 1, knots.clone(), knots, 2, 2, points, vec![1.0; 4]))?
            }
            Surface::Rev { from, to, angle, profile, transposed, .. } => {
                let z = (*to - *from).normalized().ok_or("a revolution about an axis without a length")?;
                let frame = kernel(Frame::new(*from, z, None))?;
                let turn = kernel(Transform::rotation(*from, z, angle[0]))?;
                let profile = kernel(profile.whole()?.nurbs()?.moved(&turn))?;
                let made = kernel(NurbsSurface::revolved(&profile, &frame, angle[1] - angle[0]))?;
                if *transposed { made.transposed() } else { made }
            }
            Surface::Sum { base, a, c } => {
                let (a, c) = (a.whole()?.nurbs()?, c.whole()?.nurbs()?);
                let (na, nc) = (a.control_points().len(), c.control_points().len());
                budget.points(na.saturating_mul(nc))?;
                let mut points = Vec::with_capacity(na * nc);
                let mut weights = Vec::with_capacity(na * nc);
                for (p, wp) in a.control_points().iter().zip(a.weights()) {
                    for (q, wq) in c.control_points().iter().zip(c.weights()) {
                        points.push(*base + *p + *q);
                        weights.push(wp * wq);
                    }
                }
                kernel(NurbsSurface::new(a.degree(), c.degree(), a.knots().to_vec(), c.knots().to_vec(), na, nc, points, weights))?
            }
            Surface::Nurbs(s) => (**s).clone(),
        })
    }

    /// The kernel's surface: the simplest kind that is exactly this one.
    pub fn made(&self, budget: &mut Budget) -> Result<Made> {
        Ok(match self {
            Surface::Plane { origin, x, y, .. } => found(plane(*origin, *x, *y)?),
            Surface::Rev { from, to, profile, .. } => match revolved(*from, *to, profile)? {
                Some(s) => found(s),
                None => nurbs_made(self.nurbs(budget)?),
            },
            Surface::Sum { base, a, c } => {
                let swept = |profile: &Curve, along: &Curve| -> Result<Option<KernelSurface>> {
                    let Piece::Line { a, b } = along.whole()? else { return Ok(None) };
                    let shift = *base + a;
                    let profile = profile.whole()?.moved(&Transform::translation(shift), Some(1.0))?;
                    extruded(&profile, b - a)
                };
                match swept(a, c)? {
                    Some(s) => found(s),
                    None => match swept(c, a)? {
                        Some(s) => found(s),
                        None => nurbs_made(self.nurbs(budget)?),
                    },
                }
            }
            Surface::Nurbs(s) => match flat(s)? {
                Some(plane) => found(plane),
                None => nurbs_made((**s).clone()),
            },
        })
    }
}

fn plane(origin: Vec3, x: Vec3, y: Vec3) -> Result<KernelSurface> {
    Ok(KernelSurface::Plane(kernel(Plane::new(kernel(Frame::from_xy(origin, x, y))?))?))
}

/// The greatest distance of the points from the first of them.
fn reach(points: &[Vec3]) -> f64 {
    let Some(&first) = points.first() else { return 0.0 };
    points.iter().map(|p| p.distance(first)).fold(0.0, f64::max)
}

/// The plane a spline surface is, when all its control points are on one.
fn flat(s: &NurbsSurface) -> Result<Option<KernelSurface>> {
    let points = s.control_points();
    let near = SAME * reach(points);
    let Some(&a) = points.first() else { return Ok(None) };
    let Some(&b) = points.iter().max_by(|p, q| p.distance(a).total_cmp(&q.distance(a))) else { return Ok(None) };
    let Some(x) = (b - a).normalized() else { return Ok(None) };
    let off = |p: &Vec3| (*p - a).cross(x).norm();
    let Some(&c) = points.iter().max_by(|p, q| off(p).total_cmp(&off(q))) else { return Ok(None) };
    let Some(n) = x.cross(c - a).normalized().filter(|_| off(&c) > 1.0e-3 * reach(points)) else { return Ok(None) };
    if points.iter().any(|p| (*p - a).dot(n).abs() > near) {
        return Ok(None);
    }
    plane(a, x, n.cross(x)).map(Some)
}

/// The points of a piece of a curve that show where it goes.
fn hull(p: &Piece) -> Vec<Vec3> {
    match p {
        Piece::Line { a, b } => vec![*a, *b],
        Piece::Arc(_) => (0..=16).map(|i| p.at(f64::from(i) / 16.0).0).collect(),
        Piece::Spline { curve, .. } => curve.control_points().to_vec(),
    }
}

/// What a curve turned about an axis makes, when the kernel has a kind for it.
fn revolved(from: Vec3, to: Vec3, profile: &Curve) -> Result<Option<KernelSurface>> {
    let z = (to - from).normalized().ok_or("a revolution about an axis without a length")?;
    // A polyline or polycurve makes a surface with creases, which only a spline surface holds in one piece.
    if matches!(profile, Curve::Polyline { points, .. } if points.len() > 2) || matches!(profile, Curve::Poly { segments, .. } if segments.len() > 1)
    {
        return Ok(None);
    }
    let profile = profile.whole()?;
    let points = hull(&profile);
    let near = SAME * reach(&points).max(points.first().map_or(0.0, |p| split(*p, from, z).0.norm()));
    // The direction from the axis in which the profile goes furthest.
    let far = points.iter().map(|p| split(*p, from, z).0).max_by(|a, b| a.norm().total_cmp(&b.norm()));
    let Some(e) = far.and_then(Vec3::normalized) else { return Ok(None) };
    let side = z.cross(e);
    let in_meridian = |p: &Vec3| (*p - from).dot(side).abs() <= near;
    let frame = |h: f64| kernel(Frame::new(from + z * h, z, Some(e)));
    let straight = match &profile {
        Piece::Line { a, b } => Some((*a, *b)),
        Piece::Arc(_) => None,
        Piece::Spline { curve, .. } => {
            let (a, b) = (profile.start(), profile.end());
            let on_line = (b - a).normalized().filter(|d| curve.control_points().iter().all(|p| (*p - a).cross(*d).norm() <= near));
            on_line.map(|_| (a, b))
        }
    };
    if let Some((a, b)) = straight {
        if !in_meridian(&a) || !in_meridian(&b) {
            return Ok(None);
        }
        let ((ra, ha), (rb, hb)) = (split(a, from, z), split(b, from, z));
        let (ra, rb) = (ra.dot(e), rb.dot(e));
        return Ok(if (ra - rb).abs() <= near {
            if ra.abs() > near { Some(KernelSurface::Cylinder(kernel(Cylinder::new(frame(ha)?, ra.abs()))?)) } else { None }
        } else if (ha - hb).abs() <= near {
            let f = frame(ha)?;
            Some(KernelSurface::Plane(kernel(Plane::new(f))?))
        } else if ra * rb >= -(near * near) {
            let apex = ha - ra * (hb - ha) / (rb - ra);
            let half = ((rb - ra) / (hb - ha)).abs().atan();
            Some(KernelSurface::Cone(kernel(Cone::new(frame(apex)?, half))?))
        } else {
            None
        });
    }
    if let Piece::Arc(arc) = &profile {
        let n = arc.normal();
        if n.dot(z).abs() <= SAME && (arc.center - from).dot(n).abs() <= near {
            let (rc, hc) = split(arc.center, from, z);
            let major = rc.dot(e);
            let one_side = points.iter().all(|p| split(*p, from, z).0.dot(e) >= -near);
            if !one_side {
                return Ok(None);
            }
            return Ok(Some(if major.abs() <= near {
                KernelSurface::Sphere(kernel(Sphere::new(frame(hc)?, arc.radius))?)
            } else {
                KernelSurface::Torus(kernel(Torus::swept(frame(hc)?, major, arc.radius))?)
            }));
        }
        return Ok(None);
    }
    // A smooth spline in a plane with the axis and off it.
    let Piece::Spline { curve, t0, t1 } = &profile else { return Ok(None) };
    if !points.iter().all(in_meridian) {
        return Ok(None);
    }
    let curve = kernel(curve.part(*t0, *t1))?;
    let flat = curve.control_points().iter().map(|p| {
        let (r, h) = split(*p, from, z);
        Vec3::new(r.dot(e), h, 0.0)
    });
    let Ok(section) = NurbsCurve::new(curve.degree(), curve.knots().to_vec(), flat.collect(), curve.weights().to_vec()) else { return Ok(None) };
    Ok(Revolution::new(frame(0.0)?, section).ok().map(|r| KernelSurface::Revolution(Arc::new(r))))
}

/// The plane or cylinder a line or an arc makes when swept along `along`. Other curves stay NURBS surfaces, not the
/// kernel's extrusion kind: its mesher cannot fill one whose profile has a short span under a long sweep.
fn extruded(profile: &Piece, along: Vec3) -> Result<Option<KernelSurface>> {
    let z = along.normalized().ok_or("an extrusion that does not move")?;
    match profile {
        Piece::Line { a, b } => {
            let e = *b - *a;
            if e.cross(z).norm() <= SAME * e.norm() {
                return Err("a line swept along itself".to_owned());
            }
            plane(*a, e, z).map(Some)
        }
        Piece::Arc(c) if c.normal().cross(z).norm() <= SAME => {
            let frame = kernel(Frame::new(c.center, z, Some(c.x)))?;
            Ok(Some(KernelSurface::Cylinder(kernel(Cylinder::new(frame, c.radius))?)))
        }
        Piece::Arc(_) | Piece::Spline { .. } => Ok(None),
    }
}

fn increasing(d: [f64; 2]) -> Result<[f64; 2]> {
    if d[0] < d[1] { Ok(d) } else { Err("a surface with an empty domain".to_owned()) }
}

pub(crate) fn data_of(id: &[u8; 16], r: &mut Reader, depth: usize, budget: &mut Budget) -> Result<Surface> {
    budget.records(1)?;
    let (major, minor) = r.version()?;
    Ok(if class::NURBS_SURFACE.contains(id) {
        let dim = r.i32()?;
        let rational = r.i32()? != 0;
        let order = [r.i32()?, r.i32()?];
        let count = [r.i32()?, r.i32()?];
        r.skip(8 + 48)?;
        let top = MAX_DEGREE as i32 + 1;
        if dim != 3 || order.iter().any(|o| !(2..=top).contains(o)) || count.iter().zip(&order).any(|(n, o)| n < o) {
            return Err("a spline surface of an unsupported kind".to_owned());
        }
        let (order, count) = (order.map(|x| x as usize), count.map(|x| x as usize));
        let ku = knots(r, order[0], count[0])?;
        let kv = knots(r, order[1], count[1])?;
        let total = count[0].checked_mul(count[1]).ok_or("a spline surface with too many points")?;
        if usize::try_from(r.i32()?) != Ok(total) || total > r.left() / (8 * (3 + usize::from(rational))) {
            return Err("a spline surface with a wrong number of points".to_owned());
        }
        budget.points(total)?;
        let (points, weights) = control_points(r, total, 3, rational)?;
        let made = NurbsSurface::new(order[0] - 1, order[1] - 1, ku, kv, count[0], count[1], points, weights);
        Surface::Nurbs(Box::new(kernel(made)?))
    } else if class::PLANE_SURFACE.contains(id) {
        let [origin, x, y, _] = r.plane()?;
        let unit = |v: Vec3| v.normalized().ok_or_else(|| "a plane without axes".to_owned());
        let domain = [increasing(r.interval()?)?, increasing(r.interval()?)?];
        let extent = if minor >= 1 { [r.interval()?, r.interval()?] } else { domain };
        if extent.iter().any(|e| e[0] == e[1]) {
            return Err("a plane surface of no size".to_owned());
        }
        Surface::Plane { origin, x: unit(x)?, y: unit(y)?, domain, extent }
    } else if class::REV_SURFACE.contains(id) {
        let (from, to) = (r.point()?, r.point()?);
        let angle = increasing(r.interval()?)?;
        let param = if major >= 2 { increasing(r.interval()?)? } else { angle };
        r.skip(48)?;
        let transposed = r.i32()? != 0;
        if r.u8()? == 0 {
            return Err("a surface of revolution without a profile".to_owned());
        }
        let profile = curve::read(r, depth + 1, budget)?;
        if from.distance(to) <= 0.0 || angle[1] - angle[0] > std::f64::consts::TAU + 1.0e-9 {
            return Err("a surface of revolution with no axis or more than a turn".to_owned());
        }
        Surface::Rev { from, to, angle, param, profile: Box::new(profile), transposed }
    } else if class::SUM_SURFACE.contains(id) {
        let base = r.point()?;
        r.skip(48)?;
        let a = curve::read(r, depth + 1, budget)?;
        let c = curve::read(r, depth + 1, budget)?;
        Surface::Sum { base, a: Box::new(a), c: Box::new(c) }
    } else {
        return Err("a surface of an unknown kind".to_owned());
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall whose profile has a short span under a long sweep must be a kind the kernel can mesh.
    #[test]
    fn a_swept_spline_stays_a_nurbs_surface() {
        let knots = vec![0.0, 0.0, 0.0, 84.0, 84.0, 85.0, 85.0, 85.0];
        let points = [[0.0, 0.0], [42.0, 0.0], [84.0, 0.0], [84.5, 0.0], [85.0, 1.0]].map(|[x, y]| Vec3::new(x, y, 0.0)).to_vec();
        let profile = Piece::Spline { curve: Box::new(NurbsCurve::new(2, knots, points, vec![1.0; 5]).unwrap()), t0: 0.0, t1: 85.0 };
        assert!(extruded(&profile, Vec3::new(0.0, 0.0, 3600.0)).unwrap().is_none());
    }
}
