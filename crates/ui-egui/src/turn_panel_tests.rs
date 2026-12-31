// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Turning window, driven as a user drives it.

use serde_json::json;

use super::*;
use crate::scenario::Harness;

/// Steps frames until the answer on show is that of what is typed.
fn settle(h: &mut Harness) {
    for _ in 0..600 {
        h.step(&json!({"frames": 1})).unwrap();
        if h.app.turn_panel.as_ref().is_some_and(|p| p.current(&h.app)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the turning window never answered");
}

fn opened() -> Harness {
    let mut h = Harness::new();
    h.app.home.open = false;
    crate::workspace::enter(&mut h.app, "manufacture").unwrap();
    h.step(&json!({"start": "cam.turn"})).unwrap();
    settle(&mut h);
    h
}

fn shown(h: &Harness) -> &Result<Value, String> {
    &h.app.turn_panel.as_ref().unwrap().result.as_ref().unwrap().1.0
}

#[test]
fn the_button_opens_the_window_with_a_program_for_the_sample_shaft() {
    let h = opened();
    let v = shown(&h).as_ref().unwrap();
    assert!(v["gcode"].as_str().unwrap().contains("X40 Z-40"));
    assert_eq!(v["simulation"]["rapid_in_material"], 0);
}

#[test]
fn a_bad_field_says_what_is_wrong_and_a_good_one_brings_the_program_back() {
    let mut h = opened();
    h.app.turn_panel.as_mut().unwrap().fields.profile = "0,20; -10".into();
    settle(&mut h);
    assert!(shown(&h).as_ref().unwrap_err().contains("-10"));
    h.app.turn_panel.as_mut().unwrap().fields.profile = "0,20; -10,20".into();
    settle(&mut h);
    assert!(shown(&h).is_ok());
    h.app.turn_panel.as_mut().unwrap().fields.diameter = "10".into();
    settle(&mut h);
    assert!(shown(&h).as_ref().unwrap_err().contains("thinner"));
}

#[test]
fn a_parted_part_uses_a_third_tool_and_the_design_is_untouched() {
    let mut h = opened();
    let revision = h.app.session.revision;
    h.app.turn_panel.as_mut().unwrap().fields.part = true;
    settle(&mut h);
    assert!(shown(&h).as_ref().unwrap()["gcode"].as_str().unwrap().contains("T0303"));
    assert_eq!(h.app.session.revision, revision);
}

#[test]
fn a_thread_adds_its_tool_and_a_wrong_one_says_why() {
    let mut h = opened();
    h.app.turn_panel.as_mut().unwrap().fields.thread = true;
    settle(&mut h);
    let v = shown(&h).as_ref().unwrap();
    assert!(v["gcode"].as_str().unwrap().contains("T0404") && v["gcode"].as_str().unwrap().contains("G32 X"));
    assert_eq!(v["thread"]["passes"], 21);
    h.app.turn_panel.as_mut().unwrap().fields.thread_diameter = "30".into();
    settle(&mut h);
    assert!(shown(&h).as_ref().unwrap_err().contains("profile"));
}

#[test]
fn a_bore_adds_the_boring_bar_and_a_wrong_one_says_why() {
    let mut h = opened();
    h.app.turn_panel.as_mut().unwrap().fields.bore = true;
    settle(&mut h);
    let v = shown(&h).as_ref().unwrap();
    assert!(v["gcode"].as_str().unwrap().contains("T0505"));
    assert_eq!(v["bore"]["profile"], json!([[0.0, 14.0], [-15.0, 14.0]]));
    assert_eq!(v["simulation"]["rapid_in_material"], 0);
    h.app.turn_panel.as_mut().unwrap().fields.bore_diameter = "20".into();
    settle(&mut h);
    assert!(shown(&h).as_ref().unwrap_err().contains("breaks"));
}

#[test]
fn a_sketch_of_the_half_section_can_be_chosen() {
    let mut h = opened();
    h.app.session.execute("sketch.create", &json!({"plane": "xy", "name": "Half"})).unwrap();
    let section = [[0, 0], [30, 0], [30, 12], [0, 12]];
    h.app.session.execute("sketch.line", &json!({"points": section, "closed": true})).unwrap();
    h.app.session.execute("sketch.finish", &json!({})).unwrap();
    let id = torno_engine::cmd::cam_sketch::sketches(&h.app.session)[0].0;
    h.app.turn_panel.as_mut().unwrap().fields.sketch = Some(id);
    settle(&mut h);
    assert_eq!(shown(&h).as_ref().unwrap()["profile"], json!([[0.0, 24.0], [-30.0, 24.0]]));
}

#[test]
fn evidence_screenshots_of_turning() {
    let Ok(dir) = std::env::var("TORNO_TURN_EVIDENCE") else { return };
    let previous = torno_theme::is_dark();
    for dark in [false, true] {
        torno_theme::set_dark(dark);
        let mut h = Harness::new();
        h.app.home.open = false;
        h.app.ui.dark = dark;
        h.app.preferences.theme = if dark { "dark" } else { "light" }.into();
        h.app.preferences.language = "es".into();
        crate::workspace::enter(&mut h.app, "manufacture").unwrap();
        h.step(&json!({"start": "cam.turn"})).unwrap();
        h.app.turn_panel.as_mut().unwrap().fields.profile = "0,16; -2,20; -18,20; -18,30; -30,30; -30,24; -36,24; -36,30; -44,42; -60,42".into();
        h.app.turn_panel.as_mut().unwrap().fields.thread = true;
        h.app.turn_panel.as_mut().unwrap().fields.thread_length = "14".into();
        h.app.turn_panel.as_mut().unwrap().fields.bore = true;
        settle(&mut h);
        h.ctx = egui::Context::default();
        crate::fonts::setup_bundled_fonts(&h.ctx);
        h.ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        let mut textures = std::collections::HashMap::new();
        let size = egui::vec2(1500., 1000.);
        for frame in 0..10 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(f64::from(frame) / 5.),
                ..Default::default()
            };
            let mut output = h.ctx.run_ui(input, |ui| {
                h.app.logic(ui.ctx());
                h.app.ui(ui);
            });
            crate::ui_kit::test_textures_update(&mut textures, &output.textures_delta);
            output.textures_delta.clear();
            if frame == 9 {
                let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                let image = crate::ui_kit::test_raster(&h.ctx, output.shapes, output.pixels_per_point, bounds, &textures);
                std::fs::create_dir_all(&dir).unwrap();
                let theme = if dark { "dark" } else { "light" };
                image.save(std::path::Path::new(&dir).join(format!("turning-{theme}.png"))).unwrap();
            }
        }
    }
    torno_theme::set_dark(previous);
}
