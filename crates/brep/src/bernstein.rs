// SPDX-License-Identifier: MIT OR Apache-2.0
//! Polynomials of one variable over `[0, 1]` in Bernstein form, and all of their zeros.
//!
//! A polynomial `Σ cᵢ Bᵢⁿ(t)` lies between the least and the greatest of its coefficients, and has no more zeros in `(0, 1)`
//! than its coefficients have changes of sign (the variation-diminishing property). Halving the interval, which is a
//! chain of averages and loses next to nothing to rounding, therefore either shows that a piece has no zero or
//! one, or closes in on zeros that are next to each other. No zero is lost between samples, because
//! there are none.

/// How often an interval is halved before what is left of it counts as one zero: `2⁻⁴⁸` of the whole.
const MAX_HALVINGS: u32 = 48;

/// The value at `t`.
pub fn value(c: &[f64], t: f64) -> f64 {
    // Most polynomials here have few coefficients: they need no room of their own on the heap.
    let mut few = [0.0; 16];
    let mut many = Vec::new();
    let b = match few.get_mut(..c.len()) {
        Some(b) => b,
        None => {
            many.resize(c.len(), 0.0);
            &mut many[..]
        }
    };
    b.copy_from_slice(c);
    for n in (1..b.len()).rev() {
        for i in 0..n {
            b[i] = b[i] * (1.0 - t) + b[i + 1] * t;
        }
    }
    b.first().copied().unwrap_or(0.0)
}

/// The derivative.
pub fn derivative(c: &[f64]) -> Vec<f64> {
    let n = c.len().saturating_sub(1) as f64;
    if c.len() < 2 { vec![0.0] } else { c.windows(2).map(|w| n * (w[1] - w[0])).collect() }
}

fn binomials(n: usize) -> Vec<f64> {
    let mut row = Vec::with_capacity(n + 1);
    row.push(1.0);
    for k in 1..=n {
        row.push(row[k - 1] * (n + 1 - k) as f64 / k as f64);
    }
    row
}

/// The product of two polynomials.
pub fn product(a: &[f64], b: &[f64]) -> Vec<f64> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let (m, n) = (a.len() - 1, b.len() - 1);
    let (bm, bn, all) = (binomials(m), binomials(n), binomials(m + n));
    let mut out = vec![0.0; m + n + 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] += bm[i] * bn[j] * x * y;
        }
    }
    for (c, d) in out.iter_mut().zip(all) {
        *c /= d;
    }
    out
}

/// The sum of polynomials of one degree, each times a factor.
pub fn sum(terms: &[(f64, &[f64])]) -> Vec<f64> {
    let n = terms.iter().map(|t| t.1.len()).max().unwrap_or(0);
    let mut out = vec![0.0; n];
    for (f, c) in terms {
        for (o, x) in out.iter_mut().zip(*c) {
            *o += f * x;
        }
    }
    out
}

/// The two halves, each over `[0, 1]` again.
pub fn halves(c: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let mut right = c.to_vec();
    let mut left = Vec::with_capacity(c.len());
    for n in (0..c.len()).rev() {
        left.push(right[0]);
        for i in 0..n {
            right[i] = 0.5 * (right[i] + right[i + 1]);
        }
    }
    (left, right)
}

/// Changes of sign from one coefficient to the next, zeros left out.
fn changes(c: &[f64]) -> usize {
    let mut last = 0.0;
    let mut n = 0;
    for &x in c.iter().filter(|x| **x != 0.0) {
        n += usize::from(x * last < 0.0 || (x < 0.0) != (last < 0.0) && last != 0.0);
        last = x;
    }
    n
}

/// Every zero in `[0, 1]`, in increasing order. Zeros nearer to each other than about `1e-14` are one, and a zero that
/// rounding can take away (one that only touches) may be there, be two next to each other, or be missing. The zero
/// polynomial has none.
pub fn zeros(c: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    if c.iter().all(|&x| x == 0.0) || c.iter().any(|x| !x.is_finite()) {
        return out;
    }
    let mut open: Vec<(Vec<f64>, f64, f64, u32)> = vec![(c.to_vec(), 0.0, 1.0, 0)];
    let mut found = |t: f64| {
        if out.last().is_none_or(|&l| t - l > 1.0e-14) {
            out.push(t);
        }
    };
    while let Some((c, a, b, depth)) = open.pop() {
        let (first, last) = (c[0], c[c.len() - 1]);
        if first == 0.0 {
            found(a);
        }
        let n = changes(&c);
        if n > 0 {
            if n == 1 && first != 0.0 && last != 0.0 {
                found(a + (b - a) * single(&c));
            } else if depth >= MAX_HALVINGS {
                found(0.5 * (a + b));
            } else {
                let (left, right) = halves(&c);
                let m = 0.5 * (a + b);
                open.push((right, m, b, depth + 1));
                open.push((left, a, m, depth + 1));
                continue;
            }
        }
        if last == 0.0 && b == 1.0 {
            found(b);
        }
    }
    out
}

/// Whether the polynomial is shown to be positive on all of `[0, 1]`. One that comes near zero may not be.
pub fn is_positive(c: &[f64]) -> bool {
    let mut open: Vec<(Vec<f64>, u32)> = vec![(c.to_vec(), 0)];
    while let Some((c, depth)) = open.pop() {
        if c.iter().all(|&x| x > 0.0) {
            continue;
        }
        if depth >= 12 || c.first().is_none_or(|&x| !(x > 0.0)) || c.last().is_none_or(|&x| !(x > 0.0)) {
            return false;
        }
        let (left, right) = halves(&c);
        open.extend([(left, depth + 1), (right, depth + 1)]);
    }
    true
}

/// The zero of a polynomial whose coefficients change sign once, from one end to the other: Newton's method kept
/// inside a bracket.
fn single(c: &[f64]) -> f64 {
    let slope = derivative(c);
    let rising = c[c.len() - 1] > 0.0;
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    let mut t = 0.5;
    for _ in 0..100 {
        let f = value(c, t);
        if f == 0.0 {
            return t;
        }
        if (f > 0.0) == rising {
            hi = t;
        } else {
            lo = t;
        }
        let next = t - f / value(&slope, t);
        let next = if next > lo && next < hi { next } else { 0.5 * (lo + hi) };
        if (next - t).abs() <= f64::EPSILON * 0.5 || hi - lo <= f64::EPSILON {
            return next;
        }
        t = next;
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Π (t − rᵢ)`, times a polynomial without zeros in reach.
    fn with_zeros(roots: &[f64]) -> Vec<f64> {
        roots.iter().fold(vec![1.0, 1.5, 0.7], |p, &r| product(&p, &[-r, 1.0 - r]))
    }

    #[test]
    fn products_and_derivatives_agree_with_their_values() {
        let (a, b) = ([1.0, -2.0, 0.5, 3.0], [0.25, 4.0, -1.0]);
        let ab = product(&a, &b);
        assert_eq!(ab.len(), 6);
        for i in 0..=20 {
            let t = f64::from(i) / 20.0;
            assert!((value(&ab, t) - value(&a, t) * value(&b, t)).abs() < 1.0e-14);
            // (ab)' = a'b + ab'
            let rule = sum(&[(1.0, &product(&derivative(&a), &b)), (1.0, &product(&a, &derivative(&b)))]);
            assert!((value(&derivative(&ab), t) - value(&rule, t)).abs() < 1.0e-13);
        }
        assert!(product(&[], &a).is_empty());
        assert_eq!(derivative(&[2.0]), [0.0]);
    }

    #[test]
    fn all_zeros_are_found_and_no_others() {
        let mut state = 7u64;
        let mut next = move || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        for round in 0..400 {
            let n = round % 6;
            // Some are out of the interval.
            let mut roots: Vec<f64> = (0..n).map(|_| next() * 1.4 - 0.2).collect();
            roots.sort_by(f64::total_cmp);
            if roots.windows(2).any(|w| w[1] - w[0] < 1.0e-3) {
                continue;
            }
            let want: Vec<f64> = roots.iter().copied().filter(|r| (0.0..=1.0).contains(r)).collect();
            let got = zeros(&with_zeros(&roots));
            assert_eq!(got.len(), want.len(), "{roots:?} gives {got:?}");
            for (g, w) in got.iter().zip(&want) {
                assert!((g - w).abs() < 1.0e-11, "{g} against {w}");
            }
        }
    }

    #[test]
    fn positive_polynomials_are_told() {
        assert!(is_positive(&[1.0, 2.0]) && is_positive(&[1.0, -0.9, 1.0]));
        assert!(!is_positive(&[1.0, -1.1, 1.0]) && !is_positive(&[0.0, 1.0]) && !is_positive(&[1.0, -1.0]) && !is_positive(&[f64::NAN]));
    }

    #[test]
    fn zeros_at_the_ends_and_next_to_each_other_are_found() {
        assert_eq!(zeros(&[0.0, 1.0, 2.0]), [0.0]);
        assert_eq!(zeros(&[2.0, 1.0, 0.0]), [1.0]);
        assert_eq!(zeros(&with_zeros(&[0.0, 0.5, 1.0])).len(), 3);
        // Halving at 0.5 meets a zero that is right there once.
        assert_eq!(zeros(&[-1.0, 1.0]), [0.5]);
        let near = zeros(&with_zeros(&[0.3, 0.3 + 1.0e-6]));
        assert!(near.len() == 2 && (near[1] - near[0] - 1.0e-6).abs() < 1.0e-9, "{near:?}");
        // A double zero is found as one or two next to it, or not at all.
        let double = zeros(&with_zeros(&[0.3, 0.3]));
        assert!(double.len() <= 2 && double.iter().all(|t| (t - 0.3).abs() < 1.0e-7), "{double:?}");
        assert!(zeros(&[0.0, 0.0]).is_empty() && zeros(&[]).is_empty() && zeros(&[f64::NAN, 1.0]).is_empty());
        assert!(zeros(&[1.0, -0.4, 1.0]).is_empty(), "the coefficients change sign, the polynomial does not");
    }
}
