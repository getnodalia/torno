//! Outlines for `cam.*` taken from a sketch of the design instead of typed in: `sketch` (an id or
//! a name) and `profile` (the index of one closed profile of that sketch) stand in for the
//! operation's own geometry. A profile's outer loop is the outline (and the facing rectangle's
//! bounds), its holes are the pocket's islands, its centroid is a bore's centre, and a drill takes
//! the centroid of every profile (or of the one picked). Only a sketch on a plane that lies on
//! XY with x along +X and y along +Y is read: the program's x and y are the part's, so any other
//! plane would need a placement the Manufacture setup does not have yet and is refused.

use serde_json::{Value, json};
use solidcore_record::{Loop2, Plane, Vec2};
use torno_geom::prelude::*;

use crate::params::bad;
use crate::{Result, Session};

/// Longest loop read from a sketch, in points; a curve this fine is not milled by a polyline.
pub(super) const MAX_POINTS: usize = 20_000;
/// Most profiles a drill takes holes from.
pub(super) const MAX_PROFILES: usize = 10_000;
/// Chord tolerance when curves are flattened into the outline, mm.
pub(super) const TOLERANCE: f64 = 0.01;

/// `p` with `sketch` and `profile` replaced by the geometry `operation` needs; `p` itself when it
/// has neither. A value the call also gives by hand is refused rather than silently overridden.
pub(super) fn resolve(s: &Session, cmd: &str, operation: &str, p: &Value) -> Result<Value> {
    let Some(obj) = p.as_object() else { return Ok(p.clone()) };
    if !obj.contains_key("sketch") && !obj.contains_key("profile") {
        return Ok(p.clone());
    }
    let Some(key) = obj.get("sketch") else { return Err(bad(cmd, "`profile` needs a `sketch`")) };
    let pick = match obj.get("profile") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(cmd, "`profile` must be a whole number from 0"))?),
    };
    let id = super::features::sketch_id(s, Some(key), cmd, "sketch")?;
    let state = s.model.state();
    let ss = state.sketch(id).ok_or_else(|| bad(cmd, "that sketch is not part of the model yet (it is rolled back)"))?;
    if !on_xy(&ss.plane) {
        return Err(bad(
            cmd,
            format!("sketch `{}` is not on the XY plane (or one parallel to it with x along +X and y along +Y); only those are read", ss.name),
        ));
    }
    let drawn = torno_sketch::find_drawn_profiles(&ss.sketch);
    let profiles = if drawn.is_empty() { &ss.profiles } else { &drawn };
    if profiles.len() > MAX_PROFILES {
        return Err(bad(cmd, format!("sketch `{}` has too many profiles ({})", ss.name, profiles.len())));
    }
    if profiles.is_empty() {
        return Err(bad(cmd, format!("sketch `{}` has no closed profile", ss.name)));
    }
    let world = |loop2: &Loop2| -> Result<Vec<[f64; 2]>> {
        let ring = loop2.polyline(TOLERANCE);
        if ring.len() > MAX_POINTS {
            return Err(bad(cmd, format!("a loop of sketch `{}` has more than {MAX_POINTS} points", ss.name)));
        }
        Ok(ring
            .iter()
            .map(|q| {
                let w = ss.plane.to_world(*q);
                [w.x, w.y]
            })
            .collect())
    };
    let one = |n: usize| {
        profiles.get(n).ok_or_else(|| bad(cmd, format!("sketch `{}` has {} profile(s); `profile` {n} does not exist", ss.name, profiles.len())))
    };
    let centroid = |loop2: &Loop2| -> [f64; 2] {
        let w = ss.plane.to_world(loop2.centroid());
        [w.x, w.y]
    };

    let mut q = obj.clone();
    q.remove("sketch");
    q.remove("profile");
    let mut set = |key: &str, v: Value| -> Result<()> {
        if q.contains_key(key) {
            return Err(bad(cmd, format!("`{key}` comes from the sketch; give one or the other")));
        }
        q.insert(key.into(), v);
        Ok(())
    };
    match operation {
        "facing" => {
            let outer = world(&one(pick.unwrap_or(0))?.region.outer)?;
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for pt in &outer {
                for k in 0..2 {
                    lo[k] = lo[k].min(pt[k]);
                    hi[k] = hi[k].max(pt[k]);
                }
            }
            set("rect", json!([lo[0], lo[1], hi[0], hi[1]]))?;
        }
        "contour" | "chamfer" => set("outline", json!(world(&one(pick.unwrap_or(0))?.region.outer)?))?,
        "pocket" => {
            let region = &one(pick.unwrap_or(0))?.region;
            set("outline", json!(world(&region.outer)?))?;
            let islands = region.holes.iter().map(world).collect::<Result<Vec<_>>>()?;
            set("islands", json!(islands))?;
        }
        "bore" => set("center", json!(centroid(&one(pick.unwrap_or(0))?.region.outer)))?,
        "drill" => {
            let points: Vec<[f64; 2]> = match pick {
                Some(n) => vec![centroid(&one(n)?.region.outer)],
                None => profiles.iter().map(|pr| centroid(&pr.region.outer)).collect(),
            };
            set("points", json!(points))?;
        }
        other => return Err(bad(cmd, format!("`{other}` takes no geometry from a sketch (give its own values)"))),
    }
    Ok(Value::Object(q))
}

/// The part's height of the program's z 0 for a call: its sketch's plane, or 0 with none. The
/// sketch is taken to lie on the top of the stock.
pub(super) fn height(s: &Session, cmd: &str, p: &Value) -> Result<f64> {
    let Some(key) = p.get("sketch") else { return Ok(0.0) };
    let id = super::features::sketch_id(s, Some(key), cmd, "sketch")?;
    Ok(s.model.state().sketch(id).map_or(0.0, |ss| ss.plane.origin.z))
}

/// Sketch x along +X and y along +Y: the plane's own x and y are the part's, wherever its origin.
fn on_xy(plane: &Plane) -> bool {
    let near = |a: Vec2, b: [f64; 2]| (a.x - b[0]).abs() < 1e-9 && (a.y - b[1]).abs() < 1e-9;
    near(Vec2::new(plane.x.x, plane.x.y), [1.0, 0.0])
        && near(Vec2::new(plane.y.x, plane.y.y), [0.0, 1.0])
        && plane.x.z.abs() < 1e-9
        && plane.y.z.abs() < 1e-9
}

/// The sketches of the design, `(feature id, name)`, in history order: what an outline can be
/// taken from.
pub fn sketches(s: &Session) -> Vec<(u64, String)> {
    s.doc.features.iter().filter(|f| matches!(f.kind, torno_doc::FeatureKind::Sketch { .. })).map(|f| (f.id, f.name.clone())).collect()
}

/// A fingerprint of what [`resolve`] reads from sketch `id` (its plane and the loops of its
/// profiles): it changes when the sketch is edited or solved to other geometry, so a caller can
/// tell its toolpath is out of date. 1 for a sketch the model does not have (yet).
pub fn fingerprint(s: &Session, id: u64) -> u64 {
    use std::hash::{Hash, Hasher};
    let state = s.model.state();
    let Some(ss) = state.sketch(id) else { return 1 };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for v in [ss.plane.origin.x, ss.plane.origin.y, ss.plane.origin.z, ss.plane.x.x, ss.plane.x.y, ss.plane.y.x, ss.plane.y.y] {
        v.to_bits().hash(&mut h);
    }
    for p in &ss.profiles {
        for l in std::iter::once(&p.region.outer).chain(p.region.holes.iter()) {
            for q in l.polyline(0.05).iter() {
                q.x.to_bits().hash(&mut h);
                q.y.to_bits().hash(&mut h);
            }
        }
    }
    h.finish()
}
