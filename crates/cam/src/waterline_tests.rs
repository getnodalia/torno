// SPDX-License-Identifier: MIT OR Apache-2.0
use super::super::tests::{cut, deepest, how, scene, slab, surface, tool};
use crate::drop::Drop;
use crate::offset::seg_dist;
use crate::*;

fn feeds(path: &Toolpath) -> Vec<[[f64; 3]; 2]> {
    path.moves.windows(2).filter(|m| matches!(m[1], Move::Feed(..))).map(|m| [m[0].end(), m[1].end()]).collect()
}

fn lifts(path: &Toolpath) -> usize {
    path.moves.windows(2).filter(|m| matches!(m[1], Move::Rapid(_)) && m[0].end()[2] < m[1].end()[2]).count()
}

/// How wide the free place is, across its narrowest, at the best of the places round `at`.
fn widest(free: &dyn Fn(P) -> bool, at: P) -> f64 {
    let to = |p: P, turn: f64, far: f64| [p[0] + far * turn.cos(), p[1] + far * turn.sin()];
    let turns = |n: usize| (0..n).map(move |k| std::f64::consts::TAU * k as f64 / n as f64);
    let reach = |p: P, turn: f64| (1..100).map(|m| m as f64 * 0.01).find(|far| !free(to(p, turn, *far))).unwrap_or(1.0);
    let across = |p: P| turns(64).take(32).map(|t| reach(p, t) + reach(p, t + std::f64::consts::PI)).fold(f64::INFINITY, f64::min);
    let round = turns(32).flat_map(|t| [0.05, 0.1, 0.15].map(|far| to(at, t, far)));
    round.filter(|p| free(*p)).map(across).fold(0.0, f64::max)
}

#[test]
fn the_tool_goes_all_round_a_block_and_down_to_the_next_level_without_lifting() {
    let mut mesh = (Vec::new(), Vec::new());
    slab([0.0, 0.0, -8.0], [30.0, 20.0, 0.0], &mut mesh);
    for (entry, laps) in [(Entry::Plunge, 0.0), (Entry::Ramp(5.0), 0.3)] {
        let path = waterline(&tool(0.0), &cut(8.0), &Levels { entry, ..how() }, &surface(&mesh), &|| true).unwrap();
        assert_eq!(lifts(&path), 1, "{entry:?}");
        assert_eq!(path.min_z(), Some(-8.0));
        // Four levels, each once round at the tool's radius, and what the ramps take.
        let round = 100.0 + std::f64::consts::TAU * 3.0;
        for z in [-2.0, -4.0, -6.0, -8.0] {
            let at: f64 = feeds(&path)
                .iter()
                .filter(|[a, b]| a[2] == z && b[2] == z)
                .map(|[a, b]| {
                    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                    let off = [(0, 30.0), (1, 20.0)].map(|(k, far): (usize, f64)| (-mid[k]).max(mid[k] - far).max(0.0));
                    assert!((off[0].hypot(off[1]) - 3.0).abs() < 0.01, "{mid:?}");
                    // The block stays on its right.
                    assert!((b[0] - a[0]) * (10.0 - mid[1]) - (b[1] - a[1]) * (15.0 - mid[0]) < 1e-3, "{a:?} {b:?}");
                    (b[0] - a[0]).hypot(b[1] - a[1])
                })
                .sum();
            assert!(at > round * 0.999 && at < round * (1.01 + laps), "{entry:?} {z}: {at} of {round}");
        }
    }
}

#[test]
fn a_wall_that_leaves_the_area_is_followed_out_and_back() {
    let mut mesh = (Vec::new(), Vec::new());
    slab([0.0, 0.0, -8.0], [30.0, 20.0, 0.0], &mut mesh);
    let area = [-5.0, 4.0, 15.0, 16.0];
    let path = waterline(&tool(0.0), &cut(8.0), &Levels { area: Some(area), ..how() }, &surface(&mesh), &|| true).unwrap();
    assert_eq!(lifts(&path), 1);
    let ways: Vec<f64> = feeds(&path).iter().filter(|[a, b]| a[2] == b[2]).map(|[a, b]| b[1] - a[1]).collect();
    assert_eq!(ways.iter().filter(|d| d.abs() > 1.0).count(), 4);
    assert!(ways.iter().filter(|d| d.abs() > 1.0).zip([1.0, -1.0, 1.0, -1.0]).all(|(d, s)| d * s > 11.9), "{ways:?}");
    // Where there is nothing but floor there is nothing to follow.
    let none = waterline(&tool(0.0), &cut(8.0), &Levels { area: Some([-9.0, 4.0, -5.0, 16.0]), ..how() }, &surface(&mesh), &|| true);
    assert!(none.unwrap_err().to_string().contains("walls"));
}

#[test]
fn it_keeps_out_of_the_part_and_of_what_is_to_stay() {
    let mesh = scene();
    for corner in [0.0, 1.0, 3.0] {
        for leave in [0.0, 0.4] {
            for entry in [Entry::Plunge, Entry::Ramp(3.0)] {
                let how = Levels { leave, entry, ..how() };
                let path = waterline(&tool(corner), &cut(10.0), &how, &surface(&mesh), &|| true).unwrap();
                let deep = deepest(&path, &mesh, corner, leave);
                assert!(deep <= 0.0055, "{corner} {leave} {entry:?}: {deep}");
            }
        }
    }
    let how = how();
    assert_eq!(waterline(&tool(0.0), &cut(10.0), &how, &surface(&mesh), &|| false), Err(CamError::Stopped));
}

#[test]
fn random_shapes_are_followed_wherever_they_end_the_level() {
    let mut seed = 11_u64;
    let mut next = |low: f64, high: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((seed >> 40) as f64 / (1_u64 << 24) as f64)
    };
    let (mut tried, mut missed) = (0, 0);
    for n in 0..30 {
        let points: Vec<[f64; 3]> = (0..15).map(|_| [next(-12.0, 12.0), next(-12.0, 12.0), next(-9.0, 0.0)]).collect();
        let mesh = (points, (0..5).map(|k| [3 * k, 3 * k + 1, 3 * k + 2]).collect::<Vec<[u32; 3]>>());
        let corner = [0.0, 3.0, 0.4, 1.0][n % 4];
        let cut = Cut { step_down: next(1.0, 4.0), ..cut(8.0) };
        let entry = if n % 3 == 0 { Entry::Ramp(next(1.0, 20.0)) } else { Entry::Plunge };
        let how = Levels { leave: [0.0, 0.3][n % 2], entry, area: (n % 5 == 0).then_some([-9.0, -14.0, 11.0, 8.0]) };
        let Ok(path) = waterline(&tool(corner), &cut, &how, &surface(&mesh), &|| true) else { continue };
        let deep = deepest(&path, &mesh, corner, how.leave);
        assert!(deep <= 0.0055, "{n}: {deep}, corner {corner}, {cut:?}, {how:?}");
        // From a place clear at the last level to one that is not, the path runs where that changes.
        let drop = Drop::new(&surface(&mesh), 3.0 + how.leave, corner + how.leave, &|| true).unwrap();
        let free = |p: P| drop.at(p).is_none_or(|z| z + how.leave <= -8.0);
        let last: Vec<_> = feeds(&path).into_iter().filter(|[a, b]| a[2] == -8.0 && b[2] == -8.0).collect();
        for _ in 0..200 {
            let (mut a, mut b) = ([next(-9.0, 11.0), next(-12.0, 8.0)], [next(-9.0, 11.0), next(-12.0, 8.0)]);
            if !free(a) || free(b) {
                continue;
            }
            for _ in 0..30 {
                let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                if free(m) { a = m } else { b = m }
            }
            let far = last.iter().map(|[p, q]| seg_dist(a, [p[0], p[1]], [q[0], q[1]])).fold(f64::INFINITY, f64::min);
            tried += 1;
            // A passage narrower than a square of the grid is across may be passed by.
            missed += usize::from(far > 0.02 && widest(&free, a) > 0.54);
        }
    }
    assert!(tried > 500, "{tried}");
    assert_eq!(missed, 0, "of {tried}");
}
