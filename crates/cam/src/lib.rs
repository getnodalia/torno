// SPDX-License-Identifier: MIT OR Apache-2.0
//! Nodalia's own milling and turning: toolpaths for facing, contours, pockets with islands and drilling, the
//! roughing of a surface of any shape, passes side by side over it and along its walls, and the G-code
//! that runs them.
//!
//! Everything is in millimetres with the stock's top face at `z = 0`; cuts go to negative `z`
//! and `safe_z` is the positive height where the tool may travel. Every number from outside
//! (outlines, tool sizes, depths) is hostile: bad input returns a [`CamError`] naming what is
//! wrong, never a panic. The crate has no dependencies.
//!
//! Limits, stated plainly: outlines are flattened by the caller and followed in straight
//! segments (arcs and helixes exist only where an operation makes them: [`bore`]), a pocket is
//! cleared in concentric rings entered by a straight plunge or, when asked, a ramp along each
//! ring (no helical entry), [`open_pocket`] knows only what it is told stands,
//! [`parallel`], [`rough`] and [`waterline`] see a surface as triangles and not the tool's shank or
//! holder, the stock simulation ([`Simulation`]) is a sampled height map accurate to one cell, cutters are flat, V or
//! round-edged, and nothing has run on a real machine.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod drop;
mod finished;
mod left;
mod library;
mod mill;
mod offset;
mod open;
mod ops;
mod parallel;
mod post;
mod rough;
mod setup;
mod sim;
mod turn;

use std::fmt;

pub use finished::{Finished, Surface, finished};
pub use left::Placement;
pub use library::{Library, LibraryTool, MAX_NAME, MAX_TOOLS, ToolKind};
pub use mill::{bore, chamfer, slot};
pub use open::{open_pocket, section};
pub use ops::{Entry, PITCH_RANGE, RAMP_RANGE, Side, bore_cycles, contour, contour_with, drill, drill_cycles, facing, pocket, pocket_with, tap};
pub use parallel::{Parallel, parallel, scallop};
pub use post::{Dialect, MAX_STEPS, Step, post, post_with, program};
pub use rough::{Levels, rough, waterline};
pub use setup::{Block, Material, Setup, SheetLine, Travel, Turned, direction, feeds_speeds, setup_sheet};
pub use sim::{Comparison, Cutter, Report, Simulation, Stock};
pub use turn::{
    Bar, Bore, MAX_PROFILE, THREAD_DEPTH, Thread, TurnCut, TurnReport, TurnStep, TurnTool, Turning, bore_simulation, hollow_simulation, post_turn,
    turn_bore_finish, turn_bore_outline, turn_bore_rough, turn_face, turn_finish, turn_outline, turn_part, turn_rough, turn_simulation, turn_thread,
};

/// A point in the XY plane.
pub type P = [f64; 2];

/// What was wrong with a request.
#[derive(Clone, Debug, PartialEq)]
pub enum CamError {
    /// A number was not finite, or a size was not positive.
    Invalid(String),
    /// The request would take more points or passes than the limits allow.
    TooLarge(String),
    /// The shape cannot be cut as asked (for example a pocket narrower than the tool).
    Unsupported(String),
    /// Whoever asked no longer wants the answer.
    Stopped,
}

impl fmt::Display for CamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CamError::Invalid(m) | CamError::TooLarge(m) | CamError::Unsupported(m) => f.write_str(m),
            CamError::Stopped => f.write_str("Stopped."),
        }
    }
}

impl std::error::Error for CamError {}

pub(crate) fn invalid(m: &str) -> CamError {
    CamError::Invalid(m.to_string())
}

/// An end mill (or a drill, for [`drill`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tool {
    /// Cutting diameter, mm.
    pub diameter: f64,
    /// Feed along the cut, mm/min.
    pub feed: f64,
    /// Feed when going down into the material, mm/min.
    pub plunge_feed: f64,
    /// Spindle speed, rev/min.
    pub spindle_rpm: f64,
    /// The radius of its rounded edge, mm: 0 for a flat end mill, half the diameter for a ball.
    pub corner: f64,
}

impl Tool {
    pub(crate) fn check(&self) -> Result<(), CamError> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if !(ok(self.diameter) && ok(self.feed) && ok(self.plunge_feed) && ok(self.spindle_rpm)) {
            return Err(invalid("The tool's diameter, feeds and spindle speed must be positive numbers."));
        }
        // G-code carries three decimals: anything smaller would be written as F0 or S0.
        if [self.feed, self.plunge_feed, self.spindle_rpm].iter().any(|v| !(MIN_WRITTEN..=1e6).contains(v)) {
            return Err(invalid("The feeds and the spindle speed must be between 0.001 and 1000000."));
        }
        if self.diameter > 1000.0 {
            return Err(invalid("The tool's diameter is not credible (over 1000 mm)."));
        }
        if !(self.corner >= 0.0 && self.corner <= self.diameter / 2.0 + 1e-9) {
            return Err(invalid("The radius of the tool's edge goes from 0 (flat) to half its diameter (a ball)."));
        }
        Ok(())
    }
}

/// How deep and how fast an operation cuts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// Total depth below the stock top, mm (positive).
    pub depth: f64,
    /// Deepest single pass, mm (positive).
    pub step_down: f64,
    /// Travel height above the stock top, mm (positive).
    pub safe_z: f64,
    /// Distance between pocket rings or facing lines as a fraction of the tool diameter, in
    /// `(0, 0.5]`.
    pub stepover: f64,
}

/// The smallest length or speed a program can carry: its numbers have three decimals.
const MIN_WRITTEN: f64 = 1e-3;
/// The largest depth or travel height accepted, mm.
pub(crate) const MAX_HEIGHT: f64 = 10_000.0;
/// Most moves one operation may take, canned cycles written out. Two million are already some
/// 40 MB of G-code; the limits on lines, holes and passes would allow hundreds of times more
/// together than fits in memory.
pub const MAX_MOVES: usize = 2_000_000;

/// Whether `moves` moves (a count worked out before writing them) are too many.
pub(crate) fn check_moves(moves: f64) -> Result<(), CamError> {
    if moves > MAX_MOVES as f64 {
        return Err(CamError::TooLarge(format!(
            "The program would take more than {MAX_MOVES} moves; raise the step down, the stepover or the peck."
        )));
    }
    Ok(())
}

/// Most depth passes one operation may take.
pub(crate) const MAX_PASSES: usize = 2000;

impl Cut {
    pub(crate) fn check(&self) -> Result<(), CamError> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if !(ok(self.depth) && ok(self.step_down) && ok(self.safe_z)) {
            return Err(invalid("The depth, the step down and the safe height must be positive numbers."));
        }
        if !((MIN_WRITTEN..=MAX_HEIGHT).contains(&self.depth) && (MIN_WRITTEN..=MAX_HEIGHT).contains(&self.safe_z)) {
            return Err(invalid("The depth and the safe height must be between 0.001 and 10000 mm."));
        }
        if !(self.stepover.is_finite() && self.stepover > 0.0 && self.stepover <= 0.5) {
            return Err(CamError::Unsupported("The stepover must be above 0 and at most half the tool.".to_string()));
        }
        if self.depth / self.step_down > MAX_PASSES as f64 {
            return Err(CamError::TooLarge(format!("More than {MAX_PASSES} depth passes; raise the step down.")));
        }
        Ok(())
    }

    /// How many passes of at most the step down reach the depth. A millionth of a step over a whole
    /// number is rounding, not another pass.
    pub(crate) fn passes(&self) -> usize {
        (self.depth / self.step_down - 1e-6).ceil().max(1.0) as usize
    }

    /// The depth of every pass, shallowest first, the last one at the full depth.
    pub(crate) fn levels(&self) -> Vec<f64> {
        let n = self.passes();
        (1..=n).map(|i| -(self.depth * i as f64 / n as f64)).collect()
    }
}

/// One tool move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// Travel at the machine's rapid rate.
    Rapid([f64; 3]),
    /// A cut at the given feed, mm/min.
    Feed([f64; 3], f64),
    /// An arc in the XY plane about `center` (absolute), counter-clockwise when `ccw`, ending at
    /// `to`; `to`'s `z` may differ from the start's, which makes it a helix. Ending at the start's
    /// XY means a full turn. Feed in mm/min.
    Arc { to: [f64; 3], center: P, ccw: bool, feed: f64 },
    /// A canned cycle at `at`: down from the retract plane `retract` to `bottom` (negative,
    /// below the stock top) at `feed`, and out to the plane at the end. For a [`CycleKind::Drill`]
    /// it goes in `pecks` equal pecks with the chips cleared to the plane between them; `pecks`
    /// of 1 is a plain drill (G81), more is a peck drill (G83). A tap (G84) or a bore (G85)
    /// goes in once and comes out at the same feed, and ignores `pecks`. The program writes it
    /// as one line; every other consumer sees it as the moves [`Toolpath::expanded`] gives.
    Cycle { kind: CycleKind, at: P, retract: f64, bottom: f64, pecks: u32, feed: f64 },
}

/// What a canned cycle does at the bottom and on the way out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CycleKind {
    /// Drilling: G81, or G83 when it pecks. Out at the rapid rate.
    Drill,
    /// Tapping, G84: the spindle reverses at the bottom and the tap backs out at the same feed.
    /// Needs a control with rigid tapping; the feed is the pitch times the spindle speed.
    Tap,
    /// Boring, G85: in at the feed and out at the feed, so the bar leaves a clean wall.
    Bore,
}

impl Move {
    pub fn end(&self) -> [f64; 3] {
        match self {
            Move::Rapid(p) | Move::Feed(p, _) => *p,
            Move::Arc { to, .. } => *to,
            Move::Cycle { at, retract, .. } => [at[0], at[1], *retract],
        }
    }
}

/// The angle an arc from `from` to `to` about `center` sweeps, in radians, in `(0, 2π]`.
pub(crate) fn arc_sweep(from: P, to: P, center: P, ccw: bool) -> f64 {
    let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
    let a1 = (to[1] - center[1]).atan2(to[0] - center[0]);
    let mut s = if ccw { a1 - a0 } else { a0 - a1 };
    // Equal end points are a full turn, not no move.
    while s <= 1e-9 {
        s += std::f64::consts::TAU;
    }
    while s > std::f64::consts::TAU + 1e-9 {
        s -= std::f64::consts::TAU;
    }
    s
}

/// Length of the move that goes from `at` to `m`'s end.
pub(crate) fn move_len(at: [f64; 3], m: &Move) -> f64 {
    match m {
        Move::Arc { to, center, ccw, .. } => {
            let r = (at[0] - center[0]).hypot(at[1] - center[1]);
            let flat = r * arc_sweep([at[0], at[1]], [to[0], to[1]], *center, *ccw);
            flat.hypot(to[2] - at[2])
        }
        other => dist3(at, other.end()),
    }
}

/// A stretch of a toolpath that is all cutting or all travel, for drawing it.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub cutting: bool,
    pub points: Vec<[f64; 3]>,
    /// When the tool is at each point, in seconds from the start of the path.
    pub seconds: Vec<f64>,
}

/// The moves of one operation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toolpath {
    pub moves: Vec<Move>,
}

impl Toolpath {
    pub(crate) fn rapid(&mut self, p: [f64; 3]) {
        self.moves.push(Move::Rapid(p));
    }

    pub(crate) fn feed(&mut self, p: [f64; 3], f: f64) {
        self.moves.push(Move::Feed(p, f));
    }

    pub(crate) fn arc(&mut self, to: [f64; 3], center: P, ccw: bool, f: f64) {
        self.moves.push(Move::Arc { to, center, ccw, feed: f });
    }

    /// The same program with each canned cycle written out as plain moves: rapid to the plane,
    /// a feed to each peck depth with the chips cleared between, and out to the plane. Borrowed
    /// when there is no cycle.
    pub fn expanded(&self) -> std::borrow::Cow<'_, Toolpath> {
        if !self.moves.iter().any(|m| matches!(m, Move::Cycle { .. })) {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut out = Toolpath::default();
        for m in &self.moves {
            let Move::Cycle { kind, at, retract, bottom, pecks, feed } = *m else {
                out.moves.push(*m);
                continue;
            };
            if kind != CycleKind::Drill {
                out.rapid([at[0], at[1], retract]);
                out.feed([at[0], at[1], bottom], feed);
                out.feed([at[0], at[1], retract], feed);
                continue;
            }
            let n = pecks.max(1);
            out.rapid([at[0], at[1], retract]);
            for i in 1..=n {
                let z = bottom * f64::from(i) / f64::from(n);
                out.feed([at[0], at[1], z], feed);
                out.rapid([at[0], at[1], retract]);
                if i < n {
                    out.rapid([at[0], at[1], z + 0.5]);
                }
            }
        }
        std::borrow::Cow::Owned(out)
    }

    /// The path as polylines to draw, each starting where the one before ended: cycles written
    /// out, arcs in steps of at most ten degrees, with travel at `rapid` mm/min as in
    /// [`Toolpath::estimated_seconds`]. Stops after `max_points`; the flag says whether it did, and
    /// then the rest of the path is missing.
    pub fn runs(&self, max_points: usize, rapid: f64) -> (Vec<Run>, bool) {
        let mut runs: Vec<Run> = Vec::new();
        let mut at: Option<[f64; 3]> = None;
        let mut total = 0usize;
        let mut now = 0.0;
        for m in &self.expanded().moves {
            let end = m.end();
            let Some(a) = at.replace(end) else { continue };
            let cutting = !matches!(m, Move::Rapid(_));
            let mut points = Vec::new();
            if let Move::Arc { to, center, ccw, .. } = m {
                let sweep = arc_sweep([a[0], a[1]], [to[0], to[1]], *center, *ccw);
                let r = (a[0] - center[0]).hypot(a[1] - center[1]);
                let a0 = (a[1] - center[1]).atan2(a[0] - center[0]);
                let n = (sweep / 10f64.to_radians()).ceil().max(1.0) as usize;
                for i in 1..n {
                    let t = i as f64 / n as f64;
                    let ang = a0 + if *ccw { sweep * t } else { -sweep * t };
                    points.push([center[0] + r * ang.cos(), center[1] + r * ang.sin(), a[2] + (to[2] - a[2]) * t]);
                }
            }
            points.push(end);
            // The points of a move are evenly apart.
            let (whole, n) = (move_seconds(a, m, rapid), points.len());
            let mut seconds: Vec<f64> = (1..=n).map(|i| now + whole * i as f64 / n as f64).collect();
            total += n;
            if total > max_points {
                return (runs, true);
            }
            match runs.last_mut().filter(|r| r.cutting == cutting) {
                Some(run) => {
                    run.points.append(&mut points);
                    run.seconds.append(&mut seconds);
                }
                None => {
                    points.insert(0, a);
                    seconds.insert(0, now);
                    runs.push(Run { cutting, points, seconds });
                }
            }
            now += whole;
        }
        (runs, false)
    }

    /// Length of all cutting moves, mm.
    pub fn cutting_length(&self) -> f64 {
        let mut at: Option<[f64; 3]> = None;
        let mut total = 0.0;
        for m in &self.expanded().moves {
            if let (Move::Feed(..) | Move::Arc { .. }, Some(a)) = (m, at) {
                total += move_len(a, m);
            }
            at = Some(m.end());
        }
        total
    }

    /// Machining time in seconds, with travel at `rapid` mm/min (zero or negative counts as
    /// no travel time).
    pub fn estimated_seconds(&self, rapid: f64) -> f64 {
        let mut at: Option<[f64; 3]> = None;
        let mut secs = 0.0;
        for m in &self.expanded().moves {
            if let Some(a) = at {
                secs += move_seconds(a, m, rapid);
            }
            at = Some(m.end());
        }
        secs
    }

    /// The lowest `z` the tool reaches.
    pub fn min_z(&self) -> Option<f64> {
        self.expanded().moves.iter().map(|m| m.end()[2]).reduce(f64::min)
    }
}

/// How long a move from `a` takes, with travel at `rapid` mm/min (zero or negative is no time).
fn move_seconds(a: [f64; 3], m: &Move, rapid: f64) -> f64 {
    let speed = match m {
        Move::Feed(_, f) | Move::Arc { feed: f, .. } => *f,
        Move::Rapid(_) => rapid,
        // Written out before it is timed.
        Move::Cycle { .. } => 0.0,
    };
    if speed > 0.0 { move_len(a, m) / speed * 60.0 } else { 0.0 }
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests;
