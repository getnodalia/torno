# Real files

Torno is tried on real files that other people made with other programs, downloaded from the
internet, not only on files it wrote itself. This page says which files, how they were tried,
what came back, and what is still lost. Last run: 2026-12-10, `torno-cli` 0.4.0 (development
build), one machine; the numbers are measured, not estimated.

## How a file is tried

`scripts/real_file_roundtrip.py TORNO_CLI FILES_DIR WORK_DIR` opens each STEP file
(`torno-cli eval`), exports it to STEP (`torno-cli run --out`), opens the export, and also saves
it as a `.torno` and opens that. It compares, per file: the number of bodies, the number of faces,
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
| `ap203-pmi/nist_ctc_02_asme1_ap203.stp` | 3.4 | 1 | 487 | solid became a surface body / 4e-05 | 4.3 | same | **loses one face** |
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

Result: 31 of 33 files come back with the same bodies and faces and a volume and area that agree
to better than 1e-8 (most to 1e-14). Saving as `.torno` and opening it returns every measured
number unchanged for all 32 files that open.

## What is still lost or not read

- **One face on a round trip.** `AP203 with PMI/nist_ctc_02_asme1_ap203.stp` opens as a closed
  solid of 487 faces. Torno writes all 487 faces to STEP, but reading that export back refuses
  one of them ("a NURBS form that is not its analytic surface", the face SMLib numbers 96), leaves
  it out, and the solid comes back as an open surface body of 486 faces: 100 mm² of 2.48 m² and no
  volume. The original file also carries edges up to 0.052 mm off their faces, so the case was
  already known to be hard (`crates/kernel/src/step_in/tests.rs`, "NIST CTC 02"). Not fixed here.
- **Tessellated geometry.** `nist_ftc_08_asme1_ap242-e1-tg.stp` has its part as
  `TESSELLATED_SHELL`; Torno says so and imports no body.
- **PMI.** Semantic PMI (dimensions, tolerances, datums: `DIMENSIONAL_SIZE`,
  `GEOMETRIC_TOLERANCE_*`, `SHAPE_ASPECT`) and graphical PMI (annotation planes, draughting
  callouts, tessellated annotations) are neither read nor written: after a round trip
  `nist_ctc_01_asme1_ap242-e1.stp` has none of its 9 size dimensions, 4 tolerances with datum, 114
  shape aspects or 23 annotation planes. The geometry is intact; the manufacturing information
  on it is gone.

## Not tried yet

IGES, SLDPRT, FCStd and STL from other sources (FreeCAD example files, TransMagic sample files)
need their hosts allowed in the cloud environment's network settings; only www.nist.gov is
today. Daniel asked for them on 2026-12-09.
