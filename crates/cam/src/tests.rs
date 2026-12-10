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
