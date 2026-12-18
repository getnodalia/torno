# Industrial parity matrix

**Matrix version 16** · reviewed 2026-12-18 · target: parametric mechanical CAD that an engineer can
use for a whole job, not a demonstration. Self-assessed; where unsure, the lower maturity is written.

This page says, area by area, where Torno stands against what professional mechanical design,
detailing and manufacturing work needs. It does not compare against a named product and nothing in
it comes from commercial CAD (`skills/torno-ground-rules/SKILL.md`): the right answer for a number
is analytic, an invariant, or an independent open program run as an oracle (`docs/oracle.md`).
The ranked work list for the geometry kernel is [brep-roadmap.md](brep-roadmap.md); the feature
inventory is [features.md](features.md) (generated; registry breadth is not depth); the milestone
detail is [roadmap-detail.md](roadmap-detail.md).

## How to read it

Maturity uses one scale everywhere (the `nodalia-brep` README uses the same): **not implemented,
planned, experimental, partially functional, functional, validated, production-mature.**

- *functional* means it works on its own test cases and the reference rig (analytic answers,
  invariants, the kernel ladder, the oracle corpus).
- *validated* needs real designs from outside the rig, and *production-mature* needs a release
  cycle of use without regressions. **No row below claims either.**
- A row moves up only in a pull request that cites the test, case or measurement that justifies it,
  and bumps this page's version and revision history. A row never moves up because a menu item
  exists.

## The matrix

| Area | Maturity | Evidence today | Missing for industrial use |
|---|---|---|---|
| Own B-rep kernel (`nodalia-brep`) | experimental | Numerics, exact predicates, curves, surfaces, topology arena, validity checker, primitives, extrude and revolve, mass properties, watertight tessellation, closed-form analytic surface intersection, cutting edges and faces (holes included) with their exact inverses, trimming a curve to a face with its boundary crossings, and imprinting a curve on a face (neighbouring faces' edges split too), and a first boolean (union, intersection, difference) for planar solids in general position: 151 tests, std only, wasm builds. See its [README](../crates/brep/README.md). | Booleans beyond planar solids in general position: curved faces, coplanar and touching degenerate classes (ladder tier 02 is not passed by this kernel), multi-shell results, healing (M3); NURBS faces in mass and tessellation; fillets, shells, offsets, sweeps, lofts; STEP and record I/O; persistent naming; performance never measured. Torno does not use it. |
| Production kernel (vendored `solidcore`, a port of a third-party kernel, Apache-2.0) | functional | All 12 tiers of the [kernel ladder](kernel-ladder.md) pass (170 cases, analytic answers or invariants), 90 of 90 [oracle](oracle.md) cases pass. | It is not Nodalia's. Replacing it is the point of the rows above, only behind `crates/kernel` and only after the parity gates in [brep-roadmap.md](brep-roadmap.md) section 3. |
| Sketch constraint solver | functional | `crates/sketch` (about 41,000 lines, 548 tests): `conflicting_set` names a minimal set of constraints that cannot hold together (deletion filter over the solver, 8 tests including a 5-case diagnosis corpus), shown when a parameter edit is refused; constructive solving of rigid clusters ahead of a numerical solver, over-constraint refusal, drag re-solve per frame, the full create and modify tool set. | A benchmark corpus run in CI (the bench example and its timings are in `docs/perf.md`, run by hand; the conflict cases are unit tests); the remaining repairs listed under M1 in roadmap-detail. |
| Parametric regeneration (timeline) | partially functional | Feature timeline, parameters with units and expressions, dependency graph with cycle reporting, configurations; hostile-input fuzz over every command. | Persistent naming is done for the features listed in M5 but not through sheet metal, plastic, surface and emboss features; no regeneration stress corpus (long timelines, reorder and suppress, deep reference chains) with measured rebuild times. |
| Solid features (extrude, revolve, loft, sweep, coil, holes, threads, patterns, mirror, shell, draft, split) | functional | Ladder tiers 01 to 06, 09 and 10, oracle cases. | Behaviour on general free-form geometry is the kernel's limit, not measured here. |
| Fillets and chamfers | partially functional | Ladder tiers 07 (21 cases) and 08 (8). | General curved-edge chains and vertex blends (M3, estimated 30 hours at the last review). |
| Surfacing and NURBS | partially functional | Patch, trim, blend, match, ruled, extend, fair; curvature analysis. 6 of 14 pieces planned for the area exist. | Most of the surface toolset; continuity guarantees are not validated on real class-A style input. |
| Sheet metal | partially functional | Flanges, hems, closed corners, reliefs, folds, unfold, flat pattern with DXF export (ladder tier 12, 14 cases). | The per-edge flange options, bend allowance tables, forming tools, the extension requests in the sheet-metal milestone. |
| Assemblies, joints, motion, interference | partially functional | Components, joints, motion studies, exploded views, bill of materials, interference check. | Placement rules, linked sub-assemblies, fastener stacks, weldments; large-assembly performance is not measured. |
| Kinematic and dynamic mechanisms | experimental | `crates/dynamics`, motion studies, contact sets. | Validation against analytic mechanisms (four-bar, slider-crank, cam) with stated tolerances. |
| Drawings and detailing | experimental | Views, hidden-line removal, sheets, DXF export of a view; most of it lives on the `drawings` branch. | Merging that branch; dimensions and annotations to a drawing standard; section and detail views; title blocks and revisions. |
| Tolerances (dimensional, geometric) | not implemented | None. | A tolerance model on features and faces, feature control frames, stack-up. Needs persistent naming first. |
| CAM and toolpaths | experimental | `crates/cam` (`nodalia-cam`, std only, 40 tests): 2.5D facing, contour (inside, outside, on), concentric pocket with islands, straight slot (one line when as wide as the tool, a rounded-end pocket when wider), chamfer with a V cutter (width, included angle, flat tip), helical bore (G2/G3 arcs) for holes between one and two tool diameters, peck drilling, drilling as one canned cycle per hole (G81, or G83 with equal pecks; GRBL, which has none, gets the moves written out), depth passes; G-code for ISO and GRBL with the work offset (G54 to G59) and a check against the machine's travel that stops a program that leaves the box (arc bulges included); starting feeds and speeds from material, diameter and flutes (rule-of-thumb values, not a validated cutting model); a setup sheet (job, stock, tools, speeds, time); a tool library of named cutters (end mill, drill, V cutter, with feeds, speed, flutes and angle) kept in a file in the per-user data folder, saved, picked and deleted from the Manufacture window or with `cam.tool_save`, `cam.tools` and `cam.tool_delete`, and usable by name as the `tool` of any `cam.*` call. Tests check by sampling that a pocket reaches every point and gouges no wall or island, that a bore's centre stays on its circle with the cutter's edge on the wall, that a chamfer's cone breaks the edge at the width asked, and replay the emitted G-code to confirm every arc's two radii agree. Reachable as `cam.toolpath` and one `cam.<operation>` command per operation, plus `cam.setup`, `cam.feeds_speeds` and `cam.setup_sheet`, and from the Manufacture workspace's SETUP, 2D MILLING and DRILLING groups, which open one window (a rectangle, slot ends, bore centre or hole list typed in; job, tool and cut settings; the moves, cutting length, time and G-code, copied or saved; the setup sheet copied or saved). A stock given with the call is simulated: a sampled height map (cells of at most a few tenths of a millimetre, flat and V cutters, arcs and helixes walked in steps of half a cell) reports the volume removed, any rapid move that cuts material and any cut below the stock's bottom, and can be compared with a target surface to count overcut (gouge) and residual (uncut) cells; the window shows the three results. Its accuracy is about one cell and it checks the program's moves, not a controller's behaviour. Nothing is read from the design yet and nothing has been run on a machine. | Taking outlines from sketches and faces, picking geometry in the 3D view, a toolpath preview over the model, tool holders and tool numbers for a changer, ball and bull-nose cutters in the simulation and a stock that carries over from one operation to the next, helical entry for pockets and ramping, thread milling and tapping cycles, other canned cycles (tapping, boring, G76), rest machining, 3D milling (adaptive roughing, parallel, scallop), turning, more post-processors, verification of any post on a real controller. |
| Additive manufacturing | partially functional | STL, 3MF (with face tags), OBJ export, send to slicer. | Overhang, support and wall-thickness analysis, lattice generation, build orientation. |
| Composites | not implemented | None. | Ply definition, layup, draping, thickness and flat-pattern for plies. |
| Generative design and topology optimisation | not implemented | None. | A finite-element backend (shared with Vortia), a manufacturable-result post-process. |
| Aerodynamic geometry | experimental | Airfoil import (`crates/io/src/airfoil.rs`), lofts and sweeps. | Lifting-surface lofting with twist and taper laws, parametric wing and fuselage templates. |
| Interchange | partially functional | STEP, IGES, 3MF, STL, OBJ, DXF, glTF/GLB, PLY and XYZ point clouds, FreeCAD and Rhino files, URDF, KiCad import. | Real-file STEP check on the 33 NIST PMI files ([real-files.md](real-files.md)): 31 round trip without loss of faces, volume or area, one loses a face, one (tessellated) is not read, and no PMI is read or written; FreeCAD (148 of 160 open, 12 hold only wires), STEP from other programs (13 of 16 identical, two change), IGES (1 of 4 opens) and STL (30 of 41 identical) tried too, with the losses listed there; SLDPRT has no reader; the FreeCAD, Rhino and STEP code still comes from an external crate that is to be replaced by Nodalia's own; IGES and STEP export of free-form faces. |
| Native file format | functional | `.torno` (reads `.sc` and `.solidcore` too), format-version migrations, autosave and crash recovery. | A long-lived corpus of saved designs reopened by every release. |
| Rendering | partially functional | Render workspace with GPU rendering, materials, studio lighting, image export. | Material and light libraries; production-quality denoising targets. |
| Agent control | functional | CLI, control channel and MCP server drive the same commands; programmatic calls never open dialogs. | Schemas for every command (`crates/engine/src/schema/unconverted.txt` only shrinks). |
| Robustness | partially functional | No panics outside tests (clippy), `hostile_params_never_panic`, last-resort guard, crash reports; `nodalia-brep` refuses bad input with typed errors. | Fuzzing of every importer; mutation testing of the kernel crate. |
| Performance | planned | Some benchmarks in `tools/bench` and the ladder's per-case times. | Budgets per operation on 24 to 36 MP-class parts, assemblies of thousands of parts, and regression gates. |

## Dimensions and differentiation (CAM and Manufacture)

Three separate readings of the same area, so a high one never hides a low one. Each is marked
*measured* (a test or a run backs it), *estimated* (a judgement from the code) or *not evaluated*.

| Dimension | Reading | How it is known |
|---|---|---|
| A. Functional coverage | 2.5D milling, drilling, boring, chamfer, setup, feeds and speeds, setup sheet and a stock simulation exist; 3D milling, turning, tapping and boring cycles and geometry taken from the design do not. A named tool library exists. About a third of what a shop uses weekly. | estimated |
| B. Real-work readiness | Not ready: no program has been run on a machine, no post-processor has been checked on a real controller, the outlines are typed in. Fit for learning, for a first look at a program and for catching a rapid through material or a gouge. | estimated |
| C. Evidence quality | 40 geometric and library tests on the toolpaths and the simulation (analytic targets, sampled walls, G-code replay); no external oracle program, no real part, no machine. | measured (tests), not evaluated (real parts) |

What Torno does differently, and how far each point is shown. Nothing here claims that another
program lacks it: no competitor has been checked, so none is called exclusive.

| Idea | User problem | State | Evidence and limits |
|---|---|---|---|
| Name the constraints that cannot hold together | A sketch or parameter edit is refused with no hint which constraints fight. | Functional | `conflicting_set` names a minimal set (tests, 169 ms for 842 constraints, `docs/perf.md`); only the parameter-edit refusal uses it, not constraint-add or the UI. |
| Check a program against its stock before it leaves the computer | A rapid through material or a cut below the table breaks a tool or a fixture. | Experimental | `nodalia-cam::sim`, 8 tests; sampled to one cell; no holder or fixture collision. |
| Setup sheet and travel check from the same job | The operator gets the numbers the program was made with, and a program that leaves the machine's box is stopped. | Experimental | Tests on the sheet text and the travel check; never run on a machine. |
| Every command reachable by agent and script | Repeating a design or a check in a batch. | Functional | CLI, control channel and MCP dispatch the same commands (`hostile_params_never_panic`). |

Ideas still only proposals, not started: a manufacturability inspector on the design, a comparison
between two versions of a part, a link from requirements (Nexo) to the features that meet them,
and change evaluation through Vortia.

## What moves a row up

1. **Kernel path.** `nodalia-brep` follows the milestones in brep-roadmap.md. The order is fixed:
   M2 (intersection and the arena operations to cut faces) gates M3 (booleans), which gates
   fillets, shells, sweeps and sheet metal. If M2 or M3 stalls, the later milestones are not
   started; this page then says so.
2. **Gates before any switch.** A kernel operation is routed to `nodalia-brep` only through
   `crates/kernel`, only after its ladder tier and the matching oracle cases pass on it with
   `validate` clean on every result, behind a preference that defaults to the current kernel, and
   after a shadow period comparing volume, area, centroid and topology counts. No gate is weakened
   to pass.
3. **Solver and regeneration.** Before either row moves up there must be a committed benchmark
   corpus with timings and a conflict-diagnosis test set, run in CI.
4. **Everything else** needs a test that fails without the feature, a case with an analytic or
   independent answer, and an honest limits paragraph in the feature's documentation.

## Revision history

| Version | Date | Change |
|---|---|---|
| 1 | 2026-12-09 | First matrix. Kernel rows now include the arena operations for cutting edges and faces and their inverses (`split_edge`, `split_face`, `unsplit_edge`, `unsplit_face`). |
| 2 | 2026-12-09 | Kernel row: `split_face` handles faces with holes; new `trim_to_face` (sampled and refined against the edges) returns where a curve enters and leaves a face; tests 125 to 139. No row changes maturity. |
| 3 | 2026-12-09 | Kernel row: `Brep::imprint_curve` cuts a face along a curve and splits the edges it crosses in every face that shares them, transactionally; tests 139 to 145. No row changes maturity. |
| 4 | 2026-12-09 | Kernel row: first `boolean::boolean` (planar, general position, one-piece results; 114 random results match polygon clipping); `imprint_curves`; tests 145 to 151. The ladder's boolean tier is still passed only by the vendored kernel; no row changes maturity. |
| 5 | 2026-12-09 | Sketch solver row: `conflicting_set` (minimal conflicting constraint set by chunked deletion filter, work bound 600 solves, exact only as far as the local solver goes) and a refused parameter edit now names it; sketch tests 539 to 547. The benchmark corpus with CI timings is still missing, so the row stays functional. |
| 6 | 2026-12-09 | Sketch solver row: conflict-search timings on grids of up to 842 constraints (`docs/perf.md`, `solve_bench` example) and a grid diagnosis test; sketch tests 547 to 548. Timings are still run by hand, not in CI, so the row stays functional. |
| 7 | 2026-12-10 | Interchange row: 33 real NIST STEP files opened, exported, reopened and saved natively (`docs/real-files.md`, `scripts/real_file_roundtrip.py`); no row changes maturity. |
| 8 | 2026-12-10 | CAM row: first own engine, `nodalia-cam` (2.5D toolpaths and G-code), not yet in the app; moves from not implemented to experimental. |
| 9 | 2026-12-10 | Interchange row: real FreeCAD (160), STEP (16), IGES (4) and STL (41) files from public repositories tried; FreeCAD and Rhino files that fail the neutral-model check now open with a warning (7 FreeCAD files recovered); findings and losses in `docs/real-files.md`; no row changes maturity. |
| 10 | 2026-12-10 | CAM row: `cam.toolpath` command (CLI, control channel and MCP reach it) returns the G-code, cutting length and time of one operation from outlines given in the call; still takes no geometry from the design and has no workspace. No maturity change. |
| 11 | 2026-12-10 | Interchange row: found and fixed the cause of the RC_Buggy volume loss (thread flanks of several turns were exported as B-spline surfaces and refused on re-import; now written as their cylinder or cone, regression test in `solidcore-step`): volume loss 4.6 % to 0.14 %; 24 of the 32 lost faces are still lost (two pistons, a short edge across a closed spline's seam). No row changes maturity. |
| 12 | 2026-12-10 | CAM row: Manufacture tab with a Toolpath window (typed rectangle or holes, tool and cut settings, G-code copy and save), tests in `cam_panel`. Still no geometry from the design and no 3D preview. No maturity change. |
| 13 | 2026-12-11 | CAM row: Manufacture workspace grows from one Toolpath button to SETUP (job: work offset, machine travel, stock), 2D MILLING (facing, contour, pocket, slot, chamfer) and DRILLING (drill, bore) groups; `nodalia-cam` gains G2/G3 arcs, slot, V-cutter chamfer, helical bore, work offset with a travel check, feeds and speeds and a setup sheet (12 new tests, G-code replayed to check arc radii). Still no geometry from the design, no stock simulation and no run on a real machine. No maturity change. |
| 14 | 2026-12-17 | CAM row: material-removal simulation (`nodalia-cam::sim`, `cam.*` commands take an optional `stock`, the Manufacture window shows removed volume, rapids through material and cuts below the stock). Previous state: toolpaths and G-code only, nothing checked against a stock. Current state: experimental, with a simulated check; no maturity change. Evidence: `cargo test -p nodalia-cam` 32 passed (8 new: facing, pocket with island clears the floor with 0 overcut, a contour shifted 1 mm is reported as a gouge, rapid through material, cut below the stock, helical bore volume within 4 %, V-cutter chamfer slope, input checks); one engine test and one panel test for the stock parameter. Remaining limits: sampled to about one cell, flat and V cutters only, one operation at a time, no machine, tool holder or fixture collision, nothing run on a real controller. Platforms verified: Linux x86-64 only (tests, no GUI session). Compatibility: new optional parameters only; saved designs and existing `cam.*` calls are unchanged. Commit and pull request: see the pull request that carries this revision. |
| 15 | 2026-12-17 | CAM row: drilling as canned cycles (`Move::Cycle`, `drill_cycles`, `canned: true` on `cam.drill` and `cam.toolpath`, a checkbox in the Manufacture window). Previous state: every hole written as rapid and feed moves. Current state: experimental, one G81/G83 line per hole and G80 after, expanded to moves for GRBL, the travel check, time, length and the simulation. Evidence: `cargo test -p nodalia-cam` 37 passed (5 new: the cycle expands to exactly the plain drill's moves for three depth and peck pairs, the G-code is one G83 then positions then G80 before M5, GRBL output equals the plain drill's, a following move cancels the cycle and the travel check sees the holes, simulated removal is identical); one engine test and one panel test. Remaining limits: no real controller has read the lines (controllers differ on the clearance after a peck, which the expansion fixes at 0.5 mm), no tapping or boring cycles, no dwell. Platforms verified: Linux x86-64 only. Compatibility: `canned` is optional and false by default, existing output is unchanged. Commit and pull request: the one carrying this revision. |
| 16 | 2026-12-18 | CAM row: a tool library (`nodalia_cam::Library`, `cam.tools`, `cam.tool_save`, `cam.tool_delete`, `tool` of any `cam.*` call may be a saved name, a library section in the Manufacture window's Tool group). Previous state: the four tool numbers were typed again for every operation and lost on closing. Current state: experimental, named tools kept in `cam-tools.json` (`TORNO_CAM_TOOLS` moves it) and chosen by name; a V cutter brings its angle. Evidence: `cargo test -p nodalia-cam` 40 passed (3 new: save, replace and sort by name ignoring case, refusal of a nameless or non-cutting tool, the 500-tool bound); engine tests for the round trip through the file, a call by name giving the same G-code as the same four numbers, the library's V angle reaching the chamfer simulation, hostile calls and a damaged file that is never overwritten; one panel test of save, pick and delete. Remaining limits: no tool numbers, holders, lengths or coolant for a tool changer, no import of vendor catalogues, the file is per user and not shared between machines, no schema for the three commands yet (like the other `cam.*`). Platforms verified: Linux x86-64 only. Compatibility: `tool` still accepts the four numbers, the file is new, existing output is unchanged. Commit and pull request: the one carrying this revision. |
