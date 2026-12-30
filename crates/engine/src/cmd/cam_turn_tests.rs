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
