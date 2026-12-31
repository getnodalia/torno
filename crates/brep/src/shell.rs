// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shells: a solid made hollow, with a wall of one thickness and, where faces are taken away, open.
//!
//! [`shell`] moves every face that stays by the thickness ([`crate::offset`]) and none of the open ones. What is between the old
//! boundary and the moved one is the wall, whose rims lie in the open faces. So the corners of the cavity are sharp where those of the part
//! are, and a round of radius `r` has one of radius `r` less the thickness behind it, or a sharp edge.
//!
//! Open planes that do not touch each other become rings. Other open faces are taken out by a boolean, with the pairs of surfaces that it takes.
//!
//! A wall that does not fit is refused: one that would close a hole, use up an edge, or meet itself or the other side of the part. So are parts
//! that are several solids or have a void already, an open face that runs on into one that stays, and openings that would leave the wall in pieces.

use crate::boolean::{BooleanOp, boolean};
use crate::clash::{Piece, clash};
use crate::error::{BrepError, Result};
use crate::offset::{NEST_CHORDS, moved, nesting, sound};
use crate::surface::Surface;
use crate::tol::{MAX_MODEL_EXTENT, Tolerance};
use crate::topology::{Brep, EdgeId, FaceId, LoopId, VertexId};

/// On which side of the part's boundary the wall is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wall {
    /// The outside of the part stays.
    Inside,
    /// The part becomes the cavity.
    Outside,
}

/// `brep` made into a wall of `thickness` (mm) that is open at the faces `open`; with none, it has a closed void. See the
/// [module documentation](self) for what is refused.
pub fn shell(brep: &Brep, open: &[FaceId], thickness: f64, wall: Wall, tol: &Tolerance) -> Result<Brep> {
    if !thickness.is_finite() {
        return Err(BrepError::non_finite("wall thickness"));
    }
    if !(thickness > tol.linear && thickness <= MAX_MODEL_EXTENT) {
        return Err(BrepError::OutOfRange(format!("a wall thickness of {thickness} mm")));
    }
    for (i, &f) in open.iter().enumerate() {
        brep.face(f)?;
        if open[..i].contains(&f) {
            return Err(BrepError::invalid(format!("face {} is given twice", f.index())));
        }
    }
    if open.len() >= brep.face_count() {
        return Err(BrepError::invalid("a shell needs a face that is not open"));
    }
    sound(brep, tol)?;
    if brep.shell_count() != 1 {
        return Err(BrepError::unsupported("the shell of a part that has several solids or a void"));
    }
    let by = if wall == Wall::Inside { -thickness } else { thickness };
    let distances: Vec<f64> = brep.face_ids().map(|f| if open.contains(&f) { 0.0 } else { by }).collect();
    let offset = moved(brep, &distances, tol)?;
    let opened: Vec<FaceId> = open.iter().filter_map(|f| offset.faces.get(f.index()).copied().flatten()).collect();
    if opened.len() != open.len() {
        return Err(BrepError::topology("an open face that is gone"));
    }
    let ((outer, outer_open), (inner, inner_open)) =
        if wall == Wall::Inside { ((brep, open), (&offset.brep, &opened[..])) } else { ((&offset.brep, &opened[..]), (brep, open)) };
    let closed =
        |brep, open: &[FaceId]| -> Vec<Piece> { Brep::face_ids(brep).filter(|f| !open.contains(f)).map(|face| Piece { brep, face }).collect() };
    clash(&closed(outer, outer_open), &closed(inner, inner_open), thickness, tol)?;
    let mut out = if rings_will_do(brep, open)? {
        assemble((outer, outer_open), (inner, inner_open))?
    } else {
        boolean(outer, inner, BooleanOp::Difference, tol)?
    };
    if out.solid_count() != 1 {
        return Err(in_pieces());
    }
    // Of a wall that is closed the cavity has to be inside.
    if open.is_empty() && nesting(&out, thickness.clamp(NEST_CHORDS.0, NEST_CHORDS.1))?.get(1) != Some(&1) {
        return Err(BrepError::unsupported("a wall thicker than the part allows: its cavity would be outside"));
    }
    let report = out.validate(tol);
    if !report.is_valid() {
        return Err(BrepError::topology(format!("the shell is not a valid solid:\n{report}")));
    }
    out.mark_valid(tol);
    Ok(out)
}

fn in_pieces() -> BrepError {
    BrepError::unsupported("a shell whose openings leave its wall in pieces")
}

/// Whether all the open faces are planes with no edge or corner in common.
fn rings_will_do(brep: &Brep, open: &[FaceId]) -> Result<bool> {
    let mut seen: Vec<VertexId> = Vec::new();
    for &f in open {
        if !matches!(brep.face(f)?.surface, Surface::Plane(_)) {
            return Ok(false);
        }
        let mut own = Vec::new();
        for l in brep.face_loops(f)? {
            for &c in &brep.loop_(l)?.coedges {
                own.push(brep.coedge_start(c)?);
            }
        }
        if own.iter().any(|v| seen.contains(v)) {
            return Ok(false);
        }
        seen.extend(own);
    }
    Ok(true)
}

/// The wall between two boundaries: the faces of both but the open ones, and rings between the borders of those.
fn assemble((outer, outer_open): (&Brep, &[FaceId]), (inner, inner_open): (&Brep, &[FaceId])) -> Result<Brep> {
    let mut out = Brep::new();
    let (mut faces, outside) = copy(outer, outer_open, false, &mut out)?;
    let (within, inside) = copy(inner, inner_open, true, &mut out)?;
    if outer_open.is_empty() {
        let shells = [out.add_shell(&faces)?, out.add_shell(&within)?];
        out.add_solid(&shells)?;
        return Ok(out);
    }
    faces.extend(within);
    for (&f, &g) in outer_open.iter().zip(inner_open) {
        let face = outer.face(f)?;
        let (rims, backs) = (outer.face_loops(f)?, inner.face_loops(g)?);
        if rims.len() != backs.len() {
            return Err(BrepError::topology("an opening that has lost a hole"));
        }
        for (i, (&rim, &back)) in rims.iter().zip(&backs).enumerate() {
            let (rim, back) = (known(&outside, rim)?, known(&inside, back)?);
            // Round a hole the wall is on the other side.
            let (border, hole) = if i == 0 { (rim, back) } else { (back, rim) };
            faces.push(out.add_face(face.surface.clone(), face.same_sense, border, &[hole])?);
        }
    }
    let shell = out.add_shell(&faces)?;
    out.add_solid(&[shell])?;
    if !is_connected(&out)? {
        return Err(in_pieces());
    }
    Ok(out)
}

fn known(loops: &[LoopId], l: LoopId) -> Result<LoopId> {
    loops.get(l.index()).copied().ok_or_else(|| BrepError::topology("a loop that does not exist"))
}

/// Copy everything of `from` but the open faces themselves, turned inside out when `turned`. The new faces, and the new loops by the old.
fn copy(from: &Brep, open: &[FaceId], turned: bool, out: &mut Brep) -> Result<(Vec<FaceId>, Vec<LoopId>)> {
    let vertices = from.vertex_ids().map(|v| out.add_vertex(from.vertex(v)?.point)).collect::<Result<Vec<_>>>()?;
    let missing = || BrepError::topology("an entity is used and does not exist");
    let mut edges: Vec<EdgeId> = Vec::with_capacity(from.edge_count());
    for e in from.edge_ids() {
        let e = from.edge(e)?;
        let end = |v: VertexId| vertices.get(v.index()).copied().ok_or_else(missing);
        edges.push(out.add_edge(e.curve.clone(), e.t0, e.t1, end(e.start)?, end(e.end)?)?);
    }
    let mut loops = Vec::with_capacity(from.loop_count());
    for l in from.loop_ids() {
        let mut uses = Vec::new();
        for &c in &from.loop_(l)?.coedges {
            let c = from.coedge(c)?;
            uses.push((edges.get(c.edge.index()).copied().ok_or_else(missing)?, c.reversed != turned));
        }
        if turned {
            uses.reverse();
        }
        loops.push(out.add_loop(&uses)?);
    }
    let mut faces = Vec::new();
    for f in from.face_ids().filter(|f| !open.contains(f)) {
        let face = from.face(f)?;
        let inner = face.inner.iter().map(|&l| known(&loops, l)).collect::<Result<Vec<_>>>()?;
        faces.push(out.add_face(face.surface.clone(), face.same_sense != turned, known(&loops, face.outer)?, &inner)?);
    }
    Ok((faces, loops))
}

/// Whether one can get from every face to every other across edges.
fn is_connected(brep: &Brep) -> Result<bool> {
    let mut reached = vec![false; brep.face_count()];
    let mut next: Vec<FaceId> = brep.face_ids().take(1).collect();
    let uses = brep.edge_uses();
    while let Some(f) = next.pop() {
        match reached.get_mut(f.index()) {
            Some(seen) if !*seen => *seen = true,
            _ => continue,
        }
        for l in brep.face_loops(f)? {
            for &c in &brep.loop_(l)?.coedges {
                for &u in uses.get(brep.coedge(c)?.edge.index()).into_iter().flatten() {
                    next.extend(brep.loop_(brep.coedge(u)?.owner)?.face);
                }
            }
        }
    }
    Ok(reached.into_iter().all(|r| r))
}
