// SPDX-License-Identifier: MIT OR Apache-2.0
//! Files written by hand whose solids have closed forms.

mod common;

use common::{METRE, MM, RAD, Writer, close, mass};
use nodalia_brep::surface::Surface;
use std::f64::consts::PI;

const CUBE: ([f64; 3], [f64; 3]) = ([1.0, 2.0, 3.0], [3.0, 5.0, 7.0]);

#[test]
fn units_of_the_context() {
    let inch = |w: &mut Writer| {
        let mm = w.add(MM);
        let m = w.add(&format!("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#{mm})"));
        let d = w.add("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
        format!("(CONVERSION_BASED_UNIT('INCH',#{m})LENGTH_UNIT()NAMED_UNIT(#{d}))")
    };
    for (scale, unit) in [(1.0, Some(MM)), (1000.0, Some(METRE)), (25.4, None)] {
        let mut w = Writer::default();
        let unit = unit.map_or_else(|| inch(&mut w), str::to_string);
        let context = w.context(&unit, RAD, "1.E-07");
        let shell = w.block(CUBE.0, CUBE.1, true);
        let solid = w.solid(shell);
        let shape = w.representation(&[solid], context);
        w.product("block", shape);
        let import = w.read();
        assert_eq!(import.rejected, []);
        assert_eq!(import.notes, Vec::<String>::new());
        let m = mass(&import.parts[0].brep);
        close(m.volume, 24.0 * scale * scale * scale, 1.0e-12);
        close(m.centroid.z, 5.0 * scale, 1.0e-12);
        assert_eq!((import.parts[0].name.as_str(), import.parts[0].brep.face_count()), ("block", 6));
        assert_eq!(import.parts[0].repairs, Vec::<String>::new());
    }
}

#[test]
fn a_cone_in_degrees() {
    let mut w = Writer::default();
    let rad = w.add(RAD);
    let m = w.add(&format!("PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE(0.0174532925199433),#{rad})"));
    let d = w.add("DIMENSIONAL_EXPONENTS(0.,0.,0.,0.,0.,0.,0.)");
    let context = w.context(MM, &format!("(CONVERSION_BASED_UNIT('DEGREE',#{m})NAMED_UNIT(#{d})PLANE_ANGLE_UNIT())"), "1.E-07");
    // Radius 5 at the bottom, 8 at the top, 3 high: 45 degrees.
    let mut rims = Vec::new();
    for (r, z) in [(5.0, 0.0), (8.0, 3.0)] {
        let v = w.vertex([r, 0.0, z]);
        let a = w.axes([0.0, 0.0, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let c = w.add(&format!("CIRCLE('',#{a},{r:?})"));
        rims.push((w.add(&format!("EDGE_CURVE('',#{v},#{v},#{c},.T.)")), a));
    }
    let cone = w.add(&format!("CONICAL_SURFACE('',#{},5.,45.)", rims[0].1));
    let (low, high) = (w.add(&format!("PLANE('',#{})", rims[0].1)), w.add(&format!("PLANE('',#{})", rims[1].1)));
    let faces = [
        w.face(cone, true, &[vec![(rims[0].0, true)], vec![(rims[1].0, false)]]),
        w.face(low, false, &[vec![(rims[0].0, false)]]),
        w.face(high, true, &[vec![(rims[1].0, true)]]),
    ];
    let shell = w.add(&format!("CLOSED_SHELL('',(#{},#{},#{}))", faces[0], faces[1], faces[2]));
    let solid = w.solid(shell);
    let shape = w.representation(&[solid], context);
    w.product("frustum", shape);
    let import = w.read();
    assert_eq!(import.rejected, []);
    close(mass(&import.parts[0].brep).volume, PI * 3.0 / 3.0 * (25.0 + 40.0 + 64.0), 1.0e-9);
}

#[test]
fn a_ball_a_ring_and_a_void() {
    let mut w = Writer::default();
    let context = w.millimetres();
    let ball = w.ball([1.0, 2.0, 3.0], 5.0, true);
    let ball = w.solid(ball);
    // A ring whose one face says nothing about its boundary but a point.
    let v = w.vertex([12.0, 0.0, 0.0]);
    let l = w.add(&format!("VERTEX_LOOP('',#{v})"));
    let b = w.add(&format!("FACE_BOUND('',#{l},.T.)"));
    let a = w.axes([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let s = w.add(&format!("TOROIDAL_SURFACE('',#{a},10.,2.)"));
    let f = w.add(&format!("ADVANCED_FACE('',(#{b}),#{s},.T.)"));
    let shell = w.add(&format!("CLOSED_SHELL('',(#{f}))"));
    let ring = w.solid(shell);
    let outer = w.block([-10.0; 3], [10.0; 3], true);
    let inner = w.ball([1.0, 1.0, 1.0], 3.0, true);
    let turned = w.add(&format!("ORIENTED_CLOSED_SHELL('',*,#{inner},.F.)"));
    let hollow = w.add(&format!("BREP_WITH_VOIDS('',#{outer},(#{turned}))"));
    let shape = w.representation(&[ball, ring, hollow], context);
    w.product("three", shape);
    let import = w.read();
    assert_eq!(import.rejected, []);
    let volumes: Vec<f64> = import.parts.iter().map(|p| mass(&p.brep).volume).collect();
    close(volumes[0], 4.0 / 3.0 * PI * 125.0, 1.0e-10);
    close(volumes[1], 2.0 * PI * PI * 40.0, 1.0e-10);
    close(volumes[2], 8000.0 - 36.0 * PI, 1.0e-10);
}

#[test]
fn a_solid_written_inside_out_is_turned_and_said() {
    let mut w = Writer::default();
    let context = w.millimetres();
    let shell = w.block(CUBE.0, CUBE.1, false);
    let solid = w.solid(shell);
    let shape = w.representation(&[solid], context);
    w.product("block", shape);
    let import = w.read();
    close(mass(&import.parts[0].brep).volume, 24.0, 1.0e-12);
    assert!(import.parts[0].repairs.iter().any(|r| r.contains("inside out")), "{:?}", import.parts[0].repairs);
}

#[test]
fn a_faceted_solid() {
    let mut w = Writer::default();
    let context = w.millimetres();
    // A right corner of sides 2, 3 and 4.
    let p: Vec<u64> = [[0.0; 3], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 4.0]].into_iter().map(|p| w.point(p)).collect();
    let mut faces = Vec::new();
    for (ring, origin, normal, x) in [
        ([0, 2, 1], [0.0; 3], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
        ([0, 1, 3], [0.0; 3], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
        ([0, 3, 2], [0.0; 3], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([1, 2, 3], [2.0, 0.0, 0.0], [6.0, 4.0, 3.0], [-2.0, 3.0, 0.0]),
    ] {
        let l = w.add(&format!("POLY_LOOP('',(#{},#{},#{}))", p[ring[0]], p[ring[1]], p[ring[2]]));
        let b = w.add(&format!("FACE_OUTER_BOUND('',#{l},.T.)"));
        let a = w.axes(origin, normal, x);
        let s = w.add(&format!("PLANE('',#{a})"));
        faces.push(format!("#{}", w.add(&format!("FACE_SURFACE('',(#{b}),#{s},.T.)"))));
    }
    let shell = w.add(&format!("CLOSED_SHELL('',({}))", faces.join(",")));
    let solid = w.add(&format!("FACETED_BREP('',#{shell})"));
    let shape = w.representation(&[solid], context);
    w.product("corner", shape);
    let import = w.read();
    assert_eq!(import.rejected, []);
    close(mass(&import.parts[0].brep).volume, 4.0, 1.0e-12);
}

/// A block two levels down, turned a quarter about z and moved at each, the parts of the assembly in different units.
#[test]
fn an_assembly_of_assemblies() {
    for backwards in [false, true] {
        let mut w = Writer::default();
        let (mm, metre) = (w.millimetres(), w.context(METRE, RAD, "1.E-07"));
        let shell = w.block(CUBE.0, CUBE.1, true);
        let solid = w.solid(shell);
        let here = w.axes([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let part_shape = w.representation(&[solid, here], mm);
        let part = w.product("part", part_shape);
        // 0.01 m is 10 mm.
        let there = w.axes([0.01, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        let group_here = w.axes([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let group_shape = w.representation(&[there, group_here], metre);
        let group = w.product("group", group_shape);
        let top = w.axes([0.0, 0.0, 100.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        let top_shape = w.representation(&[top], mm);
        let root = w.product("root", top_shape);
        w.place((group, group_shape), (part, part_shape), here, there);
        w.place((root, top_shape), (group, group_shape), group_here, top);
        if backwards {
            // The relation the other way round, as some writers have it.
            let (a, b) = (format!("RELATIONSHIP('','',#{part_shape},#{group_shape})"), format!("RELATIONSHIP('','',#{group_shape},#{part_shape})"));
            let (c, d) = (format!("TRANSFORMATION('','',#{here},#{there})"), format!("TRANSFORMATION('','',#{there},#{here})"));
            assert!(w.data.contains(&a) && w.data.contains(&c));
            w.data = w.data.replace(&a, &b).replace(&c, &d);
        }
        let import = w.read();
        assert_eq!((import.parts.len(), import.instances.len()), (1, 1), "{:?}", import.notes);
        assert_eq!(import.instances[0].path, ["root", "group", "part"]);
        // (2, 3.5, 5) → (10 − 3.5, 2, 5) → (−2, 6.5, 105)
        let c = mass(&import.placed().unwrap()[0]).centroid;
        assert!((c.x + 2.0).abs() < 1.0e-9 && (c.y - 6.5).abs() < 1.0e-9 && (c.z - 105.0).abs() < 1.0e-9, "{c:?}");
    }
}

#[test]
fn mapped_items() {
    let mut w = Writer::default();
    let context = w.millimetres();
    let shell = w.block(CUBE.0, CUBE.1, true);
    let solid = w.solid(shell);
    let origin = w.axes([1.0, 2.0, 3.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let inner = w.representation(&[solid], context);
    let map = w.add(&format!("REPRESENTATION_MAP(#{origin},#{inner})"));
    let mut items = Vec::new();
    for x in [0.0, 50.0, 100.0] {
        let target = w.axes([x, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        items.push(w.add(&format!("MAPPED_ITEM('',#{map},#{target})")));
    }
    let shape = w.representation(&items, context);
    w.product("three", shape);
    let import = w.read();
    assert_eq!((import.parts.len(), import.instances.len()), (1, 3));
    let last = mass(&import.placed().unwrap()[2]).centroid;
    assert!((last.x - 101.0).abs() < 1.0e-9 && (last.y - 1.5).abs() < 1.0e-9 && (last.z - 2.0).abs() < 1.0e-9, "{last:?}");
}

#[test]
fn an_open_shell_is_refused_with_a_reason() {
    let mut w = Writer::default();
    let context = w.millimetres();
    let shell = w.block(CUBE.0, CUBE.1, true);
    let solid = w.solid(shell);
    let shape = w.representation(&[solid], context);
    w.product("box without a lid", shape);
    // Take the last face out of the shell.
    let at = w.data.find("CLOSED_SHELL").unwrap();
    let end = at + w.data[at..].find("))").unwrap();
    let comma = w.data[..end].rfind(',').unwrap();
    w.data.replace_range(comma..end, "");
    let import = w.read();
    assert!(import.parts.is_empty() && import.instances.is_empty());
    assert_eq!(import.rejected.len(), 1);
    assert!(!import.rejected[0].reasons.is_empty());
}

/// What the reader does not know is listed by type.
#[test]
fn what_was_not_read_is_counted() {
    let mut w = Writer::default();
    let context = w.millimetres();
    let shell = w.block(CUBE.0, CUBE.1, true);
    let solid = w.solid(shell);
    let shape = w.representation(&[solid], context);
    w.product("block", shape);
    w.add("COLOUR_RGB('',1.,0.,0.)");
    w.add("COLOUR_RGB('',1.,1.,0.)");
    let import = w.read();
    assert_eq!(import.unread.get("COLOUR_RGB"), Some(&2));
    assert!(!import.unread.contains_key("ADVANCED_FACE") && !import.unread.contains_key("CARTESIAN_POINT"), "{:?}", import.unread);
}

/// A prism 3 high whose section is what a curve cuts off with its chord, from `from` to `to` in the plane z = 0. The chord is a
/// polyline, the wall the curve swept, the lid an offset of the floor.
fn cut_off(curve: impl Fn(&mut Writer, f64) -> u64, from: [f64; 2], to: [f64; 2]) -> f64 {
    let mut w = Writer::default();
    let context = w.millimetres();
    let mut vertices = Vec::new();
    let mut edges = Vec::new();
    for z in [0.0, 3.0] {
        let (a, b) = ([from[0], from[1], z], [to[0], to[1], z]);
        let (va, vb) = (w.vertex(a), w.vertex(b));
        let c = curve(&mut w, z);
        let arc = w.add(&format!("EDGE_CURVE('',#{va},#{vb},#{c},.T.)"));
        let (pa, pb) = (w.point(a), w.point(b));
        let l = w.add(&format!("POLYLINE('',(#{pa},#{pb}))"));
        let chord = w.add(&format!("EDGE_CURVE('',#{va},#{vb},#{l},.T.)"));
        vertices.push([(a, va), (b, vb)]);
        edges.push((arc, chord, c));
    }
    let (at_a, at_b) = (w.line(vertices[0][0], vertices[1][0]), w.line(vertices[0][1], vertices[1][1]));
    let up = w.direction([0.0, 0.0, 1.0]);
    let up = w.add(&format!("VECTOR('',#{up},1.)"));
    let wall = w.add(&format!("SURFACE_OF_LINEAR_EXTRUSION('',#{},#{up})", edges[0].2));
    let floor_axes = w.axes([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let floor = w.add(&format!("PLANE('',#{floor_axes})"));
    let lid = w.add(&format!("OFFSET_SURFACE('',#{floor},3.,.F.)"));
    let side_axes = w.axes([from[0], from[1], 0.0], [to[1] - from[1], from[0] - to[0], 0.0], [0.0, 0.0, 1.0]);
    let side = w.add(&format!("PLANE('',#{side_axes})"));
    let side = w.add(&format!("RECTANGULAR_TRIMMED_SURFACE('',#{side},-9.,9.,-9.,9.,.T.,.T.)"));
    // The curve turns with its chord on its left, seen from above, so its sweep looks outward.
    let faces = [
        w.face(wall, true, &[vec![(edges[0].0, true), (at_b, true), (edges[1].0, false), (at_a, false)]]),
        w.face(side, false, &[vec![(edges[0].1, false), (at_a, true), (edges[1].1, true), (at_b, false)]]),
        w.face(floor, false, &[vec![(edges[0].1, true), (edges[0].0, false)]]),
        w.face(lid, true, &[vec![(edges[1].0, true), (edges[1].1, false)]]),
    ];
    let shell = w.add(&format!("CLOSED_SHELL('',(#{},#{},#{},#{}))", faces[0], faces[1], faces[2], faces[3]));
    let solid = w.solid(shell);
    let shape = w.representation(&[solid], context);
    w.product("segment", shape);
    let import = w.read();
    assert_eq!(import.rejected, []);
    assert_eq!(import.parts[0].repairs, Vec::<String>::new());
    assert!(import.parts[0].tolerance.linear < 2.0e-6);
    mass(&import.parts[0].brep).volume
}

#[test]
fn every_conic() {
    let axes = |w: &mut Writer, z: f64| w.axes([0.0, 0.0, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    // x = y² / 8 up to x = 2, run downwards.
    let parabola = |w: &mut Writer, z: f64| {
        let a = w.axes([0.0, 0.0, z], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
        let c = w.add(&format!("PARABOLA('',#{a},2.)"));
        w.add(&format!("TRIMMED_CURVE('',#{c},(PARAMETER_VALUE(-1.)),(PARAMETER_VALUE(1.)),.T.,.PARAMETER.)"))
    };
    close(cut_off(parabola, [2.0, 4.0], [2.0, -4.0]), 3.0 * 8.0 / 3.0 * 4.0, 1.0e-9);
    let (a, b) = (2.0, 1.5);
    let hyperbola = |w: &mut Writer, z: f64| {
        let axes = w.axes([0.0, 0.0, z], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
        let c = w.add(&format!("HYPERBOLA('',#{axes},{a:?},{b:?})"));
        w.add(&format!("TRIMMED_CURVE('',#{c},(PARAMETER_VALUE(-1.)),(PARAMETER_VALUE(1.)),.T.,.PARAMETER.)"))
    };
    let (c, s) = (1.0f64.cosh(), 1.0f64.sinh());
    close(cut_off(hyperbola, [a * c, b * s], [a * c, -b * s]), 3.0 * a * b * (c * s - 1.0), 1.0e-9);
    let ellipse = |w: &mut Writer, z: f64| {
        let axes = axes(w, z);
        w.add(&format!("ELLIPSE('',#{axes},3.,2.)"))
    };
    close(cut_off(ellipse, [0.0, -2.0], [0.0, 2.0]), 3.0 * 3.0 * PI, 1.0e-9);
    let trimmed = |w: &mut Writer, z: f64| {
        let axes = axes(w, z);
        let c = w.add(&format!("CIRCLE('',#{axes},2.)"));
        w.add(&format!("TRIMMED_CURVE('',#{c},(PARAMETER_VALUE(-1.5707963267949)),(PARAMETER_VALUE(1.5707963267949)),.T.,.PARAMETER.)"))
    };
    close(cut_off(trimmed, [0.0, -2.0], [0.0, 2.0]), 3.0 * 2.0 * PI, 1.0e-9);
}

/// The ball of radius 10 between the heights 0 and `10 sin(top)`, stretched by 1.3 along x: closed splines that are no
/// surface of revolution, written without the line they close on. `swapped` has the parameters the other way round.
fn stretched_ball(top: f64, swapped: bool) -> Writer {
    let mut w = Writer::default();
    let context = w.millimetres();
    // Quadratic arcs: of the section, and of the full turn in quarters.
    let half = 0.5 * top;
    let section = [(10.0, 0.0, 1.0), (10.0, 10.0 * half.tan(), half.cos()), (10.0 * top.cos(), 10.0 * top.sin(), 1.0)];
    let s = 0.5f64.sqrt();
    let turn = [
        (1.0, 0.0, 1.0),
        (1.0, 1.0, s),
        (0.0, 1.0, 1.0),
        (-1.0, 1.0, s),
        (-1.0, 0.0, 1.0),
        (-1.0, -1.0, s),
        (0.0, -1.0, 1.0),
        (1.0, -1.0, s),
        (1.0, 0.0, 1.0),
    ];
    let (columns, rows) = if swapped { (3, 9) } else { (9, 3) };
    let (mut points, mut weights) = (Vec::new(), Vec::new());
    for i in 0..columns {
        let (mut p, mut q) = (Vec::new(), Vec::new());
        for j in 0..rows {
            let ((x, y, a), (r, z, b)) = if swapped { (turn[j], section[i]) } else { (turn[i], section[j]) };
            p.push(format!("#{}", w.point([1.3 * r * x, r * y, z])));
            q.push(format!("{:?}", a * b));
        }
        points.push(format!("({})", p.join(",")));
        weights.push(format!("({})", q.join(",")));
    }
    let (round, across) = (("(3,2,2,2,3)", "(0.,1.,2.,3.,4.)"), ("(3,3)", "(0.,1.)"));
    let (u, v) = if swapped { (across, round) } else { (round, across) };
    let wall = w.add(&format!(
        "(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,2,({}),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS({},{},{},{},.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({}))REPRESENTATION_ITEM('')SURFACE())",
        points.join(","), u.0, v.0, u.1, v.1, weights.join(",")
    ));
    let (mut rims, mut faces) = (Vec::new(), Vec::new());
    for (r, z, _) in [section[0], section[2]] {
        if r < 1.0e-9 {
            continue;
        }
        let at = w.vertex([1.3 * r, 0.0, z]);
        let axes = w.axes([0.0, 0.0, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let c = w.add(&format!("ELLIPSE('',#{axes},{:?},{r:?})", 1.3 * r));
        let rim = w.add(&format!("EDGE_CURVE('',#{at},#{at},#{c},.T.)"));
        let plane = w.add(&format!("PLANE('',#{axes})"));
        let up = !rims.is_empty();
        faces.push(w.face(plane, up, &[vec![(rim, up)]]));
        rims.push(vec![(rim, !up)]);
    }
    faces.push(w.face(wall, !swapped, &rims));
    let faces: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
    let shell = w.add(&format!("CLOSED_SHELL('',({}))", faces.join(",")));
    let solid = w.solid(shell);
    let shape = w.representation(&[solid], context);
    w.product("ball", shape);
    w
}

#[test]
fn closed_spline_surfaces_without_a_seam() {
    let top = 0.8f64.asin();
    for (top, volume, faces) in [(top, 1.3 * PI * (800.0 - 512.0 / 3.0), 3), (0.5 * PI, 1.3 * PI * 2000.0 / 3.0, 2)] {
        for swapped in [false, true] {
            let import = stretched_ball(top, swapped).read();
            assert_eq!(import.rejected, [], "{top} {swapped}");
            let brep = &import.parts[0].brep;
            assert_eq!(brep.face_count(), faces);
            assert!(brep.face_ids().any(|f| matches!(brep.face(f).unwrap().surface, Surface::Nurbs(_))));
            close(mass(brep).volume, volume, 1.0e-10);
        }
    }
}
