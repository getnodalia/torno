// SPDX-License-Identifier: MIT OR Apache-2.0
//! The space curve in which two cylinders, or a cylinder and a sphere, meet: a curve of degree four with a smooth
//! closed-form parametrisation.
//!
//! Both pairs have a direction `n` in which each surface only says how far it is across: at `x` along `n`, the
//! other coordinate `y` of a point of the surface satisfies `y² = gain·(x − lo)·(hi − x)` (a cylinder of
//! radius `r` whose axis is at `x = d` has `lo = d − r`, `hi = d + r`), or `y² = gain·(x − lo)` (a sphere, once
//! the cylinder's equation is taken off its own). That is an [`Extent`]. The curve is the set of
//! points `origin + x·n + y₁·u + y₂·v` that satisfy both, and it lives where both squares are positive:
//!
//! * one extent strictly inside the other (a drill right through a larger pipe): `x = mid + half·cos s` runs over
//!   the whole of the narrower one, whose own root is `half·sin s`, and the other root never vanishes. That gives
//!   two separate closed curves, one for each sign ([`Quartic::ring`]);
//! * extents that overlap in part (axes too far apart for that): `x = mid + half·cos 2s` over the part they
//!   share. The end `x − lo = 2·half·cos²s` belongs to one surface and `hi − x = 2·half·sin²s` to the other, so the
//!   roots are `cos s` and `sin s` times something that never vanishes: one closed curve ([`Quartic::bite`]).
//!
//! When the extents begin together the curve crosses itself where they do: with `x = lo + 2·half·cos²s` the factor
//! `x − lo` belongs to both roots, which are `cos s` and `sin 2s` times something that never vanishes
//! ([`Quartic::eight`]). It passes the crossing twice, at `s = π/2` and `3π/2`, on two smooth ways.
//!
//! No form has a singular point: the speed is positive everywhere and all derivatives exist. Both have
//! period `2π`.

use crate::error::{BrepError, Result};
use crate::math::{Point3, Vec3};
use std::f64::consts::{PI, TAU};

/// The most derivatives [`Quartic::derivatives`] computes, the point itself included.
const MAX_ORDER: usize = 16;
/// The equal steps a whole turn is cut into before anything looks for a feature of the curve between them.
const STEPS: usize = 32;

/// The square of a coordinate of a surface as a function of the common one: `gain·(x − lo)·(hi − x)`, without the last
/// factor when there is no `hi`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    pub gain: f64,
    pub lo: f64,
    pub hi: Option<f64>,
}

/// The directions of the three coordinates and where all are zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    pub origin: Point3,
    /// Of the common coordinate `x`: a unit vector.
    pub n: Vec3,
    /// Of the roots of the first and the second extent: normal to `n`, independent, of any length.
    pub u: Vec3,
    pub v: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Wave {
    One,
    Cos,
    Sin,
    /// Of twice the parameter.
    Double,
}

/// `amp · wave(s) · √((x − lo)(hi − x))`, without the factors that are not there.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Root {
    amp: f64,
    wave: Wave,
    lo: Option<f64>,
    hi: Option<f64>,
}

/// See the [module documentation](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quartic {
    axes: Axes,
    /// `x = mid + half·cos(rate·s)`.
    mid: f64,
    half: f64,
    rate: f64,
    roots: [Root; 2],
}

impl Root {
    /// What is under the square root at `x`.
    fn square(&self, x: f64) -> f64 {
        self.lo.map_or(1.0, |lo| x - lo) * self.hi.map_or(1.0, |hi| hi - x)
    }

    fn at(&self, s: f64, x: f64) -> f64 {
        let wave = match self.wave {
            Wave::One => 1.0,
            Wave::Cos => s.cos(),
            Wave::Sin => s.sin(),
            Wave::Double => (2.0 * s).sin(),
        };
        self.amp * wave * self.square(x).max(0.0).sqrt()
    }
}

/// The Taylor coefficients of `cos(rate·s)` (or of the sine) at `s`.
fn wave<const N: usize>(s: f64, rate: f64, quarter: usize) -> [f64; N] {
    let mut out = [0.0; N];
    let mut scale = 1.0;
    for (k, slot) in out.iter_mut().enumerate() {
        if k > 0 {
            scale *= rate / k as f64;
        }
        let (sin, cos) = (rate * s).sin_cos();
        *slot = scale
            * match (k + quarter) % 4 {
                0 => cos,
                1 => -sin,
                2 => -cos,
                _ => sin,
            };
    }
    out
}

fn times<const N: usize>(a: &[f64; N], b: &[f64; N]) -> [f64; N] {
    std::array::from_fn(|k| (0..=k).map(|j| a[j] * b[k - j]).sum())
}

fn root<const N: usize>(q: &[f64; N]) -> [f64; N] {
    let mut r = [0.0; N];
    r[0] = q[0].max(0.0).sqrt();
    for k in 1..N {
        let cross: f64 = (1..k).map(|j| r[j] * r[k - j]).sum();
        r[k] = (q[k] - cross) / (2.0 * r[0]);
    }
    r
}

impl Quartic {
    /// The curve over the whole of the first extent, on the side of the second root that has the sign of `side`.
    /// The first extent must lie inside the second.
    pub fn ring(axes: Axes, first: Extent, second: Extent, side: f64) -> Result<Quartic> {
        let hi = first.hi.ok_or_else(|| BrepError::invalid("the inner extent of a ring must be bounded"))?;
        let half = 0.5 * (hi - first.lo);
        let roots = [
            Root { amp: first.gain.sqrt() * half, wave: Wave::Sin, lo: None, hi: None },
            Root { amp: second.gain.sqrt().copysign(side), wave: Wave::One, lo: Some(second.lo), hi: second.hi },
        ];
        if !(second.lo < first.lo && second.hi.is_none_or(|h| h > hi)) {
            return Err(BrepError::degenerate("the inner extent of a ring must lie inside the outer one"));
        }
        Quartic { axes, mid: 0.5 * (first.lo + hi), half, rate: 1.0, roots }.checked()
    }

    /// The one closed curve over the part two extents share, when it begins with the first and ends with the second.
    pub fn bite(axes: Axes, first: Extent, second: Extent) -> Result<Quartic> {
        let hi = second.hi.ok_or_else(|| BrepError::invalid("the extent that ends a bite must be bounded"))?;
        let half = 0.5 * (hi - first.lo);
        if !(second.lo < first.lo && first.hi.is_none_or(|h| h > hi)) {
            return Err(BrepError::degenerate("the extents of a bite must overlap in part"));
        }
        let amp = |e: &Extent| (e.gain * 2.0 * half).sqrt();
        let roots = [
            Root { amp: amp(&first), wave: Wave::Cos, lo: None, hi: first.hi },
            Root { amp: amp(&second), wave: Wave::Sin, lo: Some(second.lo), hi: None },
        ];
        Quartic { axes, mid: 0.5 * (first.lo + hi), half, rate: 2.0, roots }.checked()
    }

    /// The curve of two extents that begin together, the second of which ends first: a figure of eight.
    pub(crate) fn eight(axes: Axes, first: Extent, second: Extent) -> Result<Quartic> {
        let hi = second.hi.ok_or_else(|| BrepError::invalid("the inner extent of a figure of eight must be bounded"))?;
        let half = 0.5 * (hi - second.lo);
        if first.hi.is_none_or(|h| h <= hi) {
            return Err(BrepError::degenerate("the inner extent of a figure of eight must end inside the outer one"));
        }
        let roots = [
            Root { amp: (first.gain * 2.0 * half).sqrt(), wave: Wave::Cos, lo: None, hi: first.hi },
            Root { amp: second.gain.sqrt() * half, wave: Wave::Double, lo: None, hi: None },
        ];
        Quartic { axes, mid: 0.5 * (second.lo + hi), half, rate: 2.0, roots }.checked()
    }

    /// The two parameters of the point where the curve crosses itself, if it does.
    pub(crate) fn crossing(&self) -> Option<[f64; 2]> {
        (self.roots[1].wave == Wave::Double).then_some([0.5 * PI, 1.5 * PI])
    }

    fn checked(self) -> Result<Quartic> {
        let a = &self.axes;
        let numbers = [self.mid, self.half, self.roots[0].amp, self.roots[1].amp];
        if !(a.origin.is_finite() && a.n.is_finite() && a.u.is_finite() && a.v.is_finite() && numbers.iter().all(|x| x.is_finite())) {
            return Err(BrepError::non_finite("space curve of degree four"));
        }
        if !(self.half > 0.0 && self.half <= crate::curve::MAX_SIZE) || a.u.cross(a.v).norm() == 0.0 {
            return Err(BrepError::degenerate("a space curve of degree four without extent"));
        }
        Ok(self)
    }

    /// The curve in another place, with the same parameters.
    pub(crate) fn moved(&self, by: &crate::math::Transform) -> Quartic {
        let a = &self.axes;
        Quartic { axes: Axes { origin: by.point(a.origin), n: by.vector(a.n), u: by.vector(a.u), v: by.vector(a.v) }, ..*self }
    }

    /// The period of the parametrisation.
    pub fn period(&self) -> f64 {
        TAU
    }

    pub fn point(&self, s: f64) -> Point3 {
        let x = self.mid + self.half * (self.rate * s).cos();
        let a = &self.axes;
        a.origin + a.n * x + a.u * self.roots[0].at(s, x) + a.v * self.roots[1].at(s, x)
    }

    fn taylor<const N: usize>(&self, s: f64) -> [Vec3; N] {
        let mut x = wave::<N>(s, self.rate, 0).map(|c| self.half * c);
        x[0] += self.mid;
        let y = self.roots.map(|r| {
            let factor = |edge: Option<f64>, sign: f64| {
                edge.map(|e| {
                    let mut f = x.map(|c| sign * c);
                    f[0] -= sign * e;
                    f
                })
            };
            let square = match (factor(r.lo, 1.0), factor(r.hi, -1.0)) {
                (Some(a), Some(b)) => Some(times(&a, &b)),
                (a, b) => a.or(b),
            };
            let swing = match r.wave {
                Wave::One => None,
                Wave::Cos => Some(wave::<N>(s, 1.0, 0)),
                Wave::Sin => Some(wave::<N>(s, 1.0, 3)),
                Wave::Double => Some(wave::<N>(s, 2.0, 3)),
            };
            let shape = match (square.map(|q| root(&q)), swing) {
                (Some(a), Some(b)) => times(&a, &b),
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => std::array::from_fn(|k| if k == 0 { 1.0 } else { 0.0 }),
            };
            shape.map(|c| c * r.amp)
        });
        let a = &self.axes;
        std::array::from_fn(|k| {
            let base = if k == 0 { a.origin } else { Vec3::ZERO };
            base + a.n * x[k] + a.u * y[0][k] + a.v * y[1][k]
        })
    }

    /// The point and its first two derivatives.
    pub fn jet(&self, s: f64) -> [Vec3; 3] {
        let [p, d, h] = self.taylor::<3>(s);
        [p, d, h * 2.0]
    }

    /// `P(s), P'(s), …` up to `order`; derivatives beyond the fifteenth are not computed and are NaN.
    pub fn derivatives(&self, s: f64, order: usize) -> Vec<Vec3> {
        if order <= 2 {
            return self.jet(s)[..=order].to_vec();
        }
        let t = self.taylor::<MAX_ORDER>(s);
        let mut factorial = 1.0;
        (0..=order)
            .map(|k| {
                factorial *= k.max(1) as f64;
                t.get(k).map_or(Vec3::new(f64::NAN, f64::NAN, f64::NAN), |c| *c * factorial)
            })
            .collect()
    }

    /// The parameter in `[0, 2π)` of the point nearest to `p` when `p` is on the curve, and of a point somewhere near
    /// it when it is not.
    pub fn parameter(&self, p: Point3) -> f64 {
        let a = &self.axes;
        let d = p - a.origin;
        let x = d.dot(a.n);
        // The coordinates along `u` and `v`, which need not be at right angles.
        let (uu, uv, vv) = (a.u.dot(a.u), a.u.dot(a.v), a.v.dot(a.v));
        let (du, dv) = (d.dot(a.u), d.dot(a.v));
        let det = uu * vv - uv * uv;
        let y = [(du * vv - dv * uv) / det, (dv * uu - du * uv) / det];
        let clamped = x.clamp(self.mid - self.half, self.mid + self.half);
        let wave = |k: usize| y[k] / (self.roots[k].amp * self.roots[k].square(clamped).max(f64::MIN_POSITIVE).sqrt());
        let mut s = if self.rate == 1.0 {
            wave(0).atan2((x - self.mid) / self.half)
        } else if self.roots[1].wave == Wave::Double {
            // The sine has the sign of the product of the roots, and its size comes from `x`.
            let sine = (0.5 * (self.mid + self.half - clamped) / self.half).max(0.0).sqrt();
            sine.copysign(wave(0) * wave(1)).atan2(wave(0))
        } else {
            wave(1).atan2(wave(0))
        };
        for _ in 0..12 {
            let [q, d1, d2] = self.jet(s);
            let off = q - p;
            let slope = d1.norm_sq() + off.dot(d2);
            let step = off.dot(d1) / if slope > 0.0 { slope } else { d1.norm_sq() };
            if !step.is_finite() {
                break;
            }
            s -= step.clamp(-0.2, 0.2);
            if step.abs() < 1.0e-15 {
                break;
            }
        }
        s.rem_euclid(TAU)
    }

    /// Parameters from `t0` to `t1`, both included, in order and close enough together for every feature of the curve
    /// to show: equal steps, and where the two surfaces nearly touch, so that the curve turns in a small
    /// place, steps that shrink towards it.
    pub fn marks(&self, t0: f64, t1: f64) -> Vec<f64> {
        let step = TAU / STEPS as f64;
        let first = (t0 / step).floor();
        let count = ((t1 - t0) / step).ceil().clamp(0.0, 1.0e6) as usize + 1;
        let mut out: Vec<f64> = (0..=count).map(|i| (first + i as f64) * step).collect();
        for r in &self.roots {
            // An end of the other extent that is `gap` beyond an end of this curve's own.
            for (edge, end) in [(r.lo, self.mid - self.half), (r.hi, self.mid + self.half)] {
                let Some(edge) = edge else { continue };
                let width = 0.125 * (2.0 * (edge - end).abs() / self.half).sqrt() / self.rate;
                let turn = if end < self.mid { PI } else { 0.0 } / self.rate;
                let every = if self.rate == 1.0 { TAU } else { PI };
                let mut k = ((t0 - turn) / every).floor();
                while turn + k * every <= t1 + step {
                    let at = turn + k * every;
                    let mut w = width.max(1.0e-9);
                    while w < step {
                        out.extend([at - w, at + w]);
                        w *= 2.0;
                    }
                    k += 1.0;
                }
            }
        }
        out.retain(|t| *t > t0 && *t < t1);
        out.extend([t0, t1]);
        out.sort_by(f64::total_cmp);
        let close = 1.0e-12 * (1.0 + t0.abs().max(t1.abs()));
        out.dedup_by(|b, a| *b - *a <= close && *b != t1);
        out
    }

    /// A centre and a distance from it that no point of the curve exceeds.
    pub fn ball(&self) -> (Point3, f64) {
        let a = &self.axes;
        let (lo, hi) = (self.mid - self.half, self.mid + self.half);
        // A square under a root is largest at an end or, being a parabola that opens down, at its top.
        let largest = |r: &Root| {
            let top = r.lo.zip(r.hi).map_or(self.mid, |(l, h)| (0.5 * (l + h)).clamp(lo, hi));
            r.amp.abs() * [lo, top, hi].into_iter().map(|x| r.square(x)).fold(0.0, f64::max).sqrt()
        };
        (a.origin + a.n * self.mid, self.half + a.u.norm() * largest(&self.roots[0]) + a.v.norm() * largest(&self.roots[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AXES: Axes = Axes { origin: Vec3 { x: 1.0, y: 2.0, z: 3.0 }, n: Vec3::X, u: Vec3::Y, v: Vec3 { x: 0.0, y: 0.6, z: 1.0 } };

    fn extent(centre: f64, r: f64) -> Extent {
        Extent { gain: 1.0, lo: centre - r, hi: Some(centre + r) }
    }

    fn curves() -> Vec<(Quartic, Extent, Extent)> {
        let (small, big) = (extent(0.5, 1.0), extent(0.0, 2.0));
        let ball = Extent { gain: 1.4, lo: -0.3, hi: None };
        let (near, far) = (extent(1.8, 1.0), extent(0.0, 1.0));
        let tight = extent(0.999, 1.0);
        vec![
            (Quartic::ring(AXES, small, big, 1.0).unwrap(), small, big),
            (Quartic::ring(AXES, small, big, -1.0).unwrap(), small, big),
            (Quartic::bite(AXES, near, far).unwrap(), near, far),
            (Quartic::bite(AXES, ball, far).unwrap(), ball, far),
            (Quartic::ring(AXES, tight, big, 1.0).unwrap(), tight, big),
            (Quartic::eight(AXES, big, extent(-1.0, 1.0)).unwrap(), big, extent(-1.0, 1.0)),
        ]
    }

    #[test]
    fn every_point_satisfies_both_equations() {
        for (c, a, b) in curves() {
            for i in 0..200 {
                let d = c.point(TAU * f64::from(i) / 200.0) - AXES.origin;
                let (x, y2) = (d.x, d.z);
                let y1 = d.y - 0.6 * d.z;
                for (e, y) in [(a, y1), (b, y2)] {
                    let square = e.gain * (x - e.lo) * e.hi.map_or(1.0, |h| h - x);
                    assert!((y * y - square).abs() < 1.0e-13, "{e:?} at {x}: {} and {square}", y * y);
                }
            }
        }
    }

    #[test]
    fn derivatives_match_finite_differences_and_higher_ones_each_other() {
        for (c, ..) in curves() {
            for i in 0..40 {
                let (s, h) = (0.1 + TAU * f64::from(i) / 40.0, 1.0e-5);
                let (d, before, after) = (c.derivatives(s, 5), c.derivatives(s - h, 5), c.derivatives(s + h, 5));
                assert_eq!(d.len(), 6);
                assert!(d[0].distance(c.point(s)) < 1.0e-14);
                for k in 0..5 {
                    let slope = (after[k] - before[k]) / (2.0 * h);
                    assert!(slope.distance(d[k + 1]) < 1.0e-5 * d.iter().map(|v| v.norm()).fold(1.0, f64::max), "order {k} at {s}");
                }
                assert!(c.jet(s)[2].distance(d[2]) < 1.0e-12 * d[2].norm().max(1.0));
                assert!(d[1].norm() > 1.0e-3, "a singular point at {s}");
            }
            assert!(!c.derivatives(1.0, 16)[16].is_finite());
        }
    }

    #[test]
    fn a_point_of_the_curve_finds_its_own_parameter() {
        for (c, ..) in curves() {
            for i in 0..100 {
                let s = TAU * f64::from(i) / 100.0;
                let got = c.parameter(c.point(s));
                assert!(c.point(got).distance(c.point(s)) < 1.0e-12 && ((got - s).abs() < 1.0e-9 || (got - s).abs() > TAU - 1.0e-9), "{got} for {s}");
            }
        }
    }

    #[test]
    fn a_figure_of_eight_crosses_itself_once() {
        let c = Quartic::eight(AXES, extent(0.0, 2.0), extent(-1.0, 1.0)).unwrap();
        let [a, b] = c.crossing().unwrap();
        assert!(c.point(a).distance(c.point(b)) < 1.0e-15 && c.point(a).distance(AXES.origin - AXES.n * 2.0) < 1.0e-15);
        assert!(c.jet(a)[1].normalized().unwrap().cross(c.jet(b)[1].normalized().unwrap()).norm() > 0.1);
        assert!(curves().iter().take(5).all(|c| c.0.crossing().is_none()));
        assert!(Quartic::eight(AXES, extent(0.0, 1.0), extent(0.0, 1.0)).is_err());
    }

    #[test]
    fn marks_cover_the_range_and_shrink_where_the_curve_turns() {
        // The outer extent is 1e-6 beyond the inner one, so the curve turns round within about 1e-3 at s = π.
        let c = Quartic::ring(AXES, extent(1.0, 1.0), Extent { gain: 1.0, lo: -1.0e-6, hi: Some(9.0) }, 1.0).unwrap();
        let m = c.marks(0.5, 7.0);
        assert!(m[0] == 0.5 && m[m.len() - 1] == 7.0 && m.windows(2).all(|w| w[0] < w[1] && w[1] - w[0] < 0.2));
        assert!(m.iter().filter(|s| (*s - PI).abs() < 0.01).count() > 4);
        for w in m.windows(2) {
            let turn = crate::math::angle_between(c.jet(w[0])[1], c.jet(w[1])[1]).unwrap();
            assert!(turn < 0.8, "turns {turn} between {} and {}", w[0], w[1]);
        }
    }

    #[test]
    fn the_ball_holds_the_curve() {
        for (c, ..) in curves() {
            let (o, r) = c.ball();
            assert!((0..100).all(|i| c.point(f64::from(i) * 0.0628).distance(o) <= r + 1.0e-12));
        }
    }

    #[test]
    fn extents_that_do_not_fit_are_errors() {
        let (small, big, open) = (extent(0.0, 1.0), extent(0.0, 2.0), Extent { gain: 1.0, lo: -5.0, hi: None });
        assert!(Quartic::ring(AXES, big, small, 1.0).is_err());
        assert!(Quartic::ring(AXES, open, big, 1.0).is_err());
        assert!(Quartic::bite(AXES, small, big).is_err());
        assert!(Quartic::bite(AXES, big, open).is_err());
        assert!(Quartic::ring(AXES, extent(f64::NAN, 1.0), big, 1.0).is_err());
        assert!(Quartic::ring(Axes { v: Vec3::Y, ..AXES }, small, big, 1.0).is_err());
    }
}
