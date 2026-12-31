// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mass properties: volume, surface area and centroid of a solid, from its boundary.
//!
//! Every quantity is a surface integral over the faces (volume and the first moments by the
//! divergence theorem, with `F = p/3` and `F = ½ pᵢ² eᵢ`), and every surface integral over a
//! trimmed face is turned into a line integral over its boundary by Green's theorem in the
//! face's `(u, v)` plane:
//!
//! ```text
//!   ∬_D g du dv = ∮_∂D P du,        P(u, v) = −∫_{v₀}^{v} g(u, s) ds
//! ```
//!
//! The inner integral is exact for the plane, cylinder, cone and extruded spline, whose integrands are polynomials in `v`, and a composite
//! 8-point Gauss–Legendre rule with a panel per `π/4` for the sphere and torus. The outer integral runs along the true edge curves, panel by panel, 8 points per
//! panel (cut finer where an edge passes near a pole), so no boundary is approximated by a polygon: for analytic faces the results are exact
//! to rounding (`~1e-13` relative in the tests). A loop that closes or passes through a pole adds the
//! horizontal run along the pole.
//!
//! `u′` along an edge comes from solving `γ′ = Sᵤ u′ + Sᵥ v′` in the least-squares sense, so an
//! edge through a singular point of the parametrisation is reported instead of integrated, and so is
//! one that reaches a pole along anything but a meridian. The piece of a meridian next to a pole has `u′ = 0`.
//!
//! Faces on NURBS surfaces are integrated the same way with a rule that is refined until it agrees with itself (`free`).
//!
//! [`solid_inertia`] has the second moments too, about the centroid.

use crate::curve::Curve;
use crate::error::{BrepError, Result};
use crate::math::{Vec2, Vec3};
use crate::quad::rule8;
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::topology::{Brep, FaceId, LoopId, ShellId, SolidId};
use crate::uv::{loop_points, loop_uv};
use std::f64::consts::FRAC_PI_4;

mod free;

/// Where the two points of the Gauss–Legendre rule of degree three are.
const FRAC_1_SQRT_3: f64 = 0.577_350_269_189_625_8;

/// Chord used to cut loops into the sample points that establish their parameter-space winding.
const OUTLINE_CHORD: f64 = 1.0e-2;
/// How far (radians) an edge may stray from its meridian next to a pole.
const MERIDIAN_TOLERANCE: f64 = 1.0e-6;
/// The longest piece of an edge integrated by one rule, as a share of its distance from the axis of a surface with poles.
const AXIS_SHARE: f64 = 0.7;
/// The longest arc of a circle or an ellipse (rad) integrated by one rule: what is integrated turns at most a few times as
/// fast as the arc itself, and the rule is exact to rounding over that length.
const LONGEST_ARC: f64 = 0.6;
/// Panels of the inner integral on every piece of a revolved spline.
const SPLINE_PANELS: usize = 4;
/// Parts of a smooth piece of an edge of a ruled surface, each integrated by one rule.
const RULED_PARTS: usize = 4;
/// Most times a panel is halved to get there.
const MAX_HALVINGS: usize = 32;
/// Components of the integrated quantity: volume, area, first moments `x`, `y`, `z` and second moments `xx`, `yy`, `zz`,
/// `xy`, `yz`, `zx` (zero unless they are asked for).
const N: usize = 11;

/// The point the moments are about, and whether the second ones are wanted.
struct Gauge {
    about: Vec3,
    second: bool,
}

const FIRST: Gauge = Gauge { about: Vec3::ZERO, second: false };

/// Add `weight` times what is integrated at the point `p` with the normal `n = Sᵤ × Sᵥ`.
fn integrand(sum: &mut [f64; N], weight: f64, p: Vec3, n: Vec3, gauge: &Gauge) {
    let q = p - gauge.about;
    let (x, y, z) = (0.5 * q.x * q.x * n.x, 0.5 * q.y * q.y * n.y, 0.5 * q.z * q.z * n.z);
    let g = [q.dot(n) / 3.0, n.norm(), x, y, z];
    for (slot, gi) in sum.iter_mut().zip(g) {
        *slot += weight * gi;
    }
    if gauge.second {
        const T: f64 = 2.0 / 3.0;
        for (slot, gi) in sum.iter_mut().skip(5).zip([T * q.x * x, T * q.y * y, T * q.z * z, x * q.y, y * q.z, z * q.x]) {
            *slot += weight * gi;
        }
    }
}

/// Integrals over one face; see [`face_integrals`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceIntegrals {
    /// The face's contribution to the enclosed volume (divergence theorem with the outward normal).
    pub volume: f64,
    pub area: f64,
    /// The face's contribution to `∫ p dV`.
    pub moment: Vec3,
}

/// Volume, area and centroid of a solid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    pub volume: f64,
    /// Total surface area, including the walls of voids.
    pub area: f64,
    pub centroid: Vec3,
}

/// The line `S(u, s) = q + s·d` of a ruled surface at longitude `u`, and the normal `Sᵤ × Sᵥ = n₀ + s·n₁` along it.
struct Ruling {
    q: Vec3,
    d: Vec3,
    n0: Vec3,
    n1: Vec3,
}

fn ruling(surface: &Surface, u: f64) -> Option<Ruling> {
    let radial = |f: &crate::math::Frame| {
        let (s, c) = u.sin_cos();
        f.x * c + f.y * s
    };
    Some(match surface {
        Surface::Plane(p) => Ruling { q: p.frame.origin + p.frame.x * u, d: p.frame.y, n0: p.frame.z, n1: Vec3::ZERO },
        Surface::Cylinder(c) => {
            let out = radial(&c.frame) * c.radius;
            Ruling { q: c.frame.origin + out, d: c.frame.z, n0: out, n1: Vec3::ZERO }
        }
        Surface::Cone(c) => {
            let out = radial(&c.frame) * c.tan();
            Ruling { q: c.frame.origin, d: c.frame.z + out, n0: Vec3::ZERO, n1: out - c.frame.z * (c.tan() * c.tan()) }
        }
        Surface::Extrusion(e) => {
            let (along, up) = e.partials(u, 0.0);
            Ruling { q: e.point(u, 0.0), d: up, n0: along.cross(up), n1: Vec3::ZERO }
        }
        _ => return None,
    })
}

/// `P(u, v) = −∫_{v0}^{v} g(u, s) ds` for every component.
fn antiderivative(surface: &Surface, u: f64, v: f64, v0: f64, gauge: &Gauge) -> [f64; N] {
    let mut acc = [0.0; N];
    let mut add = |weight: f64, q: Vec3, n: Vec3| integrand(&mut acc, -weight, q, n, gauge);
    let span = v - v0;
    if let Some(r) = ruling(surface, u) {
        // Of degree three in `s` at most (a face stays on one nappe of a cone), which two points integrate exactly.
        let (half, mid) = (0.5 * span, 0.5 * (v0 + v));
        if gauge.second {
            // And of degree four with the second moments.
            for (x, w) in rule8().nodes.iter().zip(&rule8().weights) {
                add(w * half, r.q + r.d * (mid + half * x), r.n0 + r.n1 * (mid + half * x));
            }
            return acc;
        }
        for s in [mid - half * FRAC_1_SQRT_3, mid + half * FRAC_1_SQRT_3] {
            add(half, r.q + r.d * s, r.n0 + r.n1 * s);
        }
        return acc;
    }
    // Where the rule starts again, from v0 to v.
    let mut stops = vec![v0];
    if let Surface::Revolution(r) = surface {
        // The pieces of the spline, every one of them in parts.
        let mut ends = r.base.breaks(v0, v);
        if span < 0.0 {
            ends.reverse();
        }
        for to in ends.into_iter().chain([v]) {
            let from = stops[stops.len() - 1];
            stops.extend((1..=SPLINE_PANELS).map(|k| from + (to - from) * k as f64 / SPLINE_PANELS as f64));
        }
    } else {
        let panels = match surface {
            Surface::Sphere(_) | Surface::Torus(_) => ((span.abs() / FRAC_PI_4).ceil() as usize).clamp(1, 4096),
            // The normal turns along a line, and its length is what the area is made of.
            Surface::Ruled(_) | Surface::Helicoid(_) => 2,
            _ => 1,
        };
        stops.extend((1..=panels).map(|k| v0 + span * k as f64 / panels as f64));
    }
    let rule = rule8();
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (half, mid) = (0.5 * (b - a), 0.5 * (a + b));
        for (x, w) in rule.nodes.iter().zip(&rule.weights) {
            let s = mid + half * x;
            let (su, sv) = surface.partials(u, s);
            add(w * half, surface.point(u, s), su.cross(sv));
        }
    }
    acc
}

/// The panel `(a, b)` cut into pieces that are short compared with their distance from the axis of a surface with
/// poles, in the order they are run through. Near a pole the longitude turns so fast that the rule cannot follow it over a longer piece.
fn clear_of_axis(surface: &Surface, curve: &Curve, a: f64, b: f64, dir: f64) -> Vec<(f64, f64)> {
    let Some(frame) = surface.frame().filter(|_| !surface.singular_v().is_empty()) else { return vec![(a, b)] };
    let from_axis = |t: f64| {
        let q = frame.to_local(curve.point(t));
        q.x.hypot(q.y)
    };
    let (mut open, mut out) = (vec![(a, b, 0)], Vec::new());
    while let Some((a, b, depth)) = open.pop() {
        let mid = 0.5 * (a + b);
        let length = curve.point(a).distance(curve.point(mid)) + curve.point(mid).distance(curve.point(b));
        if depth >= MAX_HALVINGS || length <= AXIS_SHARE * from_axis(a).min(from_axis(mid)).min(from_axis(b)) {
            out.push((a, b));
        } else if dir > 0.0 {
            open.extend([(mid, b, depth + 1), (a, mid, depth + 1)]);
        } else {
            open.extend([(a, mid, depth + 1), (mid, b, depth + 1)]);
        }
    }
    out
}

/// The panel `(a, b)` of an edge of a ruled surface cut where the pieces of the surface's curves end, and each part into
/// [`RULED_PARTS`]: the edge may be a straight line where the lines of the surface lead to a curve that turns.
fn by_pieces(surface: &Surface, curve: &Curve, a: f64, b: f64, dir: f64) -> Result<Vec<(f64, f64)>> {
    let Surface::Ruled(s) = surface else { return Ok(vec![(a, b)]) };
    let u = |t: f64| surface.parameters(curve.point(t), None).map(|q| q.x);
    let (from, to) = (u(a)?, u(b)?);
    let mut stops = vec![a, b];
    for piece in s.low().pieces().iter().skip(1) {
        if (piece.from - from) * (piece.from - to) < 0.0 {
            let (mut lo, mut hi) = (a, b);
            for _ in 0..MAX_HALVINGS {
                let mid = 0.5 * (lo + hi);
                if (u(mid)? - piece.from) * (from - piece.from) > 0.0 { lo = mid } else { hi = mid }
            }
            stops.push(0.5 * (lo + hi));
        }
    }
    stops.sort_by(f64::total_cmp);
    let part = |w: &[f64], k: usize| w[0] + (w[1] - w[0]) * k as f64 / RULED_PARTS as f64;
    let mut out: Vec<(f64, f64)> = stops.windows(2).flat_map(|w| (0..RULED_PARTS).map(move |k| (part(w, k), part(w, k + 1)))).collect();
    if dir < 0.0 {
        out.reverse();
    }
    Ok(out)
}

/// `u′` where `u` is the angle about an axis, from the point of the edge itself: in a file an edge can be a little off its
/// surface, and seen from there `Sᵤ` is longer or shorter than what the edge moves by.
fn turning(surface: &Surface, p: Vec3, d: Vec3) -> Option<f64> {
    let (Surface::Cylinder(Cylinder { frame, .. })
    | Surface::Cone(Cone { frame, .. })
    | Surface::Sphere(Sphere { frame, .. })
    | Surface::Torus(Torus { frame, .. })) = surface
    else {
        return None;
    };
    let q = frame.to_local(p);
    let r2 = q.x * q.x + q.y * q.y;
    (r2 > 0.0).then(|| (q.x * frame.y.dot(d) - q.y * frame.x.dot(d)) / r2)
}

fn loop_integral(brep: &Brep, surface: &Surface, loop_id: LoopId, same_sense: bool, gauge: &Gauge) -> Result<[f64; N]> {
    if let Surface::Nurbs(patch) = surface {
        return free::loop_integral(brep, surface, patch, loop_id, same_sense, gauge);
    }
    let pts = loop_points(brep, loop_id, OUTLINE_CHORD)?;
    let outline = loop_uv(surface, &pts, same_sense)?;
    let first = *outline.points.first().ok_or_else(|| BrepError::degenerate("empty loop"))?;
    let v0 = first.y;
    // Where the loop leaves every sample, and whether the sample is a pole.
    let mut leaves: Vec<(Vec2, bool)> = vec![(first, false); pts.len()];
    for (k, (&uv, &i)) in outline.points.iter().zip(&outline.source).enumerate() {
        if let Some(slot) = leaves.get_mut(i) {
            *slot = (uv, k > 0 && outline.source.get(k - 1) == Some(&i));
        }
    }
    let mut sample = 0;
    let mut total = [0.0; N];
    let rule = rule8();
    for &c in &brep.loop_(loop_id)?.coedges {
        let co = brep.coedge(c)?;
        let edge = brep.edge(co.edge)?;
        let ts = edge.curve.sample_params(edge.t0, edge.t1, OUTLINE_CHORD)?;
        // Where a surface has no poles, the rule follows an arc over several samples as well as over one.
        let conic = matches!(edge.curve, Curve::Circle(_) | Curve::Ellipse(_)) && surface.singular_v().is_empty();
        let samples = if conic { ((LONGEST_ARC * (ts.len() - 1) as f64 / (edge.t1 - edge.t0)) as usize).max(1) } else { 1 };
        let mut panels: Vec<(f64, f64, usize)> = Vec::new();
        let mut at = 0;
        while at + 1 < ts.len() {
            let to = (at + samples).min(ts.len() - 1);
            panels.push((ts[at], ts[to], to - at));
            at = to;
        }
        let dir = if co.reversed {
            panels.reverse();
            -1.0
        } else {
            1.0
        };
        for (a, b, samples) in panels {
            // The panels of the loop run from sample to sample, in the same order.
            let Some(&(from, from_pole)) = leaves.get(sample) else {
                return Err(BrepError::topology("a loop and its samples do not match"));
            };
            sample += samples;
            let along_meridian = from_pole || leaves.get(sample % leaves.len()).is_some_and(|l| l.1);
            let mut last = from;
            let pieces = match surface {
                _ if along_meridian => vec![(a, b)],
                Surface::Ruled(_) => by_pieces(surface, &edge.curve, a, b, dir)?,
                _ => clear_of_axis(surface, &edge.curve, a, b, dir),
            };
            let nodes = pieces.iter().flat_map(|&(a, b)| {
                let (half, mid) = (0.5 * (b - a), 0.5 * (a + b));
                rule.nodes.iter().zip(&rule.weights).map(move |(x, w)| (mid + half * x, w * half))
            });
            for (t, weight) in nodes {
                let p = edge.curve.point(t);
                let d = edge.curve.derivative(t);
                let uv = surface.parameters(p, Some(last))?;
                last = uv;
                if along_meridian {
                    if (uv.x - from.x).abs() > MERIDIAN_TOLERANCE {
                        return Err(BrepError::unsupported("an edge reaches a pole of its surface other than along a meridian"));
                    }
                    // The outline has the pole at this very longitude, so the piece adds nothing. What `u′` would
                    // say next to the pole is the rounding of the point divided by its distance from the axis.
                    continue;
                }
                let (su, sv) = surface.partials(uv.x, uv.y);
                let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
                let det = e * g - f * f;
                if !(det > 1.0e-20 * e * g) || !det.is_finite() {
                    return Err(BrepError::degenerate("an edge passes through a singular point of its surface"));
                }
                let du = turning(surface, p, d).unwrap_or((g * su.dot(d) - f * sv.dot(d)) / det);
                let pv = antiderivative(surface, uv.x, uv.y, v0, gauge);
                for (slot, pi) in total.iter_mut().zip(pv) {
                    *slot += pi * du * weight * dir;
                }
            }
        }
    }
    let closing = outline.closure.map(|c| (Vec2::new(c.first_unwrapped.x, c.v_pole), Vec2::new(first.x, c.v_pole)));
    for (from, to) in outline.pole_runs().chain(closing) {
        for (k, slot) in total.iter_mut().enumerate().take(if gauge.second { N } else { 5 }) {
            *slot += rule.composite(from.x, to.x, 8, |u| antiderivative(surface, u, from.y, v0, gauge)[k]);
        }
    }
    Ok(total)
}

fn face_total(brep: &Brep, face: FaceId, gauge: &Gauge) -> Result<[f64; N]> {
    let f = brep.face(face)?;
    let mut total = [0.0; N];
    for l in brep.face_loops(face)? {
        let part = loop_integral(brep, &f.surface, l, f.same_sense, gauge)?;
        for (slot, p) in total.iter_mut().zip(part) {
            *slot += p;
        }
    }
    if total.iter().any(|x| !x.is_finite()) {
        return Err(BrepError::NonFinite("a face integral".into()));
    }
    Ok(total)
}

/// The volume, area and first-moment contributions of one face.
pub fn face_integrals(brep: &Brep, face: FaceId) -> Result<FaceIntegrals> {
    let total = face_total(brep, face, &FIRST)?;
    let sign = if brep.face(face)?.same_sense { 1.0 } else { -1.0 };
    Ok(FaceIntegrals { volume: total[0], area: sign * total[1], moment: Vec3::new(total[2], total[3], total[4]) })
}

/// The signed volume enclosed by a shell: positive for an outer shell, negative for a void.
pub fn shell_volume(brep: &Brep, shell: ShellId) -> Result<f64> {
    let mut v = 0.0;
    for &f in &brep.shell(shell)?.faces {
        v += face_integrals(brep, f)?.volume;
    }
    Ok(v)
}

/// Volume, area and centroid of a solid (void shells subtract).
pub fn solid_properties(brep: &Brep, solid: SolidId) -> Result<MassProperties> {
    let (mut volume, mut area, mut moment) = (0.0, 0.0, Vec3::ZERO);
    // About the middle of it all: where faces do not quite meet, as in files, what is missing between them counts
    // times its distance from here.
    let middle = brep.vertex_bounds().map_or(Vec3::ZERO, |(lo, hi)| (lo + hi) * 0.5);
    let gauge = Gauge { about: middle, second: false };
    for &s in &brep.solid(solid)?.shells {
        for &f in &brep.shell(s)?.faces {
            let total = face_total(brep, f, &gauge)?;
            volume += total[0];
            area += if brep.face(f)?.same_sense { total[1] } else { -total[1] };
            moment += Vec3::new(total[2], total[3], total[4]);
        }
    }
    if volume.abs() < 1.0e-300 {
        return Err(BrepError::degenerate("the solid has no volume, so it has no centroid"));
    }
    Ok(MassProperties { volume, area, centroid: middle + moment / volume })
}

/// The second moments of a solid of density one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inertia {
    pub mass: MassProperties,
    /// `∫ rᵢ rⱼ dV` with `r` from the centroid, along x, y and z.
    pub second: [[f64; 3]; 3],
}

impl Inertia {
    /// The inertia tensor about the centroid, `∫ (r² δᵢⱼ − rᵢ rⱼ) dV`: moments on the diagonal, products with their sign.
    pub fn tensor(&self) -> [[f64; 3]; 3] {
        let s = &self.second;
        let trace = s[0][0] + s[1][1] + s[2][2];
        std::array::from_fn(|i| std::array::from_fn(|j| if i == j { trace - s[i][j] } else { -s[i][j] }))
    }

    /// The moments of inertia about the three principal axes through the centroid, the least first.
    pub fn principal(&self) -> [f64; 3] {
        let mut a = self.tensor();
        // Jacobi's rotations: a few rounds take a symmetric matrix of three rows to its diagonal.
        for _ in 0..12 {
            for (p, q) in [(0, 1), (0, 2), (1, 2)] {
                if a[p][q].abs() <= f64::MIN_POSITIVE {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + theta.hypot(1.0));
                let c = 1.0 / t.hypot(1.0);
                let s = t * c;
                for row in &mut a {
                    (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
                }
                let (from, to) = (a[p], a[q]);
                a[p] = [0, 1, 2].map(|k| c * from[k] - s * to[k]);
                a[q] = [0, 1, 2].map(|k| s * from[k] + c * to[k]);
            }
        }
        let mut out = [a[0][0], a[1][1], a[2][2]];
        out.sort_by(f64::total_cmp);
        out
    }
}

/// Volume, area, centroid and second moments of a solid.
pub fn solid_inertia(brep: &Brep, solid: SolidId) -> Result<Inertia> {
    let mass = solid_properties(brep, solid)?;
    let gauge = Gauge { about: mass.centroid, second: true };
    let mut sum = [0.0; N];
    for &s in &brep.solid(solid)?.shells {
        for &f in &brep.shell(s)?.faces {
            for (slot, x) in sum.iter_mut().zip(face_total(brep, f, &gauge)?) {
                *slot += x;
            }
        }
    }
    let [.., xx, yy, zz, xy, yz, zx] = sum;
    Ok(Inertia { mass, second: [[xx, xy, zx], [xy, yy, yz], [zx, yz, zz]] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{Circle, Line};
    use crate::math::Frame;
    use std::f64::consts::TAU;

    /// As in files: rims drawn a little larger than the round face they bound. Its angle still goes round once.
    #[test]
    fn edges_off_a_cylinder_cover_the_whole_of_it() {
        let (r, drawn, h) = (2.0, 2.05, 100.0);
        let mut b = Brep::new();
        let rims = [0.0, h].map(|z| {
            let v = b.add_vertex(Vec3::new(drawn, 0.0, z)).unwrap();
            let circle = Circle::new(Frame { origin: Vec3::new(0.0, 0.0, z), ..Frame::WORLD }, drawn).unwrap();
            (v, b.add_edge(Curve::Circle(circle), 0.0, TAU, v, v).unwrap())
        });
        let (line, length) = Line::through(Vec3::new(drawn, 0.0, 0.0), Vec3::new(drawn, 0.0, h)).unwrap();
        let seam = b.add_edge(Curve::Line(line), 0.0, length, rims[0].0, rims[1].0).unwrap();
        let l = b.add_loop(&[(rims[0].1, false), (seam, false), (rims[1].1, true), (seam, true)]).unwrap();
        let f = b.add_face(Surface::Cylinder(Cylinder::new(Frame::WORLD, r).unwrap()), true, l, &[]).unwrap();
        let area = face_integrals(&b, f).unwrap().area;
        assert!((area - TAU * r * h).abs() < 1.0e-10 * area, "{area}");
    }
}
