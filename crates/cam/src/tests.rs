// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::*;

fn tool() -> Tool {
    Tool { diameter: 6.0, feed: 800.0, plunge_feed: 300.0, spindle_rpm: 8000.0, corner: 0.0 }
}

fn cut(depth: f64) -> Cut {
    Cut { depth, step_down: 2.0, safe_z: 5.0, stepover: 0.4 }
}

fn rect(w: f64, h: f64) -> Vec<P> {
    vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
}

fn cutting_points(tp: &Toolpath) -> Vec<P> {
    tp.moves.iter().filter_map(|m| if let Move::Feed(p, _) = m { Some([p[0], p[1]]) } else { None }).collect()
}

/// Distance from `p` to the nearest cutting segment of the path.
fn near_path(tp: &Toolpath, p: P) -> f64 {
    let mut best = f64::INFINITY;
    let mut at: Option<[f64; 3]> = None;
    for m in &tp.moves {
        if let (Move::Feed(q, _), Some(a)) = (m, at) {
            let (ab, ap) = ([q[0] - a[0], q[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let l2 = ab[0] * ab[0] + ab[1] * ab[1];
            let t = if l2 > 0.0 { ((ap[0] * ab[0] + ap[1] * ab[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
            best = best.min((p[0] - a[0] - ab[0] * t).hypot(p[1] - a[1] - ab[1] * t));
        }
        at = Some(m.end());
    }
    best
}

fn dist_to_poly(p: P, poly: &[P]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let ab = [b[0] - a[0], b[1] - a[1]];
            let l2 = ab[0] * ab[0] + ab[1] * ab[1];
            let t = (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / l2).clamp(0.0, 1.0);
            (p[0] - a[0] - ab[0] * t).hypot(p[1] - a[1] - ab[1] * t)
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn levels_end_at_the_full_depth() {
    let l = cut(5.0).levels();
    assert_eq!(l.len(), 3);
    assert!((l[2] + 5.0).abs() < 1e-12);
    assert!(l[0] < 0.0 && l[0] > l[1]);
}

/// 4.2 / 1.4 is 3.0000000000000004 in floating point, and a depth measured from a part carries the
/// last digits of the measurement: neither is one more pass.
#[test]
fn a_depth_that_is_a_whole_number_of_steps_takes_that_many_passes() {
    let passes = |depth: f64, step_down: f64| Cut { step_down, ..cut(depth) }.levels().len();
    assert_eq!((passes(4.2, 1.4), passes(2.1, 0.3), passes(8.000_000_01, 2.0)), (3, 7, 4));
    assert_eq!((passes(4.3, 1.4), passes(8.001, 2.0), passes(0.1, 2.0)), (4, 5, 1));
    let tool = Tool { diameter: 6.0, ..tool() };
    let turns = |depth: f64| {
        let tp = bore(&tool, &Cut { step_down: 1.4, ..cut(depth) }, [0.0, 0.0], 10.0).unwrap();
        tp.moves.iter().filter(|m| matches!(m, Move::Arc { .. })).count()
    };
    assert_eq!(turns(4.2), turns(4.1), "a bore's turns too");
}

#[test]
fn facing_covers_the_rectangle_and_stays_at_depth() {
    let tp = facing(&tool(), &cut(1.0), [0.0, 0.0, 50.0, 30.0]).unwrap();
    assert!((tp.min_z().unwrap() + 1.0).abs() < 1e-9);
    for gx in 0..=10 {
        for gy in 0..=6 {
            let p = [gx as f64 * 5.0, gy as f64 * 5.0];
            assert!(near_path(&tp, p) <= 3.0 + 1e-6, "{p:?} uncovered");
        }
    }
}

#[test]
fn outside_contour_runs_a_tool_radius_from_the_part() {
    let part = rect(20.0, 20.0);
    let tp = contour(&tool(), &cut(4.0), &part, Side::Outside).unwrap();
    let pts = cutting_points(&tp);
    assert!(pts.len() > 8);
    for p in &pts {
        let outside = p[0] < 0.0 || p[0] > 20.0 || p[1] < 0.0 || p[1] > 20.0;
        assert!(outside, "{p:?} is over the part");
        assert!(dist_to_poly(*p, &part) > 3.0 - 0.01, "{p:?} bites the part");
    }
    assert!((tp.min_z().unwrap() + 4.0).abs() < 1e-9);
}

#[test]
fn inside_contour_stays_in_and_on_keeps_the_outline() {
    let hole = rect(30.0, 30.0);
    let tp = contour(&tool(), &cut(2.0), &hole, Side::Inside).unwrap();
    for p in cutting_points(&tp) {
        assert!(p[0] >= 3.0 - 0.01 && p[0] <= 27.0 + 0.01 && p[1] >= 3.0 - 0.01 && p[1] <= 27.0 + 0.01);
    }
    let on = contour(&tool(), &cut(2.0), &hole, Side::On).unwrap();
    assert!(cutting_points(&on).iter().all(|p| dist_to_poly(*p, &hole) < 1e-9));
}

#[test]
fn pocket_clears_every_point_and_stays_off_the_walls() {
    let l_shape: Vec<P> = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 15.0], [15.0, 15.0], [15.0, 40.0], [0.0, 40.0]];
    let tp = pocket(&tool(), &cut(2.0), &l_shape, &[]).unwrap();
    for p in cutting_points(&tp) {
        assert!(dist_to_poly(p, &l_shape) >= 3.0 - 0.01, "{p:?} gouges a wall");
    }
    // The tool's disc along the path reaches every sample inside the pocket.
    for gx in 1..40 {
        for gy in 1..40 {
            let p = [gx as f64, gy as f64];
            let inside = (p[0] < 40.0 && p[1] < 15.0) || (p[0] < 15.0 && p[1] < 40.0);
            if inside {
                assert!(near_path(&tp, p) <= 3.0 + 0.01, "{p:?} left uncut");
            }
        }
    }
}

#[test]
fn pocket_leaves_an_island_standing() {
    let island = vec![[20.0, 20.0], [30.0, 20.0], [30.0, 30.0], [20.0, 30.0]];
    let tp = pocket(&tool(), &cut(2.0), &rect(50.0, 50.0), std::slice::from_ref(&island)).unwrap();
    for p in cutting_points(&tp) {
        let over = p[0] > 20.0 && p[0] < 30.0 && p[1] > 20.0 && p[1] < 30.0;
        assert!(!over, "{p:?} is on the island");
        assert!(dist_to_poly(p, &island) >= 3.0 - 0.01, "{p:?} gouges the island");
    }
}

#[test]
fn a_pocket_narrower_than_the_tool_is_refused() {
    let e = pocket(&tool(), &cut(2.0), &rect(5.0, 40.0), &[]).unwrap_err();
    assert!(matches!(e, CamError::Unsupported(_)));
}

#[test]
fn drill_pecks_to_the_depth() {
    let t = Tool { diameter: 4.0, ..tool() };
    let tp = drill(&t, &cut(6.0), &[[5.0, 5.0], [15.0, 5.0]], 2.0).unwrap();
    assert!((tp.min_z().unwrap() + 6.0).abs() < 1e-9);
    let plunges = tp.moves.iter().filter(|m| matches!(m, Move::Feed(..))).count();
    assert_eq!(plunges, 6);
}

#[test]
fn hostile_input_is_an_error_not_a_panic() {
    let bad_tool = Tool { diameter: 0.0, ..tool() };
    assert!(contour(&bad_tool, &cut(1.0), &rect(10.0, 10.0), Side::On).is_err());
    let nan_tool = Tool { feed: f64::NAN, ..tool() };
    assert!(facing(&nan_tool, &cut(1.0), [0.0, 0.0, 1.0, 1.0]).is_err());
    assert!(contour(&tool(), &cut(f64::INFINITY), &rect(10.0, 10.0), Side::On).is_err());
    assert!(contour(&tool(), &Cut { step_down: 1e-9, ..cut(1.0) }, &rect(10.0, 10.0), Side::On).is_err());
    assert!(contour(&tool(), &Cut { stepover: 0.9, ..cut(1.0) }, &rect(10.0, 10.0), Side::On).is_err());
    assert!(pocket(&tool(), &cut(1.0), &[[0.0, 0.0], [f64::NAN, 1.0], [1.0, 1.0]], &[]).is_err());
    assert!(pocket(&tool(), &cut(1.0), &[[0.0, 0.0], [1.0, 1.0]], &[]).is_err());
    assert!(pocket(&tool(), &cut(1.0), &[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]], &[]).is_err());
    let many: Vec<P> = (0..5000).map(|i| [i as f64, (i % 2) as f64]).collect();
    assert!(matches!(pocket(&tool(), &cut(1.0), &many, &[]), Err(CamError::TooLarge(_))));
    assert!(drill(&tool(), &cut(1.0), &[], 1.0).is_err());
    assert!(facing(&tool(), &cut(1.0), [5.0, 0.0, 1.0, 1.0]).is_err());
}

#[test]
fn a_sweep_of_odd_polygons_never_panics() {
    // Slivers, spikes and repeated points must come back as paths or errors.
    let shapes: Vec<Vec<P>> = vec![
        vec![[0.0, 0.0], [30.0, 0.0], [30.0, 0.001], [0.0, 0.001]],
        vec![[0.0, 0.0], [30.0, 0.0], [15.0, 1e-3], [15.0, 40.0]],
        vec![[0.0, 0.0], [0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [20.0, 20.0], [0.0, 20.0]],
        vec![[0.0, 0.0], [40.0, 0.0], [0.0, 40.0], [40.0, 40.0]],
        vec![[0.0, 0.0], [1e6, 0.0], [1e6, 1e6], [0.0, 1e6]],
    ];
    for s in &shapes {
        for side in [Side::Inside, Side::Outside, Side::On] {
            let _ = contour(&tool(), &cut(1.0), s, side);
        }
        let _ = pocket(&tool(), &cut(1.0), s, &[]);
    }
}

#[test]
fn gcode_is_modal_and_ends_cleanly() {
    let tp = contour(&tool(), &cut(2.0), &rect(20.0, 20.0), Side::On).unwrap();
    let iso = post("Part (1); one", &tool(), &tp, 5.0, Dialect::Iso);
    assert!(iso.starts_with("(Part 1 one)\n"));
    assert!(iso.contains("G21 G90 G17 G94"));
    assert!(iso.contains("T1 M6"));
    assert!(iso.contains("S8000 M3"));
    assert!(iso.contains("G1 Z-2 F300\nX20 F800\nY20\nX0\nY0\nG0 Z5"), "{iso}");
    assert!(iso.trim_end().ends_with("M30"));
    assert!(!iso.contains("NaN") && !iso.contains("-0 "));
    let grbl = post("p", &tool(), &tp, 5.0, Dialect::Grbl);
    assert!(!grbl.contains("M6") && grbl.trim_end().ends_with("M2"));
}

#[test]
fn time_and_length_follow_the_feed() {
    let tp = contour(&tool(), &cut(2.0), &rect(20.0, 20.0), Side::On).unwrap();
    assert!(tp.cutting_length() > 80.0);
    assert!(tp.estimated_seconds(5000.0) > tp.cutting_length() / 800.0 * 60.0 * 0.9);
    assert_eq!(Toolpath::default().estimated_seconds(0.0), 0.0);
}

// ---- Cycle 1 of the Manufacture workspace: arcs, slots, chamfers, bores, setup, feeds ----

/// What a G-code reader sees: the position after each motion line, and every arc checked for a
/// consistent radius (the controls refuse an arc whose two radii disagree).
fn replay(gcode: &str) -> Vec<[f64; 3]> {
    let (mut at, mut mode) = ([0.0f64; 3], 0u32);
    let mut out = Vec::new();
    for line in gcode.lines().filter(|l| !l.starts_with('(')) {
        let words: Vec<&str> = line.split_whitespace().take_while(|w| !w.starts_with('(')).collect();
        let (mut to, mut ij, mut moved) = (at, [0.0f64; 2], false);
        for w in &words {
            let (letter, rest) = w.split_at(1);
            let Ok(v) = rest.parse::<f64>() else { continue };
            match letter {
                "G" if (0.0..=3.0).contains(&v) => mode = v as u32,
                "X" => (to[0], moved) = (v, true),
                "Y" => (to[1], moved) = (v, true),
                "Z" => (to[2], moved) = (v, true),
                "I" => ij[0] = v,
                "J" => ij[1] = v,
                _ => {}
            }
        }
        if !moved {
            continue;
        }
        if mode >= 2 {
            let c = [at[0] + ij[0], at[1] + ij[1]];
            let (r0, r1) = ((at[0] - c[0]).hypot(at[1] - c[1]), (to[0] - c[0]).hypot(to[1] - c[1]));
            assert!((r0 - r1).abs() < 5e-3, "arc radii disagree ({r0} vs {r1}) in `{line}`");
        }
        at = to;
        out.push(at);
    }
    out
}

#[test]
fn an_arc_is_as_long_as_its_curve_and_a_helix_is_longer() {
    let mut half = Toolpath::default();
    half.rapid([10.0, 0.0, 0.0]);
    half.arc([-10.0, 0.0, 0.0], [0.0, 0.0], true, 600.0);
    assert!((half.cutting_length() - std::f64::consts::PI * 10.0).abs() < 1e-9);
    assert!((half.estimated_seconds(0.0) - std::f64::consts::PI * 10.0 / 600.0 * 60.0).abs() < 1e-9);
    // The same half turn going down 5 mm is the hypotenuse of the unrolled curve.
    let mut helix = Toolpath::default();
    helix.rapid([10.0, 0.0, 0.0]);
    helix.arc([-10.0, 0.0, -5.0], [0.0, 0.0], true, 600.0);
    assert!((helix.cutting_length() - (std::f64::consts::PI * 10.0).hypot(5.0)).abs() < 1e-9);
    // Clockwise from the other side is the other half; equal ends are a full turn.
    let mut full = Toolpath::default();
    full.rapid([10.0, 0.0, 0.0]);
    full.arc([10.0, 0.0, 0.0], [0.0, 0.0], false, 600.0);
    assert!((full.cutting_length() - std::f64::consts::TAU * 10.0).abs() < 1e-9);
}

#[test]
fn bore_spirals_down_inside_the_hole_and_never_touches_the_wall() {
    let t = Tool { diameter: 6.0, ..tool() };
    let tp = bore(&t, &cut(6.0), [20.0, 10.0], 10.0).unwrap();
    // The tool centre stays on a circle of radius (10 - 6) / 2 = 2, so the cutter's edge reaches
    // exactly the hole's wall at radius 5.
    let mut z_prev = 0.0;
    for m in &tp.moves {
        if let Move::Arc { to, center, .. } = m {
            assert!((center[0] - 20.0).abs() < 1e-9 && (center[1] - 10.0).abs() < 1e-9);
            assert!(((to[0] - 20.0).hypot(to[1] - 10.0) - 2.0).abs() < 1e-9, "{to:?} is off the circle");
            assert!(to[2] <= z_prev + 1e-12, "the spiral went back up");
            z_prev = to[2];
        }
    }
    assert!((tp.min_z().unwrap() + 6.0).abs() < 1e-9);
    // Three turns of 2 mm pitch, then one flat clean-up turn: eight half turns.
    assert_eq!(tp.moves.iter().filter(|m| matches!(m, Move::Arc { .. })).count(), 8);
    assert!(tp.cutting_length() > 2.0 * std::f64::consts::PI * 2.0 * 3.0);
}

#[test]
fn bore_refuses_holes_the_tool_cannot_make_by_one_ring() {
    let t = Tool { diameter: 6.0, ..tool() };
    assert!(matches!(bore(&t, &cut(2.0), [0.0, 0.0], 6.0), Err(CamError::Unsupported(_))), "a hole as wide as the tool is a drill");
    assert!(bore(&t, &cut(2.0), [0.0, 0.0], 5.0).is_err());
    assert!(matches!(bore(&t, &cut(2.0), [0.0, 0.0], 12.5), Err(CamError::Unsupported(_))), "past twice the tool leaves a core: pocket it");
    assert!(bore(&t, &cut(2.0), [f64::NAN, 0.0], 8.0).is_err());
    assert!(bore(&t, &cut(2.0), [0.0, 0.0], f64::INFINITY).is_err());
}

#[test]
fn arcs_come_out_as_g2_and_g3_a_controller_would_accept() {
    let t = Tool { diameter: 6.0, ..tool() };
    let tp = bore(&t, &cut(4.0), [20.0, 10.0], 10.0).unwrap();
    let g = post("bore", &t, &tp, 5.0, Dialect::Iso);
    assert!(g.contains("G3 X18 Y10"), "{g}");
    assert!(g.contains(" I-2 J0"), "{g}");
    let seen = replay(&g);
    let last = seen.last().copied().unwrap();
    assert_eq!(last, [20.0, 10.0, 5.0], "the program ends at the safe height over the hole");
    // The replay of every arc end lands on the toolpath's own ends.
    let ends: Vec<[f64; 3]> = tp.moves.iter().map(Move::end).collect();
    for e in &ends {
        assert!(seen.iter().any(|s| (s[0] - e[0]).abs() < 1e-3 && (s[1] - e[1]).abs() < 1e-3 && (s[2] - e[2]).abs() < 1e-3), "{e:?} is missing");
    }
}

fn stadium(a: P, b: P, w: f64) -> Vec<P> {
    // A polygon of the slot, for checking: its walls are w / 2 from the centre line.
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy);
    let (nx, ny) = (-dy / l * w / 2.0, dx / l * w / 2.0);
    vec![[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]]
}

#[test]
fn a_slot_as_wide_as_the_tool_is_one_line_in_depth_passes() {
    let tp = slot(&tool(), &cut(4.0), [0.0, 0.0], [30.0, 0.0], 6.0).unwrap();
    assert!((tp.min_z().unwrap() + 4.0).abs() < 1e-9);
    assert!(cutting_points(&tp).iter().all(|p| p[1].abs() < 1e-9 && p[0] >= -1e-9 && p[0] <= 30.0 + 1e-9));
    // Two passes of 2 mm, one each way; the plunges are 7 mm from the safe height, then 2 mm.
    assert!((tp.cutting_length() - (2.0 * 30.0 + 7.0 + 2.0)).abs() < 1e-6, "{}", tp.cutting_length());
}

#[test]
fn a_wide_slot_is_cleared_to_its_rounded_ends_and_no_further() {
    let (a, b, w) = ([0.0, 0.0], [40.0, 10.0], 14.0);
    let tp = slot(&tool(), &cut(2.0), a, b, w).unwrap();
    let axis_dist = |p: P| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t)
    };
    for p in cutting_points(&tp) {
        assert!(axis_dist(p) <= (w - 6.0) / 2.0 + 0.05, "{p:?} gouges the wall of the slot");
    }
    // Everything inside the slot is within the cutter's reach.
    let poly = stadium(a, b, w);
    for gx in 0..=40 {
        for gy in -8..=18 {
            let p = [gx as f64, gy as f64];
            if axis_dist(p) < w / 2.0 - 0.1 && dist_to_poly(p, &poly) > 0.0 && axis_dist(p) <= w / 2.0 - 0.1 {
                assert!(near_path(&tp, p) <= 3.0 + 0.05, "{p:?} left uncut");
            }
        }
    }
}

#[test]
fn slots_narrower_than_the_tool_or_without_length_are_refused() {
    assert!(matches!(slot(&tool(), &cut(2.0), [0.0, 0.0], [20.0, 0.0], 5.0), Err(CamError::Unsupported(_))));
    assert!(slot(&tool(), &cut(2.0), [3.0, 3.0], [3.0, 3.0], 8.0).is_err());
    assert!(slot(&tool(), &cut(2.0), [0.0, f64::NAN], [3.0, 3.0], 8.0).is_err());
}

#[test]
fn an_outside_chamfer_puts_the_cone_where_the_edge_breaks() {
    // A 90 degree V cutter with a 0.2 mm flat tip breaking a 1 mm chamfer on a square part.
    let part = rect(20.0, 20.0);
    let t = Tool { diameter: 12.0, ..tool() };
    let tp = chamfer(&t, 5.0, &part, Side::Outside, 1.0, 90.0, 0.2).unwrap();
    // The tip goes 1 mm down (width over tan of half the angle) and runs half the flat out from
    // the edge, so the cone's wall passes through the edge at the chamfer's foot.
    assert!((tp.min_z().unwrap() + 1.0).abs() < 1e-9);
    for p in cutting_points(&tp) {
        assert!((dist_to_poly(p, &part) - 0.1).abs() < 0.02, "{p:?}");
    }
    // At the stock top the cone is 0.1 + 1 = 1.1 mm wide, 1.0 mm of it over the part: the width asked.
    let top_radius = 0.1 + 1.0 * (45.0f64.to_radians()).tan();
    assert!((top_radius - 0.1 - 1.0).abs() < 1e-12);
}

#[test]
fn a_steeper_cutter_goes_deeper_for_the_same_width_and_a_small_one_is_refused() {
    let part = rect(20.0, 20.0);
    let t = Tool { diameter: 12.0, ..tool() };
    let deep = chamfer(&t, 5.0, &part, Side::Inside, 1.0, 60.0, 0.0).unwrap();
    assert!((deep.min_z().unwrap() + 1.0 / 30.0f64.to_radians().tan()).abs() < 1e-9);
    // A sharp V runs on the edge itself.
    assert!(cutting_points(&deep).iter().all(|p| dist_to_poly(*p, &part) < 1e-9));
    assert!(matches!(chamfer(&Tool { diameter: 2.0, ..tool() }, 5.0, &part, Side::Outside, 1.0, 90.0, 0.2), Err(CamError::Unsupported(_))));
    assert!(chamfer(&t, 5.0, &part, Side::On, 1.0, 90.0, 0.0).is_err());
    assert!(chamfer(&t, 5.0, &part, Side::Outside, 1.0, 0.0, 0.0).is_err());
    assert!(chamfer(&t, 5.0, &part, Side::Outside, 1.0, 180.0, 0.0).is_err());
    assert!(chamfer(&t, 5.0, &part, Side::Outside, -1.0, 90.0, 0.0).is_err());
    assert!(chamfer(&t, 5.0, &part, Side::Outside, 1.0, 90.0, 12.0).is_err());
}

#[test]
fn the_program_names_its_work_offset_and_refuses_what_the_machine_cannot_reach() {
    let tp = contour(&tool(), &cut(2.0), &rect(20.0, 20.0), Side::On).unwrap();
    let g = post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &Setup { wcs: 55, travel: None, ..Setup::default() }).unwrap();
    assert!(g.contains("\nG55\n"), "{g}");
    assert!(post("p", &tool(), &tp, 5.0, Dialect::Iso).contains("\nG54\n"));
    let small = Setup { wcs: 54, travel: Some(Travel { min: [0.0, 0.0, -10.0], max: [15.0, 100.0, 10.0] }), ..Setup::default() };
    let e = post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &small).unwrap_err();
    assert!(e.to_string().contains('X'), "{e}");
    assert!(post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &Setup { wcs: 60, travel: None, ..Setup::default() }).is_err());
    assert!(post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &Setup { wcs: 53, travel: None, ..Setup::default() }).is_err());
    // An arc's bulge counts, not only its end points.
    let t = Tool { diameter: 6.0, ..tool() };
    let bored = bore(&t, &cut(2.0), [10.0, 10.0], 10.0).unwrap();
    let tight = Setup { wcs: 54, travel: Some(Travel { min: [7.0, 0.0, -10.0], max: [13.0, 11.5, 10.0] }), ..Setup::default() };
    let e = post_with("b", &t, &bored, 5.0, Dialect::Iso, &tight).unwrap_err();
    assert!(e.to_string().contains('Y'), "only the arc's bulge leaves the box: {e}");
    let roomy = Setup { wcs: 54, travel: Some(Travel { min: [7.0, 0.0, -10.0], max: [13.0, 12.5, 10.0] }), ..Setup::default() };
    assert!(post_with("b", &t, &bored, 5.0, Dialect::Iso, &roomy).is_ok());
}

#[test]
fn feeds_and_speeds_start_from_surface_speed_and_chip_load() {
    let t = feeds_speeds(Material::Aluminium, 6.0, 2, 24000.0).unwrap();
    // 250 m/min over a 6 mm circumference.
    assert!((t.spindle_rpm - 250.0 * 1000.0 / (std::f64::consts::PI * 6.0)).abs() < 1.0, "{}", t.spindle_rpm);
    assert!(t.feed > t.plunge_feed && t.plunge_feed > 0.0);
    // The spindle's top speed caps the speed and the feed follows it down.
    let slow = feeds_speeds(Material::Aluminium, 6.0, 2, 8000.0).unwrap();
    assert_eq!(slow.spindle_rpm, 8000.0);
    assert!(slow.feed < t.feed);
    // Harder material, slower.
    let steel = feeds_speeds(Material::StainlessSteel, 6.0, 2, 24000.0).unwrap();
    assert!(steel.spindle_rpm < t.spindle_rpm && steel.feed < t.feed);
    assert!(feeds_speeds(Material::Aluminium, 0.0, 2, 24000.0).is_err());
    assert!(feeds_speeds(Material::Aluminium, 6.0, 0, 24000.0).is_err());
    assert!(feeds_speeds(Material::Aluminium, 6.0, 2, f64::NAN).is_err());
    assert!(feeds_speeds(Material::Aluminium, 6.0, 2, -5.0).is_err());
}

#[test]
fn the_setup_sheet_lists_the_job_and_the_operations() {
    let line = SheetLine { name: "Pocket (1)".to_string(), number: None, tool: tool(), depth: 4.0, length_mm: 321.0, seconds: 75.0 };
    let s = setup_sheet(
        "Bracket",
        &Setup { wcs: 54, travel: None, ..Setup::default() },
        Some(Block::Whole([80.0, 60.0, 12.0])),
        std::slice::from_ref(&line),
    );
    for want in ["Bracket", "G54", "80 x 60 x 12", "Pocket (1)", "6 mm", "8000", "800", "1 min 15 s", "321"] {
        assert!(s.contains(want), "missing `{want}` in\n{s}");
    }
    assert!(!s.contains("NaN"));
    let left = setup_sheet("Bracket", &Setup::default(), Some(Block::Left { bottom: -38.0, top: 2.5 }), &[]);
    assert!(left.contains("Stock: what the setups before this one left, from Z-38 to Z2.5\n"), "{left}");
    let empty = setup_sheet("Nothing", &Setup::default(), None, &[]);
    assert!(empty.contains("No operations"));
}

// ---- Cycle 2: material-removal simulation ----

fn block() -> Stock {
    Stock { min: [-10.0, -10.0], max: [70.0, 50.0], thickness: 10.0 }
}

fn flat6() -> Cutter {
    Cutter::Flat { diameter: 6.0 }
}

fn inside(p: P, poly: &[P]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

#[test]
fn a_facing_takes_off_its_rectangle_and_the_overrun_the_tool_makes() {
    let tp = facing(&tool(), &cut(1.0), [0.0, 0.0, 50.0, 30.0]).unwrap();
    let mut sim = Simulation::new(&block(), 0.25).unwrap();
    let r = sim.run(&flat6(), &tp).unwrap();
    // The centre line runs a tool radius past each end, so the cutter's edge reaches a whole
    // diameter beyond the rectangle there: 50 + 2 x 6 wide, less the scallops its round end leaves.
    assert!(r.removed_mm3 > 50.0 * 30.0 && r.removed_mm3 < 62.0 * 30.0, "removed {}", r.removed_mm3);
    assert_eq!(r.rapid_in_material, 0);
    assert!(!r.below_stock);
    let c = sim.compare(&|p| if p[0] > -6.0 && p[0] < 56.0 && p[1] > 0.0 && p[1] < 30.0 { -1.0 } else { 0.0 }, 0.02);
    assert_eq!(c.overcut_cells, 0, "{c:?}");
    // Inside the rectangle itself nothing is left standing.
    assert!((0..50).all(|i| (0..30).all(|j| (sim.height_at(i as f64 + 0.5, j as f64 + 0.5).unwrap() + 1.0).abs() < 1e-9)));
}

#[test]
fn a_pocket_with_an_island_clears_the_floor_and_leaves_the_island() {
    let outline = rect(40.0, 30.0);
    let island = vec![[15.0, 10.0], [25.0, 10.0], [25.0, 20.0], [15.0, 20.0]];
    let tp = pocket(&tool(), &cut(4.0), &outline, std::slice::from_ref(&island)).unwrap();
    let mut sim = Simulation::new(&block(), 0.25).unwrap();
    let r = sim.run(&flat6(), &tp).unwrap();
    let (o, i) = (&outline, &island);
    let c = sim.compare(&|p| if inside(p, o) && !inside(p, i) { -4.0 } else { 0.0 }, 0.02);
    // The cutter is round, so the pocket's inner corners keep a fillet of the tool's radius: that
    // residue is allowed to be small, but no wall and no island may be gouged.
    assert_eq!(c.overcut_cells, 0, "{c:?}");
    let pocket_volume = (40.0 * 30.0 - 100.0) * 4.0;
    assert!(c.residual_mm3 < 0.03 * pocket_volume, "residual {} of {pocket_volume}", c.residual_mm3);
    assert!((sim.height_at(20.0, 15.0).unwrap()).abs() < 1e-9, "the island stands at the stock top");
    assert!((sim.height_at(5.0, 5.0).unwrap() + 4.0).abs() < 1e-9);
    assert!(r.removed_mm3 > 0.9 * pocket_volume);
}

#[test]
fn a_contour_path_shifted_into_the_part_is_reported_as_a_gouge() {
    // Cut the outside of a 40 x 30 part, then again with the path moved 1 mm in: the second
    // leaves the part short, and the comparison against the part's own outline sees it.
    let part = rect(40.0, 30.0);
    let good = contour(&tool(), &cut(2.0), &part, Side::Outside).unwrap();
    let mut sim = Simulation::new(&block(), 0.25).unwrap();
    sim.run(&flat6(), &good).unwrap();
    let p = &part;
    let target = move |q: P| if inside(q, p) { 0.0 } else { -2.0 };
    let ok = sim.compare(&target, 0.02);
    assert_eq!(ok.overcut_cells, 0, "{ok:?}");

    let shifted: Vec<P> = vec![[1.0, 1.0], [39.0, 1.0], [39.0, 29.0], [1.0, 29.0]];
    let bad = contour(&tool(), &cut(2.0), &shifted, Side::Outside).unwrap();
    let mut sim = Simulation::new(&block(), 0.25).unwrap();
    sim.run(&flat6(), &bad).unwrap();
    let c = sim.compare(&target, 0.02);
    assert!(c.overcut_cells > 100 && c.max_overcut > 1.9, "{c:?}");
    assert!(c.overcut_mm3 > 50.0, "{c:?}");
}

#[test]
fn a_rapid_move_through_material_is_caught() {
    let mut tp = Toolpath::default();
    tp.rapid([0.0, 0.0, 5.0]);
    tp.feed([0.0, 0.0, -2.0], 300.0);
    tp.feed([20.0, 0.0, -2.0], 800.0);
    // Back along the slot at full speed is fine; plunging by rapid into fresh stock is not.
    tp.rapid([20.0, 0.0, 5.0]);
    tp.rapid([20.0, 20.0, 5.0]);
    tp.rapid([20.0, 20.0, -1.0]);
    let mut sim = Simulation::new(&block(), 0.5).unwrap();
    let r = sim.run(&flat6(), &tp).unwrap();
    assert!(r.rapid_in_material > 0, "{r:?}");
    let at = r.first_rapid_in_material.unwrap();
    assert!((at[0] - 20.0).abs() < 1e-9 && (at[1] - 20.0).abs() < 1e-9 && at[2] < 5.0 && at[2] > -1.01, "{at:?}");
    // The same program with the final plunge as a feed is clean.
    let mut ok = Toolpath::default();
    ok.rapid([0.0, 0.0, 5.0]);
    ok.rapid([20.0, 20.0, 5.0]);
    ok.feed([20.0, 20.0, -1.0], 300.0);
    let mut sim = Simulation::new(&block(), 0.5).unwrap();
    assert_eq!(sim.run(&flat6(), &ok).unwrap().rapid_in_material, 0);
}

#[test]
fn cutting_below_the_stock_is_flagged() {
    let tp = drill(&tool(), &cut(12.0), &[[10.0, 10.0]], 2.0).unwrap();
    let mut sim = Simulation::new(&block(), 0.5).unwrap();
    let r = sim.run(&flat6(), &tp).unwrap();
    assert!(r.below_stock, "{r:?}");
    assert!((sim.height_at(10.0, 10.0).unwrap() + 10.0).abs() < 1e-9, "the table stops the cut at the stock's bottom");
}

#[test]
fn a_helical_bore_removes_the_volume_of_its_hole() {
    let tp = bore(&tool(), &cut(4.0), [30.0, 20.0], 10.0).unwrap();
    let mut sim = Simulation::new(&block(), 0.2).unwrap();
    let r = sim.run(&flat6(), &tp).unwrap();
    let want = std::f64::consts::PI * 25.0 * 4.0;
    assert!((r.removed_mm3 - want).abs() < 0.04 * want, "removed {} want {want}", r.removed_mm3);
    assert_eq!(r.rapid_in_material, 0);
    assert!((sim.height_at(30.0, 20.0).unwrap() + 4.0).abs() < 1e-9);
    assert!(sim.height_at(30.0 + 5.6, 20.0).unwrap().abs() < 1e-9, "outside the hole stays at the top");
}

#[test]
fn a_v_cutter_leaves_the_chamfer_it_was_asked_for() {
    let t = Tool { diameter: 8.0, ..tool() };
    let part = rect(40.0, 30.0);
    let tp = chamfer(&t, 5.0, &part, Side::Outside, 1.0, 90.0, 0.2).unwrap();
    let cutter = Cutter::V { diameter: 8.0, angle: 90.0, tip: 0.2 };
    let mut sim = Simulation::new(&block(), 0.1).unwrap();
    let r = sim.run(&cutter, &tp).unwrap();
    assert_eq!(r.rapid_in_material, 0);
    // The part's top face stays untouched: the cone breaks the edge, it does not reach 1.2 mm in.
    assert!(sim.height_at(20.0, 15.0).unwrap().abs() < 1e-9);
    // A little outside the edge the cut is deep, and it rises with distance (a 90 degree cone
    // climbs 1 mm for every 1 mm out): 0.5 mm outside the top edge's foot it is ~0.5 mm lower.
    let near = sim.height_at(20.0, -0.15).unwrap();
    let far = sim.height_at(20.0, -0.65).unwrap();
    assert!(near < far && far < 0.0, "near {near} far {far}");
    assert!((far - near - 0.5).abs() < 0.15, "slope {}", far - near);
}

#[test]
fn simulation_input_is_checked() {
    let s = block();
    assert!(Simulation::new(&s, 0.0).is_err());
    assert!(Simulation::new(&s, f64::NAN).is_err());
    assert!(Simulation::new(&Stock { thickness: 0.0, ..s }, 0.5).is_err());
    assert!(Simulation::new(&Stock { max: [-20.0, 0.0], ..s }, 0.5).is_err());
    assert!(matches!(Simulation::new(&Stock { min: [0.0, 0.0], max: [100000.0, 100000.0], thickness: 1.0 }, 0.01), Err(CamError::TooLarge(_))));
    let mut sim = Simulation::new(&s, 0.5).unwrap();
    let tp = facing(&tool(), &cut(1.0), [0.0, 0.0, 10.0, 10.0]).unwrap();
    assert!(sim.run(&Cutter::Flat { diameter: 0.0 }, &tp).is_err());
    assert!(sim.run(&Cutter::V { diameter: 6.0, angle: 180.0, tip: 0.0 }, &tp).is_err());
    let mut nan = Toolpath::default();
    nan.rapid([0.0, 0.0, f64::NAN]);
    assert!(sim.run(&flat6(), &nan).is_err());
    assert_eq!(sim.height_at(f64::NAN, 0.0), None);
    assert_eq!(sim.height_at(1000.0, 0.0), None);
}

fn holes() -> Vec<P> {
    vec![[10.0, 10.0], [30.0, 10.0], [50.0, 20.0]]
}

#[test]
fn a_canned_drill_cycle_expands_to_the_moves_of_the_plain_drill() {
    for (depth, peck) in [(6.0, 2.0), (6.0, 10.0), (7.0, 2.0)] {
        let plain = drill(&tool(), &cut(depth), &holes(), peck).unwrap();
        let canned = drill_cycles(&tool(), &cut(depth), &holes(), peck).unwrap();
        assert_eq!(canned.moves.len(), holes().len(), "one cycle per hole");
        assert_eq!(canned.expanded().moves, plain.moves, "depth {depth} peck {peck}");
        assert_eq!(canned.min_z(), plain.min_z());
        assert!((canned.cutting_length() - plain.cutting_length()).abs() < 1e-9);
        assert!((canned.estimated_seconds(5000.0) - plain.estimated_seconds(5000.0)).abs() < 1e-9);
    }
}

#[test]
fn a_canned_cycle_is_written_once_and_the_holes_follow_as_positions() {
    let tp = drill_cycles(&tool(), &cut(6.0), &holes(), 2.0).unwrap();
    let g = post("holes", &tool(), &tp, 5.0, Dialect::Iso);
    assert_eq!(g.matches("G83").count(), 1, "{g}");
    assert!(g.contains("G98 G83 X10 Y10 Z-6 R5 Q2 F300"), "{g}");
    assert!(g.contains("\nX30 Y10\nX50 Y20\n"), "{g}");
    let (cycle, cancel, end) = (g.find("G83").unwrap(), g.find("G80").unwrap(), g.find("M5").unwrap());
    assert!(cycle < cancel && cancel < end, "G80 cancels the cycle before the program ends: {g}");
    // A single pass is a plain drill cycle with no peck.
    let single = post("holes", &tool(), &drill_cycles(&tool(), &cut(6.0), &holes(), 10.0).unwrap(), 5.0, Dialect::Iso);
    assert!(single.contains("G98 G81 X10 Y10 Z-6 R5 F300") && !single.contains('Q'), "{single}");
}

#[test]
fn grbl_has_no_canned_cycles_so_they_are_written_out() {
    let canned = post("holes", &tool(), &drill_cycles(&tool(), &cut(6.0), &holes(), 2.0).unwrap(), 5.0, Dialect::Grbl);
    let plain = post("holes", &tool(), &drill(&tool(), &cut(6.0), &holes(), 2.0).unwrap(), 5.0, Dialect::Grbl);
    assert!(!canned.contains("G8"), "{canned}");
    assert_eq!(canned, plain);
}

#[test]
fn a_move_after_a_cycle_cancels_it_and_the_travel_check_sees_the_holes() {
    let mut tp = drill_cycles(&tool(), &cut(6.0), &holes(), 2.0).unwrap();
    tp.moves.push(Move::Rapid([0.0, 0.0, 5.0]));
    let g = post("holes", &tool(), &tp, 5.0, Dialect::Iso);
    let cancel = g.find("G80").unwrap();
    assert!(g[cancel..].starts_with("G80\nG0 X0 Y0"), "{g}");
    let setup = Setup { travel: Some(Travel { min: [0.0, 0.0, -50.0], max: [40.0, 40.0, 20.0] }), ..Setup::default() };
    let err = post_with("holes", &tool(), &drill_cycles(&tool(), &cut(6.0), &holes(), 2.0).unwrap(), 5.0, Dialect::Iso, &setup).unwrap_err();
    assert!(err.to_string().contains("X"), "the hole at X 50 leaves the box: {err}");
}

#[test]
fn a_canned_cycle_is_simulated_like_the_plain_drill() {
    let run = |tp: &Toolpath| {
        let mut sim = Simulation::new(&block(), 0.25).unwrap();
        sim.run(&Cutter::Flat { diameter: 6.0 }, tp).unwrap().removed_mm3
    };
    let plain = run(&drill(&tool(), &cut(6.0), &holes(), 2.0).unwrap());
    let canned = run(&drill_cycles(&tool(), &cut(6.0), &holes(), 2.0).unwrap());
    assert!(plain > 500.0 && (plain - canned).abs() < 1e-9, "{plain} {canned}");
    assert!(drill_cycles(&tool(), &cut(6.0), &[], 2.0).is_err());
    assert!(drill_cycles(&Tool { diameter: 0.0, ..tool() }, &cut(6.0), &holes(), 2.0).is_err());
}

// ---- Cycle 7: tapping (G84) and boring (G85) cycles ----

fn tapper() -> Tool {
    Tool { diameter: 6.0, feed: 800.0, plunge_feed: 300.0, spindle_rpm: 500.0, corner: 0.0 }
}

#[test]
fn a_tap_goes_in_and_out_at_the_thread_feed() {
    let tp = tap(&tapper(), &cut(8.0), &holes(), 1.0).unwrap();
    assert_eq!(tp.moves.len(), holes().len(), "one cycle per hole");
    let Move::Cycle { kind, bottom, retract, feed, .. } = tp.moves[0] else { panic!("not a cycle") };
    assert_eq!((kind, bottom, retract), (CycleKind::Tap, -8.0, 5.0));
    assert!((feed - 500.0).abs() < 1e-9, "pitch times rpm: {feed}");
    // Written out, each hole is a rapid down to the plane, a feed to the bottom and a feed out.
    let moves = tp.expanded();
    assert_eq!(moves.moves.len(), holes().len() * 3);
    assert_eq!(moves.moves[1], Move::Feed([10.0, 10.0, -8.0], 500.0));
    assert_eq!(moves.moves[2], Move::Feed([10.0, 10.0, 5.0], 500.0));
    assert_eq!(tp.min_z(), Some(-8.0));
    // The way out is cutting too, so it counts in the length and the time.
    assert!((tp.cutting_length() - holes().len() as f64 * 26.0).abs() < 1e-9, "{}", tp.cutting_length());
}

#[test]
fn a_tap_is_written_as_one_g84_cycle_and_grbl_refuses_it() {
    let tp = tap(&tapper(), &cut(8.0), &holes(), 1.0).unwrap();
    let g = post("threads", &tapper(), &tp, 5.0, Dialect::Iso);
    assert_eq!(g.matches("G84").count(), 1, "{g}");
    assert!(g.contains("G98 G84 X10 Y10 Z-8 R5 F500"), "{g}");
    assert!(g.contains("\nX30 Y10\nX50 Y20\n") && !g.contains('Q'), "{g}");
    assert!(g.find("G84").unwrap() < g.find("G80").unwrap() && g.find("G80").unwrap() < g.find("M5").unwrap(), "{g}");
    let err = post_with("threads", &tapper(), &tp, 5.0, Dialect::Grbl, &Setup::default()).unwrap_err();
    assert!(err.to_string().contains("GRBL cannot tap"), "{err}");
    // The plain writer cannot fail, so it writes no motion at all rather than a tap that would
    // move without the spindle reversing.
    let plain = post("threads", &tapper(), &tp, 5.0, Dialect::Grbl);
    assert!(plain.contains("NOT WRITTEN") && !plain.contains("G1 ") && !plain.contains("G0 X"), "{plain}");
}

#[test]
fn a_thread_pitch_that_makes_no_sense_is_refused() {
    for pitch in [0.0, -1.0, 0.01, 10.5, 6.0, 8.0, f64::NAN, f64::INFINITY] {
        assert!(tap(&tapper(), &cut(8.0), &holes(), pitch).is_err(), "pitch {pitch}");
    }
    assert!(tap(&tapper(), &cut(8.0), &[], 1.0).is_err());
    assert!(tap(&Tool { diameter: 0.0, ..tapper() }, &cut(8.0), &holes(), 1.0).is_err());
    let fast = Tool { spindle_rpm: 1e6, ..tapper() };
    assert!(matches!(tap(&fast, &cut(8.0), &holes(), 1.0), Err(CamError::Unsupported(_))), "a feed beyond any machine");
}

#[test]
fn a_bore_cycle_feeds_out_and_grbl_writes_it_as_moves() {
    let tp = bore_cycles(&tool(), &cut(10.0), &holes()).unwrap();
    let g = post("bores", &tool(), &tp, 5.0, Dialect::Iso);
    assert!(g.contains("G98 G85 X10 Y10 Z-10 R5 F300") && g.contains("\nX30 Y10\nX50 Y20\n"), "{g}");
    let moves = tp.expanded();
    assert_eq!(moves.moves[1], Move::Feed([10.0, 10.0, -10.0], 300.0));
    assert_eq!(moves.moves[2], Move::Feed([10.0, 10.0, 5.0], 300.0), "out at the feed, not at the rapid rate");
    let grbl = post_with("bores", &tool(), &tp, 5.0, Dialect::Grbl, &Setup::default()).unwrap();
    assert!(!grbl.contains("G8"), "{grbl}");
    assert!(bore_cycles(&tool(), &cut(10.0), &[]).is_err());
}

#[test]
fn a_tap_and_a_bore_are_simulated_and_checked_against_the_travel_like_a_drill() {
    let run = |tp: &Toolpath| {
        let mut sim = Simulation::new(&block(), 0.25).unwrap();
        sim.run(&Cutter::Flat { diameter: 6.0 }, tp).unwrap().removed_mm3
    };
    let drilled = run(&drill(&tool(), &cut(6.0), &holes(), 10.0).unwrap());
    assert!((run(&tap(&tapper(), &cut(6.0), &holes(), 1.0).unwrap()) - drilled).abs() < 1e-9);
    assert!((run(&bore_cycles(&tool(), &cut(6.0), &holes()).unwrap()) - drilled).abs() < 1e-9);
    let setup = Setup { travel: Some(Travel { min: [0.0, 0.0, -50.0], max: [40.0, 40.0, 20.0] }), ..Setup::default() };
    let err = post_with("t", &tapper(), &tap(&tapper(), &cut(6.0), &holes(), 1.0).unwrap(), 5.0, Dialect::Iso, &setup).unwrap_err();
    assert!(err.to_string().contains("X"), "{err}");
}

fn endmill(name: &str, diameter: f64) -> LibraryTool {
    LibraryTool { name: name.to_string(), kind: ToolKind::EndMill, tool: Tool { diameter, ..tool() }, flutes: 2, angle: 0.0 }
}

#[test]
fn a_library_keeps_tools_by_name_and_replaces_a_repeated_one() {
    let mut lib = Library::new();
    lib.save(endmill("6 mm carbide", 6.0)).unwrap();
    lib.save(endmill("3 mm carbide", 3.0)).unwrap();
    assert_eq!(lib.tools().iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["3 mm carbide", "6 mm carbide"]);
    // The same name in other case and with spaces is the same tool: it is replaced, not added.
    lib.save(endmill("  6 MM Carbide ", 6.35)).unwrap();
    assert_eq!(lib.tools().len(), 2);
    assert_eq!(lib.get("6 mm carbide").unwrap().tool.diameter, 6.35);
    assert_eq!(lib.get("6 mm carbide").unwrap().name, "6 MM Carbide");
}

#[test]
fn a_library_refuses_a_tool_that_cannot_cut_and_says_why() {
    let mut lib = Library::new();
    assert!(lib.save(endmill("", 6.0)).is_err(), "no name");
    assert!(lib.save(endmill("a\nb", 6.0)).is_err(), "control character in the name");
    assert!(lib.save(endmill(&"x".repeat(MAX_NAME + 1), 6.0)).is_err(), "name too long");
    assert!(lib.save(endmill("zero", 0.0)).is_err(), "no diameter");
    assert!(lib.save(endmill("nan", f64::NAN)).is_err());
    let mut t = endmill("no flutes", 6.0);
    t.flutes = 0;
    assert!(lib.save(t).is_err());
    let mut v = endmill("v", 6.0);
    v.kind = ToolKind::VCutter;
    v.angle = 180.0;
    assert!(lib.save(v.clone()).is_err(), "a V cutter needs an angle under 180");
    v.angle = 90.0;
    assert!(lib.save(v).is_ok());
    assert_eq!(lib.tools().len(), 1, "the refused ones left nothing behind");
}

#[test]
fn a_library_is_bounded_and_removes_by_name() {
    let tools: Vec<LibraryTool> = (0..=MAX_TOOLS).map(|i| endmill(&format!("t{i}"), 6.0)).collect();
    assert!(matches!(Library::from_tools(tools), Err(CamError::TooLarge(_))));
    let mut lib = Library::from_tools((0..MAX_TOOLS).map(|i| endmill(&format!("t{i}"), 6.0)).collect()).unwrap();
    assert!(matches!(lib.save(endmill("one more", 6.0)), Err(CamError::TooLarge(_))));
    assert!(lib.save(endmill("T7", 5.0)).is_ok(), "replacing a full library's tool is fine");
    assert!(lib.remove(" t7 "));
    assert!(!lib.remove("t7"), "already gone");
    assert!(lib.save(endmill("one more", 6.0)).is_ok());
    assert_eq!(ToolKind::parse("drill"), Ok(ToolKind::Drill));
    assert!(ToolKind::parse("saw").is_err());
}

/// Feed moves that go down, as (xy length, z drop, end z).
fn descents(tp: &Toolpath) -> Vec<(f64, f64, f64)> {
    let mut out = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for m in &tp.moves {
        if let (Move::Feed(q, _), Some(a)) = (m, at)
            && q[2] < a[2] - 1e-12
        {
            out.push(((q[0] - a[0]).hypot(q[1] - a[1]), a[2] - q[2], q[2]));
        }
        at = Some(m.end());
    }
    out
}

#[test]
fn a_ramped_pocket_never_plunges_into_uncut_material_and_slopes_at_the_angle() {
    let outline = rect(40.0, 30.0);
    let plunged = pocket(&tool(), &cut(4.0), &outline, &[]).unwrap();
    let ramped = pocket_with(&tool(), &cut(4.0), &outline, &[], Entry::Ramp(3.0)).unwrap();
    // A plunge goes straight down to each pass's depth: some vertical feed ends at -4.
    assert!(descents(&plunged).iter().any(|(l, _, z)| *l < 1e-9 && (*z + 4.0).abs() < 1e-9));
    // A ramp goes down along the path: the only vertical feeds end at a depth already cut (the
    // stock top or the pass before), and no slope is steeper than the angle.
    let slope = 3.0_f64.to_radians().tan();
    for (len, drop, z) in descents(&ramped) {
        if len < 1e-9 {
            assert!(z > -2.0 - 1e-9, "a vertical feed down to {z}");
        } else {
            assert!(drop / len <= slope * 1.001, "slope {} over {len} mm", drop / len);
        }
    }
    assert!((ramped.min_z().unwrap() + 4.0).abs() < 1e-9);
}

#[test]
fn a_ramp_leaves_the_same_part_as_a_plunge() {
    let outline = rect(40.0, 30.0);
    let island = vec![[15.0, 10.0], [25.0, 10.0], [25.0, 20.0], [15.0, 20.0]];
    let volume = |entry| {
        let tp = pocket_with(&tool(), &cut(4.0), &outline, std::slice::from_ref(&island), entry).unwrap();
        let mut sim = Simulation::new(&block(), 0.25).unwrap();
        let r = sim.run(&flat6(), &tp).unwrap();
        assert_eq!(r.rapid_in_material, 0);
        assert!(!r.below_stock);
        r.removed_mm3
    };
    let (a, b) = (volume(Entry::Plunge), volume(Entry::Ramp(5.0)));
    assert!((a - b).abs() / a < 0.02, "plunged {a} mm3, ramped {b} mm3");
}

#[test]
fn a_ramp_that_needs_many_laps_still_gets_down_and_a_bad_angle_is_refused() {
    // A 12 mm square has a 36 mm path (tool 6 mm): 10 mm deep at 1 degree needs about 570 mm.
    let tiny = rect(12.0, 12.0);
    let c = Cut { depth: 10.0, step_down: 10.0, safe_z: 5.0, stepover: 0.4 };
    let tp = contour_with(&tool(), &c, &tiny, Side::Outside, Entry::Ramp(1.0)).unwrap();
    assert!((tp.min_z().unwrap() + 10.0).abs() < 1e-9);
    assert!(descents(&tp).iter().all(|(l, d, _)| *l < 1e-9 || d / l <= 1.0_f64.to_radians().tan() * 1.001));
    // Too many laps for the bound: the path plunges instead of writing thousands of moves.
    let steep_free = contour_with(&tool(), &Cut { depth: 1000.0, step_down: 1000.0, ..c }, &tiny, Side::Outside, Entry::Ramp(0.5)).unwrap();
    assert!(steep_free.moves.len() < 100, "fell back to a plunge: {} moves", steep_free.moves.len());
    for bad in [0.0, -3.0, 0.4, 46.0, f64::NAN, f64::INFINITY] {
        assert!(pocket_with(&tool(), &cut(4.0), &rect(40.0, 30.0), &[], Entry::Ramp(bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_ramp_follows_the_inside_and_the_on_line_paths_too() {
    for side in [Side::Inside, Side::Outside, Side::On] {
        let tp = contour_with(&tool(), &cut(4.0), &rect(40.0, 30.0), side, Entry::Ramp(4.0)).unwrap();
        let plain = contour(&tool(), &cut(4.0), &rect(40.0, 30.0), side).unwrap();
        assert!((tp.min_z().unwrap() - plain.min_z().unwrap()).abs() < 1e-9);
        assert!(tp.cutting_length() > plain.cutting_length(), "the ramp adds the way down");
    }
}

#[test]
fn a_program_that_would_not_fit_in_memory_is_refused() {
    let big = |r: Result<Toolpath, CamError>, what: &str| assert!(matches!(r, Err(CamError::TooLarge(_))), "{what} was written");
    // Each of these is within every single limit and takes millions of moves together.
    let fine = Cut { depth: 1000.0, step_down: 0.5, safe_z: 5.0, stepover: 0.1 };
    big(facing(&tool(), &fine, [0.0, 0.0, 100.0, 250.0]), "facing");
    let holes: Vec<P> = (0..600).map(|i| [f64::from(i) * 10.0, 0.0]).collect();
    big(drill(&tool(), &fine, &holes, 0.5), "a plain drill");
    big(drill_cycles(&tool(), &fine, &holes, 0.5), "a canned drill");
    let round: Vec<P> = (0..1500).map(|i| f64::from(i) / 1500.0 * std::f64::consts::TAU).map(|a| [100.0 * a.cos(), 100.0 * a.sin()]).collect();
    big(contour(&tool(), &fine, &round, Side::On), "a contour");
    big(pocket(&tool(), &fine, &rect(400.0, 400.0), &[]), "a pocket");
}

#[test]
fn a_pocket_too_fine_to_work_out_stops_at_its_budget() {
    // Every ring compares all its segments; without a budget 2000 points and 5000 rings run for hours.
    let round: Vec<P> = (0..200).map(|i| f64::from(i) / 200.0 * std::f64::consts::TAU).map(|a| [50.0 * a.cos(), 50.0 * a.sin()]).collect();
    let c = Cut { stepover: 0.1, ..cut(2.0) };
    let within = |work| crate::ops::pocket_within(&tool(), &c, &round, &[], Entry::Plunge, work);
    assert!(matches!(within(1e6), Err(CamError::TooLarge(_))), "a few rings use up a million pairs");
    assert!(within(crate::offset::MAX_WORK).is_ok());
}

#[test]
fn a_simulation_that_would_run_for_minutes_is_refused_before_it_starts() {
    let stock = Stock { min: [0.0, 0.0], max: [1000.0, 1000.0], thickness: 10.0 };
    let mut sim = Simulation::new(&stock, 0.5).unwrap();
    let mut tp = Toolpath::default();
    tp.rapid([0.0, 500.0, 5.0]);
    for i in 0..40 {
        tp.feed([if i % 2 == 0 { 1000.0 } else { 0.0 }, 500.0, -1.0], 800.0);
    }
    let r = sim.run(&Cutter::Flat { diameter: 1000.0 }, &tp);
    assert!(matches!(r, Err(CamError::TooLarge(_))), "{r:?}");
}

#[test]
fn speeds_and_sizes_a_control_could_not_read_are_refused() {
    let ok = cut(2.0);
    // Three decimals are written: a smaller feed or speed would come out as F0 or S0.
    for t in [
        Tool { feed: 1e-4, ..tool() },
        Tool { plunge_feed: 1e-4, ..tool() },
        Tool { spindle_rpm: 1e-4, ..tool() },
        Tool { feed: 1e300, ..tool() },
        Tool { spindle_rpm: 1e9, ..tool() },
    ] {
        assert!(facing(&t, &ok, [0.0, 0.0, 50.0, 30.0]).is_err(), "{t:?}");
    }
    for c in [Cut { safe_z: 1e300, ..ok }, Cut { depth: 1e300, step_down: 1e300, ..ok }, Cut { depth: 1e-4, ..ok }] {
        assert!(facing(&tool(), &c, [0.0, 0.0, 50.0, 30.0]).is_err(), "{c:?}");
    }
    assert!(chamfer(&tool(), 1e300, &rect(40.0, 30.0), Side::Outside, 1.0, 90.0, 0.0).is_err());
}

#[test]
fn the_peck_a_control_reads_never_adds_a_peck() {
    // 4 mm in 3 pecks: Q1.333 three times stops 0.001 short and the control pecks a fourth time.
    let tp = drill_cycles(&tool(), &cut(4.0), &[[0.0, 0.0]], 1.5).unwrap();
    let g = post("holes", &tool(), &tp, 5.0, Dialect::Iso);
    assert!(g.contains("Q1.334 "), "{g}");
    // A peck that is exact in three decimals stays as it is.
    let tp = drill_cycles(&tool(), &cut(4.5), &[[0.0, 0.0]], 1.5).unwrap();
    assert!(post("holes", &tool(), &tp, 5.0, Dialect::Iso).contains("Q1.5 "));
}

#[test]
fn a_program_is_plain_ascii_whatever_the_operation_is_called() {
    let tp = drill(&tool(), &cut(4.0), &[[0.0, 0.0]], 4.0).unwrap();
    let g = post("Operación nº 1\t(año)\u{0} 削", &tool(), &tp, 5.0, Dialect::Iso);
    assert!(g.is_ascii(), "{g}");
    assert_eq!(g.lines().next(), Some("(Operacion n 1 ano )"));
}

#[test]
fn the_runs_drawn_are_the_path_without_a_gap() {
    let length = |runs: &[Run], cutting: bool| -> f64 {
        runs.iter().filter(|r| r.cutting == cutting).flat_map(|r| r.points.windows(2).map(|w| dist3(w[0], w[1])).collect::<Vec<_>>()).sum()
    };
    let paths = [
        pocket(&tool(), &cut(4.0), &rect(40.0, 30.0), &[]).unwrap(),
        bore(&tool(), &cut(6.0), [5.0, 5.0], 10.0).unwrap(),
        drill_cycles(&tool(), &cut(4.0), &[[0.0, 0.0], [10.0, 0.0]], 2.0).unwrap(),
    ];
    for tp in &paths {
        let (runs, short) = tp.runs(100_000, 5000.0);
        assert!(!short);
        for w in runs.windows(2) {
            assert_eq!(w[0].points.last(), w[1].points.first(), "one run starts where the last one ended");
            assert_ne!(w[0].cutting, w[1].cutting);
        }
        // Chords of ten degrees are 0.13 % shorter than their arc.
        assert!((length(&runs, true) / tp.cutting_length() - 1.0).abs() < 2e-3);
        assert!(length(&runs, false) > 0.0);
        // The clock never runs back, and ends when the estimate says.
        let clock: Vec<f64> = runs.iter().flat_map(|r| r.seconds.iter().copied()).collect();
        assert!(clock.windows(2).all(|w| w[0] <= w[1] + 1e-9));
        assert!(runs.iter().all(|r| r.seconds.len() == r.points.len()));
        assert!((clock[clock.len() - 1] - tp.estimated_seconds(5000.0)).abs() < 1e-6);
    }
    // The limit cuts the drawing short and says so; it never draws more than asked.
    let (runs, short) = paths[0].runs(10, 5000.0);
    assert!(short && runs.iter().map(|r| r.points.len()).sum::<usize>() <= 10 + runs.len());
    assert_eq!(Toolpath::default().runs(10, 5000.0), (Vec::new(), false));
}

/// A pocket with one tool, two holes with another and a contour with the first again.
fn job() -> [(Tool, u32, Toolpath, f64); 3] {
    let drill_tool = Tool { diameter: 4.0, feed: 200.0, plunge_feed: 100.0, spindle_rpm: 3000.0, corner: 0.0 };
    [
        (tool(), 1, pocket(&tool(), &cut(4.0), &rect(40.0, 30.0), &[]).unwrap(), 5.0),
        (drill_tool, 7, drill_cycles(&drill_tool, &Cut { safe_z: 8.0, ..cut(6.0) }, &[[5.0, 5.0], [35.0, 25.0]], 2.0).unwrap(), 8.0),
        (tool(), 1, contour(&tool(), &cut(2.0), &rect(40.0, 30.0), Side::Outside).unwrap(), 5.0),
    ]
}

fn steps(job: &[(Tool, u32, Toolpath, f64)]) -> Vec<Step<'_>> {
    job.iter().map(|(tool, number, path, safe_z)| Step { name: "op", tool, number: *number, path, safe_z: *safe_z }).collect()
}

#[test]
fn a_program_of_several_operations_changes_tools_with_the_spindle_stopped_and_the_offset_on() {
    let job = job();
    let g = program("Part", &steps(&job), Dialect::Iso, &Setup { wcs: 55, travel: None, ..Setup::default() }).unwrap();
    let lines: Vec<&str> = g.lines().collect();
    let changes: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].contains(" M6")).collect();
    assert_eq!(changes.iter().map(|i| lines[*i].split(' ').next().unwrap()).collect::<Vec<_>>(), ["T1", "T7", "T1"]);
    for (n, i) in changes.iter().enumerate() {
        // Stopped since the last cut, started again after the change, and down under the new offset
        // at the height that clears every operation.
        assert!(n == 0 || lines[..*i].iter().rev().find(|l| l.contains("M3") || **l == "M5") == Some(&"M5"), "{g}");
        assert!(lines[i + 1].starts_with('S') && lines[i + 1].ends_with("M3"), "{g}");
        assert_eq!(lines[i + 2], format!("G0 G43 H{} Z8", &lines[*i][1..2]), "{g}");
    }
    assert_eq!(g.matches("M30").count(), 1);
    assert_eq!(g.matches("G55").count(), 1);
    // The moves are the three operations' own, one after the other, joined at the clear height.
    let alone: Vec<Vec<[f64; 3]>> = job.iter().map(|(t, _, p, z)| replay(&post("op", t, p, *z, Dialect::Iso))).collect();
    let whole = replay(&g);
    let low = |points: &[[f64; 3]]| points.iter().filter(|p| p[2] < 0.0).copied().collect::<Vec<_>>();
    assert_eq!(low(&whole), alone.iter().flat_map(|p| low(p)).collect::<Vec<_>>());
    for w in whole.windows(2) {
        let sideways = (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]) > 45.0;
        assert!(!sideways || w[0][2] >= 5.0, "{w:?}");
    }
}

#[test]
fn operations_that_share_a_tool_need_no_change_and_grbl_takes_only_those() {
    let mut job = job();
    job[1] = (Tool { spindle_rpm: 6000.0, ..tool() }, 1, contour(&tool(), &cut(2.0), &rect(20.0, 10.0), Side::On).unwrap(), 5.0);
    let g = program("Part", &steps(&job), Dialect::Iso, &Setup::default()).unwrap();
    assert_eq!((g.matches(" M6").count(), g.matches("M5\n").count()), (1, 1), "{g}");
    // Another speed is written even though the tool stays.
    assert_eq!(g.matches("S6000 M3").count(), 1);
    assert_eq!(g.matches("S8000 M3").count(), 2);
    let hobby = program("Part", &steps(&job), Dialect::Grbl, &Setup::default()).unwrap();
    assert!(!hobby.contains("M6") && !hobby.contains("G43") && hobby.trim_end().ends_with("M2"), "{hobby}");
    let refused = program("Part", &steps(&self::job()), Dialect::Grbl, &Setup::default()).unwrap_err().to_string();
    assert!(refused.contains("Operation 2") && refused.contains("one program per tool"), "{refused}");
}

#[test]
fn a_program_that_cannot_run_names_the_operation() {
    let job = job();
    let good = steps(&job);
    let refused = |change: &dyn Fn(&mut Vec<Step<'_>>), setup: &Setup, why: &str| {
        let mut s = good.clone();
        change(&mut s);
        let e = program("Part", &s, Dialect::Iso, setup).unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    };
    let any = Setup::default();
    refused(&|s| s.clear(), &any, "no operations");
    refused(&|s| *s = vec![s[0]; MAX_STEPS + 1], &any, "at most 200");
    refused(&|s| s[1].number = 0, &any, "Operation 2 (op): the tool number");
    refused(&|s| s[1].number = 1, &any, "T1 has diameter 4 here and diameter 6 before");
    refused(&|s| s[2].safe_z = f64::NAN, &any, "Operation 3 (op): the safe height");
    let shallow = Setup { wcs: 54, travel: Some(Travel { min: [-50.0, -50.0, -5.0], max: [100.0, 100.0, 50.0] }), ..Setup::default() };
    refused(&|_| {}, &shallow, "Operation 2 (op): The program reaches Z -6");
}

#[test]
fn a_rounded_tool_is_named_as_such_wherever_it_is_loaded() {
    let ball = Tool { corner: 3.0, ..tool() };
    let tp = drill(&ball, &cut(4.0), &[[1.0, 1.0]], 2.0).unwrap();
    assert!(post("p", &ball, &tp, 5.0, Dialect::Iso).contains("T1 M6 (diameter 6, corner radius 3)"));
    let step = |tool| Step { name: "op", tool, number: 4, path: &tp, safe_z: 5.0 };
    let flat = tool();
    let of = |steps: &[Step]| program("Part", steps, Dialect::Iso, &Setup::default());
    assert!(of(&[step(&ball)]).unwrap().contains("T4 M6 (diameter 6, corner radius 3)"));
    let clash = of(&[step(&ball), step(&flat)]).unwrap_err().to_string();
    assert!(clash.contains("T4 has diameter 6 here and diameter 6, corner radius 3 before"), "{clash}");
    let line = SheetLine { name: "op".into(), number: Some(4), tool: ball, depth: 4.0, length_mm: 1.0, seconds: 1.0 };
    assert!(setup_sheet("Part", &Setup::default(), None, &[line]).contains("Tool T4, 6 mm, corner radius 3 mm, spindle"));
}

#[test]
fn a_turned_part_is_named_in_the_program_and_on_the_sheet() {
    let of = |up: [f64; 3], x: [f64; 3]| Setup { turned: Some(Turned { up, x }), ..Setup::default() };
    let tp = drill(&tool(), &cut(4.0), &[[1.0, 1.0]], 2.0).unwrap();
    for (setup, said) in [
        (of([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]), "Part turned: Z+ is its Y-, X+ is its X+"),
        (of([0.0, 0.0, -1.0], [1.0, 0.0, 0.0]), "Part turned: Z+ is its Z-, X+ is its X+"),
        (of([0.6, 0.0, 0.8], [0.0, -1.0, 0.0]), "Part turned: Z+ is its 0.6 0 0.8, X+ is its Y-"),
    ] {
        let g = post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &setup).unwrap();
        assert!(g.contains(&format!("\n({said})\n")), "{g}");
        let sheet = setup_sheet("Bracket", &setup, None, &[]);
        assert!(sheet.contains(&format!("\n{said}\n")), "{sheet}");
    }
    // As it was modelled there is nothing to say.
    let upright = of([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    assert!(!post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &upright).unwrap().contains("turned"));
    assert!(!setup_sheet("Bracket", &upright, None, &[]).contains("turned"));
}

#[test]
fn a_simulation_nobody_waits_for_is_given_up() {
    // One long cut: it is given up in the middle of the move, not at its end.
    let moves = vec![Move::Rapid([0.0, 15.0, 5.0]), Move::Feed([0.0, 15.0, -1.0], 300.0), Move::Feed([50.0, 15.0, -1.0], 800.0)];
    let path = Toolpath { moves };
    let asked = std::cell::Cell::new(0);
    let wanted = || {
        asked.set(asked.get() + 1);
        asked.get() < 3
    };
    let mut sim = Simulation::new(&block(), 0.05).unwrap();
    assert_eq!(sim.run_while(&flat6(), &path, &wanted), Err(CamError::Stopped));
    assert_eq!(asked.get(), 3);
    let cut = sim.height_at(1.0, 15.0).unwrap() < 0.0;
    assert!(cut && sim.height_at(49.0, 15.0) == Some(0.0), "half cut");
}

/// The program's axes with the part as it was modelled, z 0 at `z0`.
fn upright_at(z0: f64) -> Placement {
    Placement { origin: [0.0, 0.0, z0], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] }
}

/// The same part rolled over about its X, z 0 at the height `z0` of the part.
fn underside_at(z0: f64) -> Placement {
    Placement { origin: [0.0, 0.0, z0], x: [1.0, 0.0, 0.0], y: [0.0, -1.0, 0.0], z: [0.0, 0.0, -1.0] }
}

fn kept(sim: &Simulation) -> std::sync::Arc<Simulation> {
    std::sync::Arc::new(sim.clone())
}

fn square_pocket(depth: f64, y: [f64; 2]) -> Toolpath {
    let cut = Cut { depth, step_down: 2.0, safe_z: 5.0, stepover: 0.4 };
    pocket(&tool(), &cut, &[[10.0, y[0]], [40.0, y[0]], [40.0, y[1]], [10.0, y[1]]], &[]).unwrap()
}

#[test]
fn a_part_turned_over_starts_from_what_the_first_setup_left() {
    // 50 x 30 x 20 block, its top at 20 in the part; 12 mm out of the top.
    let mut first = Simulation::new(&Stock { min: [0.0, 0.0], max: [50.0, 30.0], thickness: 20.0 }, 0.5).unwrap();
    let top = first.run(&flat6(), &square_pocket(12.0, [5.0, 25.0])).unwrap();
    // Turned over with z 0 at the part's underside, the block runs from y -30 to 0.
    let mut second = Simulation::after(&[(upright_at(20.0), kept(&first))], &underside_at(0.0), 0.5, &|| true).unwrap();
    assert_eq!(second.height_at(2.0, -15.0), Some(0.0), "the underside is whole");
    assert_eq!(second.height_at(25.0, -15.0), Some(0.0), "also under the pocket");
    // The same pocket from below, 12 mm deep, meets the first after 8 mm: the last 4 mm are air.
    let below = second.run(&flat6(), &square_pocket(12.0, [-25.0, -5.0])).unwrap();
    assert!((below.removed_mm3 / top.removed_mm3 - 8.0 / 12.0).abs() < 0.01, "{} of {}", below.removed_mm3, top.removed_mm3);
    assert_eq!((below.rapid_in_material, below.below_stock), (0, false));
    assert_eq!(second.height_at(25.0, -15.0), Some(-20.0), "nothing is left there, down to the table");
}

#[test]
fn a_setup_from_the_side_sees_the_steps_the_others_cut() {
    let mut first = Simulation::new(&Stock { min: [0.0, 0.0], max: [50.0, 30.0], thickness: 20.0 }, 0.5).unwrap();
    // A step 6 mm deep along the edge x = 50, from x = 40 (facing starts a tool's width before).
    let cut = Cut { depth: 6.0, step_down: 3.0, safe_z: 5.0, stepover: 0.4 };
    first.run(&flat6(), &facing(&tool(), &cut, [46.0, -5.0, 60.0, 35.0]).unwrap()).unwrap();
    let floor = first.height_at(47.0, 15.0).unwrap();
    assert_eq!(floor, -6.0);
    // X+ up: the program's x is the part's y, its y the part's z, z 0 at x = 50.
    let side = Placement { origin: [50.0, 0.0, 0.0], x: [0.0, 1.0, 0.0], y: [0.0, 0.0, 1.0], z: [1.0, 0.0, 0.0] };
    let left = Simulation::after(&[(upright_at(20.0), kept(&first))], &side, 0.5, &|| true).unwrap();
    assert_eq!(left.height_at(15.0, 7.0), Some(0.0), "below the step the side is where it was");
    let back = left.height_at(15.0, 17.0).unwrap();
    assert!((back + 10.0).abs() <= 0.5, "above it the side is 10 mm further in: {back}");
}

#[test]
fn a_block_taller_than_the_part_stands_above_zero_when_it_is_turned_over() {
    // 22 mm of block for a part 20 high: 2 mm more under it.
    let mut first = Simulation::new(&Stock { min: [0.0, 0.0], max: [50.0, 30.0], thickness: 22.0 }, 0.5).unwrap();
    first.run(&flat6(), &square_pocket(4.0, [5.0, 25.0])).unwrap();
    let mut second = Simulation::after(&[(upright_at(20.0), kept(&first))], &underside_at(0.0), 0.5, &|| true).unwrap();
    assert_eq!(second.height_at(25.0, -15.0), Some(2.0));
    // A rapid 1 mm over the part's underside runs through those 2 mm.
    let path = Toolpath { moves: vec![Move::Rapid([-10.0, -15.0, 1.0]), Move::Rapid([25.0, -15.0, 1.0])] };
    let crash = second.run(&flat6(), &path).unwrap();
    assert!(crash.rapid_in_material > 0 && crash.removed_mm3 > 0.0, "{crash:?}");
    // What is under it now is the pocket's rim, so the table is at -20 and a cut below that reaches it.
    let through = Toolpath { moves: vec![Move::Rapid([5.0, -2.0, 5.0]), Move::Feed([5.0, -2.0, -20.5], 100.0)] };
    assert!(second.run(&flat6(), &through).unwrap().below_stock);
}

#[test]
fn the_table_is_where_the_material_left_ends() {
    // The whole top is taken down 3 mm: turned over, the part rests 3 mm higher.
    let mut first = Simulation::new(&Stock { min: [0.0, 0.0], max: [50.0, 30.0], thickness: 20.0 }, 0.5).unwrap();
    let cut = Cut { depth: 3.0, step_down: 3.0, safe_z: 5.0, stepover: 0.4 };
    first.run(&flat6(), &facing(&tool(), &cut, [0.0, 0.0, 50.0, 30.0]).unwrap()).unwrap();
    let second = || Simulation::after(&[(upright_at(20.0), kept(&first))], &underside_at(0.0), 0.5, &|| true).unwrap();
    let hole = |z: f64| Toolpath { moves: vec![Move::Rapid([25.0, -15.0, 5.0]), Move::Feed([25.0, -15.0, z], 100.0)] };
    assert!(!second().run(&flat6(), &hole(-17.0)).unwrap().below_stock);
    assert!(second().run(&flat6(), &hole(-17.5)).unwrap().below_stock);
}

#[test]
fn what_is_left_after_setups_that_make_no_sense_is_refused() {
    let first = Simulation::new(&block(), 1.0).unwrap();
    assert!(Simulation::after(&[], &upright_at(0.0), 1.0, &|| true).is_err());
    let crooked = Placement { x: [1.0, 0.5, 0.0], ..upright_at(0.0) };
    assert!(Simulation::after(&[(crooked, kept(&first))], &upright_at(0.0), 1.0, &|| true).is_err());
    let nowhere = Placement { origin: [f64::NAN, 0.0, 0.0], ..upright_at(0.0) };
    assert!(Simulation::after(&[(upright_at(0.0), kept(&first))], &nowhere, 1.0, &|| true).is_err());
    assert!(Simulation::after(&[(upright_at(0.0), kept(&first))], &upright_at(0.0), 0.0, &|| true).is_err());
    assert_eq!(Simulation::after(&[(upright_at(0.0), kept(&first))], &upright_at(0.0), 1.0, &|| false).unwrap_err(), CamError::Stopped);
}

/// Boxes as one closed surface; a box inside another is a hollow in it.
#[derive(Default)]
struct Solid {
    points: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
}

impl Solid {
    fn of(boxes: &[([f64; 3], [f64; 3])]) -> Self {
        let mut s = Self::default();
        for (lo, hi) in boxes {
            let at = s.points.len() as u32;
            s.points.extend((0..8).map(|c| [0, 1, 2].map(|k| if c >> k & 1 == 0 { lo[k] } else { hi[k] })));
            for [a, b, c, d] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
                s.triangles.extend([[at + a, at + b, at + c], [at + a, at + c, at + d]]);
            }
        }
        s
    }

    fn surface(&self) -> Surface<'_> {
        Surface { points: &self.points, triangles: &self.triangles }
    }
}

/// The 50 x 30 x 20 block of the part in its coordinates, and what a first setup makes of it.
const WHOLE: ([f64; 3], [f64; 3]) = ([0.0, 0.0, 0.0], [50.0, 30.0, 20.0]);

fn milled(paths: &[Toolpath]) -> (Placement, std::sync::Arc<Simulation>) {
    let mut sim = Simulation::new(&Stock { min: [0.0, 0.0], max: [50.0, 30.0], thickness: 20.0 }, 0.25).unwrap();
    for path in paths {
        sim.run(&flat6(), path).unwrap();
    }
    (upright_at(20.0), std::sync::Arc::new(sim))
}

fn step(depth: f64) -> Toolpath {
    let cut = Cut { depth, step_down: 3.0, safe_z: 5.0, stepover: 0.4 };
    pocket(&tool(), &cut, &[[40.0, -10.0], [60.0, -10.0], [60.0, 40.0], [40.0, 40.0]], &[]).unwrap()
}

#[test]
fn a_part_cut_to_its_shape_differs_nowhere() {
    let done = milled(&[step(6.0)]);
    let floor = done.1.height_at(41.0, 15.0).unwrap();
    assert_eq!(floor, -6.0, "the step starts at x = 40");
    let part = Solid::of(&[WHOLE, ([40.0, 0.0, 14.0], [50.0, 30.0, 20.0])]);
    let f = finished(&[done], &part.surface(), &|| true).unwrap();
    assert_eq!((f.left_mm3, f.left_at, f.gouged_mm3, f.gouged_at, f.gouged_in), (0.0, None, 0.0, None, None));
    assert_eq!((f.tolerance_mm, f.outside_block), (0.25, false));
}

#[test]
fn what_is_still_to_cut_is_measured_and_found() {
    let part = Solid::of(&[WHOLE, ([10.0, 5.0, 8.0], [40.0, 25.0, 20.0])]);
    // Nothing cut: the whole pocket, less the skin that is within the tolerance.
    let f = finished(&[milled(&[])], &part.surface(), &|| true).unwrap();
    assert!((f.left_mm3 / (29.5 * 19.5 * 11.75) - 1.0).abs() < 0.03, "{}", f.left_mm3);
    assert_eq!(f.gouged_mm3, 0.0);
    // Cut with a round tool, only its square corners are left.
    let f = finished(&[milled(&[square_pocket(12.0, [5.0, 25.0])])], &part.surface(), &|| true).unwrap();
    let corners = (4.0 - std::f64::consts::PI) * 9.0 * 12.0;
    assert!(f.left_mm3 > 0.2 * corners && f.left_mm3 < corners, "{} of {corners}", f.left_mm3);
    let at = f.left_at.unwrap();
    assert!((at[0] - 25.0).abs() > 13.0 && (at[1] - 15.0).abs() > 8.0 && at[2] > 8.0 && at[2] < 20.0, "{at:?}");
    assert_eq!(f.gouged_mm3, 0.0);
}

#[test]
fn a_cut_into_the_part_is_found_with_the_setup_that_made_it() {
    let part = Solid::of(&[WHOLE, ([10.0, 5.0, 8.0], [40.0, 25.0, 20.0])]);
    // 2 mm deeper than the pocket.
    let deep = milled(&[square_pocket(14.0, [5.0, 25.0])]);
    let f = finished(&[deep], &part.surface(), &|| true).unwrap();
    assert!((f.gouged_mm3 / (30.0 * 20.0 * 1.75) - 1.0).abs() < 0.05, "{}", f.gouged_mm3);
    let at = f.gouged_at.unwrap();
    assert!(at[2] > 6.0 && at[2] < 8.0 && at[0] > 10.0 && at[0] < 40.0, "{at:?}");
    assert_eq!(f.gouged_in, Some(0));
    // The pocket right, then a slot 3 mm deep in the underside, which the part does not have.
    let first = milled(&[square_pocket(12.0, [5.0, 25.0])]);
    let mut second = Simulation::after(std::slice::from_ref(&first), &underside_at(0.0), 0.25, &|| true).unwrap();
    second.run(&flat6(), &square_pocket(3.0, [-20.0, -10.0])).unwrap();
    let f = finished(&[first, (underside_at(0.0), kept(&second))], &part.surface(), &|| true).unwrap();
    assert!((f.gouged_mm3 / (30.0 * 10.0 * 2.75) - 1.0).abs() < 0.05, "{}", f.gouged_mm3);
    assert!(f.gouged_at.unwrap()[2] < 3.0);
    assert_eq!(f.gouged_in, Some(1));
}

#[test]
fn a_part_that_does_not_fit_the_block_is_said() {
    let taller = Solid::of(&[([0.0, 0.0, 0.0], [50.0, 30.0, 21.0])]);
    assert!(finished(&[milled(&[])], &taller.surface(), &|| true).unwrap().outside_block);
    let wider = Solid::of(&[([-1.0, 0.0, 0.0], [50.0, 30.0, 20.0])]);
    assert!(finished(&[milled(&[])], &wider.surface(), &|| true).unwrap().outside_block);
}

#[test]
fn a_part_that_is_no_solid_is_refused() {
    let whole = Solid::of(&[WHOLE]);
    let one = [milled(&[])];
    let refused = |points: &[[f64; 3]], triangles: &[[u32; 3]]| finished(&one, &Surface { points, triangles }, &|| true).unwrap_err().to_string();
    assert!(refused(&whole.points, &whole.triangles[2..]).contains("closed"), "a lid is missing");
    assert!(refused(&whole.points, &[]).contains("closed"));
    assert!(refused(&whole.points, &[[0, 1, 99]]).contains("point"));
    assert!(refused(&[[f64::NAN; 3]; 3], &[[0, 1, 2]]).contains("point"));
    assert!(finished(&[], &whole.surface(), &|| true).is_err());
    assert_eq!(finished(&one, &whole.surface(), &|| false).unwrap_err(), CamError::Stopped);
}

/// A flat outline drawn along `through` from `from` to `to`; the outline's plane has `u` and `v`.
fn prism(outline: &[P], axes: [usize; 3], ends: [f64; 2]) -> Solid {
    let n = outline.len() as u32;
    let mut s = Solid::default();
    for end in ends {
        s.points.extend(outline.iter().map(|p| {
            let mut at = [0.0; 3];
            (at[axes[0]], at[axes[1]], at[axes[2]]) = (p[0], p[1], end);
            at
        }));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        s.triangles.extend([[i, j, n + j], [i, n + j, n + i]]);
        if i > 1 {
            s.triangles.extend([[0, i, i - 1], [n, n + i - 1, n + i]]);
        }
    }
    s
}

#[test]
fn round_walls_and_slanted_faces_are_not_taken_for_errors() {
    // A hole 11 mm across through the block, bored a hair deeper than it.
    let circle: Vec<P> =
        (0..96).map(|i| (i as f64 * std::f64::consts::TAU / 96.0).sin_cos()).map(|(s, c)| [25.0 + 5.5 * c, 15.0 + 5.5 * s]).collect();
    let mut part = Solid::of(&[WHOLE]);
    let hole = prism(&circle, [0, 1, 2], [0.0, 20.0]);
    let at = part.points.len() as u32;
    part.points.extend(hole.points);
    part.triangles.extend(hole.triangles.iter().map(|t| t.map(|i| i + at)));
    let cut = Cut { depth: 20.2, step_down: 2.0, safe_z: 5.0, stepover: 0.4 };
    let bored = milled(&[bore(&tool(), &cut, [25.0, 15.0], 11.0).unwrap()]);
    let f = finished(&[bored], &part.surface(), &|| true).unwrap();
    assert_eq!((f.left_mm3, f.gouged_mm3), (0.0, 0.0), "{f:?}");

    // The edge at x = 50 taken off at 35 degrees, by a setup that holds the part turned that far.
    let (s, c) = 35.0_f64.to_radians().sin_cos();
    let profile = [[0.0, 0.0], [50.0, 0.0], [50.0, 10.0], [50.0 - 10.0 * c / s, 20.0], [0.0, 20.0]];
    let part = prism(&profile, [0, 2, 1], [0.0, 30.0]);
    let turned = |more: f64| Placement { origin: [50.0 + more * s, 0.0, 10.0 + more * c], x: [c, 0.0, -s], y: [0.0, 1.0, 0.0], z: [s, 0.0, c] };
    let first = milled(&[]);
    let slope = |depth: f64| {
        let mut sim = Simulation::after(std::slice::from_ref(&first), &turned(2.0), 0.25, &|| true).unwrap();
        let cut = Cut { depth, step_down: 2.0, safe_z: 9.0, stepover: 0.4 };
        let all = [[-40.0, -10.0], [10.0, -10.0], [10.0, 40.0], [-40.0, 40.0]];
        sim.run(&flat6(), &pocket(&tool(), &cut, &all, &[]).unwrap()).unwrap();
        finished(&[first.clone(), (turned(2.0), kept(&sim))], &part.surface(), &|| true).unwrap()
    };
    let f = slope(2.0);
    assert_eq!((f.left_mm3, f.gouged_mm3), (0.0, 0.0), "{f:?}");
    let f = slope(3.0);
    assert!(f.gouged_mm3 > 100.0 && f.gouged_in == Some(1), "{f:?}");
    assert!(slope(1.0).left_mm3 > 100.0);
}
