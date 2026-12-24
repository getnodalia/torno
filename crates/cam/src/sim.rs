// SPDX-License-Identifier: MIT OR Apache-2.0
//! Material-removal simulation of a toolpath on a block of stock.
//!
//! The stock is a height map: one top height per square cell, the block's top at `z = 0` and its
//! bottom at `-thickness`. Every move is walked in steps of at most half a cell and the cutter's
//! profile is stamped at each step, so a cell ends at the lowest height any pass of the cutter
//! reached over it. That is a sampled swept volume: walls and floors are right to about one cell
//! (the cell centre decides whether it is inside the cutter), not exactly, and the cell size is
//! the accuracy the caller asks for. Flat, V and round-edged cutters (a ball
//! too) are modelled; a drill is a flat cutter here: its point is not.
//!
//! What it checks, besides how much was removed: a rapid move that cuts material (the tool would
//! crash at full speed), a cut below the stock's bottom (the tool reaches the table or fixture),
//! and, against a target surface the caller gives, material left standing and material cut away
//! that should have stayed (a gouge). A part held another way afterwards starts from what is left
//! ([`Simulation::after`]).

use crate::drop::round_rise;
use crate::left::Left;
use crate::{CamError, Move, P, Toolpath, arc_sweep, invalid, move_len};

/// Most cells a height map may have.
const MAX_CELLS: usize = 4_000_000;
/// Most cutter positions one simulation may stamp.
const MAX_STAMPS: u64 = 40_000_000;
/// Most cells one simulation may look at (cutter positions times the cells each covers).
pub(crate) const MAX_VISITS: f64 = 1e9;
/// A rapid counts as cutting only when it takes off more than this, mm (numerical noise).
const RAPID_EPS: f64 = 1e-4;
/// How many positions of the cutter are cut between two looks at whether the answer is still wanted.
pub(crate) const POSITIONS_PER_ASK: u32 = 512;

/// The block of material, its top face at `z = 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stock {
    pub min: P,
    pub max: P,
    /// Height of the block, mm (positive): its bottom is at `z = -thickness`.
    pub thickness: f64,
}

/// The shape of the cutting tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cutter {
    /// A flat end mill (or a drill, whose point is not modelled).
    Flat { diameter: f64 },
    /// A V cutter: widest diameter, included angle in degrees, and the diameter of its flat tip.
    V { diameter: f64, angle: f64, tip: f64 },
    /// An end mill whose edge is rounded to `corner`; a ball when that is half the diameter.
    Round { diameter: f64, corner: f64 },
}

impl Cutter {
    fn check(&self) -> Result<(), CamError> {
        match *self {
            Cutter::Round { diameter, corner } => {
                Cutter::Flat { diameter }.check()?;
                if !(corner >= 0.0 && corner <= diameter / 2.0 + 1e-9) {
                    return Err(invalid("The radius of the cutter's edge goes from 0 to half its diameter."));
                }
            }
            Cutter::Flat { diameter } => {
                if !(diameter.is_finite() && diameter > 0.0 && diameter <= 1000.0) {
                    return Err(invalid("The cutter's diameter must be a positive number."));
                }
            }
            Cutter::V { diameter, angle, tip } => {
                if !(diameter.is_finite() && diameter > 0.0 && diameter <= 1000.0) {
                    return Err(invalid("The cutter's diameter must be a positive number."));
                }
                if !(angle.is_finite() && angle > 0.0 && angle < 180.0) {
                    return Err(invalid("The cutter's angle must be between 0 and 180 degrees."));
                }
                if !(tip.is_finite() && tip >= 0.0 && tip < diameter) {
                    return Err(invalid("The cutter's flat tip must be at least 0 and narrower than the cutter."));
                }
            }
        }
        Ok(())
    }

    fn radius(&self) -> f64 {
        match *self {
            Cutter::Flat { diameter } | Cutter::V { diameter, .. } | Cutter::Round { diameter, .. } => diameter / 2.0,
        }
    }

    /// Height of the cutter's surface above its lowest point at distance `r` from the axis, or
    /// `None` outside the cutter.
    fn profile(&self, r: f64) -> Option<f64> {
        match *self {
            Cutter::Flat { diameter } => (r <= diameter / 2.0).then_some(0.0),
            Cutter::Round { diameter, corner } => (r <= diameter / 2.0).then(|| round_rise(diameter / 2.0, corner, r)),
            Cutter::V { diameter, angle, tip } => {
                if r > diameter / 2.0 {
                    None
                } else if r <= tip / 2.0 {
                    Some(0.0)
                } else {
                    Some((r - tip / 2.0) / (angle.to_radians() / 2.0).tan())
                }
            }
        }
    }
}

/// What a simulation found while it ran.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// Material taken off by this run, mm³.
    pub removed_mm3: f64,
    /// Cutter positions on rapid moves that were inside material.
    pub rapid_in_material: u64,
    /// The first such position, if any.
    pub first_rapid_in_material: Option<[f64; 3]>,
    /// The cutter went below the stock's bottom (it would reach the table or fixture).
    pub below_stock: bool,
    /// The lowest `z` the tool reached.
    pub min_z: Option<f64>,
}

/// How a simulated surface differs from a target surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub cells: usize,
    /// Cells cut lower than the target (a gouge).
    pub overcut_cells: usize,
    /// Cells left higher than the target (material not removed).
    pub residual_cells: usize,
    pub max_overcut: f64,
    pub max_residual: f64,
    pub overcut_mm3: f64,
    pub residual_mm3: f64,
}

/// The stock as a height map, cut by [`Simulation::run`].
#[derive(Clone, Debug)]
pub struct Simulation {
    origin: P,
    cell: f64,
    nx: usize,
    ny: usize,
    pub(crate) bottom: f64,
    /// The highest there was material to cut when it was new.
    pub(crate) ceiling: f64,
    pub(crate) top: Vec<f64>,
    stamps: u64,
    /// The block itself: its lowest and highest corner.
    pub(crate) block: ([f64; 3], [f64; 3]),
    /// What the part's earlier setups left, when this is not its first.
    pub(crate) left: Option<Left>,
}

impl Simulation {
    /// A block of stock with square cells of `cell` mm.
    pub fn new(stock: &Stock, cell: f64) -> Result<Simulation, CamError> {
        let ok = |v: f64| v.is_finite();
        if !(ok(stock.min[0]) && ok(stock.min[1]) && ok(stock.max[0]) && ok(stock.max[1])) {
            return Err(invalid("The stock's corners must be numbers."));
        }
        let (w, h) = (stock.max[0] - stock.min[0], stock.max[1] - stock.min[1]);
        if !(w > 0.0 && h > 0.0) {
            return Err(invalid("The stock needs a positive width and depth."));
        }
        if !(stock.thickness.is_finite() && stock.thickness > 0.0 && stock.thickness <= 10_000.0) {
            return Err(invalid("The stock's thickness must be a positive number."));
        }
        if !(cell.is_finite() && (0.01..=50.0).contains(&cell)) {
            return Err(invalid("The simulation's cell size must be between 0.01 and 50 mm."));
        }
        let (fx, fy) = ((w / cell).ceil(), (h / cell).ceil());
        if !(fx >= 1.0 && fy >= 1.0) || fx * fy > MAX_CELLS as f64 {
            return Err(CamError::TooLarge(format!("The stock would take more than {MAX_CELLS} cells; use a larger cell size.")));
        }
        let (nx, ny) = (fx as usize, fy as usize);
        let block = ([stock.min[0], stock.min[1], -stock.thickness], [stock.max[0], stock.max[1], 0.0]);
        let top = vec![0.0; nx * ny];
        Ok(Simulation { origin: stock.min, cell, nx, ny, bottom: -stock.thickness, ceiling: 0.0, top, stamps: 0, block, left: None })
    }

    pub fn cell_size(&self) -> f64 {
        self.cell
    }

    /// The lowest and the highest material there was before the first cut.
    pub fn extent(&self) -> (f64, f64) {
        (self.bottom, self.ceiling)
    }

    /// The material height at a point, or `None` outside the stock.
    pub fn height_at(&self, x: f64, y: f64) -> Option<f64> {
        let (fx, fy) = ((x - self.origin[0]) / self.cell, (y - self.origin[1]) / self.cell);
        if !(fx.is_finite() && fy.is_finite() && fx >= 0.0 && fy >= 0.0) {
            return None;
        }
        let (ix, iy) = (fx as usize, fy as usize);
        (ix < self.nx && iy < self.ny).then(|| self.top.get(iy * self.nx + ix).copied()).flatten()
    }

    /// Material removed so far, mm³: from the whole block, or in this setup when it is a later one.
    pub fn removed_mm3(&self) -> f64 {
        match &self.left {
            Some(left) => left.removed_mm3,
            None => -self.top.iter().sum::<f64>() * self.cell * self.cell,
        }
    }

    pub(crate) fn columns(&self) -> usize {
        self.nx
    }

    pub(crate) fn centre(&self, ix: usize, iy: usize) -> P {
        [self.origin[0] + (ix as f64 + 0.5) * self.cell, self.origin[1] + (iy as f64 + 0.5) * self.cell]
    }

    /// Cuts the toolpath with `cutter` and reports what it found.
    pub fn run(&mut self, cutter: &Cutter, path: &Toolpath) -> Result<Report, CamError> {
        self.run_while(cutter, path, &|| true)
    }

    /// [`Simulation::run`], given up with [`CamError::Stopped`] soon after `wanted` says no. The
    /// stock is then left half cut.
    pub fn run_while(&mut self, cutter: &Cutter, path: &Toolpath, wanted: &dyn Fn() -> bool) -> Result<Report, CamError> {
        cutter.check()?;
        let before = self.removed_mm3();
        let tops = self.left.is_some().then(|| self.top.clone());
        let mut report = Report { removed_mm3: 0.0, rapid_in_material: 0, first_rapid_in_material: None, below_stock: false, min_z: None };
        let step = self.cell / 2.0;
        let path = path.expanded();
        self.check_work(cutter, &path, step)?;
        let mut at: Option<[f64; 3]> = None;
        let mut until_ask = 0;
        for m in &path.moves {
            let end = m.end();
            if !(end[0].is_finite() && end[1].is_finite() && end[2].is_finite()) {
                return Err(invalid("A move has a coordinate that is not a number."));
            }
            let rapid = matches!(m, Move::Rapid(_));
            // Where the cutter is at `t` of the way along the move, and in how many steps to walk it.
            let arc = match (at, m) {
                (Some(a), Move::Arc { to, center, ccw, .. }) => {
                    let r0 = (a[0] - center[0]).hypot(a[1] - center[1]);
                    let r1 = (to[0] - center[0]).hypot(to[1] - center[1]);
                    let sweep = arc_sweep([a[0], a[1]], [to[0], to[1]], *center, *ccw);
                    let a0 = (a[1] - center[1]).atan2(a[0] - center[0]);
                    Some((*center, r0, r1, a0, if *ccw { sweep } else { -sweep }))
                }
                _ => None,
            };
            let from = at.unwrap_or(end);
            let n = at.map_or(Ok(0), |a| self.sample_count(move_len(a, m), step))?;
            let along = |i: usize| {
                let t = if n == 0 { 1.0 } else { i as f64 / n as f64 };
                let z = from[2] + (end[2] - from[2]) * t;
                match arc {
                    Some((c, r0, r1, a0, sweep)) => {
                        let (ang, r) = (a0 + sweep * t, r0 + (r1 - r0) * t);
                        [c[0] + r * ang.cos(), c[1] + r * ang.sin(), z]
                    }
                    None => [from[0] + (end[0] - from[0]) * t, from[1] + (end[1] - from[1]) * t, z],
                }
            };
            for p in (0..=n).map(along) {
                if until_ask == 0 {
                    if !wanted() {
                        return Err(CamError::Stopped);
                    }
                    until_ask = POSITIONS_PER_ASK;
                }
                until_ask -= 1;
                report.min_z = Some(report.min_z.map_or(p[2], |z: f64| z.min(p[2])));
                if p[2] < self.bottom - 1e-6 {
                    report.below_stock = true;
                }
                // Above the stock's top there is nothing to cut.
                if p[2] < self.ceiling {
                    self.stamp(cutter, p, rapid, &mut report);
                }
            }
            at = Some(end);
        }
        if let Some(tops) = tops {
            self.settle(&tops, wanted)?;
        }
        report.removed_mm3 = self.removed_mm3() - before;
        Ok(report)
    }

    /// Refuses a run that would take too long, before any of it is cut.
    fn check_work(&mut self, cutter: &Cutter, path: &Toolpath, step: f64) -> Result<(), CamError> {
        // The most cells one position of the cutter can cover.
        let across = 2.0 * cutter.radius() / self.cell + 2.0;
        let covered = across.min(self.nx as f64) * across.min(self.ny as f64);
        let (mut stamps, mut visits) = (0u64, 0.0);
        let mut at: Option<[f64; 3]> = None;
        for m in &path.moves {
            let end = m.end();
            let n = at.map_or(Ok(0), |a| self.sample_count(move_len(a, m), step))? as u64 + 1;
            stamps = stamps.saturating_add(n);
            if end[2] < self.ceiling || at.is_some_and(|a| a[2] < self.ceiling) {
                visits += n as f64 * covered;
            }
            at = Some(end);
        }
        if self.stamps.saturating_add(stamps) > MAX_STAMPS || visits > MAX_VISITS {
            return Err(CamError::TooLarge("The simulation would take too many steps; use a larger cell size.".to_string()));
        }
        self.stamps += stamps;
        Ok(())
    }

    fn sample_count(&self, len: f64, step: f64) -> Result<usize, CamError> {
        let n = (len / step).ceil();
        if !n.is_finite() || n > MAX_STAMPS as f64 {
            return Err(CamError::TooLarge("A move is too long for this cell size; use a larger cell size.".to_string()));
        }
        Ok((n as usize).max(1))
    }

    /// Lowers the cells whose centres the cutter covers at `p` to its surface there.
    fn stamp(&mut self, cutter: &Cutter, p: [f64; 3], rapid: bool, report: &mut Report) {
        let r = cutter.radius();
        let lo = |v: f64, o: f64, n: usize| (((v - r - o) / self.cell).floor().max(0.0) as usize).min(n);
        let hi = |v: f64, o: f64, n: usize| (((v + r - o) / self.cell).ceil().max(0.0) as usize).min(n);
        let (x0, x1) = (lo(p[0], self.origin[0], self.nx), hi(p[0], self.origin[0], self.nx));
        let (y0, y1) = (lo(p[1], self.origin[1], self.ny), hi(p[1], self.origin[1], self.ny));
        let mut crashed = false;
        for iy in y0..y1 {
            for ix in x0..x1 {
                let c = self.centre(ix, iy);
                let Some(top) = self.top.get_mut(iy * self.nx + ix) else { continue };
                // The cutter's lowest point is above it: most cells, cut by the position before.
                if p[2] >= *top {
                    continue;
                }
                let Some(h) = cutter.profile((c[0] - p[0]).hypot(c[1] - p[1])) else { continue };
                let z = p[2] + h;
                if z < *top {
                    crashed |= rapid && *top - z > RAPID_EPS;
                    *top = z.max(self.bottom);
                }
            }
        }
        if crashed {
            report.rapid_in_material += 1;
            report.first_rapid_in_material.get_or_insert(p);
        }
    }

    /// Compares the simulated surface with `target(x, y)`, the height the finished part should
    /// have. A cell is judged against the lowest and highest target within one cell of it, so a
    /// wall that falls between two cells is not reported as an error; `tol` is the height
    /// difference, in mm, that still counts as equal.
    pub fn compare(&self, target: &dyn Fn(P) -> f64, tol: f64) -> Comparison {
        let tol = if tol.is_finite() { tol.max(0.0) } else { 0.0 };
        let mut c = Comparison {
            cells: self.nx * self.ny,
            overcut_cells: 0,
            residual_cells: 0,
            max_overcut: 0.0,
            max_residual: 0.0,
            overcut_mm3: 0.0,
            residual_mm3: 0.0,
        };
        let d = self.cell;
        let area = self.cell * self.cell;
        for iy in 0..self.ny {
            for ix in 0..self.nx {
                let Some(&h) = self.top.get(iy * self.nx + ix) else { continue };
                let p = self.centre(ix, iy);
                let ts = [target(p), target([p[0] + d, p[1]]), target([p[0] - d, p[1]]), target([p[0], p[1] + d]), target([p[0], p[1] - d])];
                let lo = ts.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = ts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                if h < lo - tol {
                    c.overcut_cells += 1;
                    c.max_overcut = c.max_overcut.max(lo - h);
                    c.overcut_mm3 += (lo - h) * area;
                } else if h > hi + tol {
                    c.residual_cells += 1;
                    c.max_residual = c.max_residual.max(h - hi);
                    c.residual_mm3 += (h - hi) * area;
                }
            }
        }
        c
    }
}
