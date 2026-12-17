// SPDX-License-Identifier: MIT OR Apache-2.0
//! Material-removal simulation of a toolpath on a block of stock.
//!
//! The stock is a height map: one top height per square cell, the block's top at `z = 0` and its
//! bottom at `-thickness`. Every move is walked in steps of at most half a cell and the cutter's
//! profile is stamped at each step, so a cell ends at the lowest height any pass of the cutter
//! reached over it. That is a sampled swept volume: walls and floors are right to about one cell
//! (the cell centre decides whether it is inside the cutter), not exactly, and the cell size is
//! the accuracy the caller asks for. Only flat and V cutters are modelled (a drill is a flat
//! cutter here: its point is not).
//!
//! What it checks, besides how much was removed: a rapid move that cuts material (the tool would
//! crash at full speed), a cut below the stock's bottom (the tool reaches the table or fixture),
//! and, against a target surface the caller gives, material left standing and material cut away
//! that should have stayed (a gouge).

use crate::{CamError, Move, P, Toolpath, arc_sweep, invalid};

/// Most cells a height map may have.
const MAX_CELLS: usize = 4_000_000;
/// Most cutter positions one simulation may stamp.
const MAX_STAMPS: u64 = 40_000_000;
/// A rapid counts as cutting only when it takes off more than this, mm (numerical noise).
const RAPID_EPS: f64 = 1e-4;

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
}

impl Cutter {
    fn check(&self) -> Result<(), CamError> {
        match *self {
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
            Cutter::Flat { diameter } | Cutter::V { diameter, .. } => diameter / 2.0,
        }
    }

    /// Height of the cutter's surface above its lowest point at distance `r` from the axis, or
    /// `None` outside the cutter.
    fn profile(&self, r: f64) -> Option<f64> {
        match *self {
            Cutter::Flat { diameter } => (r <= diameter / 2.0).then_some(0.0),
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
    bottom: f64,
    top: Vec<f64>,
    stamps: u64,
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
        Ok(Simulation { origin: stock.min, cell, nx, ny, bottom: -stock.thickness, top: vec![0.0; nx * ny], stamps: 0 })
    }

    pub fn cell_size(&self) -> f64 {
        self.cell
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

    /// Material removed so far from the whole block, mm³.
    pub fn removed_mm3(&self) -> f64 {
        -self.top.iter().sum::<f64>() * self.cell * self.cell
    }

    fn centre(&self, ix: usize, iy: usize) -> P {
        [self.origin[0] + (ix as f64 + 0.5) * self.cell, self.origin[1] + (iy as f64 + 0.5) * self.cell]
    }

    /// Cells whose centres the cutter at `(x, y)` covers, with the cutter's height there.
    fn footprint(&self, cutter: &Cutter, x: f64, y: f64, mut f: impl FnMut(usize, f64)) {
        let r = cutter.radius();
        let lo = |v: f64, o: f64, n: usize| (((v - r - o) / self.cell).floor().max(0.0) as usize).min(n);
        let hi = |v: f64, o: f64, n: usize| (((v + r - o) / self.cell).ceil().max(0.0) as usize).min(n);
        let (x0, x1) = (lo(x, self.origin[0], self.nx), hi(x, self.origin[0], self.nx));
        let (y0, y1) = (lo(y, self.origin[1], self.ny), hi(y, self.origin[1], self.ny));
        for iy in y0..y1 {
            for ix in x0..x1 {
                let c = self.centre(ix, iy);
                if let Some(h) = cutter.profile((c[0] - x).hypot(c[1] - y)) {
                    f(iy * self.nx + ix, h);
                }
            }
        }
    }

    /// Cuts the toolpath with `cutter` and reports what it found.
    pub fn run(&mut self, cutter: &Cutter, path: &Toolpath) -> Result<Report, CamError> {
        cutter.check()?;
        let before = self.removed_mm3();
        let mut report = Report { removed_mm3: 0.0, rapid_in_material: 0, first_rapid_in_material: None, below_stock: false, min_z: None };
        let step = self.cell / 2.0;
        let mut at: Option<[f64; 3]> = None;
        for m in &path.expanded().moves {
            let end = m.end();
            if !(end[0].is_finite() && end[1].is_finite() && end[2].is_finite()) {
                return Err(invalid("A move has a coordinate that is not a number."));
            }
            let rapid = matches!(m, Move::Rapid(_));
            let samples = match (at, m) {
                (None, _) => vec![end],
                (Some(a), Move::Arc { to, center, ccw, .. }) => {
                    let r0 = (a[0] - center[0]).hypot(a[1] - center[1]);
                    let r1 = (to[0] - center[0]).hypot(to[1] - center[1]);
                    let sweep = arc_sweep([a[0], a[1]], [to[0], to[1]], *center, *ccw);
                    let len = ((r0 + r1) / 2.0 * sweep).hypot(to[2] - a[2]);
                    let n = self.sample_count(len, step)?;
                    let a0 = (a[1] - center[1]).atan2(a[0] - center[0]);
                    let dir = if *ccw { 1.0 } else { -1.0 };
                    (0..=n)
                        .map(|i| {
                            let t = i as f64 / n as f64;
                            let ang = a0 + dir * sweep * t;
                            let r = r0 + (r1 - r0) * t;
                            [center[0] + r * ang.cos(), center[1] + r * ang.sin(), a[2] + (to[2] - a[2]) * t]
                        })
                        .collect()
                }
                (Some(a), _) => {
                    let len = ((end[0] - a[0]).powi(2) + (end[1] - a[1]).powi(2) + (end[2] - a[2]).powi(2)).sqrt();
                    let n = self.sample_count(len, step)?;
                    (0..=n)
                        .map(|i| {
                            let t = i as f64 / n as f64;
                            [a[0] + (end[0] - a[0]) * t, a[1] + (end[1] - a[1]) * t, a[2] + (end[2] - a[2]) * t]
                        })
                        .collect()
                }
            };
            for p in samples {
                self.stamps += 1;
                if self.stamps > MAX_STAMPS {
                    return Err(CamError::TooLarge("The simulation would take too many steps; use a larger cell size.".to_string()));
                }
                report.min_z = Some(report.min_z.map_or(p[2], |z: f64| z.min(p[2])));
                if p[2] < self.bottom - 1e-9 {
                    report.below_stock = true;
                }
                self.stamp(cutter, p, rapid, &mut report);
            }
            at = Some(end);
        }
        report.removed_mm3 = self.removed_mm3() - before;
        Ok(report)
    }

    fn sample_count(&self, len: f64, step: f64) -> Result<usize, CamError> {
        let n = (len / step).ceil();
        if !n.is_finite() || n > MAX_STAMPS as f64 {
            return Err(CamError::TooLarge("A move is too long for this cell size; use a larger cell size.".to_string()));
        }
        Ok((n as usize).max(1))
    }

    fn stamp(&mut self, cutter: &Cutter, p: [f64; 3], rapid: bool, report: &mut Report) {
        let bottom = self.bottom;
        let mut crashed = false;
        let mut cells: Vec<(usize, f64)> = Vec::new();
        self.footprint(cutter, p[0], p[1], |i, h| cells.push((i, p[2] + h)));
        for (i, z) in cells {
            if let Some(t) = self.top.get_mut(i)
                && z < *t
            {
                if rapid && *t - z > RAPID_EPS {
                    crashed = true;
                }
                *t = z.max(bottom);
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
