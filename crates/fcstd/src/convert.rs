// SPDX-License-Identifier: MIT OR Apache-2.0
//! A stored shape made into B-reps: one for every solid, and one for every shell or group of faces outside a solid.

use crate::MAX_DEPTH;
use crate::brp::{EdgeRep, MAX_RECORDS, Orient, ShapeKind, ShapeRef, ShapeSet};
use crate::geom::{Curve, Sheet, Surface, UvBox, scale_of};
use nodalia_brep::mass;
use nodalia_brep::math::{Transform, Vec2, Vec3};
use nodalia_brep::topology::{Brep, EdgeId, FaceId, ShellId, VertexId};
use std::collections::HashMap;

type Result<T> = std::result::Result<T, String>;

/// Places of a pcurve looked at.
const SAMPLES: usize = 16;

/// A subshape as it is used: where it stands and which way it faces.
#[derive(Debug, Clone, Copy)]
struct Used {
    shape: usize,
    orient: Orient,
    at: Transform,
}

/// One body found in a shape: its shells, each a list of faces.
struct Found {
    shells: Vec<Vec<Used>>,
    solid: bool,
}

pub(crate) struct Converted {
    pub brep: Brep,
    pub sheet: bool,
    /// The loosest tolerance the file declares for the body.
    pub tolerance: f64,
}

/// What makes two uses the same vertex or edge: the record and where it stands.
type Key = (usize, [i64; 12]);

fn key(shape: usize, at: &Transform) -> Key {
    let mut k = [0i64; 12];
    let numbers = at.linear.m.iter().flatten().copied().chain([at.translation.x, at.translation.y, at.translation.z]);
    for (slot, x) in k.iter_mut().zip(numbers) {
        *slot = (x * 1.0e7).round() as i64;
    }
    (shape, k)
}

/// Most control points copied while the shapes of one document are converted.
const MAX_WORK: usize = 100_000_000;

/// What has been spent on one document: a shape may use its parts many times over, and be shown many times.
#[derive(Debug, Default)]
pub(crate) struct Budget {
    visits: usize,
    work: usize,
}

impl Budget {
    fn visit(&mut self) -> Result<()> {
        self.visits += 1;
        if self.visits > 4 * MAX_RECORDS { Err("the document uses the parts of its shapes too many times".to_owned()) } else { Ok(()) }
    }

    fn spend(&mut self, work: usize) -> Result<()> {
        self.work = self.work.saturating_add(work);
        if self.work > MAX_WORK { Err("the document's splines take too much work".to_owned()) } else { Ok(()) }
    }
}

struct Walk<'a, 'b> {
    set: &'a ShapeSet,
    budget: &'b mut Budget,
}

impl<'a> Walk<'a, '_> {
    fn child(&mut self, parent: &Used, r: &ShapeRef) -> Result<Used> {
        self.budget.visit()?;
        let step = self.set.locations.get(r.location).ok_or("a location that is not there")?;
        Ok(Used { shape: r.shape, orient: parent.orient.compose(r.orient), at: parent.at.after(step) })
    }

    fn kind(&self, u: &Used) -> Result<&'a ShapeKind> {
        self.set.shapes.get(u.shape).map(|s| &s.kind).ok_or_else(|| "a shape that is not there".to_owned())
    }

    fn parts(&mut self, u: &Used) -> Result<Vec<Used>> {
        let set = self.set;
        let shape = set.shapes.get(u.shape).ok_or("a shape that is not there")?;
        shape.parts.iter().map(|r| self.child(u, r)).collect()
    }

    fn faces_of(&mut self, shell: &Used) -> Result<Vec<Used>> {
        let mut faces = Vec::new();
        for p in self.parts(shell)? {
            if p.orient.is_boundary() && matches!(self.kind(&p)?, ShapeKind::Face { .. }) {
                faces.push(p);
            }
        }
        Ok(faces)
    }

    fn gather(&mut self, u: Used, depth: usize, found: &mut Vec<Found>, loose: &mut Vec<Used>) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err("the shape nests too deeply".to_owned());
        }
        match self.kind(&u)? {
            ShapeKind::Compound | ShapeKind::CompSolid => {
                for p in self.parts(&u)? {
                    self.gather(p, depth + 1, found, loose)?;
                }
            }
            ShapeKind::Solid => {
                let mut shells = Vec::new();
                for p in self.parts(&u)? {
                    if p.orient.is_boundary() && matches!(self.kind(&p)?, ShapeKind::Shell) {
                        let faces = self.faces_of(&p)?;
                        if !faces.is_empty() {
                            shells.push(faces);
                        }
                    }
                }
                if !shells.is_empty() {
                    found.push(Found { shells, solid: true });
                }
            }
            ShapeKind::Shell => {
                let faces = self.faces_of(&u)?;
                if !faces.is_empty() {
                    found.push(Found { shells: vec![faces], solid: false });
                }
            }
            ShapeKind::Face { .. } => loose.push(u),
            ShapeKind::Vertex { .. } | ShapeKind::Edge { .. } | ShapeKind::Wire => {}
        }
        Ok(())
    }

    /// Faces that share edges, together.
    fn group(&mut self, faces: Vec<Used>) -> Result<Vec<Vec<Used>>> {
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
        let mut of: Vec<usize> = (0..faces.len()).collect();
        let mut first: HashMap<Key, usize> = HashMap::new();
        for (i, f) in faces.iter().enumerate() {
            for w in self.parts(f)? {
                for e in self.parts(&w)? {
                    let j = *first.entry(key(e.shape, &e.at)).or_insert(i);
                    let (a, b) = (root(&mut of, i), root(&mut of, j));
                    if let Some(slot) = of.get_mut(a) {
                        *slot = b;
                    }
                }
            }
        }
        let mut groups: Vec<Vec<Used>> = Vec::new();
        let mut number: HashMap<usize, usize> = HashMap::new();
        for (i, f) in faces.into_iter().enumerate() {
            let n = *number.entry(root(&mut of, i)).or_insert(groups.len());
            match groups.get_mut(n) {
                Some(g) => g.push(f),
                None => groups.push(vec![f]),
            }
        }
        Ok(groups)
    }
}

/// An edge of the B-rep being built.
#[derive(Clone, Copy)]
struct Built {
    /// `None` for an edge that is a single point, such as at a pole.
    edge: Option<EdgeId>,
    ends: [VertexId; 2],
}

/// One use of an edge in a wire.
#[derive(Clone)]
struct Step {
    built: Built,
    reversed: bool,
    /// The places the parameter curve goes through, in the direction of the use; a second curve for a seam.
    uv: Vec<Vec<Vec2>>,
    /// Vertex the use starts and ends at.
    tail: VertexId,
    head: VertexId,
}

struct Builder<'a, 'b> {
    walk: Walk<'a, 'b>,
    brep: Brep,
    vertices: HashMap<Key, (VertexId, Vec3)>,
    edges: HashMap<Key, Built>,
    tolerance: f64,
}

/// The difference of two parameters, the short way round a periodic direction.
fn wrap(d: f64, period: Option<f64>) -> f64 {
    match period {
        Some(p) if p > 0.0 => d - p * (d / p).round(),
        _ => d,
    }
}

impl Builder<'_, '_> {
    fn vertex(&mut self, u: &Used) -> Result<VertexId> {
        let k = key(u.shape, &u.at);
        if let Some(&(id, _)) = self.vertices.get(&k) {
            return Ok(id);
        }
        let ShapeKind::Vertex { tolerance, point } = *self.walk.kind(u)? else {
            return Err("an edge ends in something that is not a point".to_owned());
        };
        let at = u.at.point(point);
        let id = self.brep.add_vertex(at).map_err(|e| e.to_string())?;
        self.tolerance = self.tolerance.max(tolerance * scale_of(&u.at)?);
        self.vertices.insert(k, (id, at));
        Ok(id)
    }

    fn edge(&mut self, u: &Used) -> Result<Built> {
        let k = key(u.shape, &u.at);
        if let Some(&b) = self.edges.get(&k) {
            return Ok(b);
        }
        let set = self.walk.set;
        let ShapeKind::Edge { tolerance, degenerate, ref reps } = *self.walk.kind(u)? else {
            return Err("a wire holds something that is not an edge".to_owned());
        };
        // The uses of its vertices, as the edge itself sees them: forward at the start, reversed at the end.
        let own = Used { orient: Orient::Forward, ..*u };
        let (mut start, mut end) = (None, None);
        for v in self.walk.parts(&own)? {
            match v.orient {
                Orient::Forward => start = Some(self.vertex(&v)?),
                Orient::Reversed => end = Some(self.vertex(&v)?),
                _ => {}
            }
        }
        let (Some(start), Some(end)) = (start, end) else { return Err("an edge without ends is not supported".to_owned()) };
        self.tolerance = self.tolerance.max(tolerance * scale_of(&u.at)?);
        let mut edge = None;
        if !degenerate {
            let curve = reps.iter().find_map(|r| match *r {
                EdgeRep::Curve { curve, location, first, last } => Some((curve, location, first, last)),
                _ => None,
            });
            let (curve, location, first, last) = curve.ok_or("an edge has no curve in space")?;
            let curve = set.curves.get(curve).ok_or("a curve that is not there")?;
            let at = u.at.after(set.locations.get(location).ok_or("a location that is not there")?);
            self.walk.budget.spend(curve.size())?;
            let (curve, t0, t1) = curve.kernel(first, last, &at)?;
            edge = Some(self.brep.add_edge(curve, t0, t1, start, end).map_err(|e| e.to_string())?);
        }
        let built = Built { edge, ends: [start, end] };
        self.edges.insert(k, built);
        Ok(built)
    }

    /// Where an edge goes in the parameters of a surface: its parameter curves on it, or for a plane its projection.
    fn parameters(&mut self, u: &Used, surface: usize, place: &Transform) -> Result<Vec<Vec<Vec2>>> {
        let set = self.walk.set;
        let ShapeKind::Edge { ref reps, .. } = *self.walk.kind(u)? else { return Err("not an edge".to_owned()) };
        let close = |a: &Transform| key(0, a) == key(0, place);
        let sample = |curve: &Curve, first: f64, last: f64| -> Result<Vec<Vec3>> {
            let (first, last) = (first.max(-1.0e9), last.min(1.0e9));
            let walker = curve.walker(first, last)?;
            Ok((0..=SAMPLES).map(|i| walker.point(first + (last - first) * i as f64 / SAMPLES as f64)).collect())
        };
        for rep in reps {
            if let EdgeRep::PCurve { first_curve, second, surface: s, location, first, last } = *rep {
                let at = u.at.after(set.locations.get(location).ok_or("a location that is not there")?);
                if s == surface && close(&at) {
                    let mut out = Vec::new();
                    for c in std::iter::once(first_curve).chain(second) {
                        let c = set.curves2d.get(c).ok_or("a parameter curve that is not there")?;
                        self.walk.budget.spend(c.size())?;
                        out.push(sample(c, first, last)?.into_iter().map(|p| Vec2::new(p.x, p.y)).collect());
                    }
                    return Ok(out);
                }
            }
        }
        // A plane keeps no parameter curves.
        let Some(Surface::Plane(plane)) = set.surfaces.get(surface) else { return Err("an edge has no parameter curve on its face".to_owned()) };
        for rep in reps {
            if let EdgeRep::Curve { curve, location, first, last } = *rep {
                let curve = set.curves.get(curve).ok_or("a curve that is not there")?;
                self.walk.budget.spend(curve.size())?;
                let at = u.at.after(set.locations.get(location).ok_or("a location that is not there")?);
                let to_surface = place.inverse().ok_or("a placement that cannot be undone")?.after(&at);
                let uv = sample(curve, first, last)?.into_iter().map(|p| {
                    let d = to_surface.point(p) - plane.origin;
                    Vec2::new(d.dot(plane.x), d.dot(plane.y))
                });
                return Ok(vec![uv.collect()]);
            }
        }
        Ok(vec![Vec::new()])
    }

    /// The uses of a wire joined end to end into loops, each with the signed area it encloses in the parameters.
    fn loops(mut steps: Vec<Step>, periods: (Option<f64>, Option<f64>)) -> Vec<(Vec<Step>, f64)> {
        let mut out = Vec::new();
        // Uses by the vertex they start at, the first one last.
        let mut from: HashMap<VertexId, Vec<usize>> = HashMap::new();
        for (i, s) in steps.iter().enumerate().rev() {
            from.entry(s.tail).or_default().push(i);
        }
        let mut used = vec![false; steps.len()];
        for first in 0..steps.len() {
            if used.get(first) != Some(&false) {
                continue;
            }
            let mut chain = vec![first];
            if let Some(u) = used.get_mut(first) {
                *u = true;
            }
            let mut at = first;
            while let Some(current) = steps.get(at) {
                let head = current.head;
                let end = current.uv.first().and_then(|c| c.last()).copied();
                let mut best: Option<(f64, usize, usize)> = None;
                if let Some(list) = from.get_mut(&head) {
                    // Real wires have two or three uses at a point; looking at more than a few would let a made-up
                    // one take for ever.
                    let (mut k, mut seen) = (list.len(), 0);
                    while k > 0 && seen < 8 {
                        k -= 1;
                        let Some(&i) = list.get(k) else { break };
                        if used.get(i) != Some(&false) {
                            list.remove(k);
                            continue;
                        }
                        seen += 1;
                        let Some(next) = steps.get(i) else { continue };
                        for (which, curve) in next.uv.iter().enumerate() {
                            // Not round the period: it is what tells the two sides of a seam apart. A seam's
                            // other curve is taken only when its own does not fit.
                            let gap = match (end, curve.first()) {
                                (Some(a), Some(&b)) => (a - b).norm(),
                                _ => 0.0,
                            } + if which > 0 { 1.0e-3 } else { 0.0 };
                            if best.is_none_or(|(g, _, _)| gap < g - 1.0e-12) {
                                best = Some((gap, i, which));
                            }
                        }
                    }
                }
                let Some((_, next, which)) = best else { break };
                if let Some(s) = steps.get_mut(next)
                    && which > 0
                {
                    s.uv.swap(0, which);
                }
                if let Some(u) = used.get_mut(next) {
                    *u = true;
                }
                chain.push(next);
                at = next;
            }
            let chain: Vec<Step> = chain.iter().filter_map(|&i| steps.get(i).cloned()).collect();
            let mut polygon: Vec<Vec2> = Vec::new();
            for p in chain.iter().filter_map(|s| s.uv.first()).flatten() {
                let q = match polygon.last() {
                    Some(&l) => Vec2::new(l.x + wrap(p.x - l.x, periods.0), l.y + wrap(p.y - l.y, periods.1)),
                    None => *p,
                };
                polygon.push(q);
            }
            let origin = polygon.first().copied().unwrap_or(Vec2::new(0.0, 0.0));
            let area: f64 = polygon
                .iter()
                .zip(polygon.iter().cycle().skip(1))
                .map(|(a, b)| (a.x - origin.x) * (b.y - origin.y) - (b.x - origin.x) * (a.y - origin.y))
                .sum::<f64>()
                * 0.5;
            out.push((chain, area));
        }
        steps.clear();
        out
    }

    fn face(&mut self, f: &Used) -> Result<FaceId> {
        let set = self.walk.set;
        let ShapeKind::Face { tolerance, surface, location } = *self.walk.kind(f)? else { return Err("not a face".to_owned()) };
        let index = surface;
        let surface = set.surfaces.get(index).ok_or("a surface that is not there")?;
        let place = f.at.after(set.locations.get(location).ok_or("a location that is not there")?);
        self.tolerance = self.tolerance.max(tolerance * scale_of(&f.at)?);
        let periods = surface.periods();
        let mirrored = place.determinant() < 0.0;
        let turned = (f.orient == Orient::Reversed) != mirrored;

        let mut range = UvBox::empty();
        let mut loops = Vec::new();
        // The wires as the face itself sees them.
        let own = Used { orient: Orient::Forward, ..*f };
        for wire in self.walk.parts(&own)? {
            if !matches!(self.walk.kind(&wire)?, ShapeKind::Wire) || !wire.orient.is_boundary() {
                continue;
            }
            let mut steps = Vec::new();
            for e in self.walk.parts(&wire)? {
                if !e.orient.is_boundary() {
                    continue;
                }
                let reversed = e.orient == Orient::Reversed;
                let built = self.edge(&e)?;
                let mut uv = self.parameters(&e, index, &place)?;
                for curve in &mut uv {
                    curve.iter().for_each(|&p| range.add(p));
                    if reversed {
                        curve.reverse();
                    }
                }
                // A seam has one curve for each direction: the first is for the forward use.
                if reversed && uv.len() > 1 {
                    uv.swap(0, 1);
                }
                let [a, b] = built.ends;
                let (tail, head) = if reversed { (b, a) } else { (a, b) };
                steps.push(Step { built, reversed, uv, tail, head });
            }
            loops.extend(Builder::loops(steps, periods));
        }
        if loops.is_empty() {
            return Err("a face without a boundary is not supported".to_owned());
        }

        // It is made twice: to be looked at, and for the kernel.
        self.walk.budget.spend(surface.size().saturating_mul(2))?;
        // Which way the file's face looks, at places of its boundary, to compare with the kernel's surface.
        let sheet: Sheet = surface.sheet(&range)?;
        let inside: Vec<Vec2> = loops
            .iter()
            .flat_map(|(chain, _)| chain.iter())
            .filter(|s| s.built.edge.is_some())
            .filter_map(|s| s.uv.first())
            .filter_map(|c| c.get(c.len() / 2 - usize::from(c.len() > 2)).copied())
            .take(64)
            .collect();
        let sample = inside.iter().copied().find(|&p| sheet.normal(p).is_some()).ok_or("a face has no place with a direction")?;
        let kernel = surface.kernel(&range, sample, &place)?;
        let mut votes = 0i32;
        for &uv in &inside {
            let Some(n) = sheet.normal(uv) else { continue };
            let n = if f.orient == Orient::Reversed { -n } else { n };
            let outward = place.normal(n);
            let at = place.point(sheet.point(uv));
            let Ok(params) = kernel.parameters(at, None) else { continue };
            let (Some(k), Some(outward)) = (kernel.normal(params.x, params.y), outward) else { continue };
            let along = k.dot(outward);
            if along.abs() > 0.5 {
                votes += if along > 0.0 { 1 } else { -1 };
                if votes.abs() >= 5 {
                    break;
                }
            }
        }
        if votes == 0 {
            return Err("which side of a face is outside cannot be told".to_owned());
        }

        // The outer loop first.
        let outer = loops
            .iter()
            .enumerate()
            .filter(|(_, (chain, _))| chain.iter().any(|s| s.built.edge.is_some()))
            .max_by(|a, b| a.1.1.abs().total_cmp(&b.1.1.abs()))
            .map(|(i, _)| i)
            .ok_or("a face is bounded only by points")?;
        let mut ids = Vec::new();
        let first = loops.swap_remove(outer);
        for (chain, _) in std::iter::once(first).chain(loops) {
            let mut uses: Vec<(EdgeId, bool)> = chain.iter().filter_map(|s| s.built.edge.map(|e| (e, s.reversed != turned))).collect();
            if uses.is_empty() {
                continue;
            }
            if turned {
                uses.reverse();
            }
            ids.push(self.brep.add_loop(&uses).map_err(|e| e.to_string())?);
        }
        let Some((&outer, inner)) = ids.split_first() else { return Err("a face has no boundary".to_owned()) };
        self.brep.add_face(kernel, votes > 0, outer, inner).map_err(|e| e.to_string())
    }
}

fn build(set: &ShapeSet, budget: &mut Budget, found: &Found) -> Result<Converted> {
    let walk = Walk { set, budget };
    let mut b = Builder { walk, brep: Brep::default(), vertices: HashMap::new(), edges: HashMap::new(), tolerance: 0.0 };
    let mut shells: Vec<ShellId> = Vec::new();
    for faces in &found.shells {
        let mut ids = Vec::new();
        for f in faces {
            ids.push(b.face(f)?);
        }
        shells.push(b.brep.add_shell(&ids).map_err(|e| e.to_string())?);
    }
    if found.solid {
        // The outer shell first: the one that encloses the most.
        if shells.len() > 1 {
            let volumes: Vec<(f64, ShellId)> = shells.iter().map(|&s| (mass::shell_volume(&b.brep, s).unwrap_or(0.0), s)).collect();
            if let Some(&(_, outer)) = volumes.iter().max_by(|a, b| a.0.total_cmp(&b.0)) {
                shells.retain(|&s| s != outer);
                shells.insert(0, outer);
            }
        }
        b.brep.add_solid(&shells).map_err(|e| e.to_string())?;
    }
    Ok(Converted { brep: b.brep, sheet: !found.solid, tolerance: b.tolerance })
}

/// The bodies of a shape that stands at `by`. A body that cannot be converted gives its reason.
pub(crate) fn bodies(set: &ShapeSet, by: Transform, budget: &mut Budget) -> Result<Vec<Result<Converted>>> {
    let Some(root) = set.root else { return Ok(Vec::new()) };
    let mut walk = Walk { set, budget };
    let root = walk.child(&Used { shape: 0, orient: Orient::Forward, at: by }, &root)?;
    let (mut found, mut loose) = (Vec::new(), Vec::new());
    walk.gather(root, 0, &mut found, &mut loose)?;
    for faces in walk.group(loose)? {
        found.push(Found { shells: vec![faces], solid: false });
    }
    Ok(found.iter().map(|f| build(set, budget, f)).collect())
}
