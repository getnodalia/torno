# SPDX-License-Identifier: MIT OR Apache-2.0
# Writes the test documents of this folder and what FreeCAD says is in them:
#   OUT=crates/fcstd/tests/fixtures freecadcmd crates/fcstd/tests/fixtures/make.py
# The documents hold only shapes made here.
import json
import os
import sys

import FreeCAD
import Part

V = FreeCAD.Vector
P = FreeCAD.Placement
R = FreeCAD.Rotation
OUT = os.environ["OUT"]
expected = {}


def box_of(s):
    b = s.optimalBoundingBox(False, False)
    return [b.XMin, b.YMin, b.ZMin, b.XMax, b.YMax, b.ZMax]


def body(name, shape, solid):
    out = {"name": name, "faces": len(shape.Faces), "area": shape.Area, "bbox": box_of(shape)}
    if solid:
        out["volume"] = shape.Volume
    return out


def save(doc, name, bodies):
    # Saving over a file would keep a backup of it beside it.
    if os.path.exists(os.path.join(OUT, name)):
        os.remove(os.path.join(OUT, name))
    doc.saveAs(os.path.join(OUT, name))
    expected[name] = bodies


def bspline(points, periodic=False):
    c = Part.BSplineCurve()
    c.interpolate(points, PeriodicFlag=periodic)
    return c


def face_of(*edges):
    return Part.Face(Part.Wire([e.toShape() if hasattr(e, "toShape") else e for e in edges]))


def shapes():
    out = []
    out.append(("cylinder", Part.makeCylinder(3, 7, V(0, 0, 0), V(1, 1, 0))))
    out.append(("sector", Part.makeCylinder(3, 7, V(20, 0, 0), V(0, 0, 1), 110)))
    out.append(("sphere", Part.makeSphere(4, V(40, 0, 0))))
    out.append(("half ball", Part.makeSphere(4, V(60, 0, 0), V(0, 0, 1), 0, 90, 360)))
    out.append(("cone", Part.makeCone(5, 0, 8, V(80, 0, 0))))
    out.append(("frustum", Part.makeCone(2, 5, 8, V(100, 0, 0))))
    out.append(("ring", Part.makeTorus(6, 2, V(120, 0, 0))))
    # A torus that reaches its axis, only the outer part of it.
    out.append(("barrel", Part.makeTorus(2, 3, V(140, 0, 0), V(0, 0, 1), -120, 120, 360)))
    box = Part.makeBox(10, 8, 6, V(0, 20, 0))
    out.append(("filleted", box.makeFillet(2, box.Edges)))
    other = box.translated(V(20, 0, 0))
    out.append(("chamfered", other.makeChamfer(1, other.Edges[:4])))
    out.append(("mirrored", box.makeFillet(1, box.Edges[:3]).mirror(V(0, 0, 0), V(1, 0, 0))))
    out.append(("hollow", Part.makeBox(10, 10, 10, V(40, 20, 0)).cut(Part.makeSphere(3, V(45, 25, 5)))))
    oval = Part.Ellipse(V(60, 25, 0), 5, 3)
    out.append(("oval prism", face_of(oval).extrude(V(0, 0, 4))))
    out.append(("skew prism", face_of(Part.Circle(V(75, 25, 0), V(0, 0, 1), 3)).extrude(V(2, 0, 5))))
    free = bspline([V(90, 20, 0), V(95, 22, 0), V(96, 28, 0), V(90, 30, 0), V(86, 25, 0)], True)
    out.append(("spline prism", face_of(free).extrude(V(0, 0, 5))))
    arc = bspline([V(3, 0, 0), V(4, 0, 2), V(2, 0, 4), V(3, 0, 6)])
    lid = [
        Part.LineSegment(V(3, 0, 6), V(0, 0, 6)),
        Part.LineSegment(V(0, 0, 6), V(0, 0, 0)),
        Part.LineSegment(V(0, 0, 0), V(3, 0, 0)),
    ]
    vase = face_of(arc, *lid).revolve(V(0, 0, 0), V(0, 0, 1), 360)
    out.append(("vase", Part.Solid(Part.Shell(vase.Faces)).translated(V(110, 25, 0))))
    para = Part.Parabola()
    para.Focal = 2
    para = Part.ArcOfParabola(para, -4, 4)
    ends = para.toShape().Vertexes
    out.append(("parabola prism", face_of(para, Part.LineSegment(ends[1].Point, ends[0].Point)).extrude(V(0, 0, 2))))
    hyp = Part.Hyperbola()
    hyp.MajorRadius = 3
    hyp.MinorRadius = 2
    hyp = Part.ArcOfHyperbola(hyp, -1.2, 1.2)
    ends = hyp.toShape().Vertexes
    flat = face_of(hyp, Part.LineSegment(ends[1].Point, ends[0].Point))
    out.append(("hyperbola prism", flat.extrude(V(0, 0, 2)).translated(V(0, 45, 0))))
    loft = Part.makeLoft(
        [
            Part.Wire([Part.makeCircle(4, V(20, 45, 0))]),
            Part.Wire([Part.makeCircle(2, V(21, 45, 6))]),
            Part.Wire([Part.makeCircle(3, V(20, 45, 12))]),
        ],
        True,
    )
    out.append(("loft", loft))
    spine = Part.Wire([bspline([V(40, 45, 0), V(40, 45, 6), V(46, 45, 10)]).toShape()])
    profile = Part.Wire([Part.makeCircle(1.5, V(40, 45, 0), V(0, 0, 1))])
    out.append(("pipe", spine.makePipeShell([profile], True, True)))
    bezier = Part.BezierCurve()
    bezier.setPoles([V(60, 45, 0), V(63, 52, 0), V(68, 50, 0), V(70, 45, 0)])
    out.append(("bezier prism", face_of(bezier, Part.LineSegment(V(70, 45, 0), V(60, 45, 0))).extrude(V(0, 0, 3))))
    return out


def shapes_document():
    doc = FreeCAD.newDocument("shapes")
    bodies = []
    for label, shape in shapes():
        o = doc.addObject("Part::Feature", "Shape")
        o.Label = label
        o.Shape = shape
        bodies.append(body(label, o.Shape, True))
    # Sheets: lone faces, among them kinds of surface that no solid above has.
    patch = Part.BezierSurface()
    patch.increase(2, 2)
    for i in range(3):
        for j in range(3):
            patch.setPole(i + 1, j + 1, V(100 + 2 * i, 45 + 2 * j, 1 if i == 1 and j == 1 else 0))
    tube = Part.Cylinder()
    tube.Center = V(120, 45, 0)
    tube.Radius = 2
    wider = Part.OffsetSurface(tube, 0.5)
    for label, shape in [
        ("sheet", Part.makePlane(4, 5, V(80, 45, 0))),
        ("open tube", Part.makeCylinder(2, 4, V(90, 45, 0)).Faces[0]),
        ("bezier sheet", patch.toShape()),
        ("offset tube", wider.toShape(0, 4, 0, 3)),
    ]:
        o = doc.addObject("Part::Feature", "Shape")
        o.Label = label
        o.Shape = shape
        bodies.append(body(label, o.Shape, False))
    wire = doc.addObject("Part::Feature", "Wire")
    wire.Shape = Part.Wire([Part.makeCircle(2)])
    doc.recompute()
    save(doc, "shapes.FCStd", bodies)


def places_document():
    doc = FreeCAD.newDocument("places")
    box = doc.addObject("Part::Box", "Box")
    box.Length, box.Width, box.Height = 10, 4, 2
    box.Placement = P(V(100, 0, 0), R(V(0, 0, 1), 90))
    part = doc.addObject("App::Part", "Part")
    part.Placement = P(V(0, 50, 0), R(V(0, 0, 1), 0))
    inner = doc.addObject("Part::Box", "Inner")
    inner.Length, inner.Width, inner.Height = 3, 3, 3
    inner.Placement = P(V(0, 0, 20), R())
    part.addObject(inner)

    def link(name, target, placement, with_target=False, scale=None):
        o = doc.addObject("App::Link", name)
        o.LinkedObject = target
        o.LinkTransform = with_target
        o.LinkPlacement = placement
        if scale:
            o.Scale = scale
        return o

    link("Replaced", box, P(V(0, 0, 100), R()))
    link("Composed", box, P(V(0, 0, 200), R()), True)
    link("Scaled", box, P(V(0, 0, 300), R()), False, 2.0)
    link("OfPart", part, P(V(500, 0, 0), R()))
    link("OfPartPlaced", part, P(V(600, 0, 0), R()), True)
    link("OfInner", inner, P(V(700, 0, 0), R()))
    link("OfLink", doc.getObject("Replaced"), P(V(800, 0, 0), R()))
    mirrored = link("MirrorImage", box, P(V(1200, 0, 0), R()))
    mirrored.ScaleVector = V(-1, 1, 1)
    array = link("Array", box, P(V(900, 0, 0), R()))
    array.ShowElement = False
    array.ElementCount = 3
    array.PlacementList = [P(V(0, 0, 0), R()), P(V(0, 20, 0), R()), P(V(0, 40, 0), R(V(0, 0, 1), 45))]
    elements = link("Elements", box, P(V(1000, 0, 0), R()))
    elements.ElementCount = 2
    for i, e in enumerate(elements.ElementList):
        e.LinkPlacement = P(V(0, 30 * i, 0), R())
    hidden = link("Hidden", box, P(V(1100, 0, 0), R()))
    hidden.ShowElement = False
    hidden.ElementCount = 3
    hidden.PlacementList = [P(V(0, 20 * i, 0), R()) for i in range(3)]
    doc.recompute()
    hidden.setElementVisible("1", False)
    # A location made of others: a solid taken out of compounds that were each placed.
    block = Part.makeBox(1, 2, 3)
    block.Placement = P(V(10, 0, 0), R(V(0, 0, 1), 30))
    one = Part.makeCompound([block])
    one.Placement = P(V(0, 20, 0), R(V(1, 0, 0), 90))
    two = Part.makeCompound([one])
    two.Placement = P(V(0, 0, 30), R(V(0, 1, 0), 45))
    deep = two.Solids[0]
    feature = doc.addObject("Part::Feature", "Deep")
    feature.Shape = Part.makeCompound([deep, deep.translated(V(100, 0, 0))])
    doc.recompute()

    bodies = []

    def add(label, shape, hidden_at=()):
        for i, solid in enumerate(shape.Solids):
            out = body(label, solid, True)
            out["hidden"] = i in hidden_at
            bodies.append(out)

    add("Box", box.Shape)
    # Inside the part, where FreeCAD draws it.
    add("Inner", Part.getShape(part))
    for name in ["Replaced", "Composed", "Scaled", "OfPart", "OfPartPlaced", "OfInner", "OfLink", "MirrorImage", "Array", "Elements"]:
        add(name, Part.getShape(doc.getObject(name)))
    # Every copy comes in, the hidden one marked.
    for i in range(3):
        out = body("Hidden", box.Shape.copy(), True)
        copy = box.Shape.copy()
        copy.Placement = P(V(1100, 20 * i, 0), R())
        out = body("Hidden", copy, True)
        out["hidden"] = i == 1
        bodies.append(out)
    add("Deep", feature.Shape)
    save(doc, "places.FCStd", bodies)


shapes_document()
places_document()
with open(os.path.join(OUT, "expected.json"), "w") as f:
    json.dump(expected, f, indent=1)
    f.write("\n")
sys.stdout.flush()
os._exit(0)
