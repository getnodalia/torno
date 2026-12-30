// SPDX-License-Identifier: MIT OR Apache-2.0
//! Patterns: the same thing in several places.
//!
//! [`rectangular`] and [`circular`] say where the copies go, the original (the identity) first; [`copies`] makes separate solids
//! of them and [`apply`] cuts, joins or intersects a part with the tool of a feature in each place. A feature that is mirrored
//! is [`apply`] with the identity and [`Transform::mirror`].

use crate::boolean::{BooleanOp, boolean};
use crate::error::{BrepError, Result};
use crate::math::{Point3, Transform, Vec3};
use crate::tol::Tolerance;
use crate::topology::Brep;
use std::f64::consts::TAU;

/// The most copies of one pattern.
pub const MAX_COPIES: usize = 10_000;

/// One direction of a rectangular pattern: `count` places `spacing` apart, the original included. A negative
/// spacing goes the other way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub direction: Vec3,
    pub count: usize,
    pub spacing: f64,
}

impl Row {
    fn step(&self) -> Result<Vec3> {
        if !self.direction.is_finite() || !self.spacing.is_finite() {
            return Err(BrepError::non_finite("direction or spacing of a pattern"));
        }
        let along = self.direction.normalized().ok_or_else(|| BrepError::degenerate("the direction of a pattern has zero length"))?;
        if self.count > 1 && self.spacing.abs() <= Tolerance::DEFAULT.linear {
            return Err(BrepError::invalid("the spacing of a pattern must not be zero: all copies would be in one place"));
        }
        Ok(along * self.spacing)
    }
}

fn check_count(count: usize) -> Result<()> {
    if count == 0 || count > MAX_COPIES {
        return Err(BrepError::OutOfRange(format!("a pattern of {count} must have between 1 and {MAX_COPIES} places")));
    }
    Ok(())
}

/// The places of a row, or of a grid of `first` by `second`, row by row.
pub fn rectangular(first: Row, second: Option<Row>) -> Result<Vec<Transform>> {
    let a = first.step()?;
    let (b, rows) = match second {
        Some(row) => (row.step()?, row.count),
        None => (Vec3::ZERO, 1),
    };
    check_count(first.count.saturating_mul(rows))?;
    if first.count > 1 && rows > 1 && a.cross(b).norm() <= 1.0e-6 * a.norm() * b.norm() {
        return Err(BrepError::degenerate("the two directions of a rectangular pattern are parallel"));
    }
    Ok((0..rows).flat_map(|j| (0..first.count).map(move |i| Transform::translation(a * i as f64 + b * j as f64))).collect())
}

/// `count` places round the axis through `origin`: spread evenly over `angle` with the last one at its end, or, when it
/// is a whole turn (either way), without the last one being on the first again.
pub fn circular(origin: Point3, axis: Vec3, count: usize, angle: f64) -> Result<Vec<Transform>> {
    check_count(count)?;
    if !angle.is_finite() {
        return Err(BrepError::non_finite("angle of a pattern"));
    }
    let round = (angle.abs() - TAU).abs() <= Tolerance::DEFAULT.angular;
    if count > 1 && !round && !(Tolerance::DEFAULT.angular..TAU).contains(&angle.abs()) {
        return Err(BrepError::OutOfRange(format!("the angle {angle} of a pattern must be up to a whole turn and not zero")));
    }
    let steps = if round { count } else { count.saturating_sub(1).max(1) };
    // A whole number of steps over the total angle, so that rounding does not add up.
    (0..count).map(|i| if i == 0 { Ok(Transform::IDENTITY) } else { Transform::rotation(origin, axis, angle * i as f64 / steps as f64) }).collect()
}

/// A copy of `body` in each place, separate even where they touch or overlap.
pub fn copies(body: &Brep, places: &[Transform]) -> Result<Vec<Brep>> {
    check_count(places.len())?;
    places.iter().map(|t| body.moved(t)).collect()
}

/// `target op tool` for the tool in each place, one after the other. The copies may touch and overlap.
pub fn apply(target: &Brep, tool: &Brep, op: BooleanOp, places: &[Transform], tol: &Tolerance) -> Result<Brep> {
    check_count(places.len())?;
    let mut part = target.clone();
    for t in places {
        part = boolean(&part, &tool.moved(t)?, op, tol)?;
    }
    Ok(part)
}
