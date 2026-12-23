# Real files

Torno is tried on real files that other people made with other programs, downloaded from the
internet, not only on files it wrote itself. This page says which files, how they were tried,
what came back, and what is still lost. Last run: 2026-12-10, `torno-cli` 0.4.0 (development
build at the commit that became 0.5.0), one machine; the numbers are measured, not estimated.

## How a file is tried

`scripts/real_file_roundtrip.py TORNO_CLI FILES_DIR WORK_DIR` opens each file
(`torno-cli eval`), exports it (`torno-cli run --in FILE --out`: to STEP, or to STL with
`ROUNDTRIP_OUT=stl`), opens the export, and also saves it as a `.torno` and opens that.
`ROUNDTRIP_EXT=fcstd,igs,stl` picks the formats and `ROUNDTRIP_JOBS=3` runs files in parallel. It compares, per file: the number of bodies, the number of faces,
the volume of the closed bodies and the surface area. Nothing is downloaded or committed by the
script: the files stay out of this repository (their licences and sizes), and a person fetches
them again from the source below.

What "no loss" means here is only what those four numbers can show. They do not show that every
face keeps its exact geometry, its colour, its name, or the design intent around it.

## NIST CAD models with PMI (STEP)

Source: the NIST MBE PMI Validation and Conformance Testing project, "NIST PMI STEP Files"
(the `nist-pmi-step-files` document under www.nist.gov, a 14 MB zip). They are works of the US
government. 33 STEP files in three kinds: AP203 geometry only, AP203 with graphical PMI, AP242
with semantic PMI (editions 1 to 3), 0.2 to 6 MB each, up to 13 bodies and 494 faces. NIST
says of them that they are not error-free reference files, which makes them a good test.

| File | MB | Bodies | Faces | Δ volume / Δ area after STEP round trip | Open s | .torno | Result |
|---|---:|---:|---:|---|---:|---|---|
| `geometry/nist_ctc_01_asme1_rd.stp` | 0.2 | 1 | 139 | 6e-14 / 2e-13 | 0.7 | same | no loss |
| `geometry/nist_ctc_02_asme1_rc.stp` | 1.2 | 2 | 494 | 1e-11 / 3e-09 | 3.5 | same | no loss |
| `geometry/nist_ctc_03_asme1_rc.stp` | 0.3 | 1 | 139 | 5e-15 / 2e-16 | 0.5 | same | no loss |
| `geometry/nist_ctc_04_asme1_rd.stp` | 0.8 | 4 | 408 | 2e-15 / 6e-15 | 2.2 | same | no loss |
| `geometry/nist_ctc_05_asme1_rd.stp` | 0.3 | 2 | 162 | 3e-16 / 2e-15 | 1.0 | same | no loss |
| `geometry/nist_ftc_06_asme1_rd.stp` | 0.2 | 1 | 144 | 9e-15 / 5e-14 | 0.8 | same | no loss |
| `geometry/nist_ftc_07_asme1_rd.stp` | 0.4 | 1 | 269 | 1e-16 / 0e+00 | 1.7 | same | no loss |
| `geometry/nist_ftc_08_asme1_rc.stp` | 0.5 | 1 | 247 | 9e-16 / 2e-15 | 1.2 | same | no loss |
| `geometry/nist_ftc_09_asme1_rd.stp` | 0.3 | 1 | 125 | 4e-16 / 5e-16 | 1.0 | same | no loss |
| `geometry/nist_ftc_10_asme1_rb.stp` | 0.3 | 1 | 214 | 3e-16 / 9e-16 | 1.5 | same | no loss |
| `geometry/nist_ftc_11_asme1_rb.stp` | 0.0 | 1 | 6 | 2e-14 / 1e-14 | 0.2 | same | no loss |
| `ap203-pmi/nist_ctc_01_asme1_ap203.stp` | 1.2 | 1 | 139 | 6e-14 / 2e-13 | 0.6 | same | no loss |
| `ap203-pmi/nist_ctc_02_asme1_ap203.stp` | 3.4 | 1 | 487 | 5e-12 / 3e-06 | 4.3 | same | no loss (lost one face until 2026-12-22) |
| `ap203-pmi/nist_ctc_03_asme1_ap203.stp` | 2.0 | 1 | 139 | 5e-15 / 2e-16 | 0.6 | same | no loss |
| `ap203-pmi/nist_ctc_04_asme1_ap203.stp` | 1.4 | 2 | 406 | 5e-14 / 3e-13 | 2.4 | same | no loss |
| `ap203-pmi/nist_ctc_05_asme1_ap203.stp` | 1.1 | 1 | 156 | 4e-14 / 2e-13 | 1.0 | same | no loss |
| `nist_ctc_01_asme1_ap242-e1.stp` | 0.4 | 1 | 105 | 1e-16 / 0e+00 | 0.5 | same | no loss |
| `nist_ctc_02_asme1_ap242-e2.stp` | 2.0 | 3 | 461 | 2e-16 / 6e-16 | 3.7 | same | no loss |
| `nist_ctc_03_asme1_ap242-e2.stp` | 0.7 | 1 | 105 | 2e-16 / 0e+00 | 0.5 | same | no loss |
| `nist_ctc_04_asme1_ap242-e1.stp` | 1.3 | 2 | 372 | 4e-12 / 8e-07 | 3.0 | same | no loss |
| `nist_ctc_05_asme1_ap242-e1.stp` | 0.9 | 1 | 156 | 3e-15 / 5e-08 | 1.0 | same | no loss |
| `nist_ftc_06_asme1_ap242-e2.stp` | 2.0 | 1 | 144 | 4e-16 / 6e-16 | 1.0 | same | no loss |
| `nist_ftc_07_asme1_ap242-e2.stp` | 1.5 | 3 | 271 | 2e-15 / 1e-14 | 3.3 | same | no loss |
| `nist_ftc_08_asme1_ap242-e1-tg.stp` | 2.1 | — | — | — | — | — | not read: tessellated geometry TESSELLATED_SHELL is not supported yet) |
| `nist_ftc_08_asme1_ap242-e2.stp` | 4.7 | 1 | 247 | 3e-15 / 5e-16 | 1.2 | same | no loss |
| `nist_ftc_09_asme1_ap242-e1.stp` | 6.1 | 6 | 130 | 0e+00 / 5e-16 | 1.2 | same | no loss |
| `nist_ftc_10_asme1_ap242-e2.stp` | 1.9 | 13 | 228 | 9e-15 / 3e-14 | 2.6 | same | no loss |
| `nist_ftc_11_asme1_ap242-e2.stp` | 1.9 | 1 | 42 | 8e-11 / 6e-07 | 0.3 | same | no loss |
| `nist_stc_06_asme1_ap242-e3.stp` | 1.0 | 1 | 144 | 0e+00 / 3e-15 | 0.8 | same | no loss |
| `nist_stc_07_asme1_ap242-e3.stp` | 1.9 | 3 | 271 | 8e-14 / 3e-08 | 1.8 | same | no loss |
| `nist_stc_08_asme1_ap242-e3.stp` | 2.3 | 2 | 248 | 2e-15 / 0e+00 | 1.4 | same | no loss |
| `nist_stc_09_asme1_ap242-e3.stp` | 5.3 | 1 | 125 | 2e-16 / 2e-16 | 1.6 | same | no loss |
| `nist_stc_10_asme1_ap242-e2.stp` | 4.9 | 1 | 256 | 2e-11 / 4e-07 | 1.6 | same | no loss |

Result: 32 of 33 files come back with the same bodies and faces, a volume that agrees to better
than 1e-10 and an area that agrees to better than 3e-6 (most of both to 1e-14); run again on
2026-12-22 after the cone fix below. Saving as `.torno` and opening it returns every measured
number unchanged for all 32 files that open.

## What is still lost or not read

- **A drill point's tip (fixed 2026-12-22).** `AP203 with PMI/nist_ctc_02_asme1_ap203.stp` used to
  lose one of its 487 faces on a round trip and come back as an open surface body. The file rounds
  its degrees to 0.0174532925, so the tip of a 10.1 mm drill point lies 8 nm from the apex of its
  own cone; the NURBS form made on reading the export ended there, on a ring of arcs too small to
  have weights, and was refused as "not its analytic surface". A cone's form now ends on the apex
  when the face ends within the file's own tolerance of it (at most 0.1 µm). A tip further off than
  the uncertainty the file states is still refused, by name.
- **Tessellated geometry.** `nist_ftc_08_asme1_ap242-e1-tg.stp` has its part as
  `TESSELLATED_SHELL`; Torno says so and imports no body.
- **PMI.** Semantic PMI (dimensions, tolerances, datums: `DIMENSIONAL_SIZE`,
  `GEOMETRIC_TOLERANCE_*`, `SHAPE_ASPECT`) and graphical PMI (annotation planes, draughting
  callouts, tessellated annotations) are neither read nor written: after a round trip
  `nist_ctc_01_asme1_ap242-e1.stp` has none of its 9 size dimensions, 4 tolerances with datum, 114
  shape aspects or 23 annotation planes. The geometry is intact; the manufacturing information
  on it is gone.

## FreeCAD files (FCStd)

Source: the public `FreeCAD/Examples` repository on GitHub (the files the FreeCAD wiki points to;
it carries no licence file, so the files were used locally only and are not copied anywhere). 160
`.FCStd` files, 9 KB to 1.9 MB: tutorials (Part Design, Sketcher, TechDraw, Arch, Attachment,
Whiffle Ball), 100 CAD exercises by Hannu, boat half-hull macro files, 2D reference drawings.

Each was opened, exported to STEP, reopened, and saved as `.torno` and reopened.

| Result | Files |
|---|---:|
| Open; faces, volume and area the same after STEP and after `.torno` | 147 |
| Open; one face fewer after the STEP export (`100CadExercises/Page_025_Exercise2D-17_byHannu`; the `.torno` keeps all 67) | 1 |
| Do not open: the file holds only wires and edges, no faces (10 half-hull macro files, 2 drawings: no solid or surface exists to import) | 12 |

Of the 148 that open, 16 contain a body that is not closed (a surface or a 2D face), which the
measurement lists as an open body and gives no volume. Slowest open: 88 s (a 1.9 MB assembly of
many features, development build).

**What changed because of this run.** 7 of these files were refused as "the fcstd model is
invalid (N errors)" because FreeCAD's own geometry has small inconsistencies that a strict check of
the neutral model rejects: an edge end 0.01 off its vertex, a circle whose diameter is not twice its
radius, a pattern whose seed feature does not precede it, an edge parameter range outside its
curve. Torno now opens them and puts the findings in the import warnings, with a first line saying
the file did not pass the model check; the kernel's own check of each body still decides whether it
is kept. All 7 open now; two come in as open (surface) bodies.

## STEP files from other programs

Source: the public `pythonocc-demos`, `trimesh` and Open CASCADE (`data/step`) repositories on
GitHub. 16 files, up to 9,276 faces, from CAD systems in several languages (a 2005-era RC buggy
assembly, a robot arm, an AP203 and an AP214 version of the same part, a screw, link rods).

- 13 files: same bodies and faces, and the same volume and area after the STEP round trip and
  after `.torno` (relative differences below 1e-8; three files differ in area by 1e-4 to 1e-2 mm²
  out of 1e5 to 2e6).
- `KR600_R2830-4.stp` (3,583 faces measured, 8 open bodies): after export, two open bodies of
  161 and 86 faces are measured that the first open left unmeasured, so face and area
  totals grow (+247 faces, +1.3e6 mm²). Volume is the same. The `.torno` is identical.
- `RC_Buggy_2_front_suspension.stp` (9,276 faces, 209 bodies): bodies that hold two solids (a
  bearing with its inner and outer ring, one body in the file) come back as two bodies after the
  export, which is a change in how they are counted, not a loss. The volume loss (251,283 to
  239,683 mm³, 4.6 %) was found and fixed: eight screws and ball studs have a thread whose flank
  is a cylinder face that goes round 4.5 turns between two helices. The reader holds such a face
  on a spline form of several turns (no analytic surface of the record goes round more than
  once) and the exporter wrote that form as a B-spline surface, which no reader takes back for the
  face (SMLib reports "an edge lies 15 mm off the face's surface", the cylinder's diameter, from
  another turn of the form). The exporter now proves that the form is one turn repeated, writes
  the cylinder or cone, and the file reads as it did the first time. Measured after the fix:
  9,276 faces to 9,252, volume 251,283 to 250,937 mm³ (0.14 %), with 24 faces and the rest of
  the volume still lost in two pistons (`Lengéscsillapító_ dugattyú`: "a short edge across a
  closed spline's seam", 12 faces each) and a few open bodies (`Csapágyház_front`,
  `Hajtás hatszög_1`, `Lengéscsillapító ház_F`) that the first open already measures as open.
  The `.torno` is identical.
- `two_color_lines.STEP` holds only lines: no solid, so nothing is imported.

## IGES

Source: the same repositories; only 4 IGES files are public there.

- `bearing.iges` (213 faces, an open body): opens, round trips and saves as `.torno` unchanged.
- `hammer.iges`: refused, "pcurves failed on 1" for its one solid; the importer drops the whole
  solid for one face it cannot trim. Not fixed.
- `curve_geom_plate.igs`, `surf114.igs`: refused, "nothing to read (no solids or trimmed
  surfaces)": they hold curves and untrimmed surfaces only, which Torno does not import.

Four files say little about IGES; real IGES from CAD systems (NIST has some) is still missing.

## STL

Source: the same repositories. 41 files, 1 KB to 28 MB, up to 554,060 triangles, binary and ASCII.

- 30 files: the same triangles, volume and area after STL export and after `.torno`.
- 4 files (`angle_block`, `featuretype`, `idler_riser`, `octagonal_pocket`): the first open reads
  them as open meshes with no volume; the STL Torno writes reads back as closed, with a volume
  (1.15, 11.6, 1.49 and 0.00025 in the file's units) and the same triangles and area. The
  `.torno` keeps them open. I did not establish which reading is right.
- 3 files are empty or truncated (`empty.stl`, `stl_empty_ascii.stl`, `stl_empty_bin.stl`) and are
  refused with a clear message ("short STL", "STL has no triangles").
- 4 meshes that are not closed come back from STL export with extra triangles (`bearing.stl` +7,
  `head.stl` +1, `video_part.stl` +82, `five_spoke_wheel.stl` 554,060 to 573,126, +3 %), area
  unchanged to 1e-6 relative. I did not establish why; the `.torno` of each is identical to the
  original. Their volume stays unmeasured (open mesh), as before.

## What was not tried

- **SLDPRT (SolidWorks).** Torno has no reader, the format is closed, and no openly licensed
  SolidWorks files were found to test with. Not supported; the matrix says so.
- **Rhino `.3dm` and IGES from CAD systems:** no real files tried.
- **TransMagic.** `transmagic.com` is a commercial product site with no sample files to download;
  nothing was fetched from it.
- **Comparison with another kernel.** Everything above compares Torno with Torno (what it reads
  against what it writes and reads again). An independent oracle (OpenCASCADE through a Python
  package) was not installed because the session declined to install it; volumes and areas here
  therefore show consistency, not agreement with the programs that wrote the files, except for the
  NIST files, whose stated values are in the NIST documents and were not compared one by one.
