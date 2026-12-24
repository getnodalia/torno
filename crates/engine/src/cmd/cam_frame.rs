//! Which way the part is turned for a `cam.*` operation. The tool comes down on the face or the
//! sketch the operation reads, so that way up is the program's Z+. Program x and y are the part's
//! own when Z+ is; a side is seen from outside as it stands, its x level and its y up the part, and
//! the underside is the part rolled over about its X. The origin in x and y is always the part's.

use serde::Deserialize;
use serde_json::{Value, json};
use solidcore_record::{Plane, Vec3};
use torno_geom::prelude::*;

use crate::Session;

/// Three square directions of the part, right-handed: the program's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    x: Vec3,
    y: Vec3,
    z: Vec3,
}

/// The part as it was modelled.
pub(super) const UPRIGHT: Frame = Frame { x: Vec3::X, y: Vec3::Y, z: Vec3::Z };

/// How far two directions may differ and still be the same.
const SAME: f64 = 1e-9;

impl Frame {
    /// The frame whose Z+ is `up`, or nothing when that is no direction.
    pub(super) fn facing(up: Vec3) -> Option<Self> {
        let z = exact(up.normalized()?);
        if z == Vec3::Z {
            return Some(UPRIGHT);
        }
        if z == -Vec3::Z {
            return Some(Self { x: Vec3::X, y: -Vec3::Y, z });
        }
        let x = exact(Vec3::Z.cross(z).normalized()?);
        Some(Self { x, y: exact(z.cross(x)), z })
    }

    /// The same frame with the part rolled over.
    pub(super) fn rolled_over(self) -> Option<Self> {
        Self::facing(-self.z)
    }

    pub(super) fn is(&self, other: &Self) -> bool {
        (self.x - other.x).len() < SAME && (self.z - other.z).len() < SAME
    }

    /// Where a point of the part is in the program's x and y.
    pub(super) fn xy(&self, p: Vec3) -> [f64; 2] {
        [p.dot(self.x), p.dot(self.y)]
    }

    /// How high a point of the part is along the program's Z+, from the part's origin.
    pub(super) fn height(&self, p: Vec3) -> f64 {
        p.dot(self.z)
    }

    /// Points of the part in the program whose zero is `z0` up from the part's origin.
    pub(super) fn points(&self, points: &[Vec3], z0: f64) -> Vec<[f64; 3]> {
        let one = |p: &Vec3| {
            let [x, y] = self.xy(*p);
            [x, y, self.height(*p) - z0]
        };
        points.iter().map(one).collect()
    }

    pub(super) fn up(&self) -> Vec3 {
        self.z
    }

    /// The level plane at `height`, whose own x and y are the program's.
    pub(super) fn level(&self, height: f64) -> Option<Plane> {
        Plane::new(self.z * height, self.x, self.y)
    }

    /// A body's box in the program's axes: the lowest and the highest corner.
    pub(super) fn bounds(&self, body: &torno_kernel::Body) -> std::result::Result<([f64; 3], [f64; 3]), String> {
        let along = [self.x, self.y, self.z];
        let square = along.iter().all(|d| d.x.abs().max(d.y.abs()).max(d.z.abs()) == 1.0);
        // Turning the body gives a tight box in any direction; on the part's own axes its own box is.
        let at = if square {
            let b = body.exact_bounds().map_err(|e| e.to_string())?;
            along.map(|d| [b.min.dot(d), b.max.dot(d)])
        } else {
            let turn =
                [[self.x.x, self.y.x, self.z.x, 0.0], [self.x.y, self.y.y, self.z.y, 0.0], [self.x.z, self.y.z, self.z.z, 0.0], [0.0, 0.0, 0.0, 1.0]];
            let turned = torno_kernel::transform_matrix(body, turn).map_err(|e| e.to_string())?;
            let b = turned.exact_bounds().map_err(|e| e.to_string())?;
            [[b.min.x, b.max.x], [b.min.y, b.max.y], [b.min.z, b.max.z]]
        };
        Ok((at.map(|[a, b]| a.min(b)), at.map(|[a, b]| a.max(b))))
    }

    /// The part's direction that is up, as the operator reads it.
    pub(super) fn said(&self) -> String {
        nodalia_cam::direction(array(self.z))
    }

    pub(super) fn turned(&self) -> nodalia_cam::Turned {
        nodalia_cam::Turned { up: array(self.z), x: array(self.x) }
    }

    /// Where a program with its zero `z0` up from the part's origin is in the part.
    pub(super) fn placement(&self, z0: f64) -> nodalia_cam::Placement {
        nodalia_cam::Placement { origin: array(self.z * z0), x: array(self.x), y: array(self.y), z: array(self.z) }
    }

    /// The frame as an answer gives it: the program's axes in the part, and the place of its zero,
    /// `z0` up from the part's origin.
    pub(super) fn describe(&self, z0: f64) -> Value {
        let at = self.placement(z0);
        json!({"origin": at.origin, "x": at.x, "y": at.y, "z": at.z})
    }
}

/// A frame given back to a command, as [`Frame::describe`] wrote it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FrameIn {
    #[serde(rename = "origin")]
    _origin: Option<[f64; 3]>,
    x: [f64; 3],
    #[serde(rename = "y")]
    _y: Option<[f64; 3]>,
    z: [f64; 3],
}

impl FrameIn {
    pub(super) fn turned(&self) -> nodalia_cam::Turned {
        nodalia_cam::Turned { up: self.z, x: self.x }
    }
}

/// The part's direction that is up in a `frame` of an answer, or nothing when that is its own Z+.
pub fn way_up(frame: &Value) -> Option<String> {
    let z = &frame["z"];
    let up = [z[0].as_f64()?, z[1].as_f64()?, z[2].as_f64()?];
    let said = nodalia_cam::direction(up);
    (said != "Z+").then_some(said)
}

/// Measured directions carry the kernel's last digits: one along an axis is made exactly that.
fn exact(d: Vec3) -> Vec3 {
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for way in [axis, -axis] {
            if (d - way).len() < SAME {
                // (Adding zero turns -0 into 0.)
                return way + Vec3::ZERO;
            }
        }
    }
    d
}

/// A height as measured, without the kernel's last digits: a hundredth of a micrometre is enough.
pub(super) fn height(z: f64) -> f64 {
    (z * 1e5).round() / 1e5
}

/// Three numbers to write, without a negative zero.
fn array(v: Vec3) -> [f64; 3] {
    [v.x + 0.0, v.y + 0.0, v.z + 0.0]
}

/// Where a `cam.<operation>` call has its program's zero and axes, when it reads a sketch or a face
/// that is there. A shape given in numbers goes with any.
pub fn way_held(s: &Session, operation: &str, call: &Value) -> Option<nodalia_cam::Placement> {
    let read = super::cam::place(s, "cam.job", operation, call).ok()?.read?;
    Some(read.frame.placement(read.z0))
}

/// Whether one program can cut what reads both, by the same measure as `cam.job`.
pub fn same_way(a: &nodalia_cam::Placement, b: &nodalia_cam::Placement) -> bool {
    let near = |a: [f64; 3], b: [f64; 3], by: f64| a.iter().zip(b).all(|(a, b)| (a - b).abs() < by);
    near(a.x, b.x, SAME) && near(a.z, b.z, SAME) && near(a.origin, b.origin, 1e-4)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use solidcore_record::Vec3;
    use torno_geom::prelude::*;

    use crate::Session;

    fn run(s: &mut Session, id: &str, p: Value) -> Value {
        s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    /// A block 60 x 40 x 20 whose corner is at the origin, with a pocket 30 x 10 and 6 deep in its
    /// front side (y 0).
    fn block() -> Session {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 60, "width": 40, "height": 20, "body_name": "Part"}));
        run(&mut s, "solid.box", json!({"length": 30, "width": 6, "height": 10, "corner": [10, 0, 5], "operation": "cut", "targets": ["Part"]}));
        s
    }

    fn call(face: Value) -> Value {
        json!({"tool": {"diameter": 4, "feed": 800, "plunge_feed": 300, "spindle_rpm": 8000},
               "cut": {"step_down": 2, "safe_z": 5, "stepover": 0.4}, "face": face, "face_body": "Part", "path": true})
    }

    fn num(v: &Value) -> f64 {
        v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
    }

    fn vec(v: &Value) -> Vec3 {
        Vec3::new(num(&v[0]), num(&v[1]), num(&v[2]))
    }

    /// The ends of the answer's cutting moves, in the part.
    fn cuts(answer: &Value) -> Vec<Vec3> {
        let f = &answer["frame"];
        let (o, x, y, z) = (vec(&f["origin"]), vec(&f["x"]), vec(&f["y"]), vec(&f["z"]));
        let runs = answer["path"].as_array().unwrap().iter().filter(|r| r["cutting"] == json!(true));
        runs.flat_map(|r| r["points"].as_array().unwrap()).map(|p| o + x * num(&p[0]) + y * num(&p[1]) + z * num(&p[2])).collect()
    }

    #[test]
    fn a_pocket_in_a_side_is_milled_with_that_side_up() {
        let mut s = block();
        let read = run(&mut s, "cam.pocket", call(json!([20, 6, 10])));
        assert_eq!(read["frame"], json!({"origin": [0.0, 0.0, 0.0], "x": [1.0, 0.0, 0.0], "y": [0.0, 0.0, 1.0], "z": [0.0, -1.0, 0.0]}));
        assert!((num(&read["min_z"]) + 6.0).abs() < 1e-6, "the floor is 6 mm in from the front: {}", read["min_z"]);
        // Every cut is inside the pocket, a tool radius from its walls.
        let cuts = cuts(&read);
        assert!(cuts.len() > 20);
        for p in &cuts {
            assert!(p.x > 12.0 - 1e-3 && p.x < 38.0 + 1e-3 && p.z > 7.0 - 1e-3 && p.z < 13.0 + 1e-3 && p.y < 6.0 + 1e-6, "{p:?}");
        }
        assert!(cuts.iter().any(|p| (p.y - 6.0).abs() < 1e-6));
        let mut typed = call(json!(null));
        for key in ["face", "face_body"] {
            typed.as_object_mut().unwrap().remove(key);
        }
        typed["cut"]["depth"] = json!(6);
        typed["outline"] = json!([[10, 5], [40, 5], [40, 15], [10, 15]]);
        let by_hand = run(&mut s, "cam.pocket", typed);
        assert!((num(&read["cutting_length_mm"]) - num(&by_hand["cutting_length_mm"])).abs() < 1e-6);
        assert_eq!(by_hand["frame"]["z"], json!([0.0, 0.0, 1.0]));
    }

    #[test]
    fn a_hole_in_each_of_the_six_sides_is_drilled_where_it_is_and_as_deep() {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 60, "width": 40, "height": 20, "corner": [5, -10, 3], "body_name": "Part"}));
        // The middle of each side, moved off centre so that a mirrored frame would miss it.
        let sides = [
            ([1.0, 0.0, 0.0], [65.0, 14.0, 11.0]),
            ([-1.0, 0.0, 0.0], [5.0, 14.0, 11.0]),
            ([0.0, 1.0, 0.0], [21.0, 30.0, 11.0]),
            ([0.0, -1.0, 0.0], [21.0, -10.0, 11.0]),
            ([0.0, 0.0, 1.0], [21.0, 14.0, 23.0]),
            ([0.0, 0.0, -1.0], [21.0, 2.0, 3.0]),
        ];
        for (n, at) in sides {
            let (n, at) = (Vec3::new(n[0], n[1], n[2]), Vec3::new(at[0], at[1], at[2]));
            // A tool that sticks 1 mm out of the side and goes 5 mm in.
            let r = 1.5;
            let base = at - n * 5.0;
            let mut tool = json!({"diameter": 2.0 * r, "height": 6, "base": [0, 0, 0], "body_name": "Tool"});
            tool["base"] = json!([0, 0, 0]);
            run(&mut s, "solid.cylinder", tool);
            let z = Vec3::Z;
            let axis = z.cross(n);
            let (axis, angle) = if axis.len() > 0.5 { (axis, 90.0) } else { (Vec3::X, if n.z > 0.0 { 0.0 } else { 180.0 }) };
            if angle > 0.0 {
                run(&mut s, "solid.move", json!({"bodies": ["Tool"], "axis": [axis.x, axis.y, axis.z], "angle": angle}));
            }
            run(&mut s, "solid.move", json!({"bodies": ["Tool"], "translate": [base.x, base.y, base.z]}));
            run(&mut s, "solid.combine", json!({"target": "Part", "tools": ["Tool"], "operation": "cut"}));
        }
        for (n, at) in sides {
            let (n, at) = (Vec3::new(n[0], n[1], n[2]), Vec3::new(at[0], at[1], at[2]));
            // A point of the side away from the hole.
            let (u, _) = (if n.x.abs() > 0.5 { Vec3::Y } else { Vec3::X }, ());
            let on = at + u * 7.0;
            let read = run(&mut s, "cam.drill", call(json!([on.x, on.y, on.z])));
            assert!((num(&read["min_z"]) + 5.0).abs() < 1e-6, "{n:?}: {}", read["min_z"]);
            let f = &read["frame"];
            let (x, y, z) = (vec(&f["x"]), vec(&f["y"]), vec(&f["z"]));
            assert!((z - n).len() < 1e-12 && (x.cross(y) - z).len() < 1e-12, "{n:?}: {f}");
            let bottom = cuts(&read).into_iter().min_by(|a, b| a.dot(n).total_cmp(&b.dot(n))).unwrap();
            assert!((bottom - (at - n * 5.0)).len() < 1e-6, "{n:?}: {bottom:?}");
        }
    }

    #[test]
    fn a_part_turned_by_any_angle_gives_the_same_program_numbers() {
        let mut s = block();
        let flat = run(&mut s, "cam.pocket", call(json!([20, 6, 10])));
        run(&mut s, "solid.move", json!({"bodies": ["Part"], "axis": [1, 0, 0], "angle": 35}));
        // Where that turn puts the point of the pocket's floor.
        let a = 35.0_f64.to_radians();
        let turned = run(&mut s, "cam.pocket", call(json!([20, 6.0 * a.cos() - 10.0 * a.sin(), 6.0 * a.sin() + 10.0 * a.cos()])));
        assert!((num(&turned["min_z"]) + 6.0).abs() < 1e-5, "{}", turned["min_z"]);
        assert!((num(&turned["cutting_length_mm"]) - num(&flat["cutting_length_mm"])).abs() < 1e-3);
        let z = vec(&turned["frame"]["z"]);
        assert!((z - Vec3::new(0.0, -a.cos(), -a.sin())).len() < 1e-9, "{z:?}");
    }

    /// A 40 x 30 rectangle drawn on `plane`.
    fn drawn(plane: Value) -> Session {
        let mut s = Session::default();
        run(&mut s, "sketch.create", json!({"plane": plane, "name": "Plate"}));
        run(&mut s, "sketch.line", json!({"points": [[0, 0], [40, 0], [40, 30], [0, 30]], "closed": true}));
        run(&mut s, "sketch.finish", json!({}));
        s
    }

    fn sketched() -> Value {
        let mut p = call(json!(null));
        for key in ["face", "face_body"] {
            p.as_object_mut().unwrap().remove(key);
        }
        p["sketch"] = json!("Plate");
        p["cut"]["depth"] = json!(4);
        p
    }

    #[test]
    fn a_sketch_on_any_plane_is_milled_from_the_side_it_faces_or_from_behind() {
        let upright = run(&mut drawn(json!("XY")), "cam.pocket", sketched());
        // The front plane looks along +Y with its y down.
        let mut s = drawn(json!("XZ"));
        let front = run(&mut s, "cam.pocket", sketched());
        assert_eq!(front["frame"]["z"], json!([0.0, 1.0, 0.0]));
        assert!((num(&front["cutting_length_mm"]) - num(&upright["cutting_length_mm"])).abs() < 1e-6);
        for p in cuts(&front) {
            assert!(p.x > 2.0 - 1e-3 && p.x < 38.0 + 1e-3 && p.z < -2.0 + 1e-3 && p.z > -28.0 - 1e-3 && p.y > -4.0 - 1e-6, "{p:?}");
        }
        let mut p = sketched();
        p["from_behind"] = json!(true);
        let behind = run(&mut s, "cam.pocket", p.clone());
        assert_eq!(behind["frame"]["z"], json!([0.0, -1.0, 0.0]));
        for p in cuts(&behind) {
            assert!(p.x > 2.0 - 1e-3 && p.x < 38.0 + 1e-3 && p.z < -2.0 + 1e-3 && p.z > -28.0 - 1e-3 && p.y < 4.0 + 1e-6, "{p:?}");
        }
        p["from_behind"] = json!("yes");
        assert!(s.execute("cam.pocket", &p).unwrap_err().to_string().contains("from_behind"));
        let mut face = call(json!([20, 6, 10]));
        face["from_behind"] = json!(true);
        assert!(block().execute("cam.pocket", &face).unwrap_err().to_string().contains("from_behind"));
    }

    #[test]
    fn a_program_and_a_sheet_say_how_the_part_is_turned_and_only_then() {
        let mut s = block();
        let side = run(&mut s, "cam.pocket", call(json!([20, 6, 10])));
        let g = side["gcode"].as_str().unwrap();
        assert!(g.contains("(Part turned: Z+ is its Y-, X+ is its X+)"), "{g}");
        let sheet = run(&mut s, "cam.setup_sheet", json!({"operations": [], "frame": side["frame"]}));
        assert!(sheet["text"].as_str().unwrap().contains("Part turned: Z+ is its Y-, X+ is its X+"), "{sheet}");
        let mut top = call(json!([30, 20, 20]));
        top["cut"]["depth"] = json!(1);
        let top = run(&mut s, "cam.facing", top);
        assert!(!top["gcode"].as_str().unwrap().contains("turned"));
        let sheet = run(&mut s, "cam.setup_sheet", json!({"operations": [], "frame": top["frame"]}));
        assert!(!sheet["text"].as_str().unwrap().contains("turned"));
    }

    #[test]
    fn one_job_holds_the_part_one_way() {
        let mut s = block();
        let op = |operation: &str, face: Value, depth: Option<f64>| {
            let mut p = call(face);
            p.as_object_mut().unwrap().remove("path");
            p["operation"] = json!(operation);
            if let Some(d) = depth {
                p["cut"]["depth"] = json!(d);
            }
            p
        };
        let (side, front, top) =
            (op("pocket", json!([20, 6, 10]), None), op("facing", json!([5, 0, 10]), Some(1.0)), op("facing", json!([30, 20, 20]), Some(1.0)));
        let job = run(&mut s, "cam.job", json!({"operations": [front, side]}));
        assert!(job["gcode"].as_str().unwrap().contains("(Part turned: Z+ is its Y-, X+ is its X+)"));
        assert!(job["sheet"].as_str().unwrap().contains("Part turned"));
        assert_eq!(job["frame"]["z"], json!([0.0, -1.0, 0.0]));
        let e = s.execute("cam.job", &json!({"operations": [side, top]})).unwrap_err().to_string();
        assert!(e.contains("operation 2 has the part's Z+ up and operation 1 its Y-"), "{e}");
    }

    #[test]
    fn a_stock_given_by_its_size_is_centred_on_the_part_whichever_way_it_is_turned() {
        let mut s = Session::default();
        run(&mut s, "solid.box", json!({"length": 60, "width": 40, "height": 20, "corner": [100, 50, 7], "body_name": "Part"}));
        // Facing 1 mm off each side takes that whole side and nothing more.
        for (at, size) in [
            ([160.0, 70.0, 17.0], [40.0, 20.0]),
            ([100.0, 70.0, 17.0], [40.0, 20.0]),
            ([130.0, 90.0, 17.0], [60.0, 20.0]),
            ([130.0, 50.0, 17.0], [60.0, 20.0]),
            ([130.0, 70.0, 27.0], [60.0, 40.0]),
            ([130.0, 70.0, 7.0], [60.0, 40.0]),
        ] {
            let mut p = call(json!(at));
            p["cut"]["depth"] = json!(1);
            p["stock"] = json!({"size": size, "thickness": 10});
            let removed = num(&run(&mut s, "cam.facing", p.clone())["simulation"]["removed_mm3"]);
            assert!((removed - size[0] * size[1]).abs() < 1.0, "{at:?}: {removed}");
            p["operation"] = json!("facing");
            for key in ["stock", "path"] {
                p.as_object_mut().unwrap().remove(key);
            }
            let job = run(&mut s, "cam.job", json!({"operations": [p], "stock": {"size": size, "thickness": 10}}));
            assert!((num(&job["simulation"]["removed_mm3"]) - removed).abs() < 1e-6, "{at:?}: {job}");
        }
        let mut both = call(json!([130, 70, 27]));
        both["cut"]["depth"] = json!(1);
        both["stock"] = json!({"size": [60, 40], "min": [0, 0], "max": [60, 40], "thickness": 10});
        assert!(s.execute("cam.facing", &both).unwrap_err().to_string().contains("stock"));
        both["stock"] = json!({"thickness": 10});
        assert!(s.execute("cam.facing", &both).unwrap_err().to_string().contains("stock"));
    }
}
