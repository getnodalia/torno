// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::*;

fn tool() -> Tool {
    Tool { diameter: 6.0, feed: 800.0, plunge_feed: 300.0, spindle_rpm: 8000.0, corner: 0.0 }
}

fn cut(depth: f64) -> Cut {
    Cut { depth, step_down: 2.0, safe_z: 5.0, stepover: 0.4 }
}

fn rect(x: [f64; 2], y: [f64; 2]) -> Vec<P> {
    vec![[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]]
}

const CELL: f64 = 0.25;

/// What is left of a block over x -20..80, y -20..60 after `path`.
fn cut_out(path: &Toolpath) -> Simulation {
    let mut sim = Simulation::new(&Stock { min: [-20.0, -20.0], max: [80.0, 60.0], thickness: 10.0 }, CELL).unwrap();
    let report = sim.run(&Cutter::Flat { diameter: 6.0 }, path).unwrap();
    assert_eq!(report.rapid_in_material, 0);
    sim
}

/// The area within `x` and `y` that is not down at `depth`, or that was cut at all when `depth` is 0.
fn off(sim: &Simulation, x: [f64; 2], y: [f64; 2], depth: f64) -> f64 {
    let count = |r: [f64; 2]| ((r[1] - r[0]) / CELL).round() as usize;
    let at = |r: [f64; 2], n: usize| r[0] + (n as f64 + 0.5) * CELL;
    let cells = (0..count(x)).flat_map(|i| (0..count(y)).map(move |j| (i, j)));
    cells.filter(|&(i, j)| (sim.height_at(at(x, i), at(y, j)).unwrap() + depth).abs() > 1e-9).count() as f64 * CELL * CELL
}

/// What a round tool of radius 3 can't reach in one square corner.
const CORNER: f64 = (4.0 - std::f64::consts::PI) * 9.0 / 4.0;

/// A block 60 x 40 with a step 40 x 20 in it, open where it comes out at x 0.
fn round_a_step() -> Vec<Vec<P>> {
    vec![vec![[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0], [0.0, 30.0], [40.0, 30.0], [40.0, 10.0], [0.0, 10.0]]]
}

#[test]
fn a_step_is_cleared_up_to_its_open_side_and_its_walls_stand() {
    let floor = rect([0.0, 40.0], [10.0, 30.0]);
    let sim = cut_out(&open_pocket(&tool(), &cut(4.0), &floor, &round_a_step(), Entry::Plunge).unwrap());
    // Only the two corners at the closed end keep the tool's round; the open end keeps nothing.
    assert_eq!(off(&sim, [0.0, 36.0], [10.0, 30.0], 4.0), 0.0);
    let left = off(&sim, [36.0, 40.0], [10.0, 30.0], 4.0);
    assert!(left > CORNER && left < 2.5 * CORNER, "{left}");
    let walls = [([0.0, 60.0], [0.0, 10.0]), ([0.0, 60.0], [30.0, 40.0]), ([40.0, 60.0], [10.0, 30.0])];
    for (x, y) in walls {
        assert_eq!(off(&sim, x, y, 0.0), 0.0, "{x:?} {y:?}");
    }
    // The same pocket with its sides closed leaves the open end's corners.
    let closed = cut_out(&pocket(&tool(), &cut(4.0), &floor, &[]).unwrap());
    assert!(off(&closed, [0.0, 36.0], [10.0, 30.0], 4.0) > CORNER);
}

#[test]
fn the_ground_round_a_boss_is_cleared_to_the_last_corner() {
    let ground = rect([0.0, 60.0], [0.0, 40.0]);
    let boss = rect([20.0, 35.0], [15.0, 28.0]);
    for entry in [Entry::Plunge, Entry::Ramp(3.0)] {
        let sim = cut_out(&open_pocket(&tool(), &cut(4.0), &ground, std::slice::from_ref(&boss), entry).unwrap());
        assert_eq!(off(&sim, [20.0, 35.0], [15.0, 28.0], 0.0), 0.0);
        let standing = off(&sim, [0.0, 60.0], [0.0, 40.0], 4.0);
        assert!((standing - 15.0 * 13.0).abs() < 1e-9, "only the boss: {standing}");
    }
}

#[test]
fn a_ledge_far_narrower_than_the_tool_is_cut_from_outside() {
    // A wall all along y 1, and 1 mm of ledge before it.
    let wall = rect([0.0, 40.0], [1.0, 30.0]);
    let sim = cut_out(&open_pocket(&tool(), &cut(4.0), &rect([0.0, 40.0], [0.0, 1.0]), &[wall], Entry::Plunge).unwrap());
    assert_eq!(off(&sim, [0.0, 40.0], [0.0, 1.0], 4.0), 0.0);
    assert_eq!(off(&sim, [0.0, 40.0], [1.0, 30.0], 0.0), 0.0);
}

#[test]
fn what_stands_beyond_the_open_side_is_not_touched() {
    let floor = rect([0.0, 40.0], [10.0, 30.0]);
    // A post 2 mm out from the open side, and a wall that goes on past it.
    let mut standing = round_a_step();
    standing[0][0] = [-15.0, 0.0];
    *standing[0].last_mut().unwrap() = [-15.0, 10.0];
    standing.push(rect([-6.0, -2.0], [18.0, 22.0]));
    let sim = cut_out(&open_pocket(&tool(), &cut(4.0), &floor, &standing, Entry::Plunge).unwrap());
    assert_eq!(off(&sim, [-6.0, -2.0], [18.0, 22.0], 0.0), 0.0);
    assert_eq!(off(&sim, [-15.0, 60.0], [0.0, 10.0], 0.0), 0.0);
    // Either side of the post the tool still comes out.
    assert_eq!(off(&sim, [0.0, 36.0], [10.0, 15.0], 4.0), 0.0);
    // Without the post the tool goes where it was.
    standing.pop();
    let sim = cut_out(&open_pocket(&tool(), &cut(4.0), &floor, &standing, Entry::Plunge).unwrap());
    assert!(off(&sim, [-6.0, -2.0], [18.0, 22.0], 0.0) > 1.0);
}

#[test]
fn a_pocket_with_walls_all_round_is_the_closed_one_whatever_is_outside() {
    // Walls 1 mm thick: the tool must not take the outside for an open side.
    let floor = rect([10.0, 40.0], [10.0, 30.0]);
    let block = rect([9.0, 41.0], [9.0, 31.0]);
    let open = open_pocket(&tool(), &cut(4.0), &floor, &[block, floor.clone()], Entry::Plunge).unwrap();
    let closed = pocket(&tool(), &cut(4.0), &floor, &[]).unwrap();
    assert!((open.cutting_length() / closed.cutting_length() - 1.0).abs() < 1e-6, "{} {}", open.cutting_length(), closed.cutting_length());
    let sim = cut_out(&open);
    assert_eq!(off(&sim, [0.0, 50.0], [0.0, 10.0], 0.0), 0.0);
}

/// Every point of the floor ends within the tool's reach, on shapes with slanted and round sides.
#[test]
fn odd_shapes_are_cleared_wherever_the_tool_fits_and_never_cut() {
    let ring = |c: P, r: f64, n: usize| -> Vec<P> {
        (0..n).map(|k| std::f64::consts::TAU * k as f64 / n as f64).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
    };
    let bent = vec![[0.0, 0.0], [50.0, 5.0], [55.0, 35.0], [30.0, 22.0], [5.0, 38.0], [12.0, 20.0]];
    let posts = [ring([20.0, 10.0], 4.0, 48), ring([50.0, 25.0], 6.0, 64), ring([2.0, 30.0], 5.0, 40)];
    let sim = cut_out(&open_pocket(&tool(), &cut(4.0), &bent, &posts, Entry::Plunge).unwrap());
    let holds = |p: P, poly: &[P]| {
        let edges = (0..poly.len()).map(|i| (poly[i], poly[(i + 1) % poly.len()]));
        edges.filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1
    };
    let far = |p: P, c: P| (p[0] - c[0]).hypot(p[1] - c[1]);
    let (mut floor, mut left) = (0, 0);
    for i in 0..400 {
        for j in 0..320 {
            let p = [-20.0 + (i as f64 + 0.5) * CELL, -20.0 + (j as f64 + 0.5) * CELL];
            let height = sim.height_at(p[0], p[1]).unwrap();
            let post = [([20.0, 10.0], 4.0), ([50.0, 25.0], 6.0), ([2.0, 30.0], 5.0)].iter().any(|(c, r)| far(p, *c) < r - 0.02);
            if post {
                assert_eq!(height, 0.0, "{p:?}");
            } else if holds(p, &bent) && !posts.iter().any(|q| holds(p, q)) {
                floor += 1;
                left += usize::from(height > -4.0);
            }
        }
    }
    // Three round posts far enough apart leave no corner the tool can't enter.
    assert!(floor > 10_000 && left * 200 < floor, "{left} of {floor}");
}

#[test]
fn an_open_pocket_with_nothing_to_clear_or_bad_input_is_refused() {
    let floor = rect([0.0, 40.0], [10.0, 30.0]);
    let run = |outline: &[P], standing: &[Vec<P>]| open_pocket(&tool(), &cut(4.0), outline, standing, Entry::Plunge);
    assert!(matches!(run(&floor, &[rect([-20.0, 60.0], [0.0, 40.0])]), Err(CamError::Unsupported(_))), "it all stands");
    assert!(run(&floor, &[vec![[0.0, 0.0], [f64::NAN, 1.0], [1.0, 1.0]]]).is_err());
    assert!(run(&floor[..2], &[]).is_err());
    assert!(open_pocket(&tool(), &cut(4.0), &floor, &[], Entry::Ramp(80.0)).is_err());
    // What stands far from the floor counts for nothing, however much of it there is.
    let crowd: Vec<Vec<P>> = (0..3000).map(|n| rect([200.0 + 3.0 * n as f64, 202.0 + 3.0 * n as f64], [0.0, 2.0])).collect();
    assert_eq!(run(&floor, &crowd).unwrap(), run(&floor, &[]).unwrap());
}

/// Random stars on random stars: whatever comes out, the tool's edge never enters what stands.
#[test]
fn a_sweep_of_odd_shapes_never_cuts_what_stands_nor_panics() {
    let mut seed = 7_u64;
    let mut next = |low: f64, high: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((seed >> 40) as f64 / (1_u64 << 24) as f64)
    };
    let mut star = |reach: f64, large: f64| -> Vec<P> {
        let (c, n) = ([next(-reach, reach), next(-reach, reach)], next(3.0, 12.0) as usize);
        let round = |k: usize| std::f64::consts::TAU * k as f64 / n as f64;
        (0..n).map(|k| (round(k), next(0.2, 1.0) * large)).map(|(a, r)| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
    };
    let mut cleared = 0;
    for _ in 0..150 {
        let outline = star(5.0, 40.0);
        let standing = [star(40.0, 25.0), star(40.0, 12.0), star(20.0, 6.0)];
        let Ok(path) = open_pocket(&tool(), &cut(2.0), &outline, &standing, Entry::Plunge) else { continue };
        cleared += 1;
        let mut from: Option<[f64; 3]> = None;
        for m in &path.moves {
            if let (Move::Feed(to, _), Some(a)) = (m, from) {
                for t in [0.0, 0.25, 0.5, 0.75] {
                    let p = [a[0] + (to[0] - a[0]) * t, a[1] + (to[1] - a[1]) * t];
                    for wall in &standing {
                        let edges = (0..wall.len()).map(|i| (wall[i], wall[(i + 1) % wall.len()]));
                        let near = edges.map(|(a, b)| crate::offset::seg_dist(p, a, b)).fold(f64::INFINITY, f64::min);
                        assert!(near > 3.0 - 0.01, "{p:?} is {near} from {wall:?}");
                    }
                }
            }
            from = Some(m.end());
        }
    }
    assert!(cleared > 100, "{cleared}");
}

/// The faces of a closed box, two triangles each, with corners of their own as a mesh of faces has.
fn faces_of(low: [f64; 3], high: [f64; 3], points: &mut Vec<[f64; 3]>, triangles: &mut Vec<[u32; 3]>) {
    for axis in 0..3 {
        for (end, at) in [low[axis], high[axis]].into_iter().enumerate() {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let first = points.len() as u32;
            for (a, b) in [(low[u], low[v]), (high[u], low[v]), (high[u], high[v]), (low[u], high[v])] {
                let mut p = [0.0; 3];
                (p[axis], p[u], p[v]) = (at, a, b);
                points.push(p);
            }
            for t in [[0, 1, 2], [0, 2, 3]] {
                let t = if end == 1 { t } else { [t[0], t[2], t[1]] };
                triangles.push(t.map(|k| first + k));
            }
        }
    }
}

#[test]
fn a_section_gives_the_outlines_of_what_stands_at_a_height() {
    let (mut points, mut triangles) = (Vec::new(), Vec::new());
    faces_of([0.0; 3], [60.0, 40.0, 12.0], &mut points, &mut triangles);
    faces_of([70.0, 0.0, 0.0], [80.0, 10.0, 20.0], &mut points, &mut triangles);
    let part = Surface { points: &points, triangles: &triangles };
    let low = section(&part, 5.0).unwrap();
    assert_eq!(low.iter().map(Vec::len).collect::<Vec<_>>(), [4, 4], "one point a corner: {low:?}");
    let area = |l: &Vec<P>| crate::offset::area(l).abs();
    assert_eq!((area(&low[0]), area(&low[1])), (2400.0, 100.0));
    let high = section(&part, 15.0).unwrap();
    assert_eq!((high.len(), area(&high[0])), (1, 100.0));
    assert!(section(&part, 25.0).unwrap().is_empty());
    // A height at a flat face reads what is above it.
    assert_eq!(section(&part, 12.0).unwrap().len(), 1);
    // A surface with a hole in it has no inside to tell.
    let open = Surface { points: &points, triangles: &triangles[1..] };
    assert!([2.0, 5.0, 11.0].iter().any(|z| section(&open, *z).is_err()));
    let wrong = Surface { points: &points, triangles: &[[0, 1, 999]] };
    assert!(section(&wrong, 5.0).is_err());
    assert!(section(&part, f64::NAN).is_err());
}
