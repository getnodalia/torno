// SPDX-License-Identifier: MIT OR Apache-2.0
//! How low a turning cutter can come over a surface of triangles before it touches it.
//!
//! The cutter is round, flat in the middle and rounded at its edge: a flat end mill has no
//! rounding, a ball's is its whole radius. Its height over its tip never falls and never bends down
//! away from the axis, so over any one triangle the height it is held up at has a single highest
//! point: where the triangle's plane touches the cutter, when that is on the triangle, or else a
//! point of one of its edges. Those are worked out, not sampled.

use crate::{CamError, P, Surface, invalid};

/// Most places in the lists of what lies under each square of the grid.
const MAX_LISTED: f64 = 3e7;
/// Most squares along a side of the grid.
const MAX_SQUARES: f64 = 2000.0;

pub(crate) struct Drop {
    /// The triangles' corners, the triangles that reach highest first.
    faces: Vec<[[f64; 3]; 3]>,
    /// The cutter's radius and that of its rounded edge.
    radius: f64,
    pub(crate) corner: f64,
    origin: P,
    square: f64,
    nx: usize,
    ny: usize,
    /// The triangles a cutter over each square may touch, in the same order:
    /// `listed[starts[n]..starts[n + 1]]`.
    starts: Vec<usize>,
    listed: Vec<u32>,
    /// The lowest and highest corners of the surface.
    pub(crate) low: [f64; 3],
    pub(crate) high: [f64; 3],
}

impl Drop {
    pub(crate) fn new(part: &Surface, radius: f64, corner: f64, wanted: &dyn Fn() -> bool) -> Result<Drop, CamError> {
        if part.triangles.is_empty() || part.triangles.len() > u32::MAX as usize {
            return Err(invalid("There is no surface to mill."));
        }
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut faces = Vec::with_capacity(part.triangles.len());
        for t in part.triangles {
            let mut corners = [[0.0; 3]; 3];
            for (n, corner) in t.iter().zip(&mut corners) {
                let p = part.points.get(*n as usize).ok_or_else(|| invalid("A triangle of the part names a point it does not have."))?;
                if p.iter().any(|v| !(v.is_finite() && v.abs() < 1e7)) {
                    return Err(invalid("A point of the part is not a usable number."));
                }
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
                *corner = *p;
            }
            faces.push(corners);
        }
        let top = |c: &[[f64; 3]; 3]| c[0][2].max(c[1][2]).max(c[2][2]);
        faces.sort_by(|a, b| top(b).total_cmp(&top(a)));
        let origin = [low[0] - radius, low[1] - radius];
        let across = [high[0] + radius - origin[0], high[1] + radius - origin[1]];
        let mut drop = Drop { faces, radius, corner, origin, square: 0.0, nx: 0, ny: 0, starts: Vec::new(), listed: Vec::new(), low, high };
        // Squares of half a cutter's radius, or larger where the lists would not fit in memory.
        let mut square = (radius / 2.0).max(across[0].max(across[1]) / MAX_SQUARES);
        let mut asked = 0usize;
        let mut goes_on = || {
            asked += 1;
            !asked.is_multiple_of(65_536) || wanted()
        };
        loop {
            drop.square = square;
            drop.nx = (across[0] / square).ceil().max(1.0) as usize;
            drop.ny = (across[1] / square).ceil().max(1.0) as usize;
            let mut total = 0.0;
            for t in &drop.faces {
                let [x, y] = drop.under(t);
                total += ((x.1 - x.0) * (y.1 - y.0)) as f64;
            }
            if total <= MAX_LISTED || drop.nx * drop.ny == 1 {
                break;
            }
            square *= 2.0;
        }
        let mut counts = vec![0usize; drop.nx * drop.ny + 1];
        for t in &drop.faces {
            drop.each_square(t, |n| {
                if let Some(c) = counts.get_mut(n + 1) {
                    *c += 1;
                }
            });
            if !goes_on() {
                return Err(CamError::Stopped);
            }
        }
        for n in 1..counts.len() {
            counts[n] += counts[n - 1];
        }
        let mut next = counts.clone();
        let mut listed = vec![0u32; counts.last().copied().unwrap_or(0)];
        for (n, t) in drop.faces.iter().enumerate() {
            drop.each_square(t, |s| {
                if let Some(at) = next.get_mut(s) {
                    if let Some(place) = listed.get_mut(*at) {
                        *place = n as u32;
                    }
                    *at += 1;
                }
            });
            if !goes_on() {
                return Err(CamError::Stopped);
            }
        }
        drop.starts = counts;
        drop.listed = listed;
        Ok(drop)
    }

    /// The squares whose cutters can touch the triangle, first and past the last, along x and y.
    fn under(&self, corners: &[[f64; 3]; 3]) -> [(usize, usize); 2] {
        let along = |k: usize, count: usize| {
            let (lo, hi) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[k]), hi.max(p[k])));
            let square = |v: f64| ((v - self.origin[k]) / self.square).floor().max(0.0) as usize;
            (square(lo - self.radius).min(count), (square(hi + self.radius) + 1).min(count))
        };
        [along(0, self.nx), along(1, self.ny)]
    }

    fn each_square(&self, t: &[[f64; 3]; 3], mut f: impl FnMut(usize)) {
        let [x, y] = self.under(t);
        for iy in y.0..y.1 {
            for ix in x.0..x.1 {
                f(iy * self.nx + ix);
            }
        }
    }

    /// The height of the cutter's tip when it rests on the surface with its axis at `p`; `None`
    /// where it touches nothing however low it goes.
    pub(crate) fn at(&self, p: P) -> Option<f64> {
        self.found(p, f64::NEG_INFINITY, f64::INFINITY)
    }

    /// Whether the cutter over `p` is held up higher than `z`, which is quicker to tell than where.
    pub(crate) fn over(&self, p: P, z: f64) -> bool {
        self.found(p, z, z).is_some()
    }

    /// How high it is held up, if that is over `least`; at once when it is over `enough`.
    fn found(&self, p: P, least: f64, enough: f64) -> Option<f64> {
        let [x, y] = [0, 1].map(|k| (p[k] - self.origin[k]) / self.square);
        // The far side of the last square is still in it.
        let within = |v: f64, count: usize| (v >= 0.0 && v <= count as f64).then(|| (v as usize).min(count.saturating_sub(1)));
        let n = within(y, self.ny)? * self.nx + within(x, self.nx)?;
        let here = self.listed.get(*self.starts.get(n)?..*self.starts.get(n + 1)?)?;
        let mut best = least;
        for t in here {
            let Some(corners) = self.faces.get(*t as usize) else { continue };
            let top = corners[0][2].max(corners[1][2]).max(corners[2][2]);
            // The tip is never higher than what holds it up, and the rest of the list is lower.
            if top <= best || best > enough {
                break;
            }
            let [a, b, c] = corners.map(|c| [c[0] - p[0], c[1] - p[1], c[2]]);
            // Nor than its highest point would hold it at if it were the nearest to the axis.
            let off = |k: usize| a[k].min(b[k]).min(c[k]).max(-a[k].max(b[k]).max(c[k])).max(0.0);
            let nearest2 = off(0) * off(0) + off(1) * off(1);
            if nearest2 > self.radius * self.radius || top - self.rise(nearest2.sqrt()) <= best {
                continue;
            }
            if let Some(z) = self.on_face(a, b, c) {
                best = best.max(z);
                continue;
            }
            for (a, b) in [(a, b), (b, c), (c, a)] {
                best = self.on_edge(a, b, best);
            }
        }
        (best > least).then_some(best)
    }

    /// Where the tip is when the cutter at the origin touches the inside of the triangle.
    fn on_face(&self, a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Option<f64> {
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let area = u[0] * v[1] - u[1] * v[0];
        if area.abs() < 1e-12 {
            return None;
        }
        // How the plane climbs along x and y.
        let climb = [(u[2] * v[1] - u[1] * v[2]) / area, (u[0] * v[2] - u[2] * v[0]) / area];
        let steep = climb[0].hypot(climb[1]);
        // The point of the cutter whose own slope is the plane's.
        let (sin, cos) = (steep / steep.hypot(1.0), 1.0 / steep.hypot(1.0));
        let r = if steep > 1e-12 { self.radius - self.corner + self.corner * sin } else { 0.0 };
        let q = if steep > 1e-12 { [climb[0] / steep * r, climb[1] / steep * r] } else { [0.0; 2] };
        let turn = |a: [f64; 3], b: [f64; 3]| ((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])) * area.signum();
        if turn(a, b) < 0.0 || turn(b, c) < 0.0 || turn(c, a) < 0.0 {
            return None;
        }
        let plane = a[2] + climb[0] * (q[0] - a[0]) + climb[1] * (q[1] - a[1]);
        let up = if steep > 1e-12 { self.corner * (1.0 - cos) } else { 0.0 };
        Some(plane - up)
    }

    /// The tip's height when the cutter at the origin rests on the edge, if that is over `best`.
    fn on_edge(&self, a: [f64; 3], b: [f64; 3], best: f64) -> f64 {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let flat2 = d[0] * d[0] + d[1] * d[1];
        let r2 = self.radius * self.radius;
        if flat2 < 1e-18 {
            // Upright: only its higher end counts.
            let r = a[0].hypot(a[1]);
            return if r <= self.radius { best.max(a[2].max(b[2]) - self.rise(r)) } else { best };
        }
        // The nearest point of the edge's line, how far it is, and the stretch under the cutter.
        let near = -(a[0] * d[0] + a[1] * d[1]) / flat2;
        let off = [a[0] + d[0] * near, a[1] + d[1] * near];
        let off2 = off[0] * off[0] + off[1] * off[1];
        if off2 > r2 {
            return best;
        }
        let half = ((r2 - off2) / flat2).sqrt();
        let (from, to) = ((near - half).max(0.0), (near + half).min(1.0));
        if from > to {
            return best;
        }
        let height = |t: f64| a[2] + d[2] * t;
        let nearest = near.clamp(from, to);
        if height(from).max(height(to)) - self.rise((off2 + (nearest - near) * (nearest - near) * flat2).sqrt()) <= best {
            return best;
        }
        let over = |t: f64| height(t) - self.rise((off2 + (t - near) * (t - near) * flat2).sqrt());
        if self.corner <= 0.0 {
            return best.max(over(from)).max(over(to));
        }
        if self.corner >= self.radius {
            // A ball: the edge meets it in a circle.
            let rho = (r2 - off2).max(0.0).sqrt();
            let t = near + rho * d[2] / (flat2 * (flat2 + d[2] * d[2])).sqrt();
            return best.max(over(t.clamp(from, to)));
        }
        // This climbs to its highest point and falls past it, ever more steeply: halve towards where
        // it turns, until a straight line on from there would gain nothing worth having.
        let climb = |t: f64| {
            let r = (off2 + (t - near) * (t - near) * flat2).sqrt();
            let in_edge = r - (self.radius - self.corner);
            if in_edge <= 0.0 {
                return d[2];
            }
            let slope = in_edge / (self.corner * self.corner - in_edge * in_edge).max(0.0).sqrt();
            d[2] - slope * (t - near) * flat2 / r
        };
        let mut best = best.max(over(from)).max(over(to));
        let (mut lo, mut hi) = (from, to);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            let (here, climb) = (over(mid), climb(mid));
            best = best.max(here);
            if here + (climb * (hi - mid)).max(climb * (lo - mid)) <= best + 1e-7 {
                break;
            }
            if climb > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        best
    }

    /// How high the cutter's surface is over its tip at `r` from its axis.
    fn rise(&self, r: f64) -> f64 {
        round_rise(self.radius, self.corner, r)
    }
}

/// How high the surface of a cutter with a rounded edge is over its tip at `r` from its axis.
pub(crate) fn round_rise(radius: f64, corner: f64, r: f64) -> f64 {
    let over = (r - (radius - corner)).max(0.0);
    corner - (corner * corner - over * over).max(0.0).sqrt()
}
