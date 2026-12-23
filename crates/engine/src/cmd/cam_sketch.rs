//! Outlines for `cam.*` taken from a sketch of the design instead of typed in: `sketch` (an id or
//! a name) and `profile` (the index of one closed profile of that sketch) stand in for the
//! operation's own geometry. A profile's outer loop is the outline (and the facing rectangle's
//! bounds), its holes are the pocket's islands, its centroid is a bore's centre, and a drill takes
//! the centroid of every profile (or of the one picked). The tool comes down on the side the
//! sketch faces, or on the other one with `from_behind` (see `cam_frame`), and the sketch lies on the
//! top of the stock.

use serde_json::{Value, json};
use solidcore_record::Loop2;
use torno_geom::prelude::*;

use super::cam_frame::Frame;
use crate::params::bad;
use crate::{Result, Session};

/// Longest loop read from a sketch, in points; a curve this fine is not milled by a polyline.
pub(super) const MAX_POINTS: usize = 20_000;
/// Most profiles a drill takes holes from.
pub(super) const MAX_PROFILES: usize = 10_000;
/// Chord tolerance when curves are flattened into the outline, mm.
pub(super) const TOLERANCE: f64 = 0.01;

/// An operation's geometry taken from a sketch.
pub(super) struct Drawn {
    /// The call with `sketch`, `profile` and `from_behind` replaced by the geometry it needs.
    pub(super) params: Value,
    pub(super) frame: Frame,
    /// How high the sketch lies, from the part's origin along the way that is up.
    pub(super) z0: f64,
    /// The reach of all its profiles in x and y: the lowest and the highest corner.
    pub(super) reach: [[f64; 2]; 2],
}

/// What `operation` needs from the sketch `p` names, or nothing when it names none. A value the call
/// also gives by hand is refused rather than silently overridden.
pub(super) fn resolve(s: &Session, cmd: &str, operation: &str, p: &Value) -> Result<Option<Drawn>> {
    let Some(obj) = p.as_object() else { return Ok(None) };
    if !["sketch", "profile", "from_behind"].iter().any(|key| obj.contains_key(*key)) {
        return Ok(None);
    }
    let Some(key) = obj.get("sketch") else { return Err(bad(cmd, "`profile` and `from_behind` need a `sketch`")) };
    let pick = match obj.get("profile") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(cmd, "`profile` must be a whole number from 0"))?),
    };
    let behind = match obj.get("from_behind") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad(cmd, "`from_behind` is true or false"))?,
    };
    let id = super::features::sketch_id(s, Some(key), cmd, "sketch")?;
    let state = s.model.state();
    let ss = state.sketch(id).ok_or_else(|| bad(cmd, "that sketch is not part of the model yet (it is rolled back)"))?;
    let frame = Frame::facing(ss.plane.normal())
        .and_then(|f| if behind { f.rolled_over() } else { Some(f) })
        .ok_or_else(|| bad(cmd, format!("the plane of sketch `{}` has no direction", ss.name)))?;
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
        Ok(ring.iter().map(|q| frame.xy(ss.plane.to_world(*q))).collect())
    };
    let one = |n: usize| {
        profiles.get(n).ok_or_else(|| bad(cmd, format!("sketch `{}` has {} profile(s); `profile` {n} does not exist", ss.name, profiles.len())))
    };
    let centroid = |loop2: &Loop2| frame.xy(ss.plane.to_world(loop2.centroid()));

    let mut q = obj.clone();
    q.remove("sketch");
    q.remove("profile");
    q.remove("from_behind");
    let mut set = |key: &str, v: Value| -> Result<()> {
        if q.contains_key(key) {
            return Err(bad(cmd, format!("`{key}` comes from the sketch; give one or the other")));
        }
        q.insert(key.into(), v);
        Ok(())
    };
    match operation {
        "facing" => {
            let [lo, hi] = reach_of(&world(&one(pick.unwrap_or(0))?.region.outer)?);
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
    let mut corners = Vec::with_capacity(2 * profiles.len());
    for profile in profiles.iter() {
        corners.extend(reach_of(&world(&profile.region.outer)?));
    }
    Ok(Some(Drawn { params: Value::Object(q), frame, z0: frame.height(ss.plane.origin), reach: reach_of(&corners) }))
}

/// The lowest and the highest corner of the box round `points`.
pub(super) fn reach_of(points: &[[f64; 2]]) -> [[f64; 2]; 2] {
    let mut reach = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
    for pt in points {
        reach = [[reach[0][0].min(pt[0]), reach[0][1].min(pt[1])], [reach[1][0].max(pt[0]), reach[1][1].max(pt[1])]];
    }
    reach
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
    for v in [ss.plane.origin, ss.plane.x, ss.plane.y] {
        [v.x, v.y, v.z].map(f64::to_bits).hash(&mut h);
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
