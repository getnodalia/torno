//! A whole body for `cam.parallel`, `cam.rough` and `cam.waterline`, which mill its shape instead of an outline: `body` names it
//! (the only one of the design needs no name) and `up` says which way it is held, the part's Z+
//! unless it says another. The program's z 0 is the body's highest point that way, as with a face.

use serde_json::{Value, json};
use solidcore_record::Vec3;
use torno_kernel::{Body, MeshTolerance};

use super::cam_frame::{Frame, height};
use crate::params::bad;
use crate::{Result, Session};

/// How far the triangles that stand for a round surface may lie inside it, mm.
const TOLERANCE: f64 = 0.005;

/// A body to be milled as it stands.
pub(super) struct Shape {
    name: String,
    body: Body,
    pub(super) frame: Frame,
    /// Its highest and its lowest point along the way that is up; the first is the program's z 0.
    pub(super) top: f64,
    bottom: f64,
    /// Its reach in x and y: its lowest and highest corner.
    pub(super) reach: [[f64; 2]; 2],
}

/// The part's directions a call can name.
pub const WAYS: [(&str, Vec3); 6] = [
    ("Z+", Vec3 { x: 0.0, y: 0.0, z: 1.0 }),
    ("Z-", Vec3 { x: 0.0, y: 0.0, z: -1.0 }),
    ("X+", Vec3 { x: 1.0, y: 0.0, z: 0.0 }),
    ("X-", Vec3 { x: -1.0, y: 0.0, z: 0.0 }),
    ("Y+", Vec3 { x: 0.0, y: 1.0, z: 0.0 }),
    ("Y-", Vec3 { x: 0.0, y: -1.0, z: 0.0 }),
];

fn frame(cmd: &str, up: Option<&Value>) -> Result<Frame> {
    let way = match up {
        None | Some(Value::Null) => Some(Vec3::Z),
        Some(Value::String(said)) => WAYS.iter().find(|(name, _)| name.eq_ignore_ascii_case(said)).map(|(_, way)| *way),
        Some(v) => serde_json::from_value::<[f64; 3]>(v.clone()).ok().map(|[x, y, z]| Vec3::new(x, y, z)),
    };
    way.filter(|v| v.is_finite())
        .and_then(Frame::facing)
        .ok_or_else(|| bad(cmd, "`up` is \"Z+\", \"Z-\", \"X+\", \"X-\", \"Y+\", \"Y-\" or a direction [x, y, z] of the part"))
}

/// The body `p` names with `body` and `up`, and `p` without them and with the body's height as its
/// depth when it has none.
pub(super) fn read(s: &Session, cmd: &str, p: &Value) -> Result<(Shape, Value)> {
    let mut q = p.as_object().cloned().unwrap_or_default();
    if let Some(key) = ["face", "face_body", "sketch", "profile", "from_behind"].iter().find(|k| p.get(**k).is_some_and(|v| !v.is_null())) {
        return Err(bad(cmd, format!("this mills a whole `body`, so it takes no `{key}`")));
    }
    let frame = frame(cmd, q.remove("up").as_ref())?;
    let state = s.world_state()?;
    let found = match q.remove("body") {
        None | Some(Value::Null) => match state.bodies.as_slice() {
            [only] => only,
            all => return Err(bad(cmd, format!("the design has {} bodies; name the one to mill with `body`", all.len()))),
        },
        Some(Value::String(name)) => state.body(&name).ok_or_else(|| bad(cmd, format!("there is no body called \"{name}\"")))?,
        Some(_) => return Err(bad(cmd, "`body` is the name of a body")),
    };
    let (lo, hi) = frame.bounds(&found.body).map_err(|e| bad(cmd, e))?;
    let shape = Shape {
        name: found.name.clone(),
        body: found.body.clone(),
        frame,
        top: height(hi[2]),
        bottom: height(lo[2]),
        reach: [[lo[0], lo[1]], [hi[0], hi[1]]],
    };
    if let Some(cut) = q.get_mut("cut").and_then(Value::as_object_mut)
        && cut.get("depth").is_none_or(Value::is_null)
    {
        cut.insert("depth".into(), json!(shape.top - shape.bottom));
    }
    Ok((shape, Value::Object(q)))
}

impl Shape {
    /// The path `make` finds for its surface. That is worked out here and not when it is read, which
    /// is also done only to know how a program holds the part.
    pub(super) fn milled(
        &self,
        make: impl FnOnce(&nodalia_cam::Surface, &dyn Fn() -> bool) -> std::result::Result<nodalia_cam::Toolpath, nodalia_cam::CamError>,
    ) -> std::result::Result<nodalia_cam::Toolpath, nodalia_cam::CamError> {
        let mesh = self.body.mesh(&MeshTolerance::chord(TOLERANCE)).map_err(|e| nodalia_cam::CamError::Unsupported(e.to_string()))?;
        let points = self.frame.points(&mesh.positions, self.top);
        let part = nodalia_cam::Surface { points: &points, triangles: &mesh.triangles };
        make(&part, &|| !torno_doc::progress::cancelled())
    }

    /// What the answer says of it: its name, how high the program's z 0 is from the part's origin,
    /// and its own height, both along the way that is up.
    pub(super) fn describe(&self) -> Value {
        json!({"name": self.name, "top": self.top, "height": self.top - self.bottom})
    }
}

/// The names of the design's bodies, for choosing the one to mill.
pub fn bodies(s: &Session) -> Vec<String> {
    s.world_state().map(|state| state.bodies.iter().map(|b| b.name.clone()).collect()).unwrap_or_default()
}

/// A fingerprint of a body where it stands: it changes when the design moves or reshapes it. 1 when
/// there is no such body (any more).
pub fn fingerprint(s: &Session, body: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let Ok(state) = s.world_state() else { return 1 };
    let Some(found) = state.body(body) else { return 1 };
    if let Some(key) = found.geometry_key() {
        return key;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Ok(mesh) = found.body.mesh(&MeshTolerance::chord(0.05)) {
        mesh.positions.iter().flat_map(|p| [p.x, p.y, p.z]).for_each(|v| v.to_bits().hash(&mut h));
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::Session;

    fn run(s: &mut Session, id: &str, p: Value) -> Value {
        s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    fn num(v: &Value) -> f64 {
        v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
    }

    /// The top of a ball of 40 mm radius, cut to a block 60 x 40 x 20: a dome on the block's floor,
    /// which comes out at its four corners.
    fn dome() -> Session {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Dome"}));
        run(&mut s, "solid.sphere", json!({"radius": 40, "center": [30, 20, -20], "operation": "intersect", "targets": ["Dome"]}));
        s
    }

    fn call(more: Value) -> Value {
        let p = json!({"tool": {"diameter": 8, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000, "corner": 4},
               "cut": {"step_down": 5, "safe_z": 5, "stepover": 0.1}, "body": "Dome"});
        with(p, more)
    }

    /// `p` with `more`; a `corner` there is its tool's.
    fn with(mut p: Value, more: Value) -> Value {
        for (key, v) in more.as_object().unwrap() {
            if key == "corner" { p["tool"][key] = v.clone() } else { p[key] = v.clone() }
        }
        p
    }

    fn op(more: Value) -> Value {
        with(call(json!({"operation": "parallel"})), more)
    }

    fn refused(s: &mut Session, id: &str, p: Value) -> String {
        s.execute(id, &p).unwrap_err().to_string()
    }

    #[test]
    fn a_dome_is_milled_out_of_its_block_and_not_cut_into() {
        let mut s = dome();
        let out = run(&mut s, "cam.job", json!({"operations": [op(json!({}))], "stock": {"size": [60, 40], "thickness": 20}, "part": "Dome"}));
        assert_eq!(out["simulation"]["rapid_in_material"], json!(0));
        assert_eq!(out["simulation"]["below_stock"], json!(false));
        let f = &out["finished"];
        assert_eq!(f["gouged_mm3"], json!(0.0), "{f}");
        // Only where the dome meets the block's floor, under the ball.
        let left = num(&f["left_mm3"]);
        let block = 60.0 * 40.0 * 20.0;
        assert!(left < 0.002 * block, "{left} of {block}");
        // A flat tool of the same size and spacing leaves steps all over it.
        let flat = json!({"operations": [op(json!({"corner": 0}))], "stock": {"size": [60, 40], "thickness": 20}, "part": "Dome"});
        let flat = run(&mut s, "cam.job", flat);
        assert_eq!(flat["finished"]["gouged_mm3"], json!(0.0));
        assert!(num(&flat["finished"]["left_mm3"]) > left);
    }

    #[test]
    fn the_answer_says_what_was_read_and_how_high_the_ridges_are() {
        let mut s = dome();
        let out = run(&mut s, "cam.parallel", call(json!({})));
        assert_eq!(out["body"]["name"], json!("Dome"));
        assert!((num(&out["body"]["top"]) - 20.0).abs() < 1e-6 && (num(&out["body"]["height"]) - 20.0).abs() < 1e-6, "{}", out["body"]);
        assert_eq!(out["frame"]["origin"], json!([0.0, 0.0, 20.0]));
        // Over the block's corners the ball rests on the dome, its centre 44 mm from the dome's.
        let low = -40.0 + (44.0_f64.powi(2) - 30.0 * 30.0 - 20.0 * 20.0).sqrt() - 4.0;
        assert!((num(&out["min_z"]) - low).abs() < 0.01, "{} {low}", out["min_z"]);
        let ridge = 4.0 - (16.0_f64 - 0.16).sqrt();
        assert!((num(&out["scallop_mm"]) - ridge).abs() < 1e-9);
        // The only body needs no name, and a depth and an area may be given.
        let mut p = call(json!({"rect": [20, 10, 40, 30], "path": true}));
        p.as_object_mut().unwrap().remove("body");
        p["cut"]["depth"] = json!(2);
        let out = run(&mut s, "cam.parallel", p);
        assert!((num(&out["min_z"]) + 2.0).abs() < 1e-9, "{}", out["min_z"]);
        let points = out["path"].as_array().unwrap().iter().flat_map(|r| r["points"].as_array().unwrap());
        for q in points {
            assert!(num(&q[0]) > 20.0 - 1e-6 && num(&q[0]) < 40.0 + 1e-6 && num(&q[1]) > 10.0 - 1e-6 && num(&q[1]) < 30.0 + 1e-6, "{q}");
        }
    }

    #[test]
    fn a_rough_clears_the_block_in_levels_and_leaves_the_rest_to_the_finish() {
        let mut s = dome();
        let rough = |more: Value| {
            let mut p = with(json!({"operation": "rough", "corner": 0, "leave": 0.5}), json!({}));
            p["tool"] = json!({"diameter": 10, "feed": 900, "plunge_feed": 300, "spindle_rpm": 6000});
            p["cut"] = json!({"step_down": 3, "safe_z": 5, "stepover": 0.4});
            p["body"] = json!("Dome");
            p.as_object_mut().unwrap().remove("corner");
            with(p, more)
        };
        let job = |ops: Vec<Value>| json!({"operations": ops, "stock": {"size": [60, 40], "thickness": 20}, "cell": 0.4, "part": "Dome"});
        let whole = 60.0 * 40.0 * 20.0;
        let out = run(&mut s, "cam.job", job(vec![rough(json!({}))]));
        assert_eq!((&out["simulation"]["rapid_in_material"], &out["simulation"]["below_stock"]), (&json!(0), &json!(false)));
        assert_eq!(out["finished"]["gouged_mm3"], json!(0.0), "{}", out["finished"]);
        // What stays is the skin asked for and steps no higher than the step down.
        let left = num(&out["finished"]["left_mm3"]);
        assert!(left > 0.5 * 2400.0 && left < 0.09 * whole, "{left} of {whole}");
        // With the finish after it hardly anything is left, and the part is still whole.
        let finish = op(json!({}));
        let both = run(&mut s, "cam.job", job(vec![rough(json!({"ramp": 3})), finish.clone()]));
        assert_eq!(both["finished"]["gouged_mm3"], json!(0.0));
        assert!(num(&both["finished"]["left_mm3"]) < 0.002 * whole, "{}", both["finished"]);
        // Alone it is one call, which says which body it read and draws its path.
        let mut p = rough(json!({"path": true}));
        p.as_object_mut().unwrap().remove("operation");
        let one = run(&mut s, "cam.rough", p.clone());
        assert_eq!((&one["body"]["name"], &one["scallop_mm"]), (&json!("Dome"), &Value::Null));
        assert!(one["path"].as_array().is_some_and(|runs| runs.len() > 10));
        // With what plays it back: the cutter, and a clock that ends when the program does.
        assert_eq!(num(&one["cutter"]["diameter"]), num(&p["tool"]["diameter"]));
        let ends = one["path"].as_array().and_then(|runs| runs.last()?["seconds"].as_array()?.last()?.as_f64()).unwrap();
        assert!((ends - one["estimated_seconds"].as_f64().unwrap()).abs() < 1e-6, "{ends}");
        // The passes' direction means nothing to it, and a ramp must be one a tool can take.
        for (key, v) in [("direction", json!(30)), ("ramp", json!(80)), ("face", json!([30, 20, 20])), ("leave", json!(-1))] {
            let mut p = p.clone();
            p[key] = v;
            let why = refused(&mut s, "cam.rough", p);
            assert!(why.contains(if key == "face" { "body" } else { key }), "{key}: {why}");
        }
    }

    #[test]
    fn a_waterline_finishes_steep_walls_with_lower_ridges_than_parallel_passes() {
        let mut s = Session::default();
        // A block 20 x 20 x 10 cut down to a cone with walls at 70 degrees.
        run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 10, "body_name": "Cone"}));
        let cone = json!({"radius": 8, "top_radius": 4.36, "height": 10, "base": [10, 10, 0], "operation": "intersect", "targets": ["Cone"]});
        run(&mut s, "solid.cone", cone);
        let ball = |operation: &str, more: Value| {
            let p = json!({"operation": operation, "body": "Cone", "tool": {"diameter": 3, "corner": 1.5, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000},
                "cut": {"step_down": 0.5, "safe_z": 5, "stepover": 1.0 / 6.0}});
            with(p, more)
        };
        let clear = with(ball("rough", json!({"leave": 0.15})), json!({"cut": {"step_down": 1, "safe_z": 5, "stepover": 0.3}}));
        let job = |ops: Vec<Value>| json!({"operations": ops, "stock": {"size": [20, 20], "thickness": 10}, "cell": 0.1, "part": "Cone"});
        let mut left = Vec::new();
        for finish in ["parallel", "waterline"] {
            let more = if finish == "parallel" { json!({"cut": {"step_down": 10, "safe_z": 5, "stepover": 1.0 / 6.0}}) } else { json!({"ramp": 3}) };
            let out = run(&mut s, "cam.job", job(vec![clear.clone(), ball(finish, more)]));
            assert_eq!((&out["finished"]["gouged_mm3"], &out["simulation"]["rapid_in_material"]), (&json!(0.0), &json!(0)), "{finish}: {out}");
            left.push(num(&out["finished"]["left_mm3"]));
        }
        assert!(left[1] < left[0], "{left:?}");
        // Alone it is one call; what only passes side by side have is refused.
        let mut p = ball("waterline", json!({}));
        p.as_object_mut().unwrap().remove("operation");
        assert_eq!(run(&mut s, "cam.waterline", p.clone())["body"]["name"], json!("Cone"));
        p["direction"] = json!(30);
        assert!(refused(&mut s, "cam.waterline", p).contains("direction"));
    }

    #[test]
    fn a_body_turned_over_gives_the_same_program_with_that_way_up() {
        let mut s = dome();
        let upright = run(&mut s, "cam.parallel", call(json!({})));
        run(&mut s, "solid.move", json!({"bodies": ["Dome"], "axis": [0, 1, 0], "angle": 90}));
        for up in [json!("X+"), json!([2, 0, 0])] {
            // The part's own long side now runs down the program's y, so the passes turn with it.
            let turned = run(&mut s, "cam.parallel", call(json!({"up": up, "direction": 90})));
            assert_eq!(turned["frame"]["z"], json!([1.0, 0.0, 0.0]));
            let (a, b) = (num(&turned["cutting_length_mm"]), num(&upright["cutting_length_mm"]));
            assert!((a - b).abs() < 2e-3 * b, "{a} {b}");
        }
    }

    #[test]
    fn material_to_leave_stays_on_the_part() {
        let mut s = dome();
        let job = |leave: f64| json!({"operations": [op(json!({"leave": leave}))], "stock": {"size": [60, 40], "thickness": 20}, "part": "Dome"});
        let clean = num(&run(&mut s, "cam.job", job(0.0))["finished"]["left_mm3"]);
        let rough = run(&mut s, "cam.job", job(1.0));
        assert_eq!(rough["finished"]["gouged_mm3"], json!(0.0));
        // The dome's skin is a little over the block's 2400 mm2 seen from above.
        let more = num(&rough["finished"]["left_mm3"]) - clean;
        assert!(more > 1800.0 && more < 3200.0, "{more}");
    }

    #[test]
    fn a_ball_and_a_flat_tool_of_one_diameter_are_two_tools() {
        let mut s = dome();
        let ops = |a: Value, b: Value| json!({"operations": [op(a), op(b)]});
        let out = run(&mut s, "cam.job", ops(json!({"corner": 0}), json!({"corner": 4})));
        assert_eq!((&out["tool_changes"], &out["operations"][1]["number"]), (&json!(1), &json!(2)));
        // Whoever loads them reads which is which.
        assert_eq!(out["tools"], json!([{"number": 1, "diameter": 8.0}, {"number": 2, "diameter": 8.0, "corner": 4.0}]));
        assert!(out["gcode"].as_str().unwrap().contains("T2 M6 (diameter 8, corner radius 4)"));
        assert!(out["sheet"].as_str().unwrap().contains("T2, 8 mm, corner radius 4 mm, spindle"), "{}", out["sheet"]);
        let one = run(&mut s, "cam.job", ops(json!({"corner": 4}), json!({"corner": 4, "direction": 90})));
        assert_eq!(one["tool_changes"], json!(0));
        let clash = refused(&mut s, "cam.job", ops(json!({"corner": 0, "number": 3}), json!({"corner": 4, "number": 3})));
        assert!(clash.contains("T3"), "{clash}");
    }

    #[test]
    fn a_saved_tool_brings_the_radius_of_its_edge() {
        let dir = std::env::temp_dir().join(format!("torno-cam-body-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::cmd::cam_tools::use_tools_file(Some(dir.join("tools.json")));
        let mut s = dome();
        let saved = json!({"name": "Ball 8", "corner": 4, "diameter": 8, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000});
        run(&mut s, "cam.tool_save", saved.clone());
        run(&mut s, "cam.tool_save", json!({"name": "Flat 8", "diameter": 8, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000}));
        let tools = run(&mut s, "cam.tools", json!({}))["tools"].clone();
        assert_eq!((&tools[0]["corner"], &tools[1]["corner"]), (&json!(4.0), &json!(0.0)));
        // A library without rounded tools is written as an older Torno reads it.
        let text = std::fs::read_to_string(dir.join("tools.json")).unwrap();
        assert_eq!(text.matches("corner").count(), 1, "{text}");
        let p = call(json!({"tool": "Ball 8"}));
        let (by_name, by_hand) = (run(&mut s, "cam.parallel", p), run(&mut s, "cam.parallel", call(json!({}))));
        assert_eq!((&by_name["gcode"], &by_name["scallop_mm"]), (&by_hand["gcode"], &by_hand["scallop_mm"]));
        // Too round for its diameter, and a drill has no such edge.
        for bad in [json!({"corner": 4.5}), json!({"corner": -1}), json!({"kind": "drill"})] {
            let mut p = saved.clone();
            p.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
            assert!(s.execute("cam.tool_save", &p).is_err(), "{bad}");
        }
        crate::cmd::cam_tools::use_tools_file(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_does_not_fit_is_refused_with_its_reason() {
        let mut s = dome();
        for (more, said) in [
            (json!({"body": "Nose"}), "Nose"),
            (json!({"body": 3}), "body"),
            (json!({"up": "W+"}), "up"),
            (json!({"up": [0, 0, 0]}), "up"),
            (json!({"corner": 4.1}), "radius"),
            (json!({"leave": -1}), "leave"),
            (json!({"direction": 1000}), "direction"),
            (json!({"rect": [0, 0, 0, 0]}), "area"),
            (json!({"face": [30, 20, 20]}), "body"),
            (json!({"sketch": "Plate"}), "body"),
            (json!({"ramp": 3}), "ramp"),
        ] {
            let why = refused(&mut s, "cam.parallel", call(more.clone()));
            assert!(why.contains(said), "{more}: {why}");
        }
        run(&mut s, "solid.box", json!({"length": 5, "width": 5, "height": 5, "corner": [100, 0, 0], "body_name": "Other"}));
        let mut p = call(json!({}));
        p.as_object_mut().unwrap().remove("body");
        assert!(refused(&mut s, "cam.parallel", p).contains("body"));
        // Its own numbers mean nothing to another operation, which would cut as if they had been heard.
        let flat = |more: Value| {
            let p = json!({"tool": {"diameter": 6, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000},
                "cut": {"depth": 2, "step_down": 2, "safe_z": 5, "stepover": 0.4}, "rect": [0, 0, 20, 20]});
            with(p, more)
        };
        for more in [json!({"body": "Dome"}), json!({"up": "Z+"}), json!({"direction": 45}), json!({"leave": 1})] {
            let why = refused(&mut s, "cam.facing", flat(more.clone()));
            assert!(why.contains("parallel"), "{more}: {why}");
        }
        let mut chamfer = flat(json!({"outline": [[0, 0], [20, 0], [20, 20]], "width": 1, "corner": 1}));
        chamfer.as_object_mut().unwrap().remove("rect");
        assert!(refused(&mut s, "cam.chamfer", chamfer).contains("corner"));
        // A rounded edge is simulated in any milling.
        let stock = json!({"min": [0, 0], "max": [20, 20], "thickness": 5});
        let removed =
            |s: &mut Session, corner: f64| num(&run(s, "cam.facing", flat(json!({"corner": corner, "stock": stock})))["simulation"]["removed_mm3"]);
        assert!(removed(&mut s, 3.0) < removed(&mut s, 0.0) - 10.0);
    }

    #[test]
    fn the_fingerprint_follows_the_body() {
        let mut s = dome();
        let at = |s: &Session| super::fingerprint(s, "Dome");
        let first = at(&s);
        assert_eq!(first, at(&s));
        run(&mut s, "solid.move", json!({"bodies": ["Dome"], "translate": [1, 0, 0]}));
        assert_ne!(first, at(&s));
        assert_eq!(super::fingerprint(&s, "Nose"), 1);
        assert_eq!(super::bodies(&s), ["Dome"]);
    }
}
