// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the tests share: how a body is measured.

#![allow(dead_code, clippy::unwrap_used)]

use nodalia_brep::mass;
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::Brep;

/// The volume of a solid; `None` for a sheet or when the kernel cannot measure it.
pub fn volume(brep: &Brep) -> Option<f64> {
    let solid = brep.solid_ids().next()?;
    mass::solid_properties(brep, solid).ok().map(|p| p.volume)
}

pub fn area(brep: &Brep) -> Option<f64> {
    brep.face_ids().map(|f| mass::face_integrals(brep, f).map(|i| i.area)).sum::<Result<f64, _>>().ok()
}

/// The box of a mesh whose edges stay close to the true curves: within a ten-thousandth of the body's size, which
/// is as close as a large model can be meshed in reasonable time.
pub fn bounds(brep: &Brep) -> Option<[f64; 6]> {
    let size = brep.vertex_bounds().map_or(1.0, |(lo, hi)| lo.distance(hi));
    let fine = (size * 1.0e-4).max(0.005);
    let mesh = [1.0, 4.0, 10.0, 40.0, 200.0].into_iter().find_map(|k| tessellate(brep, fine * k).ok())?;
    let mut out = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for v in &mesh.vertices {
        let (low, high) = out.split_at_mut(3);
        for ((l, h), x) in low.iter_mut().zip(high).zip([v.x, v.y, v.z]) {
            *l = l.min(x);
            *h = h.max(x);
        }
    }
    Some(out)
}
