// SPDX-License-Identifier: MIT OR Apache-2.0
//! The reader of Open CASCADE's ASCII BREP format (`CASCADE Topology V1`, `V2`, `V3`), written from
//! the "BRep Format" page of Open CASCADE's documentation and from files FreeCAD writes.
//!
//! Only what the B-rep needs is kept: locations, curves, parameter curves, surfaces and the shapes.
//! Polygons and triangulations are read past.

use crate::MAX_DEPTH;
use crate::geom::{Curve, Spline, SplineSurface, Surface};
use nodalia_brep::math::{Mat3, Transform, Vec3};

/// The most records of one kind, and the most control points and knots of one spline.
pub(crate) const MAX_RECORDS: usize = 2_000_000;
/// The most numbers a location may be raised to, in either direction.
const MAX_POWER: i64 = 64;

type Result<T> = std::result::Result<T, String>;

/// How a shape uses one of its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Orient {
    Forward,
    Reversed,
    Internal,
    External,
}

impl Orient {
    /// The orientation of a part of a shape that is itself used with `self`.
    pub(crate) fn compose(self, child: Orient) -> Orient {
        use Orient::{External, Forward, Internal, Reversed};
        match (self, child) {
            (Forward, o) => o,
            (Reversed, Forward) => Reversed,
            (Reversed, Reversed) => Forward,
            (Reversed, o) => o,
            (Internal, _) => Internal,
            (External, _) => External,
        }
    }

    pub(crate) fn is_boundary(self) -> bool {
        matches!(self, Orient::Forward | Orient::Reversed)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ShapeRef {
    /// The position of the shape in [`ShapeSet::shapes`].
    pub shape: usize,
    pub orient: Orient,
    /// The position in [`ShapeSet::locations`]; zero is where it is.
    pub location: usize,
}

/// One representation of an edge.
#[derive(Debug, Clone, Copy)]
pub(crate) enum EdgeRep {
    Curve {
        curve: usize,
        location: usize,
        first: f64,
        last: f64,
    },
    /// A parameter curve on a surface; `second` is the one a seam uses when it is run the other way.
    PCurve {
        first_curve: usize,
        second: Option<usize>,
        surface: usize,
        location: usize,
        first: f64,
        last: f64,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum ShapeKind {
    Vertex { tolerance: f64, point: Vec3 },
    Edge { tolerance: f64, degenerate: bool, reps: Vec<EdgeRep> },
    Wire,
    Face { tolerance: f64, surface: usize, location: usize },
    Shell,
    Solid,
    CompSolid,
    Compound,
}

#[derive(Debug, Clone)]
pub(crate) struct Shape {
    pub kind: ShapeKind,
    pub parts: Vec<ShapeRef>,
}

/// A whole BREP: its tables and the shape it stands for.
#[derive(Debug, Default)]
pub(crate) struct ShapeSet {
    /// `locations[0]` is the identity.
    pub locations: Vec<Transform>,
    pub curves2d: Vec<Curve>,
    pub curves: Vec<Curve>,
    pub surfaces: Vec<Surface>,
    pub shapes: Vec<Shape>,
    pub root: Option<ShapeRef>,
}

struct Tokens<'a> {
    words: std::str::SplitAsciiWhitespace<'a>,
    peeked: Option<&'a str>,
    records: usize,
}

impl<'a> Tokens<'a> {
    fn peek(&mut self) -> Option<&'a str> {
        if self.peeked.is_none() {
            self.peeked = self.words.next();
        }
        self.peeked
    }

    fn word(&mut self) -> Result<&'a str> {
        self.peeked.take().or_else(|| self.words.next()).ok_or_else(|| "the shape data ends too early".to_owned())
    }

    fn keyword(&mut self, expected: &str) -> Result<()> {
        let w = self.word()?;
        if w == expected { Ok(()) } else { Err(format!("expected {expected} in the shape data and found {w:.32}")) }
    }

    fn int(&mut self) -> Result<i64> {
        let w = self.word()?;
        w.parse().map_err(|_| format!("{w:.32} is not a whole number"))
    }

    fn real(&mut self) -> Result<f64> {
        let w = self.word()?;
        let x: f64 = w.parse().map_err(|_| format!("{w:.32} is not a number"))?;
        if x.is_finite() { Ok(x) } else { Err(format!("{w:.32} is not a finite number")) }
    }

    fn flag(&mut self) -> Result<bool> {
        match self.int()? {
            0 => Ok(false),
            1 => Ok(true),
            n => Err(format!("{n} is not a flag")),
        }
    }

    /// A count of records that follow, within the limits.
    fn count(&mut self) -> Result<usize> {
        let n = self.int()?;
        let n = usize::try_from(n).map_err(|_| format!("{n} is not a count"))?;
        self.records = self.records.saturating_add(n);
        if n > MAX_RECORDS || self.records > MAX_RECORDS * 4 {
            return Err(format!("the shape has more than {MAX_RECORDS} records"));
        }
        Ok(n)
    }

    /// A one-based index into a table of `len` entries, as a zero-based one.
    fn index(&mut self, len: usize, what: &str) -> Result<usize> {
        let n = self.int()?;
        usize::try_from(n).ok().filter(|&n| n >= 1 && n <= len).map(|n| n - 1).ok_or_else(|| format!("{what} {n} does not exist"))
    }

    fn location(&mut self, len: usize) -> Result<usize> {
        let n = self.int()?;
        usize::try_from(n).ok().filter(|&n| n < len).ok_or_else(|| format!("location {n} does not exist"))
    }

    fn point(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.real()?, self.real()?, self.real()?))
    }

    /// A point of the plane (`dim` 2) or of space.
    fn coords(&mut self, dim: usize) -> Result<Vec3> {
        let (x, y) = (self.real()?, self.real()?);
        Ok(Vec3::new(x, y, if dim == 3 { self.real()? } else { 0.0 }))
    }

    fn skip(&mut self, n: usize) -> Result<()> {
        for _ in 0..n {
            self.word()?;
        }
        Ok(())
    }

    fn section(&mut self, name: &str) -> Result<usize> {
        self.keyword(name)?;
        self.count()
    }
}

/// The flat knot vector's source: `(knot, multiplicity)` pairs.
fn knots(t: &mut Tokens<'_>, n: usize, degree: usize) -> Result<(Vec<f64>, Vec<usize>)> {
    let (mut values, mut mults) = (Vec::new(), Vec::new());
    let mut total = 0usize;
    for _ in 0..n {
        values.push(t.real()?);
        let m = t.int()?;
        let m = usize::try_from(m).ok().filter(|&m| m >= 1 && m <= degree + 1).ok_or_else(|| format!("{m} is not a knot multiplicity"))?;
        total = total.saturating_add(m);
        mults.push(m);
    }
    if total > MAX_RECORDS {
        return Err("a spline has too many knots".to_owned());
    }
    Ok((values, mults))
}

fn degree(t: &mut Tokens<'_>) -> Result<usize> {
    let d = t.int()?;
    usize::try_from(d).ok().filter(|&d| (1..=25).contains(&d)).ok_or_else(|| format!("{d} is not a degree of a spline"))
}

fn poles(t: &mut Tokens<'_>, n: usize, dim: usize, rational: bool, points: &mut Vec<Vec3>, weights: &mut Vec<f64>) -> Result<()> {
    for _ in 0..n {
        points.push(t.coords(dim)?);
        weights.push(if rational { t.real()? } else { 1.0 });
    }
    Ok(())
}

fn curve(t: &mut Tokens<'_>, dim: usize, depth: usize) -> Result<Curve> {
    if depth > MAX_DEPTH {
        return Err("curves are nested too deeply".to_owned());
    }
    Ok(match t.int()? {
        1 => Curve::Line { origin: t.coords(dim)?, direction: t.coords(dim)? },
        kind @ 2..=5 => {
            let origin = t.coords(dim)?;
            // In space the normal comes first; the x and y axes say the same and more (they may be left-handed).
            if dim == 3 {
                t.coords(dim)?;
            }
            let (x, y) = (t.coords(dim)?, t.coords(dim)?);
            match kind {
                2 => {
                    let r = t.real()?;
                    Curve::Ellipse { origin, x, y, major: r, minor: r }
                }
                3 => Curve::Ellipse { origin, x, y, major: t.real()?, minor: t.real()? },
                4 => Curve::Parabola { origin, x, y, focal: t.real()? },
                _ => Curve::Hyperbola { origin, x, y, major: t.real()?, minor: t.real()? },
            }
        }
        6 => {
            let rational = t.flag()?;
            let d = degree(t)?;
            let (mut points, mut weights) = (Vec::new(), Vec::new());
            poles(t, d + 1, dim, rational, &mut points, &mut weights)?;
            Curve::Spline(Spline::bezier(d, points, weights))
        }
        7 => {
            let rational = t.flag()?;
            let periodic = t.flag()?;
            let d = degree(t)?;
            let n = t.count()?;
            let k = t.count()?;
            let (mut points, mut weights) = (Vec::new(), Vec::new());
            poles(t, n, dim, rational, &mut points, &mut weights)?;
            let (values, mults) = knots(t, k, d)?;
            Curve::Spline(Spline::new(d, periodic, points, weights, &values, &mults)?)
        }
        8 => {
            let (first, last) = (t.real()?, t.real()?);
            Curve::Trimmed { first, last, base: Box::new(curve(t, dim, depth + 1)?) }
        }
        9 => {
            let distance = t.real()?;
            let direction = if dim == 3 { t.coords(dim)? } else { Vec3::Z };
            Curve::Offset { distance, direction, base: Box::new(curve(t, dim, depth + 1)?) }
        }
        n => return Err(format!("curve type {n} is not known")),
    })
}

fn surface(t: &mut Tokens<'_>, depth: usize) -> Result<Surface> {
    if depth > MAX_DEPTH {
        return Err("surfaces are nested too deeply".to_owned());
    }
    Ok(match t.int()? {
        kind @ 1..=5 => {
            let origin = t.point()?;
            let (axis, x, y) = (t.point()?, t.point()?, t.point()?);
            let place = crate::geom::Place { origin, axis, x, y };
            match kind {
                1 => Surface::Plane(place),
                2 => Surface::Cylinder(place, t.real()?),
                3 => Surface::Cone { place, radius: t.real()?, angle: t.real()? },
                4 => Surface::Sphere(place, t.real()?),
                _ => Surface::Torus { place, major: t.real()?, minor: t.real()? },
            }
        }
        6 => {
            let direction = t.point()?;
            Surface::Extrusion { direction, base: Box::new(curve(t, 3, depth + 1)?) }
        }
        7 => {
            let (origin, direction) = (t.point()?, t.point()?);
            Surface::Revolution { origin, direction, base: Box::new(curve(t, 3, depth + 1)?) }
        }
        8 => {
            let (ur, vr) = (t.flag()?, t.flag()?);
            let (du, dv) = (degree(t)?, degree(t)?);
            let (mut points, mut weights) = (Vec::new(), Vec::new());
            poles(t, (du + 1) * (dv + 1), 3, ur || vr, &mut points, &mut weights)?;
            Surface::Spline(Box::new(SplineSurface::bezier(du, dv, points, weights)))
        }
        9 => {
            let (ur, vr) = (t.flag()?, t.flag()?);
            let (up, vp) = (t.flag()?, t.flag()?);
            let (du, dv) = (degree(t)?, degree(t)?);
            let (nu, nv) = (t.count()?, t.count()?);
            let (ku, kv) = (t.count()?, t.count()?);
            let n = nu.checked_mul(nv).filter(|&n| n <= MAX_RECORDS).ok_or("a spline surface has too many control points")?;
            let (mut points, mut weights) = (Vec::new(), Vec::new());
            poles(t, n, 3, ur || vr, &mut points, &mut weights)?;
            let u = knots(t, ku, du)?;
            let v = knots(t, kv, dv)?;
            Surface::Spline(Box::new(SplineSurface::new([du, dv], [up, vp], [nu, nv], points, weights, [u, v])?))
        }
        10 => {
            // The faces on it say where it ends.
            t.skip(4)?;
            surface(t, depth + 1)?
        }
        11 => {
            let distance = t.real()?;
            Surface::Offset { distance, base: Box::new(surface(t, depth + 1)?) }
        }
        n => return Err(format!("surface type {n} is not known")),
    })
}

/// The product of the locations in the order they are written, each raised to its power.
fn composed(t: &mut Tokens<'_>, known: &[Transform]) -> Result<Transform> {
    let mut out = Transform::IDENTITY;
    let mut terms = 0;
    loop {
        let i = t.int()?;
        if i == 0 {
            return Ok(out);
        }
        terms += 1;
        let base = usize::try_from(i).ok().and_then(|i| known.get(i)).ok_or_else(|| format!("location {i} does not exist"))?;
        let power = t.int()?;
        if power.abs() > MAX_POWER || terms > MAX_DEPTH {
            return Err("a location is composed of too many others".to_owned());
        }
        let step = if power < 0 { base.inverse().ok_or("a location cannot be inverted")? } else { *base };
        for _ in 0..power.abs() {
            out = step.after(&out);
        }
    }
}

fn locations(t: &mut Tokens<'_>) -> Result<Vec<Transform>> {
    let n = t.section("Locations")?;
    let mut out = vec![Transform::IDENTITY];
    for _ in 0..n {
        let next = match t.int()? {
            1 => {
                let mut m = [[0.0; 4]; 3];
                for row in &mut m {
                    for x in row.iter_mut() {
                        *x = t.real()?;
                    }
                }
                let linear = Mat3 { m: [[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]] };
                Transform { linear, translation: Vec3::new(m[0][3], m[1][3], m[2][3]) }
            }
            2 => composed(t, &out)?,
            n => return Err(format!("location type {n} is not known")),
        };
        out.push(next);
    }
    Ok(out)
}

fn skip_polygons(t: &mut Tokens<'_>) -> Result<(usize, usize)> {
    let n = t.section("Polygon3D")?;
    for _ in 0..n {
        let nodes = t.count()?;
        let has_parameters = t.flag()?;
        t.skip(1 + nodes * 3 + if has_parameters { nodes } else { 0 })?;
    }
    let polygons = t.section("PolygonOnTriangulations")?;
    for _ in 0..polygons {
        let nodes = t.count()?;
        t.skip(nodes)?;
        t.keyword("p")?;
        t.skip(1)?;
        if t.flag()? {
            t.skip(nodes)?;
        }
    }
    Ok((n, polygons))
}

fn skip_triangulations(t: &mut Tokens<'_>, version: u8) -> Result<usize> {
    let n = t.section("Triangulations")?;
    for _ in 0..n {
        let nodes = t.count()?;
        let triangles = t.count()?;
        let has_uv = t.flag()?;
        let has_normals = version >= 3 && t.flag()?;
        t.skip(1 + nodes * 3 + if has_uv { nodes * 2 } else { 0 } + triangles * 3 + if has_normals { nodes * 3 } else { 0 })?;
    }
    Ok(n)
}

fn part(t: &mut Tokens<'_>, word: &str, shapes: usize, locations: usize) -> Result<ShapeRef> {
    let mut chars = word.chars();
    let orient = match chars.next() {
        Some('+') => Orient::Forward,
        Some('-') => Orient::Reversed,
        Some('i') => Orient::Internal,
        Some('e') => Orient::External,
        _ => return Err(format!("{word:.32} is not a reference to a shape")),
    };
    let n: usize = chars.as_str().parse().map_err(|_| format!("{word:.32} is not a reference to a shape"))?;
    // Shapes are numbered from the last one back.
    let shape = shapes.checked_sub(n).filter(|_| n >= 1).ok_or_else(|| format!("shape {n} does not exist"))?;
    Ok(ShapeRef { shape, orient, location: t.location(locations)? })
}

struct Tables {
    curves2d: usize,
    curves: usize,
    surfaces: usize,
    locations: usize,
    polygons: (usize, usize),
    triangulations: usize,
}

fn vertex(t: &mut Tokens<'_>, tables: &Tables) -> Result<ShapeKind> {
    let tolerance = t.real()?;
    let point = t.point()?;
    loop {
        t.real()?;
        match t.int()? {
            0 => break,
            1 => {
                t.index(tables.curves, "curve")?;
            }
            2 => {
                t.index(tables.curves2d, "parameter curve")?;
                t.index(tables.surfaces, "surface")?;
            }
            3 => {
                t.real()?;
                t.index(tables.surfaces, "surface")?;
            }
            n => return Err(format!("vertex representation {n} is not known")),
        }
        t.location(tables.locations)?;
    }
    Ok(ShapeKind::Vertex { tolerance, point })
}

/// The index at the front of a word such as `70CN`.
fn leading_index(word: &str, len: usize, what: &str) -> Result<(usize, bool)> {
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
    let n: usize = word.get(..digits).and_then(|d| d.parse().ok()).ok_or_else(|| format!("{word:.32} is not a {what}"))?;
    if n < 1 || n > len {
        return Err(format!("{what} {n} does not exist"));
    }
    Ok((n - 1, digits < word.len()))
}

fn edge(t: &mut Tokens<'_>, tables: &Tables, version: u8) -> Result<ShapeKind> {
    let tolerance = t.real()?;
    t.flag()?;
    t.flag()?;
    let degenerate = t.flag()?;
    let mut reps = Vec::new();
    loop {
        if reps.len() > 1_024 {
            return Err("an edge has too many representations".to_owned());
        }
        match t.int()? {
            0 => break,
            1 => {
                let curve = t.index(tables.curves, "curve")?;
                let location = t.location(tables.locations)?;
                reps.push(EdgeRep::Curve { curve, location, first: t.real()?, last: t.real()? });
            }
            kind @ (2 | 3) => {
                let first_curve = t.index(tables.curves2d, "parameter curve")?;
                let mut second = None;
                if kind == 3 {
                    // The other curve of a seam, with how smooth the surface is across it written against it.
                    let (other, glued) = leading_index(t.word()?, tables.curves2d, "parameter curve")?;
                    second = Some(other);
                    if !glued {
                        t.word()?;
                    }
                }
                let surface = t.index(tables.surfaces, "surface")?;
                let location = t.location(tables.locations)?;
                let (first, last) = (t.real()?, t.real()?);
                // From version 2 on the parameters of the two ends follow.
                if version >= 2 {
                    t.skip(if kind == 2 { 4 } else { 8 })?;
                }
                reps.push(EdgeRep::PCurve { first_curve, second, surface, location, first, last });
            }
            4 => {
                // How smooth two faces are across the edge.
                t.word()?;
                for _ in 0..2 {
                    t.index(tables.surfaces, "surface")?;
                    t.location(tables.locations)?;
                }
            }
            5 => {
                t.index(tables.polygons.0, "polygon")?;
                t.location(tables.locations)?;
            }
            6 => {
                t.index(tables.polygons.1, "polygon on a triangulation")?;
                t.index(tables.triangulations, "triangulation")?;
                t.location(tables.locations)?;
            }
            7 => {
                t.index(tables.polygons.1, "polygon on a triangulation")?;
                t.index(tables.polygons.1, "polygon on a triangulation")?;
                t.index(tables.triangulations, "triangulation")?;
                t.location(tables.locations)?;
            }
            n => return Err(format!("edge representation {n} is not known")),
        }
    }
    Ok(ShapeKind::Edge { tolerance, degenerate, reps })
}

fn face(t: &mut Tokens<'_>, tables: &Tables) -> Result<ShapeKind> {
    t.flag()?;
    let tolerance = t.real()?;
    let n = t.int()?;
    let surface = usize::try_from(n).ok().filter(|&n| n >= 1 && n <= tables.surfaces).ok_or("a face has no surface")? - 1;
    let location = t.location(tables.locations)?;
    if t.peek() == Some("2") {
        t.word()?;
        t.index(tables.triangulations, "triangulation")?;
    }
    Ok(ShapeKind::Face { tolerance, surface, location })
}

/// Read an ASCII BREP. `text` must be the whole entry.
pub(crate) fn parse(text: &str) -> Result<ShapeSet> {
    let mut t = Tokens { words: text.split_ascii_whitespace(), peeked: None, records: 0 };
    // "CASCADE Topology V1, (c) Matra-Datavision", or "Open CASCADE Topology V3 (c)".
    let mut seen = 0;
    let version = loop {
        let w = t.word()?;
        seen += 1;
        if seen > 6 {
            return Err("this is not an Open CASCADE shape".to_owned());
        }
        if w == "Topology" {
            let v = t.word()?;
            break match v.trim_end_matches(',') {
                "V1" => 1,
                "V2" => 2,
                "V3" => 3,
                _ => return Err(format!("shape format version {v:.16} is not known")),
            };
        }
    };
    while t.peek().is_some_and(|w| w != "Locations") {
        t.word()?;
        seen += 1;
        if seen > 12 {
            return Err("this is not an Open CASCADE shape".to_owned());
        }
    }
    let locations = locations(&mut t)?;
    let mut set = ShapeSet { locations, ..ShapeSet::default() };
    for _ in 0..t.section("Curve2ds")? {
        set.curves2d.push(curve(&mut t, 2, 0)?);
    }
    for _ in 0..t.section("Curves")? {
        set.curves.push(curve(&mut t, 3, 0)?);
    }
    let polygons = skip_polygons(&mut t)?;
    for _ in 0..t.section("Surfaces")? {
        set.surfaces.push(surface(&mut t, 0)?);
    }
    let triangulations = skip_triangulations(&mut t, version)?;
    let count = t.section("TShapes")?;
    let tables = Tables {
        curves2d: set.curves2d.len(),
        curves: set.curves.len(),
        surfaces: set.surfaces.len(),
        locations: set.locations.len(),
        polygons,
        triangulations,
    };
    for i in 0..count {
        let kind = match t.word()? {
            "Ve" => vertex(&mut t, &tables)?,
            "Ed" => edge(&mut t, &tables, version)?,
            "Wi" => ShapeKind::Wire,
            "Fa" => face(&mut t, &tables)?,
            "Sh" => ShapeKind::Shell,
            "So" => ShapeKind::Solid,
            "CS" => ShapeKind::CompSolid,
            "Co" => ShapeKind::Compound,
            w => return Err(format!("shape type {w:.16} is not known")),
        };
        // Seven flags, then the parts up to a star.
        let flags = t.word()?;
        if flags.len() != 7 {
            return Err(format!("{flags:.32} are not the flags of a shape"));
        }
        let mut parts = Vec::new();
        loop {
            let w = t.word()?;
            if w == "*" {
                break;
            }
            let p = part(&mut t, w, count, set.locations.len())?;
            // A shape is made of shapes written before it, so nothing can contain itself.
            if p.shape >= i {
                return Err("a shape is part of itself".to_owned());
            }
            t.records = t.records.saturating_add(1);
            if t.records > MAX_RECORDS * 4 {
                return Err(format!("the shape has more than {MAX_RECORDS} records"));
            }
            parts.push(p);
        }
        set.shapes.push(Shape { kind, parts });
    }
    match t.peek() {
        Some("*") | None => {}
        Some(w) => {
            t.word()?;
            set.root = Some(part(&mut t, w, count, set.locations.len())?);
        }
    }
    Ok(set)
}
