//! Which constraints conflict: a minimal set of constraints that the solver cannot satisfy
//! together.

use std::collections::HashSet;

use crate::model::Sketch;
use crate::solver::{Analysis, Hold, SolveStatus, solve_with};

/// A minimal set of constraints that cannot all hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    /// Constraint ids, in the order the constraints were added.
    pub constraints: Vec<String>,
    /// Every listed constraint is needed for the failure: dropping any one of them lets the
    /// rest solve. False when the work bound was reached first; the set still fails, but may
    /// hold constraints that are not needed.
    pub minimal: bool,
}

/// Solves one sketch may cost in the search; past it the set found so far is returned, marked
/// not minimal.
const MAX_SOLVES: usize = 600;

/// The sketch's constraints, less the ones whose ids are in `dropped`, solve to a failure?
fn fails(sk: &Sketch, dropped: &HashSet<&str>) -> bool {
    let mut trial = sk.clone();
    trial.constraints.retain(|c| !dropped.contains(c.id.as_str()));
    solve_with(&mut trial, &Hold::default(), None, Analysis::StatusOnly, None).status == SolveStatus::Failed
}

/// The constraints that conflict, or `None` when the sketch solves.
///
/// A deletion filter over the constraints: take a chunk out, and if the rest still fails the
/// chunk was not needed. Chunks halve until single constraints, so a small conflict in a large
/// sketch costs about its size times the log of the sketch's, not one solve per constraint.
/// What is left fails and loses the failure when any one member goes, as far as the solver
/// goes: it is a local method, so a set it fails on is one it did not solve, which is what a
/// person editing the sketch meets. Driven dimensions constrain nothing and are never listed.
/// The sketch itself is not changed.
pub fn conflicting_set(sk: &Sketch) -> Option<Conflict> {
    if !fails(sk, &HashSet::new()) {
        return None;
    }
    let mut keep: Vec<&str> = sk.constraints.iter().filter(|c| !c.driven).map(|c| c.id.as_str()).collect();
    let all: Vec<&str> = keep.clone();
    let mut solves = 1;
    let mut chunk = keep.len().div_ceil(2).max(1);
    let mut minimal = true;
    'search: loop {
        let mut at = 0;
        while at < keep.len() {
            if solves >= MAX_SOLVES {
                minimal = false;
                break 'search;
            }
            let end = (at + chunk).min(keep.len());
            let dropped: HashSet<&str> =
                all.iter().copied().filter(|id| !keep.contains(id)).chain(keep.get(at..end).unwrap_or_default().iter().copied()).collect();
            solves += 1;
            if fails(sk, &dropped) {
                keep.drain(at..end);
            } else {
                at = end;
            }
        }
        if chunk == 1 {
            break;
        }
        chunk = chunk.div_ceil(2);
    }
    Some(Conflict { constraints: keep.into_iter().map(str::to_string).collect(), minimal })
}

#[cfg(test)]
#[path = "conflict_tests.rs"]
mod tests;
