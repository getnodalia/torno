// SPDX-License-Identifier: MIT OR Apache-2.0
//! Files that are cut short, damaged or made to hurt: each must come to an answer, in time.

mod common;

use common::{Writer, repository};
use std::time::{Duration, Instant};

const SMALL: &[&str] = &[
    "step-conformance/cylinder_twice.step",
    "step-conformance/cylinder_nurbs.step",
    "step-conformance/cone_point_vertex.step",
    "step-conformance/dome_nurbs.step",
    "step-conformance/torus_ring_nurbs.step",
    "step-regressions/torus_patch_and_rest_revolved.step",
    "step-regressions/hole_round_revolved.step",
];

/// Most of these take a hundredth of a second.
const LONGEST: Duration = Duration::from_secs(20);

/// Read it, and check that everything given out can be used.
#[track_caller]
fn survives(data: &[u8]) {
    // Kept for a failure to be looked at.
    let kept = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}.step", std::thread::current().name().unwrap_or("hostile")));
    let started = Instant::now();
    if let Ok(import) = nodalia_step::read(data) {
        for r in &import.rejected {
            if r.reasons.iter().any(|r| r.contains("internal error")) {
                std::fs::write(&kept, data).unwrap();
                panic!("{r:?} in {}", kept.display());
            }
        }
        assert!(import.parts.iter().all(|p| p.brep.validate(&p.tolerance).is_valid()));
        let _ = import.placed();
    }
    if started.elapsed() > LONGEST {
        std::fs::write(&kept, data).unwrap();
        panic!("{:?} for {}", started.elapsed(), kept.display());
    }
}

/// A small generator, so that a failure can be made again.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

#[test]
fn cut_short_anywhere() {
    for file in SMALL {
        let data = repository(file);
        for k in 0..60 {
            survives(&data[..data.len() * k / 60]);
        }
    }
}

#[test]
fn damaged_bytes() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for file in SMALL {
        let data = repository(file);
        for _ in 0..rounds(120) {
            let mut d = data.clone();
            for _ in 0..1 + random.below(6) {
                let at = random.below(d.len());
                match random.below(4) {
                    0 => d[at] = b"(),;#'$*.0123456789E-+"[random.below(22)],
                    1 => d[at] = random.below(256) as u8,
                    2 => {
                        d.remove(at);
                    }
                    _ => {
                        let n = random.below(40).min(d.len() - at);
                        let piece = d[at..at + n].to_vec();
                        let to = random.below(d.len());
                        d.splice(to..to, piece);
                    }
                }
            }
            survives(&d);
        }
    }
}

/// Numbers and references that are well written and wrong.
#[test]
fn damaged_values() {
    let mut random = Random(0x1234_5678_9abc_def1);
    let odd = ["0.", "-1.", "1.E300", "-1.E300", "1.E-300", "1.E999", "9223372036854775807", "-9223372036854775808", "$", "*", "()", ".F.", "''"];
    for file in SMALL {
        let text = String::from_utf8(repository(file)).unwrap();
        let start = text.find("DATA;").unwrap();
        let numbers: Vec<(usize, usize)> = {
            let b = text.as_bytes();
            let mut out = Vec::new();
            let mut i = start;
            while i < b.len() {
                let from = i;
                while i < b.len() && (b[i].is_ascii_digit() || b"#.-+E".contains(&b[i])) {
                    i += 1;
                }
                if i > from && from > 0 && b"(,".contains(&b[from - 1]) {
                    out.push((from, i));
                }
                i = i.max(from + 1);
            }
            out
        };
        for _ in 0..rounds(200) {
            let (a, b) = numbers[random.below(numbers.len())];
            let new = if text.as_bytes()[a] == b'#' && random.below(3) > 0 {
                format!("#{}", 1 + random.below(110))
            } else {
                odd[random.below(odd.len())].to_string()
            };
            survives(format!("{}{new}{}", &text[..a], &text[b..]).as_bytes());
        }
    }
}

/// More rounds when asked: `NODALIA_STEP_ROUNDS=20` for twenty times as many.
fn rounds(usual: usize) -> usize {
    usual * std::env::var("NODALIA_STEP_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(1)
}

fn around(data: &str) -> Vec<u8> {
    format!("ISO-10303-21;HEADER;FILE_SCHEMA(('X'));ENDSEC;DATA;{data}ENDSEC;END-ISO-10303-21;").into_bytes()
}

#[test]
fn what_refers_to_itself() {
    for data in [
        "#1=MANIFOLD_SOLID_BREP('',#1);",
        "#1=MANIFOLD_SOLID_BREP('',#2);#2=ORIENTED_CLOSED_SHELL('',*,#2,.T.);",
        "#1=MANIFOLD_SOLID_BREP('',#2);#2=CLOSED_SHELL('',(#3));#3=ORIENTED_FACE('',*,#3,.F.);",
        "#1=MANIFOLD_SOLID_BREP('',#2);#2=CLOSED_SHELL('',(#3));#3=ADVANCED_FACE('',(#4),#6,.T.);#4=FACE_BOUND('',#5,.T.);#5=EDGE_LOOP('',(#7));#6=OFFSET_SURFACE('',#6,1.,.F.);#7=ORIENTED_EDGE('',*,*,#7,.T.);",
        "#1=MANIFOLD_SOLID_BREP('',#2);#2=CLOSED_SHELL('',(#3));#3=ADVANCED_FACE('',(#4),#6,.T.);#4=FACE_BOUND('',#5,.T.);#5=VERTEX_LOOP('',#5);#6=RECTANGULAR_TRIMMED_SURFACE('',#8,0.,1.,0.,1.,.T.,.T.);#8=CURVE_BOUNDED_SURFACE('',#6,(),.T.);",
        "#1=(LENGTH_UNIT()NAMED_UNIT(*)CONVERSION_BASED_UNIT('X',#2));#2=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(2.),#1);#3=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#1))REPRESENTATION_CONTEXT('',''));#4=SHAPE_REPRESENTATION('',(#5),#3);#5=MANIFOLD_SOLID_BREP('',#6);",
    ] {
        survives(&around(data));
        let import = nodalia_step::read(&around(data)).unwrap();
        assert!(import.parts.is_empty());
        assert_eq!(import.rejected.len(), 1, "{data}");
    }
}

/// Assemblies inside themselves, and ones that double at every level.
#[test]
fn assemblies_without_an_end() {
    let mut w = Writer::default();
    let context = w.millimetres();
    let shell = w.block([0.0; 3], [1.0; 3], true);
    let solid = w.solid(shell);
    let axes = w.axes([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let shape = w.representation(&[solid, axes], context);
    let first = (w.product("0", shape), shape);
    let mut below = first;
    let mut all = Vec::new();
    for level in 1..60 {
        let shape = w.representation(&[axes], context);
        let product = (w.product(&level.to_string(), shape), shape);
        w.place(product, below, axes, axes);
        w.place(product, below, axes, axes);
        all.push(product);
        below = product;
    }
    let started = Instant::now();
    let import = w.read();
    assert!(import.notes.iter().any(|n| n.contains("left out")), "{:?}", import.notes);
    assert_eq!(import.parts.len(), 1);
    assert!(started.elapsed() < Duration::from_secs(60));
    // Now the lowest holds the highest too.
    w.place(first, below, axes, axes);
    let import = w.read();
    assert!(import.notes.iter().any(|n| n.contains("no root")), "{:?}", import.notes);
    assert_eq!((import.parts.len(), import.instances.len()), (1, 1));

    let mut w = Writer::default();
    let context = w.millimetres();
    let axes = w.axes([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let next = w.last + 1;
    w.add(&format!("SHAPE_REPRESENTATION('',(#{},#{}),#{context})", next + 2, next + 2));
    w.add(&format!("REPRESENTATION_MAP(#{axes},#{next})"));
    w.add(&format!("MAPPED_ITEM('',#{},#{axes})", next + 1));
    w.product("loop", next);
    assert!(w.read().notes.iter().any(|n| n.contains("mapped into itself")));
}

#[test]
fn sizes_that_do_not_fit() {
    // Knots that say there are more of them than anything could hold.
    let spline = "#9=B_SPLINE_CURVE_WITH_KNOTS('',3,(#10,#10,#10,#10),.UNSPECIFIED.,.F.,.F.,(9223372036854775807,4),(0.,1.),.UNSPECIFIED.);";
    for (curve, id) in [(spline, 9), ("#9=B_SPLINE_CURVE('',9223372036854775807,(#10,#10),.UNSPECIFIED.,.F.,.F.);", 9), ("", 9)] {
        survives(&around(&format!(
            "#1=MANIFOLD_SOLID_BREP('',#2);#2=CLOSED_SHELL('',(#3));#3=ADVANCED_FACE('',(#4),#12,.T.);#4=FACE_BOUND('',#5,.T.);#5=EDGE_LOOP('',(#6));#6=ORIENTED_EDGE('',*,*,#7,.T.);#7=EDGE_CURVE('',#8,#8,#{id},.T.);#8=VERTEX_POINT('',#10);{curve}#10=CARTESIAN_POINT('',(0.,0.,0.));#11=AXIS2_PLACEMENT_3D('',#10,$,$);#12=PLANE('',#11);"
        )));
    }
    survives(&around(&format!("#1=X({});", "(".repeat(1_000_000))));
    survives(&around(&format!("#1=X({}0{});", "(".repeat(1_000_000), ")".repeat(1_000_000))));
    survives(&around(&"#1=X('".repeat(100_000)));
    survives(&[b'#'; 1_000_000]);
    survives(&around(&format!("#1=MANIFOLD_SOLID_BREP('',#2);#2=CLOSED_SHELL('',({}#1));", "#1,".repeat(200_000))));
    assert!(nodalia_step::read(b"").is_err());
    assert!(nodalia_step::read(b"solid ascii stl").is_err());
}
