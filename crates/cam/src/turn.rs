// SPDX-License-Identifier: MIT OR Apache-2.0
//! Turning on the outside of a bar: facing, roughing by passes along the axis, a finishing pass
//! along the profile, an ISO metric thread, parting off, a simulation of what is left and the
//! lathe's G-code.
//!
//! The axis is Z, `z = 0` is the part's finished front face and the chuck is toward `-z`. A
//! profile is the part's outline as `[z, radius]` points from the front to the back. In a
//! [`Toolpath`] a point is `[radius, 0, z]` of the tool's tip (the corner its nose would have if
//! it were sharp), and every feed is mm/min.
//!
//! Limits, stated plainly: the tool cuts toward the chuck from outside, so it follows only what
//! rises from the front to the back: a groove or an undercut is left and its volume reported
//! ([`Turning::left_mm3`]). No boring or constant surface speed, and the insert's flank angles
//! are not checked. Threads are external, single start, fed straight in. Nothing has run on a
//! real lathe.

use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::post::num;
use crate::{CamError, MAX_PASSES, Move, Toolpath, check_moves, invalid};

/// The bar in the chuck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    /// Its diameter, mm.
    pub diameter: f64,
    /// Material standing in front of `z = 0`, mm.
    pub face: f64,
}

/// A single-point turning tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnTool {
    /// Radius of the tool's nose, mm: 0 for a sharp point.
    pub nose: f64,
    /// Feed per turn of the spindle, mm.
    pub feed: f64,
    /// Spindle speed, rev/min.
    pub rpm: f64,
    /// Its station in the turret, 1 to 99; the program calls it `T0101`.
    pub number: u32,
}

/// How a turning pass cuts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnCut {
    /// Most taken off the radius in one roughing pass, and off the end in one facing pass, mm.
    pub depth: f64,
    /// Material roughing leaves for the finishing pass, mm.
    pub allowance: f64,
    /// How far clear of the bar the tool travels, mm.
    pub clearance: f64,
}

/// The moves of a turning operation.
#[derive(Clone, Debug, PartialEq)]
pub struct Turning {
    pub path: Toolpath,
    /// Volume of the grooves and undercuts the operation cannot reach and leaves, mm³.
    pub left_mm3: f64,
}

/// An external single-start thread of the 60 degree ISO metric form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    /// Its major diameter, mm: the diameter the blank is turned to.
    pub diameter: f64,
    /// Distance between crests, mm.
    pub pitch: f64,
    /// Where it starts, z: 0 is the front face.
    pub from: f64,
    /// Where the tool pulls out, z, toward the chuck.
    pub to: f64,
    /// Passes down to depth, before one more that takes the spring out. None: as many as keep
    /// the first one at 0.35 mm.
    pub passes: Option<u32>,
}

/// Depth of an external ISO metric thread per pitch: 17/24 of the 60 degree triangle.
pub const THREAD_DEPTH: f64 = 17.0 / 24.0 * 0.866_025_403_784_438_6;
/// The most a thread's first pass takes on the radius when the passes are not given, mm.
const FIRST_BITE: f64 = 0.35;

/// One operation of a lathe program.
#[derive(Clone, Copy, Debug)]
pub struct TurnStep<'a> {
    pub tool: &'a TurnTool,
    pub path: &'a Toolpath,
    /// Its feeds cut a thread: written as `G32`, in step with the spindle.
    pub threading: bool,
}

/// What [`turn_simulation`] found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnReport {
    /// Material taken off, mm³.
    pub removed_mm3: f64,
    /// Deepest the tool went inside the part, mm on the radius.
    pub gouge: f64,
    /// Most material standing outside the part, mm on the radius.
    pub residual: f64,
    /// Positions of rapid moves that were inside material.
    pub rapids_in_material: u64,
}

/// Most points of a profile.
pub const MAX_PROFILE: usize = 2000;
/// Largest radius and length of a turned part, mm.
const MAX_RADIUS: f64 = 1000.0;
const MAX_LENGTH: f64 = 10_000.0;
/// Positions along the axis where a nose's path is worked out.
const SAMPLES: usize = 20_000;
/// A path point this close to the straight line between its neighbours is left out, mm.
const STRAIGHT: f64 = 2e-4;
/// The insert's cutting edge along the axis, mm: the deepest pass too.
const EDGE: f64 = 10.0;
/// Step of the simulation along the axis, mm, and the most steps it takes.
const CELL: f64 = 0.05;
const MAX_CELLS: usize = 200_000;

fn positive(v: f64, most: f64) -> bool {
    v.is_finite() && v > 0.0 && v <= most
}

impl TurnTool {
    fn check(&self) -> Result<(), CamError> {
        if !(self.nose.is_finite() && (0.0..=10.0).contains(&self.nose)) {
            return Err(invalid("The nose radius goes from 0 to 10 mm."));
        }
        if !(positive(self.feed, 10.0) && self.feed >= 0.001 && positive(self.rpm, 1e5) && self.rpm >= 1.0) {
            return Err(invalid("The feed per turn must be 0.001 to 10 mm and the spindle speed 1 to 100000 rev/min."));
        }
        if !(1..=99).contains(&self.number) {
            return Err(invalid("The tool number must be from 1 to 99."));
        }
        Ok(())
    }

    fn per_minute(&self) -> f64 {
        self.feed * self.rpm
    }
}

impl TurnCut {
    fn check(&self) -> Result<(), CamError> {
        if !(positive(self.depth, EDGE) && positive(self.clearance, 100.0) && self.clearance >= 0.1) {
            return Err(invalid("The depth of cut must be above 0 and at most 10 mm, and the clearance 0.1 to 100 mm."));
        }
        if !(self.allowance.is_finite() && (0.0..=10.0).contains(&self.allowance)) {
            return Err(invalid("The finishing allowance goes from 0 to 10 mm."));
        }
        Ok(())
    }

    fn passes(&self, total: f64) -> Result<usize, CamError> {
        let n = (total / self.depth - 1e-6).ceil().max(1.0);
        if n > MAX_PASSES as f64 {
            return Err(CamError::TooLarge(format!("More than {MAX_PASSES} passes; raise the depth of cut.")));
        }
        Ok(n as usize)
    }
}

impl Bar {
    fn check(&self) -> Result<(), CamError> {
        if !(positive(self.diameter, 2.0 * MAX_RADIUS) && self.face.is_finite() && (0.0..=100.0).contains(&self.face)) {
            return Err(invalid("The bar's diameter must be above 0 and the material on its face 0 to 100 mm."));
        }
        Ok(())
    }

    fn radius(&self) -> f64 {
        self.diameter / 2.0
    }
}

fn check_profile(bar: &Bar, profile: &[[f64; 2]]) -> Result<(), CamError> {
    bar.check()?;
    if profile.len() < 2 {
        return Err(invalid("The profile needs at least two points."));
    }
    if profile.len() > MAX_PROFILE {
        return Err(CamError::TooLarge(format!("A profile takes at most {MAX_PROFILE} points.")));
    }
    let mut before = 0.0;
    for &[z, r] in profile {
        let number = || invalid("Each point of the profile is a number: z from -10000 to 0 and a radius from 0 to 1000.");
        if !(z.is_finite() && r.is_finite()) {
            return Err(number());
        }
        if z > before {
            return Err(invalid("The profile starts at z 0 and goes toward the chuck: z must not grow."));
        }
        if !(z >= -MAX_LENGTH && (0.0..=MAX_RADIUS).contains(&r)) {
            return Err(number());
        }
        if r > bar.radius() {
            return Err(invalid("The bar is thinner than the part."));
        }
        before = z;
    }
    if profile.first().is_some_and(|p| p[0] < -1e-9) {
        return Err(invalid("The profile starts at the front face, z 0."));
    }
    if profile.first().map(|p| p[0]) == profile.last().map(|p| p[0]) {
        return Err(invalid("The profile has no length."));
    }
    Ok(())
}

/// The profile as a tool from the front can follow it: never falling toward the chuck.
fn envelope(profile: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(profile.len() + 8);
    let mut most = 0.0;
    let mut before: Option<[f64; 2]> = None;
    for &[z, r] in profile {
        if let Some([z0, r0]) = before
            && r0 < most
            && r > most
        {
            // Where the rise passes the height already reached.
            out.push([z0 + (z - z0) * (most - r0) / (r - r0), most]);
        }
        most = f64::max(most, r);
        out.push([z, most]);
        before = Some([z, r]);
    }
    out
}

/// Volume between the envelope and the profile.
fn unreachable_volume(profile: &[[f64; 2]], reached: &[[f64; 2]]) -> f64 {
    // The solid of revolution of a polyline: a truncated cone per segment.
    let volume = |p: &[[f64; 2]]| -> f64 {
        p.windows(2).map(|w| PI / 3.0 * (w[0][0] - w[1][0]) * (w[0][1] * w[0][1] + w[0][1] * w[1][1] + w[1][1] * w[1][1])).sum()
    };
    let left = volume(reached) - volume(profile);
    if left.abs() < 1e-6 { 0.0 } else { left }
}

/// The height of the centre of a circle of radius `r` resting on the profile at `z`: the profile
/// grown by `r`. In front of the first point and behind the last the profile goes on level.
fn resting(env: &[[f64; 2]], r: f64, z: f64) -> f64 {
    let (Some(first), Some(last)) = (env.first(), env.last()) else { return 0.0 };
    let mut high = 0.0f64;
    if z + r >= first[0] {
        high = first[1] + if z >= first[0] { r } else { (r * r - (first[0] - z).powi(2)).max(0.0).sqrt() };
    }
    if z - r <= last[0] {
        high = high.max(last[1] + if z <= last[0] { r } else { (r * r - (z - last[0]).powi(2)).max(0.0).sqrt() });
    }
    for w in env.windows(2) {
        let ([z0, r0], [z1, r1]) = (w[0], w[1]);
        // The part of the segment the circle stands over.
        let (lo, hi) = (z1.max(z - r), z0.min(z + r));
        if lo > hi {
            continue;
        }
        let at = |p: f64| {
            let h = if z0 > z1 { r0 + (r1 - r0) * (z0 - p) / (z0 - z1) } else { r0.max(r1) };
            h + (r * r - (p - z).powi(2)).max(0.0).sqrt()
        };
        high = high.max(at(lo)).max(at(hi));
        if z0 > z1 {
            // The highest along a sloping line is where the circle touches it.
            let slope = (r1 - r0) / (z0 - z1);
            let touch = z - r * slope / slope.hypot(1.0);
            if touch > lo && touch < hi {
                high = high.max(at(touch));
            }
        }
    }
    high
}

/// The path of the centre of a nose of radius `r` along the profile, as `[z, height]` from the
/// front to the back, straight runs written as their two ends.
fn nose_path(env: &[[f64; 2]], r: f64, from: f64, to: f64) -> Vec<[f64; 2]> {
    let step = ((from - to) / SAMPLES as f64).max(0.005);
    let mut zs: Vec<f64> = Vec::new();
    let mut z = from;
    while z > to {
        zs.push(z);
        z -= step;
    }
    zs.push(to);
    // Where the height turns a corner or jumps at a shoulder.
    for p in env {
        for at in [p[0] - r, p[0], p[0] + r] {
            zs.extend([at + 1e-7, at, at - 1e-7].into_iter().filter(|z| (to..=from).contains(z)));
        }
    }
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup();
    let mut out: Vec<[f64; 2]> = Vec::new();
    // The newest point not yet written, and the directions from the last one written that keep
    // every point since within `STRAIGHT` of the line.
    let mut held: Option<[f64; 2]> = None;
    let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
    for z in zs {
        let p = [z, resting(env, r, z)];
        let Some(&written) = out.last() else {
            out.push(p);
            continue;
        };
        let towards = |from: [f64; 2]| {
            let (back, up) = (from[0] - p[0], p[1] - from[1]);
            (up.atan2(back), back.hypot(up))
        };
        let (mut angle, mut far) = towards(written);
        if let Some(corner) = held
            && !(low..=high).contains(&angle)
        {
            out.push(corner);
            (low, high) = (f64::NEG_INFINITY, f64::INFINITY);
            (angle, far) = towards(corner);
        }
        if far > STRAIGHT {
            let wide = (STRAIGHT / far).asin();
            (low, high) = (low.max(angle - wide), high.min(angle + wide));
        }
        held = Some(p);
    }
    out.extend(held);
    out
}

/// Where a pass with a nose of radius `r` starts and ends along Z, for the centre of the nose. It
/// ends over the back face, so the round nose leaves the last diameter whole.
fn ends(env: &[[f64; 2]], cut: &TurnCut, bar: &Bar, r: f64) -> (f64, f64) {
    let back = env.last().map_or(0.0, |p| p[0]);
    (bar.face + cut.clearance + r, back)
}

/// Feeds along the nose path grown by `allowance`, from clear of the face to the back, then
/// leaves the bar.
fn follow(path: &mut Toolpath, tool: &TurnTool, cut: &TurnCut, bar: &Bar, env: &[[f64; 2]], allowance: f64) {
    let grown = tool.nose + allowance;
    let (from, to) = ends(env, cut, bar, tool.nose);
    let points = nose_path(env, grown, from, to);
    let out = bar.radius() + cut.clearance;
    let tip = |p: [f64; 2]| [p[1] - tool.nose, 0.0, p[0] - tool.nose];
    let Some(&first) = points.first() else { return };
    let start = tip(first);
    path.rapid([out, 0.0, start[2]]);
    path.feed(start, tool.per_minute());
    for &p in points.iter().skip(1) {
        path.feed(tip(p), tool.per_minute());
    }
    let end = path.moves.last().map_or(start, Move::end);
    path.feed([out, 0.0, end[2]], tool.per_minute());
}

/// The profile to turn from a closed outline drawn as a half section: the drawing's x is the
/// part's axis, with the front at its greatest, and its y the radius. It is the outline's upper
/// side, so a bore drawn inside it does not count.
pub fn turn_outline(ring: &[[f64; 2]]) -> Result<Vec<[f64; 2]>, CamError> {
    if ring.len() > MAX_PROFILE {
        return Err(CamError::TooLarge(format!("A profile takes at most {MAX_PROFILE} points.")));
    }
    if ring.iter().any(|p| !(p[0].is_finite() && p[1].is_finite() && p[1] >= -1e-6)) {
        return Err(invalid("The outline must lie on or above the axis, at y 0 or more."));
    }
    let mut at: Vec<f64> = ring.iter().map(|p| p[0]).collect();
    at.sort_by(|a, b| b.total_cmp(a));
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    let (Some(&front), true) = (at.first(), at.len() > 1) else {
        return Err(invalid("The outline has no length along the axis."));
    };
    let sides: Vec<([f64; 2], [f64; 2])> = ring.iter().copied().zip(ring.iter().copied().cycle().skip(1)).collect();
    let mut out: Vec<[f64; 2]> = Vec::new();
    for w in at.windows(2) {
        let (ahead, behind) = (w[0], w[1]);
        let middle = f64::midpoint(ahead, behind);
        // Between two neighbouring corners the same side of the outline is uppermost.
        let height = |side: &([f64; 2], [f64; 2]), x: f64| {
            let (p, q) = *side;
            p[1] + (q[1] - p[1]) * (x - p[0]) / (q[0] - p[0])
        };
        let top = sides
            .iter()
            .filter(|(p, q)| p[0].min(q[0]) < middle && p[0].max(q[0]) > middle)
            .max_by(|a, b| height(a, middle).total_cmp(&height(b, middle)));
        let Some(top) = top else { return Err(invalid("The outline is not closed.")) };
        for x in [ahead, behind] {
            let point = [x - front, height(top, x).max(0.0)];
            if out.last().is_none_or(|last| (last[0] - point[0]).abs() > 1e-7 || (last[1] - point[1]).abs() > 1e-7) {
                // Three points on one straight line are two.
                if let [.., a, b] = out.as_slice()
                    && ((b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0])).abs() < 1e-9
                {
                    out.pop();
                }
                out.push(point);
            }
        }
    }
    Ok(out)
}

/// Takes the end of the bar down to `z = 0` in passes across it, past the centre so no pip is left.
pub fn turn_face(tool: &TurnTool, cut: &TurnCut, bar: &Bar) -> Result<Turning, CamError> {
    tool.check()?;
    cut.check()?;
    bar.check()?;
    let n = cut.passes(bar.face)?;
    let out = bar.radius() + cut.clearance;
    let mut path = Toolpath::default();
    for i in 1..=n {
        let z = bar.face * (n - i) as f64 / n as f64;
        path.rapid([out, 0.0, z]);
        path.feed([-tool.nose, 0.0, z], tool.per_minute());
        path.rapid([-tool.nose, 0.0, z + 0.5]);
        path.rapid([out, 0.0, z + 0.5]);
    }
    Ok(Turning { path, left_mm3: 0.0 })
}

/// Passes along the axis, each at most [`TurnCut::depth`] deeper on the radius, stopping short of
/// the profile by the allowance, and one pass along the profile to take off their steps.
pub fn turn_rough(tool: &TurnTool, cut: &TurnCut, bar: &Bar, profile: &[[f64; 2]]) -> Result<Turning, CamError> {
    tool.check()?;
    cut.check()?;
    check_profile(bar, profile)?;
    let env = envelope(profile);
    let grown = tool.nose + cut.allowance;
    let (from, to) = ends(&env, cut, bar, tool.nose);
    // The radius of the front of the part, with what the finishing pass takes.
    let lowest = env.first().map_or(0.0, |p| p[1]) + cut.allowance;
    let total = bar.radius() - lowest;
    let mut path = Toolpath::default();
    if total > 1e-9 {
        let n = cut.passes(total)?;
        for i in 1..=n {
            let radius = bar.radius() - total * i as f64 / n as f64;
            let height = radius + tool.nose;
            // The height the profile asks for only grows toward the chuck: find where it passes
            // this pass.
            let reaches = |z: f64| resting(&env, grown, z) <= height + 1e-9;
            let stop = if reaches(to) {
                to
            } else {
                let (mut lo, mut hi) = (to, from);
                for _ in 0..60 {
                    let mid = f64::midpoint(lo, hi);
                    if reaches(mid) { hi = mid } else { lo = mid }
                }
                hi
            };
            let start = from - tool.nose;
            let end = stop - tool.nose;
            if end >= start - 1e-9 {
                continue;
            }
            if path.moves.is_empty() {
                // Come in from outside the bar, wherever the turret was.
                path.rapid([bar.radius() + cut.clearance, 0.0, start]);
            }
            path.rapid([radius, 0.0, start]);
            path.feed([radius, 0.0, end], tool.per_minute());
            // Out at 45 degrees, clear of the wall just cut.
            path.feed([radius + 0.5, 0.0, end + 0.5], tool.per_minute());
            path.rapid([radius + 0.5, 0.0, start]);
        }
    }
    follow(&mut path, tool, cut, bar, &env, cut.allowance);
    check_moves(path.moves.len() as f64)?;
    Ok(Turning { path, left_mm3: unreachable_volume(profile, &env) })
}

/// One pass along the profile with the nose touching it.
pub fn turn_finish(tool: &TurnTool, cut: &TurnCut, bar: &Bar, profile: &[[f64; 2]]) -> Result<Turning, CamError> {
    tool.check()?;
    cut.check()?;
    check_profile(bar, profile)?;
    let env = envelope(profile);
    let mut path = Toolpath::default();
    follow(&mut path, tool, cut, bar, &env, 0.0);
    check_moves(path.moves.len() as f64)?;
    Ok(Turning { path, left_mm3: unreachable_volume(profile, &env) })
}

/// The profile's greatest radius strictly between two positions.
fn highest(profile: &[[f64; 2]], from: f64, to: f64) -> f64 {
    profile
        .windows(2)
        .filter_map(|w| {
            let ([z0, r0], [z1, r1]) = (w[0], w[1]);
            if z0 > z1 {
                let (lo, hi) = (z1.max(from), z0.min(to));
                let at = |z: f64| r0 + (r1 - r0) * (z0 - z) / (z0 - z1);
                (lo < hi).then(|| at(lo).max(at(hi)))
            } else {
                (z0 > from && z0 < to).then(|| r0.max(r1))
            }
        })
        .fold(0.0, f64::max)
}

/// Cuts a thread on a blank already turned to its diameter, fed straight in: each pass takes the
/// same area of the groove, and the last is run twice. The path's points are the tool's tip, its
/// feeds one pitch a turn. [`turn_simulation`] does not model threads.
pub fn turn_thread(tool: &TurnTool, cut: &TurnCut, bar: &Bar, profile: &[[f64; 2]], thread: &Thread) -> Result<Turning, CamError> {
    tool.check()?;
    cut.check()?;
    check_profile(bar, profile)?;
    let Thread { diameter, pitch, from, to, passes } = *thread;
    if !(pitch.is_finite() && (0.2..=8.0).contains(&pitch)) {
        return Err(invalid("The thread's pitch goes from 0.2 to 8 mm."));
    }
    let depth = THREAD_DEPTH * pitch;
    let radius = diameter / 2.0;
    if !(radius.is_finite() && radius > 2.0 * depth && radius <= bar.radius()) {
        return Err(invalid("The thread's diameter must be more than four times its depth and no more than the bar's."));
    }
    let back = profile.last().map_or(0.0, |p| p[0]);
    if !(from <= 0.0 && to < from && to >= back) {
        return Err(invalid("The thread's length must be above 0 and end within the profile."));
    }
    let passes = match passes {
        None => (depth / FIRST_BITE).powi(2).ceil().clamp(4.0, 40.0) as u32,
        Some(n @ 1..=99) => n,
        Some(_) => return Err(invalid("The thread's passes go from 1 to 99.")),
    };
    if highest(profile, to, from) > radius + 1e-6 {
        return Err(invalid("The profile under the thread is wider than the thread's diameter."));
    }
    let middle = f64::midpoint(from, to);
    if highest(profile, middle - 1e-3, middle + 1e-3) < radius - depth / 2.0 {
        return Err(invalid("The profile under the thread is narrower than the thread's diameter."));
    }
    // A flank of the tool reaches this far past its tip at full depth.
    if highest(profile, to - depth / 3.0_f64.sqrt(), to) > radius + 1e-6 {
        return Err(invalid("The thread ends against a shoulder: end it sooner, or cut a relief there."));
    }
    if from < 0.0 && highest(profile, from, 1.0) > radius - depth + 1e-6 {
        return Err(invalid("In front of the thread the profile is not below its core, so the tool would cut it: start at the front face."));
    }
    // Far enough ahead for the axis to be in step with the spindle, and clear of the face.
    let lead = (from + 2.0 * pitch).max(bar.face + cut.clearance);
    let out = bar.radius() + cut.clearance;
    let mut path = Toolpath::default();
    path.rapid([out, 0.0, lead]);
    for i in 1..=passes + 1 {
        let at = radius - depth * (f64::from(i.min(passes)) / f64::from(passes)).sqrt();
        path.rapid([at, 0.0, lead]);
        path.feed([at, 0.0, to], pitch * tool.rpm);
        path.rapid([out, 0.0, to]);
        path.rapid([out, 0.0, lead]);
    }
    Ok(Turning { path, left_mm3: 0.0 })
}

/// Cuts the part off behind its last point with a blade `width` wide. The program's Z is the
/// blade's corner on the chuck side.
pub fn turn_part(tool: &TurnTool, cut: &TurnCut, bar: &Bar, profile: &[[f64; 2]], width: f64) -> Result<Turning, CamError> {
    tool.check()?;
    cut.check()?;
    check_profile(bar, profile)?;
    if !(positive(width, 20.0) && width >= 0.5) {
        return Err(invalid("The parting blade's width goes from 0.5 to 20 mm."));
    }
    let z = profile.last().map_or(0.0, |p| p[0]) - width;
    let out = bar.radius() + cut.clearance;
    let mut path = Toolpath::default();
    path.rapid([out, 0.0, z]);
    path.feed([-0.5, 0.0, z], tool.per_minute());
    path.rapid([out, 0.0, z]);
    Ok(Turning { path, left_mm3: 0.0 })
}

/// Runs the paths, each with its tool's nose radius, over the bar and compares what is left with
/// the profile. The tool is its nose, a cutting edge 10 mm long toward the front, and everything
/// further from the axis than those. Behind the profile's last point nothing is compared, so a
/// parting pass is only checked for rapids. A thread's path does not belong here: the tool's
/// shape would read its groove as a cut into the part.
pub fn turn_simulation(bar: &Bar, profile: &[[f64; 2]], paths: &[(&Toolpath, f64)]) -> Result<TurnReport, CamError> {
    check_profile(bar, profile)?;
    let back = profile.last().map_or(0.0, |p| p[0]);
    let length = bar.face - back;
    let cells = ((length / CELL).ceil().max(1.0)).min(MAX_CELLS as f64) as usize;
    let dz = length / cells as f64;
    let at = |i: usize| back + (i as f64 + 0.5) * dz;
    let part = |z: f64| -> f64 {
        if z > 0.0 {
            return 0.0;
        }
        profile
            .windows(2)
            .filter(|w| z <= w[0][0] && z > w[1][0])
            .map(|w| w[0][1] + (w[1][1] - w[0][1]) * (w[0][0] - z) / (w[0][0] - w[1][0]))
            .next()
            .unwrap_or(0.0)
    };
    let mut left = vec![bar.radius(); cells];
    let mut rapids = 0u64;
    let mut removed = 0.0;
    let mut work = 0.0;
    for &(path, nose) in paths {
        let nose = nose.clamp(0.0, 10.0);
        let mut from: Option<[f64; 3]> = None;
        for m in &path.moves {
            let to = m.end();
            let Some(a) = from.replace(to) else { continue };
            let rapid = matches!(m, Move::Rapid(_));
            let span = (to[2] - a[2]).hypot(to[0] - a[0]);
            let steps = (span / (dz / 2.0)).ceil().max(1.0);
            work += steps * ((nose + EDGE) / dz + 1.0);
            if !(work <= 2e8) {
                return Err(CamError::TooLarge("The turning simulation would take too long.".to_string()));
            }
            let mut inside = false;
            for s in 0..=(steps as usize) {
                let t = s as f64 / steps;
                // The centre of the nose.
                let (x, z) = (a[0] + (to[0] - a[0]) * t + nose, a[2] + (to[2] - a[2]) * t + nose);
                // The cells under the nose and the edge behind it.
                let first = ((z - nose - back) / dz - 0.5).ceil().max(0.0) as usize;
                let last = ((z - nose + EDGE - back) / dz - 0.5).floor();
                if last < 0.0 {
                    continue;
                }
                for i in first..=(last as usize).min(cells.saturating_sub(1)) {
                    let off = (at(i) - z).min(0.0);
                    let h = (x - (nose * nose - off * off).max(0.0).sqrt()).max(0.0);
                    let Some(r) = left.get_mut(i) else { continue };
                    if h < *r - 1e-6 {
                        inside = true;
                        removed += PI * (*r * *r - h * h) * dz;
                        *r = h;
                    }
                }
            }
            if rapid && inside {
                rapids += 1;
            }
        }
    }
    let mut gouge = 0.0f64;
    let mut residual = 0.0f64;
    for (i, r) in left.iter().enumerate() {
        let z = at(i);
        // A cell astride a shoulder is compared with the lower side for gouges and the higher one
        // for what is left, so the step itself counts as neither.
        let (p0, p1, p) = (part(z - dz), part(z + dz), part(z));
        gouge = gouge.max(p0.min(p1).min(p) - r);
        residual = residual.max(r - p0.max(p1).max(p));
    }
    Ok(TurnReport { removed_mm3: removed, gouge: if gouge < 1e-3 { 0.0 } else { gouge }, residual, rapids_in_material: rapids })
}

/// The lathe's program for the operations in order: diameters for X, feed per turn, constant
/// spindle speed, the tool changed by `T0101`.
pub fn post_turn(name: &str, steps: &[TurnStep]) -> Result<String, CamError> {
    if steps.is_empty() {
        return Err(invalid("The program has no operations."));
    }
    let moves: f64 = steps.iter().map(|s| s.path.moves.len() as f64).sum();
    check_moves(moves)?;
    let mut out = String::new();
    let _ = writeln!(out, "%\n({})\nG21 G18 G40 G99", crate::post::comment(name));
    let mut before: Option<&TurnTool> = None;
    for &TurnStep { tool, path, threading } in steps {
        tool.check()?;
        let changed = before.is_none_or(|b| b.number != tool.number);
        if changed {
            if before.is_some() {
                out.push_str("M5\n");
            }
            let _ = writeln!(out, "T{:02}{:02}", tool.number, tool.number);
        }
        if changed || before.is_none_or(|b| num(b.rpm) != num(tool.rpm)) {
            let _ = writeln!(out, "G97 S{} M3", num(tool.rpm));
        }
        let mut feed = String::new();
        for m in &path.moves {
            let [x, _, z] = m.end();
            let (word, f) = match m {
                Move::Rapid(_) => ("G0", None),
                Move::Feed(_, f) => (if threading { "G32" } else { "G1" }, Some(num(f / tool.rpm))),
                _ => return Err(invalid("A lathe path has only straight moves.")),
            };
            let _ = write!(out, "{word} X{} Z{}", num(2.0 * x), num(z));
            // A threading line says its pitch every time.
            if let Some(f) = f
                && (threading || f != feed)
            {
                let _ = write!(out, " F{f}");
                feed = f;
            }
            out.push('\n');
        }
        before = Some(tool);
    }
    out.push_str("M5\nM30\n%\n");
    Ok(out)
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
