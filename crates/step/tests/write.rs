// SPDX-License-Identifier: MIT OR Apache-2.0
//! The writer against the reader: what is written is read back and measured.
//!
//! With `NODALIA_STEP_SAMPLES=dir` every file is also put in `dir`, with what it must measure in `dir/expected.tsv`, for
//! `scripts/step_writer_freecad.py`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::close;
use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::mass::solid_properties;
use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::surface::Surface;
use nodalia_brep::thread::{Section, Thread, thread};
use nodalia_brep::topology::Brep;
use nodalia_brep::{Frame, Tolerance, Vec2, Vec3, build, tessellate};
use nodalia_step::{Import, Item, WriteError, Written, read, write};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

const TOL: Tolerance = Tolerance::DEFAULT;
/// The originating system the test files name.
const SYSTEM: &str = "tests";
/// How near (mm) the meshes that boxes are taken from are to their surfaces.
const BOX_CHORD: f64 = 0.02;

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

/// A frame that is not along the axes.
fn tilted() -> Frame {
    Frame::new(Vec3::new(10.0, -20.0, 5.0), Vec3::new(1.0, 2.0, 3.0), Some(Vec3::X)).unwrap()
}

#[derive(Debug, Default, Clone, Copy)]
struct Measures {
    volume: f64,
    area: f64,
    moment: Vec3,
    faces: usize,
}

fn measures<'a>(solids: impl Iterator<Item = &'a Brep>) -> Measures {
    let mut out = Measures::default();
    for b in solids {
        for s in b.solid_ids() {
            let m = solid_properties(b, s).unwrap();
            out.volume += m.volume;
            out.area += m.area;
            out.moment += m.centroid * m.volume;
        }
        out.faces += b.face_count();
    }
    out
}

/// The box round the mesh.
fn bounds<'a>(solids: impl Iterator<Item = &'a Brep>) -> (Vec3, Vec3) {
    let mut out = (Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN));
    for b in solids {
        for p in tessellate::tessellate(b, BOX_CHORD).unwrap().vertices {
            out.0 = Vec3::new(out.0.x.min(p.x), out.0.y.min(p.y), out.0.z.min(p.z));
            out.1 = Vec3::new(out.1.x.max(p.x), out.1.y.max(p.y), out.1.z.max(p.z));
        }
    }
    out
}

fn record(file: &str, written: &Written, items: &[Item<'_>]) {
    let Ok(dir) = std::env::var("NODALIA_STEP_SAMPLES") else { return };
    let dir = std::path::Path::new(&dir);
    std::fs::write(dir.join(format!("{file}.step")), &written.text).unwrap();
    let solids = measures(items.iter().map(|i| i.brep).filter(|b| b.solid_count() > 0));
    let sheet_area: f64 = items.iter().filter(|i| i.brep.solid_count() == 0).map(|i| sheet_area(i.brep)).sum();
    let count: usize = items.iter().map(|i| i.brep.solid_count()).sum();
    let (lo, hi) = if count > 0 { bounds(items.iter().map(|i| i.brep).filter(|b| b.solid_count() > 0)) } else { (Vec3::ZERO, Vec3::ZERO) };
    let line = format!(
        "{file}\t{count}\t{:?}\t{:?}\t{sheet_area:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\n",
        solids.volume, solids.area, lo.x, lo.y, lo.z, hi.x, hi.y, hi.z
    );
    use std::io::Write as _;
    std::fs::OpenOptions::new().create(true).append(true).open(dir.join("expected.tsv")).unwrap().write_all(line.as_bytes()).unwrap();
}

fn sheet_area(b: &Brep) -> f64 {
    let mesh = tessellate::tessellate(b, 0.01).unwrap();
    mesh.triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.vertices[i as usize]);
            (b - a).cross(c - a).norm() / 2.0
        })
        .sum()
}

#[track_caller]
fn read_clean(written: &Written) -> Import {
    let import = read(written.text.as_bytes()).unwrap();
    assert!(import.rejected.is_empty(), "rejected: {:?}", import.rejected);
    assert!(import.problems.is_empty(), "problems: {:?}", import.problems);
    import
}

/// Write one solid model, read it back, and hold the two against each other.
#[track_caller]
fn round_trip(file: &str, brep: &Brep) -> Written {
    assert!(brep.validate(&TOL).is_valid(), "{file}: {}", brep.validate(&TOL));
    let items = [Item { name: file, brep, hidden: false }];
    let written = write(&items, SYSTEM).unwrap();
    assert_eq!(write(&items, SYSTEM).unwrap(), written, "{file}: not the same bytes twice");
    record(file, &written, &items);
    let import = read_clean(&written);
    assert_eq!(import.parts.len(), brep.solid_count(), "{file}");
    for p in &import.parts {
        assert_eq!(p.name, file);
    }
    let (want, got) = (measures([brep].into_iter()), measures(import.parts.iter().map(|p| &p.brep)));
    assert_eq!(got.faces, want.faces, "{file}: faces");
    close(got.volume, want.volume, 1.0e-6);
    close(got.area, want.area, 1.0e-6);
    let size = want.volume.abs().cbrt();
    assert!((got.moment * (1.0 / got.volume)).distance(want.moment * (1.0 / want.volume)) <= 1.0e-6 * size, "{file}: centroid");
    let (a, b) = (bounds([brep].into_iter()), bounds(import.parts.iter().map(|p| &p.brep)));
    // The mesh is within its chord of the surface, and the seams of the two need not be at the same places.
    assert!(a.0.distance(b.0) <= 2.0 * BOX_CHORD && a.1.distance(b.1) <= 2.0 * BOX_CHORD, "{file}: box {a:?} {b:?}");
    written
}

fn kinds(b: &Brep) -> Vec<&'static str> {
    let mut out: Vec<&str> = b
        .face_ids()
        .map(|f| match b.face(f).unwrap().surface {
            Surface::Plane(_) => "plane",
            Surface::Cylinder(_) => "cylinder",
            Surface::Cone(_) => "cone",
            Surface::Sphere(_) => "sphere",
            Surface::Torus(_) => "torus",
            Surface::Helicoid(_) => "helicoid",
            Surface::Extrusion(_) => "extrusion",
            Surface::Revolution(_) => "revolution",
            Surface::Ruled(_) => "ruled",
            Surface::Nurbs(_) => "nurbs",
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[track_caller]
fn exact(file: &str, brep: &Brep, entities: &[&str]) {
    let written = round_trip(file, brep);
    assert!(written.warnings.is_empty(), "{file}: {:?}", written.warnings);
    for e in entities {
        assert!(written.text.contains(e), "{file}: no {e} ({:?})", kinds(brep));
    }
}

#[test]
fn the_round_solids_and_the_box_come_back() {
    let f = tilted();
    exact("box", &build::cuboid(&f, 3.0, 4.0, 5.0, &TOL).unwrap(), &["=PLANE(", "MANIFOLD_SOLID_BREP(", "ADVANCED_BREP_SHAPE_REPRESENTATION("]);
    exact("cylinder", &build::cylinder(&f, 4.0, 9.0, &TOL).unwrap(), &["CYLINDRICAL_SURFACE(", "CIRCLE("]);
    exact("frustum", &build::cone(&f, 6.0, 2.0, 7.0, &TOL).unwrap(), &["CONICAL_SURFACE("]);
    // The apex above the base and below it: the face is on one nappe of the kernel's cone or on the other.
    exact("cone_point_up", &build::cone(&f, 5.0, 0.0, 8.0, &TOL).unwrap(), &["CONICAL_SURFACE("]);
    exact("cone_point_down", &build::cone(&f, 0.0, 5.0, 8.0, &TOL).unwrap(), &["CONICAL_SURFACE("]);
    exact("sphere", &build::sphere(&f, 6.0, &TOL).unwrap(), &["SPHERICAL_SURFACE("]);
    exact("torus", &build::torus(&f, 9.0, 2.0, &TOL).unwrap(), &["=TOROIDAL_SURFACE("]);
}

/// A circle of radius `r` with its middle `middle` from the axis, cut off at the axis and turned round it.
fn about_axis(middle: f64, r: f64, frame: &Frame) -> Brep {
    let half = (r * r - middle * middle).sqrt();
    let sweep = 2.0 * half.atan2(-middle);
    let profile = Profile2 { start: v(0.0, -half), segs: vec![Seg::Arc { center: v(middle, 0.0), sweep }, Seg::Line { to: v(0.0, -half) }] };
    build::revolve(&profile, frame, &TOL).unwrap()
}

#[test]
fn a_torus_that_crosses_its_axis_comes_back() {
    let apple = about_axis(2.0, 5.0, &tilted());
    assert_eq!(kinds(&apple), ["torus"]);
    exact("apple", &apple, &["DEGENERATE_TOROIDAL_SURFACE("]);
    let lemon = about_axis(-2.0, 5.0, &tilted());
    assert_eq!(kinds(&lemon), ["torus"]);
    exact("lemon", &lemon, &["SURFACE_OF_REVOLUTION("]);
}

#[test]
fn a_solid_with_a_void_comes_back() {
    let block = build::cuboid(&Frame::WORLD, 20.0, 20.0, 20.0, &TOL).unwrap();
    let ball = build::sphere(&Frame { origin: Vec3::new(10.0, 10.0, 10.0), ..Frame::WORLD }, 6.0, &TOL).unwrap();
    let hollow = boolean(&block, &ball, BooleanOp::Difference, &TOL).unwrap();
    assert_eq!(hollow.solid(hollow.solid_ids().next().unwrap()).unwrap().shells.len(), 2);
    exact("void", &hollow, &["BREP_WITH_VOIDS(", "ORIENTED_CLOSED_SHELL("]);
}

fn spline(points: &[(f64, f64)]) -> Seg {
    let points: Vec<Vec3> = points.iter().map(|&(x, y)| Vec3::new(x, y, 0.0)).collect();
    Seg::Spline(Arc::new(NurbsCurve::through(&points, false).unwrap()))
}

/// A plate whose one side is a spline.
fn wavy() -> Profile2 {
    let wave = spline(&[(10.0, 0.0), (11.0, 3.0), (9.0, 6.0), (10.0, 10.0)]);
    Profile2 { start: v(4.0, 0.0), segs: vec![Seg::Line { to: v(10.0, 0.0) }, wave, Seg::Line { to: v(4.0, 10.0) }, Seg::Line { to: v(4.0, 0.0) }] }
}

#[test]
fn swept_surfaces_and_splines_come_back() {
    let f = tilted();
    let extruded = build::extrude(&Profile::new(wavy()), &f, 7.0, &TOL).unwrap();
    assert_eq!(kinds(&extruded), ["extrusion", "plane"]);
    exact("extrusion", &extruded, &["SURFACE_OF_LINEAR_EXTRUSION(", "B_SPLINE_CURVE_WITH_KNOTS("]);
    let revolved = build::revolve(&wavy(), &f, &TOL).unwrap();
    assert!(kinds(&revolved).contains(&"revolution"), "{:?}", kinds(&revolved));
    exact("revolution", &revolved, &["SURFACE_OF_REVOLUTION("]);
    let part = build::revolve_by(&Profile::new(wavy()), &f, 2.0, &TOL).unwrap();
    exact("revolution_part", &part, &["SURFACE_OF_REVOLUTION("]);
}

/// A loft from a square to a circle: its sides are free-form surfaces.
fn lofted() -> Brep {
    let low = Profile2::rectangle(-10.0, -10.0, 10.0, 10.0).unwrap();
    let high = Profile2 {
        start: v(-6.0, -6.0),
        segs: vec![
            Seg::bezier(v(-6.0, -6.0), &[v(-2.0, -10.0), v(2.0, -10.0), v(6.0, -6.0)]).unwrap(),
            Seg::Line { to: v(6.0, 6.0) },
            Seg::Line { to: v(-6.0, 6.0) },
            Seg::Line { to: v(-6.0, -6.0) },
        ],
    };
    build::loft(&[(0.0, low), (12.0, high)], &tilted(), &TOL).unwrap()
}

#[test]
fn free_form_faces_come_back() {
    let loft = lofted();
    let written = round_trip("loft", &loft);
    assert!(written.warnings.is_empty(), "{:?}", written.warnings);
    assert!(kinds(&loft).contains(&"ruled"), "{:?}", kinds(&loft));
    let path = NurbsCurve::bezier([(0.0, 0.0), (0.0, 7.0), (2.0, 14.0), (6.0, 20.0)].map(|(x, z)| Vec3::new(x, 0.0, z)).to_vec()).unwrap();
    let swept = build::sweep(&Profile::new(Profile2::circle(v(0.0, 0.0), 2.0).unwrap()), &Frame::WORLD, &path, &TOL).unwrap();
    let written = round_trip("sweep", &swept);
    assert!(written.warnings.is_empty(), "{:?}", written.warnings);
    assert!(kinds(&swept).contains(&"nurbs"), "{:?}", kinds(&swept));
    assert!(written.text.contains("RATIONAL_B_SPLINE_SURFACE"), "{:?}", kinds(&swept));
}

/// A rod with a thread: helicoids and spiral edges.
fn threaded() -> Brep {
    let rod = build::cylinder(&Frame::WORLD, 5.0, 2.0, &TOL).unwrap();
    let side = rod.face_ids().find(|&f| matches!(rod.face(f).unwrap().surface, Surface::Cylinder(_))).unwrap();
    let section = Section { root_radius: 4.2, root_width: 0.2, flanks: [PI / 6.0, PI / 6.0] };
    thread(&rod, side, &Thread::new(section, 1.5), &TOL).unwrap()
}

#[test]
fn a_thread_is_written_as_splines_and_says_so() {
    let rod = threaded();
    assert!(kinds(&rod).contains(&"helicoid"), "{:?}", kinds(&rod));
    let written = round_trip("thread", &rod);
    assert!(written.warnings.iter().any(|w| w.contains("helicoid face")), "{:?}", written.warnings);
    assert!(written.warnings.iter().any(|w| w.contains("spiral")), "{:?}", written.warnings);
}

#[test]
fn a_curve_where_two_cylinders_cut_each_other_is_written_as_a_spline_and_says_so() {
    let upright = build::cylinder(&Frame { origin: Vec3::new(0.0, 0.0, -10.0), ..Frame::WORLD }, 5.0, 20.0, &TOL).unwrap();
    let across = Frame::new(Vec3::new(-10.0, 1.0, 0.0), Vec3::X, Some(Vec3::Y)).unwrap();
    let across = build::cylinder(&across, 3.0, 20.0, &TOL).unwrap();
    let both = boolean(&upright, &across, BooleanOp::Union, &TOL).unwrap();
    let written = round_trip("crossed_cylinders", &both);
    assert!(written.warnings.iter().any(|w| w.contains("two quadrics")), "{:?}", written.warnings);
}

/// Two faces of a box that share an edge, in a shell that belongs to no solid.
fn corner_sheet() -> Brep {
    use nodalia_brep::curve::{Curve, Line};
    use nodalia_brep::surface::Plane;
    let mut b = Brep::new();
    let p = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 8.0, 0.0], [0.0, 8.0, 0.0], [10.0, 0.0, 6.0], [10.0, 8.0, 6.0]].map(Vec3::from_array);
    let at: Vec<_> = p.iter().map(|&p| b.add_vertex(p).unwrap()).collect();
    let pairs = [(0, 1), (1, 2), (2, 3), (3, 0), (1, 4), (4, 5), (5, 2)];
    let edges: Vec<_> = pairs
        .iter()
        .map(|&(i, j)| {
            let (line, length) = Line::through(p[i], p[j]).unwrap();
            b.add_edge(Curve::Line(line), 0.0, length, at[i], at[j]).unwrap()
        })
        .collect();
    let floor = b.add_loop(&[(edges[0], false), (edges[1], false), (edges[2], false), (edges[3], false)]).unwrap();
    let wall = b.add_loop(&[(edges[4], false), (edges[5], false), (edges[6], false), (edges[1], true)]).unwrap();
    let floor = b.add_face(Surface::Plane(Plane { frame: Frame::WORLD }), true, floor, &[]).unwrap();
    let side = Frame::new(p[1], Vec3::X, Some(Vec3::Z)).unwrap();
    let wall = b.add_face(Surface::Plane(Plane { frame: side }), false, wall, &[]).unwrap();
    b.add_shell(&[floor, wall]).unwrap();
    b
}

#[test]
fn a_hidden_item_is_invisible_and_the_header_names_the_system() {
    let block = build::cuboid(&Frame::WORLD, 1.0, 2.0, 3.0, &TOL).unwrap();
    let sheet = corner_sheet();
    let items = [
        Item { name: "seen", brep: &block, hidden: false },
        Item { name: "gone", brep: &block, hidden: true },
        Item { name: "flat", brep: &sheet, hidden: true },
    ];
    let written = write(&items, "Ed's \\ CAD").unwrap();
    assert!(written.text.contains(r"FILE_NAME('','',(''),(''),'nodalia-step','Ed''s \\ CAD','');"), "{}", written.text);
    // One invisibility for each hidden item, naming its styled geometry; none for the shown one.
    assert_eq!(written.text.matches("=INVISIBILITY(").count(), 2);
    assert_eq!(written.text.matches("=STYLED_ITEM(").count(), 2);
    assert_eq!(written.text.matches("=PRESENTATION_STYLE_ASSIGNMENT(").count(), 1);
    let import = read(written.text.as_bytes()).unwrap();
    assert!(import.problems.is_empty(), "{:?}", import.problems);
    assert_eq!(import.parts.len(), 2);
}

#[test]
fn a_sheet_is_a_surface_model() {
    let sheet = corner_sheet();
    let items = [Item { name: "sheet", brep: &sheet, hidden: false }];
    let written = write(&items, SYSTEM).unwrap();
    record("sheet", &written, &items);
    assert!(written.warnings.is_empty(), "{:?}", written.warnings);
    for e in ["SHELL_BASED_SURFACE_MODEL(", "OPEN_SHELL(", "MANIFOLD_SURFACE_SHAPE_REPRESENTATION("] {
        assert_eq!(written.text.matches(e).count(), 1, "{e}");
    }
    assert!(!written.text.contains("MANIFOLD_SOLID_BREP"));
    // The edge the faces share is one.
    assert_eq!(written.text.matches("=EDGE_CURVE(").count(), 7);
    assert_eq!(written.text.matches("=VERTEX_POINT(").count(), 6);
    // The reader takes no surfaces, and says that this is one.
    let import = read(written.text.as_bytes()).unwrap();
    assert!(import.parts.is_empty());
    assert!(import.problems.is_empty(), "{:?}", import.problems);
    assert!(import.rejected.iter().any(|r| r.kind.contains("SURFACE")), "{:?}", import.rejected);
}

#[test]
fn solids_and_sheets_in_one_item_and_several_items_keep_their_names() {
    let names = [r"it's a \ back", "two\nlines\ttab", "Tapón ñandú 日本語 Ω", "😀 \\X2\\0041\\X0\\", "''"];
    let block = build::cuboid(&Frame::WORLD, 1.0, 2.0, 3.0, &TOL).unwrap();
    let items: Vec<Item<'_>> = names.iter().map(|name| Item { name, brep: &block, hidden: false }).collect();
    let written = write(&items, SYSTEM).unwrap();
    assert!(written.text.is_ascii());
    record("names", &written, &items);
    let import = read_clean(&written);
    let got: Vec<&str> = import.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(got, names);

    // A solid and a sheet in one model: the solid is read, under the name of the item.
    let mut mixed = block.clone();
    let p = [[5.0, 0.0, 0.0], [6.0, 0.0, 0.0], [5.0, 1.0, 0.0]].map(Vec3::from_array);
    let at: Vec<_> = p.iter().map(|&p| mixed.add_vertex(p).unwrap()).collect();
    let sides: Vec<_> = [(0, 1), (1, 2), (2, 0)]
        .iter()
        .map(|&(i, j)| {
            let (line, length) = nodalia_brep::curve::Line::through(p[i], p[j]).unwrap();
            (mixed.add_edge(nodalia_brep::curve::Curve::Line(line), 0.0, length, at[i], at[j]).unwrap(), false)
        })
        .collect();
    let around = mixed.add_loop(&sides).unwrap();
    let plane = nodalia_brep::surface::Plane { frame: Frame::WORLD };
    let face = mixed.add_face(Surface::Plane(plane), true, around, &[]).unwrap();
    mixed.add_shell(&[face]).unwrap();
    let written = write(&[Item { name: "mixed", brep: &mixed, hidden: false }], SYSTEM).unwrap();
    assert_eq!(written.text.matches("SHAPE_REPRESENTATION_RELATIONSHIP(").count(), 2);
    let import = read(written.text.as_bytes()).unwrap();
    assert_eq!(import.parts.len(), 1);
    assert_eq!(import.parts[0].name, "mixed");
    close(measures(import.parts.iter().map(|p| &p.brep)).volume, 6.0, 1.0e-9);
}

#[test]
fn edges_and_vertices_are_written_once_and_numbers_are_those_of_part_21() {
    let block = build::cuboid(&Frame::WORLD, 1.0e-3, 2.0, 3.0e5, &TOL).unwrap();
    let written = write(&[Item { name: "b", brep: &block, hidden: false }], SYSTEM).unwrap();
    assert_eq!(written.text.matches("=EDGE_CURVE(").count(), 12);
    assert_eq!(written.text.matches("=VERTEX_POINT(").count(), 8);
    assert_eq!(written.text.matches("=ORIENTED_EDGE(").count(), 24);
    assert!(written.text.contains("LENGTH_MEASURE(1.0E-7)"), "{}", written.text);
    assert!(!written.text.contains("-0.0,") && !written.text.contains("-0.0)"));
    assert!(written.text.starts_with("ISO-10303-21;\nHEADER;\n") && written.text.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
    // Every reference is to an instance that is there, and each instance is named once.
    let data = written.text.split_once("DATA;\n").unwrap().1;
    let count = data.lines().filter(|l| l.starts_with('#')).count();
    for (i, line) in data.lines().filter(|l| l.starts_with('#')).enumerate() {
        assert!(line.starts_with(&format!("#{}=", i + 1)), "{line}");
        for part in line.split_once('=').unwrap().1.split('#').skip(1) {
            let id: String = part.chars().take_while(char::is_ascii_digit).collect();
            assert!(id.parse::<usize>().unwrap() <= count, "{line}");
        }
    }
}

#[test]
fn an_item_that_cannot_be_written_is_left_out_whole() {
    assert_eq!(write(&[], SYSTEM), Err(WriteError::NoItems));
    let empty = Brep::new();
    let mut broken = build::cuboid(&Frame::WORLD, 1.0, 1.0, 1.0, &TOL).unwrap();
    // A frame the kernel's constructors would refuse, in a face added by hand.
    let v = broken.add_vertex(Vec3::new(5.0, 0.0, 0.0)).unwrap();
    let circle = nodalia_brep::curve::Circle { frame: Frame::WORLD, radius: f64::NAN };
    let edge = broken.add_edge(nodalia_brep::curve::Curve::Circle(circle), 0.0, TAU, v, v).unwrap();
    let around = broken.add_loop(&[(edge, false)]).unwrap();
    let plane = nodalia_brep::surface::Plane { frame: Frame::WORLD };
    broken.add_face(Surface::Plane(plane), true, around, &[]).unwrap();
    let block = build::cuboid(&Frame::WORLD, 1.0, 1.0, 1.0, &TOL).unwrap();
    let alone = write(&[Item { name: "good", brep: &block, hidden: false }], SYSTEM).unwrap();
    let items = [
        Item { name: "empty", brep: &empty, hidden: false },
        Item { name: "broken", brep: &broken, hidden: false },
        Item { name: "good", brep: &block, hidden: false },
    ];
    let written = write(&items, SYSTEM).unwrap();
    assert_eq!(written.text, alone.text);
    assert_eq!(written.warnings.len(), 2, "{:?}", written.warnings);
    assert!(written.warnings[0].starts_with("‘empty’ is left out"));
    assert!(written.warnings[1].starts_with("‘broken’ is left out"), "{:?}", written.warnings);
    assert!(matches!(write(&[Item { name: "empty", brep: &empty, hidden: false }], SYSTEM), Err(WriteError::NothingWritten(w)) if w.len() == 1));
}

/// A square face in a shell, with a zero-length edge at one corner and a hole that is a point.
#[test]
fn edges_that_are_a_point_are_left_out() {
    use nodalia_brep::curve::{Circle, Curve, Line};
    let mut b = Brep::new();
    let p = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0], [0.0, 0.0, 0.0]].map(Vec3::from_array);
    let at: Vec<_> = p.iter().map(|&p| b.add_vertex(p).unwrap()).collect();
    let mut sides = Vec::new();
    for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 4)] {
        let (line, length) = Line::through(p[i], p[j]).unwrap();
        sides.push((b.add_edge(Curve::Line(line), 0.0, length, at[i], at[j]).unwrap(), false));
    }
    let point = |b: &mut Brep, middle: Vec3, from, to| {
        let circle = Circle { frame: Frame { origin: middle - Vec3::X * 1.0e-9, ..Frame::WORLD }, radius: 1.0e-9 };
        (b.add_edge(Curve::Circle(circle), 0.0, TAU, from, to).unwrap(), false)
    };
    sides.push(point(&mut b, p[0], at[4], at[0]));
    let middle = Vec3::new(5.0, 5.0, 0.0);
    let inside = b.add_vertex(middle).unwrap();
    let hole = [point(&mut b, middle, inside, inside)];
    let outer = b.add_loop(&sides).unwrap();
    let hole = b.add_loop(&hole).unwrap();
    let plane = nodalia_brep::surface::Plane { frame: Frame::WORLD };
    let face = b.add_face(Surface::Plane(plane), true, outer, &[hole]).unwrap();
    b.add_shell(&[face]).unwrap();
    let written = write(&[Item { name: "points", brep: &b, hidden: false }], SYSTEM).unwrap();
    assert!(written.warnings.is_empty(), "{:?}", written.warnings);
    assert_eq!(written.text.matches("=EDGE_CURVE(").count(), 4);
    assert_eq!(written.text.matches("=ORIENTED_EDGE(").count(), 4);
    assert_eq!(written.text.matches("=VERTEX_LOOP(").count(), 1);
    // The two vertices at the corner are one; the other is that of the hole.
    assert_eq!(written.text.matches("=VERTEX_POINT(").count(), 5);
}

#[test]
fn what_is_no_closed_solid_is_written_as_surfaces_and_says_so() {
    let mut open = corner_sheet();
    let shell = open.shell_ids().next().unwrap();
    open.add_solid(&[shell]).unwrap();
    let written = write(&[Item { name: "open", brep: &open, hidden: false }], SYSTEM).unwrap();
    assert_eq!(written.warnings, ["‘open’: a solid does not close; its faces are written as surfaces"]);
    assert!(written.text.contains("SHELL_BASED_SURFACE_MODEL(") && !written.text.contains("MANIFOLD_SOLID_BREP("));

    let mut loose = Brep::new();
    let v = loose.add_vertex(Vec3::new(2.0, 0.0, 0.0)).unwrap();
    let circle = nodalia_brep::curve::Circle { frame: Frame::WORLD, radius: 2.0 };
    let edge = loose.add_edge(nodalia_brep::curve::Curve::Circle(circle), 0.0, TAU, v, v).unwrap();
    let around = loose.add_loop(&[(edge, false)]).unwrap();
    let plane = nodalia_brep::surface::Plane { frame: Frame::WORLD };
    loose.add_face(Surface::Plane(plane), true, around, &[]).unwrap();
    let written = write(&[Item { name: "disc", brep: &loose, hidden: false }], SYSTEM).unwrap();
    assert_eq!(written.warnings, ["‘disc’: faces that belong to no shell are written as one"]);
    assert!(written.text.contains("OPEN_SHELL("));
}

/// A model that is looser than the kernel's own says how loose it is.
#[test]
fn the_uncertainty_is_that_of_the_model() {
    let mut b = Brep::new();
    let v = b.add_vertex(Vec3::new(2.003, 0.0, 0.0)).unwrap();
    let circle = nodalia_brep::curve::Circle { frame: Frame::WORLD, radius: 2.0 };
    let edge = b.add_edge(nodalia_brep::curve::Curve::Circle(circle), 0.0, TAU, v, v).unwrap();
    let around = b.add_loop(&[(edge, false)]).unwrap();
    let plane = nodalia_brep::surface::Plane { frame: Frame::WORLD };
    let face = b.add_face(Surface::Plane(plane), true, around, &[]).unwrap();
    b.add_shell(&[face]).unwrap();
    let written = write(&[Item { name: "loose", brep: &b, hidden: false }], SYSTEM).unwrap();
    let stated: f64 = written.text.split_once("LENGTH_MEASURE(").unwrap().1.split_once(')').unwrap().0.parse().unwrap();
    assert!((0.003..=0.0101).contains(&stated), "{stated}");
}

/// The STEP files of the repository that the reader takes, written again and read again.
#[test]
fn what_is_read_from_files_is_restated() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let folder = |name: &str| std::fs::read_dir(root.join(name)).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>();
    let mut files: Vec<_> = folder("step-conformance").into_iter().chain(folder("step-regressions")).collect();
    files.extend(folder("kernel-cases/import").into_iter().map(|d| d.join("input.step")));
    files.retain(|f| f.extension().is_some_and(|e| e == "step") && f.exists());
    files.sort();
    let mut restated = 0;
    for file in files {
        let name = file.display().to_string();
        let Ok(import) = read(&std::fs::read(&file).unwrap()) else { continue };
        if import.parts.is_empty() {
            continue;
        }
        let items: Vec<Item<'_>> = import.parts.iter().map(|p| Item { name: &p.name, brep: &p.brep, hidden: false }).collect();
        let written = write(&items, SYSTEM).unwrap();
        let again = read_clean(&written);
        assert_eq!(again.parts.len(), import.parts.len(), "{name}");
        for (a, b) in import.parts.iter().zip(&again.parts) {
            assert_eq!(a.name, b.name, "{name}");
            let (want, got) = (measures([&a.brep].into_iter()), measures([&b.brep].into_iter()));
            assert_eq!(got.faces, want.faces, "{name}: faces");
            assert!((got.volume - want.volume).abs() <= 1.0e-6 * want.volume.abs(), "{name}: volume {} instead of {}", got.volume, want.volume);
            assert!((got.area - want.area).abs() <= 1.0e-6 * want.area, "{name}: area {} instead of {}", got.area, want.area);
        }
        restated += 1;
    }
    assert!(restated >= 30, "only {restated} files");
}
