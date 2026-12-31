// SPDX-License-Identifier: MIT OR Apache-2.0
//! STEP files written by hand for the tests.
#![allow(dead_code)]

use nodalia_brep::mass::{MassProperties, solid_properties};
use nodalia_brep::topology::Brep;
use nodalia_step::Import;
use std::fmt::Write;

/// A file as it is written, instance by instance.
#[derive(Default)]
pub struct Writer {
    pub data: String,
    pub last: u64,
}

impl Writer {
    pub fn add(&mut self, text: &str) -> u64 {
        self.last += 1;
        writeln!(self.data, "#{}={text};", self.last).unwrap();
        self.last
    }

    /// Units, and a context with them. `length` and `angle` are the unit instances.
    pub fn context(&mut self, length: &str, angle: &str, uncertainty: &str) -> u64 {
        let l = self.add(length);
        let a = self.add(angle);
        let s = self.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
        let u = self.add(&format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({uncertainty}),#{l},'distance_accuracy_value','')"));
        self.add(&format!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{u}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{l},#{a},#{s}))REPRESENTATION_CONTEXT('',''))"
        ))
    }

    pub fn millimetres(&mut self) -> u64 {
        self.context(MM, RAD, "1.E-07")
    }

    pub fn point(&mut self, p: [f64; 3]) -> u64 {
        self.add(&format!("CARTESIAN_POINT('',({:?},{:?},{:?}))", p[0], p[1], p[2]))
    }

    pub fn direction(&mut self, d: [f64; 3]) -> u64 {
        self.add(&format!("DIRECTION('',({:?},{:?},{:?}))", d[0], d[1], d[2]))
    }

    pub fn axes(&mut self, p: [f64; 3], z: [f64; 3], x: [f64; 3]) -> u64 {
        let (p, z, x) = (self.point(p), self.direction(z), self.direction(x));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{p},#{z},#{x})"))
    }

    pub fn vertex(&mut self, p: [f64; 3]) -> u64 {
        let p = self.point(p);
        self.add(&format!("VERTEX_POINT('',#{p})"))
    }

    pub fn line(&mut self, a: ([f64; 3], u64), b: ([f64; 3], u64)) -> u64 {
        let p = self.point(a.0);
        let d = self.direction([b.0[0] - a.0[0], b.0[1] - a.0[1], b.0[2] - a.0[2]]);
        let v = self.add(&format!("VECTOR('',#{d},1.)"));
        let l = self.add(&format!("LINE('',#{p},#{v})"));
        self.add(&format!("EDGE_CURVE('',#{},#{},#{l},.T.)", a.1, b.1))
    }

    pub fn face(&mut self, surface: u64, same_sense: bool, loops: &[Vec<(u64, bool)>]) -> u64 {
        let mut bounds = Vec::new();
        for (n, l) in loops.iter().enumerate() {
            let uses: Vec<String> =
                l.iter().map(|&(e, forward)| self.add(&format!("ORIENTED_EDGE('',*,*,#{e},{})", flag(forward)))).map(|u| format!("#{u}")).collect();
            let l = self.add(&format!("EDGE_LOOP('',({}))", uses.join(",")));
            let kind = if n == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" };
            bounds.push(format!("#{}", self.add(&format!("{kind}('',#{l},.T.)"))));
        }
        self.add(&format!("ADVANCED_FACE('',({}),#{surface},{})", bounds.join(","), flag(same_sense)))
    }

    /// The closed shell of a box; `outward` false gives it inside out.
    pub fn block(&mut self, low: [f64; 3], high: [f64; 3], outward: bool) -> u64 {
        let corner = |i: usize| [[low, high][i & 1][0], [low, high][(i >> 1) & 1][1], [low, high][(i >> 2) & 1][2]];
        let vertices: Vec<u64> = (0..8).map(|i| self.vertex(corner(i))).collect();
        let mut edges = std::collections::HashMap::new();
        let mut faces = Vec::new();
        // Counter-clockwise from outside.
        for (ring, normal) in [
            ([0, 2, 3, 1], [0.0, 0.0, -1.0]),
            ([4, 5, 7, 6], [0.0, 0.0, 1.0]),
            ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
            ([2, 6, 7, 3], [0.0, 1.0, 0.0]),
            ([0, 4, 6, 2], [-1.0, 0.0, 0.0]),
            ([1, 3, 7, 5], [1.0, 0.0, 0.0]),
        ] {
            let mut uses = Vec::new();
            for k in 0..4 {
                let (a, b) = (ring[k], ring[(k + 1) % 4]);
                let e = *edges.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let (a, b) = (a.min(b), a.max(b));
                    self.line((corner(a), vertices[a]), (corner(b), vertices[b]))
                });
                uses.push((e, a < b));
            }
            if !outward {
                uses.reverse();
                uses.iter_mut().for_each(|u| u.1 = !u.1);
            }
            let x = [f64::abs(normal[1]), f64::abs(normal[2]), f64::abs(normal[0])];
            let axes = self.axes(corner(ring[0]), normal, x);
            let plane = self.add(&format!("PLANE('',#{axes})"));
            faces.push(format!("#{}", self.face(plane, outward, &[uses])));
        }
        self.add(&format!("CLOSED_SHELL('',({}))", faces.join(",")))
    }

    /// A whole sphere with no edge: its face is bounded by one point.
    pub fn ball(&mut self, centre: [f64; 3], radius: f64, outward: bool) -> u64 {
        let v = self.vertex([centre[0], centre[1], centre[2] + radius]);
        let l = self.add(&format!("VERTEX_LOOP('',#{v})"));
        let b = self.add(&format!("FACE_BOUND('',#{l},.T.)"));
        let a = self.axes(centre, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let s = self.add(&format!("SPHERICAL_SURFACE('',#{a},{radius:?})"));
        let f = self.add(&format!("ADVANCED_FACE('',(#{b}),#{s},{})", flag(outward)));
        self.add(&format!("CLOSED_SHELL('',(#{f}))"))
    }

    pub fn solid(&mut self, shell: u64) -> u64 {
        self.add(&format!("MANIFOLD_SOLID_BREP('body',#{shell})"))
    }

    pub fn representation(&mut self, items: &[u64], context: u64) -> u64 {
        let items: Vec<String> = items.iter().map(|i| format!("#{i}")).collect();
        self.add(&format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',({}),#{context})", items.join(",")))
    }

    /// A product with a shape; the answer is its definition.
    pub fn product(&mut self, name: &str, shape: u64) -> u64 {
        let p = self.add(&format!("PRODUCT('{name}','{name}','',$)"));
        let f = self.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{p})"));
        let d = self.add(&format!("PRODUCT_DEFINITION('design','',#{f},$)"));
        let s = self.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{d})"));
        self.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{s},#{shape})"));
        d
    }

    /// `child` in `parent`: `from` is an axis placement in the shape of the child, `to` in that of the parent.
    pub fn place(&mut self, parent: (u64, u64), child: (u64, u64), from: u64, to: u64) -> u64 {
        let n = self.add(&format!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#{},#{},$)", parent.0, child.0));
        let s = self.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{n})"));
        let t = self.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{to})"));
        let r = self.add(&format!(
            "(REPRESENTATION_RELATIONSHIP('','',#{},#{})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{t})SHAPE_REPRESENTATION_RELATIONSHIP())",
            child.1, parent.1
        ));
        self.add(&format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{r},#{s})"));
        n
    }

    pub fn file(&self) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
            self.data
        )
    }

    pub fn read(&self) -> Import {
        nodalia_step::read(self.file().as_bytes()).unwrap()
    }
}

pub const MM: &str = "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))";
pub const METRE: &str = "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.))";
pub const RAD: &str = "(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))";

pub fn flag(b: bool) -> &'static str {
    if b { ".T." } else { ".F." }
}

pub fn mass(b: &Brep) -> MassProperties {
    solid_properties(b, b.solid_ids().next().unwrap()).unwrap()
}

#[track_caller]
pub fn close(a: f64, b: f64, relative: f64) {
    assert!((a - b).abs() <= relative * b.abs().max(1.0e-9), "{a} instead of {b}");
}

pub fn repository(path: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests").join(path);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
