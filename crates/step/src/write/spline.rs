// SPDX-License-Identifier: MIT OR Apache-2.0
//! The arithmetic of splines the writer needs: clamping a B-spline to an interval, the lines between two rational curves as
//! one rational surface, and splines that follow a curve which is no spline.

use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::{Point3, Vec3};

/// The highest degree a ruled surface is written with.
const MAX_DEGREE: usize = 16;
/// How far (mm) the two sides of a knot may be apart for the spline to be continuous there.
const BREAK: f64 = 1.0e-7;
/// Most pieces a curve that is no spline is followed with.
const MAX_PIECES: usize = 20_000;
/// Most times one piece is halved.
const MAX_HALVINGS: u32 = 30;
/// The degree of the pieces that follow a curve: position, slope and curvature agree at both ends.
const FOLLOWING: usize = 5;

/// A control point times its weight, and the weight.
type Hom = [f64; 4];

/// A rational B-spline in one direction.
pub struct Spline {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub points: Vec<Point3>,
    pub weights: Vec<f64>,
}

/// A rational tensor-product B-spline surface; point `(i, j)` is at `i * nv + j`.
pub struct Patch {
    pub du: usize,
    pub dv: usize,
    pub ku: Vec<f64>,
    pub kv: Vec<f64>,
    pub nu: usize,
    pub nv: usize,
    pub points: Vec<Point3>,
    pub weights: Vec<f64>,
}

fn hom(p: Point3, w: f64) -> Hom {
    [p.x * w, p.y * w, p.z * w, w]
}

fn cartesian(h: &Hom) -> Point3 {
    Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3])
}

fn hom_all(points: &[Point3], weights: &[f64]) -> Vec<Hom> {
    points.iter().zip(weights).map(|(&p, &w)| hom(p, w)).collect()
}

/// Whether the knots are clamped to `[a, b]` with no interior one more often than the degree.
fn is_clamped(degree: usize, knots: &[f64], a: f64, b: f64) -> bool {
    let n = knots.len();
    if n < 2 * (degree + 1) {
        return false;
    }
    let ends = knots.iter().take(degree + 1).all(|&k| k == a) && knots.iter().skip(n - degree - 1).all(|&k| k == b);
    let inside = knots.get(degree + 1..n - degree - 1).unwrap_or_default();
    ends && inside.iter().all(|&k| k > a && k < b) && inside.windows(degree + 1).all(|w| w.first() != w.last())
}

/// The value at `args` of the polar form of the piece in span `k` (de Boor's scheme with an argument of its own on every level).
fn blossom(degree: usize, knots: &[f64], points: &[Hom], k: usize, args: &[f64]) -> Option<Hom> {
    let p = degree;
    let mut d: Vec<Hom> = points.get(k.checked_sub(p)?..=k)?.to_vec();
    for (level, &x) in (1..=p).zip(args) {
        for r in (level..=p).rev() {
            let i = k - p + r;
            let (lo, hi) = (*knots.get(i)?, *knots.get(i + p + 1 - level)?);
            let f = (x - lo) / (hi - lo);
            let before = *d.get(r - 1)?;
            for (x, b) in d.get_mut(r)?.iter_mut().zip(before) {
                *x = b * (1.0 - f) + *x * f;
            }
        }
    }
    d.get(p).copied()
}

/// The part of a spline from `a` to `b` of its domain, clamped, with the same parameters.
fn restrict(degree: usize, knots: &[f64], points: &[Hom], a: f64, b: f64) -> Result<(Vec<f64>, Vec<Hom>), String> {
    let p = degree;
    let bad = || "a spline whose knots do not fit its control points".to_string();
    if p == 0 || points.len() <= p || knots.len() != points.len() + p + 1 || !(a < b) {
        return Err(bad());
    }
    let mut points = points.to_vec();
    // Where the two sides of a knot are written apart, they must meet, and get one weight.
    let mut at = p + 1;
    while at < points.len() {
        let t = *knots.get(at).ok_or_else(bad)?;
        let run = knots.iter().skip(at).take_while(|&&k| k == t).count();
        if run > p && t > a && t < b {
            let (left, right) = (*points.get(at - 1).ok_or_else(bad)?, *points.get(at).ok_or_else(bad)?);
            if !(cartesian(&left).distance(cartesian(&right)) <= BREAK) {
                return Err("a spline with a break in it".into());
            }
            let scale = left[3] / right[3];
            points.iter_mut().skip(at).for_each(|h| h.iter_mut().for_each(|x| *x *= scale));
        }
        at += run.max(1);
    }
    let mut out = vec![a; p + 1];
    let mut at = 0;
    while let Some(&t) = knots.get(at) {
        let run = knots.iter().skip(at).take_while(|&&k| k == t).count();
        if t > a && t < b {
            out.extend(std::iter::repeat_n(t, run.min(p)));
        }
        at += run.max(1);
    }
    out.extend(std::iter::repeat_n(b, p + 1));
    let count = out.len() - p - 1;
    let mut control = Vec::with_capacity(count);
    for j in 0..count {
        // Control point j is the polar form at the knots j + 1 to j + p, of any piece it bears on.
        let (lo, hi) = (j..=j + p).filter_map(|i| Some((*out.get(i)?, *out.get(i + 1)?))).find(|(lo, hi)| lo < hi).ok_or_else(bad)?;
        let middle = 0.5 * (lo + hi);
        let k = knots.partition_point(|&k| k <= middle).checked_sub(1).ok_or_else(bad)?.clamp(p, points.len() - 1);
        let args = out.get(j + 1..j + 1 + p).ok_or_else(bad)?;
        control.push(blossom(p, knots, &points, k, args).ok_or_else(bad)?);
    }
    Ok((out, control))
}

/// A curve from `a` to `b` as a clamped spline. What is so already is left as it is written.
pub fn part(curve: &NurbsCurve, a: f64, b: f64) -> Result<Spline, String> {
    let (lo, hi) = curve.domain();
    // As the curve itself does, take what is beyond its ends to be at them.
    let (a, b) = (a.clamp(lo, hi), b.clamp(lo, hi));
    // An edge over the whole curve often says so to within a rounding.
    let slack = 1.0e-12 * (hi - lo);
    let a = if a - lo <= slack { lo } else { a };
    let b = if hi - b <= slack { hi } else { b };
    let degree = curve.degree();
    if a == lo && b == hi && is_clamped(degree, curve.knots(), lo, hi) {
        return Ok(Spline { degree, knots: curve.knots().to_vec(), points: curve.control_points().to_vec(), weights: curve.weights().to_vec() });
    }
    let (knots, control) = restrict(degree, curve.knots(), &hom_all(curve.control_points(), curve.weights()), a, b)?;
    let points = control.iter().map(cartesian).collect();
    Ok(Spline { degree, knots, points, weights: control.iter().map(|h| h[3]).collect() })
}

/// The surface clamped in both directions.
pub fn clamped(patch: Patch) -> Result<Patch, String> {
    let domain = |knots: &[f64], degree: usize, n: usize| Some((*knots.get(degree)?, *knots.get(n)?));
    let (u, v) = domain(&patch.ku, patch.du, patch.nu).zip(domain(&patch.kv, patch.dv, patch.nv)).ok_or("a spline surface without a domain")?;
    if is_clamped(patch.du, &patch.ku, u.0, u.1) && is_clamped(patch.dv, &patch.kv, v.0, v.1) {
        return Ok(patch);
    }
    let all = hom_all(&patch.points, &patch.weights);
    // Every row (along v), then every column of what that gives.
    let mut rows = Vec::new();
    let mut kv = Vec::new();
    for row in all.chunks(patch.nv) {
        let (knots, control) = restrict(patch.dv, &patch.kv, row, v.0, v.1)?;
        kv = knots;
        rows.push(control);
    }
    let nv = rows.first().map_or(0, Vec::len);
    let mut columns = Vec::new();
    let mut ku = Vec::new();
    for j in 0..nv {
        let column: Vec<Hom> = rows.iter().filter_map(|r| r.get(j).copied()).collect();
        let (knots, control) = restrict(patch.du, &patch.ku, &column, u.0, u.1)?;
        ku = knots;
        columns.push(control);
    }
    let nu = columns.first().map_or(0, Vec::len);
    let control: Vec<Hom> = (0..nu).flat_map(|i| columns.iter().filter_map(move |c| c.get(i).copied())).collect();
    let points = control.iter().map(cartesian).collect();
    Ok(Patch { du: patch.du, dv: patch.dv, ku, kv, nu, nv, points, weights: control.iter().map(|h| h[3]).collect() })
}

fn binomial(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |r, i| r * (n - i) as f64 / (i + 1) as f64)
}

/// The product of two polynomials in Bernstein form.
fn product(a: &[f64], b: &[f64]) -> Vec<f64> {
    let (m, n) = (a.len().saturating_sub(1), b.len().saturating_sub(1));
    let mut out = vec![0.0; m + n + 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            if let Some(slot) = out.get_mut(i + j) {
                *slot += binomial(m, i) * binomial(n, j) * x * y / binomial(m + n, i + j);
            }
        }
    }
    out
}

/// The Bézier pieces of a clamped spline between the `breaks`, which hold all of its interior knots.
fn pieces(degree: usize, knots: &[f64], points: &[Hom], breaks: &[f64]) -> Result<Vec<Vec<Hom>>, String> {
    let p = degree;
    let mut out = Vec::with_capacity(breaks.len());
    for w in breaks.windows(2) {
        let &[a, b] = w else { continue };
        let k = knots.partition_point(|&k| k <= a).checked_sub(1).ok_or("a knot before the first")?.clamp(p, points.len().saturating_sub(1));
        let mut piece = Vec::with_capacity(p + 1);
        for i in 0..=p {
            let args: Vec<f64> = (0..p).map(|r| if r < p - i { a } else { b }).collect();
            piece.push(blossom(p, knots, points, k, &args).ok_or("a spline whose knots do not fit its control points")?);
        }
        out.push(piece);
    }
    Ok(out)
}

/// The surface of the lines between two curves at equal parameters, exact: `u` along the curves, `v` from `low` to `high`.
///
/// With `A = a/α` and `B = b/β` the point `(1 − v)·A + v·B` is `((1 − v)·aβ + v·bα) / (αβ)`, so the product of the weights
/// is the weight of both rows. Where the weights of the two are in proportion (or there are none) the degree stays that of
/// the curves.
pub fn ruled(low: &NurbsCurve, high: &NurbsCurve) -> Result<Patch, String> {
    let (a, b) = low.domain();
    let (low, high) = (part(low, a, b)?, part(high, a, b)?);
    let proportional = low.degree == high.degree && low.knots == high.knots && {
        let ratio = high.weights.first().zip(low.weights.first()).map_or(1.0, |(h, l)| h / l);
        low.weights.iter().zip(&high.weights).all(|(l, h)| (h - l * ratio).abs() <= 1.0e-14 * h.abs())
    };
    if proportional {
        let nu = low.points.len();
        let points = low.points.iter().zip(&high.points).flat_map(|(a, b)| [*a, *b]).collect();
        let weights = low.weights.iter().flat_map(|&w| [w, w]).collect();
        return Ok(Patch { du: low.degree, dv: 1, ku: low.knots, kv: vec![0.0, 0.0, 1.0, 1.0], nu, nv: 2, points, weights });
    }
    let constant = |w: &[f64]| w.windows(2).all(|x| x.first() == x.last());
    let rational = !(constant(&low.weights) && constant(&high.weights));
    let degree = if rational { low.degree + high.degree } else { low.degree.max(high.degree) };
    if degree > MAX_DEGREE {
        return Err(format!("a ruled surface that needs a spline of degree {degree}"));
    }
    let mut breaks: Vec<f64> = low.knots.iter().chain(&high.knots).copied().filter(|&k| k >= a && k <= b).collect();
    breaks.sort_by(f64::total_cmp);
    breaks.dedup();
    // Without weights the elevation to one degree is the product with the polynomial one of the difference.
    let flat = |s: &Spline| {
        let w = if rational { s.weights.clone() } else { vec![1.0; s.weights.len()] };
        hom_all(&s.points, &w)
    };
    let below = pieces(low.degree, &low.knots, &flat(&low), &breaks)?;
    let above = pieces(high.degree, &high.knots, &flat(&high), &breaks)?;
    let mut points = Vec::new();
    let mut weights = Vec::new();
    for (i, (x, y)) in below.iter().zip(&above).enumerate() {
        let channel = |c: &[Hom], k: usize| c.iter().map(|h| h.get(k).copied().unwrap_or(1.0)).collect::<Vec<f64>>();
        let by = |own: &[Hom], other: &[Hom], other_degree: usize| -> Vec<Vec<f64>> {
            let factor = if rational { channel(other, 3) } else { vec![1.0; degree - (own.len() - 1) + 1] };
            debug_assert!(!rational || factor.len() == other_degree + 1);
            (0..4).map(|k| product(&channel(own, k), &factor)).collect()
        };
        let (first, second) = (by(x, y, high.degree), by(y, x, low.degree));
        // Each piece starts with the last point of the one before it.
        for j in usize::from(i > 0)..=degree {
            for row in [&first, &second] {
                let at = |k: usize| row.get(k).and_then(|c| c.get(j)).copied().unwrap_or(0.0);
                let h: Hom = [at(0), at(1), at(2), at(3)];
                points.push(cartesian(&h));
                weights.push(if rational { h[3] } else { 1.0 });
            }
        }
    }
    let ku = bezier_knots(&breaks, degree);
    let nu = points.len() / 2;
    Ok(Patch { du: degree, dv: 1, ku, kv: vec![0.0, 0.0, 1.0, 1.0], nu, nv: 2, points, weights })
}

/// The knots of Bézier pieces joined end to end.
fn bezier_knots(breaks: &[f64], degree: usize) -> Vec<f64> {
    let mut out = Vec::with_capacity(breaks.len() * degree + 2);
    out.extend(breaks.first().copied());
    for &b in breaks {
        out.extend(std::iter::repeat_n(b, degree));
    }
    out.extend(breaks.last().copied());
    out
}

fn evaluate(control: &[Vec3], s: f64) -> Vec3 {
    let mut b = [Vec3::ZERO; FOLLOWING + 1];
    b.iter_mut().zip(control).for_each(|(slot, c)| *slot = *c);
    for k in (1..=FOLLOWING).rev() {
        for i in 0..k {
            b[i] = b[i] * (1.0 - s) + b[i + 1] * s;
        }
    }
    b[0]
}

/// Splines of degree five over the same knots that stay within `tolerance` (mm) of curves given by their points and first two
/// derivatives, at equal parameters. `breaks` are where pieces end at least, in increasing order.
pub fn following<const N: usize>(
    breaks: &[f64],
    tolerance: f64,
    curves: impl Fn(f64) -> [[Vec3; 3]; N],
) -> Result<(Vec<f64>, [Vec<Point3>; N]), String> {
    let too_many = || format!("it cannot be followed within {tolerance:.0e} mm by {MAX_PIECES} pieces of spline");
    if breaks.len() > MAX_PIECES || breaks.len() < 2 {
        return Err(too_many());
    }
    let mut knots = Vec::new();
    let mut points: [Vec<Point3>; N] = std::array::from_fn(|_| Vec::new());
    // The pieces still to do, the first of them last.
    let mut open: Vec<(f64, f64, u32)> = breaks.windows(2).rev().filter_map(|w| Some((*w.first()?, *w.last()?, 0))).collect();
    knots.extend(breaks.first().copied());
    let mut done = 0usize;
    while let Some((a, b, depth)) = open.pop() {
        let h = b - a;
        let (from, to) = (curves(a), curves(b));
        let control: [[Vec3; FOLLOWING + 1]; N] = std::array::from_fn(|n| {
            let ([p, d, s], [q, e, t]) = (from[n], to[n]);
            [p, p + d * (h / 5.0), p + d * (2.0 * h / 5.0) + s * (h * h / 20.0), q - e * (2.0 * h / 5.0) + t * (h * h / 20.0), q - e * (h / 5.0), q]
        });
        let near = [0.15, 0.3, 0.5, 0.7, 0.85].iter().all(|&s| {
            let want = curves(a + h * s);
            control.iter().zip(&want).all(|(c, w)| evaluate(c, s).distance(w[0]) <= tolerance)
        });
        if !near {
            if depth >= MAX_HALVINGS || done + open.len() + 2 > MAX_PIECES {
                return Err(too_many());
            }
            let m = 0.5 * (a + b);
            open.push((m, b, depth + 1));
            open.push((a, m, depth + 1));
            continue;
        }
        for (all, c) in points.iter_mut().zip(&control) {
            all.extend(c.iter().skip(usize::from(done > 0)));
        }
        knots.push(b);
        done += 1;
    }
    Ok((bezier_knots(&knots, FOLLOWING), points))
}

/// The degree of what [`following`] gives.
pub const FOLLOWING_DEGREE: usize = FOLLOWING;

#[cfg(test)]
mod tests {
    use super::*;
    use nodalia_brep::Frame;
    use nodalia_brep::nurbs::NurbsSurface;

    fn surface(p: &Patch) -> NurbsSurface {
        NurbsSurface::new(p.du, p.dv, p.ku.clone(), p.kv.clone(), p.nu, p.nv, p.points.clone(), p.weights.clone()).unwrap()
    }

    fn wave(degree: usize, knots: Vec<f64>, weights: &[f64]) -> NurbsCurve {
        let n = knots.len() - degree - 1;
        let points = (0..n).map(|i| Vec3::new(i as f64, (i as f64 * 1.7).sin() * 3.0, (i as f64 * 0.9).cos())).collect();
        NurbsCurve::new(degree, knots, points, weights.iter().copied().cycle().take(n).collect()).unwrap()
    }

    #[test]
    fn the_part_of_a_spline_is_the_spline_there_clamped() {
        let unclamped = wave(3, (0..11).map(f64::from).collect(), &[1.0, 2.0, 0.5]);
        let clamped_one = wave(2, vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 3.0, 3.0, 3.0], &[1.0, 0.7]);
        for (c, a, b) in
            [(&unclamped, 3.0, 7.0), (&unclamped, 3.5, 6.25), (&clamped_one, 0.5, 2.0), (&clamped_one, 0.0, 3.0), (&clamped_one, 2.0, 2.5)]
        {
            let s = part(c, a, b).unwrap();
            assert!(is_clamped(s.degree, &s.knots, a, b), "{:?}", s.knots);
            let got = NurbsCurve::new(s.degree, s.knots, s.points, s.weights).unwrap();
            for i in 0..=40 {
                let t = a + (b - a) * f64::from(i) / 40.0;
                assert!(got.point(t).distance(c.point(t)) < 1.0e-11, "{a}..{b} at {t}");
            }
        }
        // A break cannot be written.
        let points = [0.0, 1.0, 2.0, 5.0, 6.0, 7.0].map(|x| Vec3::new(x, 0.0, 0.0)).to_vec();
        let broken = NurbsCurve::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0], points, vec![1.0; 6]).unwrap();
        assert!(part(&broken, 0.0, 2.0).is_err());
        assert!(part(&broken, 0.0, 1.0).is_ok());
    }

    #[test]
    fn an_unclamped_surface_is_clamped_in_both_directions() {
        let knots: Vec<f64> = (0..8).map(f64::from).collect();
        let points: Vec<Point3> = (0..25).map(|k| Vec3::new((k / 5) as f64, (k % 5) as f64, f64::from(k).sin())).collect();
        let weights: Vec<f64> = (0..25).map(|k| 1.0 + f64::from(k % 3) * 0.3).collect();
        let s = NurbsSurface::new(2, 2, knots.clone(), knots, 5, 5, points.clone(), weights.clone()).unwrap();
        let kn = s.knots_u().to_vec();
        let c = clamped(Patch { du: 2, dv: 2, ku: kn.clone(), kv: kn, nu: 5, nv: 5, points, weights }).unwrap();
        assert!(is_clamped(2, &c.ku, 2.0, 5.0) && is_clamped(2, &c.kv, 2.0, 5.0));
        let c = surface(&c);
        for i in 0..=10 {
            for j in 0..=10 {
                let (u, v) = (2.0 + 0.3 * f64::from(i), 2.0 + 0.3 * f64::from(j));
                assert!(c.point(u, v).distance(s.point(u, v)) < 1.0e-11);
            }
        }
    }

    #[test]
    fn lines_between_two_curves_are_one_surface_exactly() {
        let knots = vec![0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0];
        let cubic = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let lift = |c: NurbsCurve| {
            let points = c.control_points().iter().map(|p| *p + Vec3::new(0.0, 0.0, 5.0)).collect();
            NurbsCurve::new(c.degree(), c.knots().to_vec(), points, c.weights().to_vec()).unwrap()
        };
        let cases = [
            // No weights, two degrees.
            (wave(2, knots.clone(), &[1.0]), lift(wave(3, cubic.clone(), &[1.0])), 3),
            // Weights in proportion.
            (wave(2, knots.clone(), &[1.0, 0.5]), lift(wave(2, knots.clone(), &[2.0, 1.0])), 2),
            // Weights of their own: the degrees add up.
            (wave(2, knots.clone(), &[1.0, 0.5]), lift(wave(3, cubic, &[1.0, 3.0, 0.2])), 5),
        ];
        for (low, high, degree) in cases {
            let p = ruled(&low, &high).unwrap();
            assert_eq!(p.du, degree);
            let s = surface(&p);
            for i in 0..=25 {
                for j in 0..=4 {
                    let (u, v) = (f64::from(i) / 25.0, f64::from(j) / 4.0);
                    let want = low.point(u) * (1.0 - v) + high.point(u) * v;
                    assert!(s.point(u, v).distance(want) < 1.0e-11, "degree {degree} at {u}, {v}");
                }
            }
        }
    }

    #[test]
    fn a_curve_is_followed_within_the_tolerance() {
        let f = Frame::WORLD;
        let helix = |t: f64| {
            let (s, c) = t.sin_cos();
            [[f.origin + Vec3::new(7.0 * c, 7.0 * s, 0.4 * t), Vec3::new(-7.0 * s, 7.0 * c, 0.4), Vec3::new(-7.0 * c, -7.0 * s, 0.0)]]
        };
        let (knots, [points]) = following(&[0.0, 3.0, 10.0], 1.0e-8, helix).unwrap();
        let n = points.len();
        let curve = NurbsCurve::new(FOLLOWING_DEGREE, knots, points, vec![1.0; n]).unwrap();
        for i in 0..=1000 {
            let t = 0.01 * f64::from(i);
            assert!(curve.point(t).distance(helix(t)[0][0]) < 2.0e-8, "at {t}");
        }
        assert!(following(&[0.0, 1.0e7], 1.0e-8, helix).is_err());
    }
}
