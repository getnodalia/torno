# SPDX-License-Identifier: MIT OR Apache-2.0
"""What FreeCAD makes of the writer's files, against what the kernel measures.

    NODALIA_STEP_SAMPLES=/some/dir cargo test -p nodalia-step --test write
    NODALIA_STEP_SAMPLES=/some/dir freecadcmd scripts/step_writer_freecad.py
"""

import os

import FreeCAD
import Import
import Part

folder = os.environ["NODALIA_STEP_SAMPLES"]
worst = {"volume": 0.0, "area": 0.0, "box": 0.0}
failed = []


def say(line):
    """To the console, and to `freecad.txt` beside the files (the console shows nothing until the end)."""
    print(line)
    with open(os.path.join(folder, "freecad.txt"), "a", encoding="utf-8") as report:
        report.write(line + "\n")


def relative(got, want):
    return abs(got - want) / max(abs(want), 1.0e-12)


# Gauss-Legendre nodes and weights on [-1, 1].
GAUSS = [
    (-0.9324695142031521, 0.1713244923791704),
    (-0.6612093864662645, 0.3607615730481386),
    (-0.2386191860831969, 0.4679139345726910),
    (0.2386191860831969, 0.4679139345726910),
    (0.6612093864662645, 0.3607615730481386),
    (0.9324695142031521, 0.1713244923791704),
]


def cuts(low, high, knots, cells=16):
    """Equal cells between `low` and `high`, none of them across a knot."""
    breaks = [low] + [k for k in knots if low + 1.0e-9 < k < high - 1.0e-9] + [high]
    return [(a + (b - a) * i / cells, (b - a) / cells) for a, b in zip(breaks, breaks[1:]) for i in range(cells)]


def knots(surface):
    """The knots in u and in v where a face's surface may be only so smooth."""
    if isinstance(surface, Part.BSplineSurface):
        return surface.getUKnots(), surface.getVKnots()
    curve = getattr(surface, "BasisCurve", None)
    along = curve.getKnots() if isinstance(curve, Part.BSplineCurve) else []
    return (along, []) if isinstance(surface, Part.SurfaceOfExtrusion) else ([], along)


def planar_area(face):
    """The area of a plane face by Green's theorem round its edges: `Area` is off by some 1e-6 where they are splines."""
    total = FreeCAD.Vector()
    origin = face.Vertexes[0].Point
    for wire in face.Wires:
        for edge in wire.OrderedEdges:
            sign = -1.0 if edge.Orientation == "Reversed" else 1.0
            curve = edge.Curve
            inner = curve.getKnots() if isinstance(curve, Part.BSplineCurve) else []
            for left, dt in cuts(edge.FirstParameter, edge.LastParameter, inner):
                for x, a in GAUSS:
                    t = left + dt * (0.5 + 0.5 * x)
                    moment = (edge.valueAt(t) - origin).cross(edge.derivative1At(t))
                    total += moment * (sign * a * dt / 4.0)
    return abs(total.dot(face.Surface.Axis))


def integrated(solid):
    """Volume and area by quadrature of FreeCAD's own surfaces.

    FreeCAD's `Volume` is off by up to some 1e-4 on free-form and revolved faces. A plane face is measured round its
    edges; every other face must cover its whole parameter rectangle, which holds for the files this is used on.
    """
    volume = area = 0.0
    for face in solid.Faces:
        u0, u1, v0, v1 = face.ParameterRange
        if isinstance(face.Surface, Part.Plane):
            normal = face.normalAt(u0, v0)
            flat = planar_area(face)
            volume += face.Vertexes[0].Point.dot(normal) * flat / 3.0
            area += flat
            continue
        sign = -1.0 if face.Orientation == "Reversed" else 1.0
        ku, kv = knots(face.Surface)
        down = cuts(v0, v1, kv)
        for left, du in cuts(u0, u1, ku):
            for x, a in GAUSS:
                u = left + du * (0.5 + 0.5 * x)
                for top, dv in down:
                    for y, b in GAUSS:
                        v = top + dv * (0.5 + 0.5 * y)
                        su, sv = face.derivative1At(u, v)
                        n = su.cross(sv)
                        w = a * b * du * dv / 4.0
                        volume += sign * face.valueAt(u, v).dot(n) * w / 3.0
                        area += n.Length * w
    return volume, area


def mesh_box(shape):
    points = shape.tessellate(0.01)[0]
    low = [min(p[i] for p in points) for i in range(3)]
    high = [max(p[i] for p in points) for i in range(3)]
    return low + high


# freecadcmd may run a script twice; the report is that of the last run.
if os.path.exists(os.path.join(folder, "freecad.txt")):
    os.remove(os.path.join(folder, "freecad.txt"))

with open(os.path.join(folder, "expected.tsv"), encoding="utf-8") as table:
    rows = [line.rstrip("\n").split("\t") for line in table]

say("file | solids | volume (FreeCAD) | volume (kernel) | relative | area relative | box (mm) | valid")
for name, count, *numbers in rows:
    volume, area, sheet, *box = map(float, numbers)
    path = os.path.join(folder, name + ".step")
    shape = Part.read(path)
    solids = shape.Solids
    valid = shape.isValid()
    ok = valid and len(solids) == int(count)
    if solids:
        got_volume = sum(s.Volume for s in solids)
        got_area = sum(s.Area for s in solids)
        dv, da = relative(got_volume, volume), relative(got_area, area)
        # The kernel's box is that of a mesh within 0.02 mm of the surfaces.
        db = max(abs(a - b) for a, b in zip(mesh_box(Part.makeCompound(solids).copy()), box))
        say(f"{name} | {len(solids)} | {got_volume:.9f} | {volume:.9f} | {dv:.1e} | {da:.1e} | {db:.1e} | {valid}")
        if dv > 1.0e-6 or da > 1.0e-6:
            both = [integrated(s) for s in solids]
            got_volume = sum(b[0] for b in both)
            got_area = sum(b[1] for b in both)
            dv, da = relative(got_volume, volume), relative(got_area, area)
            say(f"    integrated by the script: volume {got_volume:.9f}, relative {dv:.1e}; area relative {da:.1e}")
        worst = {"volume": max(worst["volume"], dv), "area": max(worst["area"], da), "box": max(worst["box"], db)}
        ok = ok and dv <= 1.0e-6 and da <= 1.0e-6 and db <= 0.04
    else:
        da = relative(shape.Area, sheet)
        ok = ok and da <= 1.0e-6
        say(f"{name} | 0 | sheet of {len(shape.Faces)} faces, area {shape.Area:.9f} | {sheet:.9f} | - | {da:.1e} | - | {valid}")
    shells = [len(s.Shells) for s in solids]
    if any(n > 1 for n in shells):
        say(f"    shells per solid: {shells}")
    if name == "names":
        document = FreeCAD.newDocument("names")
        Import.insert(path, document.Name)
        say("    labels: " + ascii([o.Label for o in document.Objects]))
        FreeCAD.closeDocument(document.Name)
    if not ok:
        failed.append(name)

say("worst relative volume %.1e, area %.1e, box %.1e mm" % (worst["volume"], worst["area"], worst["box"]))
say("FAILED: " + ", ".join(failed) if failed else "all %d files agree" % len(rows))
