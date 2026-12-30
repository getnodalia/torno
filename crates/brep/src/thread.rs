// SPDX-License-Identifier: MIT OR Apache-2.0
//! Threads cut into the round faces of a solid.
//!
//! [`thread`] cuts helical grooves of a straight-sided section into a cylinder or a cone of a solid. The groove is exact: its
//! flanks and its root are helicoids and cylinders and its edges are spirals ([`crate::helix`]).
//!
//! # How it works
//!
//! In the coordinates `(radius, angle, height)` about the axis of the thread, a coaxial cylinder or cone, a plane square to the
//! axis and the flank of a groove are all planes, and all their edges are straight lines. So the ring of material that is
//! threaded is laid out flat, one turn of it, and the grooves are cut from it as prisms with the booleans of this crate, which
//! are robust for planar solids and take every way in which a groove can run into an end, a chamfer, a shoulder or another
//! groove. The faces of the result are then bent round the axis again, joined where the turn begins and ends, and put in the place of the
//! old ones. The rest of the solid stays as it is.
//!
//! Before that it is proved, with a boolean of the solid and the ring, that the ring is solid through and through down to
//! below the root of the groove: a cross hole, a bore that comes too near or a slot in the threaded length is an error.
//!
//! # Ends
//!
//! * Where nothing is beyond an end of the face, the groove runs out past it, through a chamfer if there is one.
//! * Where material stands in its way, the groove reaches the plane of the shoulder at every angle and is trimmed there.
//! * With a [`Thread::length`], the groove ends in the middle of the face, square, its centre line at that length.
//! * With a [`Thread::runout`], it leaves the material evenly over that length before its far end.
//!
//! # Limits
//!
//! * The face must go all the way round and end in two circles. Rounds at a free end, which the groove would have to run out
//!   through, are refused; at a shoulder they are fine.
//! * Faces are cut along the half-plane where the turn begins, so there is one of each kind for every turn.
//! * Rounded crests and roots are not made.

use crate::boolean::{BooleanOp, boolean, within};
use crate::build;
use crate::error::{BrepError, Result};
use crate::math::{Frame, Point3, Vec2};
use crate::profile::Profile2;
use crate::surface::Surface;
use crate::tol::Tolerance;
use crate::topology::{Brep, FaceId};

mod flat;
mod graft;
pub mod standard;

/// The most turns a thread may have, all its starts together.
pub const MAX_TURNS: f64 = 400.0;

/// The section of a groove in a half-plane through the axis: a flat root and two straight flanks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    /// The distance of the root from the axis, at the start of the thread.
    pub root_radius: f64,
    /// The width of the groove at its root, along the axis.
    pub root_width: f64,
    /// The angles of the flanks from the plane square to the axis: the one towards the start of the thread and the other.
    pub flanks: [f64; 2],
}

/// Which way a thread turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Right,
    Left,
    /// One groove of either hand, crossing each other.
    Both,
}

/// A chamfered end: how deep it goes from the crest and its angle to the axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tip {
    pub depth: f64,
    pub angle: f64,
}

/// What to cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thread {
    pub section: Section,
    /// The distance from one groove to the next along the axis.
    pub pitch: f64,
    pub starts: usize,
    pub hand: Hand,
    /// The point nearest to the end of the face where the thread starts; the end with the lower height on the face's axis if
    /// there is none.
    pub from: Option<Point3>,
    /// How far the thread goes from its start; to the other end if there is none.
    pub length: Option<f64>,
    /// The length over which the groove leaves the material before its far end; none if it is zero.
    pub runout: f64,
    /// What the distance from the axis grows by per length, for a taper thread, and that of the crest at the start.
    pub taper: Option<Taper>,
    /// Chamfers at the start and at the end.
    pub tips: [Option<Tip>; 2],
}

/// A taper thread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Taper {
    /// What the radius grows by per length away from the start; negative for a hole that narrows.
    pub slope: f64,
    /// The distance of the crests from the axis at the start. Material that is beyond them is cut away.
    pub crest_radius: f64,
}

impl Thread {
    /// A thread of one start, right-handed, over the whole face.
    pub fn new(section: Section, pitch: f64) -> Thread {
        Thread { section, pitch, starts: 1, hand: Hand::Right, from: None, length: None, runout: 0.0, taper: None, tips: [None; 2] }
    }

    fn check(&self) -> Result<()> {
        let s = &self.section;
        let mut numbers = vec![s.root_radius, s.root_width, s.flanks[0], s.flanks[1], self.pitch, self.runout];
        numbers.extend(self.length);
        numbers.extend(self.taper.iter().flat_map(|t| [t.slope, t.crest_radius]));
        numbers.extend(self.tips.iter().flatten().flat_map(|t| [t.depth, t.angle]));
        if numbers.iter().any(|n| !n.is_finite()) {
            return Err(BrepError::non_finite("a size of a thread"));
        }
        if numbers.iter().any(|n| n.abs() > crate::tol::MAX_MODEL_EXTENT) {
            return Err(BrepError::OutOfRange("a size of a thread is beyond the supported extent".into()));
        }
        let steep = |a: f64| (0.0..=1.4).contains(&a);
        if !(s.root_radius > 0.0 && s.root_width > 0.0 && self.pitch > 0.0 && self.runout >= 0.0) || !s.flanks.into_iter().all(steep) {
            return Err(BrepError::invalid("a groove needs a root, a width, a pitch and flanks between 0 and 80 degrees"));
        }
        if self.length.is_some_and(|l| l <= 0.0) || !(1..=64).contains(&self.starts) {
            return Err(BrepError::invalid("a thread needs a length greater than zero and between 1 and 64 starts"));
        }
        if self.taper.is_some_and(|t| t.slope.abs() > 0.5 || t.crest_radius <= 0.0) {
            return Err(BrepError::invalid("a taper thread needs a crest and a slope of at most one half"));
        }
        if self.tips.iter().flatten().any(|t| t.depth <= 0.0 || !(0.05..=1.5).contains(&t.angle)) {
            return Err(BrepError::invalid("a chamfered end needs a depth and an angle to the axis between 3 and 86 degrees"));
        }
        if self.taper.is_some() && (self.tips.iter().any(Option::is_some) || self.runout > 0.0) {
            return Err(BrepError::unsupported("a taper thread with a chamfered end or a runout"));
        }
        Ok(())
    }
}

/// `brep` with a thread cut into its round face `face`, which must be a cylinder. The groove goes inwards from a shaft and
/// outwards from a hole. See the [module documentation](self).
pub fn thread(brep: &Brep, face: FaceId, thread: &Thread, tol: &Tolerance) -> Result<Brep> {
    thread.check()?;
    let Surface::Cylinder(cylinder) = &brep.face(face)?.surface else {
        return Err(BrepError::unsupported("a thread on a face that is not a cylinder"));
    };
    let rims = graft::rims(brep, face, &cylinder.frame)?.ok_or_else(|| refuse("the face does not go all the way round between two circles"))?;
    // Along the axis from the start of the thread.
    let ends = rims.each_ref().map(|r| r.at.y);
    let far_first = thread.from.is_some_and(|p| {
        let z = cylinder.frame.to_local(p).z;
        (z - ends[1]).abs() < (z - ends[0]).abs()
    });
    let (start, axis) = if far_first { (ends[1], -cylinder.frame.z) } else { (ends[0], cylinder.frame.z) };
    let seam = rims.iter().find_map(|r| r.seam).map(|p| p - cylinder.frame.origin);
    let frame = Frame::new(cylinder.frame.origin + cylinder.frame.z * start, axis, seam.or(Some(cylinder.frame.x)))?;
    let extent = ends[1] - ends[0];
    // Material is towards the axis from the face of a shaft, away from it from the face of a hole.
    let side = if brep.face(face)?.same_sense { 1.0 } else { -1.0 };
    let radius = cylinder.radius;
    let crest = thread.taper.map_or(radius, |t| t.crest_radius);
    let depth = side * (crest - thread.section.root_radius);
    if !(depth > 10.0 * tol.linear) {
        return Err(BrepError::invalid("the root of the groove is not below the face it is cut into"));
    }
    let length = thread.length.filter(|l| *l < extent - tol.linear);
    let work = Work { thread, frame, side, radius, depth, extent, length, slope: thread.taper.map_or(0.0, |t| t.slope) };
    let turned = work.prepare(brep, face, tol)?;
    let target = match &turned {
        None => face,
        Some(part) => work.find(part, tol)?,
    };
    let part = turned.as_ref().unwrap_or(brep);
    let out = work.cut(part, target, tol)?;
    let report = out.validate(tol);
    if !report.is_valid() {
        return Err(BrepError::topology(format!("the threaded part is not a valid solid:\n{report}")));
    }
    Ok(out)
}

fn refuse(why: &str) -> BrepError {
    BrepError::unsupported(format!("this thread: {why}"))
}

/// What is known before the first cut. Heights are counted from the start of the thread along the frame's axis.
struct Work<'a> {
    thread: &'a Thread,
    frame: Frame,
    /// One for a shaft, minus one for a hole.
    side: f64,
    radius: f64,
    /// From the crest to the root.
    depth: f64,
    /// The length of the face.
    extent: f64,
    /// Where the groove stops short of the end of the face.
    length: Option<f64>,
    slope: f64,
}

impl Work<'_> {
    /// The solid with the chamfers and the cone of a taper thread turned on it, or nothing when there is nothing to turn.
    fn prepare(&self, brep: &Brep, face: FaceId, tol: &Tolerance) -> Result<Option<Brep>> {
        let mut tools: Vec<Vec<Vec2>> = Vec::new();
        if self.thread.taper.is_some() || self.thread.tips.iter().any(Option::is_some) {
            // What is turned is turned from the open.
            let shoulders = graft::Ring::around(brep, face, self, tol)?.stops.map(|s| s.shoulder);
            let turned = [self.thread.tips[0].is_some() || self.thread.taper.is_some(), self.thread.tips[1].is_some()];
            if turned.iter().zip(shoulders).any(|(&t, s)| t && s) || (self.thread.taper.is_some() && self.length.is_none() && shoulders[1]) {
                return Err(BrepError::invalid("an end of the thread that is to be turned is at a shoulder"));
            }
        }
        // Beyond the face, on the side where the material is not.
        let beyond = self.radius + self.side * 0.1 * self.depth;
        for (i, tip) in self.thread.tips.iter().enumerate() {
            let Some(tip) = tip else { continue };
            let (from, way) = if i == 0 { (0.0, 1.0) } else { (self.extent, -1.0) };
            let long = tip.depth / tip.angle.tan();
            if long >= 0.5 * self.extent || tip.depth >= self.radius {
                return Err(BrepError::invalid("a chamfered end is larger than the thread"));
            }
            let over = 0.1 * long;
            let r = |z: f64| self.radius - self.side * (tip.depth - z * tip.angle.tan());
            tools.push(vec![
                Vec2::new(r(-over), from - way * over),
                Vec2::new(self.radius, from + way * long),
                Vec2::new(beyond, from + way * long),
                Vec2::new(beyond, from - way * over),
            ]);
        }
        if let Some(taper) = self.thread.taper {
            let over = 0.5 * self.thread.pitch;
            let end = self.length.unwrap_or(self.extent + over);
            let r = |z: f64| taper.crest_radius + taper.slope * z;
            // As far as the cone is below the face.
            let below = |z: f64| self.side * (self.radius - r(z));
            let meets = (self.radius - taper.crest_radius) / taper.slope;
            if below(0.0) < -tol.linear {
                return Err(BrepError::invalid("the crests of the taper thread are not within the material at its start"));
            }
            if below(0.0) > 10.0 * tol.linear {
                let beyond = if self.side > 0.0 { self.radius + over } else { self.radius * 0.5 };
                let mut outline = vec![Vec2::new(r(-over), -over)];
                if below(end) > 10.0 * tol.linear {
                    outline.extend([Vec2::new(r(end), end), Vec2::new(beyond, end)]);
                } else {
                    outline.extend([Vec2::new(self.radius, meets), Vec2::new(beyond, meets)]);
                }
                outline.push(Vec2::new(beyond, -over));
                tools.push(outline);
            }
        }
        let mut out: Option<Brep> = None;
        for outline in tools {
            let tool = build::revolve(&Profile2::polygon(&outline)?, &self.frame, tol)?;
            out = Some(boolean(out.as_ref().unwrap_or(brep), &tool, BooleanOp::Difference, tol)?);
        }
        Ok(out)
    }

    /// The face to thread, once the ends or the crests have been turned.
    fn find(&self, part: &Brep, tol: &Tolerance) -> Result<FaceId> {
        let slope = self.thread.taper.map_or(0.0, |t| t.slope);
        let crest = self.thread.taper.map_or(self.radius, |t| t.crest_radius);
        for f in part.face_ids() {
            let face = part.face(f)?;
            if !matches!(face.surface, Surface::Cylinder(_) | Surface::Cone(_)) {
                continue;
            }
            let Some(rims) = graft::rims(part, f, &self.frame)? else { continue };
            let on = |at: Vec2| (at.x - crest - slope * at.y).abs() <= 4.0 * tol.linear || (at.x - self.radius).abs() <= tol.linear;
            let within = |at: Vec2| at.y > -tol.linear && at.y < self.extent + tol.linear;
            if rims.iter().all(|r| on(r.at) && within(r.at)) {
                return Ok(f);
            }
        }
        Err(refuse("its face is gone once its ends are turned"))
    }

    /// The distance of the root from the axis at a height.
    fn root(&self, z: f64) -> f64 {
        self.thread.section.root_radius + self.slope * z
    }

    fn cut(&self, part: &Brep, face: FaceId, tol: &Tolerance) -> Result<Brep> {
        let ring = graft::Ring::around(part, face, self, tol)?;
        // The ring must be material all through.
        let outline: Vec<Vec2> = ring.outline();
        let solid = build::revolve(&polygon(outline)?, &self.frame, tol)?;
        if !within(&solid, part, tol)? {
            return Err(refuse("something else is in the way of the groove"));
        }
        let cut = flat::cut(self, &ring, tol)?;
        // The turn begins where the seams of the faces beside the ring are.
        let x = ring.seam().map_or(self.frame.x, |p| p - self.frame.origin);
        let frame = Frame::new(self.frame.origin, self.frame.z, Some(x))?;
        graft::graft(part, &frame, &ring, &cut, tol)
    }
}

/// A polygon with its corners counter-clockwise.
fn polygon(mut corners: Vec<Vec2>) -> Result<Profile2> {
    if crate::uv::polygon_area(&corners) < 0.0 {
        corners.reverse();
    }
    Profile2::polygon(&corners)
}
