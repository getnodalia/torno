// SPDX-License-Identifier: MIT OR Apache-2.0
//! Extrusion with a draft angle.
//!
//! At height `z` every loop is the profile's, offset away from the material by `z·tan(taper)`. A line keeps its
//! direction and an arc its centre, so lines sweep planes and arcs cones. A corner between two lines moves
//! along the line in which the two planes meet; a joint between an arc and its tangent moves along a generatrix.

use super::{MAX_DIM, checked, dimension, extrude, prism};
use crate::error::{BrepError, Result};
use crate::math::{Frame, Vec2};
use crate::profile::{Piece, PieceKind, Profile, check_simple};
use crate::tol::Tolerance;
use crate::topology::Brep;
use std::f64::consts::{FRAC_PI_2, TAU};

/// Most distances measured between pieces of the profile while it moves.
const MAX_MEASURES: usize = 4_000_000;

/// Sweep `profile` along the frame's `z` by `height` with its sides leaning by `taper` radians, in `(−π/2, π/2)`:
/// towards the outside of the material as `z` grows when positive (the outline grows and holes shrink), towards
/// the material when negative. Lines make planes, arcs and circles make cones.
///
/// A taper that moves the sides by less than the tolerance over the whole height is taken as none.
///
/// Refused: a corner between an arc and a line or arc that is not its tangent (the cone would meet its neighbour in a
/// parabola or hyperbola); a profile that touches itself; a taper that somewhere on the way
/// makes a side or a radius vanish, or parts of the profile touch.
pub fn extrude_tapered(profile: &Profile, frame: &Frame, height: f64, taper: f64, tol: &Tolerance) -> Result<Brep> {
    frame.validate()?;
    let height = dimension(height, "extrusion height")?;
    if !taper.is_finite() {
        return Err(BrepError::non_finite("taper angle"));
    }
    if taper.abs() >= FRAC_PI_2 {
        return Err(BrepError::OutOfRange(format!("taper angle {taper} must be within (−π/2, π/2)")));
    }
    let resolved = profile.resolve(tol)?;
    let loops: Vec<&[Piece]> = std::iter::once(&resolved.outer).chain(&resolved.holes).map(Vec::as_slice).collect();
    check_simple(&loops, tol)?;
    let offset = height * taper.tan();
    if offset.abs() <= tol.linear {
        return checked(extrude(profile, frame, height, tol)?, tol);
    }
    if loops.iter().flat_map(|l| l.iter()).any(|p| matches!(p.kind, PieceKind::Spline(_))) {
        return Err(no_spline());
    }
    if offset.abs() > MAX_DIM {
        return Err(BrepError::OutOfRange(format!("a taper of {taper} over {height} moves the sides by more than {MAX_DIM:e}")));
    }
    let moving = loops.iter().map(|l| Moving::new(l, offset, tol)).collect::<Result<Vec<_>>>()?;
    stay_apart(&moving, offset, tol)?;
    let ends: Vec<(&[Piece], Vec<Piece>)> = loops.iter().zip(&moving).map(|(l, m)| (*l, m.at(offset))).collect();
    if ends.iter().flat_map(|e| &e.1).any(|p| p.from.x.abs().max(p.from.y.abs()) > MAX_DIM) {
        return Err(BrepError::OutOfRange(format!("the tapered profile reaches more than {MAX_DIM:e} from the origin")));
    }
    checked(prism(&ends, frame, height, offset / height)?, tol)
}

fn no_spline() -> BrepError {
    BrepError::unsupported("a draft angle on a spline")
}

/// The unit normal of a piece at its start or end, away from the material (which lies on the left).
fn outward(p: &Piece, at_end: bool) -> Result<Vec2> {
    let n = match &p.kind {
        PieceKind::Spline(_) => return Err(no_spline()),
        PieceKind::Line => {
            let d = p.to - p.from;
            Vec2::new(d.y, -d.x)
        }
        &PieceKind::Arc { center, sweep, .. } => (if at_end { p.to } else { p.from } - center) * sweep.signum(),
    };
    let len = n.norm();
    if len > 0.0 { Ok(n * (1.0 / len)) } else { Err(BrepError::degenerate("a profile piece without a direction")) }
}

/// A loop that is offset, and how its corners move with the distance.
struct Moving<'a> {
    pieces: &'a [Piece],
    /// The velocity of the start of every piece.
    velocity: Vec<Vec2>,
}

impl<'a> Moving<'a> {
    fn new(pieces: &'a [Piece], offset: f64, tol: &Tolerance) -> Result<Moving<'a>> {
        let n = pieces.len();
        let mut velocity = Vec::with_capacity(n);
        for (i, p) in pieces.iter().enumerate() {
            let before = &pieces[(i + n - 1) % n];
            let (a, b) = (outward(before, true)?, outward(p, false)?);
            let lines = matches!((&before.kind, &p.kind), (PieceKind::Line, PieceKind::Line));
            if !lines && a.distance(b) * offset.abs() > 0.5 * tol.linear {
                return Err(BrepError::unsupported("a tapered extrusion of an arc that meets its neighbour at an angle"));
            }
            let open = 1.0 + a.dot(b);
            if open <= tol.angular {
                return Err(BrepError::degenerate("a profile corner too sharp to taper"));
            }
            velocity.push((a + b) * (1.0 / open));
        }
        let moving = Moving { pieces, velocity };
        for (p, q) in pieces.iter().zip(moving.at(offset)) {
            let left = match (&p.kind, &q.kind) {
                (&PieceKind::Arc { radius, sweep, .. }, _) => radius + sweep.signum() * offset,
                // Negative once the ends have passed each other. It changes evenly, so the end tells for the whole way.
                _ => (q.to - q.from).dot(p.to - p.from) / p.to.distance(p.from),
            };
            if !(left > tol.linear) {
                return Err(BrepError::degenerate("the taper makes a side of the profile vanish before the full height"));
            }
        }
        Ok(moving)
    }

    /// Piece `i` offset by `d`.
    fn piece(&self, i: usize, d: f64) -> Piece {
        let (p, next) = (&self.pieces[i], (i + 1) % self.pieces.len());
        let (from, to) = (p.from + self.velocity[i] * d, self.pieces[next].from + self.velocity[next] * d);
        let kind = match &p.kind {
            // A spline was refused before anything moved.
            PieceKind::Line | PieceKind::Spline(_) => PieceKind::Line,
            &PieceKind::Arc { center, radius, a0, sweep } => {
                // The turns are the same but for what the joints are short of tangent.
                let near = |q: Vec2, a: f64| {
                    let x = (q - center).y.atan2((q - center).x);
                    x + ((a - x) / TAU).round() * TAU
                };
                let (start, end) = (near(from, a0), near(to, a0 + sweep));
                let sweep = if p.is_full_circle() { sweep } else { end - start };
                PieceKind::Arc { center, radius: radius + sweep.signum() * d, a0: start, sweep }
            }
        };
        Piece { from, to, kind }
    }

    /// The loop offset by `d`.
    fn at(&self, d: f64) -> Vec<Piece> {
        (0..self.pieces.len()).map(|i| self.piece(i, d)).collect()
    }

    /// No point of piece `i` moves faster than this for each unit of offset.
    fn speed(&self, i: usize) -> f64 {
        let n = self.pieces.len();
        self.velocity[i].norm().max(self.velocity[(i + 1) % n].norm())
    }
}

/// Refuse when two pieces that do not follow each other come within the tolerance at any offset from none to `offset`.
/// Between two offsets a gap shrinks no faster than the pieces move, which says how far on it needs to be measured again.
/// Neighbours cannot meet anywhere but at their joint as long as neither vanishes.
fn stay_apart(loops: &[Moving], offset: f64, tol: &Tolerance) -> Result<()> {
    let all: Vec<(usize, usize)> = loops.iter().enumerate().flat_map(|(k, l)| (0..l.pieces.len()).map(move |i| (k, i))).collect();
    let mut measures = 0usize;
    for (at, &(k, i)) in all.iter().enumerate() {
        for &(l, j) in all.iter().skip(at + 1) {
            if k == l && (j == i + 1 || (i == 0 && j + 1 == loops[k].pieces.len())) {
                continue;
            }
            let speed = loops[k].speed(i) + loops[l].speed(j);
            let mut done = 0.0;
            while done < offset.abs() {
                measures += 1;
                if measures > MAX_MEASURES {
                    return Err(BrepError::OutOfRange("the profile has too many pieces, or some too close, to taper".into()));
                }
                let d = f64::copysign(done, offset);
                let gap = loops[k].piece(i, d).gap(&loops[l].piece(j, d));
                if !(gap > 2.0 * tol.linear) {
                    return Err(BrepError::Topology("the taper makes parts of the profile touch before the full height".into()));
                }
                done += (gap - tol.linear) / speed;
            }
        }
    }
    Ok(())
}
