# nodalia-brep

Nodalia's own boundary-representation (B-rep) kernel, written from scratch in pure Rust. It is the
first milestone of a long project: replacing the vendored third-party kernel behind `crates/kernel`
(`solidcore`) with a kernel that Nodalia owns end to end.

**Status: experimental. Nothing in Torno uses it.** It is a standalone crate (`cargo xtask layers`
lists it as such), with no dependencies (std only), no `unsafe` code and no panics on input. The
plan for how Torno could one day switch is in [`docs/brep-roadmap.md`](../../docs/brep-roadmap.md);
it starts with parity gates that are not met.

## Clean room

The crate was written from textbooks and papers: Shewchuk's adaptive-precision predicates
(1997), Piegl and Tiller's NURBS book, Sloan's constrained-triangulation flips, Bowyer–Watson
insertion, Green's theorem. The sources of solidcore, NVIDIA's SMLib and truck were not read and
nothing was copied from them (`AGENTS.md`, "Independent"). Nothing here depends on solidcore or
truck.

## What exists

| Module | What it does |
|---|---|
| `tol` | The tolerance model: linear `1e-6 mm`, angular `1e-9 rad`, what each means, the coordinate range |
| `math` | `Vec3`, `Vec2`, `Mat3`, `Frame`, `Transform`; units mm and radians, Z up |
| `robust` | Exact `orient2d`, `orient3d`, `incircle` (floating-point filter, then expansion arithmetic) |
| `quad` | Gauss–Legendre quadrature with nodes computed at run time |
| `bernstein` | Polynomials in Bernstein form and all of their zeros in `[0, 1]` |
| `nurbs` | NURBS curves and surfaces: Cox–de Boor evaluation, derivatives, knot insertion, validated on construction; Bézier curves, exact arcs, splines through points (natural and closed), reversal and parts; the nearest of all points; exact area under planar curves; proofs that planar curves keep apart; extruded, ruled and revolved surfaces and their parameter curves |
| `nurbs::patch` | What faces on a NURBS surface need: second derivatives, which ways it closes, sides that are one point, the nearest point by Newton's method from the best places of a grid |
| `curve` | Line, circle, ellipse, the space curve of `quartic`, NURBS curve: points, derivatives, closest point, sampling |
| `quartic` | The curve of degree four in which two cylinders, or a cylinder and a sphere, meet: a smooth closed-form parametrisation with all its derivatives |
| `surface` | Plane, cylinder, cone, sphere, torus (also one that reaches its axis), NURBS surface: points, partials, normals, inverse parametrisation, closest point |
| `swept` | A planar spline extruded square to its plane or revolved about an axis in it |
| `ruled` | The surface of the lines between two curves, its nearest point of all, and a proof that no section between two outlines meets itself |
| `intersect` | Closed-form intersection of analytic surface pairs (plane, sphere, cylinder, cone; crossing cylinders and balls beside an axis included): whole curves, tangent contacts, coincidence, emptiness |
| `topology` | An arena B-rep (vertex, edge, coedge, loop, face, shell, solid) with typed ids, checked on every use |
| `topology::edit` | Cutting an edge at a parameter, cutting a face along a chord between two of its vertices, and the exact inverses (see below) |
| `uv` | Face loops unwrapped into the parameter plane, with loops round or through a pole, area and exact point-in-polygon |
| `check` | `Brep::validate`: an exhaustive validity checker (see below) |
| `profile` | Planar profiles of lines, arcs and splines with holes, resolved into oriented pieces; that splines cross neither themselves nor their neighbours is proved, not sampled |
| `build` | Constructors: box, cylinder, cone, sphere, torus, extrude (with holes), extrude with a draft angle, revolve by any angle up to a whole turn, loft between two sections or through three coaxial circles, sweep along a planar spline |
| `mass` | Volume, surface area, centroid and moments of inertia by Green's theorem, with Gauss–Legendre quadrature; faces on NURBS surfaces with a rule that is refined until it agrees with itself |
| `cdt` | Constrained Delaunay triangulation with exact predicates |
| `mesh` | Triangle meshes: area, volume, centroid, watertightness check |
| `tessellate` | Watertight meshes of a solid, with a chord tolerance |
| `crossing` (internal) | Where a planar spline meets a plane, cylinder, cone or sphere: every meeting, from the zeros of polynomials |
| `boolean` | Union, intersection and difference of solids with planar, cylindrical, conical and spherical faces and faces of extruded splines; coincident, tangent and touching features included (see below) |
| `moved` | A solid moved, turned or mirrored: every entity keeps its id and every edge its parameters |
| `fillet` | Rolling-ball rounds of straight edges between planes and of circles and arcs between planes, cylinders and cones, along chains of tangent edges, with mitres and balls in corners; a radius that changes evenly along one straight edge |
| `chamfer` | Chamfers of straight edges between planes and of circles between planes, cylinders and cones, with mitres where chosen edges meet |
| `thread` | Helical grooves with straight flanks cut into a cylinder of a shaft or a hole: right, left and crossing hands, several starts, tapers, chamfered ends, runouts, to a length or to a shoulder; `thread::standard` has the profiles of ISO metric, trapezoidal, ACME, two buttress and the pipe threads |
| `helix` | The spiral (a helix whose radius may grow) and the helicoid, the edges and flanks of threads |
| `copier` (internal) | A copy of a solid with some of its faces replaced |
| `offset` | Faces of a solid moved along their normals (planes, cylinders, cones, spheres, tori), the faces around them stretched or cut to meet them; rounds that shrink to nothing leave a sharp edge |
| `shell` | A solid made hollow with a wall of one thickness, inside or outside it, open at chosen faces or closed |
| `clash` (internal) | Whether two faces that share no edge meet: edges against faces, whole curves of intersection, and meshes where there is no closed form |
| `pattern` | Rectangular and circular patterns and mirrored features: copies of a body, or a tool applied in each place |
| `sheet` | Sheet metal kept as it lies flat: flanges with closed corners and four reliefs, hems, folds, holes, unfolding and the flat pattern |
| `trim`, `imprint` | A curve trimmed to a face; a curve imprinted on a face |

### The validity checker

`Brep::validate(&Tolerance)` returns every finding, not the first. It checks, per shell: that
every edge is used by exactly two coedges of opposite orientation; that loops close and chain
vertex to vertex; that every edge lies on both of its faces' surfaces (sampled, within the linear
tolerance); that vertices lie on their edges and faces; that outer loops and holes have the right
orientation and holes lie inside their outer loop (exact point-in-polygon); that the faces at a
vertex form one fan (two solids joined at a point need a vertex each); that the Euler–Poincaré
formula `V − E + F − R = 2 − 2g` holds with an integral genus; that the enclosed volume is
positive; and that ids, ownership and finite numbers are sound. Each defect class has a test that
builds a solid, damages it in exactly that way, and expects exactly that finding. Two vertices at
one point are an error unless every edge at both is properly shared by two faces: then the boundary
only touches itself or another solid there, which is a note and not an error.

The boundary of a face is checked as a polygon in the parameter plane. Two curves can run closer to each other
than the chord the polygons are drawn with (a crescent `1e-4 mm` wide, circles that touch from inside), and then coarse
polygons cross although the curves do not. So the edges of such a face are halved where the polygons
cross, until they part; curves that really cross still do at every fineness and are an error.

### Booleans

`boolean::boolean(a, b, op, tol)` works on whole surfaces instead of cutting face against face. All
vertices and crossings go into one pool of points; the closed-form curves in which the surfaces meet, and the edges, are
cut at those points into arcs; each surface that holds a face is divided into cells by the arcs in it, and for each
cell the kernel asks whether the material of `a` and of `b` is just above and just below. The operation applied to
those four answers says whether the cell is boundary of the result. So coincident faces, overlapping edges, tangent
faces and contacts at an edge or a vertex need no special rules, and pieces of one surface come out merged. Where
arcs leave a point, or faces leave an arc, in one direction, their curvature orders them. Around an edge
where more than two faces meet, faces are paired across the material between them, so shells are always
manifold: pieces that only touch are separate solids, and a solid that touches itself has coincident but distinct
edges and vertices there. Faces that go all the way round an axis get a seam. Results can have several
solids, cavities and faces with holes, and so can the operands. Planar solids take the same path as curved ones.

What it takes, by the pair of surfaces that meet:

| | plane | cylinder | cone | sphere |
|---|---|---|---|---|
| **plane** | yes | yes, any angle | circles, ellipses and lines through the tip; parabolas and hyperbolas refused | yes |
| **cylinder** | | yes, any angle (1) | one axis; others refused | yes, anywhere (1) |
| **cone** | | | refused unless it is the same cone | centre on the axis; others refused |
| **sphere** | | | | yes |
| **extruded spline** (2) | yes, any angle | along the extrusion; others refused | refused | refused |

(1) Except where they touch from inside at one point and cross elsewhere, because the common curve then crosses itself, and
cylinders with axes between `1e-9` and `1e-4 rad` apart. The first are taken when the faces have a corner at that point, or do not reach
it, as where one round runs into another.

(2) Refused too: a plane at next to no angle to the extrusion, and a spline that follows the other surface for a while. Two faces on
one spline, made either way round, are one surface; two different splines are taken only where they are proved to keep apart.

Two surfaces are only intersected when faces on them come near each other: when their boxes do and, for a cone, when
their distances from its axis overlap. So a hole drilled down inside a drafted boss works, and one that cuts its side is refused. A torus face that does not go
all the way round the tube, which is what a round of a circle is, meets planes across and through its axis and round surfaces about it; anything else
near it, whole tubes, and faces made of revolved splines or twisted lines are refused.

A thread is put aside while the rest of a boolean is worked out, with a cone between the same circles in its place, and put back after it. That is
exact as long as the other operand is out of the box around the thread, and with it around every face that its groove cuts (the end of the part and the plane of a shoulder
among them); anything nearer is refused.

## What is verified, and how

Every number below comes from a test in this crate that was run (`cargo test -p nodalia-brep`:
320 tests: 114 unit tests, 5 in `tests/free.rs`, 7 in `tests/sheet.rs`, 4 in `tests/sweep.rs`, 11 in `tests/thread.rs`, 15 in `tests/fillet.rs`, 7 in `tests/nurbs.rs`, 12 in `tests/spline.rs`, 6 in `tests/chamfer.rs`, 8 in `tests/check.rs`, 11 in `tests/edit.rs`, 31 in `tests/boolean.rs`, 1 in `tests/ladder.rs`, 6 in `tests/imprint.rs`, 13 in `tests/intersect.rs`, 7 in `tests/pattern.rs`, 13 in `tests/primitives.rs`, 9 in `tests/revolve.rs`, 10 in `tests/shell.rs`, 11 in `tests/taper.rs`, 6 in `tests/tessellate.rs`, 13 in `tests/trim.rs`,
all passing at the last run). "Verified" means: agrees with the stated reference within the stated
tolerance on the cases tested. It does not mean proved.

| Claim | Reference | Tolerance / result |
|---|---|---|
| `orient2d`, `orient3d`, `incircle` return the exact sign | an `i128` integer evaluation on random, near-degenerate, coplanar and cocircular integer input scaled by powers of two; the tests also count that plain floating point gets some of those cases wrong | zero disagreements on the cases tested |
| Predicate input domain | finite, `|x| ≤ 1e30`; nonzero `|x| < 1e-30` is flushed to zero; anything else is an error | tested |
| Expansion arithmetic is exact | sum and scale against `i128` | exact |
| Quadrature | polynomials up to degree `2n − 1` | rounding |
| Curve and surface evaluation | closed forms; first derivatives against finite differences; analytic normals against `Sᵤ × Sᵥ` | derivatives `1e-6` relative (second derivatives `1e-3`, finite-difference limited); normals `1e-9`; inverse parametrisation `1e-10` |
| Closest point | brute-force sampling and closed forms | per test |
| Primitive volume, area, centroid (box, cylinder, cone, frustum, sphere, torus, extrudes, revolves, placed frames) | closed-form values (`πr²h`, `4πr²`, `2π²Rr²`, ...) | relative error about `1e-12` |
| Faces that pass a pole | spheres of four radii (0.01 to 250 mm) in three frames, one 4,800 mm from the origin; the wedge of a ball between two meridians at seven angles in two frames (`(2/3)·angle·r³`), all `validate`-clean with watertight meshes | wedge volume and area `1e-11` relative; sphere volume `1e-12`, area `1e-9` (rounding of the far, small ones) |
| Revolves by any angle (`tests/revolve.rs`) | Pappus's theorems with the profile integrated by Simpson's rule in the test: 23 profiles (off the axis, along it, touching it at a corner, with holes, arcs whose circle passes, touches or misses the axis, cavities) by 12 angles from 0.01 to 2π in three frames, one 811 mm from the origin; 828 solids, all `validate`-clean with watertight meshes, none refused | volume `1e-10`, area `1e-9` relative, centroid `1e-9 mm`, each plus `1e-12` of distance from the origin × area |
| Partial revolves as operands of booleans | point membership along a grid of lines, and the three operations against each other: tubes, rods, frustums, cones and balls turned by 1 to 5.9 radians against boxes and cylinders placed across, flush, coaxial and tangent, 219 pairs, none refused; a wedge joined to the rest of the turn against the whole | common volume within about `1e-2` of the smaller operand against the grid, the operations agree within `1e-8`; wedge and rest `1e-12` |
| Extrusions with a draft angle (`tests/taper.rs`) | the area of an offset outline is a square function of the offset, integrated exactly in the test: 11 outlines (circles, polygons, rounded and filleted ones, slots, with and without holes) at tapers from −16° to 70° in three frames, 174 solids; 1,500 random polygons, each built with the right volume and area and a top outline that does not cross itself, or refused | volume `1e-10`, area `1e-9` relative (random polygons `1e-8`) |
| Drafted solids as operands of booleans | point membership as above: blocks, rounded blocks and rods at ±0.5°, ±5° and ±20° against boxes, cylinders and a drafted hole, 137 pairs, none refused; a plate with a drafted rounded pocket and a drafted boss in closed form; 240 random upright and tilted solids in and around a drafted rod, 91 answered and 149 refused as unsupported, none wrong | as above; the plate `1e-11` |
| Euler characteristic and genus of every constructor | by hand (sphere V=2 E=1 F=1; torus V=1 E=2 F=1, genus 1) | exact |
| NURBS curves and surfaces (`tests/nurbs.rs`) | Bézier polynomials written out; arcs against their circle, length and sector; splines through random points: value, slope and curvature on both sides of every point; extruded, ruled and revolved circles and arcs against the cylinder, cone, sphere and torus | `1e-11` mm and better |
| Nearest point of a curve | the circle's closed form; 20,000 samples of random splines and Bézier curves of degree seven never nearer | `1e-11 mm` |
| Extruded and revolved splines (`tests/spline.rs`) | the outline's area and first moments summed over its points in the test and extrapolated: random closed splines, with a spline and a round hole in some, wavy bars and vases, 60 solids in three frames, turned by 1, 4 and 2π radians; all `validate`-clean with watertight meshes within the chord | volume, area (extrusions) `1e-9` relative, centroid `1e-7 mm` |
| Lofts | the area of a section is a square function of its height: 33 lofts between polygons, circles and arches, turned against each other or not, all `validate`-clean with watertight meshes | volume `1e-6` relative (the test's own sum is no better) |
| Nearest point on extruded, revolved and ruled surfaces | a grid of 300 by 60 points never nearer | `1e-9 mm` |
| Faces on NURBS surfaces (`tests/free.rs`) | cylinders, balls, rings and cones as revolved splines against their formulas, the principal moments included; trimmed results of booleans with every face made a spline surface against the analytic solid; a box under a random bicubic surface against the sum over its control points; edges off their surface and a wall turned round are found | volume `1e-10`, area and moments `1e-9`, trimmed ones `1e-8`, the box `1e-11` relative |
| Sweeps (`tests/sweep.rs`) | Pappus's theorem round arcs, and along any planar path `A (L - a θ)` with the area's middle `a` to the side: a round, a square, a plate with a hole and a spline; a straight path against the extrusion | volume and area `1e-8` relative (the faces are made within `5e-8 mm`; at most `2.6e-9` seen) |
| Sheet metal (`tests/sheet.rs`) | with the neutral line in the middle a bend keeps its volume, so a folded part has its flat area times the thickness: trays with four reliefs, four angles, up and down, folds straight and slanted across a plate with holes, a channel with lips and a hem | volume `1e-9` relative |
| Validity checker | every constructor passes; each of the defect tests fails with its own finding | as tested |
| Trimming curves to faces (`trim_to_face`) | closed forms: a line across a box face, a diagonal through two corners (vertices reported), circle arcs crossing four sides (span `pi/2 - 2 acos(d/rho)` each), the ellipse section of a tilted plane on a cylinder (two pieces, ends at the rims, across the seam), a line through a plate with a hole (two pieces of length 4); 300 seeded random lines against a Liang-Barsky clip; the result feeds `split_edge` and `split_face` and the cut solid stays valid with the same volume and area | span within `1e-6`, crossings on their edges within `1e-6 mm` |
| Booleans of planar solids | seeded random integer boxes, chained (each result is the next operand), in four placements (two of them turned, two far from the origin or scaled), five operations each: volume, area, number of solids and shells, and (where the boundary does not touch itself) faces and vertices against unit-cell counting, 7,129 results; dense random cell clusters with many contacts, 714 results; right-angled wedges with diagonal faces, 2,075 results; boxes turned at random against clipping by half-spaces, 974 results; plus closed-form cases for flush, touching, hollow and pierced solids. Every result is `validate`-clean with a watertight mesh; none of these was refused (an empty result is an error and is counted apart) | volume and area within `1e-7` relative against cells, volume within `1e-9` relative against clipping |
| Booleans near the tolerance | the random boxes shifted off the grid by `1e-12` to `1e-3 mm`, 450 operations per offset | no wrong or invalid result; 3 of 450 refused at `2e-6`, none at the other offsets |
| Booleans with curved faces | seeded random pairs in random placements, all three operations, against closed-form chords integrated over a 400 by 400 grid of parallel lines: parallel cylinders and boxes (407 results), cylinders at any angle to a box (448), balls with balls, boxes and coaxial cylinders (425), cones with slabs, boxes with an edge on the axis, coaxial balls and cylinders (432). Every result `validate`-clean with a watertight mesh | volume within six times the change from a 200 by 200 grid, plus `2e-5` of the smaller operand; the three operations agree on the common volume within `2e-5` of the operands. None refused, except planes that cut a cone in a hyperbola |
| The same, touching or nearly | the same kinds, moved to contact and `0`, `1e-7`, `1e-6`, `1e-5`, `1e-4` or `1e-3 mm` off it, 1,919 results | as above, none wrong; 29 operations refused, all of them on pairs with an offset from `1e-7` to `1e-5 mm` |
| Booleans with closed forms | two balls, two parallel cylinders, a ball with a coaxial cylinder, a cone with a coaxial cylinder, 720 results in random placements | volume within `1e-9` relative asserted, at most `4.1e-12` measured |
| Cylinders across each other, and balls beside the axis of a cylinder | the same kind of random pairs: through, beside and into each other at any angle (587 results), balls (577), and moved to contact and `0` to `1e-3 mm` off it (920); besides, 480 results against the integral of the area of plane slices | as above, none wrong or refused, but for 132 operations on pairs that touch from inside at one point (within `2e-6 mm`); against the integral `1e-9` relative asserted, at most `7e-12` measured |
| Curved results as operands | the union of two parallel prisms with a third box, in line with the first or turned at random, over 150 results | volume by inclusion and exclusion over the grid; none refused |
| Booleans with extruded splines (`tests/spline.rs`) | seeded random prisms with closed splines, wavy tops and spline holes, all three operations, against their outlines as fine polygons clipped in the test: boxes along them (96 operations), cylinders along them (96), planes at any slant (72), prisms that share a spline made either way round, chains of 18 cuts; none refused. Tools moved to contact and up to `1e-3 mm` off it: 8 of 468 operations end in an error, none is wrong. Every result `validate`-clean with a watertight mesh | volume `1e-6` relative (the polygons are no better) |
| Imprint of a curve on a face | a plane through a box cuts four faces with four shared new vertices (none duplicated); a tilted plane through a cylinder cuts the side (two chords) and both caps; 39 seeded random planes through a box; refusals (a hole, a closed curve) leave the arena equal to the snapshot. Every accepted result is valid, has the same volume, area and centroid, and a watertight mesh | validity clean; volume and area within `1e-10` relative, centroid within `1e-9 mm` |
| Cutting edges and faces (`split_edge`, `split_face`, `unsplit_edge`, `unsplit_face`) | `Brep::validate`, exact mass properties and watertight tessellation before and after, exact equality of the arena after split then unsplit of an edge (every edge of a box and of a cylinder; 24 random splits unwound in reverse on three solids, six seeds each), mass equality after cutting and merging faces; a mutation check (the inside-the-face test disabled makes the concave-face test fail) | validity clean; volume and area within `1e-10` relative, centroid within `1e-9 mm`; a sweep of every chord between every two vertices of three solids, on every face (accepted ones valid and mass-preserving, refused ones leave the B-rep identical) |
| Moved and mirrored solids (`tests/pattern.rs`) | twelve solids, with every kind of surface that solids are built with and every kind of curve but a free one, in three frames, each turned, mirrored and both ways after each other: `validate`-clean with watertight meshes, volume, area and centroid of the original, edges at equal parameters and outward normals the images of its own; eight of them, mirrored, as operands of a union and an intersection against the originals | volume and area `1e-10` relative, centroid `1e-8 mm`, edges `1e-9 mm`; booleans `1e-9` relative |
| Patterns | places against closed forms; a tool that overlaps, touches or misses its next copy, cut and joined five times along a bar | volume `1e-8 mm³`, faces exact |
| Chamfers (`tests/chamfer.rs`) | the area of an offset outline is a square function of the offset: five outlines, three with inner corners, chamfered all round as a prism (two frames, three kinds of size) and as a pocket at its mouth, its floor and both; one edge of 60 random tetrahedra with two random distances against determinants; rims, mouths and roots on cylinders by Pappus. All `validate`-clean with watertight meshes. Sizes that use up a face, run into a hole, overlap, cut through the part or are no numbers are errors | volume `1e-9` relative, face counts exact |
| Rounds (`tests/fillet.rs`) | the area of an offset outline integrated over the depth of the round: four outlines, two with inner corners, rounded all round as a prism, along their upright edges at any angle, and as a pocket at its mouth and floor; prisms and 60 random tetrahedra with every edge rounded by Steiner's formula (tetrahedra with a corner that leans over too far are refused), and an inner corner; one edge of 80 random tetrahedra, whose rounds end at slanted planes; rims of cylinders and cones, and the foot, top, mouth and floor of bosses and holes by Pappus; chains round a box with rounded corners; two rounds one after the other; a changing radius against the section of its cone by quadrature; rounded rims cut by planes and a bore. All `validate`-clean with watertight meshes. Sizes that do not fit, that overlap or are no numbers are errors | volume `1e-9` relative (tetrahedra `1e-8`, changing radius `1e-6` of what is removed), face counts exact |
| Threads (`tests/thread.rs`) | averaged over a turn every half-plane through the axis holds the same section, so what a groove takes is an integral of its width over the radius: rods of either hand and up to three starts, a nut, shoulders at either end and at both, a length from either end; a taper thread against its cone; chamfered ends against each other; threaded parts moved and mirrored, and as operands of all three operations, one with a thread on either side of its head and two bolts back to back. Refused: a cross hole, a bore or a slot in the way, tools near the thread, and 20 threads whose numbers make none | volume `1e-8` relative (taper `1e-4`: its ends are square to the axis, which the formula leaves out) |
| Offset faces and shells (`tests/shell.rs`) | closed forms: prisms with a hole, prisms of splines with their caps moved, solids of revolution, rounds that shrink, go, or grow until their torus reaches its axis (Pappus), random tetrahedra moved in and out about their inscribed ball. Random plates with a hole: a wall is built where the room left says it fits and refused where it does not. Refused with an error: walls in which only faces without a common edge would meet (a blind hole over the bottom, two pockets, a ball under the top, two rounded pins), nothing left, a void that would end up outside, and hostile arguments | volume `1e-9` relative where there is a closed form (tetrahedra `1e-8`) |
| Surface/surface intersection (analytic pairs) | every returned curve sampled and projected on both surfaces with `Surface::closest_point`; radii and semi-axes against closed forms (cylinder cut at 45° has semi-axes `r√2` and `r`); a seeded random sweep of 600 placements | every sample within `1e-9`; classification (empty, point, tangent, coincident) checked at the exact thresholds |
| Tessellation is watertight | `Mesh::check`: every directed edge has its opposite, none repeats | every tested solid: box, plate with round and square holes, cylinder, cone, inverted cone, frustum, sphere, torus |
| Tessellation volume and area | the exact values above | within `1.5 · chord / radius` relative (`3.0` for sphere and torus); measured about `4e-3` at chord `1e-2` on a sphere of radius 1 |
| Tessellation deviation from the surface | triangle centroids and edge midpoints projected with `Surface::closest_point` | at most `0.83–0.99` of the requested chord on the tested solids, **at sampled points only** |

## Scoreboard: Torno's kernel ladder

`tests/ladder.rs` builds tiers 01 to 12 of [the kernel ladder](../../docs/kernel-ladder.md) with this
crate alone and grades them as the ladder does. The current kernel passes all 170; this crate passes 160:

- 01-primitives: all six (box, cylinder, cone, frustum, sphere, torus).
- 02-booleans: all 25, among them tangent cylinders and gaps and overlaps of `1e-6 mm`.
- 03-analytic-profiles: all 10.
- 04-spline-profiles: 10 of 12 (Bézier and periodic splines extruded and revolved, a window with a Bézier side cut from a plate, lofts
  between squares and circles, sweeps along a Bézier curve). Missing: 011 and 012, booleans of ruled faces.
- 05-holes-and-taps: all 17, among them equal holes that cross, holes that cross 2 mm apart and a hole into a
  round bar.
- 06-threads: all 30, two of them refusals that the ladder asks for: metric, trapezoidal, ACME, buttress and pipe threads on shafts and in holes, to shoulders and rounds,
  left-handed, crossing, with several starts, chamfers, a taper and a runout.
- 07-fillets: 16 of 21, three of them refusals that the ladder asks for. Missing: 012, a changing radius that runs on into another
  round; 013, a corner set back; 015 and 019, corners with continuous curvature; 021, a round that tapers off where two others become
  tangent.
- 08-chamfers: all 8.
- 09-shells-and-offsets: 14 of 15. Missing: 011, the shell of a part with a Bézier side, which needs the offset of a spline.
- 10-patterns-and-mirrors: 7 of 8. Missing: 008, vents in the shell of 09-011.
- 11-cumulative-parts: 3 of 4 (a bracket, a flange, and the flange with a thread and then more holes). Missing: 004, a thread on the part of 10-008.
- 12-sheet-metal: all 14.

170 cases are few: they say that these cases work and not that booleans are finished.

The test's list of passing cases only grows.

## What does not exist, or is limited

- **Booleans only for some pairs of surfaces.** The table above says which. A cone off the axis of a cylinder or a
  ball, a torus face (the round of a circle) near anything that is not about its axis or a plane through it, and faces made of revolved splines or twisted lines are refused as unsupported,
  and an extruded spline that a ball, a cone, a cross hole or another spline comes near. An empty result is an error, because a `Brep` without a solid is not valid.
  Contacts, steps, gaps and slivers of about the linear tolerance (`1e-7` to `1e-5 mm`) may be snapped together
  or refused; in the fuzzing behind these tests about one pair in seven that was `1e-6 mm` off tangency was refused.
  The solids inside one operand must not overlap; that is not checked. There is no healing, and faces of the
  result do not say which operand they came from.
- **The cost of a boolean grows with the whole part,** not with what it changes: the part is read, put together again and
  checked every time (see [Performance](#performance)).
- Edges and faces can be cut and the cuts undone (`topology::edit`), only along a chord between two
  vertices that each occur once on its outer loop, and only a chord whose interior is checked at
  sampled points (on the surface, inside the face, clear of the boundary), not proved. Surface/surface
  intersection exists for the pairs in `intersect` only: it returns whole curves, not curves
  trimmed to faces. A torus, a NURBS surface, a plane cutting a cone in a parabola or hyperbola, a
  cone off the axis of a sphere or cylinder, and cone/cone are refused as unsupported.
- **Rounds** only of straight edges between planes and of circles and arcs between planes, cylinders and cones about their axis. A round
  ends at a corner of three planes, or goes straight on where its edge runs on into an arc. Refused: a ball that does not fit, the edges
  where other surfaces meet (a hole into a round bar, a plane along a cylinder, ellipses), three rounds with different radii or bends in one
  corner, or in one that leans over so far that the ball never gets level with it, rounds that overlap without meeting, ends at round faces, and a changing radius anywhere but on one straight edge between
  corners. No corners set back or with continuous curvature. Each chain and each corner is one boolean.
- **Offsets and shells** move planes, cylinders, cones, spheres and tori. Refused: faces on splines, revolved splines and
  ruled surfaces that move; edges after the move that have no closed form; anything that changes how the faces are joined, but for rounds
  that shrink to nothing (a wall that closes a hole or uses up an edge is an error, not a simpler cavity); rounds beside which other edges end
  on both sides; parts of several solids or with a void (shells). Openings that touch each other or are not planar are cut by a
  boolean, with its limits. Where the surfaces of two faces far from each other have no closed-form intersection (tori), that they keep apart is
  measured on meshes, and faces that come close are refused. One thickness for the whole wall.
- **Threads** only on a whole cylinder that ends in two circles, solid down to below the root. Refused: a free end with a round on it or with a face that is neither a plane nor a cone
  about the axis (chamfers are fine), anything else in the way, a groove as wide as its pitch, taper threads with chamfered ends or a runout, internal buttress threads,
  and more than 400 turns. Crests and roots are flat, without the rounds that some standards have, and there are no tolerance classes. Every turn has faces of its own,
  cut at one half-plane. A thread cannot be rounded, chamfered, shelled or cut again; a part with one is an operand of booleans only away from it, and not at all
  when the thread runs over both ends of a rod or when its groove cuts the outer face of something that is not round, such as the top of a square nut.
- **No drafts of existing faces.**
- **Sweeps** only along one smooth, open spline in a plane, square to the profile where it starts and turning less tightly than the section is
  wide; no twist, scale or rails. The swept faces are within `5e-8 mm` of the true ones, which are no NURBS surfaces, and
  booleans do not take them. Whether the path comes back to itself is looked at in samples.
- **Sheet metal**: panels of lines and arcs, bends along straight edges that end at straight neighbours. Refused: a bend next to one that is there
  (bend both edges in one step), two bends at an inner corner, folds through holes, round edges or other bends, and a sheet that
  runs into itself. That last one is not checked for a part with torn corners or slanted folds, whose pieces are sewn together
  and not joined by booleans, and those keep flush faces of neighbouring pieces apart.
- **Chamfers** only of straight edges between planes that end where exactly three planar faces meet, and of whole circles between
  planes, cylinders and cones. Refused: arcs (so any edge of a rounded outline), edges that end at a round face or where more than three edges
  meet, two cones (the rim of a cone), a convex and a concave edge that meet, different depths at an inner corner, and a distance that does not leave
  something of both faces. Each edge is one boolean.
- Solids are moved, turned and mirrored but not scaled. A pattern applies its tool once in each place, one boolean after the other,
  so its cost grows with the square of the number of places.
- **No STEP, IGES or native-record I/O.** The kernel cannot read or write a file.
- **Faces on general NURBS surfaces** are measured, checked and tessellated, but booleans, rounds and offsets do not take them. A surface that
  closes both ways is taken as one that does, a side that is one point as a pole; one that touches itself elsewhere is not noticed.
- **Splines in profiles** have to be smooth: one with a corner or a cusp is refused and has to be cut there. One that
  reaches the axis of a revolve, and a draft angle on one, are refused.
- **Lofts** join two sections with as many segments each, or one of them a circle, or three circles about one axis with
  a radius that is a square function of the height. More sections, rails, tangency at the ends, closed splines, and sections that turn
  back seen from their middle or are turned too far against each other are refused.
- Revolves: only profiles on one side of the axis that do not cross or touch themselves (touching the axis is
  fine); parts within the linear tolerance of the axis are taken to it. The two ends of a partial revolve must lie more
  than the tolerance apart, so angles that leave a thinner wedge or slit are refused; an angle that is half
  or a whole turn within the tolerance is taken as exactly that. Toroidal faces that go all the way
  round their tube, those that reach the axis included, cannot be operands of booleans.
- A loop may pass through a pole only at a sample point (in practice at a vertex), and mass
  properties need its edges to reach the pole along a meridian; an edge that crosses a pole between
  its ends is not detected.
- Tapered extrusions: every joint of an arc must be tangent to its neighbour. A half disc, or a straight side that meets an
  arc at an angle, is refused, because its drafted faces meet in a parabola or hyperbola. A taper is also refused when a side,
  a radius or a gap between parts of the profile would vanish before the full height (there is no roof), and below `1e-6 rad`
  when the profile has arcs, unless it moves the sides by less than the tolerance: that is taken as no taper.
  As operands of booleans, drafted round sides are cones, so an upright plane or a cylinder that cuts one
  beside its axis, and two drafted round sides that meet, are refused.
- Hole nesting is checked on polygonal approximations of arcs and splines.
- A face on a sphere or cone whose hole touches the pole is untested.
- Faces on different surfaces are not checked against each other (no self-intersection test), and a
  void inside an outer shell is not verified to lie inside it.
- The tessellation deviation bound is measured, not proved: the grid step is derived from the
  sagitta of a circle of the surface's largest radius, times safety factors found by experiment
  (`GRID_SAFETY`, `TORUS_SHRINK`). Do not rely on it for surfaces outside the tested set.
- Performance is measured by hand with one benchmark; no test or CI job watches it.
- Single-threaded; no incremental or parallel anything.

## Performance

`cargo bench -p nodalia-brep --bench booleans` makes parts with many faces and checks their volumes. Best of three runs, one after
the other on one shared machine (4 cores, one used), before and after the changes named below:

| | before | after |
|---|---|---|
| plate with 16 holes, one boolean each | 290 ms | 65 ms |
| plate with 64 holes, one boolean each | 4589 ms | 900 ms |
| one more hole in the plate with 64 | 141 ms | 27 ms |
| the plate joined to a lid with 64 holes | 324 ms | 68 ms |

- `boolean/index.rs` is a tree of boxes. Faces, points and the arcs on a surface are looked up in it by box, plane, ray or
  nearest distance, where everything used to be held against everything.
- A result of a boolean remembers that it passed the checker, with which tolerance, until it is changed; as an operand it is
  not checked again.
- The inner integral of the mass properties of plane, cylinder and cone faces has two nodes and not eight, which is exact for
  them, and circles and ellipses are integrated over longer arcs.

256 holes, one boolean each, took 16.1 s: 18 times the time of 64, for 4 times the booleans on parts with 4 times the faces. About two
fifths of a boolean is the check of its result.

## Maturity

Scale: not implemented / planned / experimental / partially functional / functional / validated /
production-mature. Nothing goes beyond "experimental" without evidence from real use, and none
exists yet.

| Part | Maturity | Why |
|---|---|---|
| Tolerance model | experimental | documented, but never exercised by a long operation chain |
| Exact predicates | experimental | strong agreement with an exact oracle; no fuzzing against an independent library, no performance data |
| Vectors, frames, transforms | experimental | unit-tested |
| Quadrature | experimental | |
| Curves (line, circle, ellipse, `quartic`) | experimental | |
| Surfaces (plane, cylinder, cone, sphere, torus) | experimental | |
| Extruded, revolved and ruled surfaces | experimental | booleans of extruded ones only, with planes and cylinders along them |
| NURBS curve and surface | experimental | evaluation, construction from arcs, points and other curves, parts, nearest point; degrees are not raised, nothing is approximated; planar curves meet planes, cylinders, cones and spheres, not each other |
| Topology arena | experimental | |
| Validity checker | experimental | defect tests are synthetic; never run on a foreign model |
| Constructors | experimental | closed-form agreement on primitives, and sums over their outlines for splines and lofts |
| Mass properties | experimental | faces on NURBS surfaces included; where the faces of a file do not meet exactly, the result is off by about the gap times the length it runs |
| Constrained Delaunay | experimental | five tests; no stress on adversarial point sets |
| Tessellation | experimental | tested solids only, measured not proved |
| Cutting edges and faces | experimental | validity, mass and round-trip tests on three solids; faces with holes are supported (each hole goes to the side it lies on); closed chords refused; the chord-inside-the-face check is sampled, not proved |
| Trimming a curve to a face (`trim`, `region`) | experimental | sampled (at least 512 points) and refined against the real edges, so crossings are on the edge to the linear tolerance; a piece shorter than the sample spacing or a tangential touch can be missed; a curve along a boundary edge is refused; checked on boxes, a cylinder seam, a plate with a hole and 300 random lines against an analytic clip |
| Imprint (`Brep::imprint_curve`) | experimental | one curve on one face at a time; pieces must join two distinct vertices on the outer loop (closed curves, pieces ending on a hole or inside the face are refused, leaving the B-rep unchanged); checked on a box, a cylinder (side cut twice, caps once) and 39 random planes through a box |
| Booleans (`boolean::boolean`) | experimental | planes, cylinders and spheres, cones where they meet the others in circles and ellipses, and extruded splines with planes and cylinders along them; checked on about 10,900 seeded random planar results and 7,000 curved ones against independent volumes; a wrong *shape* with the right volume that is also valid would not be noticed; never used on a real model |
| Intersection (surface/surface) | experimental | closed form for plane, sphere, cylinder and cone pairs listed in `intersect`; whole curves only; an extruded spline with a plane and with a cylinder along it; torus, NURBS surfaces and other space curves refused |
| Moving, mirroring, patterns | experimental | see the table above; patterns along a curve do not exist |
| Chamfers | experimental | planes, and circles on planes, cylinders and cones; see the table above |
| Rounds (`fillet`) | experimental | constant radius, and one that changes evenly on a straight edge; see the table above; never used on a real model |
| Threads (`thread`) | experimental | see the table above; the volumes and the topology are checked, no thread has been compared with a gauge or a real part |
| Shells, drafts of existing faces, offsets | not implemented | |
| Lofts | experimental | two sections, or three circles about an axis |
| Sweeps along a curve | experimental | planar splines only |
| STEP and file I/O | not implemented | |
| Sheet metal | experimental | see the limits above; never compared with a real part |

## Rules

- std only: no dependencies, so nothing to audit and nothing that can pull in a copyleft licence.
- `unsafe_code` is forbidden; `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`,
  `unreachable!` are denied outside tests. Every constructor validates its input and returns
  `BrepError`; indices and sizes derived from input are checked or capped.
- Every source file carries `SPDX-License-Identifier: MIT OR Apache-2.0`.
- It builds for `wasm32-unknown-unknown` (`cargo check -p nodalia-brep --target wasm32-unknown-unknown` passed).

## Conventions

- Units: millimetres and radians. Right-handed, Z up.
- The natural normal of a surface is `Sᵤ × Sᵥ`. A face's outward normal is the natural normal when
  `same_sense` is true and its opposite otherwise.
- Seen from outside, outer loops run counter-clockwise and holes clockwise (material on the left).
  Every edge of a closed shell is used by two coedges of opposite orientation.
- Cone `v` is signed distance along the axis from the apex; `v < 0` is the opposite nappe. Sphere
  `v` is latitude. Torus parameters are both periodic angles.

## Using it

```rust
use nodalia_brep::{build, mass, tessellate, Frame, Tolerance};

let tol = Tolerance::default();
let solid = build::cylinder(&Frame::WORLD, 10.0, 40.0, &tol)?;
assert!(solid.validate(&tol).is_valid());
let props = mass::solid_properties(&solid, solid.solid_ids().next().ok_or("no solid")?)?;
let mesh = tessellate::tessellate(&solid, 0.01)?;
assert!(mesh.check().is_watertight());
```

The same flow is the test `the_readme_example_runs` in `tests/primitives.rs`; the rustdoc has the exact signatures.
