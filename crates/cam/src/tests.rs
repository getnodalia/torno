// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::*;

fn tool() -> Tool {
    Tool { diameter: 6.0, feed: 800.0, plunge_feed: 300.0, spindle_rpm: 8000.0 }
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
    let g = post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &Setup { wcs: 55, travel: None }).unwrap();
    assert!(g.contains("\nG55\n"), "{g}");
    assert!(post("p", &tool(), &tp, 5.0, Dialect::Iso).contains("\nG54\n"));
    let small = Setup { wcs: 54, travel: Some(Travel { min: [0.0, 0.0, -10.0], max: [15.0, 100.0, 10.0] }) };
    let e = post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &small).unwrap_err();
    assert!(e.to_string().contains('X'), "{e}");
    assert!(post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &Setup { wcs: 60, travel: None }).is_err());
    assert!(post_with("p", &tool(), &tp, 5.0, Dialect::Iso, &Setup { wcs: 53, travel: None }).is_err());
    // An arc's bulge counts, not only its end points.
    let t = Tool { diameter: 6.0, ..tool() };
    let bored = bore(&t, &cut(2.0), [10.0, 10.0], 10.0).unwrap();
    let tight = Setup { wcs: 54, travel: Some(Travel { min: [7.0, 0.0, -10.0], max: [13.0, 11.5, 10.0] }) };
    let e = post_with("b", &t, &bored, 5.0, Dialect::Iso, &tight).unwrap_err();
    assert!(e.to_string().contains('Y'), "only the arc's bulge leaves the box: {e}");
    let roomy = Setup { wcs: 54, travel: Some(Travel { min: [7.0, 0.0, -10.0], max: [13.0, 12.5, 10.0] }) };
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
    let line = SheetLine { name: "Pocket (1)".to_string(), tool: tool(), depth: 4.0, length_mm: 321.0, seconds: 75.0 };
    let s = setup_sheet("Bracket", &Setup { wcs: 54, travel: None }, Some([80.0, 60.0, 12.0]), std::slice::from_ref(&line));
    for want in ["Bracket", "G54", "80 x 60 x 12", "Pocket (1)", "6 mm", "8000", "800", "1 min 15 s", "321"] {
        assert!(s.contains(want), "missing `{want}` in\n{s}");
    }
    assert!(!s.contains("NaN"));
    let empty = setup_sheet("Nothing", &Setup::default(), None, &[]);
    assert!(empty.contains("No operations"));
}
