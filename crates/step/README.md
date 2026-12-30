# nodalia-step

Nodalia's own reader of STEP files (ISO 10303-21; the B-rep geometry of AP203, AP214 and AP242), written in Rust from the
public standards. It makes solids of `nodalia-brep` and has no other dependency. Experimental: Torno does not use it yet, and
its STEP import and export are as they were.

```rust
let import = nodalia_step::read(&std::fs::read("part.step")?)?;
for solid in import.placed()? { /* a nodalia_brep::topology::Brep in millimetres */ }
for body in &import.rejected { eprintln!("#{} {}: {:?}", body.id, body.kind, body.reasons); }
```

`cargo run -p nodalia-step --example step_report -- file.step` prints what is made of a file.

## What is read

- **The text** (`part21`): every kind of value, complex instances, the string escapes, comments. An instance that is not well
  written is reported with its line and the rest is read.
- **Solids**: `MANIFOLD_SOLID_BREP`, `BREP_WITH_VOIDS`, `FACETED_BREP`; closed and oriented shells; advanced faces with edge,
  vertex and poly loops.
- **Surfaces**: plane, cylinder, cone, sphere, torus (degenerate too), linear extrusion, revolution, B-splines (rational or not,
  every knot form), offsets of the simple ones, trimmed surfaces by what they trim. A spline surface that is one of the simpler
  surfaces is made that surface, checked on a grid.
- **Curves**: line, circle, ellipse, parabola, hyperbola, B-splines, polylines, trimmed and surface curves by their
  space curve.
- **Units** of length and angle, by context, conversion-based ones included; the file's own uncertainty.
- **Assemblies**: `NEXT_ASSEMBLY_USAGE_OCCURRENCE` with an item-defined transformation or an operator that does not scale, and
  mapped items. A solid is made once and placed as often as the file says.

## What is given out

Only solids `Brep::validate` finds valid. Each says the tolerance it needed: from 1e-6 mm up to what the file states (between
1e-3 and 0.1 mm), and beyond that up to 3e-4 of its size but never above 0.1 mm, with a line in `repairs` that says so. Seams
are added where STEP leaves them out, edges shorter than the tolerance become points, a solid written inside out is turned; all
of it is listed in `repairs`.

## What is not

Open shells and surface models, wires, composite curves, meshes, solids given by their operations, names of faces, colours, layers, dimensions
and tolerances, properties, external references, scaled instances. Bodies among these are in `Import::rejected` with a reason;
the rest is counted by type in `Import::unread`.

## How well it reads

`tests/files.rs` checks the STEP files under `tests/` against closed forms: 22 of them, to 1e-9 or 1e-10 of their volume and
area (5e-5 for two files that are off on purpose). `grooved_shaft.step` reads as a valid solid that has no such check. `step-regressions/rod_doubled_edge.step` is refused: the rim of its bore runs
back and forth across it.

NIST's MBE PMI test cases (public domain, not in this repository) were read by hand with the example. All 32 files with a B-rep
solid give one valid solid whose volume, area and moments are measured, free-form faces included; the one with a mesh only
(`nist_ftc_08_asme1_ap242-e1-tg`) gives none and says so. Where the file states its volume as a property:

| File | Read (mm³) | Stated (mm³) | Difference |
|---|---|---|---|
| ctc_01 ap242-e1 | 14644823.354 | 14644822.636 | 5e-8 |
| ctc_01 ap203 with PMI | 14642823.529 | 14642797.519 | 1.8e-6 |
| ctc_02 ap242-e2, free-form faces | 47106814.74 | 47106788.03 | 6e-7 |
| ctc_03 ap242-e2 | 332122.907627 | 332122.907626 | under 1e-11 |
| ctc_03 ap203 with PMI | 331938.2644 | 331938.2592 | 1.6e-8 |
| ctc_04 ap242-e1 | 17519780.334 | 17519780.220 | 7e-9 |
| ctc_05 ap242-e1, free-form faces | 12694903.28 | 12694920.7 | 1.4e-6 |
| ftc_06 ap242-e2 | 3323557.192 | 3323556.505 | 2e-7 |
| ftc_07 ap242-e2, free-form faces | 1726411.9 | 1726247.6 | 1e-4 |
| stc_08 ap242-e3 | 503592.17724 | 503592.17524 | 4e-9 |
| stc_09 ap242-e3 | 136445.105 | 136465.161 | 1.5e-4 |
| stc_10 ap242-e2, free-form faces | 188312.77 | 188312.24 | 3e-6 |

The edges of ftc_07 ap242-e2 are up to 0.1 mm off their faces, and that is what its difference comes from: the AP203 file of the
same part, whose edges fit to 0.01 mm, gives 1726247.1. The difference of stc_09 is not explained; the two other files of the same
part give the volume read here.

## Rules

As `nodalia-brep`: no `unwrap`, `expect`, `panic!` or `unsafe` outside tests; files are hostile. Depth, chains, assemblies and
allocations have limits, and `tests/hostile.rs` reads files cut short, damaged, and written to refer to themselves.
