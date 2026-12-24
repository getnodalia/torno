//! Geometry for `cam.*` taken from a flat face of a body: `face` (a point on it, or its name from
//! `model.faces`) with `face_body`. The way it faces is up (see `cam_frame`), so "down" and "highest"
//! here are along it. Its outer edge is the outline (and the facing rectangle's bounds); an inner loop
//! is a pocket's island unless the wall there goes down, which makes it a hole the tool passes over;
//! and the round holes in it are what a drill or a bore goes down. The program's z 0 is the body's
//! highest point, so when the call has no depth a face below it gives one, and so do the holes, whose
//! own bottom is the depth of a drill or a bore. A pocket with `open` sides takes as its islands
//! whatever of the body stands just above the face instead, on it or beside it.

use serde_json::{Value, json};
use solidcore_record::brep::Loop;
use solidcore_record::{Loop2, Seg2, Vec2, Vec3};
use torno_geom::prelude::*;
use torno_kernel::Body;

use super::cam_frame::{Frame, height};
use super::cam_sketch::{MAX_POINTS, MAX_PROFILES, TOLERANCE, reach_of};
use super::face::{FaceRefForm, face_at_state, face_ref_form};
use crate::params::{bad, str_};
use crate::{Result, Session};

/// A flat face read for an operation, in the program's x and y.
pub(super) struct Face {
    /// The body it is on, as the model names it.
    body: String,
    pub(super) frame: Frame,
    /// The face's height, and the body's highest point: the program's z 0.
    z: f64,
    pub(super) top: f64,
    /// The body's reach in x and y: its lowest and highest corner.
    pub(super) reach: [[f64; 2]; 2],
    outer: Loop2,
    /// The other loops, each with how far below the body's top the wall there ends when it goes
    /// down (a hole in the face), or `None` when the part stands up.
    inner: Vec<(Loop2, Option<f64>)>,
    /// The outlines of what stands above the face's height, read only for a pocket with open sides.
    standing: Vec<Vec<[f64; 2]>>,
}

/// A round hole in the face, and how far below the body's top its wall ends.
#[derive(Clone, Copy)]
struct Hole {
    center: [f64; 2],
    diameter: f64,
    depth: f64,
}

/// The face `p` names with `face` and `face_body`.
pub(super) fn read(s: &Session, cmd: &str, p: &Value) -> Result<Face> {
    let on = str_(p, "face_body");
    if p.get("face_body").is_some_and(|v| !v.is_null()) && on.is_none() {
        return Err(bad(cmd, "`face_body` is the name of a body"));
    }
    let value = p.get("face").ok_or_else(|| bad(cmd, "`face_body` needs a `face`"))?;
    let state = s.world_state()?;
    let point = match face_ref_form(value).map_err(|why| bad(cmd, why))? {
        FaceRefForm::Point(point) => point,
        FaceRefForm::Name(name) => torno_doc::naming::named_face_point(&state, on, name).map_err(|why| bad(cmd, why))?,
    };
    if !point.is_finite() {
        return Err(bad(cmd, "a face's point must be finite"));
    }
    let (mesh, index, distance, name) = face_at_state(&state, point, on)
        .map_err(|names| bad(cmd, format!("that point is on several bodies ({}); choose one with `face_body`", names.join(", "))))?
        .ok_or_else(|| bad(cmd, "the design has no body face to read"))?;
    if distance > (mesh.bounds().diagonal() * 1e-3).max(1e-3) {
        return Err(bad(cmd, "no body face at that point"));
    }
    let body = &state.body(&name).ok_or_else(|| bad(cmd, "that body is not in the model"))?.body;
    let index = index as usize;
    let plane = body.planar_face(index).ok_or_else(|| bad(cmd, "that face is not flat; only a flat face is read"))?;
    let frame = Frame::facing(plane.normal()).ok_or_else(|| bad(cmd, "that face has no direction"))?;
    let z = height(frame.height(plane.origin));
    let (lo, hi) = frame.bounds(body).map_err(|e| bad(cmd, e))?;
    let top = height(hi[2]);
    let level = frame.level(z).ok_or_else(|| bad(cmd, "that face's height is not a number"))?;
    let rings = crate::drawing_view::face_rings(body, index, &level, TOLERANCE)
        .ok_or_else(|| bad(cmd, "an edge of that face is not read exactly, so it gives no outline"))?;
    if rings.len() > MAX_PROFILES {
        return Err(bad(cmd, format!("that face has too many openings ({})", rings.len())));
    }
    let down = goes_down(body, index, &frame, z).into_iter().map(|below| below.map(|d| height(top - z + d)));
    let mut loops: Vec<(Loop2, Option<f64>)> = rings.into_iter().zip(down).collect();
    let largest = loops.iter().enumerate().max_by(|(_, a), (_, b)| a.0.signed_area().abs().total_cmp(&b.0.signed_area().abs())).map(|(at, _)| at);
    let outer = loops.remove(largest.ok_or_else(|| bad(cmd, "that face has no edge"))?).0.ccw();
    let open = p.get("open").and_then(Value::as_bool) == Some(true);
    let standing = if open { standing(cmd, body, &frame, z)? } else { Vec::new() };
    Ok(Face { body: name, frame, z, top, reach: [[lo[0], lo[1]], [hi[0], hi[1]]], outer, inner: loops, standing })
}

/// The outlines of what `body` has a hair above the height `z` of `frame`: the faces a cut there
/// leaves, taken from the exact body. Every loop of them is one outline.
fn standing(cmd: &str, body: &Body, frame: &Frame, z: f64) -> Result<Vec<Vec<[f64; 2]>>> {
    let above = z + TOLERANCE;
    let level = frame.level(above).ok_or_else(|| bad(cmd, "that face's height is not a number"))?;
    let (cut, _) = torno_kernel::half_space(body, &level, true).map_err(|e| bad(cmd, e.to_string()))?;
    let Some(cut) = cut else { return Ok(Vec::new()) };
    let at_level = |plane: &solidcore_record::Plane| {
        plane.normal().dot(frame.up()).abs() > 1.0 - 1e-9 && (frame.height(plane.origin) - above).abs() < TOLERANCE / 10.0
    };
    let mut out = Vec::new();
    for index in (0..cut.face_count()).filter(|index| cut.planar_face(*index).is_some_and(|plane| at_level(&plane))) {
        let rings = crate::drawing_view::face_rings(&cut, index, &level, TOLERANCE)
            .ok_or_else(|| bad(cmd, "an edge of what stands beside that face is not read exactly, so it gives no outline"))?;
        for ring in rings {
            let points = ring.polyline(TOLERANCE);
            if points.len() > MAX_POINTS {
                return Err(bad(cmd, format!("an edge loop of what stands beside that face has more than {MAX_POINTS} points")));
            }
            out.push(points.iter().map(|v| [v.x, v.y]).collect());
        }
    }
    Ok(out)
}

/// For each loop of edges of face `index`, how far down what lies beyond it goes when it goes down
/// and nowhere up: read from the corners of the faces that share its edges. A wall whose height can't be told
/// (a dome) counts as standing up, so the tool stays clear of it.
fn goes_down(body: &Body, index: usize, frame: &Frame, z: f64) -> Vec<Option<f64>> {
    let record = body.record();
    let tol = body.planar_edges_tolerance();
    let heights = |face: usize| {
        let loops = record.faces.get(face).map(|f| f.loops.as_slice()).unwrap_or_default();
        let corners = loops.iter().flat_map(|l| match l {
            Loop::Edges { edges } => {
                edges.iter().filter_map(|e| record.edges.get(e.edge as usize)).flat_map(|e| e.vertices.iter().copied()).collect::<Vec<_>>()
            }
            Loop::Vertex { vertex } => vec![*vertex],
        });
        corners.filter_map(|v| record.vertices.get(v as usize)).map(|v| frame.height(Vec3::from(v.point)) - z).collect::<Vec<_>>()
    };
    let Some(face) = record.faces.get(index) else { return Vec::new() };
    let edges = face.loops.iter().filter_map(|l| match l {
        Loop::Edges { edges } => Some(edges),
        Loop::Vertex { .. } => None,
    });
    edges
        .map(|edges| {
            let mut beyond: Vec<usize> = Vec::new();
            for used in edges.iter().filter_map(|e| record.edges.get(e.edge as usize)).flat_map(|e| e.uses.iter()) {
                let other = used.face as usize;
                if other != index && !beyond.contains(&other) {
                    beyond.push(other);
                }
            }
            let around: Vec<f64> = beyond.into_iter().flat_map(heights).collect();
            let deepest = around.iter().fold(0.0_f64, |low, h| low.min(*h));
            (deepest < -tol && !around.iter().any(|h| *h > tol)).then_some(-deepest)
        })
        .collect()
}

/// The centre and diameter of a loop that is one whole circle.
fn round(ring: &Loop2) -> Option<([f64; 2], f64)> {
    let mut whole: Option<(Vec2, f64)> = None;
    for seg in &ring.segs {
        let Seg2::Arc { center, radius, .. } = seg else { return None };
        match whole {
            None => whole = Some((*center, *radius)),
            Some((c, r)) if c.dist(*center) > 1e-6 || (r - radius).abs() > 1e-6 => return None,
            Some(_) => {}
        }
    }
    whole.map(|(c, r)| ([c.x, c.y], 2.0 * r))
}

impl Face {
    /// `p` with `face` and `face_body` replaced by the geometry `operation` needs, and by the
    /// face's depth below the body's top when the call gives no depth.
    pub(super) fn into_params(self, cmd: &str, operation: &str, p: &Value) -> Result<Value> {
        let mut q = p.as_object().cloned().unwrap_or_default();
        q.remove("face");
        q.remove("face_body");
        let pick = match q.remove("profile") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(cmd, "`profile` must be a whole number from 0"))?),
        };
        if pick.is_some() && !matches!(operation, "drill" | "bore") {
            return Err(bad(cmd, "with a `face`, `profile` picks one of its round holes for a drill or a bore"));
        }
        for key in ["outline", "islands", "rect", "center", "points"] {
            if q.contains_key(key) {
                return Err(bad(cmd, format!("`{key}` comes from the face; give one or the other")));
            }
        }
        let flat = |ring: &Loop2| -> Result<Vec<[f64; 2]>> {
            let points = ring.polyline(TOLERANCE);
            if points.len() > MAX_POINTS {
                return Err(bad(cmd, format!("an edge loop of that face has more than {MAX_POINTS} points")));
            }
            Ok(points.iter().map(|v| [v.x, v.y]).collect())
        };
        let no_depth = q.get("cut").and_then(|cut| cut.get("depth")).is_none_or(Value::is_null);
        let mut depth = self.depth();
        match operation {
            "facing" => {
                let [lo, hi] = reach_of(&flat(&self.outer)?);
                q.insert("rect".into(), json!([lo[0], lo[1], hi[0], hi[1]]));
            }
            "contour" | "chamfer" => {
                q.insert("outline".into(), json!(flat(&self.outer)?));
            }
            "pocket" => {
                q.insert("outline".into(), json!(flat(&self.outer)?));
                if q.get("open").and_then(Value::as_bool) == Some(true) {
                    q.insert("islands".into(), json!(self.standing));
                } else {
                    let islands = self.inner.iter().filter(|(_, down)| down.is_none()).map(|(ring, _)| flat(ring)).collect::<Result<Vec<_>>>()?;
                    q.insert("islands".into(), json!(islands));
                }
            }
            "drill" | "bore" => {
                let asked = q.get("hole_diameter").and_then(Value::as_f64);
                let holes = self.holes(cmd, asked, pick)?;
                if operation == "drill" {
                    q.remove("hole_diameter");
                    q.insert("points".into(), json!(holes.iter().map(|h| h.center).collect::<Vec<_>>()));
                } else if let [hole] = holes.as_slice() {
                    q.insert("center".into(), json!(hole.center));
                    q.insert("hole_diameter".into(), json!(hole.diameter));
                } else {
                    return Err(bad(cmd, format!("that face has {} round holes; pick one with `profile`, from 0", holes.len())));
                }
                depth = holes.first().map(|h| h.depth);
                if no_depth && holes.iter().any(|h| depth.is_some_and(|d| (h.depth - d).abs() > 1e-3)) {
                    return Err(bad(cmd, "those holes end at different depths: set `depth` in `cut`, or pick one hole with `profile`"));
                }
            }
            other => return Err(bad(cmd, format!("`{other}` takes no geometry from a face (give its own values)"))),
        }
        if let Some(cut) = q.get_mut("cut").and_then(Value::as_object_mut).filter(|_| no_depth) {
            let depth = depth.ok_or_else(|| bad(cmd, "that face is the top of its body, so it gives no depth: set `depth` in `cut`"))?;
            cut.insert("depth".into(), json!(depth));
        }
        Ok(Value::Object(q))
    }

    /// How far the face lies below the body's highest point, or `None` when it is the top.
    fn depth(&self) -> Option<f64> {
        Some(self.top - self.z).filter(|d| *d > 1e-6)
    }

    /// The round holes that go down from the face, or the one `pick`ed among them. Holes of several
    /// diameters are not one tool's work, so they are refused until `diameter` says which.
    fn holes(&self, cmd: &str, diameter: Option<f64>, pick: Option<usize>) -> Result<Vec<Hole>> {
        let whole = |(ring, down): &(Loop2, Option<f64>)| {
            let ((center, diameter), depth) = (round(ring)?, (*down)?);
            Some(Hole { center, diameter, depth })
        };
        let mut holes: Vec<Hole> = self.inner.iter().filter_map(whole).collect();
        holes.sort_by(|a, b| a.center[0].total_cmp(&b.center[0]).then(a.center[1].total_cmp(&b.center[1])));
        if holes.is_empty() {
            return Err(bad(cmd, "that face has no round hole going down from it"));
        }
        if let Some(n) = pick {
            let hole = holes
                .get(n)
                .copied()
                .ok_or_else(|| bad(cmd, format!("that face has {} round hole(s); `profile` {n} does not exist", holes.len())))?;
            return Ok(vec![hole]);
        }
        let mut sizes: Vec<f64> = holes.iter().map(|h| h.diameter).collect();
        sizes.sort_by(f64::total_cmp);
        sizes.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let list = || sizes.iter().map(|d| format!("{d:.3}")).collect::<Vec<_>>().join(", ");
        match diameter {
            Some(d) => {
                holes.retain(|h| (h.diameter - d).abs() < 1e-3);
                if holes.is_empty() {
                    return Err(bad(cmd, format!("that face has no round hole of {d} mm; it has {} mm", list())));
                }
            }
            None if sizes.len() > 1 => {
                return Err(bad(cmd, format!("that face has holes of several diameters ({} mm); choose one with `hole_diameter`", list())));
            }
            None => {}
        }
        Ok(holes)
    }

    /// What the answer says of the face: its body, its height and the height of the program's z 0,
    /// both from the part's origin along the way that is up.
    pub(super) fn describe(&self) -> Value {
        json!({"body": self.body, "z": self.z, "top": self.top})
    }
}

/// The depth the face at `point` of `body` gives an operation, when it lies below the body's top.
pub fn depth(s: &Session, body: &str, point: Vec3) -> Option<f64> {
    at(s, body, point).ok()?.depth()
}

fn at(s: &Session, body: &str, point: Vec3) -> Result<Face> {
    read(s, "cam.toolpath", &json!({"face": [point.x, point.y, point.z], "face_body": body}))
}

/// A fingerprint of what an operation reads from the face at `point` of `body`: it changes when the
/// design moves or reshapes it. 1 when there is no such face to read (any more).
pub fn fingerprint(s: &Session, body: &str, point: Vec3) -> u64 {
    use std::hash::{Hash, Hasher};
    let Ok(face) = at(s, body, point) else { return 1 };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // What stands beside the face matters to a pocket with open sides.
    if let Some(body) = s.world_state().ok().and_then(|state| state.body(body).map(|b| b.body.clone())) {
        body.record().vertices.iter().flat_map(|v| v.point).for_each(|v| v.to_bits().hash(&mut h));
    }
    let up = face.frame.up();
    [up.x, up.y, up.z, face.z].map(f64::to_bits).hash(&mut h);
    face.top.to_bits().hash(&mut h);
    for (ring, down) in std::iter::once((&face.outer, None)).chain(face.inner.iter().map(|(ring, down)| (ring, *down))) {
        down.map(f64::to_bits).hash(&mut h);
        for q in ring.polyline(0.05).iter() {
            q.x.to_bits().hash(&mut h);
            q.y.to_bits().hash(&mut h);
        }
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block 60 x 40 x 20 with a pocket 30 x 20 whose floor is at z 12, a boss in the pocket up
    /// to z 17, a through hole of 6 mm in the floor, and in the top two holes of 5 mm and one of 8.
    fn part() -> Session {
        let mut s = Session::default();
        let mut run = |id: &str, p: Value| s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        run("solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Part"}));
        run("solid.box", json!({"length": 30, "width": 20, "height": 8, "corner": [10, 10, 12], "operation": "cut", "targets": ["Part"]}));
        run("solid.box", json!({"length": 6, "width": 6, "height": 5, "corner": [15, 17, 12], "operation": "join", "targets": ["Part"]}));
        for (x, y, d) in [(33, 20, 6), (5, 5, 5), (55, 5, 5), (55, 35, 8)] {
            run("solid.cylinder", json!({"diameter": d, "height": 30, "base": [x, y, -5], "operation": "cut", "targets": ["Part"]}));
        }
        s
    }

    fn call() -> Value {
        json!({"tool": {"diameter": 4, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000},
               "cut": {"step_down": 2, "safe_z": 5, "stepover": 0.4}, "face": [12, 12, 12]})
    }

    fn length(v: &Value) -> f64 {
        v["cutting_length_mm"].as_f64().unwrap()
    }

    /// How near `at` the drawn cutting moves of an answer come, in mm.
    fn nearest_cut(answer: &Value, at: [f64; 2]) -> f64 {
        let xy = |q: &Value| [q[0].as_f64().unwrap() - at[0], q[1].as_f64().unwrap() - at[1]];
        let mut near = f64::INFINITY;
        for run in answer["path"].as_array().unwrap().iter().filter(|r| r["cutting"] == json!(true)) {
            for w in run["points"].as_array().unwrap().windows(2) {
                let (a, b) = (xy(&w[0]), xy(&w[1]));
                let d = [b[0] - a[0], b[1] - a[1]];
                let len2 = d[0] * d[0] + d[1] * d[1];
                let t = if len2 > 0.0 { (-(a[0] * d[0] + a[1] * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
                near = near.min((a[0] + t * d[0]).hypot(a[1] + t * d[1]));
            }
        }
        near
    }

    #[test]
    fn a_pocket_floor_gives_the_outline_the_depth_and_only_the_boss_as_an_island() {
        let mut s = part();
        let mut p = call();
        p["path"] = json!(true);
        let taken = super::read(&s, "cam.pocket", &p).unwrap().into_params("cam.pocket", "pocket", &p).unwrap();
        assert_eq!(taken["islands"].as_array().unwrap().len(), 1, "{taken}");
        let read = s.execute("cam.pocket", &p).unwrap();
        assert!((read["min_z"].as_f64().unwrap() + 8.0).abs() < 1e-6, "the floor is 8 mm below the top: {}", read["min_z"]);
        assert_eq!(read["frame"]["origin"], json!([0.0, 0.0, 20.0]), "z 0 is the top of the body");
        assert_eq!(read["face"]["body"], json!("Part"));
        let mut typed = call();
        typed.as_object_mut().unwrap().remove("face");
        typed["cut"]["depth"] = json!(8);
        typed["outline"] = json!([[10, 10], [40, 10], [40, 30], [10, 30]]);
        typed["islands"] = json!([[[15, 17], [21, 17], [21, 23], [15, 23]]]);
        let by_hand = s.execute("cam.pocket", &typed).unwrap();
        assert!((length(&read) / length(&by_hand) - 1.0).abs() < 0.02, "{} against {}: {taken}", length(&read), length(&by_hand));
        // The cutter goes over the hole in the floor, which it would keep its distance from if the hole
        // were an island like the boss.
        assert!(nearest_cut(&read, [33.0, 20.0]) < 2.0, "{}", nearest_cut(&read, [33.0, 20.0]));
        typed["path"] = json!(true);
        typed["islands"].as_array_mut().unwrap().push(json!([[30, 17], [36, 17], [36, 23], [30, 23]]));
        let kept = s.execute("cam.pocket", &typed).unwrap();
        assert!(nearest_cut(&kept, [33.0, 20.0]) > 4.9, "{}", nearest_cut(&kept, [33.0, 20.0]));
        // A depth in the call is kept.
        p["cut"]["depth"] = json!(3);
        assert!((s.execute("cam.pocket", &p).unwrap()["min_z"].as_f64().unwrap() + 3.0).abs() < 1e-6);
    }

    /// A block 60 x 40 x 20 with a step across one end, 20 long and 8 deep, open on three sides, and
    /// under it, out of a ledge that goes on 10 mm further down, a post as high as the block.
    fn stepped() -> Session {
        let mut s = Session::default();
        let mut run = |id: &str, p: Value| s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        run("solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Part"}));
        run("solid.box", json!({"length": 20, "width": 40, "height": 8, "corner": [0, 0, 12], "operation": "cut", "targets": ["Part"]}));
        run("solid.box", json!({"length": 10, "width": 40, "height": 6, "corner": [-10, 0, 0], "operation": "join", "targets": ["Part"]}));
        run("solid.box", json!({"length": 4, "width": 6, "height": 14, "corner": [-6, 17, 6], "operation": "join", "targets": ["Part"]}));
        s
    }

    #[test]
    fn a_step_open_to_the_outside_is_milled_to_its_edges_and_round_what_stands_by_it() {
        let job = |open: bool| {
            let mut p = call();
            let q = p.as_object_mut().unwrap();
            q.insert("operation".into(), json!("pocket"));
            q.insert("face".into(), json!([10, 5, 12]));
            q.insert("face_body".into(), json!("Part"));
            q.insert("open".into(), json!(open));
            // The block as high as the part and as wide as its ledge.
            json!({"stock": {"size": [70, 40], "thickness": 20}, "part": "Part", "cell": 0.25, "operations": [p]})
        };
        let run = |open: bool| stepped().execute("cam.job", &job(open)).unwrap();
        let (shut, open) = (run(false), run(true));
        assert_eq!(open["finished"]["gouged_mm3"], json!(0.0), "{}", open["finished"]);
        // The ledge beside it is another operation's work; what is on the step is this one's.
        let left = |v: &Value| v["finished"]["left_mm3"].as_f64().unwrap();
        assert!(left(&open) < left(&shut) - 20.0, "{} against {}", left(&open), left(&shut));

        let mut s = stepped();
        let mut p = job(true)["operations"][0].clone();
        p["path"] = json!(true);
        let out = s.execute("cam.pocket", &p).unwrap();
        // Past the open sides, by up to the tool's radius, and 2 mm from the post, whose near side is at x -2.
        for past in [[10.0, -1.9], [10.0, 41.9], [-1.9, 5.0]] {
            assert!(nearest_cut(&out, past) < 0.02, "{past:?}");
        }
        let post = nearest_cut(&out, [-2.0, 20.0]);
        assert!((1.98..2.1).contains(&post), "{post}");
        assert!((nearest_cut(&out, [20.0, 20.0]) - 2.0).abs() < 0.02, "the wall behind it");

        // The pocket in a block is the same one either way: it has no open side.
        let mut s = part();
        let mut p = call();
        let shut = length(&s.execute("cam.pocket", &p).unwrap());
        p["open"] = json!(true);
        let open = length(&s.execute("cam.pocket", &p).unwrap());
        assert!((open / shut - 1.0).abs() < 1e-3, "{open} against {shut}");
        assert!(s.execute("cam.contour", &p).unwrap_err().to_string().contains("`open` applies to a pocket"));
    }

    #[test]
    fn what_stands_above_a_floor_is_read_from_the_exact_body() {
        let mut s = stepped();
        // On the step, a tube: 8 mm across with a bore of 4.
        s.execute("solid.cylinder", &json!({"base": [10, 30, 12], "diameter": 8, "height": 5, "operation": "join", "targets": ["Part"]})).unwrap();
        s.execute("solid.cylinder", &json!({"base": [10, 30, 12], "diameter": 4, "height": 5, "operation": "cut", "targets": ["Part"]})).unwrap();
        let state = s.world_state().unwrap();
        let body = &state.body("Part").unwrap().body;
        let frame = Frame::facing(Vec3::Z).unwrap();
        let mut areas: Vec<f64> = standing("cam.pocket", body, &frame, 12.0)
            .unwrap()
            .iter()
            .map(|l| l.iter().zip(l.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0)
            .collect();
        areas.sort_by(f64::total_cmp);
        // The bore, the post out on the ledge, the tube and what is left of the block beside the step.
        let pi = std::f64::consts::PI;
        let expected = [4.0 * pi, 24.0, 16.0 * pi, 40.0 * 40.0];
        assert_eq!(areas.len(), expected.len(), "{areas:?}");
        for (area, expected) in areas.iter().zip(expected) {
            assert!((area - expected).abs() < 0.25, "{areas:?}");
        }
        // Nothing stands above the top.
        assert!(standing("cam.pocket", body, &frame, 20.0).unwrap().is_empty());
    }

    #[test]
    fn the_fingerprint_follows_what_stands_beside_the_face() {
        let at = |s: &Session| fingerprint(s, "Part", Vec3::new(10.0, 5.0, 12.0));
        let mut s = stepped();
        let before = at(&s);
        assert_eq!(before, at(&stepped()));
        s.execute("solid.box", &json!({"length": 4, "width": 6, "height": 10, "corner": [-6, 30, 6], "operation": "join", "targets": ["Part"]}))
            .unwrap();
        assert_ne!(before, at(&s));
    }

    #[test]
    fn a_contour_and_a_facing_follow_the_top_face_and_need_a_depth_there() {
        let mut s = part();
        let mut p = call();
        p["face"] = json!([30, 2, 20]);
        assert!(s.execute("cam.contour", &p).unwrap_err().to_string().contains("depth"));
        p["cut"]["depth"] = json!(4);
        let mut typed = p.clone();
        typed.as_object_mut().unwrap().remove("face");
        typed["outline"] = json!([[0, 0], [60, 0], [60, 40], [0, 40]]);
        let (read, by_hand) = (s.execute("cam.contour", &p).unwrap(), s.execute("cam.contour", &typed).unwrap());
        assert!((length(&read) - length(&by_hand)).abs() < 1e-3);
        typed.as_object_mut().unwrap().remove("outline");
        typed["rect"] = json!([0, 0, 60, 40]);
        assert_eq!(s.execute("cam.facing", &p).unwrap()["gcode"], s.execute("cam.facing", &typed).unwrap()["gcode"]);
    }

    #[test]
    fn a_drill_goes_down_the_round_holes_of_one_diameter_and_a_bore_down_one() {
        let mut s = part();
        let mut p = call();
        p["face"] = json!([30, 2, 20]);
        p["cut"]["depth"] = json!(20);
        let mixed = s.execute("cam.drill", &p).unwrap_err().to_string();
        assert!(mixed.contains("5.000, 8.000"), "{mixed}");
        p["hole_diameter"] = json!(5);
        let mut typed = p.clone();
        let t = typed.as_object_mut().unwrap();
        t.remove("face");
        t.remove("hole_diameter");
        typed["points"] = json!([[5, 5], [55, 5]]);
        let (read, by_hand) = (s.execute("cam.drill", &p).unwrap(), s.execute("cam.drill", &typed).unwrap());
        assert_eq!(read["moves"], by_hand["moves"]);
        assert!((length(&read) - length(&by_hand)).abs() < 1e-6);
        p["hole_diameter"] = json!(7);
        assert!(s.execute("cam.drill", &p).unwrap_err().to_string().contains("no round hole of 7"));
        p["hole_diameter"] = json!(5);
        assert!(s.execute("cam.bore", &p).unwrap_err().to_string().contains("2 round holes"));
        p["profile"] = json!(1);
        let bored = s.execute("cam.bore", &p).unwrap();
        typed.as_object_mut().unwrap().remove("points");
        typed["center"] = json!([55, 5]);
        typed["hole_diameter"] = json!(5);
        assert!((length(&bored) - length(&s.execute("cam.bore", &typed).unwrap())).abs() < 1e-6);
        // Without a depth the holes give their own: through the block from its top, and from the
        // pocket's floor through what is left below it, not just down to the floor.
        let low = |s: &mut Session, id: &str, p: &Value| s.execute(id, p).unwrap()["min_z"].as_f64().unwrap();
        p["cut"].as_object_mut().unwrap().remove("depth");
        assert!((low(&mut s, "cam.bore", &p) + 20.0).abs() < 1e-6);
        assert!((low(&mut s, "cam.drill", &call()) + 20.0).abs() < 1e-6);
        // Holes of one size that end at different depths have no single depth to give.
        s.execute("solid.cylinder", &json!({"diameter": 5, "height": 20, "base": [5, 35, 14], "operation": "cut", "targets": ["Part"]})).unwrap();
        p.as_object_mut().unwrap().remove("profile");
        let uneven = s.execute("cam.drill", &p).unwrap_err().to_string();
        assert!(uneven.contains("different depths"), "{uneven}");
        p["profile"] = json!(1);
        assert!((low(&mut s, "cam.drill", &p) + 6.0).abs() < 1e-6, "the blind hole is 6 mm deep");
    }

    #[test]
    fn a_face_that_cannot_be_milled_or_is_misused_is_refused_with_the_reason() {
        let mut s = part();
        let mut refused = |id: &str, key: &str, v: Value, why: &str| {
            let mut p = call();
            p["cut"]["depth"] = json!(4);
            p[key] = v;
            let e = s.execute(id, &p).unwrap_err().to_string();
            assert!(e.contains(why), "{key}: {e}");
        };
        refused("cam.pocket", "face", json!([33, 17, 5]), "not flat");
        refused("cam.pocket", "face", json!([500, 0, 0]), "no body face");
        refused("cam.pocket", "face", json!("Nothing"), "Nothing");
        refused("cam.pocket", "face", json!(7), "face");
        refused("cam.pocket", "face_body", json!("Other"), "no body face");
        refused("cam.pocket", "face_body", json!(3), "face_body");
        refused("cam.pocket", "outline", json!([[0, 0], [1, 0], [1, 1]]), "outline");
        refused("cam.pocket", "profile", json!(0), "profile");
        refused("cam.pocket", "sketch", json!("Plate"), "sketch");
        refused("cam.drill", "profile", json!(9), "does not exist");
        refused("cam.slot", "width", json!(5), "slot");
    }

    #[test]
    fn the_fingerprint_follows_the_face() {
        let mut s = part();
        let at = Vec3::new(12.0, 12.0, 12.0);
        let before = fingerprint(&s, "Part", at);
        assert_eq!(before, fingerprint(&s, "Part", at));
        s.execute("solid.box", &json!({"length": 5, "width": 5, "height": 2, "corner": [24, 17, 12], "operation": "join", "targets": ["Part"]}))
            .unwrap();
        assert!(before != 1 && before != fingerprint(&s, "Part", at));
        assert_eq!(fingerprint(&s, "Gone", at), 1);
        assert!((depth(&s, "Part", at).unwrap() - 8.0).abs() < 1e-6);
        assert_eq!(depth(&s, "Part", Vec3::new(30.0, 2.0, 20.0)), None);
    }
}
