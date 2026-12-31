// SPDX-License-Identifier: MIT OR Apache-2.0
//! The solid features: extrusions, revolutions, primitives, fillets, chamfers, mirrors and patterns.

use std::f64::consts::PI;

use nodalia_brep::math::{Transform, Vec3 as Point};
use nodalia_fcstd::history::Object;
use torno_doc::sketch::{CurveKind, Sketch, find_profiles};
use torno_doc::{
    AxisRef, Dir, Direction, Extent, ExtrudeConvention, FeatureId, FeatureKind, Operation, PatternKind, PlaneRef, Position, ProfileSel,
    RevolveConvention, SketchId, WholeProfileBoundary, point_expr,
};
use torno_geom::PlaneGeom;

use super::{Rebuild, SketchPlace, degrees, millimetres, primitive_of, vector};

/// Most copies of one pattern.
const MAX_COPIES: i64 = 10_000;

const X: Point = Point::new(1.0, 0.0, 0.0);
const Y: Point = Point::new(0.0, 1.0, 0.0);
const Z: Point = Point::new(0.0, 0.0, 1.0);

/// Which sides of the sketch a feature goes to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sides {
    One,
    Two,
    Symmetric,
}

fn sides(object: &Object) -> Sides {
    match object.integer("SideType") {
        Some(1) => Sides::Two,
        Some(2) => Sides::Symmetric,
        Some(_) => Sides::One,
        None if object.integer("Type") == Some(4) => Sides::Two,
        None if object.flag("Midplane") == Some(true) => Sides::Symmetric,
        None => Sides::One,
    }
}

fn unit(v: Point) -> Option<Point> {
    let n = v.norm();
    (n.is_finite() && n > 1.0e-9).then(|| v * (1.0 / n))
}

fn extent(distance: f64, direction: Direction, symmetric_total: bool) -> Extent {
    Extent {
        distance: millimetres(distance),
        convention: if symmetric_total { ExtrudeConvention::TotalDistance } else { ExtrudeConvention::LegacyPerSide },
        direction,
        distance2: None,
        start_offset: None,
        through_all: false,
        second_follows_first: false,
        taper: None,
        corner: None,
        to: None,
        to_offset: None,
        from: None,
        from_level: false,
        to_body_apart: false,
        picked_placements: Vec::new(),
        one_sided_direction: None,
    }
}

fn towards(sign: f64) -> Direction {
    if sign > 0.0 { Direction::Positive } else { Direction::Negative }
}

/// The loop made of the curves `ids`, as a polygon.
fn polygon(sketch: &Sketch, ids: &[String]) -> Option<Vec<[f64; 2]>> {
    let at = |p: usize| sketch.points.get(p).map(|p| [p.pos.x, p.pos.y]);
    let mut rest: Vec<&CurveKind> = ids.iter().filter_map(|id| sketch.curves.iter().find(|c| &c.id == id)).map(|c| &c.kind).collect();
    if rest.len() != ids.len() {
        return None;
    }
    let around = |centre: [f64; 2], radius: f64, from: f64, sweep: f64| {
        (0..=32).map(move |i| {
            let a = from + sweep * f64::from(i) / 32.0;
            [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
        })
    };
    if let [CurveKind::Circle { c, r }] = rest.as_slice() {
        return Some(around(at(*c)?, *r, 0.0, 2.0 * PI).collect());
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut end: Option<usize> = None;
    while !rest.is_empty() {
        let ends = |k: &CurveKind| match *k {
            CurveKind::Line { a, b } | CurveKind::Arc { a, b, .. } => Some((a, b)),
            _ => None,
        };
        let next = rest.iter().position(|k| ends(k).is_some_and(|(a, b)| end.is_none_or(|e| a == e || b == e)))?;
        let kind = rest.swap_remove(next);
        let (a, b) = ends(kind)?;
        let forward = end.is_none_or(|e| a == e);
        match *kind {
            CurveKind::Arc { c, .. } => {
                let (centre, start, stop) = (at(c)?, at(a)?, at(b)?);
                let angle = |p: [f64; 2]| (p[1] - centre[1]).atan2(p[0] - centre[0]);
                let radius = (start[0] - centre[0]).hypot(start[1] - centre[1]);
                let sweep = (angle(stop) - angle(start)).rem_euclid(2.0 * PI);
                let mut piece: Vec<[f64; 2]> = around(centre, radius, angle(start), sweep).collect();
                if !forward {
                    piece.reverse();
                }
                out.extend(piece);
            }
            _ => out.push(at(if forward { a } else { b })?),
        }
        end = Some(if forward { b } else { a });
    }
    Some(out)
}

fn inside(point: [f64; 2], loop_: &[[f64; 2]]) -> bool {
    let next = loop_.iter().skip(1).chain(loop_.first());
    let crossings = loop_
        .iter()
        .zip(next)
        .filter(|(a, b)| (a[1] > point[1]) != (b[1] > point[1]) && point[0] < a[0] + (point[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
    crossings.count() % 2 == 1
}

fn area(loop_: &[[f64; 2]]) -> f64 {
    let next = loop_.iter().skip(1).chain(loop_.first());
    loop_.iter().zip(next).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0
}

/// The regions FreeCAD makes a face of: a loop inside an odd number of others is a hole, not a region of its own.
fn regions(sketch: &Sketch) -> ProfileSel {
    let profiles = find_profiles(sketch);
    let loops: Vec<Option<Vec<[f64; 2]>>> = profiles.iter().map(|p| polygon(sketch, &p.outer_curves)).collect();
    let is_region = |i: usize| {
        let Some(Some(own)) = loops.get(i) else { return true };
        let Some(&point) = own.first() else { return true };
        let size = area(own);
        let around = loops.iter().enumerate().filter(|(j, other)| *j != i && other.as_ref().is_some_and(|o| area(o) > size && inside(point, o)));
        around.count() % 2 == 0
    };
    let kept: Vec<usize> = (0..profiles.len()).filter(|&i| is_region(i)).collect();
    if kept.len() == profiles.len() {
        return ProfileSel::All;
    }
    let whole = kept.iter().map(|&i| {
        let (mut outer, mut holes) = profiles.get(i)?.whole_curve_boundaries()?;
        outer.sort();
        holes.iter_mut().for_each(|h| h.sort());
        holes.sort();
        Some(WholeProfileBoundary { outer, holes })
    });
    whole.collect::<Option<Vec<_>>>().map_or(ProfileSel::All, |profiles| ProfileSel::WholeBoundaries { profiles })
}

/// A line or plane another feature refers to.
struct Reference {
    point: Point,
    direction: Point,
}

impl Rebuild<'_> {
    /// The rebuilt sketch the property `name` gives as a feature's profile.
    fn profile(&self, object: &Object, name: &str) -> Result<SketchPlace, String> {
        let label = &object.label;
        let target = object.link(name).ok_or_else(|| format!("{label}: no profile"))?;
        let is_sketch = self.history.object(target).is_some_and(|t| t.type_name.starts_with("Sketcher::SketchObject"));
        if !is_sketch || !object.subs(name).is_empty() {
            return Err(format!("{label}: a profile that is not a sketch is not rebuilt yet"));
        }
        self.sketches.get(target).copied().ok_or_else(|| format!("{label}: its sketch was not rebuilt"))
    }

    fn profiles(&self, object: &Object, sketch: SketchPlace) -> Result<ProfileSel, String> {
        let sketch = self.doc.sketch(sketch.id).map_err(|e| format!("{}: {e}", object.label))?;
        Ok(regions(sketch))
    }

    fn add_extrude(&mut self, object: &Object, sketch: SketchPlace, extent: Extent, wanted: Operation) -> Result<(), String> {
        let profiles = self.profiles(object, sketch)?;
        let (operation, targets, body) = self.operation(object, wanted)?;
        let kind = FeatureKind::Extrude { sketch: SketchId(sketch.id), profiles, extent, operation, targets, thin: None };
        self.finish(object, kind, body)
    }

    /// Adds a solid feature, naming the body it makes.
    fn finish(&mut self, object: &Object, kind: FeatureKind, body: Option<String>) -> Result<(), String> {
        let id = self.add(kind, &object.label)?;
        if let Some(name) = body {
            // `Part` objects make their own body even inside a FreeCAD body.
            let of = self.body_of(&object.name).map(|b| b.name.clone()).filter(|_| object.type_name.starts_with("PartDesign::"));
            self.new_body(id, name, of);
        }
        self.features.insert(object.name.clone(), id);
        Ok(())
    }

    pub(super) fn extrude(&mut self, object: &Object) -> Result<(), String> {
        if object.type_name == "Part::Extrusion" {
            return self.part_extrusion(object);
        }
        let label = &object.label;
        let pocket = object.type_name == "PartDesign::Pocket";
        let sketch = self.profile(object, "Profile")?;
        let sides = sides(object);
        let normal = sketch.normal;

        let along_normal = match object.link("ReferenceAxis") {
            None => true,
            Some(target) => object.link("Profile") == Some(target) && object.subs("ReferenceAxis") == ["N_Axis"],
        };
        let stored = object.vector("Direction").map(|[x, y, z]| self.frame(&object.name).vector(Point::new(x, y, z)));
        let travel = if object.flag("UseCustomVector") != Some(true) && along_normal { Some(if pocket { -normal } else { normal }) } else { stored };
        let travel = travel.and_then(unit).ok_or_else(|| format!("{label}: no extent"))?;
        let travel = if object.flag("Reversed") == Some(true) { -travel } else { travel };
        let cosine = travel.dot(normal);
        if cosine.abs() < 1.0 - 1.0e-9 {
            return Err(format!("{label}: an extrusion along a slanted direction is not rebuilt yet"));
        }
        if object.integer("StartType").is_some_and(|t| t != 0) {
            return Err(format!("{label}: an extrusion that starts off its sketch plane is not rebuilt yet"));
        }
        let tapered = |name: &str| object.number(name).is_some_and(|a| a != 0.0);
        if tapered("TaperAngle") || (sides == Sides::Two && tapered("TaperAngle2")) {
            return Err(format!("{label}: a tapered extrusion is not rebuilt yet"));
        }

        // Whether a side goes through all; anything but that or a length is refused.
        let through = |name: &str| match object.integer(name).unwrap_or(0) {
            0 | 4 => Ok(false),
            1 if pocket => Ok(true),
            n => {
                let kind = match n {
                    1 => "up to last",
                    2 => "up to first",
                    3 => "up to face",
                    _ => "up to shape",
                };
                Err(format!("{label}: an extrusion {kind} is not rebuilt yet"))
            }
        };
        let length = |name: &str| object.number(name).filter(|l| l.is_finite()).ok_or_else(|| format!("{label}: no length"));
        let first = through("Type")?;
        let direction = towards(cosine);
        let extent = match sides {
            Sides::One | Sides::Symmetric => {
                let symmetric = sides == Sides::Symmetric;
                // Through all has no length; the field holds a placeholder.
                let distance = if first { 10.0 } else { length("Length")? };
                let direction = if symmetric { Direction::Symmetric } else { direction };
                Extent { through_all: first, ..extent(distance, direction, symmetric) }
            }
            Sides::Two => {
                let second = through("Type2")?;
                match (first, second) {
                    (false, false) => Extent { distance2: Some(millimetres(length("Length2")?)), ..extent(length("Length")?, direction, false) },
                    (true, true) => Extent { through_all: true, ..extent(10.0, Direction::Symmetric, false) },
                    _ => return Err(format!("{label}: a two-sided extrusion through all on one side only is not rebuilt yet")),
                }
            }
        };
        self.add_extrude(object, sketch, extent, if pocket { Operation::Cut } else { Operation::Join })
    }

    fn part_extrusion(&mut self, object: &Object) -> Result<(), String> {
        let label = &object.label;
        if object.flag("Solid") != Some(true) {
            return Err(format!("{label}: a surface extrusion is not rebuilt yet"));
        }
        let sketch = self.profile(object, "Base")?;
        let [x, y, z] = object.vector("Dir").ok_or_else(|| format!("{label}: no extent"))?;
        let dir = Point::new(x, y, z);
        let along = unit(self.frame(&object.name).vector(dir)).ok_or_else(|| format!("{label}: no extent"))?;
        let along = if object.flag("Reversed") == Some(true) { -along } else { along };
        let cosine = along.dot(sketch.normal);
        if cosine.abs() < 1.0 - 1.0e-9 {
            return Err(format!("{label}: an extrusion along a slanted direction is not rebuilt yet"));
        }
        if ["TaperAngle", "TaperAngleRev"].iter().any(|n| object.number(n).is_some_and(|a| a != 0.0)) {
            return Err(format!("{label}: a tapered extrusion is not rebuilt yet"));
        }
        let mut forward = object.number("LengthFwd").unwrap_or(0.0);
        let back = object.number("LengthRev").unwrap_or(0.0);
        if forward == 0.0 && back == 0.0 {
            forward = dir.norm();
        }
        if !(forward.is_finite() && back.is_finite()) {
            return Err(format!("{label}: no length"));
        }
        let extent = if object.flag("Symmetric") == Some(true) {
            extent(forward.abs(), Direction::Symmetric, true)
        } else {
            // The solid lies from -back to forward along the direction.
            let (low, high) = ((-back).min(forward), (-back).max(forward));
            if low > 1.0e-9 || high < -1.0e-9 {
                return Err(format!("{label}: an extrusion that starts off its sketch plane is not rebuilt yet"));
            }
            match (high > 1.0e-9, low < -1.0e-9) {
                (true, true) => Extent { distance2: Some(millimetres(-low)), ..extent(high, towards(cosine), false) },
                (true, false) => extent(high, towards(cosine), false),
                (false, true) => extent(-low, towards(-cosine), false),
                (false, false) => return Err(format!("{label}: no extent")),
            }
        };
        self.add_extrude(object, sketch, extent, Operation::NewBody)
    }

    /// The middle of the points of the sketch's curves, in the document.
    fn centre(&self, object: &Object, place: SketchPlace) -> Result<Point, String> {
        let sketch = self.doc.sketch(place.id).map_err(|e| format!("{}: {e}", object.label))?;
        let mut sum = (0.0, 0.0, 0.0);
        let points = sketch.curves.iter().filter(|c| !c.construction).flat_map(|c| c.kind.point_ids());
        for p in points.filter_map(|p| sketch.points.get(p)) {
            sum = (sum.0 + p.pos.x, sum.1 + p.pos.y, sum.2 + 1.0);
        }
        if sum.2 == 0.0 {
            return Err(format!("{}: no extent", object.label));
        }
        Ok(place.origin + place.x * (sum.0 / sum.2) + place.y * (sum.1 / sum.2))
    }

    pub(super) fn revolve(&mut self, object: &Object) -> Result<(), String> {
        let label = &object.label;
        let part = object.type_name == "Part::Revolution";
        let sketch = if part {
            if object.flag("Solid") != Some(true) {
                return Err(format!("{label}: a surface revolution is not rebuilt yet"));
            }
            self.profile(object, "Source")?
        } else {
            self.profile(object, "Profile")?
        };
        let by = self.frame(&object.name);
        let no_axis = || format!("{label}: no axis");
        let [x, y, z] = object.vector("Base").ok_or_else(no_axis)?;
        let origin = by.point(Point::new(x, y, z));
        let [x, y, z] = object.vector("Axis").ok_or_else(no_axis)?;
        let axis = unit(by.vector(Point::new(x, y, z))).ok_or_else(no_axis)?;
        let axis = if object.flag("Reversed") == Some(true) { -axis } else { axis };

        let sides = if part {
            if object.flag("Symmetric") == Some(true) { Sides::Symmetric } else { Sides::One }
        } else {
            let groove = object.type_name == "PartDesign::Groove";
            match object.integer("Type").unwrap_or(0) {
                0 | 4 => sides(object),
                n => {
                    let kind = match n {
                        1 if groove => "through all",
                        1 => "up to last",
                        2 => "up to first",
                        _ => "up to face",
                    };
                    return Err(format!("{label}: a revolution {kind} is not rebuilt yet"));
                }
            }
        };
        let angle = object.number("Angle").ok_or_else(|| format!("{label}: no angle"))?;
        if !(angle != 0.0 && angle.abs() <= 360.0) {
            return Err(format!("{label}: no extent"));
        }
        // Torno's positive angle turns the profile towards the sketch's normal.
        let from_axis = self.centre(object, sketch)? - origin;
        let radial = from_axis - axis * from_axis.dot(axis);
        let sign = if axis.cross(radial).dot(sketch.normal) < 0.0 { -1.0 } else { 1.0 };
        let angle2 = match sides {
            Sides::Two => Some(degrees(sign * object.number("Angle2").ok_or_else(|| format!("{label}: no angle"))?)),
            Sides::One | Sides::Symmetric => None,
        };
        let profiles = self.profiles(object, sketch)?;
        let wanted = match object.type_name.as_str() {
            "Part::Revolution" => Operation::NewBody,
            "PartDesign::Groove" => Operation::Cut,
            _ => Operation::Join,
        };
        let (operation, targets, body) = self.operation(object, wanted)?;
        let kind = FeatureKind::Revolve {
            sketch: SketchId(sketch.id),
            profiles,
            axis: AxisRef::Line { origin: point_expr(vector(origin)), dir: Dir(vector(axis)) },
            angle: degrees(sign * angle),
            operation,
            targets,
            angle2,
            symmetric: sides == Sides::Symmetric,
            convention: RevolveConvention::SketchNormal,
            to: None,
        };
        self.finish(object, kind, body)
    }

    /// Where an object with a `Placement` of its own stands.
    fn stands(&self, object: &Object) -> Transform {
        let own = object.placement("Placement").map_or(Transform::IDENTITY, |p| p.transform());
        self.frame(&object.name).after(&own)
    }

    pub(super) fn primitive(&mut self, object: &Object) -> Result<(), String> {
        let label = &object.label;
        let shape = primitive_of(&object.type_name).unwrap_or_default();
        let wanted = if object.type_name.starts_with("PartDesign::Additive") {
            Operation::Join
        } else if object.type_name.starts_with("PartDesign::Subtractive") {
            Operation::Cut
        } else {
            Operation::NewBody
        };
        let (operation, _, body) = self.operation(object, wanted)?;
        // A primitive has no target body of its own.
        if operation != Operation::NewBody && self.body_names.len() > 1 {
            return Err(format!("{label}: a primitive combined with one of several bodies is not rebuilt yet"));
        }
        let by = self.stands(object);
        let at = point_expr(vector(by.point(Point::ZERO)));
        let (x, y, z) = (by.vector(X), by.vector(Y), by.vector(Z));
        let size = |name: &str| object.number(name).map(millimetres).ok_or_else(|| format!("{label}: no {name}"));
        let full = |name: &str, value: f64| object.number(name).is_none_or(|a| (a - value).abs() <= 1.0e-9);
        let still = |a: Point, b: Point| (a - b).norm() <= 1.0e-9;
        let partial = || format!("{label}: a partial or turned {} is not rebuilt yet", shape.to_lowercase());
        let axis = Dir(vector(z));
        let kind = match shape {
            "Box" => {
                if !(still(x, X) && still(y, Y)) {
                    return Err(partial());
                }
                let (length, width, height) = (size("Length")?, size("Width")?, size("Height")?);
                FeatureKind::Box { corner: at, length, width, height, operation, centred: false }
            }
            "Cylinder" => {
                if !(full("Angle", 360.0) && full("FirstAngle", 0.0) && full("SecondAngle", 0.0)) {
                    return Err(partial());
                }
                FeatureKind::Cylinder { base: at, axis, radius: size("Radius")?, height: size("Height")?, operation, references: Vec::new() }
            }
            "Cone" => {
                if !full("Angle", 360.0) {
                    return Err(partial());
                }
                FeatureKind::Cone { base: at, axis, radius: size("Radius1")?, top_radius: size("Radius2")?, height: size("Height")?, operation }
            }
            "Sphere" => {
                if !(full("Angle1", -90.0) && full("Angle2", 90.0) && full("Angle3", 360.0)) {
                    return Err(partial());
                }
                FeatureKind::Sphere { center: at, radius: size("Radius")?, operation }
            }
            _ => {
                if !(still(z, Z) && full("Angle1", -180.0) && full("Angle2", 180.0) && full("Angle3", 360.0)) {
                    return Err(partial());
                }
                FeatureKind::Torus { center: at, major: size("Radius1")?, minor: size("Radius2")?, operation }
            }
        };
        self.finish(object, kind, body)
    }

    /// The points of the edges a fillet or chamfer names, in the document.
    fn edges(&mut self, object: &Object) -> Result<Vec<Position>, String> {
        let label = &object.label;
        let lost = || format!("{label}: its edges could not be found in the shape it rounds");
        let base = object.link("Base").ok_or_else(lost)?;
        let shape = self.history.shape(base).map_err(|_| lost())?.ok_or_else(lost)?;
        let numbered = |sub: &str, prefix: &str| sub.strip_prefix(prefix)?.parse::<usize>().ok()?.checked_sub(1);
        let mut wanted: Vec<usize> = Vec::new();
        if object.flag("UseAllEdges") == Some(true) {
            wanted.extend(0..shape.edges.len());
        } else {
            for sub in object.subs("Base") {
                if let Some(edge) = numbered(sub, "Edge") {
                    wanted.push(edge);
                } else {
                    wanted.extend(numbered(sub, "Face").and_then(|f| shape.faces.get(f)).ok_or_else(lost)?);
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        wanted.retain(|&e| seen.insert(e));
        if wanted.is_empty() {
            return Err(format!("{label}: no edges"));
        }
        // The stored shape already stands where the base feature put it; the body places it.
        let by = self.frame(&object.name);
        let placed = wanted.iter().map(|&e| {
            let middle = shape.edges.get(e).ok_or_else(lost)?;
            let [x, y, z] = middle.ok_or_else(|| format!("{label}: an edge it rounds could not be placed"))?;
            Ok(Position(vector(by.point(Point::new(x, y, z)))))
        });
        placed.collect()
    }

    pub(super) fn round(&mut self, object: &Object, chamfer: bool) -> Result<(), String> {
        let label = &object.label;
        let body = self.body_of(&object.name).and_then(|b| self.bodies.get(&b.name)).cloned();
        let body = body.filter(|_| object.type_name.starts_with("PartDesign::")).ok_or_else(|| format!("{label}: no body to act on"))?;
        let edges = self.edges(object)?;
        let value = |name: &str, what: &str| object.number(name).ok_or_else(|| format!("{label}: no {what}"));
        let kind = if chamfer {
            let (mut distance2, mut angle) = (None, None);
            match object.integer("ChamferType").unwrap_or(0) {
                0 => {}
                1 => distance2 = Some(millimetres(value("Size2", "size")?)),
                2 => angle = Some(degrees(value("Angle", "angle")?)),
                _ => return Err(format!("{label}: this chamfer is not rebuilt yet")),
            }
            let flip = object.flag("FlipDirection") == Some(true);
            let distance = millimetres(value("Size", "size")?);
            FeatureKind::Chamfer { edges, distance, distance2, angle, flip, body: Some(body), tangent_chain: true }
        } else {
            FeatureKind::Fillet {
                edges,
                radius: millimetres(value("Radius", "radius")?),
                body: Some(body),
                style: Default::default(),
                fit: Default::default(),
                corner: Default::default(),
                setbacks: Vec::new(),
                turn: Default::default(),
                tangent_chain: true,
                edge_radii: Vec::new(),
            }
        };
        self.finish(object, kind, None)
    }

    /// The features a mirror or pattern copies.
    fn originals(&self, object: &Object) -> Result<Vec<FeatureId>, String> {
        let label = &object.label;
        if self.body_of(&object.name).is_none_or(|b| !self.bodies.contains_key(&b.name)) {
            return Err(format!("{label}: a pattern outside a body is not rebuilt yet"));
        }
        let originals = object.links("Originals");
        if originals.is_empty() || object.integer("TransformMode") == Some(1) {
            return Err(format!("{label}: nothing to copy"));
        }
        let ids = originals.iter().map(|o| self.features.get(*o).copied().map(FeatureId));
        ids.collect::<Option<Vec<_>>>().ok_or_else(|| format!("{label}: it copies something that was not rebuilt"))
    }

    /// The line or plane the property `name` refers to. `mirror`: a plane is wanted, and an axis of a sketch stands
    /// for the plane through it along the sketch's normal.
    fn reference(&self, object: &Object, name: &str, mirror: bool) -> Option<Reference> {
        let target = object.link(name)?;
        if let Some(sketch) = self.sketches.get(target) {
            let direction = match (object.subs(name).first().copied()?, mirror) {
                ("H_Axis", false) | ("V_Axis", true) => sketch.x,
                ("V_Axis", false) | ("H_Axis", true) => sketch.y,
                ("N_Axis", false) => sketch.normal,
                _ => return None,
            };
            return Some(Reference { point: sketch.origin, direction });
        }
        let target = self.history.object(target)?;
        let local = match target.type_name.as_str() {
            "App::Line" if !mirror => X,
            "PartDesign::Line" if !mirror => Z,
            "App::Plane" | "PartDesign::Plane" => Z,
            _ => return None,
        };
        let own = target.placement("Placement").map_or(Transform::IDENTITY, |p| p.transform());
        let by = self.frame(&object.name).after(&own);
        Some(Reference { point: by.point(Point::ZERO), direction: unit(by.vector(local))? })
    }

    pub(super) fn mirror(&mut self, object: &Object) -> Result<(), String> {
        let label = &object.label;
        let features = self.originals(object)?;
        let plane = self.reference(object, "MirrorPlane", true).ok_or_else(|| format!("{label}: no mirror plane"))?;
        let plane = solidcore_record::Plane::from_normal(vector(plane.point), vector(plane.direction))
            .ok_or_else(|| format!("{label}: a degenerate mirror plane"))?;
        let kind = FeatureKind::Mirror { features, plane: PlaneRef::Custom { plane }, bodies: Vec::new(), combine: false, placements: Vec::new() };
        self.finish(object, kind, None)
    }

    fn count(object: &Object) -> Result<i64, String> {
        let count = object.integer("Occurrences").filter(|n| (1..=MAX_COPIES).contains(n));
        count.ok_or_else(|| format!("{}: no count", object.label))
    }

    fn pattern(&mut self, object: &Object, features: Vec<FeatureId>, pattern: PatternKind) -> Result<(), String> {
        let kind = FeatureKind::Pattern { features, pattern, bodies: Vec::new(), placements: Vec::new() };
        self.finish(object, kind, None)
    }

    pub(super) fn linear(&mut self, object: &Object) -> Result<(), String> {
        let label = &object.label;
        let features = self.originals(object)?;
        if object.integer("Occurrences2").is_some_and(|n| n > 1) {
            return Err(format!("{label}: a linear pattern is not rebuilt yet"));
        }
        let count = Self::count(object)?;
        let direction = self.reference(object, "Direction", false).ok_or_else(|| format!("{label}: no direction"))?.direction;
        let direction = if object.flag("Reversed") == Some(true) { -direction } else { direction };
        let spacing = match object.integer("Mode").unwrap_or(0) {
            0 => object.number("Length").map(|l| l / (count - 1).max(1) as f64),
            _ => object.number("Offset"),
        };
        let spacing = spacing.ok_or_else(|| format!("{label}: no spacing"))?;
        let pattern = PatternKind::Rectangular {
            dir1: Dir(vector(direction)),
            count1: torno_doc::Expr::new(count.to_string()),
            spacing1: millimetres(spacing),
            dir2: None,
            count2: None,
            spacing2: None,
            alignment: Default::default(),
            alignment2: Default::default(),
            reversed: false,
            reversed2: false,
        };
        self.pattern(object, features, pattern)
    }

    pub(super) fn polar(&mut self, object: &Object) -> Result<(), String> {
        let label = &object.label;
        let features = self.originals(object)?;
        let count = Self::count(object)?;
        let axis = self.reference(object, "Axis", false).ok_or_else(|| format!("{label}: no axis"))?;
        let direction = if object.flag("Reversed") == Some(true) { -axis.direction } else { axis.direction };
        let angle = match object.integer("Mode").unwrap_or(0) {
            0 => object.number("Angle"),
            _ => object.number("Offset").map(|o| o * (count - 1) as f64),
        };
        let angle = angle.ok_or_else(|| format!("{label}: no angle"))?;
        let pattern = PatternKind::Circular {
            origin: point_expr(vector(axis.point)),
            axis: Dir(vector(direction)),
            count: torno_doc::Expr::new(count.to_string()),
            angle: degrees(angle),
            alignment: Default::default(),
            reversed: false,
            axis_ref: None,
            axis_feature: None,
        };
        self.pattern(object, features, pattern)
    }
}
