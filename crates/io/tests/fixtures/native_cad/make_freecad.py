# SPDX-License-Identifier: MIT OR Apache-2.0
"""Makes the FreeCAD fixtures of Torno's FreeCAD import tests with FreeCAD, run as a separate program.

Without a window (no GuiDocument.xml):      freecadcmd make_freecad.py
With one, offscreen (plate and scene):      QT_QPA_PLATFORM=offscreen HOME=<empty folder> freecad make_freecad.py

The thumbnail FreeCAD adds (with its own logo on it) is taken out of every file. The plate, the
largest, also loses what no test reads (element maps, tool and internal shapes), to stay small.
"""
import os
import pathlib
import sys
import zipfile

import FreeCAD as App
import Part
import Sketcher

HERE = pathlib.Path(__file__).resolve().parent if "__file__" in globals() else pathlib.Path.cwd()
V = App.Vector

# Two bodies may carry the same label (the "twins" fixture).
App.ParamGet("User parameter:BaseApp/Preferences/Document").SetBool("DuplicateLabels", True)


def say(*words):
    """Printed where it is seen with a window too."""
    os.write(1, (" ".join(str(w) for w in words) + "\n").encode())


def save(doc, name, recompute=True, leave_out=()):
    if recompute:
        doc.recompute()
        bad = [o.Label for o in doc.Objects if "Invalid" in o.State]
        assert not bad, f"{name}: {bad}"
    path = str(HERE / name)
    doc.saveAs(path)
    App.closeDocument(doc.Name)
    with zipfile.ZipFile(path) as z:
        entries = [(i.filename, z.read(i)) for i in z.infolist() if not i.filename.startswith("thumbnails/") and not i.filename.endswith(tuple(leave_out))]
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for entry, data in entries:
            z.writestr(zipfile.ZipInfo(entry, (2026, 1, 1, 0, 0, 0)), data, zipfile.ZIP_DEFLATED, 9)
    say(name, os.path.getsize(path))


def hide(obj):
    obj.Visibility = False
    if App.GuiUp:
        obj.ViewObject.Visibility = False


def show(obj):
    obj.Visibility = True
    if App.GuiUp:
        obj.ViewObject.Visibility = True


def origin(body, role):
    return next(f for f in body.Origin.OriginFeatures if f.Role == role)


def body(doc, label):
    b = doc.addObject("PartDesign::Body", "Body")
    b.Label = label
    return b


def sketch(owner, name, plane="XY_Plane", offset=0.0):
    s = owner.newObject("Sketcher::SketchObject", name)
    s.AttachmentSupport = (origin(owner, plane), [""])
    s.MapMode = "FlatFace"
    if offset:
        s.AttachmentOffset = App.Placement(V(0, 0, offset), App.Rotation())
    return s


def line(s, a, b):
    return s.addGeometry(Part.LineSegment(V(*a, 0), V(*b, 0)), False)


def circle(s, c, r):
    return s.addGeometry(Part.Circle(V(*c, 0), V(0, 0, 1), r), False)


def rectangle(s, x0, y0, x1, y1, constrain=False):
    """Bottom, right, top, left."""
    g = [line(s, (x0, y0), (x1, y0)), line(s, (x1, y0), (x1, y1)), line(s, (x1, y1), (x0, y1)), line(s, (x0, y1), (x0, y0))]
    for i in range(4):
        s.addConstraint(Sketcher.Constraint("Coincident", g[i], 2, g[(i + 1) % 4], 1))
    if constrain:
        for i, kind in enumerate(["Horizontal", "Vertical", "Horizontal", "Vertical"]):
            s.addConstraint(Sketcher.Constraint(kind, g[i]))
    return g


def pad(owner, name, profile, length):
    f = owner.newObject("PartDesign::Pad", name)
    f.Profile = profile
    f.Length = length
    return f


def pocket(owner, name, profile, length=None):
    f = owner.newObject("PartDesign::Pocket", name)
    f.Profile = profile
    if length is None:
        f.Type = "ThroughAll"
    else:
        f.Length = length
    return f


def part_box(doc, label, size, at=(0, 0, 0)):
    b = doc.addObject("Part::Box", "Box")
    b.Label = label
    b.Length, b.Width, b.Height = size
    b.Placement.Base = V(*at)
    return b


def make_block():
    d = App.newDocument("block")
    part_box(d, "Block", (10, 20, 30))
    save(d, "block.FCStd")


def make_bracket():
    d = App.newDocument("bracket")
    b = body(d, "Bracket")
    p = sketch(b, "Profile")
    g = rectangle(p, 0, 0, 40, 20, constrain=True)
    p.addConstraint(Sketcher.Constraint("Coincident", g[0], 1, -1, 1))
    p.addConstraint(Sketcher.Constraint("DistanceX", g[0], 1, g[0], 2, 40))
    p.addConstraint(Sketcher.Constraint("DistanceY", g[1], 1, g[1], 2, 20))
    pd = pad(b, "Pad", p, 10)
    h = sketch(b, "HoleSketch")
    c = circle(h, (20, 10), 3)
    h.addConstraint(Sketcher.Constraint("Diameter", c, 6))
    h.addConstraint(Sketcher.Constraint("DistanceX", -1, 1, c, 3, 20))
    h.addConstraint(Sketcher.Constraint("DistanceY", -1, 1, c, 3, 10))
    pk = pocket(b, "Pocket", h)
    pk.Reversed = True
    f = b.newObject("PartDesign::Fillet", "Fillet")
    f.Base = (pk, ["Edge1", "Edge2", "Edge5", "Edge8"])
    f.Radius = 2
    d.recompute()
    say("bracket", pd.Shape.Volume, pk.Shape.Volume, f.Shape.Volume, len(f.Shape.Faces), f.Shape.BoundBox)
    for o in [p, pd, h, pk]:
        hide(o)
    save(d, "bracket.FCStd")


def make_knob():
    import math

    d = App.newDocument("knob")
    b = body(d, "Knob")
    b.Placement = App.Placement(V(50, 0, 0), App.Rotation(V(0, 0, 1), 30))
    p = sketch(b, "Profile", "XZ_Plane")
    l0 = line(p, (0, 0), (12, 0))
    l1 = line(p, (12, 0), (12, 5))
    a = p.addGeometry(Part.ArcOfCircle(Part.Circle(V(9, 5, 0), V(0, 0, 1), 3), 0, math.pi / 2), False)
    l2 = line(p, (9, 8), (0, 8))
    l3 = line(p, (0, 8), (0, 0))
    p.addConstraint(Sketcher.Constraint("Coincident", l0, 2, l1, 1))
    p.addConstraint(Sketcher.Constraint("Tangent", l1, 2, a, 1))
    p.addConstraint(Sketcher.Constraint("Tangent", a, 2, l2, 1))
    p.addConstraint(Sketcher.Constraint("Coincident", l2, 2, l3, 1))
    p.addConstraint(Sketcher.Constraint("Coincident", l3, 2, l0, 1))
    p.addConstraint(Sketcher.Constraint("Horizontal", l0))
    p.addConstraint(Sketcher.Constraint("Horizontal", l2))
    p.addConstraint(Sketcher.Constraint("Vertical", l1))
    p.addConstraint(Sketcher.Constraint("PointOnObject", l3, 2, -2))
    p.addConstraint(Sketcher.Constraint("DistanceX", l0, 1, l0, 2, 12))
    p.addConstraint(Sketcher.Constraint("DistanceY", l3, 2, l3, 1, 8))
    p.addConstraint(Sketcher.Constraint("Radius", a, 3))
    r = b.newObject("PartDesign::Revolution", "Revolution")
    r.Profile = p
    r.ReferenceAxis = (p, ["V_Axis"])
    r.Angle = 270
    n = sketch(b, "NotchSketch", "XZ_Plane")
    rectangle(n, 2, 6, 4, 8)
    g = b.newObject("PartDesign::Groove", "Groove")
    g.Profile = n
    g.ReferenceAxis = (n, ["V_Axis"])
    g.Angle = 90
    ch = b.newObject("PartDesign::Chamfer", "Chamfer")
    ch.Base = (g, ["Edge1"])
    ch.Size = 1
    d.recompute()
    say("knob", r.Shape.Volume, g.Shape.Volume, ch.Shape.Volume, len(ch.Shape.Faces), ch.Shape.optimalBoundingBox())
    for o in [p, r, n, g]:
        hide(o)
    save(d, "knob.FCStd")


def make_extrusions():
    """The Part::Extrusion table: a 10 x 10 mm square extruded every way, each beside the next."""
    d = App.newDocument("extrusions")
    cases = [
        ("Defaults", {}),
        ("Reversed", {"Reversed": True}),
        ("Symmetric", {"Symmetric": True}),
        ("Forward", {"LengthFwd": 5}),
        ("Both", {"LengthFwd": 5, "LengthRev": 2}),
        ("Back", {"LengthRev": 2}),
        ("Mid", {"LengthFwd": 8, "Symmetric": True}),
    ]
    for i, (name, settings) in enumerate(cases):
        s = d.addObject("Sketcher::SketchObject", "Square")
        s.Label = f"Square{name}"
        s.Placement.Base = V(20 * i, 0, 0)
        rectangle(s, 0, 0, 10, 10)
        e = d.addObject("Part::Extrusion", "Extrude")
        e.Label = name
        e.Base = s
        e.DirMode = "Custom"
        e.Dir = V(0, 0, 3)
        e.Solid = True
        for key, value in settings.items():
            setattr(e, key, value)
        hide(s)
    d.recompute()
    for o in d.Objects:
        if o.TypeId == "Part::Extrusion":
            say(o.Label, o.Shape.Volume, o.Shape.BoundBox.ZMin, o.Shape.BoundBox.ZMax)
    save(d, "extrusions.FCStd")


def make_revolution():
    d = App.newDocument("revolution")
    s = d.addObject("Sketcher::SketchObject", "Section")
    rectangle(s, 5, 0, 8, 4)
    r = d.addObject("Part::Revolution", "Revolve")
    r.Source = s
    r.Axis = V(0, 1, 0)
    r.Base = V(0, 0, 0)
    r.Angle = 90
    r.Solid = True
    d.recompute()
    say("revolution", r.Shape.Volume, r.Shape.BoundBox)
    hide(s)
    save(d, "revolution.FCStd")


def make_cut():
    d = App.newDocument("cut")
    a = part_box(d, "Stock", (10, 10, 10))
    b = part_box(d, "Tool", (4, 4, 12), (3, 3, -1))
    c = d.addObject("Part::Cut", "Cut")
    c.Base = a
    c.Tool = b
    hide(a)
    hide(b)
    save(d, "cut.FCStd")


def make_redundant():
    d = App.newDocument("redundant")
    b = body(d, "Plate")
    p = sketch(b, "Profile")
    g = rectangle(p, 0, 0, 10, 8, constrain=True)
    pad(b, "Pad", p, 3)
    hide(p)
    d.recompute()
    # FreeCAD refuses to recompute a sketch with a redundant constraint, so it is added afterwards
    # and the file saved with the shapes already made.
    p.addConstraint(Sketcher.Constraint("Parallel", g[0], g[2]))
    save(d, "redundant.FCStd", recompute=False)


def make_twins():
    d = App.newDocument("twins")
    for i, height in enumerate([3, 7]):
        b = body(d, "Part")
        b.Placement.Base = V(20 * i, 0, 0)
        p = sketch(b, f"Profile{i}")
        rectangle(p, 0, 0, 10, 8)
        pad(b, f"Pad{i}", p, height)
        hide(p)
    save(d, "twins.FCStd")


def make_suppressed():
    d = App.newDocument("suppressed")
    b = body(d, "Block")
    p = sketch(b, "Profile")
    rectangle(p, 0, 0, 10, 8)
    pd = pad(b, "Pad", p, 5)
    h = sketch(b, "HoleSketch")
    circle(h, (5, 4), 2)
    pk = pocket(b, "Pocket", h)
    pk.Reversed = True
    d.recompute()
    pk.Suppressed = True
    for o in [p, h, pk]:
        hide(o)
    show(pd)
    save(d, "suppressed.FCStd")


def make_job():
    """The shape of a file with a machining job: a shown box beside what the job keeps hidden, none of which is
    built from by anything shown: a clone of the box in a hidden group, a stock solid, and a sketch with an ellipse."""
    import Draft

    d = App.newDocument("job")
    cube = part_box(d, "Cube", (10, 10, 10))
    d.recompute()
    clone = Draft.make_clone(cube)
    clone.Label = "Model-Cube"
    stock = d.addObject("Part::FeaturePython", "Stock")
    stock.Shape = Part.makeBox(12, 12, 11, V(-1, -1, 0))
    model = d.addObject("App::DocumentObjectGroup", "Model")
    model.addObject(clone)
    loose = d.addObject("Sketcher::SketchObject", "Loose")
    loose.addGeometry(Part.Ellipse(V(0, 0, 0), 4, 2), False)
    d.recompute()
    say("job", cube.Shape.Volume, clone.Shape.Volume, clone.TypeId, stock.TypeId)
    for o in [clone, model, stock, loose]:
        hide(o)
    show(cube)
    save(d, "job.FCStd", recompute=False)


def make_plate():
    d = App.newDocument("plate")
    b = body(d, "Plate")
    p = sketch(b, "Profile")
    rectangle(p, -30, -15, 30, 15)
    circle(p, (-20, 0), 2)
    circle(p, (20, 0), 2)
    pd = pad(b, "Pad", p, 5)
    s = sketch(b, "SlotSketch", "YZ_Plane")
    rectangle(s, -3, 1, 3, 4)
    slot = pocket(b, "Slot", s)
    slot.ReferenceAxis = (origin(b, "X_Axis"), [""])
    d.recompute()
    say("plate pad", pd.Shape.Volume, "slot", slot.Shape.Volume, slot.Direction)
    m = b.newObject("PartDesign::Mirrored", "Mirrored")
    m.Originals = [slot]
    m.MirrorPlane = (origin(b, "YZ_Plane"), [""])
    b.Tip = m  # A transformation added by a script does not move the tip.
    d.recompute()
    say("plate mirrored", m.Shape.Volume)
    ps = sketch(b, "PolarSketch", "XY_Plane", 5)
    circle(ps, (7, 7), 1)
    ph = pocket(b, "PolarHole", ps, 2)
    pp = b.newObject("PartDesign::PolarPattern", "PolarPattern")
    pp.Originals = [ph]
    pp.Axis = (origin(b, "Z_Axis"), [""])
    pp.Angle = 360
    pp.Occurrences = 4
    b.Tip = pp  # A transformation added by a script does not move the tip.
    d.recompute()
    say("plate polar", ph.Shape.Volume, pp.Shape.Volume)
    rs = sketch(b, "RowSketch", "XY_Plane", 5)
    circle(rs, (-25, 10), 1)
    rh = pocket(b, "RowHole", rs, 1)
    lp = b.newObject("PartDesign::LinearPattern", "LinearPattern")
    lp.Originals = [rh]
    lp.Direction = (origin(b, "X_Axis"), [""])
    lp.Length = 10
    lp.Occurrences = 3
    b.Tip = lp  # A transformation added by a script does not move the tip.
    d.recompute()
    say("plate linear", rh.Shape.Volume, lp.Shape.Volume)
    binder = b.newObject("PartDesign::ShapeBinder", "Binder")
    binder.Support = [(p, "")]
    f = b.newObject("PartDesign::Fillet", "Fillet")
    f.Base = (lp, ["Edge1", "Edge2", "Edge5", "Edge14"])
    f.Radius = 2
    d.recompute()
    say("plate", f.Shape.Volume, len(f.Shape.Faces), f.Shape.BoundBox, f.Shape.Solids[0].CenterOfMass)
    b.Tip = f
    for o in b.Group:
        if o != f:
            hide(o)
    show(f)
    show(b)
    save(d, "plate.FCStd", leave_out=(".Map.txt", ".AddSubShape.brp", ".InternalShape.brp", "StringHasher.Table.txt"))


def make_scene():
    """A body with hidden intermediate features, a shown box and a hidden cylinder."""
    d = App.newDocument("scene")
    b = body(d, "Frame")
    p = sketch(b, "Profile")
    rectangle(p, 0, 0, 20, 10)
    pd = pad(b, "Pad", p, 5)
    h = sketch(b, "HoleSketch")
    circle(h, (10, 5), 2)
    pk = pocket(b, "Pocket", h)
    pk.Reversed = True
    block = part_box(d, "Block", (10, 10, 10), (30, 0, 0))
    spare = d.addObject("Part::Cylinder", "Cylinder")
    spare.Label = "Spare"
    spare.Radius, spare.Height = 3, 10
    spare.Placement.Base = V(50, 0, 0)
    d.recompute()
    say("scene", pk.Shape.Volume, block.Shape.Volume, spare.Shape.Volume)
    for o in [p, pd, h, spare]:
        hide(o)
    for o in [b, pk, block]:
        show(o)
    save(d, "scene.FCStd")


if App.GuiUp:
    make_plate()
    make_scene()
    sys.stdout.flush()
    os._exit(0)
else:
    for make in [make_block, make_bracket, make_knob, make_extrusions, make_revolution, make_cut, make_redundant, make_twins, make_suppressed, make_job]:
        make()
