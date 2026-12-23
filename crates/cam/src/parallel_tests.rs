// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::drop::Drop;
use crate::*;

type Mesh = (Vec<[f64; 3]>, Vec<[u32; 3]>);

const CELL: f64 = 0.25;

fn tool() -> Tool {
    Tool { diameter: 6.0, feed: 800.0, plunge_feed: 300.0, spindle_rpm: 8000.0, corner: 0.0 }
}

fn cut(depth: f64) -> Cut {
    Cut { depth, step_down: 2.0, safe_z: 5.0, stepover: 0.1 }
}

fn ball() -> Tool {
    Tool { corner: 3.0, ..tool() }
}

fn over() -> Parallel {
    Parallel::default()
}

fn go() -> impl Fn() -> bool {
    || true
}

/// A closed box.
fn slab(low: [f64; 3], high: [f64; 3], (points, triangles): &mut Mesh) {
    let base = points.len() as u32;
    points.extend((0..8).map(|n| [0, 1, 2].map(|k| if n >> k & 1 == 1 { high[k] } else { low[k] })));
    for [a, b, c, d] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
        triangles.extend([[a, b, c], [a, c, d]].map(|t: [u32; 3]| t.map(|v| v + base)));
    }
}

/// A dome of radius 12 whose top is at `z = 0`, on a plate 40 x 40 with its top at `z = -9`.
fn dome() -> Mesh {
    let mut mesh = Mesh::default();
    slab([-20.0, -20.0, -12.0], [20.0, 20.0, -9.0], &mut mesh);
    let (rings, around) = (90, 180);
    let base = mesh.0.len() as u32;
    for i in 0..=rings {
        let up = std::f64::consts::FRAC_PI_2 * i as f64 / rings as f64;
        for j in 0..around {
            let a = std::f64::consts::TAU * j as f64 / around as f64;
            mesh.0.push([12.0 * up.sin() * a.cos(), 12.0 * up.sin() * a.sin(), 12.0 * up.cos() - 12.0]);
        }
    }
    for i in 0..rings {
        for j in 0..around {
            let at = |i: u32, j: u32| base + i * around + j % around;
            mesh.1.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            mesh.1.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    mesh
}

/// The dome's own height.
fn dome_at(p: P) -> f64 {
    let r2 = p[0] * p[0] + p[1] * p[1];
    if r2 < 144.0 { ((144.0 - r2).sqrt() - 12.0).max(-9.0) } else { -9.0 }
}

fn surface(mesh: &Mesh) -> Surface<'_> {
    Surface { points: &mesh.0, triangles: &mesh.1 }
}

/// What the path leaves of a block round the 40 x 40 plate, with nothing hit at the rapid rate.
fn cut_out(cutter: Cutter, path: &Toolpath) -> Simulation {
    let mut sim = Simulation::new(&Stock { min: [-20.0, -20.0], max: [20.0, 20.0], thickness: 12.0 }, CELL).unwrap();
    let report = sim.run(&cutter, path).unwrap();
    assert_eq!(report.rapid_in_material, 0);
    sim
}

const BALL: Cutter = Cutter::Round { diameter: 6.0, corner: 3.0 };

/// How high the cutter's surface is over its tip at `r`.
fn profile(radius: f64, corner: f64, r: f64) -> f64 {
    let over = (r - (radius - corner)).max(0.0);
    corner - (corner * corner - over * over).max(0.0).sqrt()
}

#[test]
fn a_cutter_comes_to_rest_on_the_highest_point_of_the_triangles_under_it() {
    let mut seed = 11_u64;
    let mut next = |low: f64, high: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((seed >> 40) as f64 / (1_u64 << 24) as f64)
    };
    for n in 0..120 {
        let points: Vec<[f64; 3]> = (0..6).map(|_| [next(-8.0, 8.0), next(-8.0, 8.0), next(-6.0, 0.0)]).collect();
        let triangles = [[0, 1, 2], [3, 5, 4]];
        let (radius, corner) = (3.0, [0.0, 1.0, 3.0][n % 3]);
        let drop = Drop::new(&Surface { points: &points, triangles: &triangles }, radius, corner, &go()).unwrap();
        let p = [next(-6.0, 6.0), next(-6.0, 6.0)];
        // Every point of a fine grid over the triangles, by the definition.
        let (mut best, grid) = (f64::NEG_INFINITY, 400);
        for t in triangles {
            let [a, b, c] = t.map(|k| points[k as usize]);
            for i in 0..=grid {
                for j in 0..=grid - i {
                    let (u, v) = (i as f64 / grid as f64, j as f64 / grid as f64);
                    let q = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * u + (c[k] - a[k]) * v);
                    let r = (q[0] - p[0]).hypot(q[1] - p[1]);
                    if r <= radius {
                        best = best.max(q[2] - profile(radius, corner, r));
                    }
                }
            }
        }
        match drop.at(p) {
            // The grid can only miss the highest point, by a little.
            Some(z) => assert!(z >= best - 1e-9 && (best < -50.0 || z <= best + 0.35), "{n}: {z} against {best}"),
            None => assert!(best < -50.0, "{n}: nothing found, {best} there"),
        }
    }
}

#[test]
fn a_ball_rests_on_a_sphere_a_slope_and_an_edge_where_geometry_says() {
    let mesh = dome();
    let drop = Drop::new(&surface(&mesh), 3.0, 3.0, &go()).unwrap();
    for d in [0.0, 2.0, 5.0, 8.0] {
        let z = drop.at([d, 0.0]).unwrap();
        let exact = (225.0_f64 - d * d).sqrt() - 3.0 - 12.0;
        assert!((z - exact).abs() < 3e-3, "{d}: {z} {exact}");
    }
    // 45 degrees: the ball's tip hangs r (√2 - 1) over the slope.
    let slope = (vec![[-50.0, -50.0, -50.0], [50.0, -50.0, 50.0], [50.0, 50.0, 50.0], [-50.0, 50.0, -50.0]], vec![[0, 1, 2], [0, 2, 3]]);
    let at = |corner: f64| Drop::new(&surface(&slope), 3.0, corner, &go()).unwrap().at([1.0, 2.0]).unwrap();
    let root = 2.0_f64.sqrt();
    assert!((at(3.0) - (1.0 + 3.0 * (root - 1.0))).abs() < 1e-9);
    assert!((at(0.0) - 4.0).abs() < 1e-9);
    assert!((at(1.0) - (1.0 + 2.0 + (root - 1.0))).abs() < 1e-9);
    assert_eq!(drop.at([60.0, 0.0]), None);
}

#[test]
fn a_dome_is_finished_to_the_ridges_between_the_passes() {
    let mesh = dome();
    for direction in [0.0, 90.0, 30.0] {
        let path = parallel(&ball(), &cut(9.0), &Parallel { direction, ..over() }, &surface(&mesh), &go()).unwrap();
        let sim = cut_out(BALL, &path);
        let found = sim.compare(&dome_at, 0.05);
        assert_eq!(found.overcut_cells, 0, "{direction}: {found:?}");
        // All that stays is what a ball can't reach: the corner where the dome meets the plate.
        for i in 0..160 {
            for j in 0..160 {
                let p = [-20.0 + (i as f64 + 0.5) * CELL, -20.0 + (j as f64 + 0.5) * CELL];
                let (r, h) = (p[0].hypot(p[1]), sim.height_at(p[0], p[1]).unwrap());
                if r < 10.0 || r > 15.5 {
                    assert!(h - dome_at(p) < 0.12, "{direction}: {p:?} {h} over {}", dome_at(p));
                }
            }
        }
    }
}

#[test]
fn it_goes_down_in_steps_and_never_cuts_deeper_than_one() {
    let mesh = dome();
    let path = parallel(&ball(), &Cut { stepover: 0.3, ..cut(9.0) }, &over(), &surface(&mesh), &go()).unwrap();
    let mut sim = Simulation::new(&Stock { min: [-24.0, -24.0], max: [24.0, 24.0], thickness: 12.0 }, CELL).unwrap();
    let mut deepest = 0.0_f64;
    for pair in path.moves.windows(2) {
        if let Move::Feed(to, feed) = pair[1] {
            let from = pair[0].end();
            for p in [to, [0, 1, 2].map(|k| (from[k] + to[k]) / 2.0)] {
                deepest = deepest.max(sim.height_at(p[0], p[1]).unwrap() - p[2]);
            }
            let (along, down) = ((to[0] - from[0]).hypot(to[1] - from[1]), from[2] - to[2]);
            assert_eq!(feed, if down > along { 300.0 } else { 800.0 });
            sim.run(&BALL, &Toolpath { moves: pair.iter().map(|m| Move::Feed(m.end(), 1.0)).collect() }).unwrap();
        }
    }
    assert!(deepest > 1.5 && deepest < 2.0 + 0.15, "{deepest}");
    assert!((path.min_z().unwrap() + 9.0).abs() < 1e-9);
}

#[test]
fn a_flat_tool_keeps_its_radius_from_a_wall_and_stays_out_of_what_hangs_over() {
    // A plate, a post on it, and a wider cap on the post.
    let mut mesh = Mesh::default();
    slab([-20.0, -20.0, -12.0], [20.0, 20.0, -9.0], &mut mesh);
    slab([-3.0, -3.0, -9.0], [3.0, 3.0, -4.0], &mut mesh);
    slab([-7.0, -5.0, -4.0], [7.0, 5.0, 0.0], &mut mesh);
    let path = parallel(&tool(), &cut(9.0), &over(), &surface(&mesh), &go()).unwrap();
    let sim = cut_out(Cutter::Flat { diameter: 6.0 }, &path);
    let target = |p: P| if p[0].abs() < 7.0 && p[1].abs() < 5.0 { 0.0 } else { -9.0 };
    let found = sim.compare(&target, 0.02);
    assert_eq!(found.overcut_cells, 0, "{found:?}");
    assert!(found.residual_mm3 < 1.0, "{found:?}");
}

#[test]
fn what_is_to_be_left_stays_all_round() {
    let mesh = dome();
    let path = parallel(&ball(), &cut(9.0), &Parallel { leave: 0.5, ..over() }, &surface(&mesh), &go()).unwrap();
    let sim = cut_out(BALL, &path);
    // The middles of cells: on the dome, half a millimetre out from it; on the plate, over it. The
    // dome's top is the stock's, so there is nothing there to leave.
    let out = |x: f64| (12.5_f64 * 12.5 - x * x - 0.125 * 0.125).sqrt() - 12.0;
    for (x, exact) in [(0.125, 0.0), (6.125, out(6.125)), (9.125, out(9.125)), (18.125, -8.5)] {
        let h = sim.height_at(x, 0.125).unwrap();
        assert!(h > exact - 0.02 && h < exact + 0.12, "{x}: {h} for {exact}");
    }
}

#[test]
fn only_the_area_asked_for_is_cut() {
    let mesh = dome();
    let how = Parallel { area: Some([0.0, -20.0, 20.0, 20.0]), ..over() };
    let path = parallel(&ball(), &cut(9.0), &how, &surface(&mesh), &go()).unwrap();
    assert!(path.moves.iter().all(|m| m.end()[0] > -1e-9));
    let sim = cut_out(BALL, &path);
    assert_eq!(sim.height_at(-10.0, 15.0), Some(0.0));
    assert!((sim.height_at(10.0, 15.0).unwrap() + 9.0).abs() < 0.05);
}

#[test]
fn what_cannot_be_milled_is_refused() {
    let mesh = dome();
    let run = |how: Parallel, cut: Cut, part: &Surface| parallel(&ball(), &cut, &how, part, &go());
    for corner in [3.1, -1.0, f64::NAN] {
        assert!(parallel(&Tool { corner, ..tool() }, &cut(9.0), &over(), &surface(&mesh), &go()).is_err());
    }
    assert!(run(Parallel { direction: f64::NAN, ..over() }, cut(9.0), &surface(&mesh)).is_err());
    assert!(run(Parallel { leave: -0.1, ..over() }, cut(9.0), &surface(&mesh)).is_err());
    assert!(run(Parallel { area: Some([5.0, 0.0, 1.0, 9.0]), ..over() }, cut(9.0), &surface(&mesh)).is_err());
    assert!(run(over(), cut(9.0), &Surface { points: &[], triangles: &[] }).is_err());
    assert!(run(over(), cut(9.0), &Surface { points: &mesh.0, triangles: &[[0, 1, 9_000_000]] }).is_err());
    assert!(run(over(), cut(9.0), &Surface { points: &[[0.0; 3], [f64::NAN; 3], [1.0; 3]], triangles: &[[0, 1, 2]] }).is_err());
    assert!(matches!(run(over(), Cut { stepover: 1e-7, ..cut(9.0) }, &surface(&mesh)), Err(CamError::TooLarge(_))));
    // Taller than the tool travels.
    let tall: Vec<[f64; 3]> = mesh.0.iter().map(|p| [p[0], p[1], p[2] + 7.0]).collect();
    assert!(matches!(run(over(), cut(2.0), &Surface { points: &tall, triangles: &mesh.1 }), Err(CamError::Unsupported(_))));
    assert_eq!(parallel(&ball(), &cut(9.0), &over(), &surface(&mesh), &|| false), Err(CamError::Stopped));
}

#[test]
fn the_ridge_between_two_passes_is_that_of_the_cutter() {
    assert!((scallop(&Tool { corner: 3.0, ..tool() }, 1.2) - (3.0 - (9.0_f64 - 0.36).sqrt())).abs() < 1e-12);
    assert_eq!(scallop(&Tool { corner: 0.0, ..tool() }, 1.2), 0.0);
    assert_eq!(scallop(&Tool { corner: 1.0, ..tool() }, 1.2), 0.0);
    assert!((scallop(&Tool { corner: 1.0, ..tool() }, 5.0) - (1.0 - 0.75_f64.sqrt())).abs() < 1e-12);
}

#[test]
fn a_round_cutter_leaves_its_own_shape() {
    let mut sim = Simulation::new(&Stock { min: [0.0, 0.0], max: [20.0, 20.0], thickness: 10.0 }, 0.1).unwrap();
    let path = Toolpath { moves: vec![Move::Rapid([10.05, 10.05, 5.0]), Move::Feed([10.05, 10.05, -4.0], 100.0)] };
    sim.run(&Cutter::Round { diameter: 6.0, corner: 1.0 }, &path).unwrap();
    assert_eq!(sim.height_at(11.05, 10.05), Some(-4.0));
    assert!((sim.height_at(12.55, 10.05).unwrap() - (-4.0 + 1.0 - 0.75_f64.sqrt())).abs() < 1e-6);
    assert_eq!(sim.height_at(13.35, 10.05), Some(0.0));
    let bad = Cutter::Round { diameter: 6.0, corner: 3.5 };
    assert!(sim.run(&bad, &path).is_err());
}

#[test]
fn the_moves_stay_within_the_tolerance_of_the_surface_all_along() {
    let mut seed = 5_u64;
    let mut next = |low: f64, high: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((seed >> 40) as f64 / (1_u64 << 24) as f64)
    };
    for n in 0..100 {
        // Spikes, fins and slopes of any size over a floor.
        let mut mesh = Mesh::default();
        slab([-10.0, -10.0, -12.0], [10.0, 10.0, -9.0], &mut mesh);
        for _ in 0..12 {
            let (at, size) = ([next(-9.0, 9.0), next(-9.0, 9.0)], next(0.05, 6.0));
            let base = mesh.0.len() as u32;
            mesh.0.extend((0..3).map(|_| [at[0] + next(-size, size), at[1] + next(-size, size), next(-9.0, 0.0)]));
            mesh.1.push([base, base + 1, base + 2]);
        }
        let cutter = Tool { corner: [0.0, 0.4, 1.0, 3.0][n % 4], ..tool() };
        let how = Parallel { direction: next(0.0, 180.0), ..over() };
        let path = parallel(&cutter, &Cut { step_down: 12.0, ..cut(12.0) }, &how, &surface(&mesh), &go()).unwrap();
        let drop = Drop::new(&surface(&mesh), 3.0, cutter.corner, &go()).unwrap();
        let mut from: Option<[f64; 3]> = None;
        for m in &path.moves {
            let to = m.end();
            if let (Move::Feed { .. }, Some(a)) = (m, from) {
                let len = (to[0] - a[0]).hypot(to[1] - a[1]);
                // Twice the tolerance: once for the places between those tried, once for the ones left out.
                for i in 0..=(len / 0.005).ceil() as usize {
                    let t = i as f64 / (len / 0.005).ceil().max(1.0);
                    let p = [0, 1, 2].map(|k| a[k] + (to[k] - a[k]) * t);
                    let under = |[x, y]: P| drop.at([p[0] + x, p[1] + y]).unwrap_or(-12.0).max(-12.0) - p[2];
                    // Under it, beside a wall it is how far into its side that counts.
                    if under([0.0; 2]) <= 0.0101 {
                        continue;
                    }
                    let free = (0..32)
                        .map(|k| (k as f64 / 16.0 * std::f64::consts::PI).sin_cos())
                        .any(|(sin, cos)| [0.002, 0.005, 0.01, 0.015].iter().any(|r| under([r * cos, r * sin]) <= 0.0101));
                    assert!(free, "{n}: {p:?} on the way to {to:?} is {} under", under([0.0; 2]));
                }
            }
            from = Some(to);
        }
    }
}
