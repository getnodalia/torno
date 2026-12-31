// SPDX-License-Identifier: MIT OR Apache-2.0
//! Intersection of two analytic surfaces (milestone M2, experimental).
//!
//! [`intersect`] classifies how two surfaces meet and, where the contact is a curve, returns it as
//! a whole [`Curve`] (a full line, circle or ellipse); trimming it to the faces that carry the
//! surfaces is the job of the imprint step. Everything is closed form, so the answer is exact to
//! rounding and the classification (empty, one point, tangent, coincident, transversal) depends
//! only on the [`Tolerance`] given.
//!
//! | pair | result |
//! |---|---|
//! | plane / plane | a line; coincident or empty when parallel |
//! | plane / sphere | a circle, a tangent point, or empty |
//! | plane / cylinder | a circle (plane normal to the axis), an ellipse, two lines or one tangent line (plane parallel to the axis), or empty |
//! | plane / cone | a circle, an ellipse, one or two lines through the apex, the apex alone, or empty; a parabola or hyperbola is refused as unsupported |
//! | sphere / sphere | a circle, a tangent point, coincident (same sphere) or empty |
//! | sphere / cylinder | circles, when the sphere's centre lies on the axis; else one or two space curves ([`Quartic`]), a tangent point, or empty |
//! | sphere / cone | circles, when the sphere's centre lies on the axis |
//! | cylinder / cylinder | lines, when the axes are parallel; coincident when the same cylinder; two ellipses, when equal ones cross; else one or two space curves, a tangent point, or empty |
//! | cylinder / cone | circles, when the axes coincide |
//! | plane / extruded spline | the spline moved onto the plane ([`crate::curve::Curve::Nurbs`]), or lines when the plane runs along the extrusion |
//! | cylinder / extruded spline | lines, when they run along one direction |
//! | extruded spline / extruded spline | empty, when they run along one direction and the splines are proved to be apart |
//!
//! Two cylinders, or a cylinder and a sphere, that touch from inside at one point and cross elsewhere meet in a curve that
//! crosses itself there, which is refused. So is everything else (a torus, a NURBS surface, or a pair whose contact is another space curve):
//!  [`BrepError::Unsupported`](crate::BrepError::Unsupported): a clear error, never a
//! wrong curve.

use crate::crossing;
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec3};
use crate::quartic::{Axes, Extent, Quartic};
use crate::surface::{Cone, Cylinder, Plane, Sphere, Surface};
use crate::swept::Extrusion;
use crate::tol::Tolerance;

/// Cylinders whose axes are closer to parallel than this (radians) but not parallel are refused: they would meet in a curve
/// thousands of times longer than their radius.
const MIN_SKEW: f64 = 1.0e-4;

/// One curve along which two surfaces meet.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    /// The whole curve (a full circle, ellipse or space curve, an infinite line).
    pub curve: Curve,
    /// `true` when the surfaces touch along it instead of crossing (equal normals up to sign).
    pub tangent: bool,
}

/// How two surfaces meet.
#[derive(Debug, Clone, PartialEq)]
pub enum SurfaceIntersection {
    /// They do not meet.
    Empty,
    /// They touch at exactly one point.
    Point(Point3),
    /// They are the same surface (within the tolerance), so every point is shared.
    Coincident,
    /// They meet along these curves, in no particular order.
    Branches(Vec<Branch>),
}

/// Intersect two surfaces.
///
/// The order of the arguments does not change the result. Frames and sizes of hand-built surfaces
/// are validated first; a NURBS surface, a torus and the pairs the table in the
/// [module documentation](self) does not list are refused as unsupported.
pub fn intersect(a: &Surface, b: &Surface, tol: &Tolerance) -> Result<SurfaceIntersection> {
    check_tolerance(tol)?;
    check_surface(a)?;
    check_surface(b)?;
    let out = match (a, b) {
        (Surface::Plane(p), Surface::Plane(q)) => plane_plane(p, q, tol),
        (Surface::Plane(p), Surface::Sphere(s)) | (Surface::Sphere(s), Surface::Plane(p)) => plane_sphere(p, s, tol),
        (Surface::Plane(p), Surface::Cylinder(c)) | (Surface::Cylinder(c), Surface::Plane(p)) => plane_cylinder(p, c, tol),
        (Surface::Plane(p), Surface::Cone(c)) | (Surface::Cone(c), Surface::Plane(p)) => plane_cone(p, c, tol),
        (Surface::Sphere(s), Surface::Sphere(t)) => sphere_sphere(s, t, tol),
        (Surface::Sphere(s), Surface::Cylinder(c)) | (Surface::Cylinder(c), Surface::Sphere(s)) => sphere_cylinder(s, c, tol),
        (Surface::Sphere(s), Surface::Cone(c)) | (Surface::Cone(c), Surface::Sphere(s)) => sphere_cone(s, c, tol),
        (Surface::Cylinder(c), Surface::Cylinder(d)) => cylinder_cylinder(c, d, tol),
        (Surface::Cylinder(c), Surface::Cone(k)) | (Surface::Cone(k), Surface::Cylinder(c)) => cylinder_cone(c, k, tol),
        (Surface::Plane(p), Surface::Extrusion(e)) | (Surface::Extrusion(e), Surface::Plane(p)) => plane_extrusion(p, e, tol),
        (c @ Surface::Cylinder(k), Surface::Extrusion(e)) | (Surface::Extrusion(e), c @ Surface::Cylinder(k))
            if k.frame.z.cross(e.frame.z).norm() <= tol.angular =>
        {
            rulings(e, c, tol)
        }
        (Surface::Extrusion(e), Surface::Extrusion(f)) if crossing::apart(e, f, tol.linear)? => Ok(SurfaceIntersection::Empty),
        _ => Err(BrepError::unsupported(format!("intersection of a {} with a {}", kind(a), kind(b)))),
    }?;
    check_result(&out)?;
    Ok(out)
}

fn kind(s: &Surface) -> &'static str {
    match s {
        Surface::Plane(_) => "plane",
        Surface::Cylinder(_) => "cylinder",
        Surface::Cone(_) => "cone",
        Surface::Sphere(_) => "sphere",
        Surface::Torus(_) => "torus",
        Surface::Helicoid(_) => "helicoid",
        Surface::Extrusion(_) => "extruded spline",
        Surface::Revolution(_) => "revolved spline",
        Surface::Ruled(_) => "ruled surface",
        Surface::Nurbs(_) => "NURBS surface",
    }
}

fn check_tolerance(tol: &Tolerance) -> Result<()> {
    Tolerance::new(tol.linear, tol.angular).map(|_| ())
}

fn check_surface(s: &Surface) -> Result<()> {
    if let Some(f) = s.frame() {
        f.validate()?;
    }
    let size = |x: f64, what: &str| {
        if x.is_finite() && x > 0.0 && x <= crate::curve::MAX_SIZE {
            Ok(())
        } else {
            Err(BrepError::OutOfRange(format!("{what} {x} must be finite and within (0, {:e}]", crate::curve::MAX_SIZE)))
        }
    };
    match s {
        Surface::Cylinder(c) => size(c.radius, "cylinder radius"),
        Surface::Sphere(c) => size(c.radius, "sphere radius"),
        Surface::Cone(c) => {
            if c.half_angle.is_finite() && (1e-6..=std::f64::consts::FRAC_PI_2 - 1e-6).contains(&c.half_angle) {
                Ok(())
            } else {
                Err(BrepError::OutOfRange(format!("cone half angle {} must lie within [1e-6, π/2 − 1e-6]", c.half_angle)))
            }
        }
        _ => Ok(()),
    }
}

/// The curves a result carries must be finite, whatever the inputs were.
fn check_result(out: &SurfaceIntersection) -> Result<()> {
    let finite = match out {
        SurfaceIntersection::Point(p) => p.is_finite(),
        SurfaceIntersection::Branches(bs) => bs.iter().all(|b| match &b.curve {
            Curve::Line(l) => l.origin.is_finite() && l.direction.is_finite(),
            Curve::Circle(c) => c.frame.origin.is_finite() && c.radius.is_finite(),
            Curve::Ellipse(e) => e.frame.origin.is_finite() && e.major.is_finite() && e.minor.is_finite(),
            // Checked when it was made.
            Curve::Quartic(_) | Curve::Spiral(_) | Curve::Nurbs(_) => true,
        }),
        _ => true,
    };
    if finite { Ok(()) } else { Err(BrepError::non_finite("intersection curve (the surfaces are too large or too nearly degenerate)")) }
}

fn branches(items: Vec<Branch>) -> SurfaceIntersection {
    if items.is_empty() { SurfaceIntersection::Empty } else { SurfaceIntersection::Branches(items) }
}

pub(crate) fn circle(center: Point3, normal: Vec3, x_hint: Vec3, radius: f64, tangent: bool) -> Result<Branch> {
    let frame = Frame::new(center, normal, Some(x_hint)).or_else(|_| Frame::new(center, normal, None))?;
    Ok(Branch { curve: Curve::Circle(Circle::new(frame, radius)?), tangent })
}

fn line(origin: Point3, direction: Vec3, tangent: bool) -> Result<Branch> {
    Ok(Branch { curve: Curve::Line(Line::new(origin, direction)?), tangent })
}

/// `x` with its component along the unit vector `n` removed.
fn reject(x: Vec3, n: Vec3) -> Vec3 {
    x - n * x.dot(n)
}

fn plane_plane(p: &Plane, q: &Plane, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let (n1, n2) = (p.frame.z, q.frame.z);
    let cross = n1.cross(n2);
    let sin = cross.norm();
    if sin <= tol.angular {
        let d = (q.frame.origin - p.frame.origin).dot(n1);
        return Ok(if d.abs() <= tol.linear { SurfaceIntersection::Coincident } else { SurfaceIntersection::Empty });
    }
    let (h1, h2) = (n1.dot(p.frame.origin), n2.dot(q.frame.origin));
    let c = n1.dot(n2);
    let denom = cross.norm_sq();
    let point = (n1 * (h1 - h2 * c) + n2 * (h2 - h1 * c)) / denom;
    Ok(SurfaceIntersection::Branches(vec![line(point, cross / sin, false)?]))
}

fn plane_sphere(p: &Plane, s: &Sphere, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let n = p.frame.z;
    let d = (s.frame.origin - p.frame.origin).dot(n);
    let foot = s.frame.origin - n * d;
    let a = d.abs();
    if a > s.radius + tol.linear {
        return Ok(SurfaceIntersection::Empty);
    }
    if (a - s.radius).abs() <= tol.linear {
        return Ok(SurfaceIntersection::Point(foot));
    }
    let rho = ((s.radius - a) * (s.radius + a)).sqrt();
    Ok(SurfaceIntersection::Branches(vec![circle(foot, n, p.frame.x, rho, false)?]))
}

fn plane_cylinder(p: &Plane, c: &Cylinder, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let (n, z) = (p.frame.z, c.frame.z);
    let q = c.frame.origin;
    let cos = n.dot(z);
    if n.cross(z).norm() <= tol.angular {
        // The plane is normal to the axis: a circle of the cylinder's radius.
        let t = (p.frame.origin - q).dot(n) / cos;
        return Ok(SurfaceIntersection::Branches(vec![circle(q + z * t, n, c.frame.x, c.radius, false)?]));
    }
    if cos.abs() <= tol.angular {
        // The plane is parallel to the axis: lines along the axis, `d` from it.
        let d = (q - p.frame.origin).dot(n);
        let a = d.abs();
        if a > c.radius + tol.linear {
            return Ok(SurfaceIntersection::Empty);
        }
        let foot = q - n * d;
        if (a - c.radius).abs() <= tol.linear {
            return Ok(SurfaceIntersection::Branches(vec![line(foot, z, true)?]));
        }
        let half = ((c.radius - a) * (c.radius + a)).sqrt();
        let w = n.cross(z).normalized().ok_or_else(|| BrepError::degenerate("plane normal parallel to the cylinder axis"))?;
        return Ok(SurfaceIntersection::Branches(vec![line(foot + w * half, z, false)?, line(foot - w * half, z, false)?]));
    }
    // An inclined plane: an ellipse with the radius as its minor semi-axis.
    let t = (p.frame.origin - q).dot(n) / cos;
    let center = q + z * t;
    let major_dir = reject(z, n).normalized().ok_or_else(|| BrepError::degenerate("plane normal parallel to the cylinder axis"))?;
    let frame = Frame::new(center, n, Some(major_dir))?;
    Ok(SurfaceIntersection::Branches(vec![Branch { curve: Curve::Ellipse(Ellipse::new(frame, c.radius / cos.abs(), c.radius)?), tangent: false }]))
}

fn plane_extrusion(p: &Plane, e: &Extrusion, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let cos = p.frame.z.dot(e.frame.z).abs();
    if cos <= tol.angular {
        return rulings(e, &Surface::Plane(*p), tol);
    }
    if cos < MIN_SKEW {
        return Err(BrepError::unsupported("a plane at next to no angle to the direction of an extruded spline"));
    }
    let curve = Curve::Nurbs(crossing::section(e, p.frame.origin, p.frame.z)?);
    Ok(SurfaceIntersection::Branches(vec![Branch { curve, tangent: false }]))
}

/// The lines in which an extruded spline meets a surface that runs along the same direction.
fn rulings(e: &Extrusion, other: &Surface, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let base = e.section()?;
    match crossing::meets(&base, base.domain(), other, tol.linear, true)? {
        Some(crossing::Meets::At(places)) => {
            Ok(branches(places.into_iter().map(|(t, tangent)| line(base.point(t), e.frame.z, tangent)).collect::<Result<_>>()?))
        }
        Some(crossing::Meets::Along) => Err(BrepError::unsupported("a spline that is a straight line or an arc of a surface it meets")),
        None => Err(BrepError::unsupported("lines common to an extruded spline and another surface")),
    }
}

fn plane_cone(p: &Plane, k: &Cone, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let (n, z) = (p.frame.z, k.frame.z);
    let apex = k.frame.origin;
    let t = k.tan();
    let (sin_a, cos_a) = k.half_angle.sin_cos();
    let h = (apex - p.frame.origin).dot(n);
    let c = n.dot(z);
    let sg = n.cross(z).norm();

    if sg <= tol.angular {
        // Normal to the axis: a circle about the axis at axial distance `v`, or just the apex.
        let v = -h / c;
        if (v * t).abs() <= tol.linear {
            return Ok(SurfaceIntersection::Point(apex));
        }
        return Ok(SurfaceIntersection::Branches(vec![circle(apex + z * v, n, k.frame.x, v.abs() * t, false)?]));
    }

    if h.abs() <= tol.linear {
        // The plane passes through the apex: lines through it, or the apex alone.
        let a_dir = reject(z, n).normalized().ok_or_else(|| BrepError::degenerate("plane normal parallel to the cone axis"))?;
        let b_dir = n.cross(a_dir);
        // A generatrix `d = cos φ·a + sin φ·b` needs `d·z = ± cos α`, and `a·z = sg`, `b·z = 0`.
        let delta = sg * sg - cos_a * cos_a;
        if delta < -tol.angular {
            return Ok(SurfaceIntersection::Point(apex));
        }
        if delta <= tol.angular {
            return Ok(SurfaceIntersection::Branches(vec![line(apex, a_dir, true)?]));
        }
        let cos_phi = cos_a / sg;
        let sin_phi = (1.0 - cos_phi * cos_phi).max(0.0).sqrt();
        let d1 = a_dir * cos_phi + b_dir * sin_phi;
        let d2 = a_dir * cos_phi - b_dir * sin_phi;
        return Ok(SurfaceIntersection::Branches(vec![line(apex, d1, false)?, line(apex, d2, false)?]));
    }

    // Off the apex: an ellipse when the plane is steeper to the axis than the generatrices.
    let a_coef = 1.0 - (1.0 + t * t) * sg * sg;
    if c.abs() <= sin_a + tol.angular {
        let what = if (c.abs() - sin_a).abs() <= tol.angular { "parabola" } else { "hyperbola" };
        return Err(BrepError::unsupported(format!("a plane cutting a cone in a {what}")));
    }
    let v0 = -h / c;
    let d = reject(z, n).normalized().ok_or_else(|| BrepError::degenerate("plane normal parallel to the cone axis"))?;
    let y = n.cross(d);
    let axis_point = apex + z * v0;
    // The plane's section by the half-plane through the axis: roots of a quadratic in the
    // distance `s` along `d` from the axis point.
    let s_mid = v0 * sg * t * t / a_coef;
    let major = (v0 * t * c).abs() / a_coef;
    let center = axis_point + d * s_mid;
    let q = center - apex;
    let kk = 1.0 + t * t;
    let w2 = kk * q.dot(z) * q.dot(z) - q.norm_sq();
    let minor = w2.max(0.0).sqrt();
    if major <= tol.linear || minor <= tol.linear {
        return Err(BrepError::degenerate("plane cuts the cone in a section too small to represent"));
    }
    let frame = Frame::from_xy(center, d, y)?;
    // The major semi-axis is the larger of the two by construction; keep the ellipse's own order.
    let (maj, min, frame) = if major >= minor { (major, minor, frame) } else { (minor, major, Frame::from_xy(center, y, -d)?) };
    Ok(SurfaceIntersection::Branches(vec![Branch { curve: Curve::Ellipse(Ellipse::new(frame, maj, min)?), tangent: false }]))
}

fn sphere_sphere(s: &Sphere, t: &Sphere, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let delta = t.frame.origin - s.frame.origin;
    let dist = delta.norm();
    let (r1, r2) = (s.radius, t.radius);
    if dist <= tol.linear {
        return Ok(if (r1 - r2).abs() <= tol.linear { SurfaceIntersection::Coincident } else { SurfaceIntersection::Empty });
    }
    let dir = delta / dist;
    if dist > r1 + r2 + tol.linear || dist < (r1 - r2).abs() - tol.linear {
        return Ok(SurfaceIntersection::Empty);
    }
    if (dist - (r1 + r2)).abs() <= tol.linear {
        return Ok(SurfaceIntersection::Point(s.frame.origin + dir * r1));
    }
    if (dist - (r1 - r2).abs()).abs() <= tol.linear {
        let along = if r1 > r2 { r1 } else { -r1 };
        return Ok(SurfaceIntersection::Point(s.frame.origin + dir * along));
    }
    let a = (dist * dist + r1 * r1 - r2 * r2) / (2.0 * dist);
    let rho = ((r1 - a) * (r1 + a)).max(0.0).sqrt();
    Ok(SurfaceIntersection::Branches(vec![circle(s.frame.origin + dir * a, dir, s.frame.x, rho, false)?]))
}

/// The distance of `p` from the line through `origin` along the unit vector `axis`.
fn off_axis(p: Point3, origin: Point3, axis: Vec3) -> f64 {
    reject(p - origin, axis).norm()
}

fn sphere_cylinder(s: &Sphere, c: &Cylinder, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let z = c.frame.z;
    if off_axis(s.frame.origin, c.frame.origin, z) > tol.linear {
        return sphere_beside_axis(s, c, tol);
    }
    let (r, big) = (c.radius, s.radius);
    if big < r - tol.linear {
        return Ok(SurfaceIntersection::Empty);
    }
    let centre = s.frame.origin;
    if (big - r).abs() <= tol.linear {
        return Ok(SurfaceIntersection::Branches(vec![circle(centre, z, c.frame.x, r, true)?]));
    }
    let h = ((big - r) * (big + r)).sqrt();
    Ok(SurfaceIntersection::Branches(vec![circle(centre + z * h, z, c.frame.x, r, false)?, circle(centre - z * h, z, c.frame.x, r, false)?]))
}

/// A sphere and a cylinder whose axis misses the sphere's centre.
///
/// Seen along the axis, with `x` towards the centre at a distance `e` from it, the square of the height of a point of the
/// cylinder over the centre is `R² − (x − e)² − (r² − x²)`, which is linear in `x`.
fn sphere_beside_axis(s: &Sphere, c: &Cylinder, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let (z, r, big) = (c.frame.z, c.radius, s.radius);
    let offset = reject(s.frame.origin - c.frame.origin, z);
    let e = offset.norm();
    let n = offset.normalized().ok_or_else(|| BrepError::degenerate("a sphere on the axis of a cylinder"))?;
    let origin = s.frame.origin - offset;
    // How far the sphere's surface passes the near wall of the cylinder, and the far one.
    let (near, far) = (big - (e - r).abs(), big - (e + r));
    if near < -tol.linear {
        return Ok(SurfaceIntersection::Empty);
    }
    if near <= tol.linear {
        return Ok(SurfaceIntersection::Point(origin + n * r));
    }
    if far.abs() <= tol.linear {
        return Err(BrepError::unsupported("a sphere and a cylinder that touch at one point and cross elsewhere"));
    }
    let axes = Axes { origin, n, u: z.cross(n), v: z };
    let wall = Extent { gain: 1.0, lo: -r, hi: Some(r) };
    let ball = Extent { gain: 2.0 * e, lo: ((r - big) * (r + big) + e * e) / (2.0 * e), hi: None };
    if far > 0.0 {
        return rings(axes, wall, ball);
    }
    // The bite begins where the sphere does.
    let axes = Axes { u: axes.v, v: axes.u, ..axes };
    Ok(SurfaceIntersection::Branches(vec![space(Quartic::bite(axes, ball, wall)?)]))
}

fn space(q: Quartic) -> Branch {
    Branch { curve: Curve::Quartic(Box::new(q)), tangent: false }
}

/// Both curves along which a surface goes right through another; see [`Quartic::ring`].
fn rings(axes: Axes, inner: Extent, outer: Extent) -> Result<SurfaceIntersection> {
    Ok(SurfaceIntersection::Branches(vec![space(Quartic::ring(axes, inner, outer, 1.0)?), space(Quartic::ring(axes, inner, outer, -1.0)?)]))
}

fn sphere_cone(s: &Sphere, k: &Cone, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let z = k.frame.z;
    let apex = k.frame.origin;
    if off_axis(s.frame.origin, apex, z) > tol.linear {
        return Err(BrepError::unsupported("a sphere meeting a cone off the sphere's centre line is a space curve of degree four"));
    }
    let t = k.tan();
    let kk = 1.0 + t * t;
    let vc = (s.frame.origin - apex).dot(z);
    let big = s.radius;
    // Circles at axial coordinate `v` (from the apex) satisfy `kk·v² − 2·vc·v + vc² − R² = 0`.
    let disc = kk * big * big - t * t * vc * vc;
    // The discriminant has the units of length squared; compare its root with the tolerance.
    let root_scale = big.max(vc.abs()).max(1.0);
    if disc < -tol.linear * root_scale {
        return Ok(SurfaceIntersection::Empty);
    }
    let tangent = disc.abs() <= tol.linear * root_scale;
    let sq = if tangent { 0.0 } else { disc.sqrt() };
    let roots: Vec<f64> = if tangent { vec![vc / kk] } else { vec![(vc + sq) / kk, (vc - sq) / kk] };
    let mut out = Vec::new();
    let mut at_apex = false;
    for v in roots {
        let radius = v.abs() * t;
        if radius <= tol.linear {
            at_apex = true;
            continue;
        }
        out.push(circle(apex + z * v, z, k.frame.x, radius, tangent)?);
    }
    if out.is_empty() && at_apex {
        return Ok(SurfaceIntersection::Point(apex));
    }
    Ok(branches(out))
}

fn cylinder_cylinder(c: &Cylinder, d: &Cylinder, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let (z1, z2) = (c.frame.z, d.frame.z);
    if !tol.parallel(z1, z2, true) {
        return skew_cylinders(c, d, tol);
    }
    let delta = reject(d.frame.origin - c.frame.origin, z1);
    let dist = delta.norm();
    let (r1, r2) = (c.radius, d.radius);
    if dist <= tol.linear {
        return Ok(if (r1 - r2).abs() <= tol.linear { SurfaceIntersection::Coincident } else { SurfaceIntersection::Empty });
    }
    if dist > r1 + r2 + tol.linear || dist < (r1 - r2).abs() - tol.linear {
        return Ok(SurfaceIntersection::Empty);
    }
    let e = delta / dist;
    let w = z1.cross(e);
    if (dist - (r1 + r2)).abs() <= tol.linear {
        return Ok(SurfaceIntersection::Branches(vec![line(c.frame.origin + e * r1, z1, true)?]));
    }
    if (dist - (r1 - r2).abs()).abs() <= tol.linear {
        let along = if r1 > r2 { r1 } else { -r1 };
        return Ok(SurfaceIntersection::Branches(vec![line(c.frame.origin + e * along, z1, true)?]));
    }
    let a = (dist * dist + r1 * r1 - r2 * r2) / (2.0 * dist);
    let h = ((r1 - a) * (r1 + a)).max(0.0).sqrt();
    let foot = c.frame.origin + e * a;
    Ok(SurfaceIntersection::Branches(vec![line(foot + w * h, z1, false)?, line(foot - w * h, z1, false)?]))
}

/// The foot, on the first of two axes, of their common normal `n`, and how far both cylinders reach along that from there. `sin` is the
/// sine of the angle between the axes.
fn reaches(c: &Cylinder, d: &Cylinder, n: Vec3, sin: f64) -> (Point3, (f64, f64), (f64, f64)) {
    let between = d.frame.origin - c.frame.origin;
    let origin = c.frame.origin + c.frame.z * (between.cross(d.frame.z).dot(n) / sin);
    let away = between.dot(n);
    (origin, (-c.radius, c.radius), (away - d.radius, away + d.radius))
}

/// Where two cylinders that touch from inside at one point, and are not equal, touch, and the curve that they meet in, which crosses
/// itself there. [`intersect`] refuses such a pair, because a curve like that needs a caller that knows of the crossing.
pub(crate) fn touching_inside(a: &Surface, b: &Surface, tol: &Tolerance) -> Result<Option<(Point3, Curve)>> {
    let (Surface::Cylinder(c), Surface::Cylinder(d)) = (a, b) else { return Ok(None) };
    let (z1, z2) = (c.frame.z, d.frame.z);
    let cross = z1.cross(z2);
    let sin = cross.norm();
    if sin < MIN_SKEW || c.radius == d.radius {
        return Ok(None);
    }
    // Seen from the side where they touch, along the normal from there.
    let up = cross / sin;
    let (origin, one, two) = reaches(c, d, up, sin);
    let turned = |(lo, hi): (f64, f64)| (-hi, -lo);
    let (n, one, two) = match [(one.0 - two.0).abs() <= tol.linear, (one.1 - two.1).abs() <= tol.linear] {
        [true, false] => (up, one, two),
        [false, true] => (-up, turned(one), turned(two)),
        _ => return Ok(None),
    };
    // As in `skew_cylinders`; turning the normal turns the sign of a root, and both signs are on the curve.
    let (u, v) = (z2 / sin, -z1 / sin);
    let extent = |(lo, hi): (f64, f64)| Extent { gain: 1.0, lo, hi: Some(hi) };
    let curve = if one.1 > two.1 {
        Quartic::eight(Axes { origin, n, u, v }, extent(one), extent(two))?
    } else {
        Quartic::eight(Axes { origin, n, u: v, v: u }, extent(two), extent(one))?
    };
    Ok(Some((curve.point(0.5 * std::f64::consts::PI), Curve::Quartic(Box::new(curve)))))
}

/// Two cylinders whose axes are not parallel.
///
/// Along the common normal `n` of the axes each cylinder reaches from its axis less its radius to its axis plus its
/// radius. How the two reaches lie to each other says how the cylinders meet.
fn skew_cylinders(c: &Cylinder, d: &Cylinder, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let (z1, z2) = (c.frame.z, d.frame.z);
    let cross = z1.cross(z2);
    let sin = cross.norm();
    if sin < MIN_SKEW {
        return Err(BrepError::unsupported(format!("two cylinders with axes at an angle below {MIN_SKEW:e} rad that are not parallel")));
    }
    let n = cross / sin;
    let (origin, one, two) = reaches(c, d, n, sin);
    let (lo, hi) = (one.0.max(two.0), one.1.min(two.1));
    if hi < lo - tol.linear {
        return Ok(SurfaceIntersection::Empty);
    }
    if hi <= lo + tol.linear {
        return Ok(SurfaceIntersection::Point(origin + n * (0.5 * (lo + hi))));
    }
    let level = [(one.0 - two.0).abs() <= tol.linear, (one.1 - two.1).abs() <= tol.linear];
    if level == [true, true] {
        // Equal cylinders with axes that cross: an ellipse in each of the planes halfway between the axes.
        let (centre, r) = (origin + n * (0.5 * (lo + hi)), 0.5 * (hi - lo));
        let ellipse = |along: Vec3| {
            // Half the long axis is the radius over the sine of the angle to either cylinder's axis.
            let along = along.normalized().ok_or_else(|| BrepError::degenerate("cylinders with parallel axes"))?;
            let major = r / along.cross(z1).norm();
            Ok(Branch { curve: Curve::Ellipse(Ellipse::new(Frame::from_xy(centre, along, n)?, major, r)?), tangent: false })
        };
        return Ok(SurfaceIntersection::Branches(vec![ellipse(z1 + z2)?, ellipse(z1 - z2)?]));
    }
    if level != [false, false] {
        return Err(BrepError::unsupported("two cylinders that touch at one point and cross elsewhere"));
    }
    // A point at `y1` beside the first axis and `y2` beside the second is `y1·z2 − y2·z1` over the sine.
    let axes = Axes { origin, n, u: z2 / sin, v: -z1 / sin };
    let swapped = Axes { u: axes.v, v: axes.u, ..axes };
    let extent = |(lo, hi): (f64, f64)| Extent { gain: 1.0, lo, hi: Some(hi) };
    let (first, second) = (extent(one), extent(two));
    match (one.0 > two.0, one.1 < two.1) {
        (true, true) => rings(axes, first, second),
        (false, false) => rings(swapped, second, first),
        (true, false) => Ok(SurfaceIntersection::Branches(vec![space(Quartic::bite(axes, first, second)?)])),
        (false, true) => Ok(SurfaceIntersection::Branches(vec![space(Quartic::bite(swapped, second, first)?)])),
    }
}

fn cylinder_cone(c: &Cylinder, k: &Cone, tol: &Tolerance) -> Result<SurfaceIntersection> {
    let z = k.frame.z;
    if !tol.parallel(c.frame.z, z, true) || off_axis(c.frame.origin, k.frame.origin, z) > tol.linear {
        return Err(BrepError::unsupported("a cylinder and a cone with different axes"));
    }
    // The cone's radius at axial coordinate `v` is `|v|·tan α`; it equals the cylinder's at `±r / tan α`.
    let v = c.radius / k.tan();
    let apex = k.frame.origin;
    Ok(SurfaceIntersection::Branches(vec![
        circle(apex + z * v, z, k.frame.x, c.radius, false)?,
        circle(apex - z * v, z, k.frame.x, c.radius, false)?,
    ]))
}
