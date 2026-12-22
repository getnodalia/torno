// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the setups left at the end, compared with the part it should be.

use std::sync::Arc;

use crate::left::Left;
use crate::sim::MAX_VISITS;
use crate::{CamError, P, Placement, Simulation, invalid};

/// The part as a closed surface of triangles, in its own coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Surface<'a> {
    pub points: &'a [[f64; 3]],
    pub triangles: &'a [[u32; 3]],
}

/// How what is left differs from the part. Only what lies more than `tolerance_mm` from the part's
/// surface is counted, since the simulation is no finer than that.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub tolerance_mm: f64,
    /// Material still to take off.
    pub left_mm3: f64,
    /// A point of the part's space where the most of it stands.
    pub left_at: Option<[f64; 3]>,
    /// Material taken off the part itself.
    pub gouged_mm3: f64,
    /// A point where the cut goes furthest into it, and the setup that made it, counted from 0.
    pub gouged_at: Option<[f64; 3]>,
    pub gouged_in: Option<usize>,
    /// Some of the part lies outside the block.
    pub outside_block: bool,
}

/// Where a point of a column is with regard to the part, give or take one cell.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Inside,
    Outside,
    Near,
}

/// Compares what `setups` left, in their order, with `part`. Given up with [`CamError::Stopped`]
/// soon after `wanted` says no.
///
/// The block is gone through in cubes of one cell. One counts only when the part has every cube
/// around it (a gouge, if it is gone) or none of them (material left, if it is still there).
pub fn finished(setups: &[(Placement, Arc<Simulation>)], part: &Surface, wanted: &dyn Fn() -> bool) -> Result<Finished, CamError> {
    let Some((place, first)) = setups.first() else {
        return Err(invalid("There is no setup to compare with the part."));
    };
    setups.iter().try_for_each(|(place, _)| place.check())?;
    let (cell, (low, high)) = (first.cell_size(), first.block);
    let (nx, ny) = (first.columns(), first.top.len() / first.columns().max(1));
    let levels = ((high[2] - low[2]) / cell).ceil().max(1.0);
    if (nx * ny) as f64 * levels * setups.len() as f64 > MAX_VISITS {
        return Err(CamError::TooLarge("Comparing with the part would take too many steps; use a larger cell size.".to_string()));
    }
    let levels = levels as usize;
    let rise = (high[2] - low[2]) / levels as f64;
    let height = |k: usize| low[2] + (k as f64 + 0.5) * rise;

    // One more column all round, so that the block's own edge is known to be the part's.
    let around = Columns { origin: [low[0] - cell, low[1] - cell], cell, nx: nx + 2, ny: ny + 2 };
    let (crossings, reach) = around.crossings(part, place, wanted)?;
    let outside_block = (0..3).any(|k| reach.0[k] < low[k] - cell || reach.1[k] > high[k] + cell);

    let left = Left::of(*place, setups);
    let row = |iy: usize| -> Vec<Vec<Side>> {
        (0..nx + 2).map(|ix| (0..levels).map(|k| crossings.side(iy * (nx + 2) + ix, height(k) - cell, height(k) + cell)).collect()).collect()
    };
    let (mut standing, mut gouged) = (Found::default(), Found::default());
    let mut rows = [row(0), row(1), Vec::new()];
    for iy in 0..ny {
        rows[2] = row(iy + 2);
        for ix in 0..nx {
            if ix % 64 == 0 && !wanted() {
                return Err(CamError::Stopped);
            }
            let at = first.centre(ix, iy);
            let (mut stands, mut gone) = (Run::default(), Run::default());
            for k in 0..levels {
                let side = |r: usize, c: usize| rows.get(r).and_then(|r| r.get(ix + c)).and_then(|c| c.get(k)).copied().unwrap_or(Side::Near);
                let here = side(1, 1);
                let sure = here != Side::Near && (0..9).all(|n| side(n / 3, n % 3) == here);
                let solid = sure && left.solid([at[0], at[1], height(k)]);
                stands.add(k, here == Side::Outside && solid);
                gone.add(k, sure && here == Side::Inside && !solid);
            }
            standing.take(at, &stands);
            gouged.take(at, &gone);
        }
        rows.rotate_left(1);
    }
    let volume = cell * cell * rise;
    // The middle of the longest run is in this setup's height map; the answer is about the part.
    let point = |f: &Found| f.longest.map(|(at, start, count)| [at[0], at[1], low[2] + (start as f64 + count as f64 / 2.0) * rise]);
    let gouge = point(&gouged);
    Ok(Finished {
        tolerance_mm: cell,
        left_mm3: standing.cubes as f64 * volume,
        left_at: point(&standing).map(|p| place.to_part(p)),
        gouged_mm3: gouged.cubes as f64 * volume,
        gouged_at: gouge.map(|p| place.to_part(p)),
        gouged_in: gouge.and_then(|p| left.taken_by(p)),
        outside_block,
    })
}

/// The cubes of one column that differ, and its longest unbroken run of them: the first and how many.
#[derive(Default)]
struct Run {
    cubes: u64,
    open: usize,
    longest: (usize, usize),
}

impl Run {
    fn add(&mut self, k: usize, differs: bool) {
        if !differs {
            self.open = 0;
            return;
        }
        self.cubes += 1;
        self.open += 1;
        if self.open > self.longest.1 {
            self.longest = (k + 1 - self.open, self.open);
        }
    }
}

/// The same over all the columns, with where the longest run is.
#[derive(Default)]
struct Found {
    cubes: u64,
    longest: Option<(P, usize, usize)>,
}

impl Found {
    fn take(&mut self, at: P, run: &Run) {
        self.cubes += run.cubes;
        if run.longest.1 > self.longest.map_or(0, |l| l.2) {
            self.longest = Some((at, run.longest.0, run.longest.1));
        }
    }
}

/// The upright lines the part is looked at along.
struct Columns {
    origin: P,
    cell: f64,
    nx: usize,
    ny: usize,
}

/// The heights at which each line goes through the part's surface, those of line `n` being
/// `heights[starts[n]..starts[n + 1]]`, in order: in at the first, out at the second and so on.
struct Crossings {
    starts: Vec<usize>,
    heights: Vec<f64>,
}

impl Crossings {
    /// Where the stretch from `low` to `high` of a line is.
    fn side(&self, line: usize, low: f64, high: f64) -> Side {
        let range = self.starts.get(line).copied().zip(self.starts.get(line + 1).copied());
        let heights = range.and_then(|(a, b)| self.heights.get(a..b)).unwrap_or_default();
        // A line that misses an edge by the last digit of a number says nothing.
        if heights.len() % 2 == 1 {
            return Side::Near;
        }
        for &[enter, leave] in heights.as_chunks::<2>().0 {
            if enter <= low && leave >= high {
                return Side::Inside;
            }
            // (Two sheets at one height, as where a hollow opens at a face, hold nothing.)
            if leave - enter > 1e-9 && enter < high && leave > low {
                return Side::Near;
            }
        }
        Side::Outside
    }
}

/// Which side of the line from `a` to `b` the point `p` is on, never "on it": a point on the line
/// counts as a hair to the right and, for a line across, a much finer hair up. The answer for `b` to
/// `a` is the opposite, so of two triangles that share an edge exactly one has the point.
fn left_of(a: P, b: P, p: P) -> bool {
    let turned = (a[0], a[1]) > (b[0], b[1]);
    let (lo, hi) = if turned { (b, a) } else { (a, b) };
    let (dx, dy) = (hi[0] - lo[0], hi[1] - lo[1]);
    let w = dx * (p[1] - lo[1]) - dy * (p[0] - lo[0]);
    let left = if w != 0.0 {
        w > 0.0
    } else if dy != 0.0 {
        dy < 0.0
    } else {
        dx > 0.0
    };
    left != turned
}

impl Columns {
    /// Every crossing of the lines with the part's surface, and the part's lowest and highest corner,
    /// both in the coordinates of `place`.
    fn crossings(&self, part: &Surface, place: &Placement, wanted: &dyn Fn() -> bool) -> Result<(Crossings, ([f64; 3], [f64; 3])), CamError> {
        let points: Vec<[f64; 3]> = part.points.iter().map(|p| place.in_program(*p)).collect();
        if points.iter().flatten().any(|v| !v.is_finite()) {
            return Err(invalid("A point of the part is not a number."));
        }
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut found: Vec<(usize, f64)> = Vec::new();
        for (n, triangle) in part.triangles.iter().enumerate() {
            if n % 1024 == 0 && !wanted() {
                return Err(CamError::Stopped);
            }
            let corner = |k: usize| points.get(triangle[k] as usize).copied();
            let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) else {
                return Err(invalid("A triangle of the part names a point it does not have."));
            };
            for k in 0..3 {
                low[k] = low[k].min(a[k]).min(b[k]).min(c[k]);
                high[k] = high[k].max(a[k]).max(b[k]).max(c[k]);
            }
            let flat = |p: [f64; 3]| [p[0], p[1]];
            let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let area = u[0] * v[1] - u[1] * v[0];
            if area == 0.0 {
                continue;
            }
            // The lines whose place can be within the triangle's box.
            let span = |k: usize, count: usize| {
                let at = |v: f64| (v - self.origin[k]) / self.cell - 0.5;
                let (from, to) = (at(a[k].min(b[k]).min(c[k])).floor().max(0.0), at(a[k].max(b[k]).max(c[k])).ceil().min(count as f64 - 1.0));
                if to < from { 0..0 } else { from as usize..to as usize + 1 }
            };
            for iy in span(1, self.ny) {
                for ix in span(0, self.nx) {
                    let p = [self.origin[0] + (ix as f64 + 0.5) * self.cell, self.origin[1] + (iy as f64 + 0.5) * self.cell];
                    let one = left_of(flat(a), flat(b), p);
                    if one != left_of(flat(b), flat(c), p) || one != left_of(flat(c), flat(a), p) {
                        continue;
                    }
                    let (x, y) = (p[0] - a[0], p[1] - a[1]);
                    let (s, t) = ((x * v[1] - y * v[0]) / area, (u[0] * y - u[1] * x) / area);
                    // A sliver's slope can be anything; its corners bound it.
                    let z = (a[2] + s * u[2] + t * v[2]).clamp(a[2].min(b[2]).min(c[2]), a[2].max(b[2]).max(c[2]));
                    if found.len() as f64 >= MAX_VISITS / 10.0 {
                        return Err(CamError::TooLarge("The part has too many faces to compare; use a larger cell size.".to_string()));
                    }
                    found.push((iy * self.nx + ix, z));
                }
            }
        }
        found.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let lines = self.nx * self.ny;
        let mut starts = vec![0; lines + 1];
        for (line, _) in &found {
            if let Some(n) = starts.get_mut(line + 1) {
                *n += 1;
            }
        }
        let mut sum = 0;
        for n in &mut starts {
            sum += *n;
            *n = sum;
        }
        let crossings = Crossings { starts, heights: found.into_iter().map(|(_, z)| z).collect() };
        let odd = crossings.starts.windows(2).filter(|w| matches!(w, [a, b] if (b - a) % 2 == 1)).count();
        if part.triangles.is_empty() || odd > lines / 100 {
            return Err(invalid("The part is not a closed solid, so what is inside it can't be told."));
        }
        Ok((crossings, (low, high)))
    }
}
