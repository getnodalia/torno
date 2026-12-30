// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tiers 01 to 12 of Torno's kernel ladder (`tests/kernel-cases/ladder/`), built with this
//! crate alone: the scoreboard for replacing the current kernel.
//!
//! Each case builds the same geometry as its `recipe.json` and is graded as the ladder grades it:
//! the numbers of its `expected.json` (volume and area within 1e-3 relative or what the case says, bounding box within
//! 1e-3 of its diagonal, body and face, edge and vertex counts exactly), a clean
//! [`Brep::validate`] and a watertight mesh. A case that has to be refused passes only when its last step is, for the reason that
//! the case gives.
//!
//! [`PASSING`] lists the cases this kernel passes. The test fails both when one of them stops
//! passing and when a case outside the list starts to pass, so the list only ever grows.
//! `cargo test -p nodalia-brep --test ladder -- --nocapture` prints every case and why it fails.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_brep::boolean::{BooleanOp, boolean};
use nodalia_brep::chamfer::{Setback, chamfer};
use nodalia_brep::fillet::{fillet, fillet_variable, tangent_chain};
use nodalia_brep::nurbs::NurbsCurve;
use nodalia_brep::offset::offset_faces;
use nodalia_brep::pattern::{self, Row};
use nodalia_brep::profile::{Profile, Profile2, Seg};
use nodalia_brep::sheet::{Relief, Rule, Sheet};
use nodalia_brep::shell::{Wall, shell};
use nodalia_brep::thread::standard::{self, Form};
use nodalia_brep::thread::{Hand, Thread, Tip, thread};
use nodalia_brep::topology::{Brep, EdgeId, FaceId};
use nodalia_brep::{BrepError, Frame, Tolerance, Transform, Vec2, Vec3, build, mass, tessellate};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// The cases that pass today, by ladder id.
const PASSING: &[&str] = &[
    "01-primitives/001-box",
    "01-primitives/002-cylinder",
    "01-primitives/003-cone",
    "01-primitives/004-frustum",
    "01-primitives/005-sphere",
    "01-primitives/006-torus",
    "02-booleans/001-coincident-face-join",
    "02-booleans/002-coplanar-overlap-join",
    "02-booleans/003-pocket-flush-with-top",
    "02-booleans/004-edge-on-edge-no-overlap",
    "02-booleans/005-vertex-on-face-no-overlap",
    "02-booleans/006-tangent-along-line-no-overlap",
    "02-booleans/007-near-tangent-gap-1e-3",
    "02-booleans/008-near-tangent-gap-1e-6",
    "02-booleans/009-near-tangent-overlap-1e-3",
    "02-booleans/010-near-tangent-overlap-1e-6",
    "02-booleans/011-tangent-along-circle-through-hole",
    "02-booleans/012-tangent-along-circle-bowl",
    "02-booleans/013-cut-across-cylinder-seam",
    "02-booleans/014-cut-through-sphere-pole",
    "02-booleans/015-knife-edge-wedge-cut",
    "02-booleans/016-v-groove-pinches-bottom-to-line",
    "02-booleans/017-cylinder-tangent-top-and-bottom",
    "02-booleans/018-hole-tangent-to-side-face",
    "02-booleans/019-notch-flush-with-end-face",
    "02-booleans/020-part-back-wall",
    "02-booleans/021-holes-touching-at-a-point",
    "02-booleans/022-cylinder-grazing-a-hole-edge",
    "02-booleans/023-lips-1e-4-off-the-walls-joined",
    "02-booleans/024-wall-halves-merged-into-a-flange",
    "02-booleans/025-flush-chord-layers-joined",
    "03-analytic-profiles/001-extrude-rect-with-arc-end",
    "03-analytic-profiles/002-extrude-annulus",
    "03-analytic-profiles/003-extrude-tapered-circle",
    "03-analytic-profiles/004-revolve-full-off-axis",
    "03-analytic-profiles/005-revolve-touching-axis-hemisphere",
    "03-analytic-profiles/006-revolve-partial-90",
    "03-analytic-profiles/007-revolve-180-touching-axis",
    "03-analytic-profiles/008-extrude-slot",
    "03-analytic-profiles/009-part-boss-and-slot",
    "03-analytic-profiles/010-revolve-horn-torus-270",
    "04-spline-profiles/001-extrude-bezier-arch",
    "04-spline-profiles/002-revolve-bezier-profile",
    "04-spline-profiles/003-pipe-along-bezier",
    "04-spline-profiles/004-sweep-square-along-bezier",
    "04-spline-profiles/005-loft-square-frustum",
    "04-spline-profiles/006-loft-circle-frustum",
    "04-spline-profiles/007-loft-three-circles",
    "04-spline-profiles/008-loft-square-to-circle",
    "04-spline-profiles/009-extrude-periodic-fit-spline",
    "04-spline-profiles/010-part-bezier-window",
    "05-holes-and-taps/001-simple-through",
    "05-holes-and-taps/002-simple-blind-flat",
    "05-holes-and-taps/003-drilled-blind-118",
    "05-holes-and-taps/004-counterbore",
    "05-holes-and-taps/005-countersink",
    "05-holes-and-taps/006-tapped-m6-through",
    "05-holes-and-taps/007-tapped-m8-blind",
    "05-holes-and-taps/008-tapped-m5-into-curved-face",
    "05-holes-and-taps/009-hole-0.5-from-edge",
    "05-holes-and-taps/010-hole-tangent-to-end-face",
    "05-holes-and-taps/011-crossing-holes-steinmetz",
    "05-holes-and-taps/012-crossing-tapped-holes-offset",
    "05-holes-and-taps/013-part-holes",
    "05-holes-and-taps/014-tapped-1-4-20-unc-through",
    "05-holes-and-taps/015-tapped-1-4-28-unf-blind",
    "05-holes-and-taps/016-tapped-rc-1-2-through",
    "05-holes-and-taps/017-tapped-1-4-npt-through",
    "06-threads/001-external-m10-full",
    "06-threads/002-external-m10x1-fine",
    "06-threads/003-external-m10-partial-length",
    "06-threads/004-external-m10-to-shoulder",
    "06-threads/005-internal-m10-through",
    "06-threads/006-external-m10-into-chamfer",
    "06-threads/007-external-m10-at-filleted-shoulder",
    "06-threads/008-multi-start-thread",
    "06-threads/009-thread-runout-length",
    "06-threads/010-part-threaded-boss",
    "06-threads/011-external-tr20x4",
    "06-threads/012-external-acme-3-4-6",
    "06-threads/013-external-s20x4",
    "06-threads/014-external-buttress-asme-1.5-8",
    "06-threads/015-internal-tr20x4-nut",
    "06-threads/016-external-m10-left-hand",
    "06-threads/017-external-m10-chamfered-tip",
    "06-threads/018-external-m10-both-hands",
    "06-threads/019-external-tr40x14-p7-two-start",
    "06-threads/020-external-g-1-2",
    "06-threads/021-internal-rp-1-2",
    "06-threads/022-external-r-1-2-taper",
    "06-threads/023-external-1-2-npt",
    "06-threads/024-internal-rc-1-2-taper",
    "06-threads/025-external-s20x4-steep-flank-end-to-shoulder",
    "06-threads/026-external-s20x4-steep-flank-start-to-shoulder",
    "06-threads/027-external-m10-chamfered-start",
    "06-threads/028-external-tr20x4-chamfer-30-deg-2.5-deep",
    "06-threads/029-external-tr20x4-chamfer-needs-depth",
    "06-threads/030-square-thread-refused",
    "07-fillets/001-single-edge-r5",
    "07-fillets/002-four-vertical-edges-r5",
    "07-fillets/003-tangent-chain-r3",
    "07-fillets/004-convex-and-concave-r5",
    "07-fillets/005-variable-r5-to-r1",
    "07-fillets/006-variable-r5-to-zero",
    "07-fillets/007-variable-r5-to-1e-3",
    "07-fillets/008-constant-r1e-3",
    "07-fillets/009-corner-three-equal-r5",
    "07-fillets/010-corner-unequal-r7-r3",
    "07-fillets/011-chain-ending-at-corner",
    "07-fillets/014-curved-edge-r2",
    "07-fillets/016-corner-three-sequential-r5-r3-r7",
    "07-fillets/017-part-rounds",
    "07-fillets/018-corner-three-sequential-r5-r3-r2",
    "07-fillets/020-corner-three-sequential-r5-r3-r7-partial-chain",
    "08-chamfers/001-equal-5",
    "08-chamfers/002-two-distances-5-3",
    "08-chamfers/003-distance-angle-5-30",
    "08-chamfers/004-corner-three-equal-3",
    "08-chamfers/005-corner-two-mitred-3",
    "08-chamfers/006-curved-edge-2",
    "08-chamfers/007-chamfer-then-fillets",
    "08-chamfers/008-part-chamfers",
    "09-shells-and-offsets/001-box-open-top-t2",
    "09-shells-and-offsets/002-cylinder-open-top-t1",
    "09-shells-and-offsets/003-tube-two-open-faces",
    "09-shells-and-offsets/004-thin-wall-0.2",
    "09-shells-and-offsets/005-shell-rounds-r5-t2",
    "09-shells-and-offsets/006-shell-rounds-r1-thinner-than-t2",
    "09-shells-and-offsets/007-offset-top-face-5",
    "09-shells-and-offsets/008-offset-cylinder-wall-2",
    "09-shells-and-offsets/009-shell-outside-t2",
    "09-shells-and-offsets/010-shell-under-rounded-top",
    "09-shells-and-offsets/012-closed-shell-sealed-void",
    "09-shells-and-offsets/013-dome-shelled-from-base",
    "09-shells-and-offsets/014-drafted-box-with-rounds-shelled",
    "09-shells-and-offsets/015-shelled-dome-ring-joined-back",
    "10-patterns-and-mirrors/001-rect-pattern-holes",
    "10-patterns-and-mirrors/002-circular-pattern-holes",
    "10-patterns-and-mirrors/003-overlapping-pattern-leaves-core",
    "10-patterns-and-mirrors/004-mirror-body-joined",
    "10-patterns-and-mirrors/005-mirror-feature",
    "10-patterns-and-mirrors/006-circular-pattern-counterbores",
    "10-patterns-and-mirrors/007-pattern-bodies",
    "11-cumulative-parts/001-bracket",
    "11-cumulative-parts/002-flange",
    "11-cumulative-parts/003-threaded-flange",
    "12-sheet-metal/001-base-flange",
    "12-sheet-metal/002-edge-flange-90",
    "12-sheet-metal/003-four-flanges-90-closed-corners",
    "12-sheet-metal/004-four-flanges-72-leaning-out",
    "12-sheet-metal/005-four-flanges-108-leaning-in",
    "12-sheet-metal/006-corner-relief-round",
    "12-sheet-metal/007-corner-relief-rectangular",
    "12-sheet-metal/008-corner-relief-tear",
    "12-sheet-metal/009-hem-on-the-back-edge",
    "12-sheet-metal/010-fold-90",
    "12-sheet-metal/011-fold-unfolded",
    "12-sheet-metal/012-fold-refolded",
    "12-sheet-metal/013-flat-pattern",
    "12-sheet-metal/014-bracket",
];

type Bodies = Result<Vec<Brep>, BrepError>;

/// What the case's `expected.json` says.
struct Expect {
    bodies: usize,
    /// Nothing where the case has no closed form.
    volume: Option<f64>,
    /// The case's own relative tolerance on volume and area, where it has one.
    rel: f64,
    area: Option<f64>,
    shells: Option<usize>,
    faces: Option<usize>,
    edges: Option<usize>,
    vertices: Option<usize>,
    bbox: Option<([f64; 3], [f64; 3])>,
    /// Of all bodies together, within the relative tolerance of the diagonal of the bounding box.
    centroid: Option<[f64; 3]>,
    /// What the refusal of the last step has to say, where the right answer is one.
    refused: Option<&'static str>,
}

const fn e(bodies: usize, volume: f64) -> Expect {
    Expect {
        bodies,
        volume: Some(volume),
        rel: 1.0e-3,
        area: None,
        shells: None,
        faces: None,
        edges: None,
        vertices: None,
        bbox: None,
        centroid: None,
        refused: None,
    }
}

/// A case without a volume to compare with.
const fn shape(bodies: usize) -> Expect {
    Expect { volume: None, ..e(bodies, 0.0) }
}

/// A case whose last step has to be refused.
const fn refused(why: &'static str) -> Expect {
    Expect { refused: Some(why), ..shape(0) }
}

impl Expect {
    fn area(mut self, a: f64) -> Self {
        self.area = Some(a);
        self
    }
    fn rel(mut self, rel: f64) -> Self {
        self.rel = rel;
        self
    }
    fn shells(mut self, s: usize) -> Self {
        self.shells = Some(s);
        self
    }
    fn faces(mut self, f: usize) -> Self {
        self.faces = Some(f);
        self
    }
    fn box_like(mut self) -> Self {
        (self.faces, self.edges, self.vertices) = (Some(6), Some(12), Some(8));
        self
    }
    fn counts(mut self, f: usize, edges: usize, v: usize) -> Self {
        (self.faces, self.edges, self.vertices) = (Some(f), Some(edges), Some(v));
        self
    }
    fn centroid(mut self, at: [f64; 3]) -> Self {
        self.centroid = Some(at);
        self
    }
    fn bbox(mut self, min: [f64; 3], max: [f64; 3]) -> Self {
        self.bbox = Some((min, max));
        self
    }
}

fn tol() -> Tolerance {
    Tolerance::default()
}

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: Vec3::new(x, y, z), ..Frame::WORLD }
}

/// A box by corner and extents, as `solid.box`.
fn boxed(corner: [f64; 3], l: f64, w: f64, h: f64) -> Result<Brep, BrepError> {
    build::cuboid(&at(corner[0], corner[1], corner[2]), l, w, h, &tol())
}

/// A cylinder along Z from its base centre, as `solid.cylinder`.
fn cyl(base: [f64; 3], r: f64, h: f64) -> Result<Brep, BrepError> {
    build::cylinder(&at(base[0], base[1], base[2]), r, h, &tol())
}

/// A cylinder along X from its base centre.
fn cyl_x(base: [f64; 3], r: f64, h: f64) -> Result<Brep, BrepError> {
    let frame = Frame::new(Vec3::new(base[0], base[1], base[2]), Vec3::X, None)?;
    build::cylinder(&frame, r, h, &tol())
}

fn poly(points: &[(f64, f64)]) -> Result<Profile2, BrepError> {
    Profile2::polygon(&points.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>())
}

/// The ladder's starting stock, `01-primitives/001-box`.
fn stock() -> Result<Brep, BrepError> {
    boxed([0.0, 0.0, 0.0], 60.0, 40.0, 20.0)
}

fn join(a: &Brep, b: &Brep) -> Result<Brep, BrepError> {
    boolean(a, b, BooleanOp::Union, &tol())
}

fn cut(a: &Brep, b: &Brep) -> Result<Brep, BrepError> {
    boolean(a, b, BooleanOp::Difference, &tol())
}

fn one(b: Result<Brep, BrepError>) -> Bodies {
    Ok(vec![b?])
}

/// A triangle drawn on the XZ plane at y = 41 and extruded 42 mm towards -Y, cut from the stock.
fn wedge_cut(points: &[(f64, f64)]) -> Bodies {
    let frame = Frame::from_xy(Vec3::new(0.0, 41.0, 0.0), Vec3::X, Vec3::Z)?;
    let tool = build::extrude(&Profile::new(poly(points)?), &frame, 42.0, &tol())?;
    one(cut(&stock()?, &tool))
}

/// A stadium of two straight sides 20 apart on Y and two half circles of radius `r`.
fn stadium(r: f64) -> Profile2 {
    Profile2 {
        start: Vec2::new(r, -10.0),
        segs: vec![
            Seg::Line { to: Vec2::new(r, 10.0) },
            Seg::Arc { center: Vec2::new(0.0, 10.0), sweep: PI },
            Seg::Line { to: Vec2::new(-r, -10.0) },
            Seg::Arc { center: Vec2::new(0.0, -10.0), sweep: PI },
        ],
    }
}

/// Half an annulus of radii 4 and 5 about `(cx, cy)`, on the `dir` side of the centre.
fn lip(cx: f64, cy: f64, dir: f64) -> Profile2 {
    let c = Vec2::new(cx, cy);
    Profile2 {
        start: Vec2::new(cx + 5.0 * dir, cy),
        segs: vec![
            Seg::Arc { center: c, sweep: PI },
            Seg::Line { to: Vec2::new(cx - 4.0 * dir, cy) },
            Seg::Arc { center: c, sweep: -PI },
            Seg::Line { to: Vec2::new(cx + 5.0 * dir, cy) },
        ],
    }
}

/// The part of the disc of radius 37 between the chords `y0` and `y1` (±37 is the rim itself).
fn band(y0: f64, y1: f64) -> Profile2 {
    let r: f64 = 37.0;
    let x = |y: f64| (r * r - y * y).max(0.0).sqrt();
    let angle = |px: f64, py: f64| py.atan2(px);
    let turn = |from: f64, to: f64| (to - from).rem_euclid(TAU);
    let arc = |from: f64, to: f64| Seg::Arc { center: Vec2::ZERO, sweep: turn(from, to) };
    if y0 <= -r {
        let (a, b) = (angle(-x(y1), y1), angle(x(y1), y1));
        return Profile2 { start: Vec2::new(-x(y1), y1), segs: vec![arc(a, b), Seg::Line { to: Vec2::new(-x(y1), y1) }] };
    }
    if y1 >= r {
        let (a, b) = (angle(x(y0), y0), angle(-x(y0), y0));
        return Profile2 { start: Vec2::new(x(y0), y0), segs: vec![arc(a, b), Seg::Line { to: Vec2::new(x(y0), y0) }] };
    }
    Profile2 {
        start: Vec2::new(x(y0), y0),
        segs: vec![
            arc(angle(x(y0), y0), angle(x(y1), y1)),
            Seg::Line { to: Vec2::new(-x(y1), y1) },
            arc(angle(-x(y1), y1), angle(-x(y0), y0)),
            Seg::Line { to: Vec2::new(x(y0), y0) },
        ],
    }
}

fn ring(outer: f64, inner: f64) -> Result<Profile, BrepError> {
    Ok(Profile { outer: Profile2::circle(Vec2::ZERO, outer)?, holes: vec![Profile2::circle(Vec2::ZERO, inner)?] })
}

fn flush_chord_layers() -> Bodies {
    let mut top = cyl([0.0, 0.0, -1.2], 37.0, 1.2)?;
    for (y0, y1) in [(-37.0, -29.0), (-24.0, -13.0), (-8.0, 8.0), (11.0, 24.0), (27.0, 37.0)] {
        top = join(&top, &build::extrude(&Profile::new(band(y0, y1)), &at(0.0, 0.0, -3.6), 2.4, &tol())?)?;
    }
    let annulus = build::extrude(&ring(37.0, 35.0)?, &at(0.0, 0.0, -5.6), 2.0, &tol())?;
    let lower = join(&annulus, &cyl([0.0, 0.0, -8.0], 37.0, 2.4)?)?;
    one(join(&top, &lower))
}

/// A plain extrusion of one loop from the XY plane.
fn prism(outer: Profile2, height: f64) -> Bodies {
    one(build::extrude(&Profile::new(outer), &Frame::WORLD, height, &tol()))
}

/// A slot: two half circles of radius `r` about `(x0, y)` and `(x1, y)` and the two lines between them.
fn slot(x0: f64, x1: f64, y: f64, r: f64) -> Profile2 {
    Profile2 {
        start: Vec2::new(x0, y - r),
        segs: vec![
            Seg::Line { to: Vec2::new(x1, y - r) },
            Seg::Arc { center: Vec2::new(x1, y), sweep: PI },
            Seg::Line { to: Vec2::new(x0, y + r) },
            Seg::Arc { center: Vec2::new(x0, y), sweep: PI },
        ],
    }
}

/// A profile on the XZ plane revolved about Z by an angle in degrees.
fn turn(profile: Profile2, degrees: f64) -> Result<Brep, BrepError> {
    build::revolve_by(&Profile::new(profile), &Frame::WORLD, degrees.to_radians(), &tol())
}

/// A square of half side `r` about the origin.
fn square(r: f64) -> Result<Profile2, BrepError> {
    Profile2::rectangle(-r, -r, r, r)
}

/// A solid through profiles at heights along Z.
fn loft(sections: &[(f64, Profile2)]) -> Bodies {
    one(build::loft(sections, &Frame::WORLD, &tol()))
}

fn boss_and_slot() -> Bodies {
    let part = join(&stock()?, &boxed([0.0, 30.0, 20.0], 60.0, 10.0, 15.0)?)?;
    let section = poly(&[(0.0, 20.0), (8.0, 20.0), (8.0, 30.0), (0.0, 30.0)])?;
    let boss = build::revolve(&section, &at(15.0, 15.0, 0.0), &tol())?;
    let tool = build::extrude(&Profile::new(slot(35.0, 50.0, 10.0, 4.0)), &Frame::WORLD, 20.0, &tol())?;
    one(cut(&join(&part, &boss)?, &tool))
}

/// [`boss_and_slot`] with a window in its lug, straight below and with a Bézier curve for a top.
fn windowed() -> Result<Brep, BrepError> {
    let part = boss_and_slot()?.remove(0);
    let frame = Frame::from_xy(Vec3::new(0.0, 40.0, 0.0), Vec3::X, Vec3::Z)?;
    let at = Vec2::new;
    let arch = Seg::bezier(at(40.0, 22.0), &[at(37.0, 34.0), at(23.0, 34.0), at(20.0, 22.0)])?;
    let window = Profile2 { start: at(20.0, 22.0), segs: vec![Seg::Line { to: at(40.0, 22.0) }, arch] };
    // The sketch lies on the back of the lug and is cut 10 deep, all through it.
    cut(&part, &build::extrude(&Profile::new(window), &frame, 10.0, &tol())?)
}

/// `base` less a round tool along `axis` from `from`: a drill of (radius, how far along) sections.
fn drill(base: &Brep, from: [f64; 3], axis: Vec3, section: &[(f64, f64)]) -> Result<Brep, BrepError> {
    let frame = Frame::new(Vec3::new(from[0], from[1], from[2]), axis, None)?;
    cut(base, &build::revolve(&poly(section)?, &frame, &tol())?)
}

/// A straight hole down from `z` = 21, just above the stock, to `z` = `to`.
fn straight(base: &Brep, x: f64, y: f64, d: f64, to: f64) -> Result<Brep, BrepError> {
    cut(base, &cyl([x, y, to], 0.5 * d, 21.0 - to)?)
}

/// A hole through the stock at its middle.
fn through(d: f64) -> Bodies {
    one(straight(&stock()?, 30.0, 20.0, d, -1.0))
}

/// A hole of flat bottom, 10 deep, at the middle of the stock.
fn blind(d: f64) -> Bodies {
    one(straight(&stock()?, 30.0, 20.0, d, 10.0))
}

/// A hole at the middle of the stock, `depth` deep to its shoulder, with the point of a 118° drill.
fn drilled(d: f64, depth: f64) -> Bodies {
    let r = 0.5 * d;
    let tip = r / 59f64.to_radians().tan();
    one(drill(&stock()?, [30.0, 20.0, 21.0], -Vec3::Z, &[(0.0, 0.0), (r, 0.0), (r, 1.0 + depth), (0.0, 1.0 + depth + tip)]))
}

/// A hole along Y through the stock, level with its middle.
fn drill_y(base: &Brep, x: f64, d: f64) -> Result<Brep, BrepError> {
    let frame = Frame::new(Vec3::new(x, -1.0, 10.0), Vec3::Y, None)?;
    cut(base, &build::cylinder(&frame, 0.5 * d, 42.0, &tol())?)
}

/// The edge that passes through a point, as a recipe picks it.
fn edge_at(b: &Brep, p: [f64; 3]) -> Result<EdgeId, BrepError> {
    let p = Vec3::from_array(p);
    let on = |e: &EdgeId| b.edge(*e).is_ok_and(|e| e.curve.closest_point(p, e.t0, e.t1).is_ok_and(|q| q.distance < 1.0e-6));
    b.edge_ids().find(on).ok_or_else(|| BrepError::Invalid(format!("no edge at {p:?}")))
}

/// `part` with the same chamfer at the edges through these points.
fn chamfered(part: &Brep, points: &[[f64; 3]], setback: Setback) -> Result<Brep, BrepError> {
    let edges = points.iter().map(|&p| Ok((edge_at(part, p)?, setback))).collect::<Result<Vec<_>, BrepError>>()?;
    chamfer(part, &edges, &tol())
}

/// The top face of the stock, which the first distance of a chamfer is measured on.
fn top(stock: &Brep) -> Result<FaceId, BrepError> {
    face_at(stock, [30.0, 20.0, 20.0])
}

/// The face whose surface passes through a point, as a recipe picks it.
fn face_at(part: &Brep, p: [f64; 3]) -> Result<FaceId, BrepError> {
    let p = Vec3::from_array(p);
    let on = |f: &FaceId| part.face(*f).is_ok_and(|f| f.surface.closest_point(p).is_ok_and(|q| q.distance < 1.0e-6));
    part.face_ids().find(on).ok_or_else(|| BrepError::Invalid(format!("no face at {p:?}")))
}

/// `part` made hollow with this thickness and open at the faces through these points.
fn hollow(part: &Brep, open: &[[f64; 3]], thickness: f64) -> Result<Brep, BrepError> {
    let open = open.iter().map(|&p| face_at(part, p)).collect::<Result<Vec<_>, _>>()?;
    shell(part, &open, thickness, Wall::Inside, &tol())
}

/// Half a ball of radius 20 on the XY plane, shelled 2 mm from its base.
fn dome() -> Result<Brep, BrepError> {
    let quarter = Profile2 {
        start: Vec2::ZERO,
        segs: vec![Seg::Line { to: Vec2::new(20.0, 0.0) }, Seg::Arc { center: Vec2::ZERO, sweep: PI / 2.0 }, Seg::Line { to: Vec2::ZERO }],
    };
    hollow(&build::revolve(&quarter, &Frame::WORLD, &tol())?, &[[0.0; 3]], 2.0)
}

/// The mirror image in the plane x = 30.
fn mirror_at_30() -> Result<Transform, BrepError> {
    Transform::mirror(Vec3::new(30.0, 0.0, 0.0), Vec3::X)
}

/// `part` less `tool` in each place.
fn cut_each(part: &Brep, tool: &Brep, places: Result<Vec<Transform>, BrepError>) -> Bodies {
    one(pattern::apply(part, tool, BooleanOp::Difference, &places?, &tol()))
}

/// `count` places round Z.
fn round_z(count: usize) -> Result<Vec<Transform>, BrepError> {
    pattern::circular(Vec3::ZERO, Vec3::Z, count, TAU)
}

/// `part` with the edges through these points rounded, each with all it runs on into when `chain` is set, as the command does it
/// unless it is told not to.
fn rounded(part: &Brep, points: &[[f64; 3]], radius: f64, chain: bool) -> Result<Brep, BrepError> {
    let mut edges: Vec<(EdgeId, f64)> = Vec::new();
    for &p in points {
        let picked = edge_at(part, p)?;
        for edge in if chain { tangent_chain(part, picked)? } else { vec![picked] } {
            if edges.iter().all(|e| e.0 != edge) {
                edges.push((edge, radius));
            }
        }
    }
    fillet(part, &edges, &tol())
}

/// The top front edge of the stock rounded with a radius that goes from 5 at x = 0 to `to` at x = 60.
fn tapering(to: f64) -> Bodies {
    let part = stock()?;
    let edge = edge_at(&part, [30.0, 0.0, 20.0])?;
    let start = part.vertex_ids().find(|&v| part.vertex(v).is_ok_and(|v| v.point.distance(Vec3::new(0.0, 0.0, 20.0)) < 1.0e-6));
    let start = start.ok_or_else(|| BrepError::Invalid("no vertex at the start".into()))?;
    one(fillet_variable(&part, edge, start, 5.0, to, &tol()))
}

/// The four vertical edges of the stock rounded with 5.
fn round_corners() -> Result<Brep, BrepError> {
    rounded(&stock()?, &[[0.0, 0.0, 10.0], [60.0, 0.0, 10.0], [60.0, 40.0, 10.0], [0.0, 40.0, 10.0]], 5.0, true)
}

/// How a failure begins that is not the last step's.
const EARLIER: &str = "an earlier step: ";

/// Rounds of 5 and then 3 on the top edges of a corner, and one of `radius` on the edge under them.
fn one_by_one(chain: bool, radius: f64) -> Bodies {
    let earlier = |why: BrepError| BrepError::Invalid(format!("{EARLIER}{why}"));
    let first = stock().and_then(|part| rounded(&part, &[[30.0, 40.0, 20.0]], 5.0, true)).map_err(earlier)?;
    let second = rounded(&first, &[[60.0, 20.0, 20.0]], 3.0, chain).map_err(earlier)?;
    // The recipe picks the edge nearest to (60, 40, 8): the vertical one, or a seam of the round that has taken its place.
    let at = if chain { [57.0, 40.0, 8.0] } else { [60.0, 40.0, 8.0] };
    let picked = edge_at(&second, at).map_err(earlier)?;
    let edges: Vec<_> = tangent_chain(&second, picked).map_err(earlier)?.into_iter().map(|e| (e, radius)).collect();
    one(fillet(&second, &edges, &tol()))
}

/// [`windowed`] with its three holes.
fn holed() -> Result<Brep, BrepError> {
    let part = cut(&windowed()?, &cyl([52.0, 22.0, -1.0], 2.5, 22.0)?)?;
    let part = cut(&part, &cyl([15.0, 15.0, 22.0], 2.1, 9.0)?)?;
    cut(&part, &cyl([5.0, 35.0, -1.0], 1.65, 37.0)?)
}

/// [`holed`] with rounds on its front edges, on its lug and where the boss stands on it.
fn part_rounds() -> Result<Brep, BrepError> {
    let part = rounded(&holed()?, &[[0.0, 0.0, 10.0], [60.0, 0.0, 10.0]], 5.0, true)?;
    let part = rounded(&part, &[[30.0, 30.0, 35.0]], 3.0, true)?;
    rounded(&part, &[[23.0, 15.0, 20.0]], 1.0, true)
}

/// [`part_rounds`] with a chamfer on its boss and one on the back of its lug.
fn part_chamfers() -> Result<Brep, BrepError> {
    let part = chamfered(&part_rounds()?, &[[23.0, 15.0, 30.0]], Setback::Equal(1.0))?;
    chamfered(&part, &[[30.0, 40.0, 35.0]], Setback::Equal(2.0))
}

/// A thread of a standard form and size over the whole of the round face at `p`, changed by `more`.
fn threaded(part: &Brep, p: [f64; 3], form: Form, size: (f64, f64), more: impl FnOnce(&mut Thread)) -> Result<Brep, BrepError> {
    let face = face_at(part, p)?;
    // The material is inside the face of a shaft and outside that of a hole.
    let internal = !part.face(face)?.same_sense;
    let (section, taper) = standard::groove(form, size.0, size.1, internal)?;
    let mut t = Thread { taper, ..Thread::new(section, size.1) };
    more(&mut t);
    thread(part, face, &t, &tol())
}

/// A rod with a thread along its whole length.
fn rod(r: f64, h: f64, form: Form, size: (f64, f64), more: impl FnOnce(&mut Thread)) -> Bodies {
    one(threaded(&cyl([0.0; 3], r, h)?, [r, 0.0, h / 2.0], form, size, more))
}

/// ISO metric coarse threads: diameter and pitch.
const M10: (f64, f64) = (10.0, 1.5);
const M16: (f64, f64) = (16.0, 2.0);
const M30: (f64, f64) = (30.0, 3.5);

/// A rod of 10 on a head of 16.
fn bolt() -> Result<Brep, BrepError> {
    join(&cyl([0.0; 3], 8.0, 10.0)?, &cyl([0.0, 0.0, 10.0], 5.0, 25.0)?)
}

/// A rod of 20 on a head of 30.
fn screw() -> Result<Brep, BrepError> {
    join(&cyl([0.0; 3], 15.0, 10.0)?, &cyl([0.0, 0.0, 10.0], 10.0, 30.0)?)
}

/// A square nut of 40 with a bore from below its bottom to above its top.
fn nut(r: f64, h: f64) -> Result<Brep, BrepError> {
    cut(&boxed([-20.0, -20.0, 0.0], 40.0, 40.0, h)?, &cyl([0.0, 0.0, -1.0], r, h + 2.0)?)
}

fn at_end(t: &mut Thread, p: [f64; 3]) {
    t.from = Some(Vec3::from_array(p));
}

fn flange() -> Result<Brep, BrepError> {
    let part = turn(poly(&[(8.0, 0.0), (40.0, 0.0), (40.0, 10.0), (15.0, 10.0), (15.0, 30.0), (8.0, 30.0)])?, 360.0)?;
    let part = cut_each(&part, &cyl([28.0, 0.0, -1.0], 4.0, 12.0)?, round_z(6))?.remove(0);
    let part = chamfered(&part, &[[15.0, 0.0, 30.0]], Setback::Equal(1.5))?;
    rounded(&part, &[[15.0, 0.0, 10.0]], 3.0, true)
}

fn bracket() -> Result<Brep, BrepError> {
    let section = poly(&[(0.0, 0.0), (60.0, 0.0), (60.0, 8.0), (8.0, 8.0), (8.0, 50.0), (0.0, 50.0)])?;
    let part = build::extrude(&Profile::new(section), &Frame::from_xy(Vec3::new(0.0, 40.0, 0.0), Vec3::X, Vec3::Z)?, 40.0, &tol())?;
    let part = rounded(&part, &[[8.0, 20.0, 8.0]], 5.0, true)?;
    let part = chamfered(&part, &[[0.0, 20.0, 0.0]], Setback::Equal(5.0))?;
    let part = cut(&part, &cyl([40.0, 20.0, -1.0], 4.0, 10.0)?)?;
    cut(&part, &cyl_x([-1.0, 20.0, 30.0], 4.0, 10.0)?)
}

fn vents() -> Bodies {
    let part = hollow(&part_chamfers()?, &[[30.0, 20.0, 0.0]], 1.5)?;
    cut_each(&part, &cyl([30.0, 24.0, 18.0], 1.5, 3.0)?, pattern::rectangular(Row { direction: Vec3::X, count: 4, spacing: 5.0 }, None))
}

fn cases() -> Vec<(&'static str, Expect, fn() -> Bodies)> {
    vec![
        ("01-primitives/001-box", e(1, 48000.0).area(8800.0).box_like().bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]), || one(stock())),
        (
            "01-primitives/002-cylinder",
            e(1, 9_424.777_960_769).area(2_513.274_122_872).faces(3).bbox([-10.0, -10.0, 0.0], [10.0, 10.0, 30.0]),
            || one(cyl([0.0; 3], 10.0, 30.0)),
        ),
        ("01-primitives/003-cone", e(1, 3_141.592_653_59).area(1_307.618_091_939).faces(2).bbox([-10.0, -10.0, 0.0], [10.0, 10.0, 30.0]), || {
            one(build::revolve(&poly(&[(0.0, 0.0), (10.0, 0.0), (0.0, 30.0)])?, &Frame::WORLD, &tol()))
        }),
        ("01-primitives/004-frustum", e(1, 3_665.191_429_188).area(1_364.182_957_455).faces(3), || {
            one(build::revolve(&poly(&[(0.0, 0.0), (10.0, 0.0), (5.0, 20.0), (0.0, 20.0)])?, &Frame::WORLD, &tol()))
        }),
        ("01-primitives/005-sphere", e(1, 4_188.790_204_786).area(1_256.637_061_436).faces(1).bbox([-10.0; 3], [10.0; 3]), || {
            one(build::sphere(&Frame::WORLD, 10.0, &tol()))
        }),
        ("01-primitives/006-torus", e(1, 9_869.604_401_089).area(3_947.841_760_436).faces(1).bbox([-25.0, -25.0, -5.0], [25.0, 25.0, 5.0]), || {
            one(build::torus(&Frame::WORLD, 20.0, 5.0, &tol()))
        }),
        ("02-booleans/001-coincident-face-join", e(1, 72000.0).box_like().bbox([0.0, 0.0, 0.0], [60.0, 40.0, 30.0]), || {
            one(join(&stock()?, &boxed([0.0, 0.0, 20.0], 60.0, 40.0, 10.0)?))
        }),
        ("02-booleans/002-coplanar-overlap-join", e(1, 84000.0).faces(10), || one(join(&stock()?, &boxed([30.0, 20.0, 0.0], 60.0, 40.0, 20.0)?))),
        ("02-booleans/003-pocket-flush-with-top", e(1, 44000.0).faces(11), || one(cut(&stock()?, &boxed([20.0, 10.0, 10.0], 20.0, 20.0, 10.0)?))),
        ("02-booleans/004-edge-on-edge-no-overlap", e(1, 48000.0).box_like(), || one(cut(&stock()?, &boxed([0.0, -10.0, 20.0], 60.0, 10.0, 10.0)?))),
        ("02-booleans/005-vertex-on-face-no-overlap", e(1, 48000.0).box_like(), || {
            let cone = build::revolve(&poly(&[(0.0, 20.0), (10.0, 30.0), (0.0, 30.0)])?, &at(30.0, 20.0, 0.0), &tol())?;
            one(cut(&stock()?, &cone))
        }),
        ("02-booleans/006-tangent-along-line-no-overlap", e(1, 48000.0).box_like(), || one(cut(&stock()?, &cyl_x([-5.0, 20.0, 30.0], 10.0, 70.0)?))),
        ("02-booleans/007-near-tangent-gap-1e-3", e(1, 48000.0).box_like(), || one(cut(&stock()?, &cyl_x([-5.0, 20.0, 30.001], 10.0, 70.0)?))),
        ("02-booleans/008-near-tangent-gap-1e-6", e(1, 48000.0).box_like(), || one(cut(&stock()?, &cyl_x([-5.0, 20.0, 30.000_001], 10.0, 70.0)?))),
        ("02-booleans/009-near-tangent-overlap-1e-3", e(1, 47_999.988_686_461).faces(8), || {
            one(cut(&stock()?, &cyl_x([-5.0, 20.0, 29.999], 10.0, 70.0)?))
        }),
        ("02-booleans/010-near-tangent-overlap-1e-6", e(1, 48000.0), || one(cut(&stock()?, &cyl_x([-5.0, 20.0, 29.999_999], 10.0, 70.0)?))),
        ("02-booleans/011-tangent-along-circle-through-hole", e(1, 41_716.814_692_82).faces(7), || {
            let holed = cut(&stock()?, &cyl([30.0, 20.0, -1.0], 10.0, 22.0)?)?;
            one(cut(&holed, &build::sphere(&at(30.0, 20.0, 20.0), 10.0, &tol())?))
        }),
        ("02-booleans/012-tangent-along-circle-bowl", e(1, 42_764.012_244_017).faces(8), || {
            let holed = cut(&stock()?, &cyl([30.0, 20.0, 10.0], 10.0, 11.0)?)?;
            one(cut(&holed, &build::sphere(&at(30.0, 20.0, 10.0), 10.0, &tol())?))
        }),
        ("02-booleans/013-cut-across-cylinder-seam", e(1, 5_888.551_106_754).faces(6), || {
            one(cut(&cyl([0.0; 3], 10.0, 20.0)?, &boxed([5.0, -2.0, -1.0], 10.0, 4.0, 22.0)?))
        }),
        ("02-booleans/014-cut-through-sphere-pole", e(1, 4_110.943_902_105).faces(6), || {
            one(cut(&build::sphere(&Frame::WORLD, 10.0, &tol())?, &boxed([-2.0, -2.0, 5.0], 4.0, 4.0, 6.0)?))
        }),
        ("02-booleans/015-knife-edge-wedge-cut", e(1, 24000.0).counts(5, 9, 6), || wedge_cut(&[(0.0, 0.0), (60.0, 20.0), (0.0, 20.0)])),
        ("02-booleans/016-v-groove-pinches-bottom-to-line", e(2, 38400.0), || wedge_cut(&[(15.0, 25.0), (30.0, 0.0), (45.0, 25.0)])),
        ("02-booleans/017-cylinder-tangent-top-and-bottom", e(2, 29_150.444_078_461), || {
            one(cut(&stock()?, &cyl_x([-5.0, 20.0, 10.0], 10.0, 70.0)?))
        }),
        ("02-booleans/018-hole-tangent-to-side-face", e(1, 41_716.814_692_82), || one(cut(&stock()?, &cyl([30.0, 10.0, -1.0], 10.0, 22.0)?))),
        ("02-booleans/019-notch-flush-with-end-face", e(1, 32000.0).faces(10), || one(cut(&stock()?, &boxed([20.0, 10.0, -1.0], 40.0, 20.0, 22.0)?))),
        ("02-booleans/020-part-back-wall", e(1, 57000.0).faces(8).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 35.0]), || {
            one(join(&stock()?, &boxed([0.0, 30.0, 20.0], 60.0, 10.0, 15.0)?))
        }),
        ("02-booleans/021-holes-touching-at-a-point", e(1, 44_858.407_346_41).faces(8), || {
            let first = cut(&stock()?, &cyl([25.0, 20.0, -1.0], 5.0, 22.0)?)?;
            one(cut(&first, &cyl([35.0, 20.0, -1.0], 5.0, 22.0)?))
        }),
        ("02-booleans/022-cylinder-grazing-a-hole-edge", e(1, 700.169_466_214), || {
            let part = cut(&boxed([-6.0, -6.0, -5.0], 12.0, 12.0, 5.1)?, &cyl([0.0, 0.0, -4.0], 1.6, 4.1)?)?;
            let tool = cut(&boxed([0.0, 0.0, -3.9], 1.5, 1.5, 7.1)?, &cyl([0.0003, 0.0, -4.0], 1.5, 7.5)?)?;
            one(cut(&part, &tool))
        }),
        ("02-booleans/023-lips-1e-4-off-the-walls-joined", e(1, 769.468_974_796), || {
            let base = build::extrude(&Profile { outer: stadium(5.0), holes: vec![stadium(3.0)] }, &Frame::WORLD, 2.0, &tol())?;
            let near = build::extrude(&Profile::new(lip(0.0001, 10.0, 1.0)), &at(0.0, 0.0, 2.0), 18.0, &tol())?;
            let far = build::extrude(&Profile::new(lip(-0.0001, -10.0, -1.0)), &at(0.0, 0.0, 2.0), 18.0, &tol())?;
            one(join(&join(&base, &near)?, &far))
        }),
        ("02-booleans/024-wall-halves-merged-into-a-flange", e(1, 37_875.041_031_679), || {
            let section = poly(&[(8.0, 0.0), (30.0, 0.0), (30.0, 6.0), (18.0, 6.0), (18.0, 22.0), (8.0, 22.0)])?;
            let hub = build::revolve(&section, &Frame::WORLD, &tol())?;
            one(join(&hub, &build::extrude(&ring(30.0, 18.0)?, &at(0.0, 0.0, 6.0), 5.0, &tol())?))
        }),
        ("02-booleans/025-flush-chord-layers-joined", e(1, 24_340.935_804_077), flush_chord_layers),
        ("03-analytic-profiles/001-extrude-rect-with-arc-end", e(1, 60_566.370_614_359).area(10_513.274_122_872).faces(6), || {
            let outline = Profile2 {
                start: Vec2::new(60.0, 0.0),
                segs: vec![
                    Seg::Arc { center: Vec2::new(60.0, 20.0), sweep: PI },
                    Seg::Line { to: Vec2::new(0.0, 40.0) },
                    Seg::Line { to: Vec2::new(0.0, 0.0) },
                    Seg::Line { to: Vec2::new(60.0, 0.0) },
                ],
            };
            prism(outline, 20.0)
        }),
        ("03-analytic-profiles/002-extrude-annulus", e(1, 14_137.166_941_154).area(4_712.388_980_385).faces(4), || {
            one(build::extrude(&ring(20.0, 10.0)?, &Frame::WORLD, 15.0, &tol()))
        }),
        ("03-analytic-profiles/003-extrude-tapered-circle", e(1, 5_247.894_567_706).faces(3), || {
            let circle = Profile::new(Profile2::circle(Vec2::ZERO, 10.0)?);
            one(build::extrude_tapered(&circle, &Frame::WORLD, 20.0, (-5f64).to_radians(), &tol()))
        }),
        ("03-analytic-profiles/004-revolve-full-off-axis", e(1, 28_274.333_882_308).area(7_539.822_368_616).faces(4), || {
            one(build::revolve(&poly(&[(10.0, 0.0), (20.0, 0.0), (20.0, 30.0), (10.0, 30.0)])?, &Frame::WORLD, &tol()))
        }),
        ("03-analytic-profiles/005-revolve-touching-axis-hemisphere", e(1, 16_755.160_819_146).area(3_769.911_184_308).faces(2), || {
            let quarter = Profile2 {
                start: Vec2::new(0.0, 20.0),
                segs: vec![
                    Seg::Line { to: Vec2::new(0.0, 0.0) },
                    Seg::Line { to: Vec2::new(20.0, 0.0) },
                    Seg::Arc { center: Vec2::ZERO, sweep: PI / 2.0 },
                ],
            };
            one(build::revolve(&quarter, &Frame::WORLD, &tol()))
        }),
        ("03-analytic-profiles/006-revolve-partial-90", e(1, 2_356.194_490_192).faces(6), || {
            one(turn(poly(&[(10.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0)])?, 90.0))
        }),
        ("03-analytic-profiles/007-revolve-180-touching-axis", e(1, 7_068.583_470_577).area(2_249.336_143_135).faces(4), || {
            one(turn(poly(&[(0.0, 0.0), (15.0, 0.0), (15.0, 20.0), (0.0, 20.0)])?, 180.0))
        }),
        ("03-analytic-profiles/008-extrude-slot", e(1, 11_141.592_653_59).area(3_656.637_061_436).faces(6), || {
            prism(slot(0.0, 40.0, 0.0, 10.0), 10.0)
        }),
        ("03-analytic-profiles/009-part-boss-and-slot", e(1, 55_605.309_649_149).faces(14), boss_and_slot),
        ("03-analytic-profiles/010-revolve-horn-torus-270", e(1, 28_932.176_098_892), || {
            let half_disc = Profile2 {
                start: Vec2::new(14.0, -14.0),
                segs: vec![Seg::Arc { center: Vec2::new(14.0, 0.0), sweep: PI }, Seg::Line { to: Vec2::new(14.0, -14.0) }],
            };
            one(turn(half_disc, 270.0))
        }),
        ("04-spline-profiles/001-extrude-bezier-arch", e(1, 8200.0).faces(6).bbox([0.0, 0.0, 0.0], [40.0, 25.0, 10.0]), || {
            let from = Vec2::new(40.0, 10.0);
            let arch = Seg::bezier(from, &[Vec2::new(30.0, 30.0), Vec2::new(10.0, 30.0), Vec2::new(0.0, 10.0)])?;
            let lines = [(0.0, 0.0), (40.0, 0.0), (40.0, 10.0)].map(|(x, y)| Seg::Line { to: Vec2::new(x, y) });
            prism(Profile2 { start: from, segs: std::iter::once(arch).chain(lines).collect() }, 10.0)
        }),
        ("04-spline-profiles/002-revolve-bezier-profile", e(1, 34_131.160_186_501).area(5_856.982_454_47).faces(3), || {
            let from = Vec2::new(20.0, 0.0);
            let side = Seg::bezier(from, &[Vec2::new(30.0, 10.0), Vec2::new(10.0, 20.0), Vec2::new(15.0, 30.0)])?;
            let lines = [(0.0, 30.0), (0.0, 0.0), (20.0, 0.0)].map(|(x, y)| Seg::Line { to: Vec2::new(x, y) });
            one(build::revolve(&Profile2 { start: from, segs: std::iter::once(side).chain(lines).collect() }, &Frame::WORLD, &tol()))
        }),
        ("04-spline-profiles/003-pipe-along-bezier", e(1, 580.824_882_281).area(605.957_623_51), || {
            along_the_bezier(Profile2::circle(Vec2::ZERO, 2.0)?)
        }),
        ("04-spline-profiles/004-sweep-square-along-bezier", e(1, 739.529_208_687).area(771.529_208_687), || along_the_bezier(square(2.0)?)),
        ("04-spline-profiles/005-loft-square-frustum", e(1, 28000.0).area(5_794.733_192_202).faces(6), || {
            loft(&[(0.0, square(20.0)?), (30.0, square(10.0)?)])
        }),
        ("04-spline-profiles/006-loft-circle-frustum", e(1, 21_991.148_575_129).faces(3), || {
            loft(&[(0.0, Profile2::circle(Vec2::ZERO, 20.0)?), (30.0, Profile2::circle(Vec2::ZERO, 10.0)?)])
        }),
        (
            "04-spline-profiles/007-loft-three-circles",
            e(1, 23_457.225_146_804).area(6_453.967_215_397).counts(3, 3, 2).rel(1.0e-5).bbox([-20.0, -20.0, 0.0], [20.0, 20.0, 40.0]),
            || {
                let circle = |r: f64| Profile2::circle(Vec2::ZERO, r);
                loft(&[(0.0, circle(20.0)?), (20.0, circle(10.0)?), (40.0, circle(20.0)?)])
            },
        ),
        (
            "04-spline-profiles/008-loft-square-to-circle",
            e(1, 26_310.543_837_086).counts(6, 12, 8).rel(1.0e-5).bbox([-20.0, -20.0, 0.0], [20.0, 20.0, 30.0]),
            || loft(&[(0.0, square(20.0)?), (30.0, Profile2::circle(Vec2::ZERO, 10.0)?)]),
        ),
        (
            "04-spline-profiles/009-extrude-periodic-fit-spline",
            e(1, 12_281.012_021_778)
                .area(3_698.602_434_791)
                .counts(3, 3, 2)
                .rel(1.0e-5)
                .bbox([-20.0, -19.600_203_460_293, 0.0], [20.0, 19.600_203_460_293, 10.0]),
            || {
                let points = [(20.0, 0.0), (10.0, 17.0), (-10.0, 17.0), (-20.0, 0.0), (-10.0, -17.0), (10.0, -17.0)];
                let spline = NurbsCurve::through(&points.map(|(x, y)| Vec3::new(x, y, 0.0)), true)?;
                prism(Profile2 { start: Vec2::new(20.0, 0.0), segs: vec![Seg::Spline(Arc::new(spline))] }, 10.0)
            },
        ),
        ("04-spline-profiles/010-part-bezier-window", e(1, 54_273.309_649_149).faces(16), || one(windowed())),
        ("04-spline-profiles/011-crossing-pleated-loft-skins-joined", e(1, 44_443.492_600_859).faces(388), || {
            Err(BrepError::Unsupported("booleans of ruled faces between lines that are not parallel".into()))
        }),
        ("04-spline-profiles/012-loft-ribs-joined-to-a-rounded-pad", e(1, 100_193.017_956_313).rel(1.0e-4), || {
            Err(BrepError::Unsupported("an ellipse as a section of a loft, and booleans of its ruled faces".into()))
        }),
        ("05-holes-and-taps/001-simple-through", e(1, 46_429.203_673_205).faces(7), || through(10.0)),
        ("05-holes-and-taps/002-simple-blind-flat", e(1, 47_214.601_836_603).faces(8), || blind(10.0)),
        ("05-holes-and-taps/003-drilled-blind-118", e(1, 47_135.949_365_496).faces(8), || drilled(10.0, 10.0)),
        ("05-holes-and-taps/004-counterbore", e(1, 46_926.505_223_898).faces(9), || {
            one(drill(&stock()?, [30.0, 20.0, 21.0], -Vec3::Z, &[(0.0, 0.0), (5.5, 0.0), (5.5, 7.4), (3.3, 7.4), (3.3, 22.0), (0.0, 22.0)]))
        }),
        ("05-holes-and-taps/005-countersink", e(1, 47_219.571_836_181).faces(8), || {
            one(drill(&stock()?, [30.0, 20.0, 21.0], -Vec3::Z, &[(0.0, 0.0), (7.0, 0.0), (3.3, 3.7), (3.3, 22.0), (0.0, 22.0)]))
        }),
        ("05-holes-and-taps/006-tapped-m6-through", e(1, 47_607.300_918_301).faces(7), || through(5.0)),
        ("05-holes-and-taps/007-tapped-m8-blind", e(1, 47_539.467_413_298).faces(8), || drilled(6.8, 12.0)),
        ("05-holes-and-taps/008-tapped-m5-into-curved-face", e(1, 74_844.811_387_116).faces(4), || {
            one(cut(&cyl_x([0.0; 3], 20.0, 60.0)?, &cyl([30.0, 0.0, -21.0], 2.1, 42.0)?))
        }),
        ("05-holes-and-taps/009-hole-0.5-from-edge", e(1, 46_429.203_673_205).faces(7), || one(straight(&stock()?, 5.5, 20.0, 10.0, -1.0))),
        ("05-holes-and-taps/010-hole-tangent-to-end-face", e(1, 46_429.203_673_205), || one(straight(&stock()?, 5.0, 20.0, 10.0, -1.0))),
        ("05-holes-and-taps/011-crossing-holes-steinmetz", e(1, 43_954.277_686_282).faces(10), || {
            one(drill_y(&straight(&stock()?, 30.0, 20.0, 10.0, -1.0)?, 30.0, 10.0))
        }),
        ("05-holes-and-taps/012-crossing-tapped-holes-offset", e(1, 46_870.219_105_712), || {
            one(drill_y(&straight(&stock()?, 30.0, 20.0, 5.0, -1.0)?, 32.0, 5.0))
        }),
        ("05-holes-and-taps/013-part-holes", e(1, 53_470.420_668_652).faces(20), || one(holed())),
        ("05-holes-and-taps/014-tapped-1-4-20-unc-through", e(1, 47_590.570_222_74).faces(7), || through(5.1054)),
        ("05-holes-and-taps/015-tapped-1-4-28-unf-blind", e(1, 47_766.717_110_517).faces(8), || blind(5.45)),
        ("05-holes-and-taps/016-tapped-rc-1-2-through", e(1, 43_134.301_298_12).faces(7), || through(17.6)),
        ("05-holes-and-taps/017-tapped-1-4-npt-through", e(1, 46_150.819_294_189).faces(7), || through(10.85)),
        ("06-threads/001-external-m10-full", e(1, 1954.24591725).rel(5.0e-3), || rod(5.0, 30.0, Form::Metric, M10, |_| {})),
        ("06-threads/002-external-m10x1-fine", e(1, 2081.901104148).rel(5.0e-3), || rod(5.0, 30.0, Form::Metric, (10.0, 1.0), |_| {})),
        (
            "06-threads/003-external-m10-partial-length",
            e(1, 2155.220203721).rel(5.0e-4).bbox([-5.0, -5.0, 0.0], [5.0, 5.0, 30.0]).centroid([0.0, 0.0, 14.300_624_991]),
            || {
                rod(5.0, 30.0, Form::Metric, M10, |t| {
                    at_end(t, [0.0, 0.0, 30.0]);
                    t.length = Some(15.0);
                })
            },
        ),
        (
            "06-threads/004-external-m10-to-shoulder",
            e(1, 3639.157562673).rel(5.0e-4).bbox([-8.0, -8.0, 0.0], [8.0, 8.0, 35.0]).centroid([0.0, 0.0, 12.831_323]),
            || one(threaded(&bolt()?, [5.0, 0.0, 20.0], Form::Metric, M10, |_| {})),
        ),
        ("06-threads/005-internal-m10-through", e(1, 16688.181199219).rel(5.0e-3), || {
            one(threaded(
                &cut(&boxed([0.0; 3], 30.0, 30.0, 20.0)?, &cyl([15.0, 15.0, -1.0], 4.25, 22.0)?)?,
                [19.25, 15.0, 10.0],
                Form::Metric,
                M10,
                |_| {},
            ))
        }),
        ("06-threads/006-external-m10-into-chamfer", e(1, 1948.692985041).rel(5.0e-3), || {
            let part = chamfered(&cyl([0.0; 3], 5.0, 30.0)?, &[[5.0, 0.0, 30.0]], Setback::Equal(1.0))?;
            one(threaded(&part, [5.0, 0.0, 15.0], Form::Metric, M10, |_| {}))
        }),
        (
            "06-threads/007-external-m10-at-filleted-shoulder",
            e(1, 3659.598949526).rel(5.0e-4).bbox([-8.0, -8.0, 0.0], [8.0, 8.0, 35.0]).centroid([0.0, 0.0, 12.817_761]),
            || {
                let part = rounded(&bolt()?, &[[5.0, 0.0, 10.0]], 1.0, true)?;
                one(threaded(&part, [5.0, 0.0, 20.0], Form::Metric, M10, |_| {}))
            },
        ),
        ("06-threads/008-multi-start-thread", e(1, 1954.24591725).rel(1.0e-4), || rod(5.0, 30.0, Form::Metric, M10, |t| t.starts = 2)),
        ("06-threads/009-thread-runout-length", e(1, 3673.442500807).rel(1.0e-4).bbox([-8.0, -8.0, 0.0], [8.0, 8.0, 35.0]), || {
            one(threaded(&bolt()?, [5.0, 0.0, 20.0], Form::Metric, M10, |t| {
                at_end(t, [0.0, 0.0, 35.0]);
                t.runout = 3.0;
            }))
        }),
        ("06-threads/010-part-threaded-boss", e(1, 53181.215815383).rel(1.0e-4).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 35.0]), || {
            one(threaded(&holed()?, [23.0, 15.0, 25.0], Form::Metric, M16, |_| {}))
        }),
        ("06-threads/011-external-tr20x4", e(1, 6065.46543972).rel(1.0e-4), || rod(10.0, 24.0, Form::Trapezoidal, (20.0, 4.0), |_| {})),
        ("06-threads/012-external-acme-3-4-6", e(1, 5689.272256144).rel(1.0e-4), || rod(9.525, 25.4, Form::Acme, (19.05, 25.4 / 6.0), |_| {})),
        ("06-threads/013-external-s20x4", e(1, 5454.579522681).rel(1.0e-4), || rod(10.0, 24.0, Form::Buttress, (20.0, 4.0), |_| {})),
        ("06-threads/014-external-buttress-asme-1.5-8", e(1, 19631.082660727).rel(1.0e-4), || {
            rod(19.05, 19.05, Form::ButtressAsme, (38.1, 25.4 / 8.0), |_| {})
        }),
        ("06-threads/015-internal-tr20x4-nut", e(1, 32097.519700251).rel(1.0e-4), || {
            one(threaded(&nut(8.0, 24.0)?, [8.0, 0.0, 12.0], Form::Trapezoidal, (20.0, 4.0), |_| {}))
        }),
        ("06-threads/016-external-m10-left-hand", e(1, 1954.24591725).rel(1.0e-4), || rod(5.0, 30.0, Form::Metric, M10, |t| t.hand = Hand::Left)),
        ("06-threads/017-external-m10-chamfered-tip", e(1, 1945.354522563).rel(1.0e-4), || {
            let tip = standard::chamfered_end(Form::Metric, M10.1)?;
            rod(5.0, 30.0, Form::Metric, M10, |t| t.tips = [Some(tip); 2])
        }),
        ("06-threads/018-external-m10-both-hands", e(1, 1804.920030661).rel(1.0e-4), || rod(5.0, 30.0, Form::Metric, M10, |t| t.hand = Hand::Both)),
        ("06-threads/019-external-tr40x14-p7-two-start", e(1, 43534.483709054).rel(1.0e-4).bbox([-20.0, -20.0, 0.0], [20.0, 20.0, 42.0]), || {
            rod(20.0, 42.0, Form::Trapezoidal, (40.0, 7.0), |t| t.starts = 2)
        }),
        ("06-threads/020-external-g-1-2", e(1, 3355.923237102).rel(1.0e-4), || {
            rod(10.4775, 10.885_714_285_714_286, Form::Pipe, (20.955, 25.4 / 14.0), |_| {})
        }),
        ("06-threads/021-internal-rp-1-2", e(1, 14061.219568064).rel(1.0e-4), || {
            one(threaded(
                &nut(9.315_763_871_428_57, 10.885_714_285_714_286)?,
                [9.315_763_871_428_57, 0.0, 5.0],
                Form::Pipe,
                (20.955, 25.4 / 14.0),
                |_| {},
            ))
        }),
        ("06-threads/022-external-r-1-2-taper", e(1, 8233.026663883).rel(1.0e-4).bbox([-10.65, -10.65, 0.0], [10.65, 10.65, 25.0]), || {
            rod(10.65, 25.0, Form::PipeTaper, (20.4425, 25.4 / 14.0), |t| {
                at_end(t, [0.0, 0.0, 25.0]);
                t.length = Some(13.2);
            })
        }),
        ("06-threads/023-external-1-2-npt", e(1, 8226.404941856).rel(1.0e-4).bbox([-10.668, -10.668, 0.0], [10.668, 10.668, 25.0]), || {
            rod(10.668, 25.0, Form::Npt, ((0.75843 + 0.8 / 14.0) * 25.4, 25.4 / 14.0), |t| {
                at_end(t, [0.0, 0.0, 25.0]);
                t.length = Some(13.556);
            })
        }),
        ("06-threads/024-internal-rc-1-2-taper", e(1, 17217.301204408).rel(1.0e-4).bbox([-20.0, -20.0, 0.0], [20.0, 20.0, 13.2]), || {
            one(threaded(&nut(8.8, 13.2)?, [8.8, 0.0, 6.6], Form::PipeTaper, (18.631 + 2.0 * 0.640_327 * 25.4 / 14.0, 25.4 / 14.0), |t| {
                at_end(t, [0.0, 0.0, 13.2])
            }))
        }),
        (
            "06-threads/025-external-s20x4-steep-flank-end-to-shoulder",
            e(1, 13886.807873931).rel(1.0e-4).bbox([-15.0, -15.0, 0.0], [15.0, 15.0, 40.0]),
            || one(threaded(&screw()?, [10.0, 0.0, 25.0], Form::Buttress, (20.0, 4.0), |_| {})),
        ),
        (
            "06-threads/026-external-s20x4-steep-flank-start-to-shoulder",
            e(1, 13886.807873931).rel(1.0e-4).bbox([-15.0, -15.0, 0.0], [15.0, 15.0, 40.0]),
            || one(threaded(&screw()?, [10.0, 0.0, 25.0], Form::Buttress, (20.0, 4.0), |t| t.section.flanks.reverse())),
        ),
        ("06-threads/027-external-m10-chamfered-start", e(1, 1949.80017257).rel(1.0e-4), || {
            let tip = standard::chamfered_end(Form::Metric, M10.1)?;
            rod(5.0, 30.0, Form::Metric, M10, |t| {
                at_end(t, [0.0, 0.0, 30.0]);
                t.tips = [Some(tip), None];
            })
        }),
        ("06-threads/028-external-tr20x4-chamfer-30-deg-2.5-deep", e(1, 5769.125597583).rel(1.0e-4), || {
            rod(10.0, 24.0, Form::Trapezoidal, (20.0, 4.0), |t| t.tips = [Some(Tip { depth: 2.5, angle: PI / 6.0 }); 2])
        }),
        ("06-threads/029-external-tr20x4-chamfer-needs-depth", refused("ISO 4753's chamfered end is for ISO metric threads"), || {
            let tip = standard::chamfered_end(Form::Trapezoidal, 4.0)?;
            rod(10.0, 24.0, Form::Trapezoidal, (20.0, 4.0), |t| t.tips = [Some(tip); 2])
        }),
        ("06-threads/030-square-thread-refused", refused("no current standard defines a square thread"), || {
            rod(10.0, 24.0, Form::Square, (20.0, 4.0), |_| {})
        }),
        ("07-fillets/001-single-edge-r5", e(1, 47_678.097_245_096).faces(7), || one(rounded(&stock()?, &[[30.0, 0.0, 20.0]], 5.0, true))),
        ("07-fillets/002-four-vertical-edges-r5", e(1, 47_570.796_326_795).faces(10), || one(round_corners())),
        ("07-fillets/003-tangent-chain-r3", e(1, 47_209.224_452_285).faces(18), || {
            let (a, b, c) = (1.464_466_094_067_262_7, 58.535_533_905_932_74, 38.535_533_905_932_74);
            let straight = [[30.0, 0.0, 20.0], [60.0, 20.0, 20.0], [30.0, 40.0, 20.0], [0.0, 20.0, 20.0]];
            let points = [&straight[..], &[[a, a, 20.0], [b, a, 20.0], [b, c, 20.0], [a, c, 20.0]]].concat();
            one(rounded(&round_corners()?, &points, 3.0, true))
        }),
        ("07-fillets/004-convex-and-concave-r5", e(1, 14000.0).faces(10), || {
            let part = prism(poly(&[(0.0, 0.0), (40.0, 0.0), (40.0, 10.0), (10.0, 10.0), (10.0, 40.0), (0.0, 40.0)])?, 20.0)?.remove(0);
            one(rounded(&part, &[[10.0, 10.0, 10.0], [0.0, 0.0, 10.0]], 5.0, true))
        }),
        ("07-fillets/005-variable-r5-to-r1", e(1, 47_867.141_499).faces(7).rel(1.0e-6), || tapering(1.0)),
        ("07-fillets/006-variable-r5-to-zero", e(1, 47_892.944_026).faces(7).rel(1.0e-6), || tapering(0.0)),
        ("07-fillets/007-variable-r5-to-1e-3", e(1, 47_892.922_513).faces(7).rel(1.0e-6), || tapering(1.0e-3)),
        ("07-fillets/008-constant-r1e-3", e(1, 47_999.999_987_124).faces(7), || one(rounded(&stock()?, &[[30.0, 0.0, 20.0]], 1.0e-3, true))),
        ("07-fillets/009-corner-three-equal-r5", e(1, 47_377.120_025_868).faces(10), || {
            one(rounded(&stock()?, &[[30.0, 40.0, 20.0], [60.0, 20.0, 20.0], [60.0, 40.0, 10.0]], 5.0, true))
        }),
        (
            "07-fillets/010-corner-unequal-r7-r3",
            e(1, 47_604.384_347_169).counts(10, 22, 14).rel(1.0e-5).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]),
            || one(rounded(&rounded(&stock()?, &[[60.0, 40.0, 10.0]], 7.0, true)?, &[[60.0, 15.0, 20.0]], 3.0, true)),
        ),
        (
            "07-fillets/011-chain-ending-at-corner",
            e(1, 47_475.479_200_978).counts(8, 17, 11).rel(1.0e-5).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]),
            || one(rounded(&stock()?, &[[30.0, 40.0, 20.0], [60.0, 20.0, 20.0]], 5.0, true)),
        ),
        (
            "07-fillets/012-variable-into-rounded-corner",
            e(1, 47_755.125_926).counts(8, 18, 12).rel(1.0e-6).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]),
            || Err(BrepError::Unsupported("a round with a changing radius that runs on into another round".into())),
        ),
        (
            "07-fillets/013-corner-setback",
            e(1, 47_328.434_587_888).counts(15, 36, 23).rel(0.001_193_917_032_333_4).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]),
            || Err(BrepError::Unsupported("a corner of rounds that is set back".into())),
        ),
        ("07-fillets/014-curved-edge-r2", e(1, 6_231.659_467_358).faces(4), || {
            one(rounded(&cyl([0.0; 3], 10.0, 20.0)?, &[[10.0, 0.0, 20.0]], 2.0, true))
        }),
        // The case also asks for continuous curvature, which this does not grade: it must not be listed until it does.
        ("07-fillets/015-corner-g2-patch", shape(1).faces(10).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]), || {
            Err(BrepError::Unsupported("a corner of rounds with continuous curvature".into()))
        }),
        ("07-fillets/016-corner-three-sequential-r5-r3-r7", refused("nothing to round"), || one_by_one(true, 7.0)),
        ("07-fillets/017-part-rounds", e(1, 53_151.022_090_693).faces(24), || one(part_rounds())),
        ("07-fillets/018-corner-three-sequential-r5-r3-r2", refused("nothing to round"), || one_by_one(true, 2.0)),
        // As 015.
        ("07-fillets/019-concave-corner-g2-patch", shape(1).faces(13).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]), || {
            Err(BrepError::Unsupported("a corner of rounds with continuous curvature".into()))
        }),
        (
            "07-fillets/020-corner-three-sequential-r5-r3-r7-partial-chain",
            refused("the fillet is larger than the faces beside its edges allow"),
            || one_by_one(false, 7.0),
        ),
        ("07-fillets/021-corner-three-sequential-r5-r3-r2-partial-chain", shape(1).faces(11).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]), || {
            one_by_one(false, 2.0)
        }),
        ("08-chamfers/001-equal-5", e(1, 47250.0).faces(7), || one(chamfered(&stock()?, &[[30.0, 0.0, 20.0]], Setback::Equal(5.0)))),
        ("08-chamfers/002-two-distances-5-3", e(1, 47550.0).faces(7), || {
            let part = stock()?;
            one(chamfered(&part, &[[30.0, 0.0, 20.0]], Setback::Sides { on: top(&part)?, distance: 5.0, other: 3.0 }))
        }),
        ("08-chamfers/003-distance-angle-5-30", e(1, 47_566.987_298_108).faces(7), || {
            let part = stock()?;
            one(chamfered(&part, &[[30.0, 0.0, 20.0]], Setback::Angle { on: top(&part)?, distance: 5.0, angle: 30f64.to_radians() }))
        }),
        ("08-chamfers/004-corner-three-equal-3", e(1, 47_480.25).faces(9), || {
            one(chamfered(&stock()?, &[[30.0, 40.0, 20.0], [60.0, 20.0, 20.0], [60.0, 40.0, 10.0]], Setback::Equal(3.0)))
        }),
        ("08-chamfers/005-corner-two-mitred-3", e(1, 47559.0).faces(8), || {
            one(chamfered(&stock()?, &[[30.0, 40.0, 20.0], [60.0, 20.0, 20.0]], Setback::Equal(3.0)))
        }),
        ("08-chamfers/006-curved-edge-2", e(1, 6_165.899_181_446).faces(4), || {
            one(chamfered(&cyl([0.0; 3], 10.0, 20.0)?, &[[10.0, 0.0, 20.0]], Setback::Equal(2.0)))
        }),
        (
            "08-chamfers/007-chamfer-then-fillets",
            e(1, 47_700.047_187_503).counts(9, 21, 14).rel(1.0e-5).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]),
            || {
                let part = chamfered(&stock()?, &[[30.0, 0.0, 20.0]], Setback::Equal(3.0))?;
                one(rounded(&part, &[[0.0, 0.0, 5.0], [60.0, 0.0, 5.0]], 2.0, true))
            },
        ),
        ("08-chamfers/008-part-chamfers", e(1, 53_006.936_547_015).faces(26), || one(part_chamfers())),
        ("09-shells-and-offsets/001-box-open-top-t2", e(1, 11712.0).faces(11), || one(hollow(&stock()?, &[[30.0, 20.0, 20.0]], 2.0))),
        ("09-shells-and-offsets/002-cylinder-open-top-t1", e(1, 2_045.176_817_487).faces(5), || {
            one(hollow(&cyl([0.0; 3], 10.0, 30.0)?, &[[0.0, 0.0, 30.0]], 1.0))
        }),
        ("09-shells-and-offsets/003-tube-two-open-faces", e(1, 7680.0).faces(10), || {
            one(hollow(&stock()?, &[[30.0, 20.0, 20.0], [30.0, 20.0, 0.0]], 2.0))
        }),
        ("09-shells-and-offsets/004-thin-wall-0.2", e(1, 1_268.832).faces(11), || one(hollow(&stock()?, &[[30.0, 20.0, 20.0]], 0.2))),
        ("09-shells-and-offsets/005-shell-rounds-r5-t2", e(1, 11_421.858_316_913).faces(19), || {
            one(hollow(&round_corners()?, &[[30.0, 20.0, 20.0]], 2.0))
        }),
        ("09-shells-and-offsets/006-shell-rounds-r1-thinner-than-t2", e(1, 11_694.831_853_072).faces(15), || {
            let corners = [[0.0, 0.0, 10.0], [60.0, 0.0, 10.0], [60.0, 40.0, 10.0], [0.0, 40.0, 10.0]];
            one(hollow(&rounded(&stock()?, &corners, 1.0, true)?, &[[30.0, 20.0, 20.0]], 2.0))
        }),
        ("09-shells-and-offsets/007-offset-top-face-5", e(1, 60000.0).faces(6), || {
            let part = stock()?;
            one(offset_faces(&part, &[(top(&part)?, 5.0)], &tol()))
        }),
        ("09-shells-and-offsets/008-offset-cylinder-wall-2", e(1, 9_047.786_842_339).faces(3), || {
            let part = cyl([0.0; 3], 10.0, 20.0)?;
            one(offset_faces(&part, &[(face_at(&part, [10.0, 0.0, 10.0])?, 2.0)], &tol()))
        }),
        ("09-shells-and-offsets/009-shell-outside-t2", e(1, 13952.0).faces(11), || {
            let part = stock()?;
            one(shell(&part, &[top(&part)?], 2.0, Wall::Outside, &tol()))
        }),
        (
            "09-shells-and-offsets/010-shell-under-rounded-top",
            e(1, 11_375.173_947_397).counts(19, 40, 24).rel(1.0e-5).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]),
            || {
                let edges = [[30.0, 0.0, 20.0], [60.0, 20.0, 20.0], [30.0, 40.0, 20.0], [0.0, 20.0, 20.0]];
                one(hollow(&rounded(&stock()?, &edges, 3.0, true)?, &[[30.0, 20.0, 0.0]], 2.0))
            },
        ),
        ("09-shells-and-offsets/011-part-shell", e(1, 15_397.712_974_981).rel(1.0e-4).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 35.0]), || {
            one(hollow(&part_chamfers()?, &[[30.0, 20.0, 0.0]], 1.5))
        }),
        ("09-shells-and-offsets/012-closed-shell-sealed-void", e(1, 15744.0).faces(12).shells(2), || one(hollow(&stock()?, &[], 2.0))),
        ("09-shells-and-offsets/013-dome-shelled-from-base", e(1, 4_540.648_581_988).faces(3), || one(dome())),
        (
            "09-shells-and-offsets/014-drafted-box-with-rounds-shelled",
            e(1, 47_497.554_428_404)
                .counts(19, 48, 32)
                .rel(1.0e-5)
                .centroid([0.0, 0.0, 12.820_492_322_003_297])
                .bbox([-60.0, -40.0, 0.0], [60.0, 40.0, 40.0]),
            || {
                let base = Profile::new(Profile2::rectangle(-60.0, -40.0, 60.0, 40.0)?);
                let part = build::extrude_tapered(&base, &Frame::WORLD, 40.0, (-5f64).to_radians(), &tol())?;
                let (x, y) = (58.250_226_729_481_52, 38.250_226_729_481_52);
                let part = rounded(&part, &[[x, y, 20.0], [x, -y, 20.0], [-x, y, 20.0], [-x, -y, 20.0]], 4.0, true)?;
                one(hollow(&part, &[[0.0, 0.0, 40.0]], 2.0))
            },
        ),
        ("09-shells-and-offsets/015-shelled-dome-ring-joined-back", e(1, 5_540.611_995_642), || {
            one(join(&dome()?, &build::extrude(&ring(20.0, 18.0)?, &Frame::WORLD, 10.0, &tol())?))
        }),
        ("10-patterns-and-mirrors/001-rect-pattern-holes", e(1, 22_821.902_754_904).faces(12), || {
            let rows =
                pattern::rectangular(Row { direction: Vec3::X, count: 3, spacing: 20.0 }, Some(Row { direction: Vec3::Y, count: 2, spacing: 20.0 }));
            cut_each(&boxed([0.0; 3], 60.0, 40.0, 10.0)?, &cyl([10.0, 10.0, -1.0], 2.5, 12.0)?, rows)
        }),
        ("10-patterns-and-mirrors/002-circular-pattern-holes", e(1, 26_012.387_171_723).faces(11), || {
            cut_each(&cyl([0.0; 3], 30.0, 10.0)?, &cyl([20.0, 0.0, -1.0], 3.0, 12.0)?, round_z(8))
        }),
        ("10-patterns-and-mirrors/003-overlapping-pattern-leaves-core", e(2, 9_195.867_287_979), || {
            cut_each(&cyl([0.0; 3], 20.0, 10.0)?, &cyl([6.0, 0.0, -1.0], 5.0, 12.0)?, round_z(6))
        }),
        ("10-patterns-and-mirrors/004-mirror-body-joined", e(1, 44_858.407_346_41).faces(8), || {
            let half = straight(&boxed([0.0; 3], 30.0, 40.0, 20.0)?, 20.0, 20.0, 10.0, -1.0)?;
            one(join(&half, &half.moved(&mirror_at_30()?)?))
        }),
        ("10-patterns-and-mirrors/005-mirror-feature", e(1, 44_858.407_346_41).faces(8), || {
            cut_each(&stock()?, &cyl([20.0, 20.0, -1.0], 5.0, 22.0)?, Ok(vec![Transform::IDENTITY, mirror_at_30()?]))
        }),
        ("10-patterns-and-mirrors/006-circular-pattern-counterbores", e(1, 26_304.555_288_507).faces(21), || {
            let section = poly(&[(0.0, 0.0), (4.5, 0.0), (4.5, 4.0), (2.5, 4.0), (2.5, 12.0), (0.0, 12.0)])?;
            let tool = build::revolve(&section, &Frame::new(Vec3::new(20.0, 0.0, 11.0), -Vec3::Z, None)?, &tol())?;
            cut_each(&cyl([0.0; 3], 30.0, 10.0)?, &tool, round_z(6))
        }),
        ("10-patterns-and-mirrors/007-pattern-bodies", e(4, 1_130.973_355_292).faces(12), || {
            pattern::copies(&cyl([0.0; 3], 3.0, 10.0)?, &pattern::rectangular(Row { direction: Vec3::X, count: 4, spacing: 10.0 }, None)?)
        }),
        ("10-patterns-and-mirrors/008-part-vents", e(1, 15_355.301_474_157).rel(1.0e-4).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 35.0]), vents),
        ("11-cumulative-parts/001-bracket", e(1, 31550.354117284).faces(12), || one(bracket())),
        ("11-cumulative-parts/002-flange", e(1, 55442.531825321).faces(14), || one(flange())),
        ("11-cumulative-parts/003-threaded-flange", e(1, 52806.59870975).rel(1.0e-4).bbox([-40.0, -40.0, 0.0], [40.0, 40.0, 30.0]), || {
            let part = threaded(&flange()?, [15.0, 0.0, 20.0], Form::Metric, M30, |_| {})?;
            cut_each(&part, &cyl([0.0, 28.0, -1.0], 3.4, 12.0)?, round_z(3))
        }),
        ("11-cumulative-parts/004-housing", e(1, 15111.5575).rel(1.0e-4).bbox([0.0, 0.0, 0.0], [60.0, 40.0, 35.0]), || {
            one(threaded(&vents()?.remove(0), [23.0, 15.0, 25.0], Form::Metric, M16, |_| {}))
        }),
        ("12-sheet-metal/001-base-flange", e(1, 12000.0).area(12640.0).box_like().bbox([0.0; 3], [100.0, 60.0, 2.0]), || one(plate()?.body())),
        ("12-sheet-metal/002-edge-flange-90", e(1, 15_428.318_530_718).faces(10).bbox([0.0; 3], [100.0, 60.0, 20.0]), || one(bent_up()?.body())),
        ("12-sheet-metal/003-four-flanges-90-closed-corners", e(1, 22_251.656_328_684).bbox([0.0; 3], [100.0, 60.0, 20.0]), || {
            one(tray(90.0, Relief::Notch)?.body())
        }),
        (
            "12-sheet-metal/004-four-flanges-72-leaning-out",
            e(1, 23_902.891_082).bbox([-6.180339887498949, -6.180339887498949, 0.0], [106.18033988749895, 66.18033988749895, 19.639164314652966]),
            || one(tray(72.0, Relief::Notch)?.body()),
        ),
        (
            "12-sheet-metal/005-four-flanges-108-leaning-in",
            e(1, 20_295.276_640).bbox([1.1291457614135192, 1.1291457614135192, 0.0], [98.87085423858647, 58.87085423858648, 19.021130325903073]),
            || one(tray(108.0, Relief::Notch)?.body()),
        ),
        ("12-sheet-metal/006-corner-relief-round", e(1, 22_125.992_622_54).bbox([0.0; 3], [100.0, 60.0, 20.0]), || {
            one(tray(90.0, Relief::Round(4.0))?.body())
        }),
        ("12-sheet-metal/007-corner-relief-rectangular", e(1, 22_119.125_363_769).bbox([0.0; 3], [100.0, 60.0, 20.0]), || {
            one(tray(90.0, Relief::Rectangular(4.0))?.body())
        }),
        ("12-sheet-metal/008-corner-relief-tear", e(1, 22_267.903_304_036).bbox([0.0; 3], [100.0, 60.0, 20.0]), || {
            one(tray(90.0, Relief::Tear)?.body())
        }),
        ("12-sheet-metal/009-hem-on-the-back-edge", e(1, 17_684.955_592_154).bbox([0.0, 0.0, -4.0], [100.0, 63.0, 20.0]), || {
            one(bent_up()?.hem(Vec3::new(50.0, 60.0, 2.0), 8.0, 1.0)?.body())
        }),
        ("12-sheet-metal/010-fold-90", e(1, 12000.0).faces(10).bbox([0.0; 3], [71.429_203_673_205_11, 60.0, 31.429_203_673_205_1]), || {
            one(folded_plate()?.body())
        }),
        ("12-sheet-metal/011-fold-unfolded", e(1, 12000.0).bbox([0.0; 3], [100.0, 60.0, 2.0]), || one(folded_plate()?.unfold().body())),
        ("12-sheet-metal/012-fold-refolded", e(1, 12000.0).faces(10).bbox([0.0; 3], [71.429_203_673_205_11, 60.0, 31.429_203_673_205_1]), || {
            one(folded_plate()?.unfold().refold().body())
        }),
        ("12-sheet-metal/013-flat-pattern", e(1, 22_251.656_328_684), flat_tray),
        ("12-sheet-metal/014-bracket", e(1, 18_699.557_428_756).bbox([0.0, -8.0, 0.0], [100.0, 60.0, 30.0]), || {
            let bent = plate()?.flange(&[FRONT], 30.0, 0.5 * PI, Relief::Notch)?;
            let lip = bent.flange(&[Vec3::new(50.0, 0.0, 30.0)], 10.0, 0.5 * PI, Relief::Notch)?;
            one(lip.hole(Vec3::new(50.0, 35.0, 2.0), 10.0)?.body())
        }),
    ]
}

/// The 100 × 60 plate of tier 12, 2 mm thick, to be bent with a 1 mm radius about its middle layer.
fn plate() -> Result<Sheet, BrepError> {
    let rule = Rule { thickness: 2.0, bend_radius: 1.0, k_factor: 0.5, gap: 0.5 };
    Sheet::base(rule, &Profile::new(Profile2::rectangle(0.0, 0.0, 100.0, 60.0)?), &Frame::WORLD, &tol())
}

const FRONT: Vec3 = Vec3::new(50.0, 0.0, 2.0);

fn bent_up() -> Result<Sheet, BrepError> {
    plate()?.flange(&[FRONT], 20.0, 0.5 * PI, Relief::Notch)
}

/// The plate with 20 mm flanges on all four edges.
fn tray(degrees: f64, relief: Relief) -> Result<Sheet, BrepError> {
    let edges = [FRONT, Vec3::new(100.0, 30.0, 2.0), Vec3::new(50.0, 60.0, 2.0), Vec3::new(0.0, 30.0, 2.0)];
    plate()?.flange(&edges, 20.0, degrees.to_radians(), relief)
}

fn folded_plate() -> Result<Sheet, BrepError> {
    plate()?.fold(Vec3::new(70.0, 0.0, 2.0), Vec3::new(70.0, 60.0, 2.0), 0.5 * PI)
}

/// The tray, if its flat pattern is what the case says.
fn flat_tray() -> Bodies {
    let sheet = tray(90.0, Relief::Notch)?;
    let flat = sheet.flat_pattern()?;
    let near = |a: f64, b: f64| (a - b).abs() <= 1.0e-6 * b;
    let wrong = |what: String| Err(BrepError::Topology(format!("the flat pattern has {what}")));
    let size = flat.max - flat.min;
    if !near(size.x, 134.283_185_307_179_6) || !near(size.y, 94.283_185_307_179_6) || !near(flat.area, 11_125.828_164_341_892) {
        return wrong(format!("size {size:?} and area {}", flat.area));
    }
    let (a, b) = (1.429_203_673_205_103, 98.570_796_326_794_89);
    let want = [((3.0, a), (97.0, a)), ((b, 3.0), (b, 57.0)), ((3.0, 60.0 - a), (97.0, 60.0 - a)), ((a, 3.0), (a, 57.0))];
    let found = |((x0, y0), (x1, y1)): ((f64, f64), (f64, f64))| {
        let (p, q) = (Vec2::new(x0, y0), Vec2::new(x1, y1));
        flat.bend_lines.iter().any(|&[s, e]| s.distance(p) + e.distance(q) < 1.0e-6 || s.distance(q) + e.distance(p) < 1.0e-6)
    };
    if flat.bend_lines.len() != 4 || !want.into_iter().all(found) {
        return wrong(format!("bend lines {:?}", flat.bend_lines));
    }
    one(sheet.body())
}

/// A profile on the XY plane swept along the Bézier curve of tier 04.
fn along_the_bezier(profile: Profile2) -> Bodies {
    let points = [(0.0, 0.0), (0.0, 20.0), (20.0, 20.0), (20.0, 40.0)].map(|(x, z)| Vec3::new(x, 0.0, z));
    one(build::sweep(&Profile::new(profile), &Frame::WORLD, &NurbsCurve::bezier(points.to_vec())?, &tol()))
}

/// Why a case fails, or nothing when it passes.
fn grade(bodies: &[Brep], want: &Expect) -> Result<(), String> {
    let (mut solids, mut shells, mut faces, mut edges, mut vertices) = (0, 0, 0, 0, 0);
    let (mut volume, mut area, mut moment) = (0.0, 0.0, Vec3::ZERO);
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for body in bodies {
        let report = body.validate(&tol());
        if !report.is_valid() {
            return Err(format!("invalid: {report:?}"));
        }
        solids += body.solid_count();
        shells += body.shell_count();
        faces += body.face_ids().count();
        edges += body.edge_ids().count();
        vertices += body.vertex_ids().count();
        for solid in body.solid_ids() {
            let p = mass::solid_properties(body, solid).map_err(|x| x.to_string())?;
            volume += p.volume;
            area += p.area;
            moment += p.centroid * p.volume;
        }
        let mesh = tessellate::tessellate(body, 0.01).map_err(|x| x.to_string())?;
        if !mesh.check().is_watertight() {
            return Err("the mesh is not watertight".into());
        }
        for p in &mesh.vertices {
            for (axis, value) in [p.x, p.y, p.z].into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
    }
    let rel = want.rel;
    let near = |got: f64, want: f64| (got - want).abs() <= rel * want.abs();
    if solids != want.bodies {
        return Err(format!("{solids} bodies, want {}", want.bodies));
    }
    if let Some(v) = want.volume
        && !near(volume, v)
    {
        return Err(format!("volume {volume}, want {v}"));
    }
    if let Some(a) = want.area
        && !near(area, a)
    {
        return Err(format!("area {area}, want {a}"));
    }
    for (got, want, what) in
        [(shells, want.shells, "shells"), (faces, want.faces, "faces"), (edges, want.edges, "edges"), (vertices, want.vertices, "vertices")]
    {
        if let Some(w) = want
            && got != w
        {
            return Err(format!("{got} {what}, want {w}"));
        }
    }
    if let Some((lo, hi)) = want.bbox {
        let diagonal = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt();
        if (0..3).any(|i| (min[i] - lo[i]).abs() > 1.0e-3 * diagonal || (max[i] - hi[i]).abs() > 1.0e-3 * diagonal) {
            return Err(format!("bounding box {min:?} to {max:?}"));
        }
        if let Some(c) = want.centroid
            && (moment / volume).distance(Vec3::from_array(c)) > rel * diagonal
        {
            return Err(format!("centre of mass {:?}, want {c:?}", moment / volume));
        }
    }
    Ok(())
}

#[test]
fn ladder_tiers() {
    let mut passed = Vec::new();
    let cases = cases();
    for (id, want, build) in &cases {
        let start = std::time::Instant::now();
        let verdict = match (build(), want.refused) {
            (Err(why), Some(reason)) if !matches!(&why, BrepError::Invalid(w) if w.starts_with(EARLIER)) => {
                let why = why.to_string();
                if why.contains(reason) { Ok(()) } else { Err(format!("refused for another reason: {why}")) }
            }
            (Err(why), _) => Err(why.to_string()),
            (Ok(_), Some(_)) => Err("not refused".into()),
            (Ok(bodies), None) => grade(&bodies, want),
        };
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        match verdict {
            Ok(()) => {
                println!("pass {id} ({ms:.1} ms)");
                passed.push(*id);
            }
            Err(why) => println!("FAIL {id} ({ms:.1} ms): {why}"),
        }
    }
    println!("{} of {} cases pass", passed.len(), cases.len());
    let lost: Vec<&&str> = PASSING.iter().filter(|p| !passed.contains(p)).collect();
    let new: Vec<&&str> = passed.iter().filter(|p| !PASSING.contains(p)).collect();
    assert!(lost.is_empty(), "these cases passed before and no longer do: {lost:?}");
    assert!(new.is_empty(), "these cases pass now; add them to PASSING: {new:?}");
}
