// SPDX-License-Identifier: MIT OR Apache-2.0
//! `cam.turn` through the command layer.

use serde_json::{Value, json};

use crate::Session;

fn call(s: &mut Session, p: Value) -> Result<Value, String> {
    s.execute("cam.turn", &p).map_err(|e| e.to_string())
}

fn shaft() -> Value {
    json!({"bar": {"diameter": 50.0}, "profile": [[0.0, 20.0], [-20.0, 20.0], [-20.0, 40.0], [-40.0, 40.0]], "tool": {"feed": 0.2, "rpm": 1200}})
}

#[test]
fn a_shaft_is_turned_from_diameters() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    let out = call(&mut s, shaft()).unwrap();
    let gcode = out["gcode"].as_str().unwrap();
    assert!(gcode.contains("G21 G18 G40 G99") && gcode.contains("T0101") && gcode.contains("G97 S1200 M3"), "{gcode}");
    assert!(gcode.contains("X40 Z-40"), "{gcode}");
    let names: Vec<&str> = out["operations"].as_array().unwrap().iter().filter_map(|o| o["name"].as_str()).collect();
    assert_eq!(names, ["face", "rough", "finish"]);
    assert_eq!(out["simulation"]["rapid_in_material"], 0);
    assert!(out["simulation"]["gouge_mm"].as_f64().unwrap() <= 0.01);
    assert!(out["path"].is_null());
}

#[test]
fn parting_takes_its_own_blade_and_the_path_can_be_drawn() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    let mut p = shaft();
    p["operations"] = json!(["part", "finish"]);
    assert!(call(&mut s, p.clone()).unwrap_err().contains("part_tool"));
    p["part_tool"] = json!({"width": 3.0, "feed": 0.05, "rpm": 600, "number": 1});
    assert!(call(&mut s, p.clone()).unwrap_err().contains("own turret station"));
    p["part_tool"] = json!({"width": 3.0, "feed": 0.05, "rpm": 600});
    p["path"] = json!(true);
    let out = call(&mut s, p).unwrap();
    assert!(out["gcode"].as_str().unwrap().contains("T0303"));
    let path = out["path"].as_array().unwrap();
    assert!(path.iter().any(|r| r["operation"] == "part" && r["cutting"] == true));
    assert_eq!(path[0]["operation"], "finish", "they run in the lathe's order");
}

#[test]
fn a_half_section_drawn_in_a_sketch_is_turned() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    s.execute("sketch.create", &json!({"plane": "xy", "name": "Half"})).unwrap();
    let section = [[0, 0], [40, 0], [40, 10], [20, 10], [20, 20], [0, 20]];
    s.execute("sketch.line", &json!({"points": section, "closed": true})).unwrap();
    s.execute("sketch.finish", &json!({})).unwrap();
    let out = call(&mut s, json!({"bar": {"diameter": 45.0}, "sketch": "Half", "tool": {"feed": 0.2, "rpm": 900}})).unwrap();
    assert_eq!(out["profile"], json!([[0.0, 20.0], [-20.0, 20.0], [-20.0, 40.0], [-40.0, 40.0]]));
}

#[test]
fn bad_turning_requests_say_why() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    for (change, says) in [
        (json!({"profile": null}), "one of the two"),
        (json!({"sketch": "none", "profile": null}), "no sketch"),
        (json!({"loop": 1}), "needs a `sketch`"),
        (json!({"operations": ["bore"]}), "not \"bore\""),
        (json!({"operations": []}), "names none"),
        (json!({"bar": {"diameter": 10.0}}), "thinner"),
        (json!({"cutt": {}}), "unknown field"),
    ] {
        let mut p = shaft();
        for (k, v) in change.as_object().unwrap() {
            p[k] = v.clone();
        }
        let e = call(&mut s, p).unwrap_err();
        assert!(e.contains(says), "{change}: {e}");
    }
}

#[test]
fn a_thread_is_cut_after_finishing_with_its_own_tool() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    let mut p = shaft();
    p["thread"] = json!({"diameter": 20.0, "pitch": 2.5, "length": 15.0});
    let out = call(&mut s, p).unwrap();
    let names: Vec<&str> = out["operations"].as_array().unwrap().iter().filter_map(|o| o["name"].as_str()).collect();
    assert_eq!(names, ["face", "rough", "finish", "thread"]);
    let gcode = out["gcode"].as_str().unwrap();
    let (before, after) = gcode.split_once("T0404").unwrap();
    assert!(!before.contains("G32") && after.contains("G97 S600 M3"), "{gcode}");
    assert!(after.contains("Z-15 F2.5") && after.contains("G32 X"), "{gcode}");
    assert!((out["thread"]["depth_mm"].as_f64().unwrap() - 1.5336).abs() < 1e-3);
    assert!((out["thread"]["minor_diameter"].as_f64().unwrap() - 16.933).abs() < 1e-3);
    assert_eq!(out["thread"]["passes"], 21);
    // The simulation does not model the thread, so its groove is not read as a cut into the part.
    assert!(out["simulation"]["gouge_mm"].as_f64().unwrap() <= 0.01);
}

#[test]
fn a_thread_needs_its_numbers_and_its_own_station() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    let mut p = shaft();
    p["operations"] = json!(["thread"]);
    assert!(call(&mut s, p).unwrap_err().contains("`thread`"));
    let mut p = shaft();
    p["thread_tool"] = json!({"rpm": 300});
    assert!(call(&mut s, p).unwrap_err().contains("thread_tool"));
    let mut p = shaft();
    p["thread"] = json!({"diameter": 20.0, "pitch": 2.5, "length": 15.0});
    p["thread_tool"] = json!({"rpm": 300, "number": 1});
    assert!(call(&mut s, p.clone()).unwrap_err().contains("own turret station"));
    p["thread_tool"] = json!({"rpm": 300, "number": 5});
    assert!(call(&mut s, p.clone()).unwrap()["gcode"].as_str().unwrap().contains("T0505"));
    p["thread"]["diameter"] = json!(16.0);
    assert!(call(&mut s, p).unwrap_err().contains("profile"));
}

fn sleeve() -> Value {
    json!({"bar": {"diameter": 50.0}, "profile": [[0.0, 40.0], [-40.0, 40.0]], "tool": {"feed": 0.2, "rpm": 1200},
        "bore": {"drilled": 16.0, "profile": [[0.0, 24.0], [-25.0, 24.0]]}, "bore_tool": {"min_diameter": 12.0, "nose": 0.4}})
}

#[test]
fn a_bore_is_turned_with_its_own_tool_from_the_drilled_hole() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    let out = call(&mut s, sleeve()).unwrap();
    let names: Vec<&str> = out["operations"].as_array().unwrap().iter().filter_map(|o| o["name"].as_str()).collect();
    assert_eq!(names, ["face", "rough", "bore_rough", "finish", "bore_finish"]);
    let gcode = out["gcode"].as_str().unwrap();
    assert!(gcode.contains("T0505") && gcode.contains("X24 Z-"), "{gcode}");
    assert_eq!(out["bore"], json!({"profile": [[0.0, 24.0], [-25.0, 24.0]], "drilled": 16.0}));
    assert_eq!(out["simulation"]["rapid_in_material"], 0);
    assert!(out["simulation"]["gouge_mm"].as_f64().unwrap() <= 0.01);
    // The face and the 24 mm bore from a 16 mm hole, and the 40 mm skin from the 50 mm bar.
    let by_hand = std::f64::consts::PI * ((625.0 - 64.0) * 1.0 + 80.0 * 25.0 + 225.0 * 40.0);
    let removed = out["simulation"]["removed_mm3"].as_f64().unwrap();
    assert!((removed - by_hand).abs() <= by_hand * 0.01, "{removed} for {by_hand}");
}

#[test]
fn what_a_bore_needs_is_asked_for_by_name() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    let mut p = sleeve();
    p.as_object_mut().unwrap().remove("bore_tool");
    assert!(call(&mut s, p).unwrap_err().contains("bore_tool"));
    let mut p = shaft();
    p["operations"] = json!(["bore_finish"]);
    assert!(call(&mut s, p).unwrap_err().contains("`bore`"));
    let mut p = sleeve();
    p["bore_tool"]["number"] = json!(1);
    assert!(call(&mut s, p).unwrap_err().contains("own turret station"));
    let mut p = sleeve();
    p["operations"] = json!(["finish"]);
    assert!(call(&mut s, p).unwrap_err().contains("bore"));
    let mut p = sleeve();
    p["bore"].as_object_mut().unwrap().remove("profile");
    assert!(call(&mut s, p).unwrap_err().contains("profile"));
}

#[test]
fn a_hollow_half_section_gives_the_outside_and_the_bore() {
    let mut s = Session::new(torno_doc::Document::new("Untitled"));
    s.execute("sketch.create", &json!({"plane": "xy", "name": "Half"})).unwrap();
    let section = [[0, 8], [15, 8], [15, 12], [40, 12], [40, 20], [0, 20]];
    s.execute("sketch.line", &json!({"points": section, "closed": true})).unwrap();
    s.execute("sketch.finish", &json!({})).unwrap();
    let mut p = sleeve();
    p.as_object_mut().unwrap().remove("profile");
    p["sketch"] = json!("Half");
    p["bore"].as_object_mut().unwrap().remove("profile");
    let out = call(&mut s, p).unwrap();
    assert_eq!(out["profile"], json!([[0.0, 40.0], [-40.0, 40.0]]));
    assert_eq!(out["bore"]["profile"], json!([[0.0, 24.0], [-25.0, 24.0], [-25.0, 16.0]]));
}
