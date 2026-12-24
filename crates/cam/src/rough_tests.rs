// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::drop::Drop;
use crate::*;

pub(super) type Mesh = (Vec<[f64; 3]>, Vec<[u32; 3]>);

const CELL: f64 = 0.25;

pub(super) fn tool(corner: f64) -> Tool {
    Tool { diameter: 6.0, feed: 800.0, plunge_feed: 300.0, spindle_rpm: 8000.0, corner }
}

pub(super) fn cut(depth: f64) -> Cut {
    Cut { depth, step_down: 2.0, safe_z: 5.0, stepover: 0.4 }
}

pub(super) fn how() -> Levels {
    Levels { leave: 0.0, area: None, entry: Entry::Plunge }
}

pub(super) fn slab(low: [f64; 3], high: [f64; 3], (points, triangles): &mut Mesh) {
    let base = points.len() as u32;
    points.extend((0..8).map(|n| [0, 1, 2].map(|k| if n >> k & 1 == 1 { high[k] } else { low[k] })));
    for [a, b, c, d] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
        triangles.extend([[a, b, c], [a, c, d]].map(|t: [u32; 3]| t.map(|v| v + base)));
    }
}

/// A cone from `z = 0` down to a circle of radius `r` at `z = -h`.
fn cone(at: P, r: f64, h: f64, (points, triangles): &mut Mesh) {
    let (base, around) = (points.len() as u32, 120);
    points.push([at[0], at[1], 0.0]);
    points.extend((0..around).map(|n| {
        let a = std::f64::consts::TAU * n as f64 / around as f64;
        [at[0] + r * a.cos(), at[1] + r * a.sin(), -h]
    }));
    triangles.extend((0..around).map(|n| [base, base + 1 + n, base + 1 + (n + 1) % around]));
}

/// A plate 60 x 40 at `z = -10` with a wall round a corner, a block with a shelf, and a cone.
pub(super) fn scene() -> Mesh {
    let mut mesh = Mesh::default();
    slab([-30.0, -20.0, -14.0], [30.0, 20.0, -10.0], &mut mesh);
    slab([-30.0, 10.0, -12.0], [-5.0, 20.0, 0.0], &mut mesh);
    slab([-30.0, -20.0, -12.0], [-22.0, 20.0, 0.0], &mut mesh);
    slab([5.0, 0.0, -12.0], [20.0, 12.0, -3.3], &mut mesh);
    cone([0.0, -10.0], 6.0, 10.0, &mut mesh);
    mesh
}

pub(super) fn surface(mesh: &Mesh) -> Surface<'_> {
    Surface { points: &mesh.0, triangles: &mesh.1 }
}

fn made(mesh: &Mesh, corner: f64, cut: &Cut, how: &Levels) -> Toolpath {
    rough(&tool(corner), cut, how, &surface(mesh), &|| true).unwrap()
}

/// The deepest the path goes under where the cutter would touch the part, or the material to leave.
pub(super) fn deepest(path: &Toolpath, mesh: &Mesh, corner: f64, leave: f64) -> f64 {
    let drop = Drop::new(&surface(mesh), 3.0 + leave, corner + leave, &|| true).unwrap();
    let mut worst = 0.0_f64;
    for pair in path.moves.windows(2) {
        let (Move::Feed(b, _), a) = (pair[1], pair[0].end()) else { continue };
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 0.05).ceil().max(1.0) as usize;
        for i in 0..=n {
            let p = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * i as f64 / n as f64);
            if let Some(z) = drop.at([p[0], p[1]]) {
                worst = worst.max(z + leave - p[2]);
            }
        }
    }
    worst
}

#[test]
fn the_tool_never_reaches_into_the_part_or_what_is_to_stay() {
    let mesh = scene();
    for corner in [0.0, 1.0, 3.0] {
        for leave in [0.0, 0.4] {
            for entry in [Entry::Plunge, Entry::Ramp(3.0)] {
                let path = made(&mesh, corner, &cut(10.0), &Levels { leave, entry, ..how() });
                let deep = deepest(&path, &mesh, corner, leave);
                assert!(deep <= 0.0055, "{corner} {leave} {entry:?}: {deep}");
            }
        }
    }
}

#[test]
fn wherever_the_tool_fits_it_clears_down_to_the_level() {
    let mesh = scene();
    for corner in [0.0, 3.0] {
        let path = made(&mesh, corner, &cut(10.0), &how());
        let mut sim = Simulation::new(&Stock { min: [-30.0, -20.0], max: [30.0, 20.0], thickness: 14.0 }, CELL).unwrap();
        let cutter = if corner > 0.0 { Cutter::Round { diameter: 6.0, corner } } else { Cutter::Flat { diameter: 6.0 } };
        let report = sim.run(&cutter, &path).unwrap();
        assert_eq!(report.rapid_in_material, 0);
        let drop = Drop::new(&surface(&mesh), 3.05, (corner * 3.05_f64 / 3.0).min(3.05), &|| true).unwrap();
        // The floor is a level, and so is the shelf at -3.3.
        for (n, (level, lower)) in [(-3.3, -5.0), (-10.0, -11.0)].into_iter().enumerate() {
            let mut seen = 0;
            for i in 0..240 {
                for j in 0..160 {
                    let p = [-30.0 + (i as f64 + 0.5) * CELL, -20.0 + (j as f64 + 0.5) * CELL];
                    let z = drop.at(p).unwrap();
                    if z <= level + 1e-6 && z > lower {
                        seen += 1;
                        let h = sim.height_at(p[0], p[1]).unwrap();
                        // Between two rings a ball leaves a ridge.
                        let ridge = if corner > 0.0 { 1.4 } else { 0.0 };
                        assert!(h <= level + ridge + 1e-6, "{corner} {n}: {p:?} is at {h}");
                    }
                }
            }
            assert!(seen > 300, "{n}: {seen}");
        }
    }
}

#[test]
fn a_level_goes_on_from_ring_to_ring_without_lifting() {
    // An empty plate: every ring of a level lies within the one before.
    let mut mesh = Mesh::default();
    slab([0.0, 0.0, -5.0], [40.0, 30.0, -4.0], &mut mesh);
    let path = made(&mesh, 0.0, &cut(4.0), &how());
    let lifts = path.moves.iter().filter(|m| matches!(m, Move::Rapid(p) if p[2] == 5.0)).count();
    // Two levels, over the start and off the end.
    assert_eq!(lifts, 4);
    assert_eq!(path.min_z(), Some(-4.0));
    // It enters beside the block and not into it.
    let first = path.moves[0].end();
    assert!(first[0] < -2.9 || first[1] < -2.9 || first[0] > 42.9 || first[1] > 32.9, "{first:?}");
}

#[test]
fn a_ramp_never_goes_straight_down_into_a_closed_hollow() {
    // A hollow 20 x 20 in the middle of a block.
    let mut mesh = Mesh::default();
    slab([0.0, 0.0, -9.0], [40.0, 40.0, -6.0], &mut mesh);
    for (a, b) in [([0.0, 0.0], [40.0, 10.0]), ([0.0, 30.0], [40.0, 40.0]), ([0.0, 0.0], [10.0, 40.0]), ([30.0, 0.0], [40.0, 40.0])] {
        slab([a[0], a[1], -8.0], [b[0], b[1], 0.0], &mut mesh);
    }
    let path = made(&mesh, 0.0, &cut(6.0), &Levels { entry: Entry::Ramp(5.0), ..how() });
    let steepest = 5.0_f64.to_radians().tan() * 1.001;
    let mut floor = 0.0_f64;
    for pair in path.moves.windows(2) {
        let (a, b) = (pair[0].end(), pair[1].end());
        assert!(b[0] > 12.99 && b[0] < 27.01 && b[1] > 12.99 && b[1] < 27.01, "{b:?}");
        let along = (b[0] - a[0]).hypot(b[1] - a[1]);
        assert!(b[2] >= floor - 1e-9 || floor - b[2] <= steepest * along + 1e-9, "{a:?} {b:?}");
        floor = floor.min(b[2]);
    }
    assert!((floor + 6.0).abs() < 1e-9);
}

#[test]
fn a_point_too_thin_for_the_grid_is_still_gone_over() {
    // A needle whose tip is a hair over a level: a ball only touches it from very near.
    for shift in [0.0, 0.13, 0.21, 0.37] {
        let mut mesh = Mesh::default();
        slab([-20.0, -20.0, -7.0], [20.0, 20.0, -6.0], &mut mesh);
        let base = mesh.0.len() as u32;
        mesh.0.extend([[shift - 0.05, shift, -6.0], [shift + 0.05, shift, -6.0], [shift, shift + 0.05, -6.0], [shift, shift, -1.98]]);
        mesh.1.extend([[0, 1, 3], [1, 2, 3], [2, 0, 3]].map(|t: [u32; 3]| t.map(|v| v + base)));
        let path = made(&mesh, 3.0, &cut(6.0), &how());
        let deep = deepest(&path, &mesh, 3.0, 0.0);
        assert!(deep <= 0.0055, "{shift}: {deep}");
    }
}

#[test]
fn what_can_not_be_cleared_is_said() {
    let mesh = scene();
    let part = surface(&mesh);
    let go = |tool: &Tool, cut: &Cut, how: &Levels| rough(tool, cut, how, &part, &|| true).unwrap_err().to_string();
    assert!(go(&tool(0.0), &cut(10.0), &Levels { leave: -1.0, ..how() }).contains("leave"));
    assert!(go(&tool(0.0), &cut(10.0), &Levels { area: Some([5.0, 5.0, 5.0, 9.0]), ..how() }).contains("area"));
    assert!(go(&tool(0.0), &cut(10.0), &Levels { entry: Entry::Ramp(80.0), ..how() }).contains("ramp"));
    assert!(go(&tool(0.0), &cut(10.0), &Levels { area: Some([-29.0, 11.0, -6.0, 19.0]), ..how() }).contains("nothing"));
    let mut high = scene();
    slab([0.0, 0.0, 0.0], [1.0, 1.0, 9.0], &mut high);
    assert!(rough(&tool(0.0), &cut(10.0), &how(), &surface(&high), &|| true).unwrap_err().to_string().contains("safe"));
    assert_eq!(rough(&tool(0.0), &cut(10.0), &how(), &part, &|| false), Err(CamError::Stopped));
    let tiny = Tool { diameter: 0.01, ..tool(0.0) };
    assert!(matches!(rough(&tiny, &cut(10.0), &how(), &part, &|| true), Err(CamError::TooLarge(_))));
}

#[test]
fn random_shapes_are_cleared_and_never_cut_into() {
    let mut seed = 5_u64;
    let mut next = |low: f64, high: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((seed >> 40) as f64 / (1_u64 << 24) as f64)
    };
    let count = 30;
    for n in 0..count {
        let points: Vec<[f64; 3]> = (0..15).map(|_| [next(-12.0, 12.0), next(-12.0, 12.0), next(-9.0, 0.0)]).collect();
        let mesh = (points, (0..5).map(|k| [3 * k, 3 * k + 1, 3 * k + 2]).collect::<Vec<[u32; 3]>>());
        let corner = [0.0, 3.0, 0.4, 1.0][n % 4];
        let cut = Cut { stepover: next(0.05, 0.5), step_down: next(1.0, 4.0), ..cut(8.0) };
        let entry = if n % 3 == 0 { Entry::Ramp(next(1.0, 20.0)) } else { Entry::Plunge };
        let how = Levels { leave: [0.0, 0.3][n % 2], entry, area: (n % 5 == 0).then_some([-9.0, -14.0, 11.0, 8.0]) };
        let Ok(path) = rough(&tool(corner), &cut, &how, &surface(&mesh), &|| true) else { continue };
        let deep = deepest(&path, &mesh, corner, how.leave);
        assert!(deep <= 0.0055, "{n}: {deep}, corner {corner}, {cut:?}, {how:?}");
        // Whatever the tool can stand on at the last level is passed over by its flat end.
        let drop = Drop::new(&surface(&mesh), 3.0 + how.leave, corner + how.leave, &|| true).unwrap();
        let last: Vec<[f64; 4]> = path
            .moves
            .windows(2)
            .filter(|m| matches!(m[1], Move::Feed(..)) && m[0].end()[2] == -8.0 && m[1].end()[2] == -8.0)
            .map(|m| (m[0].end(), m[1].end()))
            .map(|(a, b)| [a[0], a[1], b[0], b[1]])
            .collect();
        let area = how.area.unwrap_or([drop.low[0], drop.low[1], drop.high[0], drop.high[1]]);
        for _ in 0..300 {
            let p = [next(area[0], area[2]), next(area[1], area[3])];
            let around = (0..8).map(|k| std::f64::consts::FRAC_PI_4 * k as f64).map(|a| [p[0] + 0.3 * a.cos(), p[1] + 0.3 * a.sin()]);
            if around
                .chain([p])
                .any(|q| drop.at(q).is_some_and(|z| z + how.leave > -8.0) || q[0] < area[0] || q[1] < area[1] || q[0] > area[2] || q[1] > area[3])
            {
                continue;
            }
            let near = last.iter().map(|m| crate::offset::seg_dist(p, [m[0], m[1]], [m[2], m[3]])).fold(f64::INFINITY, f64::min);
            assert!(near <= 7.5 * cut.stepover + 0.02 && near <= 3.0, "{n}: {p:?} is {near} from the path, {cut:?}");
        }
    }
}
