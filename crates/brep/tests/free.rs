// SPDX-License-Identifier: MIT OR Apache-2.0
//! Solids whose faces are on NURBS surfaces: mass properties, checks and meshes against closed forms and against the same solid
//! on analytic surfaces.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::mass::{Inertia, solid_inertia, solid_properties};
use nodalia_brep::nurbs::{NurbsCurve, NurbsSurface};
use nodalia_brep::surface::Surface;
use nodalia_brep::tessellate::tessellate;
use nodalia_brep::topology::{Brep, FaceId};
use nodalia_brep::{Frame, Tolerance, Vec3, build};
use std::f64::consts::{PI, TAU};

const T: Tolerance = Tolerance::DEFAULT;

fn tilted() -> Frame {
    Frame::new(Vec3::new(4.0, -7.0, 2.0), Vec3::new(0.3, 0.5, 1.0), Some(Vec3::X)).unwrap()
}

fn line(a: Vec3, b: Vec3) -> NurbsCurve {
    NurbsCurve::new(1, vec![0.0, 0.0, 1.0, 1.0], vec![a, b], vec![1.0; 2]).unwrap()
}

/// A surface as an exact NURBS surface with the same natural normal, wide enough for `points`. Where it goes round it starts at
/// the longitude `start`.
fn as_nurbs(s: &Surface, points: &[Vec3], start: f64) -> NurbsSurface {
    let f = *s.frame().unwrap();
    let uv: Vec<_> = points.iter().map(|p| s.parameters(*p, None).unwrap()).collect();
    let range = |k: usize| {
        let x = uv.iter().map(|p| if k == 0 { p.x } else { p.y });
        (x.clone().fold(f64::MAX, f64::min), x.fold(f64::MIN, f64::max))
    };
    let (lo, hi) = range(1);
    let half = Frame::from_xy(f.origin, f.x * start.cos() + f.y * start.sin(), f.z).unwrap();
    let along = |p: f64, q: f64| line(s.point(start, p), s.point(start, q));
    let turned = |c: &NurbsCurve| NurbsSurface::revolved(c, &f, TAU).unwrap();
    match s {
        Surface::Plane(_) => {
            let (a, b) = range(0);
            NurbsSurface::ruled(
                &line(s.point(a - 1.0, lo - 0.5), s.point(b + 0.7, lo - 0.5)),
                &line(s.point(a - 1.0, hi + 1.0), s.point(b + 0.7, hi + 1.0)),
            )
            .unwrap()
        }
        Surface::Cylinder(_) => turned(&along(lo - 0.3, hi + 0.2)),
        // To the apex, round which the rim closes.
        Surface::Cone(_) => turned(&along(lo.min(0.0), hi.max(0.0))),
        Surface::Sphere(b) => turned(&NurbsCurve::arc(&half, b.radius, -PI / 2.0, PI).unwrap()),
        Surface::Torus(t) => {
            let tube = Frame { origin: f.origin + half.x * t.major, ..half };
            turned(&NurbsCurve::arc(&tube, t.minor, 0.4, TAU).unwrap())
        }
        _ => panic!("not an analytic surface"),
    }
}

/// The solid with the surface of every face given by `of`.
fn with_surfaces(b: &Brep, mut of: impl FnMut(FaceId, &[Vec3]) -> Surface) -> Brep {
    let mut out = Brep::new();
    let v: Vec<_> = b.vertex_ids().map(|v| out.add_vertex(b.vertex(v).unwrap().point).unwrap()).collect();
    let e: Vec<_> = b
        .edge_ids()
        .map(|e| b.edge(e).unwrap())
        .map(|e| out.add_edge(e.curve.clone(), e.t0, e.t1, v[e.start.index()], v[e.end.index()]).unwrap())
        .collect();
    let solids: Vec<_> = b.solid_ids().map(|s| b.solid(s).unwrap().shells.clone()).collect();
    for shells in solids {
        let mut made = Vec::new();
        for s in shells {
            let mut faces = Vec::new();
            for &f in &b.shell(s).unwrap().faces {
                let (mut loops, mut points) = (Vec::new(), Vec::new());
                for l in b.face_loops(f).unwrap() {
                    let uses: Vec<_> = b.loop_(l).unwrap().coedges.iter().map(|&c| b.coedge(c).unwrap()).map(|c| (c.edge, c.reversed)).collect();
                    for (x, _) in &uses {
                        let x = b.edge(*x).unwrap();
                        points.extend((0..=16).map(|k| x.curve.point(x.t0 + (x.t1 - x.t0) * f64::from(k) / 16.0)));
                    }
                    loops.push(out.add_loop(&uses.iter().map(|u| (e[u.0.index()], u.1)).collect::<Vec<_>>()).unwrap());
                }
                faces.push(out.add_face(of(f, &points), b.face(f).unwrap().same_sense, loops[0], &loops[1..]).unwrap());
            }
            made.push(out.add_shell(&faces).unwrap());
        }
        out.add_solid(&made).unwrap();
    }
    out
}

fn free(b: &Brep, start: f64) -> Brep {
    with_surfaces(b, |f, points| Surface::Nurbs(Box::new(as_nurbs(&b.face(f).unwrap().surface, points, start))))
}

fn inertia(b: &Brep) -> Inertia {
    solid_inertia(b, b.solid_ids().next().unwrap()).unwrap()
}

fn close(a: f64, b: f64, within: f64, what: &str) {
    assert!((a - b).abs() <= within * b.abs().max(1.0e-300), "{what}: {a} instead of {b}, off by {:.1e}", (a / b - 1.0).abs());
}

fn valid(b: &Brep, what: &str) {
    let report = b.validate(&T);
    assert!(report.is_valid(), "{what}: {report}");
    assert!(report.shells.iter().all(|s| s.volume.is_some()), "{what}: {report}");
}

/// The volume, the area and the principal moments of inertia of density one, least first.
type Closed = (f64, f64, [f64; 3]);

fn whole_solids() -> Vec<(&'static str, Brep, Closed)> {
    let f = tilted();
    let (r, h) = (3.0, 8.0);
    let v = PI * r * r * h;
    let cylinder = (v, TAU * r * (r + h), [v * r * r / 2.0, v * (3.0 * r * r + h * h) / 12.0, v * (3.0 * r * r + h * h) / 12.0]);
    let w = 4.0 / 3.0 * PI * r.powi(3);
    let ball = (w, 4.0 * PI * r * r, [0.4 * w * r * r; 3]);
    let (big, a) = (6.0, 2.0);
    let t = 2.0 * PI * PI * big * a * a;
    let flat = t * (4.0 * big * big + 5.0 * a * a) / 8.0;
    let ring = (t, 4.0 * PI * PI * big * a, [flat, flat, t * (big * big + 0.75 * a * a)]);
    let c = PI * r * r * h / 3.0;
    let across = c * (0.15 * r * r + 0.0375 * h * h);
    let mut moments = [across, across, 0.3 * c * r * r];
    moments.sort_by(f64::total_cmp);
    let cone = (c, PI * r * (r + r.hypot(h)), moments);
    vec![
        ("cylinder", build::cylinder(&f, r, h, &T).unwrap(), cylinder),
        ("ball", build::sphere(&f, r, &T).unwrap(), ball),
        ("ring", build::torus(&f, big, a, &T).unwrap(), ring),
        ("cone", build::cone(&f, r, 0.0, h, &T).unwrap(), cone),
    ]
}

#[test]
fn spline_cylinders_balls_rings_and_cones_measure_as_their_formulas_say() {
    for (name, exact, (volume, area, moments)) in whole_solids() {
        for (kind, solid) in [("analytic", exact.clone()), ("spline", free(&exact, 0.0)), ("spline from 2 rad", free(&exact, 2.0))] {
            let what = format!("{name}, {kind}");
            valid(&solid, &what);
            let m = inertia(&solid);
            close(m.mass.volume, volume, 1e-10, &what);
            close(m.mass.area, area, 1e-9, &what);
            assert!(m.mass.centroid.distance(inertia(&exact).mass.centroid) < 1e-9, "{what}");
            for (got, want) in m.principal().into_iter().zip(moments) {
                close(got, want, 1e-9, &what);
            }
        }
    }
}

#[test]
fn trimmed_spline_faces_measure_as_the_analytic_ones() {
    let f = tilted();
    let at = |x: f64, y: f64, z: f64| f.to_world(Vec3::new(x, y, z));
    let block = |x: f64, y: f64, z: f64, a: f64, b: f64, c: f64| build::cuboid(&Frame { origin: at(x, y, z), ..f }, a, b, c, &T).unwrap();
    let across = Frame::new(at(-9.0, 0.3, 4.0), f.x, None).unwrap();
    let rod = build::cylinder(&f, 3.0, 8.0, &T).unwrap();
    let ball = build::sphere(&f, 3.0, &T).unwrap();
    let cases = [
        ("a rod with a cross hole", boolean(&rod, &build::cylinder(&across, 1.2, 18.0, &T).unwrap(), BooleanOp::Difference, &T)),
        ("a rod with a corner cut off", boolean(&rod, &block(0.5, 0.2, 5.0, 9.0, 9.0, 9.0), BooleanOp::Difference, &T)),
        ("a ball without an octant", boolean(&ball, &block(0.0, 0.0, 0.0, 9.0, 9.0, 9.0), BooleanOp::Difference, &T)),
        ("an octant of a ball", boolean(&ball, &block(0.0, 0.0, 0.0, 9.0, 9.0, 9.0), BooleanOp::Intersection, &T)),
        ("half a ball", boolean(&ball, &block(-9.0, -9.0, 0.0, 18.0, 18.0, 9.0), BooleanOp::Intersection, &T)),
        (
            "a ball with a hole beside its axis",
            boolean(&ball, &build::cylinder(&Frame { origin: at(1.0, 0.4, -5.0), ..f }, 0.9, 10.0, &T).unwrap(), BooleanOp::Difference, &T),
        ),
        ("a ball sliced beside its poles", boolean(&ball, &block(0.4, -9.0, -9.0, 9.0, 18.0, 18.0), BooleanOp::Intersection, &T)),
    ];
    for (name, solid) in cases {
        let solid = solid.unwrap();
        for start in [0.0, 1.1] {
            let what = format!("{name} from {start}");
            let spline = free(&solid, start);
            valid(&spline, &what);
            let (got, want) = (inertia(&spline), inertia(&solid));
            close(got.mass.volume, want.mass.volume, 1e-9, &what);
            close(got.mass.area, want.mass.area, 1e-8, &what);
            assert!(got.mass.centroid.distance(want.mass.centroid) < 1e-8, "{what}");
            for (a, b) in got.principal().into_iter().zip(want.principal()) {
                close(a, b, 1e-8, &what);
            }
        }
    }
}

#[test]
fn spline_faces_have_watertight_meshes_near_them() {
    for (name, exact, (volume, area, _)) in whole_solids() {
        let mesh = tessellate(&free(&exact, 0.7), 0.01).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(mesh.check().is_watertight(), "{name}: {:?}", mesh.check());
        assert!((mesh.volume() - volume).abs() < 0.015 * area, "{name}: {} against {volume}", mesh.volume());
        close(mesh.area(), area, 0.02, name);
    }
}

/// A box whose top is a spline surface over its own square, with the sides ruled down from it.
fn pillow(heights: &dyn Fn(f64, f64) -> f64) -> Brep {
    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
    let place = [0.0, 1.0, 3.0, 5.0, 6.0]; // Greville: x = 6u
    let points: Vec<Vec3> = place.iter().flat_map(|&x| place.map(|y| Vec3::new(x, y, heights(x, y)))).collect();
    let top = NurbsSurface::new(3, 3, knots.clone(), knots, 5, 5, points, vec![1.0; 25]).unwrap();
    let mut b = Brep::new();
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let low: Vec<_> = corners.iter().map(|c| b.add_vertex(Vec3::new(6.0 * c.0, 6.0 * c.1, 0.0)).unwrap()).collect();
    let high: Vec<_> = corners.iter().map(|c| b.add_vertex(top.point(c.0, c.1)).unwrap()).collect();
    let straight = |b: &mut Brep, p, q| {
        let (l, len) = nodalia_brep::curve::Line::through(b.vertex(p).unwrap().point, b.vertex(q).unwrap().point).unwrap();
        b.add_edge(nodalia_brep::curve::Curve::Line(l), 0.0, len, p, q).unwrap()
    };
    let bottom: Vec<_> = (0..4).map(|i| straight(&mut b, low[i], low[(i + 1) % 4])).collect();
    let up: Vec<_> = (0..4).map(|i| straight(&mut b, low[i], high[i])).collect();
    let sides = [top.along_u(0.0).unwrap(), top.along_v(1.0).unwrap(), top.along_u(1.0).unwrap(), top.along_v(0.0).unwrap()];
    // The first two run with the outline and the others against it.
    let rim: Vec<_> = (0..4)
        .map(|i| {
            let (s, e) = if i < 2 { (high[i], high[i + 1]) } else { (high[(i + 1) % 4], high[i]) };
            b.add_edge(nodalia_brep::curve::Curve::Nurbs(sides[i].clone()), 0.0, 1.0, s, e).unwrap()
        })
        .collect();
    let plane = |o: Vec3, z: Vec3| Surface::Plane(nodalia_brep::surface::Plane::new(Frame::new(o, z, None).unwrap()).unwrap());
    let mut faces = Vec::new();
    let l = b.add_loop(&[(bottom[3], true), (bottom[2], true), (bottom[1], true), (bottom[0], true)]).unwrap();
    faces.push(b.add_face(plane(Vec3::ZERO, -Vec3::Z), true, l, &[]).unwrap());
    let l = b.add_loop(&[(rim[0], false), (rim[1], false), (rim[2], true), (rim[3], true)]).unwrap();
    faces.push(b.add_face(Surface::Nurbs(Box::new(top)), true, l, &[]).unwrap());
    let out = [-Vec3::Y, Vec3::X, Vec3::Y, -Vec3::X];
    for i in 0..4 {
        let j = (i + 1) % 4;
        let l = b.add_loop(&[(bottom[i], false), (up[j], false), (rim[i], i < 2), (up[i], true)]).unwrap();
        let at = b.vertex(low[i]).unwrap().point;
        faces.push(b.add_face(plane(at, out[i]), true, l, &[]).unwrap());
    }
    let s = b.add_shell(&faces).unwrap();
    b.add_solid(&[s]).unwrap();
    b
}

#[test]
fn the_volume_under_a_spline_surface_is_the_sum_over_its_control_points() {
    let heights = |x: f64, y: f64| 3.0 + (x * 1.3 + 0.2).sin() + (0.7 * y * x + 1.0).cos();
    let b = pillow(&heights);
    valid(&b, "pillow");
    // With x and y even in the parameters, every basis function has the integral (width of its support) / 4.
    let weight = [0.5, 1.0, 1.0, 1.0, 0.5].map(|w| w / 4.0);
    let place = [0.0, 1.0, 3.0, 5.0, 6.0];
    let volume: f64 = (0..25).map(|k| 36.0 * weight[k / 5] * weight[k % 5] * heights(place[k / 5], place[k % 5])).sum();
    let m = solid_properties(&b, b.solid_ids().next().unwrap()).unwrap();
    close(m.volume, volume, 1e-11, "pillow");
    let mesh = tessellate(&b, 0.005).unwrap();
    assert!(mesh.check().is_watertight());
    close(mesh.volume(), volume, 2e-3, "its mesh");
}

#[test]
fn defects_of_spline_faces_are_found() {
    let exact = build::cylinder(&tilted(), 3.0, 8.0, &T).unwrap();
    // A wall 1e-4 mm too wide leaves its edges.
    let moved = with_surfaces(&exact, |f, points| match &exact.face(f).unwrap().surface {
        Surface::Cylinder(c) => {
            let wide = nodalia_brep::surface::Cylinder::new(c.frame, c.radius + 1.0e-4).unwrap();
            Surface::Nurbs(Box::new(as_nurbs(&Surface::Cylinder(wide), points, 0.0)))
        }
        other => other.clone(),
    });
    let report = moved.validate(&T);
    assert!(report.errors().any(|e| e.message.contains("leaves the surface")), "{report}");
    // A wall inside out: the loop goes round it the wrong way.
    let turned = with_surfaces(&exact, |f, points| {
        let s = as_nurbs(&exact.face(f).unwrap().surface, points, 0.0);
        Surface::Nurbs(Box::new(if matches!(exact.face(f).unwrap().surface, Surface::Cylinder(_)) { s.transposed() } else { s }))
    });
    let report = turned.validate(&T);
    assert!(report.errors().any(|e| e.message.contains("outer loop runs")), "{report}");
}
