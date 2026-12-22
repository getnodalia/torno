// SPDX-License-Identifier: MIT OR Apache-2.0
//! What earlier setups left of a block, for the next one that holds the part another way.
//!
//! A height map knows one direction. The material left after several setups is what lies in the
//! block and under every setup's map, so a later setup's map is worked out by going down each of its
//! columns to the first such point. Material and air may alternate further down (a pocket cut from
//! the other side): the volume taken off counts only the material, and a column cut through into
//! such a hollow goes on to the material under it.

use std::sync::Arc;

use crate::sim::{MAX_VISITS, POSITIONS_PER_ASK};
use crate::{CamError, Simulation, Stock, invalid};

/// Where a program's axes are in the part: its zero and its three directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub z: [f64; 3],
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Placement {
    /// Whether the directions are square to each other, one long and right-handed.
    pub(crate) fn check(&self) -> Result<(), CamError> {
        let (x, y, z) = (self.x, self.y, self.z);
        let cross = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let square = near(dot(x, x), 1.0) && near(dot(y, y), 1.0) && near(dot(x, y), 0.0) && (0..3).all(|k| near(cross[k], z[k]));
        if square && self.origin.iter().all(|v| v.is_finite() && v.abs() <= 1e7) {
            Ok(())
        } else {
            Err(invalid("A setup's axes must be three square directions, and its zero a point."))
        }
    }

    pub(crate) fn to_part(self, p: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| self.origin[k] + self.x[k] * p[0] + self.y[k] * p[1] + self.z[k] * p[2])
    }

    pub(crate) fn in_program(self, p: [f64; 3]) -> [f64; 3] {
        let d = [0, 1, 2].map(|k| p[k] - self.origin[k]);
        [dot(d, self.x), dot(d, self.y), dot(d, self.z)]
    }
}

/// The material a later setup starts from.
#[derive(Clone, Debug)]
pub(crate) struct Left {
    here: Placement,
    earlier: Vec<(Placement, Arc<Simulation>)>,
    /// Taken off in this setup so far.
    pub(crate) removed_mm3: f64,
}

impl Left {
    /// What is left after `earlier`, seen from `here`.
    pub(crate) fn of(here: Placement, earlier: &[(Placement, Arc<Simulation>)]) -> Self {
        Self { here, earlier: earlier.to_vec(), removed_mm3: 0.0 }
    }

    /// The first of the setups that took off the material that was at a point.
    pub(crate) fn taken_by(&self, p: [f64; 3]) -> Option<usize> {
        let part = self.here.to_part(p);
        self.earlier.iter().position(|(place, sim)| {
            let q = place.in_program(part);
            q[2] > sim.top_near(q[0], q[1]) + 1e-9
        })
    }

    /// Whether there was material at a point of this setup before it began.
    pub(crate) fn solid(&self, p: [f64; 3]) -> bool {
        let part = self.here.to_part(p);
        self.earlier.iter().enumerate().all(|(n, (place, sim))| {
            let q = place.in_program(part);
            // The first setup's block is the block; the later ones' boxes only lie round it.
            let within = n > 0 || (0..3).all(|k| q[k] >= sim.block.0[k] - 1e-9 && q[k] <= sim.block.1[k] + 1e-9);
            within && q[2] <= sim.top_near(q[0], q[1]) + 1e-9
        })
    }

    /// The first point with material going from `from` towards `to` over `at`, in steps of `step`.
    fn first(&self, at: [f64; 2], from: f64, to: f64, step: f64) -> Option<f64> {
        let solid = |z: f64| self.solid([at[0], at[1], z]);
        let way = (to - from).signum();
        // The end itself lies on the block's face.
        let from = from + way * 1e-7;
        if solid(from) {
            return Some(from - way * 1e-7);
        }
        let n = ((to - from).abs() / step).ceil() as usize;
        let (mut air, mut found) = (from, None);
        for i in 1..=n {
            let z = if i == n { to - way * 1e-7 } else { from + way * step * i as f64 };
            if solid(z) {
                found = Some(z);
                break;
            }
            air = z;
        }
        let mut found = found?;
        while (found - air).abs() > 1e-9 {
            let half = (found + air) / 2.0;
            if solid(half) {
                found = half;
            } else {
                air = half;
            }
        }
        Some(found)
    }

    /// How much of the column over `at` between two heights was material.
    fn length(&self, at: [f64; 2], low: f64, high: f64, step: f64) -> f64 {
        let n = ((high - low) / step).ceil().max(1.0);
        let one = (high - low) / n;
        (0..n as usize).filter(|i| self.solid([at[0], at[1], low + (*i as f64 + 0.5) * one])).count() as f64 * one
    }
}

impl Simulation {
    /// The next setup of a part: the block with everything the setups in `earlier` cut from it, in
    /// their order, seen from `here`. Given up with [`CamError::Stopped`] soon after `wanted` says no.
    pub fn after(earlier: &[(Placement, Arc<Simulation>)], here: &Placement, cell: f64, wanted: &dyn Fn() -> bool) -> Result<Simulation, CamError> {
        let Some((block_at, first)) = earlier.first() else {
            return Err(invalid("There is no earlier setup to start from."));
        };
        here.check()?;
        earlier.iter().try_for_each(|(place, _)| place.check())?;
        // The block's corners as this setup sees them.
        let (low, high) = first.block;
        let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for corner in 0..8 {
            let p = [0, 1, 2].map(|k| if corner >> k & 1 == 0 { low[k] } else { high[k] });
            let p = here.in_program(block_at.to_part(p));
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let height = max[2] - min[2];
        let mut sim = Simulation::new(&Stock { min: [min[0], min[1]], max: [max[0], max[1]], thickness: height }, cell)?;
        let left = Left::of(*here, earlier);
        let step = cell / 2.0;
        if sim.top.len() as f64 * (height / step) * earlier.len() as f64 > MAX_VISITS {
            return Err(CamError::TooLarge("The material left would take too many steps to work out; use a larger cell size.".to_string()));
        }
        // The highest and the lowest material there is; the part rests on the lowest.
        let (mut ceiling, mut bottom) = (f64::NEG_INFINITY, max[2]);
        let mut tops = Vec::with_capacity(sim.top.len());
        for i in 0..sim.top.len() {
            if i % POSITIONS_PER_ASK as usize == 0 && !wanted() {
                return Err(CamError::Stopped);
            }
            let at = sim.centre(i % sim.columns(), i / sim.columns());
            let top = left.first(at, max[2], min[2], step);
            if let Some(top) = top {
                ceiling = ceiling.max(top);
                if let Some(low) = left.first(at, min[2], bottom, step) {
                    bottom = bottom.min(low);
                }
            }
            tops.push(top);
        }
        if !ceiling.is_finite() {
            return Err(invalid("The earlier setups left nothing of the block."));
        }
        sim.top = tops.into_iter().map(|top| top.unwrap_or(bottom)).collect();
        (sim.bottom, sim.ceiling) = (bottom, ceiling);
        (sim.block.0[2], sim.block.1[2]) = (min[2], max[2]);
        sim.left = Some(left);
        Ok(sim)
    }

    /// The material height over a point, that of the nearest cell when it is beside the map.
    fn top_near(&self, x: f64, y: f64) -> f64 {
        let near = |v: f64, n: usize| (v.max(0.0) as usize).min(n.saturating_sub(1));
        let ix = near((x - self.block.0[0]) / self.cell_size(), self.columns());
        let iy = near((y - self.block.0[1]) / self.cell_size(), self.top.len() / self.columns().max(1));
        self.top.get(iy * self.columns() + ix).copied().unwrap_or(f64::NEG_INFINITY)
    }

    /// After a run in a later setup: counts the material it took off since the map was `before`, and
    /// takes each column it cut into a hollow on to the material under that.
    pub(crate) fn settle(&mut self, before: &[f64], wanted: &dyn Fn() -> bool) -> Result<(), CamError> {
        let Some(mut left) = self.left.take() else { return Ok(()) };
        let step = self.cell_size() / 2.0;
        let mut taken = 0.0;
        for (i, was) in before.iter().enumerate() {
            let Some(now) = self.top.get(i).copied() else { continue };
            if now >= *was {
                continue;
            }
            if i % POSITIONS_PER_ASK as usize == 0 && !wanted() {
                self.left = Some(left);
                return Err(CamError::Stopped);
            }
            let at = self.centre(i % self.columns(), i / self.columns());
            taken += left.length(at, now, *was, step);
            let under = if now > self.bottom { left.first(at, now, self.bottom, step) } else { None };
            if let Some(top) = self.top.get_mut(i) {
                *top = under.unwrap_or(self.bottom);
            }
        }
        left.removed_mm3 += taken * self.cell_size() * self.cell_size();
        self.left = Some(left);
        Ok(())
    }
}
