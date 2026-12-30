// SPDX-License-Identifier: MIT OR Apache-2.0
//! The STEP files of the repository, each against its closed form.

mod common;

use common::{close, mass, repository};
use std::f64::consts::PI;

struct Expected {
    file: &'static str,
    faces: usize,
    volume: f64,
    area: f64,
    /// Agreement asked for, as a part of the value.
    within: f64,
}

fn check(e: &Expected) {
    let import = nodalia_step::read(&repository(e.file)).unwrap();
    assert_eq!(import.rejected, [], "{}", e.file);
    assert_eq!(import.problem_count, 0, "{}", e.file);
    let [part] = &import.parts[..] else { panic!("{}: {} parts", e.file, import.parts.len()) };
    assert_eq!(part.brep.face_count(), e.faces, "{}", e.file);
    let m = mass(&part.brep);
    println!("{}: volume {} area {}", e.file, m.volume, m.area);
    close(m.volume, e.volume, e.within);
    close(m.area, e.area, e.within);
}

#[test]
fn conformance_files() {
    let cylinder = |file| Expected { file, faces: 3, volume: 3000.0 * PI, area: 800.0 * PI, within: 1.0e-10 };
    let cone = |file| Expected { file, faces: 2, volume: 1000.0 * PI, area: 100.0 * PI + 10.0 * PI * 1000.0f64.sqrt(), within: 1.0e-10 };
    let dome = |file| Expected { file, faces: 2, volume: 16000.0 / 3.0 * PI, area: 1200.0 * PI, within: 1.0e-10 };
    for file in [
        "step-conformance/cylinder.step",
        "step-conformance/cylinder_inch.step",
        "step-conformance/cylinder_nurbs.step",
        "step-conformance/cylinder_placed.step",
        "step-conformance/cylinder_seam.step",
        "step-conformance/cylinder_twice.step",
        "step-conformance/far_cylinder.step",
    ] {
        check(&cylinder(file));
    }
    for file in ["step-conformance/cone_point.step", "step-conformance/cone_point_vertex.step"] {
        check(&cone(file));
    }
    for file in ["step-conformance/dome.step", "step-conformance/dome_nurbs.step"] {
        check(&dome(file));
    }
    check(&Expected { file: "step-conformance/washer.step", faces: 4, volume: 1125.0 * PI, area: 900.0 * PI, within: 1.0e-10 });
    check(&Expected { file: "step-conformance/tiny_pin.step", faces: 3, volume: 0.125 * PI, area: 1.125 * PI, within: 1.0e-9 });
    let (r, h) = (1800.0, 19.0);
    let area = 2.0 * PI * r * (r + h);
    check(&Expected { file: "step-conformance/sheet_disc.step", faces: 3, volume: PI * r * r * h, area, within: 1.0e-10 });
    // The upper half of a torus of radii 20 and 5 on a flat ring.
    let area = 200.0 * PI * PI + 400.0 * PI;
    check(&Expected { file: "step-conformance/torus_ring_nurbs.step", faces: 2, volume: 500.0 * PI * PI, area, within: 1.0e-9 });
    // 100 × 100 × 10 with its corners rounded at 4 mm and a hundred holes of radius 3.
    let top = 10000.0 - 900.0 * PI - 64.0 * (1.0 - PI / 4.0);
    let area = 2.0 * top + 10.0 * (600.0 * PI + 368.0 + 8.0 * PI);
    check(&Expected { file: "step-conformance/plate_100_holes.step", faces: 110, volume: 10.0 * top, area, within: 1.0e-10 });
}

#[test]
fn where_the_assembly_puts_them() {
    let centres = |file| -> Vec<[f64; 3]> {
        let import = nodalia_step::read(&repository(file)).unwrap();
        import.placed().unwrap().iter().map(|b| mass(b).centroid).map(|c| [c.x, c.y, c.z]).collect()
    };
    let near = |a: [f64; 3], b: [f64; 3]| assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1.0e-9), "{a:?} instead of {b:?}");
    let twice = centres("step-conformance/cylinder_twice.step");
    assert_eq!(twice.len(), 2);
    near(twice[0], [0.0, 0.0, 15.0]);
    near(twice[1], TWICE);
    near(centres("step-conformance/cylinder_placed.step")[0], PLACED);
}

const TWICE: [f64; 3] = [75.0, 0.0, 10.0];
/// 15 along (1, 1, 1) from (40, −25, 10).
const PLACED: [f64; 3] = [40.0 + ALONG, -25.0 + ALONG, 10.0 + ALONG];
const ALONG: f64 = 15.0 * 0.577_350_269_189_625_8;

#[test]
fn regression_files() {
    let torus = |file| Expected { file, faces: 2, volume: 96.0 * PI * PI, area: 96.0 * PI * PI, within: 1.0e-9 };
    check(&torus("step-regressions/torus_patch_and_rest.step"));
    check(&torus("step-regressions/torus_patch_and_rest_revolved.step"));
    let cylinder = |file, within| Expected { file, faces: 3, volume: 500.0 * PI, area: 300.0 * PI, within };
    check(&cylinder("step-regressions/cylinder_spline_rims.step", 1.0e-9));
    // Its upper rim is 0.2 µm outside the wall.
    check(&cylinder("step-regressions/cylinder_rim_off_its_wall.step", 5.0e-5));
    // An edge is 2 µm off a face and another 1 µm long.
    check(&Expected { file: "step-regressions/block_edge_off_its_face.step", faces: 6, volume: 6000.0, area: 2200.0, within: 5.0e-5 });
    // A hole of radius 7 whose upper edge is rounded with radius 1: what the round takes away is a square less a quarter disc
    // of radius 1 turned about the axis.
    let (r, q) = (7.0, 1.0 - PI / 4.0);
    let centroid = (0.5 - PI / 4.0 * (1.0 - 4.0 / (3.0 * PI))) / q;
    let round = 2.0 * PI * (r + centroid) * q;
    let quarter = 2.0 * PI * (r + 1.0 - 2.0 / PI) * (PI / 2.0);
    let area = 2.0 * 900.0 + 4.0 * 300.0 - PI * 49.0 - PI * 64.0 + 2.0 * PI * r * 9.0 + quarter;
    check(&Expected { file: "step-regressions/hole_round_revolved.step", faces: 8, volume: 9000.0 - 490.0 * PI - round, area, within: 1.0e-9 });
}

#[test]
fn what_is_not_a_solid_is_said() {
    for file in ["step-regressions/thread_crest_band.step", "step-regressions/tiny_rounds_coarse_tolerance.step"] {
        let import = nodalia_step::read(&repository(file)).unwrap();
        assert!(import.parts.is_empty());
        assert_eq!(import.rejected.len(), 1, "{file}");
        assert_eq!(import.rejected[0].kind, "SHELL_BASED_SURFACE_MODEL");
    }
    // The rim of its bore runs back and forth across it: no solid can be made of that.
    let import = nodalia_step::read(&repository("step-regressions/rod_doubled_edge.step")).unwrap();
    assert!(import.parts.is_empty());
    assert!(import.rejected[0].reasons.iter().all(|r| r.starts_with("face #")), "{:?}", import.rejected);
}
