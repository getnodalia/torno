// SPDX-License-Identifier: MIT OR Apache-2.0
//! The rebuilt design against the file's own solids: as many of them, each with a partner of the same volume, box and
//! centre.

use solidcore_record::Vec3;
use torno_doc::{Document, Model};

/// What two measurements may differ by, relative to the size measured.
const WITHIN: f64 = 1.0e-4;

struct Measured {
    volume: f64,
    points: [Vec3; 3],
}

fn distance(a: Vec3, b: Vec3) -> f64 {
    (a.x - b.x).hypot(a.y - b.y).hypot(a.z - b.z)
}

impl Measured {
    fn same(&self, file: &Measured) -> bool {
        let diagonal = distance(self.points[0], self.points[1]).max(1.0);
        (self.volume - file.volume).abs() <= WITHIN * file.volume.abs().max(1.0)
            && self.points.iter().zip(&file.points).all(|(&a, &b)| distance(a, b) <= WITHIN * diagonal)
    }
}

pub(super) fn against_the_file(doc: &Document, bytes: &[u8], file: &str, name: &str) -> Result<(), String> {
    let mut model = Model::new();
    model.evaluate(doc);
    if let Some((feature, error)) = model.results.iter().find_map(|r| Some((&r.name, r.error.as_ref()?))) {
        return Err(format!("{feature}: {error}"));
    }
    let imported = crate::step_import_feature(bytes, file).map_err(|e| e.to_string())?;
    let all_hidden = imported.import.bodies.iter().all(|b| b.hidden);
    let mut theirs: Vec<Option<Measured>> = imported
        .import
        .bodies
        .iter()
        .filter(|b| all_hidden || !b.hidden)
        .map(|b| {
            let m = torno_kernel::measure(&b.body).ok()?;
            Some(Measured { volume: m.volume, points: [m.bbox.min, m.bbox.max, m.centroid] })
        })
        .collect();
    let state = model.state();
    if state.bodies.len() != theirs.len() {
        return Err(format!("{name}: it rebuilds {} solids where the file has {}", state.bodies.len(), theirs.len()));
    }
    for body in &state.bodies {
        let m = torno_kernel::measure(&body.body).map_err(|e| format!("{name}: {e}"))?;
        let ours = Measured { volume: m.volume, points: [m.bbox.min, m.bbox.max, m.centroid] };
        let partner = theirs.iter_mut().find(|t| t.as_ref().is_some_and(|t| ours.same(t)));
        match partner {
            Some(partner) => *partner = None,
            None => return Err(format!("{name}: a rebuilt solid (volume {:.3} mm³) matches none of the file's", ours.volume)),
        }
    }
    Ok(())
}
