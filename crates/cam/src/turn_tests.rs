// SPDX-License-Identifier: MIT OR Apache-2.0
//! Turning, checked against shapes whose sizes and volumes are known by hand.

use std::f64::consts::PI;

use crate::{
    Bar, Bore, CamError, Move, Thread, TurnCut, TurnStep, TurnTool, Turning, bore_simulation, hollow_simulation, post_turn, turn_bore_finish,
    turn_bore_outline, turn_bore_rough, turn_face, turn_finish, turn_outline, turn_part, turn_rough, turn_simulation, turn_thread,
};

/// A shaft of 20 mm for 20 mm, then 40 mm to 40 mm back; `[z, radius]`.
const STEPPED: [[f64; 2]; 4] = [[0.0, 10.0], [-20.0, 10.0], [-20.0, 20.0], [-40.0, 20.0]];
const BAR: Bar = Bar { diameter: 50.0, face: 1.0 };

fn tool(nose: f64) -> TurnTool {
    TurnTool { nose, feed: 0.2, rpm: 1000.0, number: 1 }
}

fn cut() -> TurnCut {
    TurnCut { depth: 2.0, allowance: 0.3, clearance: 2.0 }
}

/// The tool tip's positions of the cutting moves, as `[z, radius]`.
fn cuts(t: &Turning) -> Vec<[f64; 2]> {
    t.path.moves.iter().filter(|m| matches!(m, Move::Feed(..))).map(|m| [m.end()[2], m.end()[0]]).collect()
}

fn near(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

#[test]
fn a_sharp_tool_finishes_along_the_profile_itself() {
    let path = turn_finish(&tool(0.0), &cut(), &BAR, &STEPPED).unwrap();
    let cuts = cuts(&path);
    // Straight runs are one move, so a corner of the drawing is a point of one of the lines.
    let on = |want: [f64; 2]| {
        cuts.windows(2).any(|w| {
            let (d, e) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [want[0] - w[0][0], want[1] - w[0][1]]);
            let t = ((d[0] * e[0] + d[1] * e[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
            (e[0] - t * d[0]).hypot(e[1] - t * d[1]) <= 1e-3
        })
    };
    for want in [[0.0, 10.0], [-20.0, 10.0], [-20.0, 20.0], [-40.0, 20.0]] {
        assert!(on(want), "{want:?} missing from {cuts:?}");
    }
    // Nothing cuts inside the part.
    assert!(cuts.iter().all(|p| p[1] >= if p[0] < -20.0 - 1e-3 { 20.0 } else { 10.0 } - 1e-3), "{cuts:?}");
    assert_eq!(path.left_mm3, 0.0);
}

#[test]
fn face_rough_and_finish_take_off_what_the_drawing_says_and_no_more() {
    for nose in [0.0, 0.8] {
        let t = tool(nose);
        let paths =
            [turn_face(&t, &cut(), &BAR).unwrap(), turn_rough(&t, &cut(), &BAR, &STEPPED).unwrap(), turn_finish(&t, &cut(), &BAR, &STEPPED).unwrap()];
        let moves: Vec<_> = paths.iter().map(|p| (&p.path, nose)).collect();
        let report = turn_simulation(&BAR, &STEPPED, &moves).unwrap();
        // The face, then the two rings down to 20 and 40 mm.
        let by_hand = PI * 625.0 * 1.0 + PI * (625.0 - 100.0) * 20.0 + PI * (625.0 - 400.0) * 20.0;
        assert!(near(report.removed_mm3, by_hand, by_hand * 0.002), "removed {} for {by_hand}, nose {nose}", report.removed_mm3);
        assert!(report.gouge <= 0.01, "gouge {} with nose {nose}", report.gouge);
        assert_eq!(report.rapids_in_material, 0, "nose {nose}");
        // What is left stands only in the inside corner the nose cannot reach.
        assert!(report.residual <= nose + 0.06, "left {} with nose {nose}", report.residual);
    }
}

#[test]
fn roughing_leaves_the_allowance_everywhere_and_never_more_than_one_bite_per_pass() {
    let t = tool(0.8);
    let face = turn_face(&t, &cut(), &BAR).unwrap();
    let rough = turn_rough(&t, &cut(), &BAR, &STEPPED).unwrap();
    let paths = [(&face.path, t.nose), (&rough.path, t.nose)];
    let report = turn_simulation(&BAR, &STEPPED, &paths).unwrap();
    assert!(report.gouge == 0.0, "{}", report.gouge);
    assert_eq!(report.rapids_in_material, 0);
    // The part grown by the 0.3 mm allowance, along the radius and along the walls: never cut
    // into, and nothing left above it but what the nose cannot reach.
    // An offset goes round an outside corner.
    let mut grown = vec![[0.0, 10.3], [-19.7, 10.3]];
    grown.extend((0..=16).map(|i| {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_2 / 16.0;
        [-20.0 + 0.3 * a.cos(), 20.0 + 0.3 * a.sin()]
    }));
    grown.push([-40.0, 20.3]);
    let report = turn_simulation(&BAR, &grown, &paths).unwrap();
    assert!(report.gouge <= 0.01, "{}", report.gouge);
    assert!(report.residual <= 0.8 + 0.06, "{}", report.residual);
    // Passes along the bar: from 25 mm radius down to 10.3 in bites of at most 2.
    let mut radii: Vec<f64> = rough
        .path
        .moves
        .windows(2)
        .filter(|w| matches!(w[1], Move::Feed(..)) && w[0].end()[0] == w[1].end()[0] && w[1].end()[2] < w[0].end()[2] - 5.0)
        .map(|w| w[1].end()[0])
        .collect();
    radii.sort_by(|a, b| b.total_cmp(a));
    radii.dedup_by(|a, b| near(*a, *b, 1e-6));
    assert!(near(*radii.last().unwrap(), 10.3, 1e-6), "{radii:?}");
    let mut from = 25.0;
    for r in radii {
        assert!(from - r <= 2.0 + 1e-6, "a bite from {from} to {r}");
        from = r;
    }
}

#[test]
fn a_groove_is_left_and_said_how_much() {
    // 30 mm, a groove to 20 mm from z -10 to -15, then 30 mm again.
    let grooved = [[0.0, 15.0], [-10.0, 15.0], [-10.0, 10.0], [-15.0, 10.0], [-15.0, 15.0], [-30.0, 15.0]];
    let t = tool(0.0);
    let finish = turn_finish(&t, &cut(), &BAR, &grooved).unwrap();
    let by_hand = PI * (225.0 - 100.0) * 5.0;
    assert!(near(finish.left_mm3, by_hand, 1e-6), "{} for {by_hand}", finish.left_mm3);
    let rough = turn_rough(&t, &cut(), &BAR, &grooved).unwrap();
    let face = turn_face(&t, &cut(), &BAR).unwrap();
    let report = turn_simulation(&BAR, &grooved, &[(&face.path, 0.0), (&rough.path, 0.0), (&finish.path, 0.0)]).unwrap();
    assert!(report.gouge <= 0.01, "{}", report.gouge);
    assert!(near(report.residual, 5.0, 0.01), "{}", report.residual);
}

#[test]
fn facing_takes_the_end_down_to_zero_past_the_centre() {
    let t = tool(0.8);
    let face = turn_face(&t, &TurnCut { depth: 0.4, ..cut() }, &BAR).unwrap();
    let across: Vec<[f64; 2]> = cuts(&face).into_iter().filter(|p| near(p[1], -0.8, 1e-9)).collect();
    let depths: Vec<f64> = across.iter().map(|p| p[0]).collect();
    assert_eq!(depths.len(), 3, "{depths:?}");
    assert!(near(depths[2], 0.0, 1e-9) && near(depths[0], 1.0 - 1.0 / 3.0, 1e-9), "{depths:?}");
    assert!(turn_face(&t, &cut(), &Bar { face: 0.0, ..BAR }).unwrap().path.moves.len() >= 3, "a face with nothing to take still trues the end");
}

#[test]
fn parting_off_goes_down_at_the_back_face() {
    let part = turn_part(&tool(0.0), &cut(), &BAR, &STEPPED, 3.0).unwrap();
    assert!(cuts(&part).iter().any(|p| near(p[0], -43.0, 1e-9) && p[1] <= 0.0), "{:?}", cuts(&part));
    let report = turn_simulation(&BAR, &STEPPED, &[(&part.path, 0.0)]).unwrap();
    assert_eq!(report.rapids_in_material, 0);
}

#[test]
fn the_program_is_written_in_diameters_with_feed_per_turn() {
    let t = TurnTool { nose: 0.0, feed: 0.15, rpm: 800.0, number: 3 };
    let finish = turn_finish(&t, &cut(), &BAR, &STEPPED).unwrap();
    let code = post_turn("Shaft (1)", &[TurnStep { tool: &t, path: &finish.path, threading: false }]).unwrap();
    for line in ["G21 G18 G40 G99", "T0303", "G97 S800 M3", "M5", "M30"] {
        assert!(code.lines().any(|l| l.starts_with(line)), "no {line} in\n{code}");
    }
    assert!(code.contains("(Shaft 1)"), "{code}");
    assert!(code.contains("X40 Z-40"), "the 40 mm diameter is written as X40:\n{code}");
    assert!(code.contains("F0.15"), "{code}");
    assert!(!code.contains("Y"), "a lathe has no Y:\n{code}");
}

#[test]
fn hostile_turning_requests_are_refused_with_a_reason() {
    let t = tool(0.8);
    let bad = |r: Result<Turning, CamError>| r.unwrap_err().to_string();
    assert!(bad(turn_finish(&t, &cut(), &BAR, &[[0.0, 10.0]])).contains("two points"));
    assert!(bad(turn_finish(&t, &cut(), &BAR, &[[0.0, 10.0], [5.0, 10.0]])).contains("toward the chuck"));
    assert!(bad(turn_finish(&t, &cut(), &BAR, &[[-5.0, 10.0], [-10.0, 10.0]])).contains("front face"));
    assert!(bad(turn_finish(&t, &cut(), &BAR, &[[0.0, f64::NAN], [-5.0, 10.0]])).contains("number"));
    assert!(bad(turn_finish(&t, &cut(), &BAR, &[[0.0, 30.0], [-5.0, 30.0]])).contains("bar"));
    assert!(bad(turn_finish(&TurnTool { feed: 0.0, ..t }, &cut(), &BAR, &STEPPED)).contains("feed"));
    assert!(bad(turn_finish(&TurnTool { number: 100, ..t }, &cut(), &BAR, &STEPPED)).contains("1 to 99"));
    assert!(bad(turn_rough(&t, &TurnCut { depth: 0.001, ..cut() }, &BAR, &STEPPED)).contains("passes"));
    assert!(bad(turn_rough(&t, &TurnCut { allowance: -1.0, ..cut() }, &BAR, &STEPPED)).contains("allowance"));
    assert!(bad(turn_part(&t, &cut(), &BAR, &STEPPED, 0.0)).contains("width"));
}

#[test]
fn a_long_taper_and_a_curve_stay_on_the_drawing() {
    // A taper, then a quarter round of 10 mm up to 30 mm, on a part 400 mm long.
    let mut profile = vec![[0.0, 10.0], [-300.0, 20.0]];
    profile.extend((1..=32).map(|i| {
        let a = f64::from(i) * PI / 64.0;
        [-300.0 - 10.0 * a.sin(), 30.0 - 10.0 * a.cos()]
    }));
    profile.push([-400.0, 30.0]);
    let bar = Bar { diameter: 70.0, face: 0.0 };
    let t = tool(0.4);
    let finish = turn_finish(&t, &cut(), &bar, &profile).unwrap();
    // Straight stretches are single moves.
    assert!(finish.path.moves.len() < 600, "{} moves", finish.path.moves.len());
    let rough = turn_rough(&t, &cut(), &bar, &profile).unwrap();
    let report = turn_simulation(&bar, &profile, &[(&rough.path, t.nose), (&finish.path, t.nose)]).unwrap();
    assert!(report.gouge <= 0.01, "{}", report.gouge);
    assert!(report.residual <= 0.1, "{}", report.residual);
    assert_eq!(report.rapids_in_material, 0);
}

#[test]
fn a_drawn_half_section_gives_its_outer_profile() {
    // Drawn from x 100 to 140 above the axis, with a 5 mm bore that does not count.
    let ring = [[100.0, 5.0], [140.0, 5.0], [140.0, 10.0], [120.0, 10.0], [120.0, 20.0], [100.0, 20.0]];
    assert_eq!(turn_outline(&ring).unwrap(), vec![[0.0, 10.0], [-20.0, 10.0], [-20.0, 20.0], [-40.0, 20.0]]);
    // The same drawn the other way round.
    let mut back = ring;
    back.reverse();
    assert_eq!(turn_outline(&back).unwrap(), turn_outline(&ring).unwrap());
    assert!(turn_outline(&[[0.0, -1.0], [10.0, 5.0], [0.0, 5.0]]).unwrap_err().to_string().contains("above the axis"));
    assert!(turn_outline(&[[0.0, 1.0], [0.0, 5.0]]).is_err());
    assert!(turn_outline(&[]).is_err());
}

/// M20 x 2.5 on the 20 mm end of the stepped shaft.
const M20: Thread = Thread { diameter: 20.0, pitch: 2.5, from: 0.0, to: -15.0, passes: None };
/// The depth of an external ISO metric thread is 17/24 of the triangle of 60 degrees.
const DEPTH: f64 = 2.5 * 0.866_025_403_784_438_6 * 17.0 / 24.0;

#[test]
fn a_thread_is_cut_in_passes_of_equal_area_down_to_the_iso_depth() {
    let thread = Thread { passes: Some(8), ..M20 };
    let t = turn_thread(&tool(0.0), &cut(), &BAR, &STEPPED, &thread).unwrap();
    let passes = cuts(&t);
    // Eight passes and one more at full depth to take the spring out.
    assert_eq!(passes.len(), 9, "{passes:?}");
    for (i, p) in passes.iter().enumerate() {
        let depth = DEPTH * ((i + 1).min(8) as f64 / 8.0).sqrt();
        assert!(near(p[1], 10.0 - depth, 1e-9) && near(p[0], -15.0, 1e-9), "pass {i}: {p:?}");
    }
    // Every threading move starts at least two pitches ahead of the thread, so the spindle and
    // the axis are in step when it reaches the part.
    for (m, before) in t.path.moves.iter().skip(1).zip(&t.path.moves) {
        if let Move::Feed(to, f) = m {
            assert!(before.end()[2] >= 5.0 - 1e-9 && near(before.end()[0], to[0], 1e-9), "{before:?}");
            assert!(near(*f, 2500.0, 1e-9), "one pitch a turn at 1000 rev/min");
        }
    }
}

#[test]
fn the_passes_left_to_the_tool_start_at_no_more_than_a_third_of_a_millimetre() {
    let passes = cuts(&turn_thread(&tool(0.0), &cut(), &BAR, &STEPPED, &M20).unwrap());
    assert!(10.0 - passes[0][1] <= 0.35 && passes.len() > 8, "{passes:?}");
    assert!(near(passes.last().unwrap()[1], 10.0 - DEPTH, 1e-9));
}

#[test]
fn the_program_cuts_a_thread_with_g32_and_the_pitch_a_turn() {
    let t = tool(0.0);
    let finish = turn_finish(&t, &cut(), &BAR, &STEPPED).unwrap();
    let thread_tool = TurnTool { rpm: 400.0, number: 4, ..t };
    let thread = turn_thread(&thread_tool, &cut(), &BAR, &STEPPED, &M20).unwrap();
    let code = post_turn(
        "Shaft",
        &[TurnStep { tool: &t, path: &finish.path, threading: false }, TurnStep { tool: &thread_tool, path: &thread.path, threading: true }],
    )
    .unwrap();
    let (before, after) = code.split_once("T0404").unwrap();
    assert!(!before.contains("G32"));
    assert!(after.contains("G97 S400 M3") && after.contains("Z-15 F2.5"), "{after}");
    assert!(after.lines().any(|l| l.starts_with("G32 ")) && !after.lines().any(|l| l.starts_with("G1 ")), "{after}");
}

#[test]
fn a_thread_that_cannot_be_cut_is_refused_with_the_reason() {
    let t = tool(0.0);
    let refuse = |thread: Thread, profile: &[[f64; 2]]| turn_thread(&t, &cut(), &BAR, profile, &thread).unwrap_err().to_string();
    assert!(refuse(Thread { pitch: 0.0, ..M20 }, &STEPPED).contains("pitch"));
    assert!(refuse(Thread { pitch: f64::NAN, ..M20 }, &STEPPED).contains("pitch"));
    assert!(refuse(Thread { diameter: 2.0, ..M20 }, &STEPPED).contains("diameter"));
    assert!(refuse(Thread { to: 0.0, ..M20 }, &STEPPED).contains("length"));
    assert!(refuse(Thread { to: -45.0, ..M20 }, &STEPPED).contains("length"));
    assert!(refuse(Thread { passes: Some(0), ..M20 }, &STEPPED).contains("passes"));
    assert!(refuse(Thread { passes: Some(1000), ..M20 }, &STEPPED).contains("passes"));
    // The blank under the thread must be turned to the thread's diameter.
    assert!(refuse(Thread { diameter: 16.0, ..M20 }, &STEPPED).contains("profile"));
    assert!(refuse(Thread { diameter: 30.0, ..M20 }, &STEPPED).contains("profile"));
    // Right up to the shoulder the tool's flank would hit it.
    assert!(refuse(Thread { to: -19.5, ..M20 }, &STEPPED).contains("shoulder"));
    // A thread that starts behind a wider front would cut that front too.
    let neck = [[0.0, 15.0], [-5.0, 15.0], [-5.0, 10.0], [-30.0, 10.0]];
    assert!(refuse(Thread { from: -8.0, to: -20.0, ..M20 }, &neck).contains("front"));
}

/// A 40 mm long part of 40 mm diameter, and a 24 mm bore 25 mm deep from a 16 mm drilled hole.
const SLEEVE: [[f64; 2]; 2] = [[0.0, 20.0], [-40.0, 20.0]];
const BLIND: Bore<'static> = Bore { drilled: 16.0, room: 12.0, profile: &[[0.0, 12.0], [-25.0, 12.0]] };

fn tips(t: &Turning) -> Vec<[f64; 2]> {
    t.path.moves.iter().map(|m| [m.end()[2], m.end()[0]]).collect()
}

#[test]
fn a_blind_bore_takes_off_the_ring_and_stays_off_its_wall_and_bottom() {
    for nose in [0.0, 0.8] {
        let t = tool(nose);
        let rough = turn_bore_rough(&t, &cut(), &BAR, &SLEEVE, &BLIND).unwrap();
        let finish = turn_bore_finish(&t, &cut(), &BAR, &SLEEVE, &BLIND).unwrap();
        for path in [&rough, &finish] {
            assert!(tips(path).iter().all(|p| p[1] <= 12.0 + 1e-6 && p[0] >= -25.0 - 1e-6), "nose {nose}: {:?}", tips(path));
            // It leaves along the axis from inside the hole, in front of the face.
            let last = path.path.moves.last().unwrap();
            assert!(matches!(last, Move::Rapid(_)) && last.end()[0] < 8.0 && last.end()[2] > 1.0, "{last:?}");
        }
        let report = bore_simulation(&BAR, &SLEEVE, &BLIND, &[(&rough.path, nose), (&finish.path, nose)]).unwrap();
        let by_hand = PI * (144.0 - 64.0) * 25.0;
        // The face stock is facing's to count.
        assert!(near(report.removed_mm3, by_hand, by_hand * 0.01), "removed {} for {by_hand}, nose {nose}", report.removed_mm3);
        assert!(report.gouge <= 0.01, "gouge {} with nose {nose}", report.gouge);
        assert_eq!(report.rapids_in_material, 0, "nose {nose}");
        assert!(report.residual <= nose + 0.06, "left {} with nose {nose}", report.residual);
        assert_eq!(finish.left_mm3, 0.0);
    }
}

#[test]
fn boring_roughs_outward_by_at_most_the_depth_and_leaves_the_allowance() {
    let t = tool(0.8);
    let rough = turn_bore_rough(&t, &cut(), &BAR, &SLEEVE, &BLIND).unwrap();
    // From 8 to 11.7 in two passes of 1.85.
    // The long cuts along the axis.
    let mut radii: Vec<f64> = rough
        .path
        .moves
        .windows(2)
        .filter(|w| matches!(w[1], Move::Feed(..)) && near(w[0].end()[0], w[1].end()[0], 1e-9) && w[0].end()[2] - w[1].end()[2] > 20.0)
        .map(|w| w[1].end()[0])
        .collect();
    radii.sort_by(f64::total_cmp);
    radii.dedup_by(|a, b| near(*a, *b, 1e-6));
    assert_eq!(radii.len(), 2, "{radii:?}");
    assert!(near(radii[0], 9.85, 1e-6) && near(radii[1], 11.7, 1e-6), "{radii:?}");
    let report = bore_simulation(&BAR, &SLEEVE, &BLIND, &[(&rough.path, 0.8)]).unwrap();
    assert!(report.residual >= 0.29 && report.gouge <= 0.01 && report.rapids_in_material == 0, "{report:?}");
}

#[test]
fn a_through_bore_goes_out_behind_the_part() {
    let through = Bore { profile: &[[0.0, 12.0], [-40.0, 12.0]], ..BLIND };
    let finish = turn_bore_finish(&tool(0.8), &cut(), &BAR, &SLEEVE, &through).unwrap();
    assert!(tips(&finish).iter().any(|p| near(p[0], -40.8, 1e-6) && near(p[1], 12.0, 1e-6)), "{:?}", tips(&finish));
}

#[test]
fn a_stepped_bore_is_followed_and_an_inside_groove_is_left_and_said() {
    let stepped = Bore { profile: &[[0.0, 15.0], [-10.0, 15.0], [-10.0, 12.0], [-30.0, 12.0]], ..BLIND };
    let t = tool(0.8);
    let rough = turn_bore_rough(&t, &cut(), &BAR, &SLEEVE, &stepped).unwrap();
    let finish = turn_bore_finish(&t, &cut(), &BAR, &SLEEVE, &stepped).unwrap();
    let report = bore_simulation(&BAR, &SLEEVE, &stepped, &[(&rough.path, 0.8), (&finish.path, 0.8)]).unwrap();
    assert!(report.gouge <= 0.01 && report.residual <= 0.86 && report.rapids_in_material == 0, "{report:?}");
    // A groove 1 mm deep on the radius from 10 to 15 mm in cannot be reached from the front.
    let grooved = Bore { profile: &[[0.0, 12.0], [-10.0, 12.0], [-10.0, 13.0], [-15.0, 13.0], [-15.0, 12.0], [-30.0, 12.0]], ..BLIND };
    let finish = turn_bore_finish(&t, &cut(), &BAR, &SLEEVE, &grooved).unwrap();
    assert!(near(finish.left_mm3, PI * (169.0 - 144.0) * 5.0, 1.0), "{}", finish.left_mm3);
    assert!(tips(&finish).iter().all(|p| p[1] <= 12.0 + 1e-6));
}

#[test]
fn the_bore_is_written_in_diameters_inside_the_hole() {
    let t = TurnTool { number: 5, ..tool(0.8) };
    let finish = turn_bore_finish(&t, &cut(), &BAR, &SLEEVE, &BLIND).unwrap();
    let code = post_turn("sleeve", &[TurnStep { tool: &t, path: &finish.path, threading: false }]).unwrap();
    assert!(code.contains("T0505") && code.contains("G1 X24") && !code.contains("X-"), "{code}");
}

#[test]
fn a_bore_that_cannot_be_cut_is_refused_with_the_reason() {
    let why = |bore: Bore| turn_bore_finish(&tool(0.8), &cut(), &BAR, &SLEEVE, &bore).unwrap_err().to_string();
    assert!(why(Bore { room: 15.5, ..BLIND }).contains("boring bar"));
    assert!(why(Bore { drilled: f64::NAN, ..BLIND }).contains("drilled"));
    assert!(why(Bore { drilled: 26.0, ..BLIND }).contains("drilled hole is wider"));
    assert!(why(Bore { profile: &[[0.0, 20.0], [-25.0, 20.0]], ..BLIND }).contains("breaks"));
    assert!(why(Bore { profile: &[[0.0, 12.0], [-45.0, 12.0]], ..BLIND }).contains("longer than the part"));
    assert!(why(Bore { profile: &[[0.0, 12.0]], ..BLIND }).contains("two points"));
    assert!(why(Bore { profile: &[[0.0, f64::INFINITY], [-5.0, 12.0]], ..BLIND }).contains("number"));
    assert!(matches!(turn_bore_rough(&tool(0.8), &TurnCut { depth: 1e-9, ..cut() }, &BAR, &SLEEVE, &BLIND), Err(CamError::TooLarge(_))));
}

#[test]
fn the_bore_of_a_drawn_section_is_its_lower_side_down_to_the_drilled_hole() {
    // A sleeve from x 0 to 40: bore of radius 12 for 25 mm, solid behind it.
    let ring = [[15.0, 12.0], [40.0, 12.0], [40.0, 20.0], [0.0, 20.0], [0.0, 0.0], [15.0, 0.0]];
    assert_eq!(turn_bore_outline(&ring, 8.0).unwrap(), vec![[0.0, 12.0], [-25.0, 12.0], [-25.0, 8.0]]);
    let through = [[0.0, 12.0], [40.0, 12.0], [40.0, 20.0], [0.0, 20.0]];
    assert_eq!(turn_bore_outline(&through, 8.0).unwrap(), vec![[0.0, 12.0], [-40.0, 12.0]]);
    assert!(turn_bore_outline(&through, 13.0).unwrap_err().to_string().contains("no bore"));
}

#[test]
fn the_bore_simulation_sees_a_tool_that_goes_too_far() {
    let deeper = Bore { profile: &[[0.0, 13.0], [-30.0, 13.0]], ..BLIND };
    let finish = turn_bore_finish(&tool(0.8), &cut(), &BAR, &SLEEVE, &deeper).unwrap();
    let report = bore_simulation(&BAR, &SLEEVE, &BLIND, &[(&finish.path, 0.8)]).unwrap();
    // 1 mm into the wall, and 5 mm below the bottom where only the drilled hole may be.
    assert!(near(report.gouge, 5.0, 0.05), "{report:?}");
}

#[test]
fn a_hollow_part_counts_each_bit_of_stock_once() {
    let t = tool(0.8);
    let outside =
        [turn_face(&t, &cut(), &BAR).unwrap(), turn_rough(&t, &cut(), &BAR, &SLEEVE).unwrap(), turn_finish(&t, &cut(), &BAR, &SLEEVE).unwrap()];
    let inside = [turn_bore_rough(&t, &cut(), &BAR, &SLEEVE, &BLIND).unwrap(), turn_bore_finish(&t, &cut(), &BAR, &SLEEVE, &BLIND).unwrap()];
    let borrowed: [Vec<_>; 2] = [outside.iter().map(|p| (&p.path, 0.8)).collect(), inside.iter().map(|p| (&p.path, 0.8)).collect()];
    let report = hollow_simulation(&BAR, &SLEEVE, &BLIND, &borrowed[0], &borrowed[1]).unwrap();
    // The face without the hole, the 5 mm skin of the bar, and the ring bored out of the part.
    let by_hand = PI * ((625.0 - 64.0) * 1.0 + 225.0 * 40.0 + 80.0 * 25.0);
    assert!(near(report.removed_mm3, by_hand, by_hand * 0.003), "removed {} for {by_hand}", report.removed_mm3);
    assert!(report.gouge <= 0.01 && report.rapids_in_material == 0, "{report:?}");
}
