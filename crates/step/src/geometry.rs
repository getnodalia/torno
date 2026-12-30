// SPDX-License-Identifier: MIT OR Apache-2.0
//! Points, directions, placements, curves and surfaces of ISO 10303-42 as those of `nodalia-brep`, in millimetres.

use crate::model::{Chain, MAX_CHAIN, Model, Res, attributes, count, is, kind, list, number, record, reference};
use crate::part21::{Instance, Value};
use crate::recognise;
use crate::units::Units;
use nodalia_brep::curve::{Circle, Curve, Ellipse, Line};
use nodalia_brep::nurbs::{NurbsCurve, NurbsSurface};
use nodalia_brep::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};
use nodalia_brep::{Frame, Point3, Vec3};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Most knots a spline may have after its multiplicities are written out.
const MAX_KNOTS: usize = 1 << 20;
/// How many times the least weight of a spline its greatest may be.
const MAX_WEIGHTS: f64 = 1.0e6;
/// The furthest coordinate (mm): beyond it a double no longer tells micrometres apart.
const FURTHEST: f64 = 1.0e9;

/// Reads geometry of one representation.
pub struct Geometry<'a, 'b> {
    pub model: &'b Model<'a>,
    pub units: Units,
    /// How far (mm) a spline may be from the simple shape it is taken for.
    pub fit: f64,
}

/// A curve with the interval an edge covers, for the kinds that only exist cut to it.
pub enum EdgeCurve {
    /// The whole curve; where an edge starts and ends is up to its vertices.
    Whole(Curve),
    /// The part between the two points given, over the whole domain of the curve.
    Cut(NurbsCurve),
}

/// A surface, and whether its natural normal is the opposite of the one it has in the file.
pub struct Oriented {
    pub surface: Surface,
    pub flipped: bool,
}

fn plain(surface: Surface) -> Oriented {
    Oriented { surface, flipped: false }
}

const PLACED: Chain = &[("REPRESENTATION_ITEM", 1), ("PLACEMENT", 1), ("AXIS2_PLACEMENT_3D", 2)];
const SPLINE_CURVE: Chain = &[("REPRESENTATION_ITEM", 1), ("B_SPLINE_CURVE", 5), ("B_SPLINE_CURVE_WITH_KNOTS", 3)];
const SPLINE_SURFACE: Chain = &[("REPRESENTATION_ITEM", 1), ("B_SPLINE_SURFACE", 7), ("B_SPLINE_SURFACE_WITH_KNOTS", 5)];

fn brep<T>(r: nodalia_brep::Result<T>) -> Res<T> {
    r.map_err(|e| e.to_string())
}

/// The part of a parabola or a hyperbola between two of its points, exact: both are found by their distance from the axis.
fn conic_part(frame: &Frame, from: Point3, to: Point3, hyperbola: Option<(f64, f64)>, focal: f64) -> Res<NurbsCurve> {
    let (pa, pb) = (frame.to_local(from), frame.to_local(to));
    let world = |x: f64, y: f64| frame.to_world(Vec3::new(x, y, 0.0));
    let (points, middle) = match hyperbola {
        None => {
            // P(t) = F(t², 2t): two points and where their tangents meet.
            let (s, t) = (pa.y / (2.0 * focal), pb.y / (2.0 * focal));
            let at = |t: f64| world(focal * t * t, 2.0 * focal * t);
            (vec![at(s), world(focal * s * t, focal * (s + t)), at(t)], 1.0)
        }
        Some((major, minor)) => {
            // P(t) = (a cosh t, b sinh t).
            let (s, t) = ((pa.y / minor).asinh(), (pb.y / minor).asinh());
            let at = |t: f64| world(major * t.cosh(), minor * t.sinh());
            let (m, h) = (0.5 * (s + t), (0.5 * (t - s)).cosh());
            (vec![at(s), world(major * m.cosh() / h, minor * m.sinh() / h), at(t)], h)
        }
    };
    brep(NurbsCurve::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], points, vec![1.0, middle, 1.0]))
}

/// The knots written out, one for every multiplicity.
fn knots(values: Option<&Value>, multiplicities: Option<&Value>, expected: usize) -> Res<Vec<f64>> {
    let (values, multiplicities) = (list(values)?, list(multiplicities)?);
    if values.len() != multiplicities.len() {
        return Err(format!("{} knots with {} multiplicities", values.len(), multiplicities.len()));
    }
    if expected > MAX_KNOTS {
        return Err(format!("a spline with {expected} knots"));
    }
    let mut out = Vec::with_capacity(expected);
    for (k, m) in values.iter().zip(multiplicities) {
        let (k, m) = (number(Some(k))?, count(Some(m))?);
        if m > expected - out.len() {
            return Err(format!("the multiplicities of the knots add up to more than the {expected} a spline of this degree has"));
        }
        out.resize(out.len() + m, k);
    }
    if out.len() != expected {
        return Err(format!("the multiplicities of the knots add up to {}, not to {expected}", out.len()));
    }
    Ok(out)
}

/// The knots of the forms that are defined without writing them: Bézier, uniform and quasi-uniform.
fn implied_knots(i: &Instance, what: &str, degree: usize, points: usize) -> Res<Vec<f64>> {
    let has = |form: &str| is(i, &format!("{form}_{what}"));
    if degree == 0 || points <= degree || points > MAX_KNOTS {
        return Err(format!("a spline of degree {degree} with {points} control points"));
    }
    let total = points + degree + 1;
    if has("UNIFORM") {
        return Ok((0..total).map(|k| k as f64 - degree as f64).collect());
    }
    if has("QUASI_UNIFORM") {
        return Ok((0..total).map(|k| k.clamp(degree, points) as f64 - degree as f64).collect());
    }
    if has("BEZIER") {
        if !(points - 1).is_multiple_of(degree) {
            return Err(format!("{points} control points do not make Bézier pieces of degree {degree}"));
        }
        return Ok((0..total).map(|k| (k.clamp(1, total - 2) - 1).div_euclid(degree) as f64).collect());
    }
    Err("a spline without knots".into())
}

impl Geometry<'_, '_> {
    pub fn point(&self, id: u64) -> Res<Point3> {
        let i = self.model.get(id)?;
        if !is(i, "CARTESIAN_POINT") {
            return Err(format!("#{id} is a {}, not a CARTESIAN_POINT", kind(i)));
        }
        let c = self.triple(i, "CARTESIAN_POINT")?;
        let p = c * self.units.length;
        if [p.x, p.y, p.z].iter().all(|x| x.abs() <= FURTHEST) { Ok(p) } else { Err(format!("the point #{id} is out of reach")) }
    }

    /// The last attribute, a list of up to three numbers.
    fn triple(&self, i: &Instance, name: &str) -> Res<Vec3> {
        let l = list(record(i, name).and_then(<[Value]>::last))?;
        if l.is_empty() || l.len() > 3 {
            return Err(format!("a {name} with {} coordinates", l.len()));
        }
        let at = |k: usize| l.get(k).map_or(Ok(0.0), |v| number(Some(v)));
        Ok(Vec3::new(at(0)?, at(1)?, at(2)?))
    }

    pub fn direction(&self, id: u64) -> Res<Vec3> {
        let i = self.model.get(id)?;
        if !is(i, "DIRECTION") {
            return Err(format!("#{id} is a {}, not a DIRECTION", kind(i)));
        }
        self.triple(i, "DIRECTION")?.normalized().ok_or_else(|| format!("the direction #{id} has no length"))
    }

    /// An `AXIS2_PLACEMENT_3D`; what it leaves out is as the standard says.
    pub fn frame(&self, id: u64) -> Res<Frame> {
        let i = self.model.get(id)?;
        if !is(i, "AXIS2_PLACEMENT_3D") {
            return Err(format!("#{id} is a {}, not an AXIS2_PLACEMENT_3D", kind(i)));
        }
        let a = attributes(i, PLACED);
        let origin = self.point(reference(a.get(1).copied())?)?;
        let optional = |k: usize| match a.get(k) {
            Some(Value::Ref(d)) => self.direction(*d).map(Some),
            _ => Ok(None),
        };
        let z = optional(2)?.unwrap_or(Vec3::Z);
        let x = optional(3)?.unwrap_or(Vec3::X);
        // A reference direction along the axis says nothing.
        Frame::new(origin, z, Some(x)).or_else(|_| Frame::new(origin, z, None)).map_err(|e| e.to_string())
    }

    fn length(&self, v: Option<&Value>) -> Res<f64> {
        Ok(number(v)? * self.units.length)
    }

    fn points(&self, v: Option<&Value>) -> Res<Vec<Point3>> {
        list(v)?.iter().map(|p| self.point(reference(Some(p))?)).collect()
    }

    /// A parabola or hyperbola: its axes, the half axes of the hyperbola and the focal length of the parabola.
    fn open_conic(&self, i: &Instance) -> Res<(Frame, Option<(f64, f64)>, f64)> {
        let conic = attributes(i, &[("REPRESENTATION_ITEM", 1), ("CONIC", 1), ("HYPERBOLA", 2)]);
        let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("CONIC", 1), ("PARABOLA", 1)]);
        let frame = self.frame(reference(a.get(1).copied())?)?;
        let positive = |v: Option<&Value>| self.length(v).and_then(|x| if x > 0.0 { Ok(x) } else { Err(format!("a conic of size {x}")) });
        let (axes, focal) = if is(i, "HYPERBOLA") {
            (Some((positive(conic.get(2).copied())?, positive(conic.get(3).copied())?)), 1.0)
        } else {
            (None, positive(a.get(2).copied())?)
        };
        Ok((frame, axes, focal))
    }

    /// The curve of an edge between two points; `forward` when the edge runs as the curve does.
    pub fn edge_curve(&self, id: u64, from: Point3, to: Point3, forward: bool) -> Res<EdgeCurve> {
        let mut id = id;
        let mut forward = forward;
        for _ in 0..MAX_CHAIN {
            let i = self.model.get(id)?;
            let last = |name: &str| record(i, name).unwrap_or_default();
            if is(i, "PARABOLA") || is(i, "HYPERBOLA") {
                let (frame, axes, focal) = self.open_conic(i)?;
                return conic_part(&frame, from, to, axes, focal).map(EdgeCurve::Cut);
            }
            // (…, curve_3d, associated_geometry, master_representation): the parameter curves are not needed.
            let wrapper = ["SURFACE_CURVE", "SEAM_CURVE", "INTERSECTION_CURVE"].iter().find(|n| is(i, n));
            if let Some(name) = wrapper {
                let a = if i.records.len() == 1 { last(name).get(1) } else { last("SURFACE_CURVE").first() };
                id = reference(a)?;
            } else if is(i, "TRIMMED_CURVE") {
                // (name, basis, trim_1, trim_2, sense, master): the vertices of the edge trim it again.
                let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("TRIMMED_CURVE", 5)]);
                id = reference(a.get(1).copied())?;
                forward = forward == logical_sense(a.get(4).copied());
            } else {
                let curve = self.curve(id)?;
                return Ok(EdgeCurve::Whole(if forward { curve } else { reversed(curve)? }));
            }
        }
        Err("curves that refer to each other without an end".into())
    }

    /// A line, circle, ellipse, polyline or spline.
    pub fn curve(&self, id: u64) -> Res<Curve> {
        let i = self.model.get(id)?;
        if is(i, "LINE") {
            let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("LINE", 2)]);
            let (origin, along) = (self.point(reference(a.get(1).copied())?)?, self.vector(reference(a.get(2).copied())?)?);
            return brep(Line::new(origin, along)).map(Curve::Line);
        }
        if is(i, "CIRCLE") {
            let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("CONIC", 1), ("CIRCLE", 1)]);
            let frame = self.frame(reference(a.get(1).copied())?)?;
            return brep(Circle::new(frame, self.length(a.get(2).copied())?)).map(Curve::Circle);
        }
        if is(i, "ELLIPSE") {
            let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("CONIC", 1), ("ELLIPSE", 2)]);
            let frame = self.frame(reference(a.get(1).copied())?)?;
            return brep(Ellipse::new(frame, self.length(a.get(2).copied())?, self.length(a.get(3).copied())?)).map(Curve::Ellipse);
        }
        if is(i, "POLYLINE") {
            let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("POLYLINE", 1)]);
            let mut points = self.points(a.get(1).copied())?;
            points.dedup();
            if let [a, b] = points[..] {
                return brep(Line::through(a, b)).map(|(l, _)| Curve::Line(l));
            }
            return brep(NurbsCurve::clamped_uniform(1, points)).map(Curve::Nurbs);
        }
        if ["B_SPLINE_CURVE", "B_SPLINE_CURVE_WITH_KNOTS", "BEZIER_CURVE", "UNIFORM_CURVE", "QUASI_UNIFORM_CURVE"].iter().any(|n| is(i, n)) {
            return self.spline_curve(i).map(Curve::Nurbs);
        }
        Err(format!("#{id} is a {}, a curve that is not read", kind(i)))
    }

    /// A `VECTOR`: a direction and how far (mm).
    fn vector(&self, id: u64) -> Res<Vec3> {
        let i = self.model.get(id)?;
        if !is(i, "VECTOR") {
            return Err(format!("#{id} is a {}, not a VECTOR", kind(i)));
        }
        let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("VECTOR", 2)]);
        // Its size only stretches the parametrisation, which nothing here depends on; its sign turns it round.
        let size = number(a.get(2).copied()).unwrap_or(1.0);
        Ok(self.direction(reference(a.get(1).copied())?)? * if size < 0.0 { -1.0 } else { 1.0 })
    }

    fn weights(&self, i: &Instance, name: &str, n: usize) -> Res<Vec<f64>> {
        let Some(a) = record(i, name) else { return Ok(vec![1.0; n]) };
        let mut out = Vec::with_capacity(n);
        for v in list(a.last())? {
            match v {
                Value::List(row) => {
                    for w in row {
                        out.push(number(Some(w))?);
                    }
                }
                _ => out.push(number(Some(v))?),
            }
        }
        if out.len() != n {
            return Err(format!("{} weights for {n} control points", out.len()));
        }
        let (low, high) = out.iter().fold((f64::INFINITY, 0.0f64), |(a, b), w| (a.min(*w), b.max(*w)));
        if low * MAX_WEIGHTS < high {
            return Err(format!("weights from {low} to {high}: a spline as uneven as that cannot be worked with"));
        }
        Ok(out)
    }

    fn spline_curve(&self, i: &Instance) -> Res<NurbsCurve> {
        // name; degree, points, form, closed, self_intersect; multiplicities, knots, spec
        let a = attributes(i, SPLINE_CURVE);
        let degree = count(a.get(1).copied())?;
        let points = self.points(a.get(2).copied())?;
        let expected = points.len().checked_add(degree).and_then(|n| n.checked_add(1)).ok_or("a spline of too high a degree")?;
        let knots = if is(i, "B_SPLINE_CURVE_WITH_KNOTS") {
            knots(a.get(7).copied(), a.get(6).copied(), expected)?
        } else {
            implied_knots(i, "CURVE", degree, points.len())?
        };
        let weights = self.weights(i, "RATIONAL_B_SPLINE_CURVE", points.len())?;
        brep(NurbsCurve::new(degree, knots, points, weights))
    }

    fn spline_surface(&self, i: &Instance) -> Res<NurbsSurface> {
        // name; u_degree, v_degree, points, form, u_closed, v_closed, self_intersect; u_mult, v_mult, u_knots, v_knots, spec
        let a = attributes(i, SPLINE_SURFACE);
        let (du, dv) = (count(a.get(1).copied())?, count(a.get(2).copied())?);
        let rows = list(a.get(3).copied())?;
        let nu = rows.len();
        let nv = list(rows.first())?.len();
        let mut points = Vec::new();
        for r in rows {
            let row = self.points(Some(r))?;
            if row.len() != nv {
                return Err("a spline surface whose rows of control points differ in length".into());
            }
            points.extend(row);
        }
        let total = |n: usize, d: usize| n.checked_add(d).and_then(|n| n.checked_add(1)).ok_or("a spline of too high a degree");
        let (ku, kv) = if is(i, "B_SPLINE_SURFACE_WITH_KNOTS") {
            (knots(a.get(10).copied(), a.get(8).copied(), total(nu, du)?)?, knots(a.get(11).copied(), a.get(9).copied(), total(nv, dv)?)?)
        } else {
            (implied_knots(i, "SURFACE", du, nu)?, implied_knots(i, "SURFACE", dv, nv)?)
        };
        let weights = self.weights(i, "RATIONAL_B_SPLINE_SURFACE", points.len())?;
        brep(NurbsSurface::new(du, dv, ku, kv, nu, nv, points, weights))
    }

    pub fn surface(&self, id: u64) -> Res<Oriented> {
        let mut id = id;
        for _ in 0..MAX_CHAIN {
            let i = self.model.get(id)?;
            // (name, basis_surface, u1, u2, v1, v2, usense, vsense), (name, basis_surface, boundaries, …)
            if is(i, "RECTANGULAR_TRIMMED_SURFACE") || is(i, "CURVE_BOUNDED_SURFACE") {
                let turned = record(i, "RECTANGULAR_TRIMMED_SURFACE").is_some_and(|a| logical_sense(a.get(6)) != logical_sense(a.get(7)));
                if turned {
                    return Err(format!("#{id} is a trimmed surface with one parameter turned round, which is not read"));
                }
                id = reference(i.records.iter().flat_map(|r| &r.values).find(|v| matches!(v, Value::Ref(_))))?;
                continue;
            }
            return self.basic_surface(id, i);
        }
        Err("surfaces that refer to each other without an end".into())
    }

    fn basic_surface(&self, id: u64, i: &Instance) -> Res<Oriented> {
        let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("ELEMENTARY_SURFACE", 1), ("", 2)]);
        let own = |name: &str, k: usize| -> Option<&Value> { if i.records.len() == 1 { a.get(2 + k).copied() } else { record(i, name)?.get(k) } };
        let frame = || self.frame(reference(a.get(1).copied())?);
        let elementary = |s: nodalia_brep::Result<Surface>| brep(s).map(plain);
        if is(i, "PLANE") {
            return elementary(Plane::new(frame()?).map(Surface::Plane));
        }
        if is(i, "CYLINDRICAL_SURFACE") {
            return elementary(Cylinder::new(frame()?, self.length(own("CYLINDRICAL_SURFACE", 0))?).map(Surface::Cylinder));
        }
        if is(i, "SPHERICAL_SURFACE") {
            return elementary(Sphere::new(frame()?, self.length(own("SPHERICAL_SURFACE", 0))?).map(Surface::Sphere));
        }
        if is(i, "CONICAL_SURFACE") {
            let radius = self.length(own("CONICAL_SURFACE", 0))?;
            let angle = number(own("CONICAL_SURFACE", 1))? * self.units.angle;
            return cone(&frame()?, radius, angle).map(plain);
        }
        if is(i, "TOROIDAL_SURFACE") || is(i, "DEGENERATE_TOROIDAL_SURFACE") {
            let name = if record(i, "TOROIDAL_SURFACE").is_some() { "TOROIDAL_SURFACE" } else { "DEGENERATE_TOROIDAL_SURFACE" };
            let (major, minor) = (self.length(own(name, 0))?, self.length(own(name, 1))?);
            // The inner part of a torus that crosses itself is the lemon.
            let outer = i.records.iter().find(|r| r.name == "DEGENERATE_TOROIDAL_SURFACE").is_none_or(|r| logical_sense(r.values.last()));
            return elementary(Torus::swept(frame()?, if outer { major } else { -major }, minor).map(Surface::Torus));
        }
        let swept = attributes(i, &[("REPRESENTATION_ITEM", 1), ("SWEPT_SURFACE", 1), ("", 1)]);
        if is(i, "SURFACE_OF_LINEAR_EXTRUSION") {
            let along = own_swept(i, &swept, "SURFACE_OF_LINEAR_EXTRUSION")?;
            let curve = self.swept_curve(reference(swept.get(1).copied())?)?;
            return recognise::extruded(&curve, self.vector(along)?, self.fit);
        }
        if is(i, "SURFACE_OF_REVOLUTION") {
            let axis = self.model.get(own_swept(i, &swept, "SURFACE_OF_REVOLUTION")?)?;
            let b = attributes(axis, &[("REPRESENTATION_ITEM", 1), ("PLACEMENT", 1), ("AXIS1_PLACEMENT", 1)]);
            let origin = self.point(reference(b.get(1).copied())?)?;
            let z = match b.get(2) {
                Some(Value::Ref(d)) => self.direction(*d)?,
                _ => Vec3::Z,
            };
            let curve = self.swept_curve(reference(swept.get(1).copied())?)?;
            return recognise::revolved(&curve, &brep(Frame::new(origin, z, None))?, self.fit);
        }
        let splines = ["B_SPLINE_SURFACE", "B_SPLINE_SURFACE_WITH_KNOTS", "BEZIER_SURFACE", "UNIFORM_SURFACE", "QUASI_UNIFORM_SURFACE"];
        if splines.iter().any(|n| is(i, n)) {
            return Ok(recognise::spline(self.spline_surface(i)?, self.fit));
        }
        if is(i, "OFFSET_SURFACE") {
            let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("OFFSET_SURFACE", 3)]);
            let basis = reference(a.get(1).copied())?;
            let b = self.model.get(basis)?;
            if is(b, "OFFSET_SURFACE") {
                return Err(format!("#{id} is an offset of an offset surface, which is not read"));
            }
            return offset(self.basic_surface(basis, b)?, self.length(a.get(2).copied())?)
                .ok_or_else(|| format!("#{id} is an offset of a {}, which is not read", kind(b)));
        }
        Err(format!("#{id} is a {}, a surface that is not read", kind(i)))
    }

    /// Where a parabola or hyperbola is trimmed: at a point, or at a parameter.
    fn conic_end(&self, conic: &Instance, trim: Option<&Value>) -> Res<Point3> {
        let trims = list(trim)?;
        if let Some(Value::Ref(p)) = trims.iter().find(|v| matches!(v, Value::Ref(_))) {
            return self.point(*p);
        }
        let (t, (frame, axes, focal)) = (number(trims.first())?, self.open_conic(conic)?);
        let (x, y) = match axes {
            Some((a, b)) => (a * t.cosh(), b * t.sinh()),
            None => (focal * t * t, 2.0 * focal * t),
        };
        if x.is_finite() && y.is_finite() { Ok(frame.to_world(Vec3::new(x, y, 0.0))) } else { Err("a conic trimmed out of reach".into()) }
    }

    /// The curve a surface is swept from, without the edges that would trim it.
    fn swept_curve(&self, id: u64) -> Res<Curve> {
        let i = self.model.get(id)?;
        if is(i, "TRIMMED_CURVE") {
            let a = attributes(i, &[("REPRESENTATION_ITEM", 1), ("TRIMMED_CURVE", 5)]);
            let basis = reference(a.get(1).copied())?;
            let b = self.model.get(basis)?;
            if is(b, "PARABOLA") || is(b, "HYPERBOLA") {
                // These have no end: the trimmed part is all there is of the surface.
                let (from, to) = (self.conic_end(b, a.get(2).copied())?, self.conic_end(b, a.get(3).copied())?);
                return match self.edge_curve(basis, from, to, true)? {
                    EdgeCurve::Cut(n) => Ok(Curve::Nurbs(n)),
                    EdgeCurve::Whole(c) => Ok(c),
                };
            }
            let basis = self.curve(basis)?;
            return if logical_sense(a.get(4).copied()) { Ok(basis) } else { reversed(basis) };
        }
        self.curve(id)
    }
}

fn logical_sense(v: Option<&Value>) -> bool {
    crate::model::logical(v, true)
}

fn own_swept(i: &Instance, swept: &[&Value], name: &str) -> Res<u64> {
    reference(if i.records.len() == 1 { swept.get(2).copied() } else { record(i, name).and_then(<[Value]>::first) })
}

/// The surface moved along its normal where it stays of its kind.
fn offset(o: Oriented, by: f64) -> Option<Oriented> {
    let by = if o.flipped { -by } else { by };
    let surface = match o.surface {
        Surface::Plane(p) => Surface::Plane(Plane { frame: Frame { origin: p.frame.origin + p.frame.z * by, ..p.frame } }),
        Surface::Cylinder(c) => Surface::Cylinder(Cylinder::new(c.frame, c.radius + by).ok()?),
        Surface::Sphere(s) => Surface::Sphere(Sphere::new(s.frame, s.radius + by).ok()?),
        Surface::Torus(t) => Surface::Torus(Torus::swept(t.frame, t.major, t.minor + by).ok()?),
        _ => return None,
    };
    Some(Oriented { surface, flipped: o.flipped })
}

/// The cone with this radius at the origin of the frame, opening along its axis when the angle is positive.
pub fn cone(frame: &Frame, radius: f64, angle: f64) -> Res<Surface> {
    if !(angle.abs() < FRAC_PI_2 && radius.is_finite() && radius >= 0.0) {
        return Err(format!("a cone of radius {radius} mm with a half angle of {angle} rad"));
    }
    // Opening the other way is the same cone seen from the other end.
    let axis = if angle < 0.0 { frame.flipped() } else { *frame };
    let tan = angle.abs().tan();
    let apex = axis.origin - axis.z * (radius / tan);
    brep(Cone::new(Frame { origin: apex, ..axis }, angle.abs())).map(Surface::Cone)
}

/// The curve run through the other way.
pub fn reversed(c: Curve) -> Res<Curve> {
    Ok(match c {
        Curve::Line(l) => Curve::Line(Line { origin: l.origin, direction: -l.direction }),
        Curve::Circle(c) => Curve::Circle(Circle { frame: c.frame.flipped(), radius: c.radius }),
        Curve::Ellipse(e) => Curve::Ellipse(Ellipse { frame: e.frame.flipped(), ..e }),
        Curve::Nurbs(n) => Curve::Nurbs(brep(n.reversed())?),
        Curve::Quartic(_) | Curve::Spiral(_) => return Err("a curve that is not turned round".into()),
    })
}

/// Join two parts of a spline, each with a full set of knots at its ends, the first ending where the second starts.
fn joined(a: &NurbsCurve, b: &NurbsCurve) -> Res<NurbsCurve> {
    let p = a.degree();
    let (ka, kb) = (a.knots(), b.knots());
    let (end, start) = (a.domain().1, b.domain().0);
    let mut knots = ka.get(..ka.len().saturating_sub(1)).unwrap_or_default().to_vec();
    knots.extend(kb.iter().skip(p + 1).map(|k| end + (k - start)));
    let scale = match (a.weights().last(), b.weights().first()) {
        (Some(x), Some(y)) => x / y,
        _ => 1.0,
    };
    let points = a.control_points().iter().chain(b.control_points().iter().skip(1)).copied().collect();
    let weights = a.weights().iter().copied().chain(b.weights().iter().skip(1).map(|w| w * scale)).collect();
    brep(NurbsCurve::new(p, knots, points, weights))
}

/// Where on the curve an edge from `from` to `to` starts and ends (`closed` when both are one vertex), and the curve, which
/// is another one when the edge runs over the point where a closed spline starts.
pub fn trimmed(curve: Curve, from: Point3, to: Point3, closed: bool, near: f64) -> Res<(Curve, f64, f64)> {
    let at = |c: &Curve, p: Point3, lo: f64, hi: f64| brep(c.closest_point(p, lo, hi)).map(|q| q.t);
    match &curve {
        Curve::Line(l) => {
            // The line of the file from the foot of one vertex to that of the other, whichever way it runs: between two
            // points there is only one piece of it.
            let foot = |p: Point3| l.origin + l.direction * (p - l.origin).dot(l.direction);
            brep(Line::through(foot(from), foot(to))).map(|(l, length)| (Curve::Line(l), 0.0, length))
        }
        Curve::Nurbs(n) => {
            let (lo, hi) = n.domain();
            let round = n.point(lo).distance(n.point(hi)) <= near;
            let mut a = at(&curve, from, lo, hi)?;
            let mut b = at(&curve, to, lo, hi)?;
            if !round {
                return if closed { Err("an edge from a vertex to itself on an open spline".into()) } else { Ok((curve, a, b)) };
            }
            // The two ends of a closed spline are one point, nearest to it is either.
            let is_end = |t: f64| n.point(t).distance(n.point(lo)) <= near && ((t - lo).min(hi - t) <= 1.0e-3 * (hi - lo));
            if is_end(a) {
                a = lo;
            }
            if is_end(b) {
                b = hi;
            }
            if closed && a == lo {
                b = hi;
            }
            if a < b && !(closed && a > lo) {
                return Ok((curve, a, b));
            }
            // Clamped ends are what `part` relies on.
            let p = n.degree();
            let clamped = n.knots().get(p) == n.knots().first() && n.knots().iter().rev().take(p + 1).all(|k| *k == hi);
            if !clamped {
                return Err("an edge over the start of a periodic spline".into());
            }
            let whole = joined(&brep(n.part(a, hi))?, &brep(n.part(lo, b))?)?;
            let (lo, hi) = whole.domain();
            Ok((Curve::Nurbs(whole), lo, hi))
        }
        _ => {
            let a = at(&curve, from, 0.0, TAU)?;
            if closed {
                return Ok((curve, a, a + TAU));
            }
            let mut b = at(&curve, to, 0.0, TAU)?;
            if b <= a {
                b += TAU;
            }
            Ok((curve, a, b))
        }
    }
}
