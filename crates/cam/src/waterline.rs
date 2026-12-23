// SPDX-License-Identifier: MIT OR Apache-2.0
//! Finishing a part's walls: at each level once along them, whatever their shape, and then down the
//! same wall to the next. Where the roughing goes on to clear the rest of the level, this does not.

use super::{Level, Levels, Ready, SKIN, levels};
use crate::offset::{Chain, seg_dist};
use crate::ops::run_chain_from;
use crate::{CamError, Cut, P, Surface, Tool, Toolpath, check_moves};

/// Goes along the walls of `part` (its coordinates the program's, the stock's top at `z = 0`) down to
/// `cut.depth`, in levels at most `cut.step_down` apart with one on each level face of the part. The
/// tool keeps the wall on its right, but for a wall that ends, which it goes along out and back. Given
/// up with [`CamError::Stopped`] soon after `wanted` says no.
pub fn waterline(tool: &Tool, cut: &Cut, how: &Levels, part: &Surface, wanted: &dyn Fn() -> bool) -> Result<Toolpath, CamError> {
    let radius = tool.diameter / 2.0;
    let apart = radius / 8.0;
    // Far enough past the part to go all the way round it.
    let ready = Ready::new(tool, cut, how, part, radius + how.leave + 3.0 * apart, apart, wanted)?;
    let depths = levels(cut, part, how.leave, radius * radius)?;
    let mut walls: Vec<Vec<Option<Chain>>> = Vec::with_capacity(depths.len());
    let mut points = 0;
    for z in &depths {
        let found = ready.level(*z).walls(&ready.heights, wanted)?;
        points += found.iter().map(|c| c.points.len()).sum::<usize>();
        check_moves(points as f64)?;
        walls.push(found.into_iter().map(Some).collect());
    }

    let mut tp = Toolpath::default();
    for first in 0..walls.len() {
        for n in 0..walls[first].len() {
            let Some(mut chain) = walls[first][n].take() else { continue };
            let mut at = first;
            let above = |at: usize| if at == 0 { 0.0 } else { depths[at - 1] };
            run_chain_from(&mut tp, &chain, above(at), depths[at], tool, cut.safe_z, how.entry);
            // Down the same wall, for as long as it goes on close by.
            while let (Some(end), Some(below)) = (tp.moves.last().map(|m| m.end()), walls.get_mut(at + 1)) {
                let from = [end[0], end[1]];
                let Some(next) = ready.level(depths[at]).below(from, below, radius) else { break };
                chain = next;
                let mut down = Toolpath::default();
                run_chain_from(&mut down, &chain, depths[at], depths[at + 1], tool, cut.safe_z, how.entry);
                // It stays down: over to where the next begins instead of up, across and down again.
                let mut moves = down.moves.into_iter().peekable();
                let Some(start) = moves.next().map(|m| m.end()) else { break };
                let start = [start[0], start[1], depths[at]];
                tp.moves.pop();
                tp.feed(start, tool.feed);
                // A ramp begins by going down to where the tool is already.
                moves.next_if(|m| m.end() == start);
                tp.moves.extend(moves);
                at += 1;
            }
            check_moves(tp.moves.len() as f64)?;
            if !wanted() {
                return Err(CamError::Stopped);
            }
        }
    }
    ready.kept_out(&mut tp, 0);
    check_moves(tp.moves.len() as f64)?;
    if tp.moves.is_empty() {
        return Err(CamError::Unsupported("There are no walls to follow there that the tool can reach.".to_string()));
    }
    Ok(tp)
}

impl Level<'_> {
    /// The ways along the part at this level: rings, and pieces where the area ends.
    fn walls(&self, heights: &[f64], wanted: &dyn Fn() -> bool) -> Result<Vec<Chain>, CamError> {
        let mut out = Vec::new();
        for (_, mut places) in self.loops(&self.open(heights), wanted)? {
            let closed = places.iter().all(|(_, wall)| *wall);
            if let Some(gap) = places.iter().position(|(_, wall)| !wall) {
                places.rotate_left(gap);
            }
            for piece in places.split(|(_, wall)| !wall) {
                let piece: Vec<P> = piece.iter().map(|(p, _)| *p).collect();
                let points = self.fine(&piece, closed, true);
                if points.len() >= 2 {
                    out.push(Chain { points, closed });
                }
            }
        }
        Ok(out)
    }

    /// Takes the way of the level below nearest `from`, begun there, if the tool can go straight over
    /// to it at this level and it is within `far`.
    fn below(&self, from: P, ways: &mut [Option<Chain>], far: f64) -> Option<Chain> {
        let mut best: Option<(f64, usize, usize, P)> = None;
        let mut offer = |far_off: f64, n: usize, i: usize, p: P| {
            if far_off < best.map_or(far, |b| b.0) {
                best = Some((far_off, n, i, p));
            }
        };
        for (n, way) in ways.iter().enumerate() {
            let Some(way) = way else { continue };
            let count = way.points.len();
            if way.closed {
                for (i, a) in way.points.iter().enumerate() {
                    let b = way.points[(i + 1) % count];
                    offer(seg_dist(from, *a, b), n, i + 1, super::nearest(from, *a, b));
                }
            } else {
                // An open one is begun at whichever end is nearer.
                for i in [0, count - 1] {
                    let p = way.points[i];
                    offer((p[0] - from[0]).hypot(p[1] - from[1]), n, i, p);
                }
            }
        }
        let (off, n, i, p) = best?;
        let steps = 8;
        let clear = (1..steps).all(|k| {
            let t = k as f64 / steps as f64;
            self.free([from[0] + (p[0] - from[0]) * t, from[1] + (p[1] - from[1]) * t])
        });
        // The straight moves along a way stray from it by a hair, and so may where it was left.
        if !clear && off > SKIN {
            return None;
        }
        let mut way = ways.get_mut(n)?.take()?;
        if way.closed {
            let first = i % way.points.len();
            way.points.rotate_left(first);
            way.points.insert(0, p);
        } else if i > 0 {
            way.points.reverse();
        }
        Some(way)
    }
}

#[cfg(test)]
#[path = "waterline_tests.rs"]
mod tests;
